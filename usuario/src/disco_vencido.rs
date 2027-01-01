//! Las pruebas que comparten `disco` (NVMe) y `disco-sata` (AHCI).
//!
//! disco-tardio: una orden que vence su plazo no toca después la ventana del cliente. Con la orden 7 del servicio (leer sin
//! esperar la terminada: el plazo vence en el acto y el disco la acaba después, como uno que tropieza). Con el disco
//! rápido, puede acabar antes de que el cliente ponga lo suyo y no se ve nada; `make -C kernel foto-lenta-x86` la hace con
//! los discos frenados.
//!
//! disco-cola: un cliente que no deja vacío su anillo no deja a los demás sin disco (`acaparar`).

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

/// Cuántas lecturas se tienen siempre en el anillo en `acaparar`, y cuántas se mandan antes de probar el canal: cada una
/// puede dejar un aviso, y en la cola de un canal caben 16.
const A_LA_VEZ: u32 = 8;
const ANTES: u32 = 48;

/// disco-cola: un cliente que no deja nunca vacío su anillo no puede dejar sin disco a los demás. Tiene siempre
/// `A_LA_VEZ` lecturas de un sector en el anillo (avisando, como todos, si el servicio dice que duerme). Tras `ANTES`, lee
/// un sector pidiéndolo por el canal. Devuelve si la petición entró en la cola y si la contestaron bien con el anillo aún
/// ocupado (en menos de 400 lecturas más, y 10 s).
pub fn acaparar(anillo: usize, canal: u32, tam_sector: usize) -> (bool, bool) {
    // SAFETY: la página del anillo, proyectada en `anillo`; los campos van alineados a 4.
    let palabra = |off: usize| unsafe { &*((anillo + off) as *const AtomicU32) };
    let (mut sq, mut cq) = (palabra(4).load(Relaxed), palabra(8).load(Relaxed));
    let (lectura, suyo) = dashos::canal_crear();
    let (mut mandadas, mut pedida, mut desde) = (0u32, false, 0);
    let (mut entra, mut contestada) = (false, false);
    let fin = dashos::ahora_us() + 10_000_000;
    let mut buf = [0u8; 24];
    let mut ll = [0u32; 1];
    while !contestada && dashos::ahora_us() < fin && (!pedida || (entra && mandadas - desde < 400)) {
        // Sin dormir: así el servicio encuentra siempre algo.
        cq = palabra(12).load(Acquire);
        palabra(8).store(cq, Release);
        while sq.wrapping_sub(cq) < A_LA_VEZ {
            let e = 64 + 32 * (sq % 32) as usize;
            palabra(e).store(1, Relaxed);
            palabra(e + 4).store(1, Relaxed);
            palabra(e + 8).store(sq % 64, Relaxed);
            palabra(e + 12).store(0, Relaxed);
            palabra(e + 16).store((SITIO + tam_sector * (sq % A_LA_VEZ) as usize) as u32, Relaxed);
            palabra(e + 20).store(500, Relaxed);
            sq = sq.wrapping_add(1);
            palabra(4).store(sq, Release);
            fence(SeqCst);
            if palabra(16).load(SeqCst) != 0 {
                let mut p = [0u8; 24];
                p[..4].copy_from_slice(&MIRAR.to_le_bytes());
                dashos::canal_escribir(canal, &p, &[]);
            }
            mandadas += 1;
        }
        if mandadas >= ANTES && !pedida {
            let mut p = [0u8; 24];
            p[..4].copy_from_slice(&1u32.to_le_bytes());
            p[4..8].copy_from_slice(&1u32.to_le_bytes());
            entra = dashos::canal_escribir(canal, &p, &[suyo]) == 0;
            (pedida, desde) = (true, mandadas);
        }
        if entra {
            contestada = dashos::canal_leer_plazo(lectura, &mut buf, &mut ll, 1).0 == 24 && buf[..4] == [0; 4];
        }
    }
    // Lo que quede en el anillo, hasta que acabe.
    while palabra(12).load(Acquire) != sq && dashos::ahora_us() < fin + 10_000_000 {
        dashos::dormir_us(1_000);
    }
    palabra(8).store(palabra(12).load(Acquire), Release);
    dashos::cerrar(lectura);
    (entra, contestada)
}
