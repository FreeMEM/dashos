//! M1 (`docs/CHIPS_LOOP.md`, fase 2): los chips de la máquina entera (`caja/maquina.c`), un A500 desnudo que arranca
//! un Kickstart. No son los de `chips.rs` (los de la caja nativa, que salen como los deja el arranque del Kickstart):
//! aquí salen recién encendidos (`Chips::nuevo`), con la unidad DF0 sin disco, y ven la chip RAM de verdad, la misma
//! que lee y escribe el 68k: el Copper, el Blitter, los planos y el audio la usan por [`MemoriaChip`].
//!
//! Sin la `Caja` de `lib.rs` (en la máquina entera no hay bibliotecas nativas): su estado va aparte, en [`MAQUINA`].
//! Las horas que recibe son las de la máquina (las de `maquina.c`: los ciclos del 68k más lo saltado en `STOP`); los
//! chips cuentan desde la hora del encendido o del último `RESET`.

use core::cell::UnsafeCell;

use caja_chips::disquetera::Disquetera;
use caja_chips::{Chips, MemoriaChip};

use crate::chips::CajaPlazo;

/// La chip RAM, vista por los chips: palabras en el orden del 68k (big-endian), como la tiene el 68k.
struct Ram(&'static mut [u8]);

impl MemoriaChip for Ram {
    fn leer_palabra(&mut self, dir: u32) -> u16 {
        let d = dir as usize & !1;
        match self.0.get(d..d + 2) {
            Some(p) => u16::from_be_bytes([p[0], p[1]]),
            None => 0,
        }
    }

    fn escribir_palabra(&mut self, dir: u32, valor: u16) {
        let d = dir as usize & !1;
        if let Some(p) = self.0.get_mut(d..d + 2) {
            p.copy_from_slice(&valor.to_be_bytes());
        }
    }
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
        *MAQUINA.0.get() = Some(Maquina { chips, origen: hora, ram: Ram(ram) });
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

/// Un acceso de lectura del 68k a los chips: `tam` bytes (1, 2 o 4) en `dir` (ya en `$BFxxxx` o `$DFFxxx`), a la hora
/// `hora` de la máquina. El valor, en el orden del 68k.
#[unsafe(no_mangle)]
pub extern "C" fn caja_maquina_leer(dir: u32, tam: u32, hora: u64) -> u32 {
    let Some(m) = maquina() else { return 0 };
    let h = m.hora(hora);
    m.chips.leer_con(dir, u8::try_from(tam).unwrap_or(0), h, &mut m.ram)
}

/// Un acceso de escritura del 68k a los chips.
#[unsafe(no_mangle)]
pub extern "C" fn caja_maquina_escribir(dir: u32, valor: u32, tam: u32, hora: u64) {
    let Some(m) = maquina() else { return };
    let h = m.hora(hora);
    m.chips.escribir_con(dir, valor, u8::try_from(tam).unwrap_or(0), h, &mut m.ram);
}

/// Pone los chips al día hasta `hora` y dice el nivel que piden y la hora (de la máquina) del siguiente suceso.
#[unsafe(no_mangle)]
pub extern "C" fn caja_maquina_plazo(hora: u64) -> CajaPlazo {
    let Some(m) = maquina() else { return CajaPlazo { siguiente: u64::MAX, ipl: 0 } };
    let h = m.hora(hora);
    let p = m.chips.plazo_con(h, &mut m.ram);
    CajaPlazo { siguiente: p.siguiente.saturating_add(m.origen), ipl: u32::from(p.ipl) }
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
    };
    // SEGURIDAD: lo que pide la función.
    unsafe { e.write(v) };
}
