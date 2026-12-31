//! disco-tardio: el disco de la caja Linux (`disco_caja.rs`) con un servicio de disco que contesta tarde. El servicio es
//! de mentira, un hilo de este programa que habla el protocolo del canal "disco" y se retrasa cuando se le dice.
//!
//! Si una petición vence su plazo, la caja da error y sigue. La respuesta que llega después no puede tomarse por la de la
//! petición siguiente, ni la caja puede poner nada en la ventana mientras el servicio aún la esté usando.

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../disco_caja.rs"]
mod disco_caja;

use alloc::boxed::Box;
use alloc::rc::Rc;
use caja_vmm::virtio::bloque::Bloques;
use core::cell::RefCell;
use core::sync::atomic::{AtomicU64, Ordering::*};
use dashos::println;
use disco_caja::{CuentasDisco, DiscoNvme};

dashos::monton!();
dashos::programa!(principal);

const VENTANA: usize = 128 * 1024;
/// La ventana, vista por el servicio (la caja la proyecta en otro sitio).
const VA_SERVICIO: usize = 0x33_0000_0000;
const SECTORES: u64 = 4096;
const PLAZO_US: u64 = 150_000;

/// Lo que el servicio tarda de más en atender la petición siguiente.
static RETRASO_US: AtomicU64 = AtomicU64::new(0);
/// La primera palabra de la ventana al atender la última escritura: lo que se habría guardado.
static GUARDADO: AtomicU64 = AtomicU64::new(0);

/// Lo que lleva cada palabra del sector `s` de este disco.
fn patron(s: u64) -> u64 {
    0xD15C_0000_0000_0000 | s
}

fn palabra(i: usize) -> *mut u64 {
    (VA_SERVICIO + 8 * i) as *mut u64
}

/// El servicio: una petición detrás de otra, como el de verdad.
fn servicio(canal: u64) -> u64 {
    let ventana = dashos::memoria_crear(VENTANA);
    if dashos::memoria_proyectar(ventana, VA_SERVICIO, true) != 0 {
        println!("  [disco-tarde] sin ventana");
        return 1;
    }
    let mut p = [0u8; 24];
    let mut ll = [0u32; 1];
    loop {
        let (n, k) = dashos::canal_leer(canal as u32, &mut p, &mut ll);
        if n < 0 {
            return 0;
        }
        if n != 24 || k != 1 {
            continue;
        }
        let u32_en = |i: usize| u32::from_le_bytes(p[i..i + 4].try_into().unwrap());
        let (orden, cuantos, primero) = (u32_en(0), u32_en(4) as usize, u32_en(8) as u64);
        let retraso = RETRASO_US.swap(0, Relaxed);
        if retraso > 0 {
            dashos::dormir_us(retraso);
        }
        let mut dar = None;
        match orden {
            0 => dar = u32::try_from(dashos::llave_duplicar(ventana, dashos::LEER | dashos::ESCRIBIR | dashos::TRANSFERIR, 0)).ok(),
            // SAFETY: la ventana, de 128 KB; la caja pide como mucho 64 KB. La comparte con la caja: de ahí lo volátil.
            1 => (0..64 * cuantos.min(VENTANA / 512)).for_each(|i| unsafe { core::ptr::write_volatile(palabra(i), patron(primero + i as u64 / 64)) }),
            2 => GUARDADO.store(unsafe { core::ptr::read_volatile(palabra(0)) }, Relaxed),
            _ => {}
        }
        dashos::barrera();
        let mut r = [0u8; 24];
        r[4..8].copy_from_slice(&p[20..24]);
        r[8..16].copy_from_slice(&SECTORES.to_le_bytes());
        r[16..20].copy_from_slice(&512u32.to_le_bytes());
        r[20..24].copy_from_slice(&(VENTANA as u32).to_le_bytes());
        match dar {
            Some(v) => dashos::canal_escribir(ll[0], &r, &[v]),
            None => dashos::canal_escribir(ll[0], &r, &[]),
        };
        dashos::cerrar(ll[0]);
    }
}

fn principal() -> u64 {
    let (lee, pide) = dashos::canal_crear();
    let pila: &'static mut [u8] = Box::leak(alloc::vec![0u8; 32 * 1024].into_boxed_slice());
    if dashos::hilos::crear(servicio, lee as u64, pila, 0) < 0 {
        println!("  [disco-tarde] sin hilo");
        return 1;
    }
    let cuentas = Rc::new(RefCell::new(CuentasDisco::default()));
    let mut d = match DiscoNvme::abrir(pide, &cuentas) {
        Ok(d) => d,
        Err(e) => {
            println!("  [disco-tarde] no se abre: {}", e);
            return 2;
        }
    };
    d.plazo_us = PLAZO_US;
    let mut b = [0u8; 512];
    // Lee el sector `s`, con el servicio `tarde` µs más lento: si va bien, y si lo leído es de ese sector.
    let mut leer = |d: &mut DiscoNvme, s: u64, tarde: u64| {
        RETRASO_US.store(tarde, Relaxed);
        b.fill(0);
        let bien = d.leer(s, &mut b).is_ok();
        (bien, b.chunks_exact(8).all(|c| u64::from_le_bytes(c.try_into().unwrap()) == patron(s)))
    };
    let si = |b: bool| if b { "bien" } else { "MAL" };
    let antes = leer(&mut d, 5, 0) == (true, true);
    // Una lectura que vence y, detrás, otras: cada una con lo suyo.
    let vence = !leer(&mut d, 10, PLAZO_US * 3 / 2).0;
    let detras = leer(&mut d, 20, 0) == (true, true) && leer(&mut d, 30, 0) == (true, true);
    println!("  [disco-tarde] leer: {}; vence: {}; lo leído después es lo suyo: {}", si(antes), si(vence), si(detras));
    // Una lectura que vence y, detrás, una escritura: lo que se guarda es lo de la caja, no lo leído tarde.
    let vence = !leer(&mut d, 40, PLAZO_US * 3 / 2).0;
    let escrita = d.escribir(50, &[0xA5; 512]).is_ok();
    let guardado = GUARDADO.load(Relaxed) == u64::from_le_bytes([0xA5; 8]);
    println!("  [disco-tarde] vence: {}; lo escrito después es lo suyo: {}", si(vence), si(escrita && guardado));
    // El servicio tarda más que dos plazos: mientras no conteste, error, sin pedirle nada más. Después, todo bien.
    let vence = !leer(&mut d, 60, PLAZO_US * 7 / 2).0;
    let negada = !d.escribir(70, &[0x5A; 512]).is_ok() && !d.vaciar().is_ok();
    let vuelve = leer(&mut d, 80, 0) == (true, true) && d.vaciar().is_ok();
    let sin_tocar = GUARDADO.load(Relaxed) == u64::from_le_bytes([0xA5; 8]);
    println!("  [disco-tarde] vence: {}; mientras no contesta, error: {}; después sigue bien: {}", si(vence), si(negada && sin_tocar), si(vuelve));
    // El proceso acaba cuando acaban sus dos hilos: sin nadie que le escriba, el del servicio sale.
    dashos::cerrar(pide);
    0
}
