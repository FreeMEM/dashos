//! A2 (`docs/CAJA_LINUX_X86_LOOP.md`): los programas Amiga que se piden desde DashOS (el dock, por `sesiones`), a la
//! caja de usar (`caja.c`, `CAJA_USO`).
//!
//! Al arrancar su servidor, la caja se apunta en `sesiones` (`ESCUCHAR_LANZAR`, por la llave de `sesiones`) con el
//! lado de escribir de un canal que solo ella lee; por ahí le llegan los `LANZAR_AMIGA`, y solo los puede mandar
//! `sesiones`. Un hilo los lee y los deja en una cola fija (no reserva memoria: el montón de Rust de la caja no tiene
//! cerrojo y es del hilo principal). En cada llamada nativa del hilo principal, si hay uno en cola y la tarea en marcha
//! es el servidor (`pruebas68k/servidor.c`), se le pone en su variable local `DashOS-lanzar`, que él mira cada 200 ms.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use caja_exec::Memoria;
use dashos::protocolo::sesiones as s;

use crate::Caja;
use crate::preguntador::llave_sesiones;

/// El nombre de la tarea del servidor (`caja.c`) y su variable.
const SERVIDOR: &[u8] = b"servidor-amiga";
const VARIABLE: &[u8] = b"DashOS-lanzar";
/// Lo más que se espera a que `sesiones` conteste al apuntarse.
const ESPERA_US: u64 = 10_000_000;
/// Peticiones en cola, como mucho (las de más se tiran).
const COLA: usize = 8;

struct Cola {
    datos: UnsafeCell<[[u8; s::MAX_CAMINO_AMIGA]; COLA]>,
    largos: [AtomicUsize; COLA],
}
// SEGURIDAD: un solo productor (el hilo) y un solo consumidor (el principal). Una ranura la escribe el hilo solo con su
// largo a 0 y la lee el principal solo con su largo distinto de 0; el largo se publica con Release y se lee con Acquire.
unsafe impl Sync for Cola {}
static PEDIDOS: Cola = Cola { datos: UnsafeCell::new([[0; s::MAX_CAMINO_AMIGA]; COLA]), largos: [const { AtomicUsize::new(0) }; COLA] };
static ENTRA: AtomicUsize = AtomicUsize::new(0);
static SALE: AtomicUsize = AtomicUsize::new(0);

struct Pila(UnsafeCell<[u8; 16 << 10]>);
// SEGURIDAD: solo la usa el hilo, que se crea una vez.
unsafe impl Sync for Pila {}
static PILA: Pila = Pila(UnsafeCell::new([0; 16 << 10]));
static ESCUCHA: AtomicBool = AtomicBool::new(false);

/// Se apunta en `sesiones` y escucha en un hilo. Sin `sesiones`, nada.
#[unsafe(no_mangle)]
pub extern "C" fn caja_lanzar_escuchar() {
    if ESCUCHA.swap(true, Ordering::AcqRel) {
        return;
    }
    let (lectura, escritura) = dashos::canal_crear();
    let (resp, vuelta) = dashos::canal_crear();
    if dashos::canal_escribir(llave_sesiones(), &s::ESCUCHAR_LANZAR.to_le_bytes(), &[vuelta, escritura]) != 0 {
        for k in [lectura, escritura, resp, vuelta] {
            dashos::cerrar(k);
        }
        crate::di("sin sesiones: nadie le pedirá programas");
        return;
    }
    let mut b = [0u8; 4];
    let (n, _, _) = dashos::canal_leer_plazo(resp, &mut b, &mut [], ESPERA_US);
    dashos::cerrar(resp);
    if n != 4 || i32::from_le_bytes(b) != 0 {
        crate::di(&alloc::format!("sesiones no le pasa los programas que se piden ({})", if n == 4 { i32::from_le_bytes(b) as i64 } else { n }));
        dashos::cerrar(lectura);
        return;
    }
    // SEGURIDAD: `ESCUCHA` asegura que solo se llega aquí una vez; la pila es del hilo desde ahora.
    let pila = unsafe { &mut *PILA.0.get() };
    if dashos::hilos::crear(hilo, lectura as u64, pila, 0) < 0 {
        crate::di("sin hilo para los programas que se piden");
        return;
    }
    crate::di("escucha los programas que pide DashOS");
}

fn hilo(lectura: u64) -> u64 {
    let mut b = [0u8; 8 + s::MAX_CAMINO_AMIGA];
    loop {
        let (n, _) = dashos::canal_leer(lectura as u32, &mut b, &mut []);
        if n == dashos::E_CERRADO {
            return 0;
        }
        if n < 8 || u32::from_le_bytes(b[0..4].try_into().unwrap()) != s::LANZAR_AMIGA {
            continue;
        }
        let largo = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
        if largo == 0 || largo > s::MAX_CAMINO_AMIGA || 8 + largo > n as usize {
            continue;
        }
        let i = ENTRA.load(Ordering::Relaxed);
        let k = i % COLA;
        if PEDIDOS.largos[k].load(Ordering::Acquire) != 0 {
            continue; // llena: se tira
        }
        // SEGURIDAD: la ranura `k` está libre (largo 0): solo este hilo la toca hasta publicar su largo.
        unsafe { (&mut (*PEDIDOS.datos.get())[k])[..largo].copy_from_slice(&b[8..8 + largo]) };
        PEDIDOS.largos[k].store(largo, Ordering::Release);
        ENTRA.store(i + 1, Ordering::Relaxed);
    }
}

/// En cada llamada nativa del hilo principal: si hay un pedido y la tarea en marcha es el servidor, se lo pone en su
/// variable (si no tiene ya uno sin leer).
pub(crate) fn poner(c: &mut Caja) {
    let i = SALE.load(Ordering::Relaxed);
    let k = i % COLA;
    let largo = PEDIDOS.largos[k].load(Ordering::Acquire);
    if largo == 0 {
        return;
    }
    let t = c.ex.tarea_actual();
    let es_el_servidor = c.ex.mem.leer32(t.wrapping_add(10)).ok().filter(|&d| d != 0).and_then(|d| c.ex.leer_cadena(d).ok()).is_some_and(|n| n.as_bytes() == SERVIDOR);
    if !es_el_servidor {
        return;
    }
    // SEGURIDAD: la ranura `k` tiene largo publicado: el hilo no la toca hasta que vuelva a 0.
    let valor = unsafe { &(&(*PEDIDOS.datos.get())[k])[..largo] };
    if c.dos.poner_local(t, VARIABLE, valor) {
        crate::di(&alloc::format!("DashOS pide {}", core::str::from_utf8(valor).unwrap_or("?")));
        PEDIDOS.largos[k].store(0, Ordering::Release);
        SALE.store(i + 1, Ordering::Relaxed);
    }
}
