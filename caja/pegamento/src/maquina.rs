//! M1 (`docs/CHIPS_LOOP.md`, fase 2): los chips de la máquina entera (`caja/maquina.c`), un A500 desnudo que arranca
//! un Kickstart. No son los de `chips.rs` (los de la caja nativa, que salen como los deja el arranque del Kickstart):
//! aquí salen recién encendidos (`Chips::nuevo`), con la unidad DF0 sin disco, y ven la chip RAM de verdad, la misma
//! que lee y escribe el 68k: el Copper, el Blitter, los planos y el audio la usan por [`MemoriaChip`].
//!
//! Sin la `Caja` de `lib.rs` (en la máquina entera no hay bibliotecas nativas): su estado va aparte, en [`MAQUINA`].
//! Las horas que recibe son las de la máquina (las de `maquina.c`: los ciclos del 68k más lo saltado en `STOP`); los
//! chips cuentan desde la hora del encendido o del último `RESET`.
//!
//! M5: con la ventana (`caja_maquina_ventana`, `maquina_ventana.rs`), cada campo acabado de Denise va a la imagen de la
//! ventana, y al volver de cada llamada a los chips se presenta y se lleva el ritmo (`Maquina::tras_chips`).

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::ffi::{CStr, c_char};

use caja_chips::denise::{ALTO, ANCHO};
use caja_chips::disquetera::{Disco, Disquetera};
use caja_chips::{Chips, MemoriaChip};

use crate::chips::CajaPlazo;
use crate::maquina_ventana::{self, VentanaMaquina};

/// M2: la imagen de Denise, para guardar cuadros como PNG (`--captura N fichero.png`). Solo existe si se pide alguna
/// captura: sin ella, Denise no pinta (va más deprisa).
struct Video {
    /// El cuadro en curso (las líneas llegan según acaban).
    cuadro: Vec<u32>,
    /// Los cuadros acabados desde el encendido (los `RESET` no cuentan de nuevo).
    cuadros: u64,
    /// Lo que falta por guardar: el número del cuadro (1 es el primero acabado) y el fichero.
    pedidas: Vec<(u64, String)>,
    /// Las guardadas y las que fallaron.
    hechas: u32,
    fallidas: u32,
    /// La huella de la última captura: FNV-1a de 64 bits de los bytes R, G, B de cada píxel, fila a fila.
    huella: u64,
    /// M3: si el cuadro de la última captura era largo (313 líneas, `LOF`): con entrelazado, qué campo es.
    larga: bool,
    /// M5: la ventana del compositor, si se abrió, y si hay un campo nuevo en ella sin presentar.
    ventana: Option<VentanaMaquina>,
    listo: bool,
}

impl Video {
    fn nuevo() -> Video {
        Video {
            cuadro: vec![0; ANCHO * ALTO],
            cuadros: 0,
            pedidas: Vec::new(),
            hechas: 0,
            fallidas: 0,
            huella: 0,
            larga: false,
            ventana: None,
            listo: false,
        }
    }
}

/// La huella de una imagen: FNV-1a de 64 bits de los bytes R, G, B de cada píxel, fila a fila. Para comparar con la
/// de otra captura sin guardar la imagen (`caja/pruebas_linux/maquina_pantalla.sh`).
fn huella(pix: &[u32]) -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    for &p in pix {
        for b in [(p >> 16) as u8, (p >> 8) as u8, p as u8] {
            h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3);
        }
    }
    h
}

/// La chip RAM, vista por los chips: palabras en el orden del 68k (big-endian), como la tiene el 68k. Y la imagen, si
/// se pide.
struct Ram {
    mem: &'static mut [u8],
    video: Option<Video>,
    /// N1: lo que ha escrito el DMA del disco desde la última vez que se preguntó (`caja_maquina_dma`): desde, hasta.
    dma: Option<(u32, u32)>,
}

impl MemoriaChip for Ram {
    fn leer_palabra(&mut self, dir: u32) -> u16 {
        let d = dir as usize & !1;
        match self.mem.get(d..d + 2) {
            Some(p) => u16::from_be_bytes([p[0], p[1]]),
            None => 0,
        }
    }

    fn escribir_palabra(&mut self, dir: u32, valor: u16) {
        let d = dir as usize & !1;
        if let Some(p) = self.mem.get_mut(d..d + 2) {
            p.copy_from_slice(&valor.to_be_bytes());
        }
    }

    fn escrito_por_dma(&mut self, dir: u32, largo: u32) {
        let fin = dir.saturating_add(largo);
        self.dma = Some(self.dma.map_or((dir, fin), |(a, b)| (a.min(dir), b.max(fin))));
    }

    fn quiere_video(&self) -> bool {
        self.video.is_some()
    }

    fn linea_de_video(&mut self, fila: usize, pixeles: &[u32]) {
        if let Some(v) = &mut self.video {
            if let Some(f) = v.cuadro.get_mut(fila * ANCHO..(fila + 1) * ANCHO) {
                f.copy_from_slice(pixeles);
            }
        }
    }

    fn cuadro_de_video(&mut self, largo: bool) {
        let Some(v) = &mut self.video else { return };
        v.cuadros += 1;
        // M5: el campo, a la imagen de la ventana; se presenta al volver de los chips (`tras_chips`, con la hora).
        if let Some(w) = &mut v.ventana {
            w.campo(&v.cuadro, largo);
            v.listo = true;
        }
        let n = v.cuadros;
        while let Some(i) = v.pedidas.iter().position(|(c, _)| *c == n) {
            let (_, ruta) = v.pedidas.swap_remove(i);
            v.huella = huella(&v.cuadro);
            v.larga = largo;
            // M4b: sin fichero (`--huellas`), solo la huella.
            if ruta.is_empty() || guardar(&ruta, &png(ANCHO, ALTO, &v.cuadro)) {
                v.hechas += 1;
            } else {
                v.fallidas += 1;
            }
        }
    }
}

/// Un PNG de `ancho` x `alto` píxeles `0x00RRGGBB` (RGB de 8 bits, sin entrelazar). Sin comprimir: el zlib lleva
/// bloques "stored" de deflate (RFC 1950, 1951 y la especificación de PNG); 752 x 286 son unos 650 KB.
fn png(ancho: usize, alto: usize, pix: &[u32]) -> Vec<u8> {
    let mut crudo = Vec::with_capacity(alto * (1 + 3 * ancho));
    for fila in pix.chunks(ancho).take(alto) {
        crudo.push(0); // sin filtro
        for &p in fila {
            crudo.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut trozos = crudo.chunks(0xFFFF).peekable();
    while let Some(t) = trozos.next() {
        z.push(u8::from(trozos.peek().is_none()));
        let n = t.len() as u16;
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(t);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &crudo {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&(b << 16 | a).to_be_bytes());

    let mut f = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut cabecera = Vec::new();
    cabecera.extend_from_slice(&(ancho as u32).to_be_bytes());
    cabecera.extend_from_slice(&(alto as u32).to_be_bytes());
    cabecera.extend_from_slice(&[8, 2, 0, 0, 0]);
    trozo_png(&mut f, b"IHDR", &cabecera);
    trozo_png(&mut f, b"IDAT", &z);
    trozo_png(&mut f, b"IEND", &[]);
    f
}

fn trozo_png(f: &mut Vec<u8>, tipo: &[u8; 4], datos: &[u8]) {
    f.extend_from_slice(&(datos.len() as u32).to_be_bytes());
    let desde = f.len();
    f.extend_from_slice(tipo);
    f.extend_from_slice(datos);
    let mut crc = !0u32;
    for &x in &f[desde..] {
        crc ^= u32::from(x);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { crc >> 1 ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    f.extend_from_slice(&(!crc).to_be_bytes());
}

/// Escribe `datos` en el fichero `ruta` (lo crea o lo vacía). Solo en la caja de Linux.
#[cfg(not(feature = "dashos"))]
fn guardar(ruta: &str, datos: &[u8]) -> bool {
    use crate::sys;
    const O_WRONLY: u32 = 1;
    const O_TRUNC: u32 = 0o1000;
    let Some(c) = sys::Camino::de(ruta) else { return false };
    let Ok(fd) = sys::openat(sys::AT_FDCWD, &c, O_WRONLY | sys::O_CREAT | O_TRUNC, 0o644) else { return false };
    let mut hecho = 0;
    while hecho < datos.len() {
        match sys::pwrite(fd, &datos[hecho..], hecho as u64) {
            Ok(n) if n > 0 => hecho += n,
            _ => break,
        }
    }
    sys::close(fd);
    hecho == datos.len()
}

#[cfg(feature = "dashos")]
fn guardar(_ruta: &str, _datos: &[u8]) -> bool {
    false
}

struct Maquina {
    chips: Chips,
    /// La hora de la máquina en que los chips tenían la suya a 0 (el encendido o el último `RESET`).
    origen: u64,
    ram: Ram,
}

impl Maquina {
    fn hora(&self, maquina: u64) -> u64 {
        maquina.saturating_sub(self.origen)
    }

    /// M5: tras cada llamada a los chips, si acabó un campo, a la ventana y al ritmo (con la hora de la máquina).
    fn tras_chips(&mut self, hora: u64) {
        let Some(v) = &mut self.ram.video else { return };
        if !core::mem::take(&mut v.listo) {
            return;
        }
        if let Some(w) = &mut v.ventana {
            w.presentar();
            w.ritmo(hora);
        }
    }
}

struct Celda(UnsafeCell<Option<Maquina>>);
// SEGURIDAD: solo la usa el hilo de la máquina (maquina.c y las funciones del anfitrión que RelevoJIT llama en ese
// mismo hilo, nunca anidadas entre sí). Cada función toma la referencia una vez y no la guarda.
unsafe impl Sync for Celda {}
static MAQUINA: Celda = Celda(UnsafeCell::new(None));

fn maquina() -> Option<&'static mut Maquina> {
    // SEGURIDAD: ver `Celda`.
    unsafe { (*MAQUINA.0.get()).as_mut() }
}

/// Enciende los chips de la máquina, con su hora 0 en `hora` y la chip RAM en `[ram, ram + largo)`. DF0, conectada y
/// sin disco.
///
/// # Safety
/// `[ram, ram + largo)` es memoria proyectada para leer y escribir, para siempre, y solo la tocan el 68k (en este mismo
/// hilo) y estos chips.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_maquina_encender(ram: *mut u8, largo: usize, hora: u64) {
    // SEGURIDAD: lo que pide la función (arriba). El 68k corre en este hilo y no a la vez que los chips: nadie más
    // escribe en la chip RAM mientras vive la referencia de cada acceso.
    let ram = unsafe { core::slice::from_raw_parts_mut(ram, largo) };
    let mut chips = Chips::nuevo();
    chips.poner_df0(Some(Disquetera::interna()));
    // SEGURIDAD: ver `Celda`; aquí se pone el valor.
    unsafe {
        *MAQUINA.0.get() = Some(Maquina { chips, origen: hora, ram: Ram { mem: ram, video: None, dma: None } });
    }
}

/// `RESET`: los chips y los CIA vuelven a como al encender, con su hora 0 en `hora`. DF0 sigue como estaba (la
/// unidad no se reinicia; el cabezal no se mueve).
#[unsafe(no_mangle)]
pub extern "C" fn caja_maquina_reiniciar(hora: u64) {
    let Some(m) = maquina() else { return };
    let df0 = m.chips.quitar_df0();
    m.chips = Chips::nuevo();
    m.chips.poner_df0(df0);
    m.origen = hora;
}

/// N1: mete en DF0 el disco del ADF `[adf, adf + largo)` (se copia). 0 si se metió; -1 si no mide lo que un ADF de
/// un disco DD (901 120 bytes).
///
/// # Safety
/// `[adf, adf + largo)` se puede leer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_maquina_df0(adf: *const u8, largo: usize) -> i32 {
    let Some(m) = maquina() else { return -1 };
    // SEGURIDAD: lo que pide la función.
    let adf = unsafe { core::slice::from_raw_parts(adf, largo) };
    let Some(d) = Disco::de_adf(adf) else { return -1 };
    if m.chips.meter_disco(d).is_err() { -1 } else { 0 }
}

/// N1: lo que ha escrito el DMA del disco en la chip RAM desde la última vez, en `*desde` y `*largo`; 1 si hay algo
/// (y lo olvida), 0 si no. Para que el JIT del 68k olvide lo traducido de ahí.
///
/// # Safety
/// `desde` y `largo` son válidos para escribir un `u32`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_maquina_dma(desde: *mut u32, largo: *mut u32) -> i32 {
    let Some((a, b)) = maquina().and_then(|m| m.ram.dma.take()) else { return 0 };
    // SEGURIDAD: lo que pide la función.
    unsafe {
        desde.write(a);
        largo.write(b - a);
    }
    1
}

/// Un acceso de lectura del 68k a los chips: `tam` bytes (1, 2 o 4) en `dir` (ya en `$BFxxxx` o `$DFFxxx`), a la hora
/// `hora` de la máquina. El valor, en el orden del 68k.
#[unsafe(no_mangle)]
pub extern "C" fn caja_maquina_leer(dir: u32, tam: u32, hora: u64) -> u32 {
    let Some(m) = maquina() else { return 0 };
    let h = m.hora(hora);
    let v = m.chips.leer_con(dir, u8::try_from(tam).unwrap_or(0), h, &mut m.ram);
    m.tras_chips(hora);
    v
}

/// Un acceso de escritura del 68k a los chips.
#[unsafe(no_mangle)]
pub extern "C" fn caja_maquina_escribir(dir: u32, valor: u32, tam: u32, hora: u64) {
    let Some(m) = maquina() else { return };
    let h = m.hora(hora);
    m.chips.escribir_con(dir, valor, u8::try_from(tam).unwrap_or(0), h, &mut m.ram);
    m.tras_chips(hora);
}

/// Pone los chips al día hasta `hora` y dice el nivel que piden y la hora (de la máquina) del siguiente suceso.
#[unsafe(no_mangle)]
pub extern "C" fn caja_maquina_plazo(hora: u64) -> CajaPlazo {
    let Some(m) = maquina() else { return CajaPlazo { siguiente: u64::MAX, ipl: 0 } };
    let h = m.hora(hora);
    let p = m.chips.plazo_con(h, &mut m.ram);
    m.tras_chips(hora);
    CajaPlazo { siguiente: p.siguiente.saturating_add(m.origen), ipl: u32::from(p.ipl) }
}

/// M2: guarda como PNG en `ruta` la imagen de Denise del cuadro `cuadro` (1 es el primero que acaba tras el encendido).
/// Con `ruta` vacía (M4b, `--huellas`), solo su huella. Enciende la imagen si no lo estaba. Se llama tras `caja_maquina_encender`, antes de correr. 0 si se apuntó.
///
/// # Safety
/// `ruta` es una cadena de C terminada en 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_maquina_captura(cuadro: u64, ruta: *const c_char) -> i32 {
    let Some(m) = maquina() else { return -1 };
    // SEGURIDAD: lo que pide la función.
    let Ok(ruta) = unsafe { CStr::from_ptr(ruta) }.to_str() else { return -1 };
    let v = m.ram.video.get_or_insert_with(Video::nuevo);
    v.pedidas.push((cuadro, String::from(ruta)));
    0
}

/// M2: escribe `[datos, datos + largo)` en el fichero `ruta` (para `--volcado`, la chip RAM al acabar). 0 si fue bien.
///
/// # Safety
/// `ruta` es una cadena de C terminada en 0 y `[datos, datos + largo)` se puede leer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_maquina_guardar(ruta: *const c_char, datos: *const u8, largo: usize) -> i32 {
    // SEGURIDAD: lo que pide la función.
    let Ok(ruta) = unsafe { CStr::from_ptr(ruta) }.to_str() else { return -1 };
    // SEGURIDAD: lo que pide la función.
    let datos = unsafe { core::slice::from_raw_parts(datos, largo) };
    if guardar(ruta, datos) { 0 } else { -1 }
}

/// M3: saca en `[buf, buf + largo)` los bytes que han salido por el puerto serie. Dice cuántos.
///
/// # Safety
/// `[buf, buf + largo)` se puede escribir.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_maquina_serie(buf: *mut u8, largo: usize) -> usize {
    let Some(m) = maquina() else { return 0 };
    // SEGURIDAD: lo que pide la función.
    let buf = unsafe { core::slice::from_raw_parts_mut(buf, largo) };
    m.chips.serie(buf)
}

/// Lo que mira `maquina.c` tras cada acceso (para `OVL` y para la traza).
#[repr(C)]
pub struct EstadoMaquina {
    /// Accesos a registros de los chips o de los CIA que no se imitan, desde el encendido o el último `RESET`.
    pub nadie: u64,
    /// Cuántos pasos ha dado el cabezal de DF0.
    pub df0_pasos: u64,
    /// La última de esas direcciones.
    pub ultimo_nadie: u32,
    /// `OVL` (CIA-A, PA0): la ROM tapa la chip RAM en 0.
    pub ovl: u32,
    /// `COLOR00`, en 12 bits.
    pub color00: u32,
    /// El LED de encendido.
    pub led: u32,
    /// El cilindro de DF0 y su motor.
    pub df0_cilindro: u32,
    pub df0_motor: u32,
    /// `COLOR01` a `COLOR03` y `BPLCON0` (para el resumen del final).
    pub colores: [u32; 3],
    pub bplcon0: u32,
    /// M2: los cuadros de la imagen acabados (0 sin capturas pedidas), y las capturas guardadas y fallidas.
    pub cuadros: u64,
    pub capturas: u32,
    pub capturas_fallidas: u32,
    /// La huella de la última captura (ver `huella`).
    pub huella: u64,
    /// M3: el cuadro de la última captura era largo (`LOF`).
    pub captura_larga: u32,
    /// N1: hay disco en DF0, cuántos DMA del disco han acabado (`DSKBLK`), cuántas palabras han ido a la chip RAM y
    /// cuántas vueltas ha dado el disco.
    pub df0_disco: u32,
    pub df0_bloques: u64,
    pub df0_palabras: u64,
    pub df0_vueltas: u64,
}

/// El estado de la máquina en `*e`.
///
/// # Safety
/// `e` es válido para escribir un [`EstadoMaquina`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_maquina_estado(e: *mut EstadoMaquina) {
    let Some(m) = maquina() else { return };
    let c = &m.chips;
    let (cil, motor, pasos) = c.df0().map_or((0, false, 0), |d| (d.cilindro(), d.motor(), d.pasos));
    let v = EstadoMaquina {
        nadie: c.accesos_a_nadie,
        df0_pasos: pasos,
        ultimo_nadie: c.ultimo_a_nadie,
        ovl: u32::from(c.ovl()),
        color00: u32::from(c.color(0)),
        led: u32::from(c.led()),
        df0_cilindro: u32::from(cil),
        df0_motor: u32::from(motor),
        colores: [1, 2, 3].map(|n| u32::from(c.color(n))),
        bplcon0: u32::from(c.bplcon()[0]),
        cuadros: m.ram.video.as_ref().map_or(0, |v| v.cuadros),
        capturas: m.ram.video.as_ref().map_or(0, |v| v.hechas),
        capturas_fallidas: m.ram.video.as_ref().map_or(0, |v| v.fallidas),
        huella: m.ram.video.as_ref().map_or(0, |v| v.huella),
        captura_larga: m.ram.video.as_ref().map_or(0, |v| u32::from(v.larga)),
        df0_disco: u32::from(c.df0().is_some_and(Disquetera::con_disco)),
        df0_bloques: c.disco().bloques,
        df0_palabras: c.disco().palabras,
        df0_vueltas: c.df0().map_or(0, |d| d.vueltas),
    };
    // SEGURIDAD: lo que pide la función.
    unsafe { e.write(v) };
}

/// M5: la ventana del compositor (`maquina_ventana.rs`), con su título. `llave`: el canal "ventanas" en DashOS (en
/// Linux no cuenta: el compositor de la sesión). Enciende la imagen de Denise. Se llama tras `caja_maquina_encender`.
/// 0 si se abrió.
#[unsafe(no_mangle)]
pub extern "C" fn caja_maquina_ventana(llave: u32) -> i32 {
    let Some(m) = maquina() else { return -1 };
    let Some(w) = VentanaMaquina::abrir(llave, "Amiga") else { return -1 };
    m.ram.video.get_or_insert_with(Video::nuevo).ventana = Some(w);
    0
}

/// Lo que dice `caja_maquina_ventana_estado`.
#[repr(C)]
pub struct EstadoVentana {
    /// Cuadros dados al compositor, cuadros sin búfer libre y lo dormido para ir a la hora del Amiga (µs).
    pub presentados: u64,
    pub saltados: u64,
    pub dormido_us: u64,
    /// Las huellas de lo que se ve (tras `caja_maquina_ventana_final`): las filas pares y las impares de la imagen.
    pub huella_pares: u64,
    pub huella_impares: u64,
    /// 0 sin ventana, 1 abierta, 2 cerrada por el usuario, 3 sin conexión con el compositor.
    pub abierta: u32,
    pub con_barra: u32,
    pub entrelazada: u32,
    /// El búfer y la imagen dentro de él (en `x_imagen`, arriba del todo).
    pub ancho: u32,
    pub alto: u32,
    pub x_imagen: u32,
}

/// El estado de la ventana en `*e`.
///
/// # Safety
/// `e` es válido para escribir un [`EstadoVentana`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn caja_maquina_ventana_estado(e: *mut EstadoVentana) {
    let w = maquina().and_then(|m| m.ram.video.as_ref()).and_then(|v| v.ventana.as_ref());
    let (pares, impares) = w.map_or((0, 0), |w| w.huellas());
    let v = EstadoVentana {
        presentados: w.map_or(0, |w| w.presentados),
        saltados: w.map_or(0, |w| w.saltados),
        dormido_us: w.map_or(0, |w| w.dormido_us),
        huella_pares: pares,
        huella_impares: impares,
        abierta: w.map_or(0, |w| if w.cerrada { 2 } else if !w.conectada { 3 } else { 1 }),
        con_barra: w.map_or(0, |w| u32::from(w.con_barra)),
        entrelazada: w.map_or(0, |w| u32::from(w.entrelazada)),
        ancho: maquina_ventana::ANCHO_BUFER as u32,
        alto: maquina_ventana::ALTO_BUFER as u32,
        x_imagen: maquina_ventana::MARGEN as u32,
    };
    // SEGURIDAD: lo que pide la función.
    unsafe { e.write(v) };
}

/// M5: al acabar la corrida, la imagen de ahora en la ventana (espera a un búfer libre). 0 si se ve.
#[unsafe(no_mangle)]
pub extern "C" fn caja_maquina_ventana_final() -> i32 {
    let w = maquina().and_then(|m| m.ram.video.as_mut()).and_then(|v| v.ventana.as_mut());
    if w.is_some_and(|w| w.final_()) { 0 } else { -1 }
}

/// M5: deja la ventana abierta con lo último hasta que el usuario la cierre (o se pierda el compositor).
#[unsafe(no_mangle)]
pub extern "C" fn caja_maquina_ventana_esperar() {
    if let Some(w) = maquina().and_then(|m| m.ram.video.as_mut()).and_then(|v| v.ventana.as_mut()) {
        w.esperar();
    }
}
