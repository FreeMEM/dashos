//! disco-tardio: la prueba de que una orden que vence su plazo no toca después la ventana del cliente. La usan `disco`
//! (NVMe) y `disco-sata` (AHCI), con la orden 7 del servicio (leer sin esperar la terminada: el plazo vence en el acto y
//! el disco la acaba después, como uno que tropieza).
//!
//! Con el disco rápido, el disco puede acabar antes de que el cliente ponga lo suyo y no se ve nada;
//! `make -C kernel foto-lenta-x86` la hace con los discos frenados.

use core::sync::atomic::{fence, AtomicU32, Ordering::*};

/// Dónde caen en la ventana las lecturas vencidas, y cuánto ocupan.
pub const SITIO: usize = 65536;
pub const LARGO: usize = 65536;
pub const VUELTAS: usize = 4;
/// Lo que se espera a la que llegue tarde.
const ESPERA_US: u64 = 50_000;
const MIRAR: u32 = 4;
const LEER_SIN_ESPERA: u32 = 7;

/// `vencer` manda lecturas a `SITIO` que vencen su plazo y dice cuántas vencieron. Con el error en la mano, el cliente
/// pone lo suyo ahí, espera y mira si sigue. `va` es donde está proyectada la ventana (128 KB). Devuelve (lecturas
/// vencidas, vueltas en las que algo cambió lo del cliente).
pub fn vencer_y_mirar(va: usize, vencer: impl Fn() -> usize) -> (usize, usize) {
    let (mut vencidas, mut pisadas) = (0, 0);
    let sitio = |i: usize| (va + SITIO + 8 * i) as *mut u64;
    for v in 0..VUELTAS as u64 {
        vencidas += vencer();
        let mio = |i: usize| 0x5A5A_0000_0000_0000 | v << 32 | i as u64;
        // SAFETY: `SITIO` y `LARGO` caben en la ventana proyectada; el disco puede escribirla, de ahí lo volátil.
        (0..LARGO / 8).for_each(|i| unsafe { core::ptr::write_volatile(sitio(i), mio(i)) });
        dashos::dormir_us(ESPERA_US);
        pisadas += (0..LARGO / 8).any(|i| unsafe { core::ptr::read_volatile(sitio(i)) } != mio(i)) as usize;
    }
    (vencidas, pisadas)
}

/// Cuatro lecturas de 16 KB por el anillo proyectado en `anillo`, las cuatro sin esperar su terminada, y espera a que el
/// servicio las conteste. `canal` es el del servicio y `lectura`, por donde avisa. Cuántas vencieron.
pub fn vencer_en_anillo(anillo: usize, canal: u32, lectura: u32, tam_sector: usize) -> usize {
    // SAFETY: la página del anillo, proyectada en `anillo`; los campos van alineados a 4.
    let palabra = |off: usize| unsafe { &*((anillo + off) as *const AtomicU32) };
    let largo = LARGO / 4;
    let (sq0, cq0) = (palabra(4).load(Relaxed), palabra(8).load(Relaxed));
    for i in 0..4u32 {
        let e = 64 + 32 * (sq0.wrapping_add(i) % 32) as usize;
        palabra(e).store(LEER_SIN_ESPERA, Relaxed);
        palabra(e + 4).store((largo / tam_sector) as u32, Relaxed);
        palabra(e + 8).store(0, Relaxed);
        palabra(e + 12).store(0, Relaxed);
        palabra(e + 16).store((SITIO + largo * i as usize) as u32, Relaxed);
        palabra(e + 20).store(300 + i, Relaxed);
    }
    palabra(4).store(sq0.wrapping_add(4), Release);
    fence(SeqCst);
    let mut p = [0u8; 24];
    p[..4].copy_from_slice(&MIRAR.to_le_bytes());
    dashos::canal_escribir(canal, &p, &[]);
    let mut buf = [0u8; 8];
    let mut ll = [0u32; 1];
    loop {
        palabra(20).store(1, SeqCst);
        fence(SeqCst);
        if palabra(12).load(Acquire).wrapping_sub(cq0) >= 4 {
            break;
        }
        // Sin respuesta, la prueba se queda aquí y falta su línea.
        dashos::canal_leer(lectura, &mut buf, &mut ll);
    }
    sin_aviso(anillo, lectura);
    let estado = |i: u32| palabra(2048 + 16 * (cq0.wrapping_add(i) % 32) as usize + 4).load(Relaxed) as i32;
    let vencidas = (0..4).filter(|&i| estado(i) == -4).count();
    palabra(8).store(cq0.wrapping_add(4), Release);
    vencidas
}

/// Tras esperar en el anillo, deja `lectura` sin avisos: si el servicio ya había visto que se esperaba (quitó la marca), su
/// aviso está al llegar y se recoge aquí. Si no, la petición siguiente por ese canal lo tomaría por su respuesta.
pub fn sin_aviso(anillo: usize, lectura: u32) {
    // SAFETY: la página del anillo, proyectada en `anillo`; el campo va alineado a 4.
    if unsafe { &*((anillo + 20) as *const AtomicU32) }.swap(0, SeqCst) == 0 {
        dashos::canal_leer(lectura, &mut [0u8; 8], &mut [0u32; 1]);
    }
}
