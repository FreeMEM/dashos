//! K2 (`docs/CHIPS_LOOP.md`): los chips del Amiga (`caja/chips`: los dos CIA, Agnus, Paula...) para el motor 68k. El
//! motor captura los accesos del 68k a `$BF0000`-`$BFFFFF` y `$DF0000`-`$DFFFFF` y llama aquí (`caja_chip_leer`,
//! `caja_chip_escribir`, en `../motor.h`) con la hora en ciclos de 68000 (`motor_ciclos`).
//!
//! Hay dos formas de tenerlos encendidos:
//! - **Las pruebas de los chips** (`caja.c`, `caja_chips_poner`): para un programa, con la hora del motor. Unos chips
//!   como los deja el arranque del Kickstart (`Chips::tras_el_arranque`), con su hora 0 en la hora del motor de ese
//!   momento. K8: [`caja_chips_plazo`] da al motor el nivel que piden y la hora del siguiente suceso, para su
//!   contador hacia atrás; el nivel no se entrega.
//! - **M6, el modo mixto**: un programa que usa el sistema y toca el hardware (un reproductor de módulos). Se
//!   encienden solos, la primera vez que el programa toca los chips (el motor llama a [`caja_chips_mixto`]) o pide
//!   algo que los necesita (`AddICRVector`, `AddIntServer`, `SetIntVector`), y se apagan al acabar el programa. La
//!   hora es la **real** (la del reloj del sistema, en ciclos de 68000), no la del motor: un JIT corre el 68k mucho
//!   más deprisa que un 68000, y el programa pasa la mayor parte del tiempo esperando dentro de exec, donde el motor
//!   no cuenta; un temporizador del CIA tiene que llegar a su hora de verdad (el tempo de la música). Con eso no hay
//!   plazo para el motor: el reloj de la caja (`reloj_turnos` en `caja.c`) mira [`caja_chips_reloj`] y, cuando llega
//!   el siguiente suceso, levanta la interrupción de nivel 6 de la caja. Una escritura que deja un nivel pedido
//!   (`INTENA`, `INTREQ`...), también. La caja atiende los niveles en [`atender`] (desde cada llamada nativa, su
//!   espera y esa interrupción), con exec nativo: los servidores de `AddIntServer`, los manejadores de
//!   `SetIntVector` (`interrupciones.rs`) y los vectores de `cia.resource` (`cia.rs`). El nivel de los chips nunca
//!   llega a los vectores del 68k: la caja solo le da el 6, el suyo. El DMA de Paula y del Blitter lee y escribe la
//!   memoria del 68k (la "chip" de la caja llega a 2 MB: sus punteros, con 2 MB; nunca escribe en la página 0), con el
//!   DMA del Blitter encendido y el del Copper apagado; la salida de Paula va a la de sonido de la caja (`sonido` de
//!   `caja/sonido`, como un canal más de la mezcla).
//!
//! M6: **el pie de la ROM** (`$F80000`-`$FFFFFF`, lo pide amiga-en-linux: Directory Opus lee `$FFFFEC`). Sin la ROM
//! (`AGENTS.md`, regla 2), [`caja_chip_leer`] contesta con un pie sintético, con los chips encendidos o no:
//! `$00080000` en `$FFFFEC` (el tamaño) y 40.68 en `$F8000C` (la versión y la revisión, dos palabras); lo demás, 0.
//! Los dos valores, medidos en FS-UAE con el Kickstart 40.68 del usuario (`caja/pruebas68k/mixto.c`). Las escrituras
//! no llegan aquí: el motor las da al Enforcer.
//!
//! M6b: **el reloj** (`$DC0000`-`$DCFFFF`): HippoPlayer lee ahí para la semilla de su orden al azar, y sin nada caía
//! (error de bus). Se contesta como un Amiga sin reloj ([`reloj`]), con los chips encendidos o no; lo escrito se pierde.
//!
//! M6c: **los botones del ratón**, para los programas que los leen del hardware (ProTracker 4.1): en cada lectura del
//! modo mixto, los chips toman los de intuition (`CajaGrafica::botones_raton`, tal como llegan del compositor, aunque un
//! manejador de input.device se coma el evento): el izquierdo en el bit 6 del `PRA` del CIA-A (`$BFE001`), el derecho y
//! el central en `POTGOR` (`$DFF016`, bits 10 y 8), a 0 al pulsar (`Chips::raton`). Con los chips apagados, el motor
//! los enciende en el primer acceso ([`caja_chips_mixto`]) y la lectura llega aquí igual.
//!
//! El estado va en la `Caja` (`lib.rs`), y lo toman y lo sueltan en cada acceso, como las funciones nativas. El motor
//! llama desde el hilo de la caja, con el 68k en marcha, cuando ninguna función de Rust tiene la `Caja` tomada (ver
//! `Celda`). Desde un trampolín de Emu68 (K7) no se tocan los registros de la FPU: esto es Rust softfloat, y la hora
//! real en ARM sale del contador del sistema sin pasar por C.

use alloc::boxed::Box;
use alloc::format;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};

use caja_chips::{Chips, MemoriaChip};
use caja_exec::{Memoria, Registros};

use crate::interrupciones::{INTB_EXTER, INTB_PORTS, Interrupciones};
use crate::memoria::MemoriaCaja;
use crate::{ANIDADA_ACABADO, Caja, caja, di, ejecutar_68k};

/// Los ciclos de 68000 PAL por segundo.
const RELOJ_CPU: u64 = 7_093_790;
/// El pie de la ROM: desde dónde, y lo que no es 0.
const PIE_DESDE: u32 = 0x00F8_0000;
const PIE_HASTA: u32 = 0x0100_0000;
const PIE: [(u32, u32); 2] = [(0x00FF_FFEC, 0x0008_0000), (0x00F8_000C, (40 << 16) | 68)];
/// M6b: la página del reloj (`HUECOS` en `memoria.rs`).
const RELOJ_DESDE: u32 = 0x00DC_0000;
const RELOJ_HASTA: u32 = 0x00DD_0000;
/// Los registros que usa la caja (Hardware Reference Manual).
const INTENAR: u32 = 0x00DF_F01C;
const INTREQR: u32 = 0x00DF_F01E;
const INTENA: u32 = 0x00DF_F09A;
const INTREQ: u32 = 0x00DF_F09C;
const ICR: [u32; 2] = [0x00BF_ED01, 0x00BF_DD00];
/// La "chip" de la caja llega hasta los 2 MB (`CHIP` en `caja.h`): los punteros de Paula, con 21 bits.
const MASCARA_CHIP_CAJA: u32 = 0x001F_FFFE;
/// Donde empieza la RAM del 68k (`M68K_RAM` en `caja.h`): el DMA no escribe por debajo.
const RAM_68K: u32 = 0x0010_0000;
const DMACON: u32 = 0x00DF_F096;
/// La salida de Paula, a la frecuencia de la mezcla de la caja.
const MUESTRAS: usize = 2048;

unsafe extern "C" {
    fn motor_interrumpir();
    fn motor_chips(modo: i32) -> i32;
}

/// La hora real en ciclos de 68000, desde un origen cualquiera (siempre crece). En ARM, del contador del sistema
/// (`cntvct_el0`, que DashOS y Linux dejan leer desde el modo de usuario).
#[cfg(target_arch = "aarch64")]
fn ciclos_reales() -> u64 {
    let (t, f): (u64, u64);
    // SEGURIDAD: solo lee dos registros del sistema que se pueden leer desde EL0; no toca memoria ni la FPU.
    unsafe { core::arch::asm!("isb", "mrs {t}, cntvct_el0", "mrs {f}, cntfrq_el0", t = out(reg) t, f = out(reg) f) };
    if f == 0 {
        return 0;
    }
    (t / f) * RELOJ_CPU + (t % f) * RELOJ_CPU / f
}

#[cfg(not(target_arch = "aarch64"))]
fn ciclos_reales() -> u64 {
    let us = crate::plataforma::ahora_us();
    (us / 1_000_000) * RELOJ_CPU + (us % 1_000_000) * RELOJ_CPU / 1_000_000
}

/// M6: cuándo (en `ciclos_reales`) llega el siguiente suceso de los chips del modo mixto; `u64::MAX`, ninguno. Lo mira
/// el reloj de la caja (otro hilo) con [`caja_chips_reloj`].
static AVISO: AtomicU64 = AtomicU64::new(u64::MAX);
/// M6: lo que dio el modo mixto la última vez que se apagó (las interrupciones y los cuadros de Paula con sonido), para
/// las pruebas de la caja.
static CUENTAS: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// M6, para las pruebas de la caja de DashOS: la salida de Paula se cuenta pero no va a la mezcla (la grabación del
/// sonido de `arranque-virt` solo espera los tonos de su prueba). La salida de verdad se prueba en Linux (`mixto.sh`).
static MUDO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// M6: la salida de Paula del modo mixto, a la mezcla (0) o solo contada (distinto de 0), para las pruebas.
#[unsafe(no_mangle)]
pub extern "C" fn caja_chips_mudo(si: i32) {
    MUDO.store(si != 0, Ordering::Relaxed);
}

/// M6: lo que dio el modo mixto la última vez que se apagó: las interrupciones al programa y los cuadros de Paula con
/// sonido.
#[unsafe(no_mangle)]
pub extern "C" fn caja_chips_mixto_cuentas(c: &mut [u64; 2]) {
    for (i, x) in c.iter_mut().enumerate() {
        *x = CUENTAS[i].load(Ordering::Relaxed);
    }
}

/// La chip RAM de los chips en el modo mixto: la memoria del 68k.
struct MemChip<'a>(&'a mut MemoriaCaja);

impl MemoriaChip for MemChip<'_> {
    fn leer_palabra(&mut self, dir: u32) -> u16 {
        self.0.leer16(dir).unwrap_or(0)
    }
    fn escribir_palabra(&mut self, dir: u32, valor: u16) {
        // Nunca en la página 0 (su proyección de escribir guarda ExecBase): solo en la RAM del 68k.
        if dir >= RAM_68K {
            let _ = self.0.escribir16(dir, valor);
        }
    }
}

/// Los chips encendidos y la hora en que se encendieron.
pub(crate) struct Encendidos {
    chips: Box<Chips>,
    origen: u64,
    /// M6: el modo mixto (la hora real; ver arriba).
    mixto: bool,
    /// M6: la salida de Paula, y cuántos cuadros con sonido dio (para las pruebas).
    muestras: Vec<i16>,
    cuadros_con_sonido: u64,
}

impl Encendidos {
    /// La hora de los chips: la del motor `motor` (pruebas) o la real (modo mixto), desde el encendido.
    fn hora(&self, motor: u64) -> u64 {
        if self.mixto { ciclos_reales().saturating_sub(self.origen) } else { motor.saturating_sub(self.origen) }
    }
}

/// Unos chips como los deja el arranque, guardados para el modo mixto: se encienden también desde el manejador de
/// fallos de Emu68, con una pila de 64 KB en la que no caben dos copias de `Chips` (unos 19 KB cada una).
pub(crate) fn preparados() -> Option<Box<Chips>> {
    Some(Box::new(Chips::tras_el_arranque()))
}

/// Enciende los chips (`encendidos` distinto de 0), con su hora 0 en `hora` (la del motor), o los apaga. Al apagarlos
/// devuelve cuántos accesos fueron a direcciones donde no hay nada que se imite (`Chips::accesos_a_nadie`); si no, 0.
/// Son los de las pruebas de los chips (`caja.c`).
#[unsafe(no_mangle)]
pub extern "C" fn caja_chips_poner(encendidos: i32, hora: u64) -> u32 {
    let Some(c) = caja() else { return 0 };
    let nadie = c.chips.as_ref().map_or(0, |e| e.chips.accesos_a_nadie);
    c.chips = (encendidos != 0).then(|| Encendidos {
        chips: Box::new(Chips::tras_el_arranque()),
        origen: hora,
        mixto: false,
        muestras: Vec::new(),
        cuadros_con_sonido: 0,
    });
    if encendidos != 0 { 0 } else { u32::try_from(nadie).unwrap_or(u32::MAX) }
}

/// M6: enciende los chips en el modo mixto si no lo están (desde una función nativa: también se lo dice al motor).
/// Falso si no se puede (están los de una prueba).
pub(crate) fn encender_mixto(c: &mut Caja) -> bool {
    if let Some(e) = &c.chips {
        return e.mixto;
    }
    poner_mixto(c);
    // SEGURIDAD: una función del motor que, con el modo 2, solo cambia su estado (no vuelve a llamar aquí).
    unsafe { motor_chips(2) };
    true
}

/// Los chips del modo mixto, encendidos: los preparados, con la salida de Paula, los punteros de 2 MB, `INTENA` con
/// `PORTS` y `EXTER` (los de los CIA, como exec en el Amiga) y las máscaras de `cia.resource` en los `ICR`.
fn poner_mixto(c: &mut Caja) {
    let mut chips = c.chips_listos.take().unwrap_or_else(|| Box::new(Chips::tras_el_arranque()));
    chips.poner_mascara_chip(MASCARA_CHIP_CAJA);
    chips.sonido(caja_sonido::FRECUENCIA, true);
    chips.escribir(INTENA, 0xC000 | 1 << INTB_PORTS | 1 << INTB_EXTER, 2, 0);
    // El DMA del Blitter encendido, como lo deja el sistema (un programa que lo usa espera a BBUSY); el del Copper, no:
    // no hay lista suya en la caja nativa.
    chips.escribir(DMACON, 0x8000 | 0x0200 | 0x0040, 2, 0);
    let mut e = Encendidos { chips, origen: ciclos_reales(), mixto: true, muestras: vec![0; 2 * MUESTRAS], cuadros_con_sonido: 0 };
    for cia in 0..2 {
        mascara_icr(&mut e, cia, c.cias.mascara[cia]);
    }
    c.chips = Some(e);
}

/// La máscara `m` en el `ICR` del CIA `cia` (A 0, B 1).
fn mascara_icr(e: &mut Encendidos, cia: usize, m: u8) {
    let h = e.hora(0);
    e.chips.escribir(ICR[cia], 0x1F, 1, h);
    if m != 0 {
        e.chips.escribir(ICR[cia], 0x80 | u32::from(m & 0x1F), 1, h);
    }
}

/// M6: tras una función de `cia.resource` que cambia sus máscaras: los chips, encendidos, y las máscaras en los CIA.
pub(crate) fn tras_cia(c: &mut Caja, despues: crate::cia::Despues) {
    use crate::cia::Despues;
    if despues == Despues::Nada || !encender_mixto(c) {
        return;
    }
    let mascaras = c.cias.mascara;
    let Some(e) = c.chips.as_mut() else { return };
    match despues {
        Despues::Pedir(cia) => {
            let h = e.hora(0);
            let bit = if cia == 0 { INTB_PORTS } else { INTB_EXTER };
            e.chips.escribir(INTREQ, 0x8000 | 1 << bit, 2, h);
            // SEGURIDAD: guarda un entero en el estado del motor.
            unsafe { motor_interrumpir() };
        }
        _ => {
            for (cia, m) in mascaras.into_iter().enumerate() {
                mascara_icr(e, cia, m);
            }
        }
    }
}

/// M6: tras `AddIntServer` o `SetIntVector`: los chips, encendidos, y el bit del servidor nuevo en `INTENA`.
pub(crate) fn tras_interrupciones(c: &mut Caja, habilitar: u16) {
    if !encender_mixto(c) || habilitar == 0 {
        return;
    }
    if let Some(e) = c.chips.as_mut() {
        let h = e.hora(0);
        e.chips.escribir(INTENA, 0x8000 | u32::from(habilitar), 2, h);
    }
}

/// M6: levanta la interrupción de nivel 6 de la caja (una de software pendiente: la caja la llama en ella).
pub(crate) fn levantar() {
    // SEGURIDAD: guarda un entero en el estado del motor.
    unsafe { motor_interrumpir() };
}

/// M6: el programa acabó: los chips del modo mixto se apagan (también en el motor), con lo que dieron.
pub(crate) fn al_acabar_programa(c: &mut Caja) {
    if !c.chips.as_ref().is_some_and(|e| e.mixto) {
        return;
    }
    let e = c.chips.take().unwrap();
    AVISO.store(u64::MAX, Ordering::Release);
    // SEGURIDAD: con el 68k parado (entre programas), el motor quita lo suyo de los chips; no vuelve a llamar aquí.
    unsafe { motor_chips(0) };
    di(&format!(
        "chips (modo mixto): {} interrupciones al programa ({} de los CIA), {} cuadros de Paula con sonido ({} mezclados, {} perdidos, {} perdidos en los chips), {} accesos a nadie{}",
        c.interrupciones.dadas,
        c.cias.dadas,
        e.cuadros_con_sonido,
        c.sonido.externa_mezclados(),
        c.sonido.externa_perdidos(),
        e.chips.muestras_perdidas(),
        e.chips.accesos_a_nadie,
        if e.chips.accesos_a_nadie > 0 { format!(" (el último, ${:x})", e.chips.ultimo_a_nadie) } else { alloc::string::String::new() }
    ));
    CUENTAS[0].store(c.interrupciones.dadas, Ordering::Relaxed);
    CUENTAS[1].store(e.cuadros_con_sonido, Ordering::Relaxed);
    c.interrupciones.dadas = 0;
    c.cias.dadas = 0;
    c.chips_listos = preparados();
}

/// Si los chips del modo mixto están encendidos.
pub(crate) fn mixto(c: &Caja) -> bool {
    c.chips.as_ref().is_some_and(|e| e.mixto)
}

/// M6, desde el motor: el programa toca los chips con ellos apagados. Los enciende en el modo mixto y dice 1; 0 si no
/// se puede (el motor lo trata entonces como sin chips: el Enforcer). El motor pone después lo suyo.
#[unsafe(no_mangle)]
pub extern "C" fn caja_chips_mixto() -> i32 {
    let Some(c) = caja() else { return 0 };
    if let Some(e) = &c.chips {
        return e.mixto as i32;
    }
    poner_mixto(c);
    1
}

/// El pie de la ROM: `tam` bytes en `dir`, en el orden del 68k.
fn pie(dir: u32, tam: u32) -> u32 {
    let mut v = 0u32;
    for i in 0..tam.min(4) {
        let a = dir.wrapping_add(i);
        let b = PIE.iter().find(|(d, _)| (*d..*d + 4).contains(&a)).map_or(0, |&(d, x)| (x >> (8 * (3 - (a - d)))) as u8);
        v = v << 8 | u32::from(b);
    }
    v
}

/// M6b: el reloj (`$DC0000`), como en un Amiga sin él: `$40` en las direcciones impares y 0 en las pares, lo mismo que
/// la máquina entera (`maquina_comun.c`, de lo que vAmiga dice leer en su A500). Sin error de bus: HippoPlayer lee ahí
/// cuatro palabras largas para la semilla de su orden al azar.
fn reloj(dir: u32, tam: u32) -> u32 {
    (0..tam.min(4)).fold(0, |v, i| v << 8 | if dir.wrapping_add(i) & 1 != 0 { 0x40 } else { 0 })
}

/// Un acceso de lectura del 68k a los chips: `tam` bytes (1, 2 o 4) en `dir`, a la hora `hora` del motor. El valor, en
/// el orden del 68k. Con los chips apagados (no debería llegar), 0. M6: en `$F80000`-`$FFFFFF`, el pie de la ROM; M6b:
/// en `$DC0000`-`$DCFFFF`, el reloj (los dos, con los chips encendidos o no).
#[unsafe(no_mangle)]
pub extern "C" fn caja_chip_leer(dir: u32, tam: u32, hora: u64) -> u32 {
    if (PIE_DESDE..PIE_HASTA).contains(&dir) {
        return pie(dir, tam);
    }
    if (RELOJ_DESDE..RELOJ_HASTA).contains(&dir) {
        return reloj(dir, tam);
    }
    let Some(c) = caja() else { return 0 };
    let Some(e) = c.chips.as_mut() else { return 0 };
    let h = e.hora(hora);
    let t = u8::try_from(tam).unwrap_or(0);
    if e.mixto {
        poner_botones(&mut e.chips, c.gr.botones_raton());
        e.chips.leer_con(dir, t, h, &mut MemChip(&mut c.ex.mem))
    } else {
        e.chips.leer(dir, t, h)
    }
}

/// M6c: los botones del ratón de intuition (`IEQUALIFIER_LEFTBUTTON`, `RBUTTON`, `MIDBUTTON`) en los chips.
fn poner_botones(chips: &mut Chips, calif: u16) {
    const LEFTBUTTON: u16 = 0x4000;
    const RBUTTON: u16 = 0x2000;
    const MIDBUTTON: u16 = 0x1000;
    chips.raton(calif & LEFTBUTTON != 0, calif & RBUTTON != 0, calif & MIDBUTTON != 0);
}

/// Un acceso de escritura del 68k a los chips: los `tam` bytes bajos de `valor` en `dir`, a la hora `hora` del motor.
/// Con los chips apagados, nada. En el reloj (M6b), nada.
#[unsafe(no_mangle)]
pub extern "C" fn caja_chip_escribir(dir: u32, valor: u32, tam: u32, hora: u64) {
    if (PIE_DESDE..PIE_HASTA).contains(&dir) || (RELOJ_DESDE..RELOJ_HASTA).contains(&dir) {
        return;
    }
    let Some(c) = caja() else { return };
    let Some(e) = c.chips.as_mut() else { return };
    let h = e.hora(hora);
    let t = u8::try_from(tam).unwrap_or(0);
    if e.mixto {
        e.chips.escribir_con(dir, valor, t, h, &mut MemChip(&mut c.ex.mem));
    } else {
        e.chips.escribir(dir, valor, t, h);
    }
}

/// K8: lo que da [`caja_chips_plazo`] al motor, en C (`struct caja_plazo` de `../motor.h`).
#[repr(C)]
pub struct CajaPlazo {
    /// La hora del motor en que tiene que volver (la del siguiente suceso de los chips); `u64::MAX` con los chips
    /// apagados o en el modo mixto: no vuelve.
    pub siguiente: u64,
    /// El nivel de interrupción que piden los chips (0 a 6; 0 apagados).
    pub ipl: u32,
}

/// K8: pone los chips al día hasta `hora` (la del motor) y dice el nivel que piden y cuándo volver. El motor la llama
/// al llegar a ese plazo (su contador hacia atrás) y tras escribir en los chips. M6: en el modo mixto no hay plazo;
/// apunta el siguiente suceso para el reloj de la caja y, si piden un nivel, levanta la interrupción de la caja.
#[unsafe(no_mangle)]
pub extern "C" fn caja_chips_plazo(hora: u64) -> CajaPlazo {
    let Some(c) = caja() else { return CajaPlazo { siguiente: u64::MAX, ipl: 0 } };
    let Some(e) = c.chips.as_mut() else { return CajaPlazo { siguiente: u64::MAX, ipl: 0 } };
    let h = e.hora(hora);
    if e.mixto {
        let p = e.chips.plazo_con(h, &mut MemChip(&mut c.ex.mem));
        AVISO.store(e.origen.saturating_add(p.siguiente), Ordering::Release);
        if p.ipl != 0 {
            // SEGURIDAD: guarda un entero en el estado del motor (vale también desde un trampolín).
            unsafe { motor_interrumpir() };
        }
        return CajaPlazo { siguiente: u64::MAX, ipl: u32::from(p.ipl) };
    }
    let p = e.chips.plazo(h);
    CajaPlazo { siguiente: p.siguiente.saturating_add(e.origen), ipl: u32::from(p.ipl) }
}

/// M6, para el reloj de la caja (otro hilo; solo mira [`AVISO`]): 0 si ya llegó el siguiente suceso de los chips del
/// modo mixto (y lo da por visto: la caja levanta su interrupción); si no, los µs que faltan; `u64::MAX`, ninguno.
#[unsafe(no_mangle)]
pub extern "C" fn caja_chips_reloj() -> u64 {
    let a = AVISO.load(Ordering::Acquire);
    if a == u64::MAX {
        return u64::MAX;
    }
    let ahora = ciclos_reales();
    if ahora >= a {
        let _ = AVISO.compare_exchange(a, u64::MAX, Ordering::AcqRel, Ordering::Relaxed);
        return 0;
    }
    ((a - ahora) * 1_000_000 / RELOJ_CPU).max(1)
}

/// M6: pone los chips del modo mixto al día, saca la salida de Paula hacia la mezcla y dice si piden un nivel (para
/// la espera de la caja: entonces la tarea vuelve y la caja llama a [`atender`]).
pub(crate) fn al_dia(c: &mut Caja) -> bool {
    let Some(e) = c.chips.as_mut().filter(|e| e.mixto) else { return false };
    let h = e.hora(0);
    let mut m = MemChip(&mut c.ex.mem);
    let p = e.chips.plazo_con(h, &mut m);
    AVISO.store(e.origen.saturating_add(p.siguiente), Ordering::Release);
    let n = e.chips.muestras(h, &mut m, &mut e.muestras);
    if n > 0 {
        let s = &e.muestras[..2 * n];
        let con_sonido = s.chunks(2).filter(|f| f[0] != 0 || f[1] != 0).count() as u64;
        if (con_sonido > 0 || c.sonido.externa_hay()) && !MUDO.load(Ordering::Relaxed) {
            c.sonido.externa_poner(s, crate::plataforma::ahora_us());
        }
        e.cuadros_con_sonido += con_sonido;
    }
    p.ipl != 0
}

/// Llama a las interrupciones de `llamadas` (su código, sus registros y si es de una cadena de servidores) con la
/// pila `a7`, sin atender otra por debajo. Un servidor que vuelve sin Z (D0 distinto de 0) corta la cadena. `false` si
/// el programa acabó dentro de una. Quien la llama no puede tener viva ninguna referencia de `caja()`.
fn llamar(llamadas: Vec<(u32, Registros, bool)>, a7: u32) -> bool {
    if let Some(c) = caja() {
        c.interrupciones.atendiendo = true;
    }
    for (codigo, mut r, de_cadena) in llamadas {
        r.a[7] = a7;
        let hecho = ejecutar_68k(codigo, &r, false);
        let Some(c) = caja() else { return true };
        match hecho {
            Ok(rr) => {
                c.anidadas += 1;
                if de_cadena && rr.d[0] != 0 {
                    break;
                }
            }
            Err(ANIDADA_ACABADO) => {
                c.interrupciones.atendiendo = false;
                return false;
            }
            Err(_) => c.anidadas_no += 1,
        }
    }
    if let Some(c) = caja() {
        c.interrupciones.atendiendo = false;
    }
    true
}

/// El bit de `INTREQ` que toca atender entre los de `activas` (`INTENAR` & `INTREQR`): el del nivel más alto, como el
/// 68000 (el mapa de niveles del Hardware Reference Manual); dentro de un nivel, el bit más alto.
fn elegir(activas: u16) -> Option<u32> {
    const NIVELES: [u16; 6] = [1 << 13, 1 << 12 | 1 << 11, 0x0780, 1 << 6 | 1 << 5 | 1 << 4, 1 << 3, 0x0007];
    NIVELES.iter().find(|&&m| activas & m != 0).map(|&m| 15 - (activas & m).leading_zeros())
}

/// M6: los niveles que piden los chips del modo mixto, hacia el programa, con exec nativo. Desde cada llamada nativa,
/// la espera de la caja y su interrupción de nivel 6, con la pila `a7` de quien llama. Por cada bit de `INTREQ` que
/// pide (del nivel más alto al más bajo):
/// - `EXTER` y `PORTS`: lee el `ICR` de su CIA (lo borra) y llama a los vectores de `cia.resource` de sus bits, y
///   después a los servidores de la cadena (`AddIntServer`); al acabar, borra el bit.
/// - `VERTB` y `COPER`: los servidores de su cadena, y borra el bit.
/// - Los demás: su manejador (`SetIntVector`), que tiene que borrarlo; si no lo hace, o no hay, lo borra la caja.
///
/// Y después, las interrupciones de software pendientes (`Cause`, `interrupciones.rs`), con los chips encendidos o no.
///
/// Mientras atiende, no atiende otra por debajo (el 68k de un manejador también llama a funciones nativas). `false`
/// si el programa acabó dentro de una.
pub(crate) fn atender(a7: u32) -> bool {
    for _ in 0..32 {
        let Some(c) = caja() else { return true };
        if c.interrupciones.atendiendo {
            return true;
        }
        if !(mixto(c) && al_dia(c)) {
            // Sin nivel pedido: las de software, si hay.
            let Some((codigo, r)) = c.interrupciones.siguiente_blanda(&mut c.ex) else { return true };
            if !llamar(vec![(codigo, r, false)], a7) {
                return false;
            }
            continue;
        }
        let Some(e) = c.chips.as_mut() else { return true };
        let h = e.hora(0);
        let mut m = MemChip(&mut c.ex.mem);
        let intena = e.chips.leer_con(INTENAR, 2, h, &mut m) as u16;
        let intreq = e.chips.leer_con(INTREQR, 2, h, &mut m) as u16;
        let activas = intena & intreq & 0x3FFF;
        let Some(bit) = elegir(activas) else { return true };
        let mut llamadas: Vec<(u32, Registros, bool)> = Vec::new();
        if bit == INTB_EXTER || bit == INTB_PORTS {
            let cia = if bit == INTB_PORTS { 0 } else { 1 };
            let icr = e.chips.leer_con(ICR[cia], 1, h, &mut m) as u8;
            llamadas.extend(c.cias.vencidas(&c.ex, cia, icr).into_iter().map(|(d, r)| (d, r, false)));
        }
        let cadena = Interrupciones::es_cadena(bit);
        llamadas.extend(c.interrupciones.llamadas(&c.ex, bit, activas).into_iter().map(|(d, r)| (d, r, cadena)));
        c.interrupciones.dadas += llamadas.len() as u64;
        // (Sin referencias de `caja()` a partir de aquí: ver `ejecutar_68k`.)
        if !llamar(llamadas, a7) {
            return false;
        }
        let Some(c) = caja() else { return true };
        let Some(e) = c.chips.as_mut() else { return true };
        let h = e.hora(0);
        let mut m = MemChip(&mut c.ex.mem);
        let sigue = e.chips.leer_con(INTREQR, 2, h, &mut m) as u16 & (1 << bit) != 0;
        if sigue {
            if !cadena && bit != INTB_PORTS && bit != INTB_EXTER {
                c.interrupciones.sin_borrar += 1;
            }
            e.chips.escribir_con(INTREQ, 1 << bit, 2, h, &mut m);
        }
    }
    true
}

