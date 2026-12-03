//! El dominio Linux mínimo de AArch64, del lado de DashOS (S32 en ARM, `docs/bitacoras/pi5-instalador.md`): crea la
//! máquina virtual (una vCPU, el GIC v2 de `caja_vmm`, PSCI), carga la Image y el initramfs (`caja_vmm::arranque`), le
//! da su consola PL011 y un disco virtio-blk (`Bloques` de quien llama: por ejemplo, solo la partición de Linux) y corre
//! hasta que el invitado dice "dominio: fin ..." o se apaga o se acaba el plazo.
//!
//! Es el gemelo de `dominio_x86.rs`, con la misma interfaz (`nuevo` y `correr`): el instalador lo usa para `e2fsck` y
//! `resize2fs` (`tools/dominio_ext4.py`, `caja-linux/dominios/ext4_dominio.c`). La máquina es la de `caja-linux` en
//! pequeño: lo de cada salida está en `caja_vmm` (sin DashOS, probado en el PC); el bucle, como el de `dominio.rs`.

use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use caja_vmm::arbol;
use caja_vmm::arranque;
use caja_vmm::disposicion;
use caja_vmm::gic::{self, Distribuidor};
use caja_vmm::maquina::{Maquina as Vmm, Operacion, SalidaMmio};
use caja_vmm::memoria::{FueraDeMemoria, MemoriaInvitado, Ram};
use caja_vmm::pl011::Pl011;
use caja_vmm::psci::{AccionPsci, Psci};
use caja_vmm::virtio::bloque::{Bloque, Bloques};
use caja_vmm::virtio::consola::ExtremoConsola;
use caja_vmm::virtio::mmio::TransporteMmio;
use core::cell::RefCell;
use dashos::maquina::{self as m, Informe, Interrupciones};

/// Dónde se proyecta la RAM del invitado en este programa.
const VA_RAM: usize = 0x60_0000_0000;
/// Lo que mide cada trozo de su RAM (lo más que mide un objeto de memoria).
const TROZO: usize = 16 << 20;
/// El temporizador virtual del invitado.
const INTID_TEMPORIZADOR: u32 = 27;
/// Lo más largo de una línea de la consola (lo demás, a la siguiente).
const MAX_LINEA: usize = 1024;

/// La RAM del invitado, con la barrera de DashOS (lo que ve el invitado y lo que ve este programa es la misma memoria).
struct RamDominio(Ram<&'static mut [u8]>);

impl MemoriaInvitado for RamDominio {
    fn leer(&self, dir: u64, buf: &mut [u8]) -> Result<(), FueraDeMemoria> {
        self.0.leer(dir, buf)
    }
    fn escribir(&mut self, dir: u64, datos: &[u8]) -> Result<(), FueraDeMemoria> {
        self.0.escribir(dir, datos)
    }
    fn barrera(&self) {
        dashos::barrera();
    }
}

/// La consola del dominio (su PL011): las líneas, para `correr`.
struct Consola {
    linea: Vec<u8>,
    lineas: Rc<RefCell<Vec<String>>>,
}

impl ExtremoConsola for Consola {
    fn salida(&mut self, datos: &[u8]) {
        for &c in datos {
            if c == b'\n' || self.linea.len() >= MAX_LINEA {
                let t = String::from_utf8_lossy(&self.linea);
                self.lineas.borrow_mut().push(String::from(t.trim_end_matches('\r')));
                self.linea.clear();
            } else if c != b'\r' {
                self.linea.push(c);
            }
        }
    }
    fn hay_entrada(&self) -> bool {
        false
    }
    fn entrada(&mut self, _buf: &mut [u8]) -> usize {
        0
    }
}

pub struct Dominio {
    vcpu: u32,
    trozos: Vec<u32>,
    maq: Vmm<RamDominio>,
    psci: Psci,
    lineas: Rc<RefCell<Vec<String>>>,
    salidas: u64,
}

impl Dominio {
    /// Crea la máquina con `ram_mb` de RAM (redondeada a 16 MB), la Image, el initramfs, la línea del kernel y el disco
    /// (`virtio-mmio` en el primer hueco de `disposicion`), lista para correr.
    pub fn nuevo(permiso: u32, ram_mb: u64, imagen: &[u8], initrd: &[u8], bootargs: &str, disco: Box<dyn Bloques>) -> Result<Dominio, String> {
        let tam = (ram_mb.div_ceil(16) * (16 << 20)) as usize;
        let ram_ipa = disposicion::RAM;
        let mut trozos: Vec<u32> = Vec::new();
        let soltar = |t: &[u32]| {
            for (k, &mm) in t.iter().enumerate() {
                dashos::memoria_quitar(VA_RAM + k * TROZO);
                dashos::cerrar(mm);
            }
        };
        for k in 0..tam / TROZO {
            let mm = dashos::memoria_crear(TROZO);
            if (mm as i32) <= 0 || dashos::memoria_proyectar(mm, VA_RAM + k * TROZO, true) != 0 {
                soltar(&trozos);
                return Err(format!("no hay {} MB para el dominio", ram_mb));
            }
            trozos.push(mm);
        }
        let plan = match arranque::leer_cabecera(imagen).and_then(|cab| arranque::planificar(&cab, imagen.len() as u64, (ram_ipa, tam as u64), Some(initrd.len() as u64))) {
            Ok(p) => p,
            Err(e) => {
                soltar(&trozos);
                return Err(format!("el kernel del dominio no vale o no cabe en {} MB ({:?})", ram_mb, e));
            }
        };
        // SAFETY: recién proyectada aquí, seguida, de `tam` bytes, y solo de este programa mientras viva el dominio (el
        // invitado la ve a la vez, como su RAM: para eso es).
        let datos: &'static mut [u8] = unsafe { core::slice::from_raw_parts_mut(VA_RAM as *mut u8, tam) };
        let lineas = Rc::new(RefCell::new(Vec::new()));
        let mut maq = Vmm::nueva(RamDominio(Ram { base: ram_ipa, datos }), Distribuidor::nuevo(1, disposicion::NUM_SPIS), disposicion::GICD);
        let v0 = disposicion::virtio(0);
        let puestos = maq.añadir(disposicion::UART, disposicion::SPI_UART, Box::new(Pl011::nuevo(Box::new(Consola { linea: Vec::new(), lineas: lineas.clone() })))).is_ok()
            && maq.añadir(v0.base, v0.spi, Box::new(TransporteMmio::nuevo(Bloque::nuevo(disco)))).is_ok();
        let mut config = disposicion::config(tam as u64, 1, 1, String::from(bootargs), plan.initrd);
        config.rtc = None;
        let mut semilla = [0u8; 32];
        if dashos::azar(&mut semilla).is_some() {
            config.semilla = Some(semilla);
        }
        let dtb = arbol::generar_dtb(&config);
        let cargada = arranque::cargar(&mut maq.mem, &plan, imagen, Some(initrd), &dtb);
        if !puestos || cargada.is_err() {
            soltar(&trozos);
            return Err(format!("no se pudo preparar la máquina del dominio ({:?})", cargada.err()));
        }
        let regs = arranque::registros(&plan);
        let vcpu = dashos::maquina_crear(permiso, trozos[0], ram_ipa, regs.pc, regs.x[0]);
        if vcpu < 0 {
            soltar(&trozos);
            return Err(if vcpu == dashos::E_NO_HAY { String::from("este ordenador no deja crear máquinas virtuales (sin EL2)") } else { format!("maquina_crear: {}", vcpu) });
        }
        let vcpu = vcpu as u32;
        let mut bien = true;
        for (k, &t) in trozos.iter().enumerate().skip(1) {
            bien &= dashos::maquina_memoria(vcpu, t, ram_ipa + (k * TROZO) as u64) == 0;
        }
        bien &= dashos::maquina_gicv(vcpu, disposicion::GICC) == 0;
        if !bien {
            dashos::maquina_parar(vcpu);
            dashos::cerrar(vcpu);
            soltar(&trozos);
            return Err(String::from("no se pudo dar al dominio su memoria o su GIC"));
        }
        let psci = Psci::nuevo(1, &config.memoria);
        Ok(Dominio { vcpu, trozos, maq, psci, lineas, salidas: 0 })
    }

    /// Las salidas del invitado hasta ahora.
    pub fn salidas(&self) -> u64 {
        self.salidas
    }

    /// Corre el invitado hasta que diga "dominio: fin ..." (devuelve esa línea), muera, o pase `plazo_us`. Cada línea de
    /// su consola, a `linea`.
    pub fn correr(&mut self, plazo_us: u64, linea: &mut dyn FnMut(&str)) -> Result<String, String> {
        let hasta = dashos::ahora_us() + plazo_us;
        let mut inf = Informe::default();
        let mut irq = Interrupciones::default();
        let mut cargadas: [Option<u32>; m::LRS] = [None; m::LRS];
        let mut valor = 0u64;
        loop {
            self.maq.sondear();
            // Los registros de lista: los que el invitado terminó, al distribuidor; los libres, con lo pendiente.
            let n = (irq.lrs as usize).min(m::LRS);
            for i in 0..n {
                if let Some(id) = cargadas[i]
                    && gic::lr_libre(irq.lr[i] as u32)
                {
                    self.maq.gic.terminada(0, id);
                    cargadas[i] = None;
                    irq.lr[i] = 0;
                }
            }
            let mut pendientes = self.maq.gic.pendientes(0).into_iter();
            for i in 0..n {
                if cargadas[i].is_none() {
                    let Some(e) = pendientes.next() else { break };
                    irq.lr[i] = gic::lr_v2(&e, true) as u64;
                    self.maq.gic.cargada(0, &e);
                    cargadas[i] = Some(e.intid);
                }
            }
            irq.temporizador = m::ESPERAR_WFI
                | match self.maq.gic.privada(0, INTID_TEMPORIZADOR) {
                    Some((true, p, g1)) => 1 | (p as u64) << 8 | (g1 as u64) << 16,
                    _ => 0,
                };
            let r = dashos::maquina_correr_irq(self.vcpu, &mut inf, valor, &mut irq);
            valor = 0;
            self.salidas += 1;
            match r {
                m::LECTURA | m::ESCRITURA => {
                    let op = if r == m::LECTURA { Operacion::Leer } else { Operacion::Escribir(inf.valor) };
                    match self.maq.mmio(0, inf.direccion, inf.tamano as u8, op) {
                        SalidaMmio::Leido(v) => valor = v,
                        SalidaMmio::Escrito => {}
                        // Donde no tiene nada: un aborto, como en un bus de verdad.
                        SalidaMmio::SinAparato => {
                            dashos::maquina_aborto(self.vcpu);
                        }
                    }
                }
                m::HVC if inf.tamano == 0 => match self.psci.atender(0, [inf.valor, inf.x1, inf.x2, inf.x3]) {
                    AccionPsci::Responder(v) => self.poner_x0(v),
                    AccionPsci::Suspender | AccionPsci::Encender { .. } => self.poner_x0(caja_vmm::psci::PARAMETROS_MALOS as i64 as u64),
                    AccionPsci::ApagarEsta | AccionPsci::ApagarMaquina | AccionPsci::ReiniciarMaquina => {
                        // Se apagó: lo último que dijo, por si el fin llegó en la misma vuelta.
                        if let Some(f) = self.sacar_lineas(linea) {
                            return Ok(f);
                        }
                        return Err(format!("el dominio se apagó sin decir su fin ({} salidas)", self.salidas));
                    }
                },
                m::REGISTRO | m::WFI | m::INTERRUMPIDO => {}
                r => {
                    let _ = self.sacar_lineas(linea);
                    return Err(format!("el dominio paró: motivo {} en {:#x} (dirección {:#x}, ESR {:#x}), tras {} salidas", r, inf.pc, inf.direccion, inf.esr, self.salidas));
                }
            }
            if let Some(f) = self.sacar_lineas(linea) {
                return Ok(f);
            }
            if dashos::ahora_us() > hasta {
                return Err(format!("el dominio no acabó a tiempo ({} salidas)", self.salidas));
            }
        }
    }

    /// Las líneas nuevas de la consola, a `linea`; la de "dominio: fin ...", si llegó.
    fn sacar_lineas(&mut self, linea: &mut dyn FnMut(&str)) -> Option<String> {
        let nuevas: Vec<String> = core::mem::take(&mut *self.lineas.borrow_mut());
        let mut fin = None;
        for l in nuevas {
            linea(&l);
            if fin.is_none()
                && let Some(p) = l.find("dominio: fin ")
            {
                fin = Some(String::from(&l[p..]));
            }
        }
        fin
    }

    fn poner_x0(&self, x: u64) {
        let mut r = [0u64; m::REGISTROS];
        if dashos::maquina_registros(self.vcpu, &mut r) == 0 {
            r[0] = x;
            dashos::maquina_poner_registros(self.vcpu, &r);
        }
    }
}

impl Drop for Dominio {
    fn drop(&mut self) {
        dashos::maquina_parar(self.vcpu);
        dashos::cerrar(self.vcpu);
        for (k, &mm) in self.trozos.iter().enumerate() {
            dashos::memoria_quitar(VA_RAM + k * TROZO);
            dashos::cerrar(mm);
        }
    }
}
