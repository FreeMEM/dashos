//! Para las pruebas: dos hilos que llenan la cola de un servicio sin parar, para ver si lo que se le pide mientras llega igual
//! (docs/bitacoras/cola-llena.md). Una inundación por programa: las pilas son fijas.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};

/// La pila de un hilo.
#[repr(align(16))]
struct Pila(UnsafeCell<[u8; 16 * 1024]>);
// SAFETY: solo la usa el hilo al que se le da, en `empezar`, que se llama una vez.
unsafe impl Sync for Pila {}

static PILAS: [Pila; 2] = [const { Pila(UnsafeCell::new([0; 16 * 1024])) }; 2];
static SIGUE: AtomicU32 = AtomicU32::new(0);
static LLAVE: AtomicU32 = AtomicU32::new(0);
static MENSAJE: AtomicU64 = AtomicU64::new(0);
static LARGO: AtomicU32 = AtomicU32::new(0);
static LLENA: AtomicU32 = AtomicU32::new(0);

fn mandar(_: u64) -> u64 {
    let m = MENSAJE.load(SeqCst).to_le_bytes();
    let m = &m[..LARGO.load(SeqCst) as usize];
    while SIGUE.load(SeqCst) != 0 {
        if dashos::canal_escribir(LLAVE.load(SeqCst), m, &[]) == dashos::E_LIMITE {
            LLENA.fetch_add(1, SeqCst);
        }
    }
    0
}

/// Empieza a mandar `mensaje` (8 bytes como mucho) por `llave`, y espera un poco a que la cola se llene. Una sola vez.
pub fn empezar(llave: u32, mensaje: &[u8]) {
    if SIGUE.swap(1, SeqCst) != 0 || LARGO.load(SeqCst) != 0 {
        return;
    }
    let mut m = [0u8; 8];
    m[..mensaje.len()].copy_from_slice(mensaje);
    MENSAJE.store(u64::from_le_bytes(m), SeqCst);
    LARGO.store(mensaje.len() as u32, SeqCst);
    LLAVE.store(llave, SeqCst);
    for pila in &PILAS {
        // SAFETY: cada pila es de su hilo y de nadie más; aquí solo se llega una vez.
        dashos::hilos::crear(mandar, 0, unsafe { &mut *pila.0.get() }, 0);
    }
    dashos::dormir_us(20_000);
}

/// Cuántas veces no cupo un mensaje: con más de cero, la cola estaba llena.
pub fn llenas() -> u32 {
    LLENA.load(SeqCst)
}

pub fn parar() {
    SIGUE.store(0, SeqCst);
}
