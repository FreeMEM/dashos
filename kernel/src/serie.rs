//! Puerto serie PL011 (UART0) de la Pi 4; en x86-64 (X4), COM1 (`base/x86_64/serie.rs`). Lo de encima (el registro,
//! la marca de las líneas de los programas, `kprint!`) es lo mismo en las dos.

#[cfg(target_arch = "aarch64")]
use crate::mmio::RegLe32;
use core::fmt;
#[cfg(target_arch = "aarch64")]
use core::sync::atomic::{AtomicBool, Ordering};

/// Dirección del PL011 con los periféricos en modo bajo. En C4 se leerá del árbol de dispositivos.
#[cfg(target_arch = "aarch64")]
const BASE: usize = crate::mmu::virt(crate::placa::SERIE);

#[cfg(target_arch = "aarch64")]
const DR: RegLe32 = RegLe32::new(BASE + 0x00);
#[cfg(target_arch = "aarch64")]
const FR: RegLe32 = RegLe32::new(BASE + 0x18);
#[cfg(target_arch = "aarch64")]
const IBRD: RegLe32 = RegLe32::new(BASE + 0x24);
#[cfg(target_arch = "aarch64")]
const FBRD: RegLe32 = RegLe32::new(BASE + 0x28);
#[cfg(target_arch = "aarch64")]
const LCRH: RegLe32 = RegLe32::new(BASE + 0x2C);
#[cfg(target_arch = "aarch64")]
const CR: RegLe32 = RegLe32::new(BASE + 0x30);
#[cfg(target_arch = "aarch64")]
const ICR: RegLe32 = RegLe32::new(BASE + 0x44);

#[cfg(target_arch = "aarch64")]
const FR_TXFF: u32 = 1 << 5;

/// La Pi 5: si el firmware dejó el UART10 encendido (`enable_uart=1` o `uart_2ndstage=1` en config.txt), tal cual. Si
/// no, 115200 baudios con su reloj de 9,216 MHz (`clk_uart` del árbol): divisor 5, sin fracción.
#[cfg(feature = "pi5")]
pub fn iniciar() {
    if CR.leer() & 1 != 0 {
        return;
    }
    ICR.escribir(0x7ff);
    IBRD.escribir(5);
    FBRD.escribir(0);
    LCRH.escribir((1 << 4) | (3 << 5)); // FIFO y 8 bits
    CR.escribir((1 << 0) | (1 << 8) | (1 << 9)); // UART, TX y RX
}

/// 115200 baudios con el reloj de 48 MHz que pone el firmware de la Pi 4.
#[cfg(all(target_arch = "aarch64", not(feature = "pi5")))]
pub fn iniciar() {
    CR.escribir(0);
    ICR.escribir(0x7ff);
    IBRD.escribir(26);
    FBRD.escribir(3);
    LCRH.escribir((1 << 4) | (3 << 5)); // FIFO y 8 bits
    CR.escribir((1 << 0) | (1 << 8) | (1 << 9)); // UART, TX y RX
}

/// Espera a que haya hueco, pero no para siempre: el controlador serie de EL0 comparte este PL011 y podría apagarlo.
/// Entonces el byte se pierde y el kernel sigue (auditoría, hallazgo 9). A 115200 baudios un byte tarda unos 87 µs;
/// el límite da para varios.
///
/// El plazo es para la consola, no para cada byte: tras agotarlo una vez, la consola se da por muerta y los bytes se
/// tiran sin esperar hasta que vuelva a tener hueco. Si no, un texto largo esperaba el plazo en cada byte, minutos con
/// las IRQ enmascaradas (auditoría de cierre de la fase 1, N2).
#[cfg(target_arch = "aarch64")]
pub fn escribir_byte(b: u8) {
    if MUERTA.load(Ordering::Relaxed) {
        if FR.leer() & FR_TXFF != 0 {
            return;
        }
        MUERTA.store(false, Ordering::Relaxed);
    }
    let mut vueltas = 0u32;
    while FR.leer() & FR_TXFF != 0 {
        vueltas += 1;
        if vueltas > 200_000 {
            MUERTA.store(true, Ordering::Relaxed);
            return;
        }
    }
    DR.escribir(b as u32);
    #[cfg(feature = "banco")]
    byte_otra(b);
}

/// El otro puerto serie del banco de la Pi 5: el UART0 del RP1. Su dirección en la mitad alta; 0, no hay.
#[cfg(feature = "banco")]
static OTRA: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

#[cfg(feature = "banco")]
fn byte_otra(b: u8) {
    let base = OTRA.load(Ordering::Relaxed);
    if base == 0 {
        return;
    }
    // Como en `escribir_byte`: si deja de avanzar, se da por muerto.
    let mut vueltas = 0u32;
    while RegLe32::new(base + 0x18).leer() & FR_TXFF != 0 {
        vueltas += 1;
        if vueltas > 200_000 {
            OTRA.store(0, Ordering::Relaxed);
            return;
        }
    }
    RegLe32::new(base).escribir(b as u32);
}

/// El UART0 del RP1 en `fisica`, si es un PL011 y el firmware lo dejó encendido (`enable_rp1_uart=1` en config.txt, que
/// lo pone a 115200): desde aquí el kernel escribe también por él, y saca primero lo que ya había en el registro.
#[cfg(feature = "banco")]
pub fn otra(fisica: u64) -> bool {
    if !crate::placa::es_periferico(fisica) {
        return false;
    }
    let base = crate::mmu::virt(fisica as usize);
    let r = |off: usize| RegLe32::new(base + off).sondear();
    // PrimeCell: PeriphID0 0x11 y PeriphID1 0x10 (manual del PL011, 3.3.15).
    let (id0, id1, cr) = (r(0xFE0), r(0xFE4), r(0x30));
    let es = id0.is_some_and(|v| v & 0xff == 0x11) && id1.is_some_and(|v| v & 0xff == 0x10);
    // Encendido y con la transmisión (UARTEN y TXE).
    let vale = es && cr.is_some_and(|v| v & 0x101 == 0x101);
    crate::kprintln!("serie: UART0 del RP1 en {:#x}: PL011 {}, CR {:x?}, IBRD {:x?}, FBRD {:x?}: {}", fisica, es, cr, r(0x24), r(0x28),
        if vale { "se escribe también por él" } else { "no se usa" });
    if vale {
        OTRA.store(base, Ordering::Relaxed);
        let mut desde = 0;
        let mut tramo = [0u8; 256];
        loop {
            let (n, sigue) = crate::registro::copiar(desde, &mut tramo);
            for &b in &tramo[..n] {
                if b == b'\n' {
                    byte_otra(b'\r');
                }
                byte_otra(b);
            }
            if n == 0 {
                break;
            }
            desde = sigue;
        }
    }
    vale
}

#[cfg(target_arch = "aarch64")]
static MUERTA: AtomicBool = AtomicBool::new(false);

/// x86-64: a COM1, que espera hueco un rato y si no, pierde el byte.
#[cfg(target_arch = "x86_64")]
pub fn escribir_byte(b: u8) {
    crate::base::serie::byte(b);
}

pub struct Serie;

impl fmt::Write for Serie {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            if b == b'\n' {
                escribir_byte(b'\r');
            }
            escribir_byte(b);
        }
        Ok(())
    }
}

/// Un cerrojo para que las líneas de varios núcleos no se mezclen (C9). Enmascara las IRQ: así se puede imprimir desde
/// una interrupción sin colgar el núcleo cuando el hilo interrumpido estaba imprimiendo (auditoría, bajos).
static CERROJO: crate::cerrojo::CerrojoIrq<()> = crate::cerrojo::CerrojoIrq::new(());

/// Cómo va la salida (auditoría de la fase 4, B2), con `CERROJO` tomado: quién escribió lo último (0, el kernel; si
/// no, un número de proceso) y si se está a principio de línea. Así la marca "│ " de las líneas de los programas no
/// depende de lo que crea cada proceso, y ninguno puede escribir algo que empiece una línea como si fuera del kernel.
static ULTIMO: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static A_PRINCIPIO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(true);

fn salida(s: &str, kernel: bool) {
    crate::registro::poner(s.as_bytes(), kernel);
    // La consola en pantalla (diagnóstico de una placa nueva): todo lo del registro, también lo de los programas.
    #[cfg(feature = "diagnostico")]
    crate::pantalla::escribir(s);
    if crate::registro::directo() {
        let _ = fmt::Write::write_str(&mut Serie, s);
    }
}

/// Escribe en el registro (C48) y, mientras la consola no lo haya tomado, también directo al PL011. Si un programa
/// dejó una línea a medias, el kernel empieza una nueva.
pub fn imprimir(args: fmt::Arguments) {
    use core::sync::atomic::Ordering::Relaxed;
    let _g = CERROJO.tomar();
    if !A_PRINCIPIO.load(Relaxed) && ULTIMO.load(Relaxed) != 0 {
        salida("\n", true);
    }
    let mut w = Kernel;
    let _ = fmt::Write::write_fmt(&mut w, args);
    ULTIMO.store(0, Relaxed);
}

/// Escribe lo de un programa (`escribir`, C48): cada línea suya empieza por "│ ". Si la salida estaba a media línea de
/// otro, empieza una nueva.
pub fn imprimir_programa(escritor: u64, texto: &str) {
    use core::sync::atomic::Ordering::Relaxed;
    let _g = CERROJO.tomar();
    let mut a_principio = A_PRINCIPIO.load(Relaxed);
    if !a_principio && ULTIMO.load(Relaxed) != escritor {
        salida("\n", false);
        a_principio = true;
    }
    for (i, linea) in texto.split_inclusive('\n').enumerate() {
        if a_principio || i > 0 {
            salida("│ ", false);
        }
        salida(linea, false);
        a_principio = linea.ends_with('\n');
    }
    A_PRINCIPIO.store(a_principio, Relaxed);
    ULTIMO.store(escritor, Relaxed);
}

/// La escritura del kernel, apuntando si acaba a principio de línea.
struct Kernel;

impl fmt::Write for Kernel {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if !s.is_empty() {
            salida(s, true);
            A_PRINCIPIO.store(s.ends_with('\n'), core::sync::atomic::Ordering::Relaxed);
        }
        Ok(())
    }
}

/// Directo al PL011, aunque la consola haya tomado el registro: para el pánico, que puede ser lo último que se vea.
pub fn imprimir_directo(args: fmt::Arguments) {
    let _ = fmt::Write::write_fmt(&mut Serie, args);
}

#[macro_export]
macro_rules! kprint {
    ($($arg:tt)*) => ($crate::serie::imprimir(format_args!($($arg)*)));
}

#[macro_export]
macro_rules! kprintln {
    () => ($crate::kprint!("\n"));
    ($($arg:tt)*) => ($crate::kprint!("{}\n", format_args!($($arg)*)));
}
