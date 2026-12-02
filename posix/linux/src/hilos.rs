//! Los hilos (P2, docs/POSIX_LOOP.md): `pthread_create` de relibc llama a `__dashos_posix_clonar` (el parche
//! `posix/parches/relibc/0001-hilos-dashos.patch` cambia su `clone` de Linux por esto), y aquí se crea el hilo con la
//! llamada 40 del kernel (`hilo_crear`). Y `futex` con las llamadas 42 y 43 (`esperar` y `despertar`).
//!
//! **La pila.** relibc deja en lo alto de la pila del hilo nuevo la función que lo arranca y sus argumentos, y el hijo
//! de Linux los saca y la llama. Aquí lo hace `__dashos_posix_trampolin`: el kernel lo arranca con la pila alineada a 16
//! (lo pide) y con la de relibc en el argumento, que pasa a ser la pila de verdad antes de sacar nada.
//!
//! **Acabar.** relibc acaba un hilo y el proceso con la misma llamada (`exit`); se distinguen por la pila: la del hilo
//! principal es la del ELF (por debajo de los 2 GB) y las de los demás, memoria de `mmap` (desde los 4 GB). Un hilo
//! acabado hay que unirlo (`hilo_unir`) para que el kernel lo suelte (como mucho 256 sin unir): lo hace el siguiente
//! `pthread_create`.
//!
//! **Su número.** `gettid` es el número del hilo en el kernel; el del principal, el del proceso.

use crate::{EAGAIN, EFAULT, EINVAL, error};
use core::cell::{Cell, UnsafeCell};
use dashos::hilos::Cerrojo;

const ETIMEDOUT: isize = 110;
const MAX_HILOS: usize = 256;
/// Desde aquí, la memoria de `mmap` (`memoria.rs`): una pila ahí es de un hilo nuevo.
const PILAS_DE_HILOS: usize = 1 << 32;

#[derive(Clone, Copy)]
struct Hilo {
    numero: u64,
    /// La pila que dio relibc: lo más alto que usa el hilo.
    pila: usize,
    acabado: bool,
    /// La memoria de la pila (de `mmap`), que se suelta al unirlo: el hilo no puede soltar la suya.
    memoria: (usize, usize),
}

struct Tabla {
    hilos: [Option<Hilo>; MAX_HILOS],
}

struct Cerrada {
    cerrojo: Cerrojo,
    tabla: UnsafeCell<Tabla>,
}

// SAFETY: la tabla solo se toca con el cerrojo tomado.
unsafe impl Sync for Cerrada {}

static HILOS: Cerrada = Cerrada { cerrojo: Cerrojo::nuevo(), tabla: UnsafeCell::new(Tabla { hilos: [None; MAX_HILOS] }) };

fn con_tabla<R>(f: impl FnOnce(&mut Tabla) -> R) -> R {
    HILOS.cerrojo.tomar();
    // SAFETY: con el cerrojo tomado.
    let r = f(unsafe { &mut *HILOS.tabla.get() });
    HILOS.cerrojo.soltar();
    r
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    ".text",
    ".global __dashos_posix_trampolin",
    "__dashos_posix_trampolin:",
    // La pila de relibc, que llega en el argumento: la función y sus seis argumentos, como el hijo de `clone`.
    "    mov rsp, rdi",
    "    pop rax",
    "    pop rdi",
    "    pop rsi",
    "    pop rdx",
    "    pop rcx",
    "    pop r8",
    "    pop r9",
    "    call rax",
    "    xor edi, edi",
    "    call __dashos_posix_fin_hilo",
    "    ud2",
);

#[cfg(target_arch = "aarch64")]
core::arch::global_asm!(
    ".text",
    ".global __dashos_posix_trampolin",
    "__dashos_posix_trampolin:",
    "    mov sp, x0",
    "    ldp x8, x0, [sp], #16",
    "    ldp x1, x2, [sp], #16",
    "    ldp x3, x4, [sp], #16",
    "    ldr x5, [sp], #16",
    "    blr x8",
    "    mov x0, #0",
    "    bl __dashos_posix_fin_hilo",
    "    brk #0",
);

unsafe extern "C" {
    fn __dashos_posix_trampolin() -> !;
}

/// Une los hilos que ya acabaron (el kernel los suelta).
fn unir_acabados() {
    let mut acabados = [(0u64, (0usize, 0usize)); MAX_HILOS];
    let n = con_tabla(|t| {
        let mut n = 0;
        for h in t.hilos.iter_mut() {
            if let Some(x) = h
                && x.acabado
            {
                acabados[n] = (x.numero, x.memoria);
                n += 1;
                *h = None;
            }
        }
        n
    });
    // Fuera del cerrojo: un hilo que acaba lo toma antes de salir.
    for &(h, (base, largo)) in &acabados[..n] {
        dashos::hilos::unir(h);
        if largo > 0 {
            crate::memoria::munmap(base, largo);
        }
    }
}

/// Lo llama `rlct_clone` de relibc (el parche): un hilo nuevo con la pila `pila`. Su número, o `-EAGAIN`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __dashos_posix_clonar(pila: *mut usize) -> usize {
    unir_acabados();
    let pila = pila as usize;
    let numero = dashos::hilos::crear_crudo(__dashos_posix_trampolin as *const () as usize, pila & !15, pila as u64, 0);
    if numero < 0 {
        return error(if numero == dashos::E_ARGUMENTO { EINVAL } else { EAGAIN });
    }
    let apuntado = con_tabla(|t| match t.hilos.iter_mut().find(|h| h.is_none()) {
        Some(h) => {
            *h = Some(Hilo { numero: numero as u64, pila, acabado: false, memoria: (0, 0) });
            true
        }
        None => false,
    });
    if !apuntado {
        // No puede pasar: el kernel no da más de 256 sin unir. Si pasara, el hilo corre igual; solo no se unirá.
        crate::consola::al_registro(b"posix: tabla de hilos llena\n");
    }
    numero as usize
}

fn pila_actual() -> usize {
    let sp: usize;
    // SAFETY: solo lee el puntero de pila.
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::asm!("mov {}, rsp", out(reg) sp, options(nomem, nostack))
    };
    #[cfg(target_arch = "aarch64")]
    unsafe {
        core::arch::asm!("mov {}, sp", out(reg) sp, options(nomem, nostack))
    };
    sp
}

/// El hilo de esta pila (el de pila más baja que esté por encima).
fn este(t: &mut Tabla) -> Option<&mut Hilo> {
    let sp = pila_actual();
    t.hilos.iter_mut().flatten().filter(|h| h.pila >= sp).min_by_key(|h| h.pila)
}

/// Si quien llama es un hilo de `pthread_create` (y no el principal).
pub(crate) fn es_hilo() -> bool {
    pila_actual() >= PILAS_DE_HILOS
}

/// Acaba el hilo que llama (no el proceso) con `codigo`, y lo deja apuntado para unirlo.
#[unsafe(no_mangle)]
pub extern "C" fn __dashos_posix_fin_hilo(codigo: usize) -> ! {
    acabar(codigo, (0, 0))
}

/// Lo llama `exit_thread` de relibc (el parche): acaba el hilo, y su pila (`pila`, `largo`) se suelta al unirlo.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __dashos_posix_salir_hilo(pila: *mut (), largo: usize) -> ! {
    acabar(0, (pila as usize, largo))
}

fn acabar(codigo: usize, memoria: (usize, usize)) -> ! {
    con_tabla(|t| {
        if let Some(h) = este(t) {
            h.acabado = true;
            h.memoria = memoria;
        }
    });
    dashos::salir(codigo as u64)
}

#[thread_local]
static TID: Cell<usize> = Cell::new(0);

/// `gettid`: el número del hilo en el kernel; el del principal, el del proceso.
pub(crate) fn gettid() -> usize {
    if !es_hilo() {
        return crate::PID;
    }
    if TID.get() == 0 {
        let n = con_tabla(|t| este(t).map(|h| h.numero as usize)).unwrap_or(crate::PID);
        TID.set(n);
    }
    TID.get()
}

/// `futex`: `FUTEX_WAIT` y `FUTEX_WAIT_BITSET` con `esperar` (con plazo relativo o absoluto), y `FUTEX_WAKE` y
/// `FUTEX_WAKE_BITSET` con `despertar`. El conjunto de bits no se mira: despierta a quien sea.
pub(crate) fn futex(palabra: usize, op: usize, valor: u32, plazo: *const [i64; 2]) -> usize {
    const FUTEX_WAIT: usize = 0;
    const FUTEX_WAKE: usize = 1;
    const FUTEX_WAIT_BITSET: usize = 9;
    const FUTEX_WAKE_BITSET: usize = 10;
    const FUTEX_CLOCK_REALTIME: usize = 256;
    if palabra == 0 || palabra % 4 != 0 {
        return error(if palabra == 0 { EFAULT } else { EINVAL });
    }
    match op & 127 {
        FUTEX_WAIT | FUTEX_WAIT_BITSET => {
            let us = if plazo.is_null() {
                0
            } else {
                // SAFETY: un `struct timespec` del programa.
                let [s, ns] = unsafe { *plazo };
                let ns_pedidos = s.max(0) as u64 * 1_000_000_000 + ns.max(0) as u64;
                let ns_falta = if op & 127 == FUTEX_WAIT {
                    ns_pedidos
                } else {
                    let ahora = if op & FUTEX_CLOCK_REALTIME != 0 { crate::hora_real() } else { dashos::ahora_ns() };
                    ns_pedidos.saturating_sub(ahora)
                };
                if ns_falta == 0 {
                    return error(ETIMEDOUT);
                }
                ns_falta.div_ceil(1000).max(1)
            };
            match dashos::hilos::esperar_en(palabra, valor, us) {
                0 => 0,
                1 => error(EAGAIN),
                dashos::E_PLAZO => error(ETIMEDOUT),
                _ => error(EFAULT),
            }
        }
        FUTEX_WAKE | FUTEX_WAKE_BITSET => {
            let r = dashos::hilos::despertar_en(palabra, valor as u64);
            if r < 0 { error(EFAULT) } else { r as usize }
        }
        _ => error(crate::ENOSYS),
    }
}
