//! `mmap`, `munmap` y `mprotect` de memoria anónima, con objetos de memoria de DashOS (`memoria_crear`, de 16 MB como
//! mucho cada uno) proyectados seguidos. El programa no elige sitio: lo nuevo va desde los 4 GB hacia arriba (el tramo
//! libre del mapa de un proceso, docs/referencia/kernel.md), salvo con `MAP_FIXED`.
//!
//! Sin montón: la tabla de trozos es fija, porque quien pide memoria aquí es el propio asignador de relibc.

use crate::{ENOMEM, ENOSYS, EINVAL, ENODEV, error};
use core::cell::UnsafeCell;


const PAGINA: usize = 4096;
/// Lo que mide como mucho un objeto de `memoria_crear`.
const TROZO: usize = 16 << 20;
const DESDE: usize = 1 << 32;
const HASTA: usize = 128 << 30;
const MAX_TROZOS: usize = 4096;

const PROT_WRITE: usize = 2;
const PROT_EXEC: usize = 4;
const MAP_FIXED: usize = 0x10;
const MAP_ANONYMOUS: usize = 0x20;
const MAP_FIXED_NOREPLACE: usize = 0x10_0000;

#[derive(Clone, Copy)]
struct Trozo {
    va: usize,
    largo: usize,
    /// Con memoria detrás; si no, solo reservado (`PROT_NONE`), hasta que un `mprotect` le dé permisos.
    puesto: bool,
}

struct Tabla {
    trozos: [Trozo; MAX_TROZOS],
    n: usize,
    /// Lo repartido desde `DESDE` (a cero al empezar: así la tabla va en .bss y no ocupa en el ELF).
    repartido: usize,
}

struct Cerrada {
    cerrojo: dashos::hilos::Cerrojo,
    tabla: UnsafeCell<Tabla>,
}

// SAFETY: la tabla solo se toca con el cerrojo tomado (`con_tabla`).
unsafe impl Sync for Cerrada {}

static TABLA: Cerrada = Cerrada {
    cerrojo: dashos::hilos::Cerrojo::nuevo(),
    tabla: UnsafeCell::new(Tabla { trozos: [Trozo { va: 0, largo: 0, puesto: false }; MAX_TROZOS], n: 0, repartido: 0 }),
};

fn con_tabla<R>(f: impl FnOnce(&mut Tabla) -> R) -> R {
    TABLA.cerrojo.tomar();
    // SAFETY: el cerrojo está tomado: nadie más la toca.
    let r = f(unsafe { &mut *TABLA.tabla.get() });
    TABLA.cerrojo.soltar();
    r
}

/// Pone memoria en `[va, va + largo)`, trozo a trozo; si algo falla, quita lo puesto.
fn poner(t: &mut Tabla, va: usize, largo: usize, escribir: bool) -> Result<(), ()> {
    let primero = t.n;
    let mut hecho = 0;
    while hecho < largo {
        let tramo = (largo - hecho).min(TROZO);
        if t.n == MAX_TROZOS || proyectar(va + hecho, tramo, escribir).is_err() {
            for i in primero..t.n {
                dashos::memoria_quitar(t.trozos[i].va);
            }
            t.n = primero;
            return Err(());
        }
        t.trozos[t.n] = Trozo { va: va + hecho, largo: tramo, puesto: true };
        t.n += 1;
        hecho += tramo;
    }
    Ok(())
}

fn proyectar(va: usize, largo: usize, escribir: bool) -> Result<(), ()> {
    let llave = dashos::llamada(7, [largo as u64, 0, 0, 0, 0]).0 as i64;
    if llave <= 0 {
        return Err(());
    }
    let r = dashos::memoria_proyectar(llave as u32, va, escribir);
    dashos::cerrar(llave as u32);
    if r == 0 { Ok(()) } else { Err(()) }
}

/// Quita los trozos que caen enteros en `[va, va + largo)`.
fn quitar(t: &mut Tabla, va: usize, largo: usize) {
    let mut i = 0;
    while i < t.n {
        let k = t.trozos[i];
        if k.va >= va && k.va + k.largo <= va + largo {
            if k.puesto {
                dashos::memoria_quitar(k.va);
            }
            t.n -= 1;
            t.trozos[i] = t.trozos[t.n];
        } else {
            i += 1;
        }
    }
}

pub fn mmap(dir: usize, largo: usize, prot: usize, banderas: usize, _fd: isize, _desplazamiento: usize) -> usize {
    if largo == 0 {
        return error(EINVAL);
    }
    if banderas & MAP_ANONYMOUS == 0 {
        // Ficheros proyectados: P4.
        return error(ENODEV);
    }
    if prot & PROT_EXEC != 0 {
        return error(ENOSYS);
    }
    let largo = largo.div_ceil(PAGINA) * PAGINA;
    let fija = banderas & (MAP_FIXED | MAP_FIXED_NOREPLACE) != 0;
    if fija && dir % PAGINA != 0 {
        return error(EINVAL);
    }
    con_tabla(|t| {
        let va = if fija {
            if banderas & MAP_FIXED != 0 {
                quitar(t, dir, largo);
            }
            dir
        } else {
            if DESDE + t.repartido + largo > HASTA {
                return error(ENOMEM);
            }
            let va = DESDE + t.repartido;
            t.repartido += largo;
            va
        };
        if prot == 0 {
            if t.n == MAX_TROZOS {
                return error(ENOMEM);
            }
            t.trozos[t.n] = Trozo { va, largo, puesto: false };
            t.n += 1;
            return va;
        }
        match poner(t, va, largo, prot & PROT_WRITE != 0) {
            Ok(()) => va,
            Err(()) => error(ENOMEM),
        }
    })
}

/// Un tramo de direcciones libre de `largo` bytes, sin memoria detrás: para proyectar ahí la de otro (la de una
/// conexión de red, que da el servicio). Se suelta con `munmap`.
pub(crate) fn reservar(largo: usize) -> Option<usize> {
    let r = mmap(0, largo, 0, MAP_ANONYMOUS, -1, 0);
    ((r as isize) > 0).then_some(r)
}

pub fn munmap(dir: usize, largo: usize) -> usize {
    if dir % PAGINA != 0 || largo == 0 {
        return error(EINVAL);
    }
    con_tabla(|t| quitar(t, dir, largo.div_ceil(PAGINA) * PAGINA));
    0
}

/// Solo lo que hace falta para las pilas con página de guarda: dar permisos a lo reservado con `PROT_NONE`. Quitar
/// permisos a lo que ya tiene memoria no se hace (se deja como está).
pub fn mprotect(dir: usize, largo: usize, prot: usize) -> usize {
    if dir % PAGINA != 0 {
        return error(EINVAL);
    }
    if prot == 0 {
        return 0;
    }
    if prot & PROT_EXEC != 0 {
        return error(ENOSYS);
    }
    let largo = largo.div_ceil(PAGINA) * PAGINA;
    con_tabla(|t| {
        // Lo reservado que cae en el tramo: se parte en lo de antes, el tramo y lo de después.
        let mut i = 0;
        while i < t.n {
            let k = t.trozos[i];
            let (ini, fin) = (k.va.max(dir), (k.va + k.largo).min(dir + largo));
            if k.puesto || ini >= fin {
                i += 1;
                continue;
            }
            t.n -= 1;
            t.trozos[i] = t.trozos[t.n];
            for (a, b) in [(k.va, ini), (fin, k.va + k.largo)] {
                if b > a && t.n < MAX_TROZOS {
                    t.trozos[t.n] = Trozo { va: a, largo: b - a, puesto: false };
                    t.n += 1;
                }
            }
            if poner(t, ini, fin - ini, prot & PROT_WRITE != 0).is_err() {
                return error(ENOMEM);
            }
        }
        0
    })
}
