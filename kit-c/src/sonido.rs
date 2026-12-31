//! El sonido de un programa de Dash (`dash_sonido_*`): una corriente por el servicio de sonido de DashOS (S19, A4;
//! `docs/referencia/servicios.md`, "Sonido"). Lo usa la SDL de Dash sobre kit-c (`sdl_kit.c`, `SDL_OpenAudioDeviceStream`)
//! para los cuatro canales de Paula de sus programas.
//!
//! - Una sola corriente a la vez: muestras de 16 bits con signo (little-endian), 1 o 2 canales (intercalados), de 8.000
//!   a 192.000 Hz. Es lo que toma el servicio tal cual: no hay que convertir nada.
//! - La llave del servicio: la que se llama "sonido" en la tabla de llaves (lo lanzó `inicio`) o, si no, la que da
//!   `sesiones` al pedírsela (orden `SERVICIO`). Si el programa no tiene el permiso, `sesiones` pregunta a quien está
//!   delante: `dash_sonido_abrir` espera la respuesta (hasta un minuto). Lo concedido se guarda; lo negado, no se vuelve
//!   a pedir hasta que el programa acabe.
//! - El anillo, unos 85 ms (16 KB a 48 kHz en estéreo), en memoria compartida con el servicio. Con `rellenar`, un hilo de
//!   kit-c lo tiene lleno: cada vez que el servicio avisa (el anillo baja de la mitad), y cada 20 ms por si no avisa,
//!   llama a `rellenar(dato, bytes)` con lo que cabe (cuadros enteros), y `rellenar` lo escribe con
//!   `dash_sonido_escribir` desde ese mismo hilo. Sin `rellenar`, el programa escribe cuando quiere y
//!   `dash_sonido_escribir` espera a que quepa todo.
//! - `dash_sonido_cerrar` para el hilo (espera a que acabe su `rellenar`), y el servicio suena lo que quede en el anillo.
//!
//! El hilo no toca el montón ni el estado de las ventanas: el resto de kit-c sigue siendo de un solo hilo. Lo que
//! comparten los dos hilos va aquí, con átomos y un cerrojo.

use core::cell::UnsafeCell;
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicUsize, Ordering};

use dashos::hilos::Cerrojo;
use dashos::protocolo::sesiones as s;

#[allow(dead_code)]
#[path = "../../usuario/src/sonido_cliente.rs"]
mod sonido_cliente;

use sonido_cliente::Flujo;

/// Dónde se proyectan el anillo y la pila del hilo: por debajo de las ventanas (`VA_VENTANAS`, 320 GB) y por encima de
/// los PIE (de 128 a 256 GB) y del montón de Dash (desde 4 GB).
const VA_ANILLO: usize = 0x4f_0000_0000;
const VA_PILA: usize = 0x4f_1000_0000;
const PILA: usize = 64 * 1024;
/// Cada cuánto mira el hilo si cabe más, aunque el servicio no avise (solo avisa una vez hasta que la cabeza se mueve:
/// si `rellenar` no escribe nada, por ejemplo con la corriente de SDL en pausa, no volvería a avisar).
const CADA_US: u64 = 20_000;
/// Lo que espera `dash_sonido_abrir` la respuesta de `sesiones` (si pregunta a quien está delante).
const PLAZO_PERMISO_US: u64 = 60_000_000;

type Rellenar = unsafe extern "C" fn(*mut c_void, i32);

struct Compartido {
    cerrojo: Cerrojo,
    flujo: UnsafeCell<Option<Flujo>>,
}

// SAFETY: `flujo` solo se toca con `cerrojo` tomado (`con_flujo`).
unsafe impl Sync for Compartido {}

static COMPARTIDO: Compartido = Compartido { cerrojo: Cerrojo::nuevo(), flujo: UnsafeCell::new(None) };
/// La función y el dato de quien abrió (0: sin `rellenar`), el aviso del flujo, los bytes de un cuadro y si el hilo
/// tiene que acabar. El número del hilo (0: no hay).
static RELLENAR: AtomicUsize = AtomicUsize::new(0);
static DATO: AtomicUsize = AtomicUsize::new(0);
static AVISO: AtomicU32 = AtomicU32::new(0);
static CUADRO: AtomicU32 = AtomicU32::new(4);
static PARAR: AtomicBool = AtomicBool::new(false);
static HILO: AtomicI64 = AtomicI64::new(0);
/// La llave del servicio (0: aún no), si `sesiones` dijo que no (no se vuelve a preguntar), y el índice del próximo flujo
/// (se turnan: el viejo puede seguir sonando lo que le quedaba).
static LLAVE: AtomicU32 = AtomicU32::new(0);
static NEGADO: AtomicBool = AtomicBool::new(false);
static INDICE: AtomicU32 = AtomicU32::new(0);

fn con_flujo<R>(f: impl FnOnce(&mut Option<Flujo>) -> R) -> R {
    COMPARTIDO.cerrojo.tomar();
    // SAFETY: con el cerrojo tomado, nadie más toca el flujo.
    let r = f(unsafe { &mut *COMPARTIDO.flujo.get() });
    COMPARTIDO.cerrojo.soltar();
    r
}

/// El tamaño del anillo: unos 50 ms de sonido, a la potencia de dos de encima (16 KB a 48 kHz en estéreo), entre 4 y
/// 64 KB.
pub fn tamano_anillo(canales: u32, hz: u32) -> usize {
    let por_segundo = hz as usize * canales as usize * 2;
    (por_segundo / 20).next_power_of_two().clamp(4096, 64 * 1024)
}

/// Lo que se le pide a `rellenar` de `libre` bytes: cuadros enteros.
pub fn a_pedir(libre: usize, cuadro: usize) -> usize {
    libre - libre % cuadro.max(1)
}

/// La llave del servicio: la de la tabla, o la que da `sesiones` (preguntando, si hace falta). 0 si no hay.
fn llave() -> u32 {
    let l = LLAVE.load(Ordering::Relaxed);
    if l != 0 || NEGADO.load(Ordering::Relaxed) {
        return l;
    }
    let l = dashos::llaves::buscar("sonido").unwrap_or_else(|| pedir_a_sesiones().unwrap_or(0));
    if l == 0 {
        NEGADO.store(true, Ordering::Relaxed);
        dashos::println!("  [kit-c] sin el servicio de sonido: no suena");
    }
    LLAVE.store(l, Ordering::Relaxed);
    l
}

/// Como `dashos::canal_pedir`: con la cola de `sesiones` llena, espera sitio, dos segundos como mucho. Va aquí, y no con
/// ella, porque kit-c también se compila en el PC dentro de Dash, con un `dashos` imitado que solo tiene `canal_escribir`.
fn pedir_con_sitio(llave: u32, datos: &[u8], llaves: &[u32]) -> i64 {
    let fin = dashos::ahora_us() + 2_000_000;
    loop {
        let e = dashos::canal_escribir(llave, datos, llaves);
        if e != dashos::E_LIMITE || dashos::ahora_us() >= fin {
            return e;
        }
        dashos::dormir_us(1_000);
    }
}

/// Pide la llave "sonido" a `sesiones` (orden `SERVICIO`).
fn pedir_a_sesiones() -> Option<u32> {
    let sesiones = dashos::llaves::buscar("sesiones")?;
    let nombre = b"sonido";
    let mut m = [0u8; 12 + 6];
    m[0..4].copy_from_slice(&s::SERVICIO.to_le_bytes());
    m[4..8].copy_from_slice(&(nombre.len() as u32).to_le_bytes());
    m[12..].copy_from_slice(nombre);
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 4];
    let mut ll = [0u32; 1];
    let (n, k, _) = if pedir_con_sitio(sesiones, &m, &[suyo]) == 0 {
        dashos::canal_leer_plazo(lectura, &mut r, &mut ll, PLAZO_PERMISO_US)
    } else {
        dashos::cerrar(suyo);
        (-1, 0, 0)
    };
    dashos::cerrar(lectura);
    if n == 4 && i32::from_le_bytes(r) == 0 && k == 1 {
        Some(ll[0])
    } else {
        for &l in &ll[..k.min(1)] {
            dashos::cerrar(l);
        }
        None
    }
}

/// El hilo de `rellenar`: llena el anillo con lo que dé quien abrió, cuando el servicio avisa y cada `CADA_US`.
fn hilo(_: u64) -> u64 {
    let aviso = AVISO.load(Ordering::Acquire);
    let cuadro = CUADRO.load(Ordering::Relaxed) as usize;
    while !PARAR.load(Ordering::Acquire) {
        let libre = con_flujo(|f| f.as_ref().map_or(0, |f| f.libre()));
        let n = a_pedir(libre, cuadro);
        let f = RELLENAR.load(Ordering::Acquire);
        if n > 0 && f != 0 {
            // SAFETY: `f` es la función que dio quien abrió (`dash_sonido_abrir`), con la firma de `Rellenar`; vale hasta
            // `dash_sonido_cerrar`, que espera a que este hilo acabe.
            let f: Rellenar = unsafe { core::mem::transmute::<usize, Rellenar>(f) };
            unsafe { f(DATO.load(Ordering::Relaxed) as *mut c_void, n as i32) };
        }
        let mut b = [0u8; 8];
        let mut ll = [0u32; 1];
        let (r, k, _) = dashos::canal_leer_plazo(aviso, &mut b, &mut ll, CADA_US);
        for &l in &ll[..k.min(1)] {
            dashos::cerrar(l);
        }
        // (el servicio cerró su extremo: el flujo ya no está)
        if r < 0 && r != dashos::E_PLAZO {
            break;
        }
    }
    0
}

/// Abre la corriente: `canales` 1 o 2, `hz` de 8.000 a 192.000, muestras de 16 bits con signo. Con `rellenar`, un hilo
/// le pide las muestras (`rellenar(dato, bytes)`, que las escribe con `dash_sonido_escribir`). Distinto de 0 si se abrió;
/// 0 si no (otra abierta, formato que el servicio no toma, sin servicio o sin permiso).
pub fn abrir(canales: i32, hz: i32, rellenar: Option<Rellenar>, dato: *mut c_void) -> i32 {
    if !(1..=2).contains(&canales) || !(8_000..=192_000).contains(&hz) || HILO.load(Ordering::Acquire) != 0 {
        return 0;
    }
    if con_flujo(|f| f.is_some()) {
        return 0;
    }
    let llave = llave();
    if llave == 0 {
        return 0;
    }
    let (canales, hz) = (canales as u32, hz as u32);
    let indice = INDICE.fetch_add(1, Ordering::Relaxed) % 8;
    let tam = tamano_anillo(canales, hz);
    let Some(flujo) = sonido_cliente::abrir_en(llave, sonido_cliente::I16, canales, hz, VA_ANILLO, tam, indice) else {
        dashos::memoria_quitar(VA_ANILLO);
        dashos::println!("  [kit-c] el servicio de sonido no abre la corriente");
        return 0;
    };
    let aviso = flujo.aviso();
    con_flujo(|f| *f = Some(flujo));
    AVISO.store(aviso, Ordering::Release);
    CUADRO.store(2 * canales, Ordering::Relaxed);
    DATO.store(dato as usize, Ordering::Relaxed);
    RELLENAR.store(rellenar.map_or(0, |f| f as usize), Ordering::Release);
    PARAR.store(false, Ordering::Release);
    dashos::println!("  [kit-c] corriente de sonido: {} canales, {} Hz, anillo de {} bytes{}", canales, hz, tam, if rellenar.is_some() { ", con hilo" } else { "" });
    if rellenar.is_some() {
        let pila = dashos::memoria_crear(PILA);
        if (pila as i32) <= 0 || dashos::memoria_proyectar(pila, VA_PILA, true) != 0 {
            cerrar();
            return 0;
        }
        dashos::cerrar(pila);
        // SAFETY: `VA_PILA` acaba de proyectarse (`PILA` bytes, escribible) y solo la usa el hilo hasta `cerrar`, que
        // espera a que acabe antes de quitarla.
        let pila = unsafe { core::slice::from_raw_parts_mut(VA_PILA as *mut u8, PILA) };
        let h = dashos::hilos::crear(hilo, 0, pila, 0);
        if h <= 0 {
            dashos::memoria_quitar(VA_PILA);
            cerrar();
            return 0;
        }
        HILO.store(h, Ordering::Release);
    }
    1
}

/// Escribe `datos` en el anillo. Sin `rellenar`, espera a que quepa todo; con él, escribe lo que quepa. Devuelve los bytes
/// escritos (0 sin corriente).
pub fn escribir(mut datos: &[u8]) -> usize {
    let mut hechos = 0;
    loop {
        let Some(n) = con_flujo(|f| f.as_mut().map(|f| f.escribir(datos))) else { return hechos };
        hechos += n;
        datos = &datos[n..];
        if datos.is_empty() || RELLENAR.load(Ordering::Acquire) != 0 {
            return hechos;
        }
        // (sin hilo, este es el único que lee el aviso)
        let mut b = [0u8; 8];
        let mut ll = [0u32; 1];
        let (r, k, _) = dashos::canal_leer_plazo(AVISO.load(Ordering::Acquire), &mut b, &mut ll, CADA_US);
        for &l in &ll[..k.min(1)] {
            dashos::cerrar(l);
        }
        if r < 0 && r != dashos::E_PLAZO {
            return hechos;
        }
    }
}

/// Cierra la corriente: para el hilo (esperando a que acabe) y el servicio suena lo que quede.
pub fn cerrar() {
    PARAR.store(true, Ordering::Release);
    let h = HILO.swap(0, Ordering::AcqRel);
    if h > 0 {
        dashos::hilos::unir(h as u64);
        dashos::memoria_quitar(VA_PILA);
    }
    RELLENAR.store(0, Ordering::Release);
    if let Some(f) = con_flujo(|f| f.take()) {
        f.soltar();
    }
    // (el servicio ya no escribe en el aviso de un flujo que se cierra: el extremo de aquí se puede cerrar)
    let aviso = AVISO.swap(0, Ordering::AcqRel);
    if aviso != 0 {
        dashos::cerrar(aviso);
    }
}
