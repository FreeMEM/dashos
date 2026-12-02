//! M5 (`docs/CHIPS_LOOP.md`, fase 2): la ventana de la máquina entera. La imagen de Denise (752 x 286, `0x00RRGGBB`)
//! va a una ventana del compositor, un `xdg_toplevel` con dos búferes `wl_shm` XRGB8888 (doble búfer): se escribe en el
//! que el compositor ha soltado (`wl_buffer.release`) y se le da con `attach` y `commit`; el otro sigue en pantalla. Si
//! los dos están ocupados, ese cuadro no va a la ventana (se cuenta: `saltados`). Nunca se escribe en el que se ve.
//!
//! Es un cliente de Wayland propio, aparte del de intuition (`compositor.rs`): una sola ventana de tamaño fijo, sin
//! escala, sin tema y sin eventos de ratón ni teclado (el teclado y el ratón del Amiga no son de la fase 2). Va por el
//! mismo transporte (`transporte.rs`): en DashOS, el canal "ventanas" que da `inicio`; en Linux, el socket del
//! compositor de la sesión (`linux/transporte.rs`).
//!
//! **El tamaño** (decisión de M5): la imagen se ve a 752 x 572, con las líneas dobladas, porque a 752 x 286 un PAL lores
//! sale aplastado (los píxeles de Denise son de hires a lo ancho y de una línea a lo alto). Con entrelazado (`LOF` cambia
//! de un campo al siguiente), los dos campos van tejidos: el largo en las filas pares y el corto en las impares, que es
//! la pantalla de 572 líneas de verdad; sin él, cada línea dos veces. El búfer lleva además un margen negro de `MARGEN`
//! píxeles a los lados y abajo: ahí caen el borde de la marca de las cajas (S29, `wayland::escena::marca::GROSOR`) y las
//! esquinas redondeadas de la barra de DashOS (`decoracion::RADIO_MARCO`), que así no tapan nada de la imagen.
//!
//! **El ritmo** (decisión de M5): 50 cuadros por segundo de hora del Amiga, uno por campo. Si la hora del Amiga va por
//! delante de la real (una máquina más rápida que un A500), la máquina duerme lo que le sobra al acabar cada campo
//! (`ritmo`); si va por detrás (QEMU), no se recupera: lo que pasa de 100 ms de retraso se olvida, para no correr
//! después más deprisa que un A500.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use caja_chips::denise::{ALTO, ANCHO};
use wayland::Escritor;
use wayland::escena::{decoracion, marca};
use wayland::tablas::{
    wl_buffer, wl_callback, wl_compositor, wl_display, wl_registry, wl_shm, wl_shm_pool, wl_surface, xdg_surface, xdg_toplevel,
    xdg_wm_base, zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1,
};

use crate::plataforma;
use crate::transporte::{Recogido, Transporte};

/// La imagen, con las líneas dobladas (o los dos campos tejidos).
pub const ALTO_IMAGEN: usize = 2 * ALTO;
/// El margen negro a los lados y abajo: lo más grueso entre el borde de la marca y el radio de las esquinas.
pub const MARGEN: usize = if marca::GROSOR > decoracion::RADIO_MARCO { marca::GROSOR as usize } else { decoracion::RADIO_MARCO as usize };
/// El búfer entero: 768 x 580.
pub const ANCHO_BUFER: usize = ANCHO + 2 * MARGEN;
pub const ALTO_BUFER: usize = ALTO_IMAGEN + MARGEN;
/// Dónde van los dos búferes: por encima de 20 GB, libre en la caja de la máquina (`maquina_emu68.c`, `caja.c`).
const VA: usize = 0x0000_0005_0000_0000;
const PASO_VA: usize = 4 << 20;
/// `wl_shm.format`: XRGB8888.
const XRGB8888: u32 = 1;
/// `zxdg_toplevel_decoration_v1.mode`: la barra la pone el compositor.
const MODO_SERVIDOR: u32 = 2;
/// Ciclos de 68000 por segundo (PAL).
const RELOJ: u64 = 7_093_790;
/// Lo más que se duerme de una vez y lo más de retraso que se guarda.
const MAX_SUENO_US: u64 = 100_000;
const MAX_RETRASO_US: u64 = 100_000;

struct Bufer {
    pool: u32,
    buf: u32,
    memoria: u32,
    va: usize,
    /// Lo tiene el compositor (se le dio y aún no lo ha soltado).
    ocupado: bool,
}

pub struct VentanaMaquina {
    t: Transporte,
    siguiente_id: u32,
    xdg_base: u32,
    sup: u32,
    xsup: u32,
    top: u32,
    deco: u32,
    bufs: Vec<Bufer>,
    configurada: bool,
    /// El usuario la cerró (la barra de DashOS): ya no se pinta y se suelta.
    pub cerrada: bool,
    /// Sigue la conexión con el compositor.
    pub conectada: bool,
    /// Con la barra de DashOS (el compositor tiene `zxdg_decoration_manager_v1`).
    pub con_barra: bool,
    /// La imagen que se ve: `ANCHO` x `ALTO_IMAGEN`.
    imagen: Vec<u32>,
    largo_antes: Option<bool>,
    /// El último campo era de una pantalla entrelazada (`LOF` cambió).
    pub entrelazada: bool,
    /// Cuadros dados al compositor y cuadros sin búfer libre.
    pub presentados: u64,
    pub saltados: u64,
    /// El ritmo: la hora real y la del Amiga del principio (o tras olvidar un retraso) y lo dormido.
    t0_us: u64,
    hora0: u64,
    pub dormido_us: u64,
    sync_hecho: Option<u32>,
    /// El error de protocolo del compositor, si lo hubo.
    pub error: Option<String>,
}

fn palabra(c: &[u8], i: usize) -> u32 {
    c.get(4 * i..4 * i + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// La huella de las filas `desde`, `desde + paso`... de `pix` (de `ANCHO` píxeles): FNV-1a de 64 bits de los bytes R, G y
/// B, como la de `maquina.rs` (con `paso` 2, la de un campo de la imagen tejida).
pub fn huella_filas(pix: &[u32], desde: usize, paso: usize) -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    for fila in pix.chunks(ANCHO).skip(desde).step_by(paso) {
        for &p in fila {
            for b in [(p >> 16) as u8, (p >> 8) as u8, p as u8] {
                h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3);
            }
        }
    }
    h
}

impl VentanaMaquina {
    /// Se conecta al compositor por `llave` (DashOS; en Linux no cuenta), crea los dos búferes y la ventana, y espera
    /// a que el compositor la configure (hasta 5 s). `None` si no hay compositor o le falta algo.
    pub fn abrir(llave: u32, titulo: &str) -> Option<VentanaMaquina> {
        let t = Transporte::conectar(llave)?;
        let mut v = VentanaMaquina {
            t,
            siguiente_id: 2,
            xdg_base: 0,
            sup: 0,
            xsup: 0,
            top: 0,
            deco: 0,
            bufs: Vec::new(),
            configurada: false,
            cerrada: false,
            conectada: true,
            con_barra: false,
            imagen: vec![0; ANCHO * ALTO_IMAGEN],
            largo_antes: None,
            entrelazada: false,
            presentados: 0,
            saltados: 0,
            t0_us: 0,
            hora0: 0,
            dormido_us: 0,
            sync_hecho: None,
            error: None,
        };
        // Los globales, con un sync.
        let registro = v.nuevo_id();
        let sync = v.nuevo_id();
        let mut e = Escritor::new();
        e.empezar(1, wl_display::req::GET_REGISTRY).uint(registro).fin();
        e.empezar(1, wl_display::req::SYNC).uint(sync).fin();
        v.mandar(&e);
        let mut globales: Vec<(u32, String, u32)> = Vec::new();
        let hasta = plataforma::ahora_us() + 5_000_000;
        loop {
            let (o, orden, c) = v.siguiente(hasta)?;
            if o == registro && orden == wl_registry::ev::GLOBAL {
                let largo = palabra(&c, 1) as usize;
                let nombre = c.get(8..8 + largo.saturating_sub(1)).unwrap_or(&[]);
                let version = palabra(&c, 2 + largo.div_ceil(4));
                globales.push((palabra(&c, 0), String::from_utf8_lossy(nombre).into_owned(), version));
            } else if o == sync && orden == wl_callback::ev::DONE {
                break;
            } else {
                v.atender(o, orden, &c);
            }
        }
        let global = |n: &str| globales.iter().find(|g| g.1 == n).map(|g| (g.0, g.2));
        let (gc, gs, gx) = (global("wl_compositor")?, global("wl_shm")?, global("xdg_wm_base")?);
        let mut e = Escritor::new();
        let (compositor, shm) = (v.nuevo_id(), v.nuevo_id());
        v.xdg_base = v.nuevo_id();
        e.empezar(registro, wl_registry::req::BIND).uint(gc.0).texto(Some("wl_compositor")).uint(gc.1.min(4)).uint(compositor).fin();
        e.empezar(registro, wl_registry::req::BIND).uint(gs.0).texto(Some("wl_shm")).uint(1).uint(shm).fin();
        e.empezar(registro, wl_registry::req::BIND).uint(gx.0).texto(Some("xdg_wm_base")).uint(gx.1.min(2)).uint(v.xdg_base).fin();
        let deco_mgr = global("zxdg_decoration_manager_v1").map(|gd| {
            let id = v.nuevo_id();
            e.empezar(registro, wl_registry::req::BIND).uint(gd.0).texto(Some("zxdg_decoration_manager_v1")).uint(1).uint(id).fin();
            id
        });
        // Los dos búferes (la memoria nueva sale a cero: el margen, negro).
        let tam = (ANCHO_BUFER * ALTO_BUFER * 4).next_multiple_of(4096);
        for i in 0..2 {
            let va = VA + i * PASO_VA;
            let Some((memoria, copia)) = v.t.memoria(tam, va) else {
                for b in core::mem::take(&mut v.bufs) {
                    v.t.soltar_memoria(b.memoria, b.va);
                }
                return None;
            };
            let (pool, buf) = (v.nuevo_id(), v.nuevo_id());
            e.empezar(shm, wl_shm::req::CREATE_POOL).uint(pool).llave(copia).int(tam as i32).fin();
            e.empezar(pool, wl_shm_pool::req::CREATE_BUFFER)
                .uint(buf)
                .int(0)
                .int(ANCHO_BUFER as i32)
                .int(ALTO_BUFER as i32)
                .int(ANCHO_BUFER as i32 * 4)
                .uint(XRGB8888)
                .fin();
            v.bufs.push(Bufer { pool, buf, memoria, va, ocupado: false });
        }
        // La ventana: de tamaño fijo, con la barra de DashOS si el compositor la pone (antes del primer commit).
        (v.sup, v.xsup, v.top) = (v.nuevo_id(), v.nuevo_id(), v.nuevo_id());
        e.empezar(compositor, wl_compositor::req::CREATE_SURFACE).uint(v.sup).fin();
        e.empezar(v.xdg_base, xdg_wm_base::req::GET_XDG_SURFACE).uint(v.xsup).uint(v.sup).fin();
        e.empezar(v.xsup, xdg_surface::req::GET_TOPLEVEL).uint(v.top).fin();
        e.empezar(v.top, xdg_toplevel::req::SET_TITLE).texto(Some(titulo)).fin();
        e.empezar(v.top, xdg_toplevel::req::SET_APP_ID).texto(Some("caja-maquina")).fin();
        e.empezar(v.top, xdg_toplevel::req::SET_MIN_SIZE).int(ANCHO_BUFER as i32).int(ALTO_BUFER as i32).fin();
        e.empezar(v.top, xdg_toplevel::req::SET_MAX_SIZE).int(ANCHO_BUFER as i32).int(ALTO_BUFER as i32).fin();
        if let Some(m) = deco_mgr {
            v.deco = v.nuevo_id();
            e.empezar(m, zxdg_decoration_manager_v1::req::GET_TOPLEVEL_DECORATION).uint(v.deco).uint(v.top).fin();
            e.empezar(v.deco, zxdg_toplevel_decoration_v1::req::SET_MODE).uint(MODO_SERVIDOR).fin();
            v.con_barra = true;
        }
        e.empezar(v.sup, wl_surface::req::COMMIT).fin();
        v.mandar(&e);
        let hasta = plataforma::ahora_us() + 5_000_000;
        while !v.configurada {
            let (o, orden, c) = v.siguiente(hasta)?;
            v.atender(o, orden, &c);
        }
        v.conectada.then_some(v)
    }

    fn nuevo_id(&mut self) -> u32 {
        let id = self.siguiente_id;
        self.siguiente_id += 1;
        id
    }

    fn mandar(&mut self, e: &Escritor) {
        if self.conectada && !self.t.mandar(e) {
            self.conectada = false;
        }
    }

    fn recoger(&mut self, us: u64) -> bool {
        if !self.conectada {
            return false;
        }
        match self.t.recoger(us) {
            Recogido::Nada => false,
            Recogido::Algo => true,
            Recogido::Cerrado(_) => {
                self.conectada = false;
                false
            }
        }
    }

    /// El siguiente mensaje, esperando hasta el instante `hasta` (µs).
    fn siguiente(&mut self, hasta: u64) -> Option<(u32, u16, Vec<u8>)> {
        loop {
            if let Some(m) = self.t.siguiente() {
                return Some(m);
            }
            let ahora = plataforma::ahora_us();
            if ahora >= hasta || !self.conectada {
                return None;
            }
            self.recoger(hasta - ahora);
        }
    }

    /// Atiende lo que haya llegado, sin esperar.
    fn bombear(&mut self) {
        while self.recoger(1) {}
        while let Some((o, orden, c)) = self.t.siguiente() {
            self.atender(o, orden, &c);
        }
    }

    fn atender(&mut self, o: u32, orden: u16, c: &[u8]) {
        if o == 1 {
            if orden == wl_display::ev::ERROR {
                let largo = palabra(c, 2) as usize;
                let texto = c.get(12..12 + largo.saturating_sub(1)).unwrap_or(&[]);
                self.error = Some(alloc::format!("objeto {}, código {}: {}", palabra(c, 0), palabra(c, 1), String::from_utf8_lossy(texto)));
                self.conectada = false;
            }
            return;
        }
        if o == 0 {
            return;
        }
        if o == self.xdg_base && orden == xdg_wm_base::ev::PING {
            let mut e = Escritor::new();
            e.empezar(self.xdg_base, xdg_wm_base::req::PONG).uint(palabra(c, 0)).fin();
            self.mandar(&e);
        } else if o == self.xsup && orden == xdg_surface::ev::CONFIGURE {
            let mut e = Escritor::new();
            e.empezar(self.xsup, xdg_surface::req::ACK_CONFIGURE).uint(palabra(c, 0)).fin();
            if !self.configurada {
                // La primera vez, el primer búfer, aún negro.
                self.configurada = true;
                self.dar(0, &mut e);
            }
            self.mandar(&e);
        } else if o == self.top && orden == xdg_toplevel::ev::CLOSE {
            self.cerrada = true;
        } else if orden == wl_buffer::ev::RELEASE
            && let Some(b) = self.bufs.iter_mut().find(|b| b.buf == o)
        {
            b.ocupado = false;
        } else if orden == wl_callback::ev::DONE && c.len() == 4 {
            self.sync_hecho = Some(o);
        }
    }

    /// Da al compositor el búfer `i` (en `e`).
    fn dar(&mut self, i: usize, e: &mut Escritor) {
        let b = &mut self.bufs[i];
        b.ocupado = true;
        e.empezar(self.sup, wl_surface::req::ATTACH).uint(b.buf).int(0).int(0).fin();
        e.empezar(self.sup, wl_surface::req::DAMAGE).int(0).int(0).int(ANCHO_BUFER as i32).int(ALTO_BUFER as i32).fin();
        e.empezar(self.sup, wl_surface::req::COMMIT).fin();
    }

    /// Un campo acabado de Denise (`ANCHO` x `ALTO`; `largo`: `LOF`), a la imagen: tejido con el de antes si el campo de
    /// antes era del otro tipo (entrelazado), o con las líneas dobladas.
    pub fn campo(&mut self, pix: &[u32], largo: bool) {
        if pix.len() < ANCHO * ALTO {
            return;
        }
        self.entrelazada = self.largo_antes == Some(!largo);
        self.largo_antes = Some(largo);
        for (i, fila) in pix.chunks(ANCHO).take(ALTO).enumerate() {
            if self.entrelazada {
                let f = 2 * i + usize::from(!largo);
                self.imagen[f * ANCHO..(f + 1) * ANCHO].copy_from_slice(fila);
            } else {
                self.imagen[2 * i * ANCHO..(2 * i + 2) * ANCHO].chunks_mut(ANCHO).for_each(|d| d.copy_from_slice(fila));
            }
        }
    }

    /// La imagen, al búfer libre y al compositor. `false` si no se pudo (sin búfer libre, sin configurar, cerrada).
    pub fn presentar(&mut self) -> bool {
        self.bombear();
        if self.cerrada || !self.conectada {
            self.soltar();
            return false;
        }
        let Some(i) = self.bufs.iter().position(|b| !b.ocupado).filter(|_| self.configurada) else {
            self.saltados += 1;
            return false;
        };
        // SEGURIDAD: el búfer `i` está proyectado en su `va` con `ANCHO_BUFER` x `ALTO_BUFER` x 4 bytes por lo menos (lo
        // creó `abrir` así) hasta `soltar`, que lo quita de `bufs`; y el compositor no lo tiene (no está ocupado), así
        // que nadie más lo escribe.
        let dst = unsafe { core::slice::from_raw_parts_mut(self.bufs[i].va as *mut u32, ANCHO_BUFER * ALTO_BUFER) };
        for (fila, d) in self.imagen.chunks(ANCHO).zip(dst.chunks_mut(ANCHO_BUFER)) {
            // XRGB8888 de Wayland es un u32 en little-endian: en la caja big-endian, con los bytes dados la vuelta.
            for (p, q) in fila.iter().zip(d[MARGEN..MARGEN + ANCHO].iter_mut()) {
                *q = p.to_le();
            }
        }
        let mut e = Escritor::new();
        self.dar(i, &mut e);
        self.mandar(&e);
        self.presentados += 1;
        true
    }

    /// El ritmo, al acabar cada campo, con la hora de la máquina `hora` (ciclos de 68000): si va por delante de la real,
    /// duerme lo que sobra (hasta 100 ms de una vez); el retraso de más de 100 ms se olvida.
    pub fn ritmo(&mut self, hora: u64) {
        let ahora = plataforma::ahora_us();
        if self.t0_us == 0 || hora < self.hora0 {
            (self.t0_us, self.hora0) = (ahora, hora);
            return;
        }
        let amiga = (hora - self.hora0) * 1_000_000 / RELOJ;
        let real = ahora.saturating_sub(self.t0_us);
        if amiga > real + 1_000 {
            let d = (amiga - real).min(MAX_SUENO_US);
            plataforma::dormir_us(d);
            self.dormido_us += d;
        } else if real > amiga + MAX_RETRASO_US {
            self.t0_us += real - amiga - MAX_RETRASO_US;
        }
    }

    /// Al acabar la corrida: la imagen de ahora, en pantalla (espera hasta 2 s a un búfer libre). `true` si se ve.
    pub fn final_(&mut self) -> bool {
        let hasta = plataforma::ahora_us() + 2_000_000;
        loop {
            if self.presentar() {
                // Que el compositor la tenga antes de decir sus huellas.
                return self.sincronizar(2_000_000);
            }
            if self.cerrada || !self.conectada || plataforma::ahora_us() >= hasta {
                return false;
            }
            self.saltados = self.saltados.saturating_sub(1);
            self.recoger(10_000);
        }
    }

    fn sincronizar(&mut self, us: u64) -> bool {
        let id = self.nuevo_id();
        let mut e = Escritor::new();
        e.empezar(1, wl_display::req::SYNC).uint(id).fin();
        self.mandar(&e);
        let hasta = plataforma::ahora_us() + us;
        while let Some((o, orden, c)) = self.siguiente(hasta) {
            self.atender(o, orden, &c);
            if self.sync_hecho == Some(id) {
                return true;
            }
        }
        false
    }

    /// Las huellas de lo que se ve: las filas pares y las impares de la imagen (con entrelazado, el campo largo y el
    /// corto; sin él, las dos son el mismo campo).
    pub fn huellas(&self) -> (u64, u64) {
        (huella_filas(&self.imagen, 0, 2), huella_filas(&self.imagen, 1, 2))
    }

    /// Deja la ventana abierta, atendiendo al compositor, hasta que el usuario la cierre o se pierda la conexión.
    pub fn esperar(&mut self) {
        while !self.cerrada && self.conectada {
            if self.recoger(100_000) {
                while let Some((o, orden, c)) = self.t.siguiente() {
                    self.atender(o, orden, &c);
                }
            }
        }
        self.soltar();
    }

    /// Quita la ventana y suelta los búferes.
    fn soltar(&mut self) {
        if self.sup == 0 {
            return;
        }
        let mut e = Escritor::new();
        if self.deco != 0 {
            e.empezar(self.deco, zxdg_toplevel_decoration_v1::req::DESTROY).fin();
        }
        e.empezar(self.top, xdg_toplevel::req::DESTROY).fin();
        e.empezar(self.xsup, xdg_surface::req::DESTROY).fin();
        e.empezar(self.sup, wl_surface::req::DESTROY).fin();
        for b in core::mem::take(&mut self.bufs) {
            e.empezar(b.buf, wl_buffer::req::DESTROY).fin();
            e.empezar(b.pool, wl_shm_pool::req::DESTROY).fin();
            self.t.soltar_memoria(b.memoria, b.va);
        }
        self.mandar(&e);
        self.sup = 0;
    }
}
