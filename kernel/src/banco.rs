//! El banco de la Pi 5 (G1 de docs/GPU_NATIVA_LOOP.md, opción `banco`): la imagen arranca una vez, por tryboot, desde
//! el Linux de la Pi (`tools/banco_pi5.py`). Para que la Pi vuelva sola a su Linux:
//! - el perro guardián se arma al empezar y en cada tic se vuelve a armar, como mucho una vez por segundo: si el kernel
//!   se cuelga con las interrupciones paradas, vence a los 15 s y reinicia la placa;
//! - a los `SEGUNDOS` de arrancar, reinicia por PSCI (lo que haya escrito la prueba ya salió por el serie).
//! tryboot vale para un arranque: el siguiente es el de siempre.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Lo que dura una prueba como mucho, contado desde que arranca el kernel.
pub const SEGUNDOS: u64 = 120;

static INICIO: AtomicU64 = AtomicU64::new(0);
static ULTIMO: AtomicU64 = AtomicU64::new(0);
static ACABADO: AtomicBool = AtomicBool::new(false);

pub fn iniciar() {
    crate::nucleos::perro_armar(15);
    let ahora = crate::reloj::ahora();
    INICIO.store(ahora, Ordering::Relaxed);
    ULTIMO.store(ahora, Ordering::Relaxed);
    crate::kprintln!("banco: perro guardián armado; reinicio a los {} s", SEGUNDOS);
}

/// Desde la interrupción del reloj.
pub fn tic() {
    if crate::nucleos::numero() != 0 {
        return;
    }
    let ahora = crate::reloj::ahora();
    let f = crate::reloj::frecuencia().max(1);
    if ahora.saturating_sub(INICIO.load(Ordering::Relaxed)) >= SEGUNDOS * f {
        if !ACABADO.swap(true, Ordering::Relaxed) {
            crate::kprintln!("banco: {} s; reinicio", SEGUNDOS);
            crate::nucleos::apagar(true);
        }
        return;
    }
    if ahora.saturating_sub(ULTIMO.load(Ordering::Relaxed)) >= f {
        ULTIMO.store(ahora, Ordering::Relaxed);
        crate::nucleos::perro_armar(15);
    }
}
