//! cola-llena: muchos clientes piden a la vez a un servicio que tarda en leer su canal, como al arrancar. En su cola caben
//! 16 mensajes: los demás tienen que esperar sitio, no quedarse sin el servicio.
//!
//! El servicio es de mentira, un hilo de este programa que no lee nada hasta que todos han pedido. Los clientes son los de
//! verdad, los de `sesiones` para el servicio de archivos (`sesiones_disco.rs`).

#![no_std]
#![no_main]

#[path = "../sesiones_disco.rs"]
#[allow(dead_code)]
mod sesiones_disco;

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use dashos::println;
use dashos::protocolo::archivos as a;
use sesiones_disco as sd;

dashos::programa!(principal);

const CLIENTES: usize = 24;
const PILA: usize = 12 * 1024;
const VA_VENTANAS: usize = 0x70_0000_0000;
const VENTANA: usize = 64 * 1024;

/// Los que ya van a pedir, y los que ya acabaron.
static PIDEN: AtomicU32 = AtomicU32::new(0);
static ACABAN: AtomicU32 = AtomicU32::new(0);
static ABREN: AtomicU32 = AtomicU32::new(0);
static ALTAS: AtomicU32 = AtomicU32::new(0);

static BASTA: AtomicBool = AtomicBool::new(false);

static mut PILAS: [[u8; PILA]; CLIENTES + 4] = [[0; PILA]; CLIENTES + 4];

fn hilo(i: usize, f: fn(u64) -> u64, x: u64) -> bool {
    // SAFETY: cada pila es de un solo hilo, que se crea una vez.
    let pila: &'static mut [u8] = unsafe { &mut *core::ptr::addr_of_mut!(PILAS[i]) };
    dashos::hilos::crear(f, x, pila, 0) >= 0
}

/// Contesta a todo lo que pide respuesta (`SESION`, con una ventana), pero no empieza a leer hasta que todos han pedido.
fn servicio(canal: u64) -> u64 {
    let ventana = dashos::memoria_crear(VENTANA);
    while PIDEN.load(Acquire) < CLIENTES as u32 {
        dashos::dormir_us(1_000);
    }
    dashos::dormir_us(200_000);
    let mut p = [0u8; 256];
    let mut ll = [0u32; 1];
    loop {
        let (n, k) = dashos::canal_leer(canal as u32, &mut p, &mut ll);
        if n < 0 {
            return 0;
        }
        if n >= a::CABECERA as i64 && u32::from_le_bytes(p[0..4].try_into().unwrap()) == a::SESION && k == 1 {
            let mut r = [0u8; 32];
            r[8..16].copy_from_slice(&(VENTANA as u64).to_le_bytes());
            let copia = dashos::llave_duplicar(ventana, dashos::LEER | dashos::ESCRIBIR | dashos::TRANSFERIR, 0);
            dashos::canal_escribir(ll[0], &r, &[copia as u32]);
        }
        if k == 1 {
            dashos::cerrar(ll[0]);
        }
    }
}

fn cliente(i: u64) -> u64 {
    PIDEN.fetch_add(1, AcqRel);
    let altas = ALTAS.load(Acquire);
    if let Some(c) = sd::Cliente::abrir_como(altas, 100 + i, 1, 0, b"", VA_VENTANAS + i as usize * 0x10_0000) {
        ABREN.fetch_add(1, AcqRel);
        c.cerrar(altas);
    }
    ACABAN.fetch_add(1, AcqRel);
    0
}

/// Crea y cierra canales sin parar: coge en cada momento el primer número de llave libre del programa.
fn gasta_numeros(_: u64) -> u64 {
    while !BASTA.load(Acquire) {
        let (a, b) = dashos::canal_crear();
        dashos::cerrar(a);
        dashos::cerrar(b);
    }
    0
}

/// Manda una llave a una cola llena mientras otros dos hilos cogen números: la llave no sale, y su número tiene que seguir
/// siendo el de ese canal. Medio segundo. (Intentos, veces que se perdió.)
fn llave_que_no_sale(llena: u32) -> (u32, u32) {
    let (mut intentos, mut perdidas) = (0u32, 0);
    let fin = dashos::ahora_us() + 500_000;
    while dashos::ahora_us() < fin {
        let (lee, escribe) = dashos::canal_crear();
        let sale = dashos::canal_escribir(llena, b"con llave", &[escribe]);
        let mut r = [0u8; 4];
        let suya = dashos::canal_escribir(escribe, &intentos.to_le_bytes(), &[]) == 0
            && dashos::canal_leer_plazo(lee, &mut r, &mut [], 1_000).0 == 4
            && r == intentos.to_le_bytes();
        if sale != dashos::E_LIMITE || !suya {
            perdidas += 1;
        }
        intentos += 1;
        dashos::cerrar(lee);
        dashos::cerrar(escribe);
    }
    (intentos, perdidas)
}

fn cierra(canal: u64) -> u64 {
    dashos::dormir_us(100_000);
    dashos::cerrar(canal as u32);
    0
}

fn principal() -> u64 {
    let si = |b: bool| if b { "bien" } else { "MAL" };
    let (lee, altas) = dashos::canal_crear();
    ALTAS.store(altas, Release);
    if !hilo(CLIENTES, servicio, lee as u64) || !(0..CLIENTES).all(|i| hilo(i, cliente, i as u64)) {
        println!("  [cola-llena] sin hilos");
        return 1;
    }
    while ACABAN.load(Acquire) < CLIENTES as u32 {
        dashos::dormir_us(5_000);
    }
    let abren = ABREN.load(Acquire);
    println!("  [cola-llena] {} clientes a la vez de un servicio que tarda: entran {}: {}", CLIENTES, abren, si(abren == CLIENTES as u32));
    dashos::cerrar(altas);
    // Esperar sitio tiene fin: si nadie lee, el error de siempre al vencer el plazo; si el servicio acaba, enseguida.
    let (lee, escribe) = dashos::canal_crear();
    while dashos::canal_escribir(escribe, b"uno mas", &[]) == 0 {}
    let t = dashos::ahora_us();
    let e = dashos::canal_pedir(escribe, b"y otro", &[]);
    let se_rinde = e == dashos::E_LIMITE && dashos::ahora_us() - t >= dashos::PLAZO_COLA_US;
    // Con la cola aún llena.
    let gastan = (2..4).all(|i| hilo(CLIENTES + i, gasta_numeros, 0));
    let (intentos, perdidas) = llave_que_no_sale(escribe);
    BASTA.store(true, Release);
    println!("  [cola-llena] la llave que no sale sigue en su número: {} ({} intentos, perdidas {})", si(gastan && intentos > 0 && perdidas == 0), intentos, perdidas);
    let t = dashos::ahora_us();
    let nota = hilo(CLIENTES + 1, cierra, lee as u64) && dashos::canal_pedir(escribe, b"y otro", &[]) == dashos::E_CERRADO
        && dashos::ahora_us() - t < dashos::PLAZO_COLA_US;
    println!("  [cola-llena] si nadie lee, se rinde: {}; si el servicio acaba, lo sabe: {}", si(se_rinde), si(nota));
    dashos::cerrar(escribe);
    0
}
