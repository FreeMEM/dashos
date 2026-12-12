//! `mmap`, `munmap` y `mprotect` de memoria anónima, con objetos de memoria de DashOS (`memoria_crear`, de 16 MB como
//! mucho cada uno) proyectados seguidos. El programa no elige sitio: lo nuevo va desde los 4 GB hacia arriba (el tramo
//! libre del mapa de un proceso, docs/referencia/kernel.md), salvo con `MAP_FIXED`.
//!
//! Sin montón: la tabla de trozos es fija, porque quien pide memoria aquí es el propio asignador de relibc.
//!
//! **Ficheros (P4).** Un fichero proyectado es memoria anónima con lo que tiene el fichero copiado dentro (lo que pasa
//! de su final, a cero). Con `MAP_SHARED` y para escribir, lo cambiado vuelve al fichero con `msync` y al quitarla
//! (`munmap`, o al tapar el tramo con otro `MAP_FIXED`), hasta el tamaño que tenga el fichero entonces; la proyección
//! retiene el fichero aunque el programa cierre su descriptor. Lo que otro escriba en el fichero no se ve en la
//! proyección, y dos proyecciones del mismo fichero no se ven entre ellas: cada una es su copia. Un `memfd` (R5,
//! `memfd.rs`) sí: se proyecta su objeto de memoria.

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
const MAP_SHARED: usize = 0x01;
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

/// Las proyecciones de ficheros con `MAP_SHARED` y para escribir: dónde, cuánto, el abierto retenido y desde dónde.
#[derive(Clone, Copy)]
struct Compartida {
    va: usize,
    largo: usize,
    abierto: usize,
    desde: u64,
}

const MAX_COMPARTIDAS: usize = 64;

struct Compartidas {
    cerrojo: dashos::hilos::Cerrojo,
    lista: UnsafeCell<([Option<Compartida>; MAX_COMPARTIDAS],)>,
}

// SAFETY: la lista solo se toca con el cerrojo tomado.
unsafe impl Sync for Compartidas {}

static COMPARTIDAS: Compartidas = Compartidas { cerrojo: dashos::hilos::Cerrojo::nuevo(), lista: UnsafeCell::new(([None; MAX_COMPARTIDAS],)) };

fn con_compartidas<R>(f: impl FnOnce(&mut [Option<Compartida>; MAX_COMPARTIDAS]) -> R) -> R {
    COMPARTIDAS.cerrojo.tomar();
    // SAFETY: el cerrojo está tomado.
    let r = f(unsafe { &mut (*COMPARTIDAS.lista.get()).0 });
    COMPARTIDAS.cerrojo.soltar();
    r
}

/// Devuelve al fichero lo de las proyecciones compartidas que caen en `[va, va + largo)`; con `soltar`, además las
/// olvida y suelta su fichero.
fn devolver(va: usize, largo: usize, soltar: bool) -> Result<(), isize> {
    let afectadas: [Option<Compartida>; MAX_COMPARTIDAS] = con_compartidas(|l| {
        let mut v = [None; MAX_COMPARTIDAS];
        for (i, c) in l.iter_mut().enumerate() {
            if let Some(x) = *c
                && x.va < va + largo
                && va < x.va + x.largo
            {
                v[i] = Some(x);
                if soltar {
                    *c = None;
                }
            }
        }
        v
    });
    let mut r = Ok(());
    for x in afectadas.into_iter().flatten() {
        // SAFETY: la proyección es del programa y sigue puesta (se quita después).
        let datos = unsafe { core::slice::from_raw_parts(x.va as *const u8, x.largo) };
        if let Err(e) = crate::ficheros::escribir_retenido(x.abierto, x.desde, datos) {
            r = Err(e);
        }
        if soltar {
            crate::ficheros::soltar_retenido(x.abierto);
        }
    }
    r
}

/// `msync`: lo cambiado en las proyecciones compartidas de ese tramo, al fichero.
pub fn msync(dir: usize, largo: usize, _banderas: usize) -> usize {
    if dir % PAGINA != 0 {
        return error(EINVAL);
    }
    match devolver(dir, largo.max(1), false) {
        Ok(()) => 0,
        Err(e) => error(e),
    }
}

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

pub fn mmap(dir: usize, largo: usize, prot: usize, banderas: usize, fd: isize, desplazamiento: usize) -> usize {
    if largo == 0 {
        return error(EINVAL);
    }
    if banderas & MAP_ANONYMOUS == 0 {
        return mmap_fichero(dir, largo, prot, banderas, fd, desplazamiento);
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
                let _ = devolver(dir, largo, true);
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

/// R5: proyecta entero el objeto de memoria `llave` (que mide `cabe` bytes) en un tramo nuevo, para escribir o solo para
/// leer. El trozo apuntado mide `largo` (lo que pidió el `mmap`): `munmap` de ese tramo quita la proyección entera. El
/// resto del objeto queda reservado detrás, sin dar a nadie.
pub(crate) fn proyectar_objeto(llave: u32, cabe: usize, largo: usize, escribir: bool) -> Result<usize, isize> {
    let cabe = cabe.div_ceil(PAGINA) * PAGINA;
    let largo = largo.div_ceil(PAGINA).max(1) * PAGINA;
    con_tabla(|t| {
        if t.n == MAX_TROZOS || DESDE + t.repartido + cabe > HASTA {
            return Err(ENOMEM);
        }
        let va = DESDE + t.repartido;
        t.repartido += cabe;
        if dashos::memoria_proyectar(llave, va, escribir) != 0 {
            return Err(ENOMEM);
        }
        t.trozos[t.n] = Trozo { va, largo: largo.min(cabe), puesto: true };
        t.n += 1;
        Ok(va)
    })
}

/// Un tramo de direcciones libre de `largo` bytes, sin memoria detrás: para proyectar ahí la de otro (la de una
/// conexión de red, que da el servicio). Se suelta con `munmap`.
pub(crate) fn reservar(largo: usize) -> Option<usize> {
    let r = mmap(0, largo, 0, MAP_ANONYMOUS, -1, 0);
    ((r as isize) > 0).then_some(r)
}

/// Un fichero proyectado: memoria anónima para escribir (para copiar el fichero dentro) con su contenido.
fn mmap_fichero(dir: usize, largo: usize, prot: usize, banderas: usize, fd: isize, desplazamiento: usize) -> usize {
    if fd < 0 || desplazamiento % PAGINA != 0 {
        return error(if fd < 0 { crate::EBADF } else { EINVAL });
    }
    // R5: un `memfd` es un objeto de memoria: se proyecta él (compartido de verdad), no una copia.
    if let Some(m) = crate::ficheros::memfd_para_proyectar(fd as usize) {
        let Some((llave, cabe, puede_escribir)) = m else { return error(crate::ENXIO) };
        if desplazamiento != 0 || banderas & (MAP_FIXED | MAP_FIXED_NOREPLACE) != 0 || prot & PROT_EXEC != 0 {
            return error(EINVAL);
        }
        if prot & PROT_WRITE != 0 && !puede_escribir {
            return error(crate::EACCES);
        }
        if largo as u64 > cabe {
            return error(crate::ENXIO);
        }
        return match proyectar_objeto(llave, cabe as usize, largo, prot & PROT_WRITE != 0) {
            Ok(va) => va,
            Err(e) => error(e),
        };
    }
    // Que sea un fichero (no la consola ni un socket), y retenido si los cambios han de volver a él.
    let compartida = banderas & MAP_SHARED != 0 && prot & PROT_WRITE != 0;
    let retenido = match crate::ficheros::retener(fd as usize) {
        Ok(x) => x,
        Err(e) => return error(if e == crate::EBADF { e } else { ENODEV }),
    };
    if !compartida {
        crate::ficheros::soltar_retenido(retenido.0);
    }
    let va = mmap(dir, largo, PROT_WRITE | 1, (banderas & !MAP_SHARED) | MAP_ANONYMOUS, -1, 0);
    if (va as isize) < 0 {
        if compartida {
            crate::ficheros::soltar_retenido(retenido.0);
        }
        return va;
    }
    let largo = largo.div_ceil(PAGINA) * PAGINA;
    // SAFETY: la memoria que se acaba de poner.
    let buf = unsafe { core::slice::from_raw_parts_mut(va as *mut u8, largo) };
    let mut hecho = 0;
    while hecho < largo {
        match crate::ficheros::leer_en(fd as usize, &mut buf[hecho..], (desplazamiento + hecho) as u64) {
            Ok(0) => break,
            Ok(n) => hecho += n,
            Err(e) => {
                munmap(va, largo);
                if compartida {
                    crate::ficheros::soltar_retenido(retenido.0);
                }
                return error(e);
            }
        }
    }
    if compartida {
        let puesta = con_compartidas(|l| match l.iter_mut().find(|c| c.is_none()) {
            Some(c) => {
                *c = Some(Compartida { va, largo, abierto: retenido.0, desde: desplazamiento as u64 });
                true
            }
            None => false,
        });
        if !puesta {
            munmap(va, largo);
            crate::ficheros::soltar_retenido(retenido.0);
            return error(ENOMEM);
        }
    }
    va
}

pub fn munmap(dir: usize, largo: usize) -> usize {
    if dir % PAGINA != 0 || largo == 0 {
        return error(EINVAL);
    }
    let _ = devolver(dir, largo.div_ceil(PAGINA) * PAGINA, true);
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
