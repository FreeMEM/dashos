//! clave-perdida: los clientes con que `sesiones` habla con el servicio de archivos (`sesiones_disco.rs`), con un servicio
//! que contesta tarde. El servicio es de mentira, un hilo de este programa que se retrasa cuando se le dice.
//!
//! Cambiar la contraseña con el código de recuperación lo gasta y da otro: si `sesiones` se cansa de esperar, el cambio
//! se hace igual, dice que no, y el código nuevo se pierde. Y tras una orden que se dio por perdida, la respuesta que
//! llega tarde no puede tomarse por la de la siguiente.

#![no_std]
#![no_main]

#[path = "../sesiones_disco.rs"]
#[allow(dead_code)]
mod sesiones_disco;

use core::sync::atomic::{AtomicU64, Ordering::*};
use dashos::cuentas::LARGO_CODIGO;
use dashos::println;
use dashos::protocolo::archivos as a;
use sesiones_disco as sd;

dashos::programa!(principal);

/// La ventana, vista por el servicio (el cliente la proyecta en otro sitio).
const VA_SERVICIO: usize = 0x70_0000_0000;
/// Dónde la ve el cliente de `turnos`.
const VA_CLIENTE: usize = 0x71_0000_0000;
const VENTANA: usize = 64 * 1024;
const CODIGO: [u8; LARGO_CODIGO] = [b'K'; LARGO_CODIGO];
/// Más que lo que `sesiones` espera a una orden corriente (5 s).
const TARDE_US: u64 = 5_500_000;

/// Lo que el servicio tarda de más en atender la orden siguiente que no sea abrir la sesión, y si después acaba sin
/// contestarla (`MUERE`).
static RETRASO_US: AtomicU64 = AtomicU64::new(0);
const MUERE: u64 = u64::MAX;

static mut PILA: [u8; 16 * 1024] = [0; 16 * 1024];

fn servicio(canal: u64) -> u64 {
    let ventana = dashos::memoria_crear(VENTANA);
    if dashos::memoria_proyectar(ventana, VA_SERVICIO, true) != 0 {
        println!("  [sesiones-tarde] sin ventana");
        return 1;
    }
    let mut responder = 0;
    let mut p = [0u8; 256];
    let mut ll = [0u32; 1];
    loop {
        let (n, k) = dashos::canal_leer(canal as u32, &mut p, &mut ll);
        if n < a::CABECERA as i64 {
            return 0;
        }
        let orden = u32::from_le_bytes(p[0..4].try_into().unwrap());
        let mut r = [0u8; 32];
        if orden == a::ALTA || orden == a::BAJA {
            continue;
        }
        if orden == a::SESION {
            if responder != 0 {
                dashos::cerrar(responder);
            }
            responder = if k == 1 { ll[0] } else { 0 };
            r[8..16].copy_from_slice(&(VENTANA as u64).to_le_bytes());
            let copia = dashos::llave_duplicar(ventana, dashos::LEER | dashos::ESCRIBIR | dashos::TRANSFERIR, 0);
            dashos::canal_escribir(responder, &r, &[copia as u32]);
            continue;
        }
        match RETRASO_US.swap(0, AcqRel) {
            0 => {}
            MUERE => {
                dashos::cerrar(responder);
                responder = 0;
                continue;
            }
            t => dashos::dormir_us(t),
        }
        // En c, qué orden contesta.
        r[24..32].copy_from_slice(&(orden as u64).to_le_bytes());
        // En a, lo que hay al principio de la ventana al atenderla.
        // SAFETY: la ventana, proyectada arriba; la comparte con el cliente: de ahí lo volátil.
        r[8..16].copy_from_slice(&unsafe { core::ptr::read_volatile(VA_SERVICIO as *const u64) }.to_le_bytes());
        if orden == a::CAMBIAR_CLAVE || orden == a::HACER_VOLUMEN {
            (0..LARGO_CODIGO).for_each(|i| unsafe { core::ptr::write_volatile((VA_SERVICIO + i) as *mut u8, CODIGO[i]) });
            r[16..24].copy_from_slice(&(LARGO_CODIGO as u64).to_le_bytes());
        } else {
            r[16..24].copy_from_slice(&(orden as u64).to_le_bytes());
        }
        dashos::barrera();
        dashos::canal_escribir(responder, &r, &[]);
    }
}

fn principal() -> u64 {
    let (lee, altas) = dashos::canal_crear();
    // SAFETY: solo se usa aquí, una vez, como pila del hilo.
    let pila: &'static mut [u8] = unsafe { &mut *core::ptr::addr_of_mut!(PILA) };
    if dashos::hilos::crear(servicio, lee as u64, pila, 0) < 0 {
        println!("  [sesiones-tarde] sin hilo");
        return 1;
    }
    let si = |b: bool| if b { "bien" } else { "MAL" };
    let cambiar = |tarde: u64| {
        RETRASO_US.store(tarde, Release);
        let mut codigo = [0u8; LARGO_CODIGO];
        let e = sd::cambiar_clave(altas, b"Ana", b"codigo de antes", b"la nueva", Some(&mut codigo));
        (e, codigo == CODIGO)
    };
    let a_tiempo = cambiar(0) == (a::BIEN, true);
    let (e, dado) = cambiar(TARDE_US);
    println!("  [sesiones-tarde] recuperar con su código: a tiempo: {}; tarde: {}, y el código nuevo: {}", si(a_tiempo), si(e == a::BIEN), si(dado));
    // Si el servicio se cae a medias, se dice que no y no se espera para siempre.
    let caido = cambiar(MUERE).0 != a::BIEN;
    // Una orden corriente que se da por perdida, y las siguientes: cada una con su respuesta, y la ventana no se toca
    // mientras el servicio aún pueda leerla.
    let turnos = match sd::Cliente::abrir_como(altas, 77, 1, 0, b"", VA_CLIENTE) {
        None => false,
        Some(c) => {
            RETRASO_US.store(TARDE_US, Release);
            let primera = c.orden(a::INFO, 0, 0, 0, b"");
            let segunda = c.orden(a::VACIAR, 0, 0, 0, b"");
            let tercera = c.orden(a::BUSCAR, 0, 0, 0, b"");
            c.cerrar(altas);
            primera.0 != a::BIEN && segunda.0 == a::BIEN && segunda.3 == a::VACIAR as u64 && tercera.3 == a::BUSCAR as u64
        }
    };
    println!("  [sesiones-tarde] si el servicio se cae, se dice: {}; tras una orden perdida, cada respuesta es la suya: {}", si(caido), si(turnos));
    // El proceso acaba cuando acaban sus dos hilos: sin nadie que le escriba, el del servicio sale.
    dashos::cerrar(altas);
    0
}
