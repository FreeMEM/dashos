//! Los ficheros (P1b, docs/POSIX_LOOP.md): la tabla de descriptores del programa y las llamadas de ficheros y cajones
//! sobre el servicio de archivos, con `ordenes::Sistema` (lo mismo que usan las órdenes del Shell: la tabla de nombres
//! del proceso, las asignaciones con capas y el cajón actual).
//!
//! **Los caminos.** Como ixemul en el Amiga: `/Work/notas.txt` es `Work:notas.txt`, y `/SYS/C` es `SYS:C`. La raíz `/`
//! es un cajón que solo existe aquí: dentro están los volúmenes y las asignaciones del proceso. Lo relativo va desde el
//! cajón actual, que empieza donde estaba el Shell que lo lanzó (o en `Home:`, o en `SYS:`). `.` y `..` se resuelven
//! aquí, antes de llegar al servicio. No hay enlaces simbólicos.
//!
//! **Los descriptores.** Cada uno apunta a un abierto (como la "descripción de fichero abierto" de POSIX: `dup` comparte
//! la posición). 0, 1 y 2 empiezan en la consola (`consola.rs`). Un fichero lleva su asa del servicio, su posición y lo
//! que mide; un cajón, su lista, que se pide la primera vez que se lee.
//!
//! Lo que no hace todavía: permisos al crear (va lo de serie del servicio, 0644 menos la máscara), `rename` que pisa
//! (borra antes el destino: no es atómico), `fstatfs`, tuberías.

use crate::{EBADF, EFAULT, EINVAL, ENODEV, ENOENT, ESPIPE, error};
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};
use dashos::protocolo::archivos as a;
use ordenes::{Datos, Sistema};

const EEXIST: isize = 17;
const ENOTDIR: isize = 20;
const EISDIR: isize = 21;
const ENFILE: isize = 23;
const EMFILE: isize = 24;
const ENOSPC: isize = 28;
const EROFS: isize = 30;
const EACCES: isize = 13;
const EBUSY: isize = 16;
const ENOTEMPTY: isize = 39;
const ELOOP: isize = 40;
const ENAMETOOLONG: isize = 36;
const ERANGE: isize = 34;

// Las banderas de `open` de relibc (las de Linux en x86-64; relibc usa las mismas en AArch64).
const O_ACCMODE: usize = 3;
const O_RDONLY: usize = 0;
const O_CREAT: usize = 0x40;
const O_EXCL: usize = 0x80;
const O_TRUNC: usize = 0x200;
const O_APPEND: usize = 0x400;
const O_DIRECTORY: usize = 0x1_0000;
const O_NONBLOCK: usize = 0o4000;
const AT_FDCWD: i32 = -100;
const AT_REMOVEDIR: usize = 0x200;
const AT_EMPTY_PATH: usize = 0x1000;

const MAX_FD: usize = 1024;

/// Un estado del servicio de archivos (o de los nombres) como error de Linux.
fn errno(e: i32) -> isize {
    match e {
        a::MAL_FORMADO => EINVAL,
        a::NO_EXISTE => ENOENT,
        a::NO_ES_CAJON => ENOTDIR,
        a::ES_CAJON => EISDIR,
        a::ASA_MALA => EBADF,
        a::SIN_SITIO => ENFILE,
        a::SOLO_LECTURA => EROFS,
        a::YA_EXISTE => EEXIST,
        a::NO_VACIO => ENOTEMPTY,
        a::LLENO => ENOSPC,
        a::PROTEGIDO => EACCES,
        a::EN_USO => EBUSY,
        a::SIN_MEMORIA => crate::ENOMEM,
        dashos::asignaciones::BUCLE => ELOOP,
        dashos::asignaciones::NO_CABE => ENAMETOOLONG,
        _ => crate::EIO,
    }
}

enum Clase {
    /// La consola: 0 la entrada, 1 la salida, 2 la de errores.
    Consola(u8),
    /// Con su camino POSIX, para `readlink` de `/proc/self/fd/N` (el `realpath` de relibc).
    Fichero { asa: u32, tam: u64, datos: Datos, acceso: usize, anadir: bool, camino: String },
    /// Un cajón (`asa` es `None` en la raíz `/`), con su camino POSIX y su lista, pedida la primera vez.
    Cajon { asa: Option<u32>, camino: String, datos: Datos, lista: Option<Vec<(String, u8)>> },
    /// Un socket (`zocalos.rs`): el `Box`, que se suelta al cerrar el último descriptor.
    Zocalo(*mut crate::zocalos::Zocalo),
    /// Un fichero que da la capa (`/etc/resolv.conf`, `/etc/hosts`): solo para leer.
    Propio(&'static [u8]),
    /// P4: `epoll`, `timerfd` o `eventfd` (`espera.rs`).
    Objeto(crate::espera::Objeto),
    /// G4: la GPU, `/dev/dri/renderD128` (`drm.rs`).
    Drm(alloc::sync::Arc<crate::drm::Aparato>),
    /// Lo que dio uno de sus `ioctl` como descriptor: un `sync_file` o un syncobj.
    DrmObjeto(alloc::sync::Arc<crate::drm::Objeto>),
    /// R5: un `memfd` (`memfd.rs`): un objeto de memoria de DashOS.
    Memoria(crate::memfd::Memfd),
}

/// Los ficheros que da la capa, en `/etc`: el servidor de nombres es el de la capa (`zocalos.rs`, `DNS_PROPIO`), que
/// contesta con el resolvedor del servicio de red (con su `hosts`).
const PROPIOS: &[(&str, &[u8])] = &[
    ("/etc/resolv.conf", b"# DashOS: los nombres los resuelve el servicio de red.\nnameserver 127.0.0.53\n"),
    ("/etc/hosts", b"127.0.0.1 localhost\n::1 localhost\n"),
];

fn propio(posix: &str) -> Option<&'static [u8]> {
    let (uevent, datos) = crate::drm::UEVENT;
    if posix == uevent && crate::drm::hay() {
        return Some(datos);
    }
    PROPIOS.iter().find(|(c, _)| *c == posix).map(|(_, d)| *d)
}

struct Abierto {
    clase: Clase,
    /// La posición en un fichero; en un cajón, la entrada siguiente.
    pos: u64,
    refs: u32,
    /// `flock`: 0 nada, 1 compartido, 2 de uno solo.
    candado: u8,
}

struct Estado {
    sis: Option<Sistema>,
    /// El cajón actual, como camino POSIX normalizado (`/Work/proyectos`; `/` es la raíz).
    actual: String,
    fds: Vec<Option<usize>>,
    abiertos: Vec<Option<Abierto>>,
}

struct Cerrado {
    cerrojo: dashos::hilos::Cerrojo,
    estado: UnsafeCell<Option<Estado>>,
}

// SAFETY: el estado solo se toca con el cerrojo tomado (`con_estado`).
unsafe impl Sync for Cerrado {}

static ESTADO: Cerrado = Cerrado { cerrojo: dashos::hilos::Cerrojo::nuevo(), estado: UnsafeCell::new(None) };

/// Si algún descriptor de 0 a 2 dejó de ser la consola de serie (un `dup2` o un `close`): entonces la consola también
/// pasa por la tabla. Mientras no, escribir en 1 y 2 va directo (sin el cerrojo: así un aviso de relibc desde dentro de
/// una llamada de ficheros no se queda esperándolo).
static CONSOLA_CAMBIADA: AtomicBool = AtomicBool::new(false);

fn con_estado<R>(f: impl FnOnce(&mut Estado) -> R) -> R {
    ESTADO.cerrojo.tomar();
    // SAFETY: el cerrojo está tomado: nadie más lo toca.
    let e = unsafe { &mut *ESTADO.estado.get() };
    let e = e.get_or_insert_with(Estado::nuevo);
    let r = f(e);
    ESTADO.cerrojo.soltar();
    r
}

/// Un camino del Amiga (`Work:x/y`, `SYS:`) como camino POSIX (`/Work/x/y`, `/SYS`).
fn posix_de_amiga(c: &[u8]) -> String {
    let texto = String::from_utf8_lossy(c);
    match texto.split_once(':') {
        Some((vol, resto)) => {
            let mut s = String::from("/");
            s.push_str(vol);
            for parte in resto.split('/').filter(|x| !x.is_empty()) {
                s.push('/');
                s.push_str(parte);
            }
            s
        }
        None => String::from("/"),
    }
}

/// `camino` desde `base` (un camino POSIX normalizado), normalizado: sin `.`, `..` ni barras de más.
fn normalizar(base: &str, camino: &[u8]) -> Result<String, isize> {
    let camino = core::str::from_utf8(camino).map_err(|_| EINVAL)?;
    let mut partes: Vec<&str> = Vec::new();
    let todo = if camino.starts_with('/') { [""; 2] } else { [base, ""] };
    for p in todo[0].split('/').chain(camino.split('/')) {
        match p {
            "" | "." => {}
            ".." => {
                partes.pop();
            }
            x => partes.push(x),
        }
    }
    let mut s = String::new();
    for p in &partes {
        s.push('/');
        s.push_str(p);
    }
    if s.is_empty() {
        s.push('/');
    }
    Ok(s)
}

/// Un camino POSIX normalizado como camino del Amiga; `None` es la raíz.
fn amiga(posix: &str) -> Option<String> {
    let resto = posix.strip_prefix('/')?;
    if resto.is_empty() {
        return None;
    }
    let (vol, dentro) = resto.split_once('/').unwrap_or((resto, ""));
    let mut s = String::from(vol);
    s.push(':');
    s.push_str(dentro);
    Some(s)
}

/// `st_dev` de lo que no está en ningún volumen de DashFS (`/`, `/etc/hosts`, la consola...).
const SIN_VOLUMEN: u64 = 1;

/// `st_dev` y `st_ino` de un nodo de DashFS: su volumen (el principal es el 0) y su número.
fn dev_ino((vol, nodo, _): (u64, u64, u64)) -> (u64, u64) {
    (vol + SIN_VOLUMEN + 1, nodo)
}

/// Un número para `st_ino`, del camino: de lo que no tiene nodo, y el `d_ino` de `getdents` (la lista del servicio no
/// trae los nodos).
fn inodo(c: &str) -> u64 {
    c.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b.to_ascii_lowercase() as u64).wrapping_mul(0x100_0000_01b3))
}

impl Estado {
    fn nuevo() -> Estado {
        let sis = Sistema::nuevo();
        let lanzado = crate::arranque::lanzado().actual();
        let actual = if !lanzado.is_empty() {
            posix_de_amiga(lanzado)
        } else {
            match &sis {
                Some(s) if s.tabla.buscar(b"Home").is_some() => String::from("/Home"),
                Some(_) => String::from("/SYS"),
                None => String::from("/"),
            }
        };
        let mut e = Estado { sis, actual, fds: Vec::new(), abiertos: Vec::new() };
        for i in 0..3u8 {
            let k = e.nuevo_abierto(Clase::Consola(i));
            e.fds.push(Some(k));
        }
        e
    }

    fn nuevo_abierto(&mut self, clase: Clase) -> usize {
        let a = Abierto { clase, pos: 0, refs: 1, candado: 0 };
        match self.abiertos.iter().position(|x| x.is_none()) {
            Some(i) => {
                self.abiertos[i] = Some(a);
                i
            }
            None => {
                self.abiertos.push(Some(a));
                self.abiertos.len() - 1
            }
        }
    }

    /// El descriptor libre más bajo desde `desde`.
    fn fd_libre(&mut self, desde: usize) -> Result<usize, isize> {
        let i = (desde..MAX_FD).find(|&i| self.fds.get(i).is_none_or(|x| x.is_none())).ok_or(EMFILE)?;
        if self.fds.len() <= i {
            self.fds.resize(i + 1, None);
        }
        Ok(i)
    }

    fn abierto(&mut self, fd: usize) -> Result<&mut Abierto, isize> {
        let k = self.fds.get(fd).copied().flatten().ok_or(EBADF)?;
        self.abiertos[k].as_mut().ok_or(EBADF)
    }

    fn sis(&mut self) -> Result<&mut Sistema, isize> {
        self.sis.as_mut().ok_or(ENOENT)
    }

    /// La base para un camino relativo de `*at`: el cajón actual o el del descriptor `dirfd`.
    fn base(&mut self, dirfd: i32) -> Result<String, isize> {
        if dirfd == AT_FDCWD {
            return Ok(self.actual.clone());
        }
        match &self.abierto(dirfd as usize)?.clase {
            Clase::Cajon { camino, .. } => Ok(camino.clone()),
            _ => Err(ENOTDIR),
        }
    }

    /// El camino POSIX normalizado de `camino` (un texto de C) desde `dirfd`.
    fn resolver(&mut self, dirfd: i32, camino: *const u8) -> Result<String, isize> {
        let c = texto_c(camino)?;
        if c.is_empty() {
            return Err(ENOENT);
        }
        let base = if c.starts_with(b"/") { String::new() } else { self.base(dirfd)? };
        normalizar(&base, c)
    }

    /// Los datos de un camino POSIX: la raíz es un cajón.
    fn mirar(&mut self, posix: &str) -> Result<Datos, isize> {
        if let Some(d) = propio(posix) {
            return Ok(Datos { tipo: a::FICHERO, tamano: d.len() as u64, modo: 0o444, ..Default::default() });
        }
        if cajon_drm(posix) {
            return Ok(Datos { tipo: a::CAJON, modo: 0o755, ..Default::default() });
        }
        match amiga(posix) {
            None => Ok(Datos { tipo: a::CAJON, modo: 0o755, ..Default::default() }),
            Some(c) => self.sis()?.mirar(&c).map_err(errno),
        }
    }

    /// Como `mirar`, con su `st_dev` y su `st_ino`.
    fn mirar_nodo(&mut self, posix: &str) -> Result<(Datos, (u64, u64)), isize> {
        if let (None, false, Some(c)) = (propio(posix), cajon_drm(posix), amiga(posix)) {
            let s = self.sis()?;
            let (raiz, dentro, d) = s.donde(&c).map_err(errno)?;
            return Ok((d, s.nodo(raiz as u32, &dentro).map_or((SIN_VOLUMEN, inodo(posix)), dev_ino)));
        }
        Ok((self.mirar(posix)?, (SIN_VOLUMEN, inodo(posix))))
    }

    /// El `st_dev` y el `st_ino` de un fichero o cajón abierto: los mismos que da `stat` por su camino, también si ha
    /// cambiado de nombre después de abrirlo. Y pone en `datos` su fecha de ahora (la que tenía al abrirlo cambia al
    /// escribir).
    fn nodo_abierto(&mut self, asa: Option<u32>, camino: &str, datos: &mut Datos) -> (u64, u64) {
        match asa.and_then(|asa| self.sis.as_mut()?.nodo(asa, "")) {
            Some(n) => {
                datos.fecha = n.2;
                dev_ino(n)
            }
            None => (SIN_VOLUMEN, inodo(camino)),
        }
    }

    /// Cierra el descriptor `fd`. Lo que devuelve se suelta fuera del cerrojo (`soltar_abierto`).
    fn soltar(&mut self, fd: usize) -> Result<Option<Clase>, isize> {
        let k = self.fds.get(fd).copied().flatten().ok_or(EBADF)?;
        self.fds[fd] = None;
        if fd <= 2 {
            CONSOLA_CAMBIADA.store(true, Ordering::Relaxed);
        }
        self.soltar_abierto(k)
    }

    /// Una referencia menos al abierto `k` (de un descriptor o de una proyección de `mmap`); con la última, se cierra. Lo de
    /// la GPU lo devuelve para que se suelte sin el cerrojo: hay que hablar con su servicio, que puede tardar.
    fn soltar_abierto(&mut self, k: usize) -> Result<Option<Clase>, isize> {
        let ab = self.abiertos.get_mut(k).and_then(|a| a.as_mut()).ok_or(EBADF)?;
        ab.refs -= 1;
        if ab.refs == 0 {
            let ab = self.abiertos[k].take().unwrap();
            if let Clase::Zocalo(z) = ab.clase {
                // SAFETY: es el `Box` de `nuevo_zocalo`, y este era su último descriptor.
                drop(unsafe { alloc::boxed::Box::from_raw(z) });
                return Ok(None);
            }
            if let Clase::Drm(_) | Clase::DrmObjeto(_) = ab.clase {
                return Ok(Some(ab.clase));
            }
            if let Clase::Fichero { asa, .. } | Clase::Cajon { asa: Some(asa), .. } = ab.clase
                && let Some(s) = self.sis.as_mut()
            {
                s.cerrar(asa);
            }
        }
        Ok(None)
    }
}

fn texto_c<'a>(p: *const u8) -> Result<&'a [u8], isize> {
    if p.is_null() {
        return Err(EFAULT);
    }
    // SAFETY: un texto de C del programa, acabado en cero.
    Ok(unsafe { core::ffi::CStr::from_ptr(p.cast()) }.to_bytes())
}

fn r(x: Result<usize, isize>) -> usize {
    match x {
        Ok(v) => v,
        Err(e) => error(e),
    }
}

/// Rellena un `struct stat` de relibc (el de Linux en x86-64; 144 bytes).
fn poner_stat(st: *mut u8, d: &Datos, (dev, ino): (u64, u64), tam: u64) -> usize {
    if st.is_null() {
        return error(EFAULT);
    }
    const S_IFDIR: u32 = 0o040000;
    const S_IFREG: u32 = 0o100000;
    let (tipo, de_serie) = if d.cajon() { (S_IFDIR, 0o755) } else { (S_IFREG, 0o644) };
    let modo = if d.modo != 0 { d.modo as u32 & 0o7777 } else { de_serie };
    // SAFETY: el programa da un `struct stat`.
    unsafe {
        core::ptr::write_bytes(st, 0, 144);
        let u64_en = |o: usize, v: u64| (st.add(o) as *mut u64).write_unaligned(v);
        let u32_en = |o: usize, v: u32| (st.add(o) as *mut u32).write_unaligned(v);
        u64_en(0, dev);
        u64_en(8, ino);
        u64_en(16, 1);
        u32_en(24, tipo | modo);
        u32_en(28, crate::UID as u32);
        u32_en(32, crate::GID as u32);
        u64_en(48, tam);
        u64_en(56, 4096);
        u64_en(64, tam.div_ceil(512));
        for o in [72, 88, 104] {
            u64_en(o, d.fecha);
        }
    }
    0
}

/// `struct stat` de la consola: un dispositivo de caracteres.
fn stat_consola(st: *mut u8) -> usize {
    if st.is_null() {
        return error(EFAULT);
    }
    // SAFETY: el programa da un `struct stat`.
    unsafe {
        core::ptr::write_bytes(st, 0, 144);
        (st.add(24) as *mut u32).write_unaligned(0o020000 | 0o620);
        (st.add(28) as *mut u32).write_unaligned(crate::UID as u32);
        (st.add(56) as *mut u64).write_unaligned(1024);
    }
    0
}

/// El `stat` de la GPU: un aparato de caracteres con el número que tiene en Linux.
fn stat_drm(st: *mut u8) -> usize {
    let r = stat_consola(st);
    if r == 0 {
        // SAFETY: `stat_consola` comprobó el puntero; el modo, en el byte 24, y `st_rdev`, en el 40.
        unsafe {
            (st.add(24) as *mut u32).write_unaligned(0o020000 | 0o666);
            (st.add(40) as *mut u64).write_unaligned(crate::drm::NUMERO);
        }
    }
    r
}

/// Si el camino es el de uno de los cajones de la GPU y el programa la tiene.
fn cajon_drm(posix: &str) -> bool {
    (posix == crate::drm::CAJON || posix == crate::drm::SYS_DRM) && crate::drm::hay()
}

/// Si el camino es el de la GPU y el programa la tiene.
fn es_drm(posix: &str) -> bool {
    posix == crate::drm::NODO && crate::drm::hay()
}

// --- Las llamadas ---

pub fn openat(dirfd: i32, camino: *const u8, banderas: usize, _modo: usize) -> usize {
    // La GPU, fuera del cerrojo: hay que esperar al servicio.
    if con_estado(|e| e.resolver(dirfd, camino)).is_ok_and(|p| p == crate::drm::NODO) {
        return r(crate::drm::Aparato::abrir().and_then(|gpu| nuevo_fd(Clase::Drm(gpu))));
    }
    r(con_estado(|e| {
        let posix = e.resolver(dirfd, camino)?;
        let acceso = banderas & O_ACCMODE;
        let clase = if let Some(d) = propio(&posix) {
            if acceso != O_RDONLY {
                return Err(EACCES);
            }
            Clase::Propio(d)
        } else if posix == crate::drm::CAJON && crate::drm::hay() {
            let nodo = crate::drm::NODO.rsplit('/').next().unwrap_or_default();
            let lista = [(".", 4), ("..", 4), (nodo, 2)].map(|(n, t)| (String::from(n), t)).to_vec();
            Clase::Cajon { asa: None, camino: posix, datos: Datos { tipo: a::CAJON, ..Default::default() }, lista: Some(lista) }
        } else if posix.starts_with("/etc/") || posix == "/etc" {
            return Err(ENOENT);
        } else {
            match amiga(&posix) {
            None => {
                if acceso != O_RDONLY {
                    return Err(EISDIR);
                }
                Clase::Cajon { asa: None, camino: posix, datos: Datos { tipo: a::CAJON, ..Default::default() }, lista: None }
            }
            Some(c) => {
                let s = e.sis()?;
                match s.abrir(&c) {
                    Ok((asa, d)) => {
                        let fallo = if banderas & O_CREAT != 0 && banderas & O_EXCL != 0 {
                            Some(EEXIST)
                        } else if d.cajon() && acceso != O_RDONLY {
                            Some(EISDIR)
                        } else if !d.cajon() && banderas & O_DIRECTORY != 0 {
                            Some(ENOTDIR)
                        } else {
                            None
                        };
                        if let Some(f) = fallo {
                            s.cerrar(asa);
                            return Err(f);
                        }
                        if d.cajon() {
                            Clase::Cajon { asa: Some(asa), camino: posix, datos: d, lista: None }
                        } else {
                            let mut tam = d.tamano;
                            if banderas & O_TRUNC != 0 && acceso != O_RDONLY {
                                let x = s.fs.orden(a::TAMANO, asa, 0, 0, b"");
                                if x.e != a::BIEN {
                                    s.cerrar(asa);
                                    return Err(errno(x.e));
                                }
                                tam = 0;
                            }
                            Clase::Fichero { asa, tam, datos: d, acceso, anadir: banderas & O_APPEND != 0, camino: posix }
                        }
                    }
                    Err(a::NO_EXISTE) if banderas & O_CREAT != 0 => {
                        let asa = s.crear(&c, a::FICHERO).map_err(errno)?;
                        let datos = Datos { tipo: a::FICHERO, fecha: crate::hora_real() / 1_000_000_000, ..Default::default() };
                        Clase::Fichero { asa, tam: 0, datos, acceso, anadir: banderas & O_APPEND != 0, camino: posix }
                    }
                    Err(x) => return Err(errno(x)),
                }
            }
        }
        };
        let fd = match e.fd_libre(0) {
            Ok(fd) => fd,
            Err(x) => {
                if let Clase::Fichero { asa, .. } | Clase::Cajon { asa: Some(asa), .. } = clase
                    && let Some(s) = e.sis.as_mut()
                {
                    s.cerrar(asa);
                }
                return Err(x);
            }
        };
        let k = e.nuevo_abierto(clase);
        e.fds[fd] = Some(k);
        Ok(fd)
    }))
}

pub fn close(fd: usize) -> usize {
    let fuera = con_estado(|e| e.soltar(fd));
    r(fuera.map(|_| 0))
}

/// Escribir en 1 o 2 mientras sean la consola de serie: directo, sin la tabla.
fn consola_directa(fd: usize) -> Option<bool> {
    (!CONSOLA_CAMBIADA.load(Ordering::Relaxed) && (fd == 1 || fd == 2)).then_some(fd == 2)
}

fn slice<'a>(p: *const u8, n: usize) -> Result<&'a [u8], isize> {
    if n == 0 {
        return Ok(&[]);
    }
    if p.is_null() {
        return Err(EFAULT);
    }
    // SAFETY: el búfer y su largo, del programa.
    Ok(unsafe { core::slice::from_raw_parts(p, n) })
}

fn slice_mut<'a>(p: *mut u8, n: usize) -> Result<&'a mut [u8], isize> {
    if n == 0 {
        return Ok(&mut []);
    }
    if p.is_null() {
        return Err(EFAULT);
    }
    // SAFETY: el búfer y su largo, del programa.
    Ok(unsafe { core::slice::from_raw_parts_mut(p, n) })
}

/// Escribe en `fd`, en su posición (`en` = `None`) o en `en` sin moverla (`pwrite`).
fn escribir_en(fd: usize, datos: &[u8], en: Option<u64>) -> Result<usize, isize> {
    if let Some(r) = crate::espera::escribir(fd, datos) {
        return r;
    }
    if let Some(errores) = consola_directa(fd) {
        if en.is_some() {
            return Err(ESPIPE);
        }
        crate::consola::escribir(errores, datos);
        return Ok(datos.len());
    }
    // La consola y los sockets, fuera del cerrojo (pueden tardar).
    let (consola, es_zocalo) = clase_rapida(fd)?;
    if es_zocalo {
        return crate::zocalos::enviar(fd, datos, None, false);
    }
    if let Some(c) = consola {
        if c == 0 {
            return Err(EBADF);
        }
        crate::consola::escribir(c == 2, datos);
        return Ok(datos.len());
    }
    con_estado(|e| {
        let ab = e.abierto(fd)?;
        if let Clase::Memoria(m) = &mut ab.clase {
            let n = m.escribir(en.unwrap_or(ab.pos), datos)?;
            if en.is_none() {
                ab.pos += n as u64;
            }
            return Ok(n);
        }
        let Clase::Fichero { asa, tam, acceso, anadir, .. } = &mut ab.clase else { return Err(EISDIR) };
        if *acceso == O_RDONLY {
            return Err(EBADF);
        }
        let desde = match en {
            Some(x) => x,
            None if *anadir => *tam,
            None => ab.pos,
        };
        let asa = *asa;
        let s = e.sis.as_mut().ok_or(EBADF)?;
        s.escribir(asa, desde, datos).map_err(errno)?;
        let ab = e.abierto(fd)?;
        if let Clase::Fichero { tam, .. } = &mut ab.clase {
            *tam = (*tam).max(desde + datos.len() as u64);
        }
        if en.is_none() {
            ab.pos = desde + datos.len() as u64;
        }
        Ok(datos.len())
    })
}

/// Lee de `fd`, en su posición o en `en` sin moverla (`pread`).
fn leer_de(fd: usize, buf: &mut [u8], en: Option<u64>) -> Result<usize, isize> {
    if let Some(r) = crate::espera::leer(fd, buf) {
        return r;
    }
    let (consola, es_zocalo) = clase_rapida(fd)?;
    if es_zocalo {
        return crate::zocalos::recibir(fd, buf, false).map(|r| r.0);
    }
    if let Some(c) = consola {
        if c != 0 || en.is_some() {
            return Err(if en.is_some() { ESPIPE } else { EBADF });
        }
        return Ok(crate::consola::leer(buf));
    }
    con_estado(|e| {
        let ab = e.abierto(fd)?;
        if let Clase::Memoria(m) = &mut ab.clase {
            let n = m.leer(en.unwrap_or(ab.pos), buf)?;
            if en.is_none() {
                ab.pos += n as u64;
            }
            return Ok(n);
        }
        if let Clase::Propio(d) = ab.clase {
            let desde = (en.unwrap_or(ab.pos) as usize).min(d.len());
            let n = (d.len() - desde).min(buf.len());
            buf[..n].copy_from_slice(&d[desde..desde + n]);
            if en.is_none() {
                ab.pos += n as u64;
            }
            return Ok(n);
        }
        let Clase::Fichero { asa, acceso, .. } = &ab.clase else { return Err(EISDIR) };
        if *acceso == 1 {
            return Err(EBADF);
        }
        let (asa, desde) = (*asa, en.unwrap_or(ab.pos));
        let s = e.sis.as_mut().ok_or(EBADF)?;
        let mut hecho = 0;
        while hecho < buf.len() {
            let n = s.leer(asa, desde + hecho as u64, &mut buf[hecho..]).map_err(errno)?;
            if n == 0 {
                break;
            }
            hecho += n;
        }
        if en.is_none() {
            e.abierto(fd)?.pos = desde + hecho as u64;
        }
        Ok(hecho)
    })
}

pub fn write(fd: usize, p: *const u8, n: usize) -> usize {
    r(slice(p, n).and_then(|d| escribir_en(fd, d, None)))
}

pub fn pwrite(fd: usize, p: *const u8, n: usize, en: usize) -> usize {
    r(slice(p, n).and_then(|d| escribir_en(fd, d, Some(en as u64))))
}

pub fn read(fd: usize, p: *mut u8, n: usize) -> usize {
    r(slice_mut(p, n).and_then(|b| leer_de(fd, b, None)))
}

pub fn pread(fd: usize, p: *mut u8, n: usize, en: usize) -> usize {
    r(slice_mut(p, n).and_then(|b| leer_de(fd, b, Some(en as u64))))
}

/// `writev` y `readv`: trozo a trozo.
pub fn varios(fd: usize, iov: *const [usize; 2], cuantos: usize, escribir: bool) -> usize {
    if iov.is_null() && cuantos > 0 {
        return error(EFAULT);
    }
    let mut total = 0usize;
    for i in 0..cuantos {
        // SAFETY: `iovcnt` estructuras `iovec` (base, largo), como en Linux.
        let [base, largo] = unsafe { *iov.add(i) };
        let x = if escribir {
            slice(base as *const u8, largo).and_then(|d| escribir_en(fd, d, None))
        } else {
            slice_mut(base as *mut u8, largo).and_then(|b| leer_de(fd, b, None))
        };
        match x {
            Ok(n) => {
                total += n;
                if n < largo {
                    break;
                }
            }
            Err(x) => return if total > 0 { total } else { error(x) },
        }
    }
    total
}

pub fn lseek(fd: usize, desp: i64, desde: usize) -> usize {
    const SEEK_SET: usize = 0;
    const SEEK_CUR: usize = 1;
    const SEEK_END: usize = 2;
    r(con_estado(|e| {
        let ab = e.abierto(fd)?;
        let fin = match &ab.clase {
            Clase::Consola(_) | Clase::Zocalo(_) | Clase::Objeto(_) | Clase::Drm(_) | Clase::DrmObjeto(_) => return Err(ESPIPE),
            Clase::Propio(d) => d.len() as i64,
            Clase::Fichero { tam, .. } => *tam as i64,
            Clase::Memoria(m) => m.tam as i64,
            Clase::Cajon { .. } => {
                // Un cajón solo vuelve a una entrada que ya dio (`seekdir`, `rewinddir`).
                if desde != SEEK_SET || desp < 0 {
                    return Err(EINVAL);
                }
                ab.pos = desp as u64;
                return Ok(desp as usize);
            }
        };
        let nueva = match desde {
            SEEK_SET => desp,
            SEEK_CUR => ab.pos as i64 + desp,
            SEEK_END => fin + desp,
            _ => return Err(EINVAL),
        };
        if nueva < 0 {
            return Err(EINVAL);
        }
        ab.pos = nueva as u64;
        Ok(nueva as usize)
    }))
}

pub fn fstat(fd: usize, st: *mut u8) -> usize {
    r(con_estado(|e| {
        let (mut datos, asa, camino, tam) = match &e.abierto(fd)?.clase {
            Clase::Fichero { datos, tam, asa, camino, .. } => (*datos, Some(*asa), camino.clone(), *tam),
            Clase::Cajon { datos, asa, camino, .. } => (*datos, *asa, camino.clone(), 0),
            otra => return Ok(fstat_sin_nodo(otra, st)),
        };
        let nodo = e.nodo_abierto(asa, &camino, &mut datos);
        Ok(poner_stat(st, &datos, nodo, tam))
    }))
}

/// `fstat` de lo que no es un fichero ni un cajón.
fn fstat_sin_nodo(clase: &Clase, st: *mut u8) -> usize {
    match clase {
        Clase::Consola(_) => stat_consola(st),
        Clase::Zocalo(_) => {
            let r = stat_consola(st);
            // SAFETY: `stat_consola` comprobó el puntero; el modo, en el byte 24: un socket.
            unsafe { (st.add(24) as *mut u32).write_unaligned(0o140000 | 0o777) };
            r
        }
        Clase::Propio(d) => poner_stat(st, &Datos { tipo: a::FICHERO, modo: 0o444, ..Default::default() }, (SIN_VOLUMEN, 7), d.len() as u64),
        Clase::Fichero { .. } | Clase::Cajon { .. } => error(EBADF),
        Clase::Memoria(m) => poner_stat(st, &Datos { tipo: a::FICHERO, modo: 0o600, ..Default::default() }, (SIN_VOLUMEN, 8 | 1 << 41), m.tam),
        Clase::Drm(_) => stat_drm(st),
        Clase::Objeto(_) | Clase::DrmObjeto(_) => {
            let r = stat_consola(st);
            // SAFETY: `stat_consola` comprobó el puntero; el modo, en el byte 24: sin tipo, como un anon_inode.
            unsafe { (st.add(24) as *mut u32).write_unaligned(0o600) };
            r
        }
    }
}

pub fn newfstatat(dirfd: i32, camino: *const u8, st: *mut u8, banderas: usize) -> usize {
    if banderas & AT_EMPTY_PATH != 0 && texto_c(camino).is_ok_and(|c| c.is_empty()) {
        if dirfd != AT_FDCWD {
            return fstat(dirfd as usize, st);
        }
        return r(con_estado(|e| {
            let posix = e.actual.clone();
            let (d, nodo) = e.mirar_nodo(&posix)?;
            Ok(poner_stat(st, &d, nodo, 0))
        }));
    }
    r(con_estado(|e| {
        let posix = e.resolver(dirfd, camino)?;
        if es_drm(&posix) {
            return Ok(stat_drm(st));
        }
        let (d, nodo) = e.mirar_nodo(&posix)?;
        Ok(poner_stat(st, &d, nodo, if d.cajon() { 0 } else { d.tamano }))
    }))
}

/// `readlinkat`: en DashOS no hay enlaces, salvo los de `/proc/self/fd/N`, que dan el camino POSIX con que se abrió el
/// descriptor (así hace relibc `realpath`), y el del bus de la GPU (`drm.rs`). Lo demás que existe no es un enlace
/// (`EINVAL`).
pub fn readlinkat(dirfd: i32, camino: *const u8, buf: *mut u8, largo: usize) -> usize {
    let c = match texto_c(camino) {
        Ok(c) => c,
        Err(x) => return error(x),
    };
    if let Some(n) = c.strip_prefix(b"/proc/self/fd/") {
        let Some(fd) = core::str::from_utf8(n).ok().and_then(|n| n.parse::<usize>().ok()) else { return error(ENOENT) };
        return r(con_estado(|e| {
            let ab = e.abierto(fd)?;
            let destino = match &ab.clase {
                Clase::Fichero { camino, .. } | Clase::Cajon { camino, .. } => camino.clone(),
                _ => return Err(EINVAL),
            };
            let n = destino.len().min(largo);
            // SAFETY: un búfer de `largo` bytes del programa.
            unsafe { core::ptr::copy_nonoverlapping(destino.as_ptr(), buf, n) };
            Ok(n)
        }));
    }
    r(con_estado(|e| {
        let posix = e.resolver(dirfd, camino)?;
        let (enlace, destino) = crate::drm::SUBSISTEMA;
        if posix == enlace && crate::drm::hay() {
            let n = largo.min(destino.len());
            slice_mut(buf, n)?.copy_from_slice(&destino.as_bytes()[..n]);
            return Ok(n);
        }
        e.mirar(&posix).and(Err(EINVAL))
    }))
}

pub fn faccessat(dirfd: i32, camino: *const u8) -> usize {
    r(con_estado(|e| {
        let posix = e.resolver(dirfd, camino)?;
        if es_drm(&posix) {
            return Ok(0);
        }
        e.mirar(&posix).map(|_| 0)
    }))
}

pub fn getcwd(p: *mut u8, n: usize) -> usize {
    r(con_estado(|e| {
        let c = e.actual.as_bytes();
        if n < c.len() + 1 {
            return Err(ERANGE);
        }
        let b = slice_mut(p, n)?;
        b[..c.len()].copy_from_slice(c);
        b[c.len()] = 0;
        Ok(c.len() + 1)
    }))
}

pub fn chdir(camino: *const u8) -> usize {
    r(con_estado(|e| {
        let posix = e.resolver(AT_FDCWD, camino)?;
        if !e.mirar(&posix)?.cajon() {
            return Err(ENOTDIR);
        }
        e.actual = posix;
        Ok(0)
    }))
}

pub fn fchdir(fd: usize) -> usize {
    r(con_estado(|e| {
        let Clase::Cajon { camino, .. } = &e.abierto(fd)?.clase else { return Err(ENOTDIR) };
        e.actual = camino.clone();
        Ok(0)
    }))
}

pub fn mkdirat(dirfd: i32, camino: *const u8) -> usize {
    r(con_estado(|e| {
        let posix = e.resolver(dirfd, camino)?;
        let c = amiga(&posix).ok_or(EEXIST)?;
        let s = e.sis()?;
        if s.mirar(&c).is_ok() {
            return Err(EEXIST);
        }
        let asa = s.crear(&c, a::CAJON).map_err(errno)?;
        s.cerrar(asa);
        Ok(0)
    }))
}

pub fn unlinkat(dirfd: i32, camino: *const u8, banderas: usize) -> usize {
    r(con_estado(|e| {
        let posix = e.resolver(dirfd, camino)?;
        let c = amiga(&posix).ok_or(EBUSY)?;
        let s = e.sis()?;
        let d = s.mirar(&c).map_err(errno)?;
        match (d.cajon(), banderas & AT_REMOVEDIR != 0) {
            (true, false) => Err(EISDIR),
            (false, true) => Err(ENOTDIR),
            _ => s.borrar(&c).map(|_| 0).map_err(errno),
        }
    }))
}

pub fn renameat(dirviejo: i32, viejo: *const u8, dirnuevo: i32, nuevo: *const u8) -> usize {
    r(con_estado(|e| {
        let (de, hacia) = (e.resolver(dirviejo, viejo)?, e.resolver(dirnuevo, nuevo)?);
        let (de, hacia) = (amiga(&de).ok_or(EBUSY)?, amiga(&hacia).ok_or(EBUSY)?);
        let s = e.sis()?;
        let origen = s.mirar(&de).map_err(errno)?;
        // POSIX pisa el destino; el servicio no: se borra antes (no es atómico).
        if let Ok(d) = s.mirar(&hacia) {
            if d.cajon() != origen.cajon() {
                return Err(if d.cajon() { EISDIR } else { ENOTDIR });
            }
            s.borrar(&hacia).map_err(errno)?;
        }
        s.renombrar(&de, &hacia).map(|_| 0).map_err(errno)
    }))
}

pub fn ftruncate(fd: usize, largo: usize) -> usize {
    r(con_estado(|e| {
        let ab = e.abierto(fd)?;
        if let Clase::Memoria(m) = &mut ab.clase {
            return m.truncar(largo as u64).map(|_| 0);
        }
        let Clase::Fichero { asa, tam, acceso, .. } = &mut ab.clase else { return Err(EINVAL) };
        if *acceso == O_RDONLY {
            return Err(EBADF);
        }
        let asa = *asa;
        *tam = largo as u64;
        let s = e.sis.as_mut().ok_or(EBADF)?;
        let x = s.fs.orden(a::TAMANO, asa, largo as u64, 0, b"");
        if x.e == a::BIEN { Ok(0) } else { Err(errno(x.e)) }
    }))
}

/// `fsync` y `fdatasync`: que el servicio de archivos guarde ya (`VACIAR` es del volumen entero). Lo que no va al disco
/// no tiene nada que guardar.
pub fn fsync(fd: usize) -> usize {
    r(con_estado(|e| {
        if !matches!(e.abierto(fd)?.clase, Clase::Fichero { .. } | Clase::Cajon { asa: Some(_), .. }) {
            return Ok(0);
        }
        let s = e.sis.as_mut().ok_or(EBADF)?;
        match s.fs.orden(a::VACIAR, 0, 0, 0, b"").e {
            // En un volumen de solo lectura no hay nada pendiente.
            a::BIEN | a::SOLO_LECTURA => Ok(0),
            x => Err(errno(x)),
        }
    }))
}

/// `fchmod`: el servicio de archivos no guarda permisos de Linux (lo de cada persona ya es solo suyo). Se acepta y no
/// cambia nada, como los de `stat`, que son fijos.
pub fn fchmod(fd: usize) -> usize {
    r(con_estado(|e| match e.abierto(fd)?.clase {
        Clase::Fichero { .. } | Clase::Cajon { .. } | Clase::Memoria(_) => Ok(0),
        _ => Err(EINVAL),
    }))
}

/// `flock`, dentro del programa: dos aperturas del mismo fichero se respetan, como en Linux. Otro programa no lo ve: el
/// servicio de archivos no tiene cerrojos.
pub fn flock(fd: usize, orden: usize) -> usize {
    const SIN_ESPERAR: usize = 4;
    let nuevo = match orden & !SIN_ESPERAR {
        1 => 1u8,
        2 => 2,
        8 => 0,
        _ => return error(EINVAL),
    };
    loop {
        let puesto = con_estado(|e| {
            let mio = e.fds.get(fd).copied().flatten().ok_or(EBADF)?;
            let camino = match &e.abierto(fd)?.clase {
                Clase::Fichero { camino, .. } | Clase::Cajon { camino, .. } => inodo(camino),
                _ => return Err(EINVAL),
            };
            let choca = nuevo != 0
                && e.abiertos.iter().enumerate().filter(|(i, _)| *i != mio).filter_map(|(_, x)| x.as_ref()).any(|x| {
                    let igual = matches!(&x.clase, Clase::Fichero { camino: c, .. } | Clase::Cajon { camino: c, .. } if inodo(c) == camino);
                    igual && (x.candado == 2 || (x.candado == 1 && nuevo == 2))
                });
            if !choca {
                e.abierto(fd)?.candado = nuevo;
            }
            Ok(!choca)
        });
        match puesto {
            Ok(true) => return 0,
            Ok(false) if orden & SIN_ESPERAR != 0 => return error(crate::EAGAIN),
            Ok(false) => dashos::dormir_us(1000),
            Err(x) => return error(x),
        };
    }
}

/// `struct linux_dirent64`: d_ino (u64), d_off (i64), d_reclen (u16), d_type (u8) y el nombre con su cero, a 8 bytes.
pub fn getdents64(fd: usize, p: *mut u8, n: usize) -> usize {
    const DT_DIR: u8 = 4;
    const DT_REG: u8 = 8;
    r(con_estado(|e| {
        let buf = slice_mut(p, n)?;
        // La lista, la primera vez: `.`, `..` y lo de dentro (en la raíz, los volúmenes y las asignaciones).
        let falta = match &e.abierto(fd)?.clase {
            Clase::Cajon { lista: None, asa, camino, .. } => Some((asa.is_none(), camino.clone())),
            Clase::Cajon { .. } => None,
            _ => return Err(ENOTDIR),
        };
        if let Some((raiz, camino)) = falta {
            let mut v = alloc::vec![(String::from("."), DT_DIR), (String::from(".."), DT_DIR)];
            let s = e.sis()?;
            if raiz {
                for l in s.tabla.lineas() {
                    let nombre = String::from_utf8_lossy(l.nombre).into_owned();
                    if !v.iter().any(|(x, _)| x.eq_ignore_ascii_case(&nombre)) {
                        v.push((nombre, DT_DIR));
                    }
                }
            } else {
                let c = amiga(&camino).unwrap_or_default();
                for x in s.listar(&c).map_err(errno)? {
                    v.push((x.nombre, if x.datos.cajon() { DT_DIR } else { DT_REG }));
                }
            }
            if let Clase::Cajon { lista, .. } = &mut e.abierto(fd)?.clase {
                *lista = Some(v);
            }
        }
        let ab = e.abierto(fd)?;
        let Clase::Cajon { lista: Some(lista), camino, .. } = &ab.clase else { return Err(ENOTDIR) };
        let mut usado = 0;
        while let Some((nombre, tipo)) = lista.get(ab.pos as usize) {
            let largo = (19 + nombre.len() + 1).div_ceil(8) * 8;
            if usado + largo > buf.len() {
                if usado == 0 {
                    return Err(EINVAL);
                }
                break;
            }
            let d = &mut buf[usado..usado + largo];
            d.fill(0);
            let mut ruta = camino.clone();
            ruta.push('/');
            ruta.push_str(nombre);
            d[0..8].copy_from_slice(&inodo(&ruta).to_le_bytes());
            d[8..16].copy_from_slice(&(ab.pos + 1).to_le_bytes());
            d[16..18].copy_from_slice(&(largo as u16).to_le_bytes());
            d[18] = *tipo;
            d[19..19 + nombre.len()].copy_from_slice(nombre.as_bytes());
            usado += largo;
            ab.pos += 1;
        }
        Ok(usado)
    }))
}

pub fn dup(fd: usize, desde: usize) -> usize {
    r(con_estado(|e| {
        let k = e.fds.get(fd).copied().flatten().ok_or(EBADF)?;
        let nuevo = e.fd_libre(desde)?;
        e.abiertos[k].as_mut().ok_or(EBADF)?.refs += 1;
        e.fds[nuevo] = Some(k);
        Ok(nuevo)
    }))
}

pub fn dup3(viejo: usize, nuevo: usize) -> usize {
    if viejo == nuevo {
        return error(EINVAL);
    }
    if nuevo >= MAX_FD {
        return error(EBADF);
    }
    let mut fuera = None;
    r(con_estado(|e| {
        let k = e.fds.get(viejo).copied().flatten().ok_or(EBADF)?;
        if e.fds.get(nuevo).copied().flatten().is_some() {
            fuera = e.soltar(nuevo)?;
        }
        if e.fds.len() <= nuevo {
            e.fds.resize(nuevo + 1, None);
        }
        e.abiertos[k].as_mut().ok_or(EBADF)?.refs += 1;
        e.fds[nuevo] = Some(k);
        if nuevo <= 2 {
            CONSOLA_CAMBIADA.store(true, Ordering::Relaxed);
        }
        Ok(nuevo)
    }))
}

pub fn fcntl(fd: usize, orden: usize, arg: usize) -> usize {
    const F_DUPFD: usize = 0;
    const F_GETFD: usize = 1;
    const F_SETFD: usize = 2;
    const F_GETFL: usize = 3;
    const F_SETFL: usize = 4;
    const F_DUPFD_CLOEXEC: usize = 1030;
    // R5: los sellos de un `memfd` (softbuffer los pone): se aceptan y no se cumplen.
    const F_ADD_SEALS: usize = 1033;
    const F_GET_SEALS: usize = 1034;
    match orden {
        F_ADD_SEALS | F_GET_SEALS => r(con_estado(|e| match e.abierto(fd)?.clase {
            Clase::Memoria(_) => Ok(0),
            _ => Err(EINVAL),
        })),
        F_DUPFD | F_DUPFD_CLOEXEC => dup(fd, arg),
        F_SETFL => {
            if let Some(z) = zocalo(fd) {
                // SAFETY: el zócalo vive mientras su descriptor esté abierto.
                unsafe { (*z).no_bloquea = arg & O_NONBLOCK != 0 };
            }
            r(con_estado(|e| e.abierto(fd).map(|_| 0)))
        }
        F_GETFD | F_SETFD => r(con_estado(|e| e.abierto(fd).map(|_| 0))),
        F_GETFL => r(con_estado(|e| {
            Ok(match &e.abierto(fd)?.clase {
                Clase::Consola(0) => O_RDONLY,
                Clase::Consola(_) => 1,
                Clase::Fichero { acceso, anadir, .. } => acceso | if *anadir { O_APPEND } else { 0 },
                Clase::Cajon { .. } => O_RDONLY | O_DIRECTORY,
                Clase::Propio(_) => O_RDONLY,
                // SAFETY: el zócalo vive mientras su descriptor esté abierto.
                Clase::Zocalo(z) => 2 | if unsafe { (**z).no_bloquea } { O_NONBLOCK } else { 0 },
                Clase::Objeto(_) | Clase::Drm(_) | Clase::DrmObjeto(_) | Clase::Memoria(_) => 2,
            })
        })),
        _ => error(EINVAL),
    }
}

pub fn ioctl(fd: usize, peticion: usize, arg: usize) -> usize {
    const FIONBIO: usize = 0x5421;
    if let Some(z) = zocalo(fd) {
        if peticion == FIONBIO && arg != 0 {
            // SAFETY: un `int` del programa; el zócalo vive mientras su descriptor esté abierto.
            unsafe { (*z).no_bloquea = *(arg as *const i32) != 0 };
            return 0;
        }
        return error(crate::ENOTTY);
    }
    if let Some(gpu) = drm(fd) {
        return r(gpu.ioctl(None, peticion, arg));
    }
    if let Ok(o) = drm_objeto(fd) {
        return r(o.gpu.ioctl(Some(&o), peticion, arg));
    }
    let consola = con_estado(|e| match e.abierto(fd)?.clase {
        Clase::Consola(c) => Ok::<_, isize>(Some(c)),
        _ => Ok(None),
    });
    match consola {
        Ok(Some(c)) => crate::consola::ioctl(c as usize, peticion, arg),
        Ok(None) => error(crate::ENOTTY),
        Err(x) => error(x),
    }
}

/// Si `fd` es la consola (cuál) o un socket, sin quedarse con el cerrojo.
fn clase_rapida(fd: usize) -> Result<(Option<u8>, bool), isize> {
    con_estado(|e| match e.abierto(fd)?.clase {
        Clase::Consola(c) => Ok((Some(c), false)),
        Clase::Zocalo(_) => Ok((None, true)),
        _ => Ok((None, false)),
    })
}

/// Un descriptor nuevo para el socket `z`, o el error (en negativo, como las llamadas).
pub(crate) fn nuevo_zocalo(z: alloc::boxed::Box<crate::zocalos::Zocalo>) -> usize {
    let z = alloc::boxed::Box::into_raw(z);
    r(con_estado(|e| match e.fd_libre(0) {
        Ok(fd) => {
            let k = e.nuevo_abierto(Clase::Zocalo(z));
            e.fds[fd] = Some(k);
            Ok(fd)
        }
        Err(x) => {
            // SAFETY: el `Box` de arriba, que nadie más tiene.
            drop(unsafe { alloc::boxed::Box::from_raw(z) });
            Err(x)
        }
    }))
}

/// El socket del descriptor `fd`, si lo es.
pub(crate) fn zocalo(fd: usize) -> Option<*mut crate::zocalos::Zocalo> {
    con_estado(|e| match e.abierto(fd).ok()?.clase {
        Clase::Zocalo(z) => Some(z),
        _ => None,
    })
}

/// P4: con el objeto de `espera.rs` del descriptor `fd` (si lo es), con el cerrojo tomado: `None` si `fd` no está
/// abierto o es otra cosa.
pub(crate) fn con_objeto<R>(fd: usize, f: impl FnOnce(&mut crate::espera::Objeto) -> R) -> Option<R> {
    con_estado(|e| match &mut e.abierto(fd).ok()?.clase {
        Clase::Objeto(o) => Some(f(o)),
        _ => None,
    })
}

/// Un descriptor nuevo para un objeto de `espera.rs`.
pub(crate) fn nuevo_objeto(o: crate::espera::Objeto) -> usize {
    r(nuevo_fd(Clase::Objeto(o)))
}

fn nuevo_fd(clase: Clase) -> Result<usize, isize> {
    con_estado(|e| {
        let fd = e.fd_libre(0)?;
        let k = e.nuevo_abierto(clase);
        e.fds[fd] = Some(k);
        Ok(fd)
    })
}

/// La conexión con la GPU del descriptor `fd`, si lo es. Quien la usa la retiene: otro hilo puede cerrar el descriptor.
pub(crate) fn drm(fd: usize) -> Option<alloc::sync::Arc<crate::drm::Aparato>> {
    con_estado(|e| match &e.abierto(fd).ok()?.clase {
        Clase::Drm(gpu) => Some(gpu.clone()),
        _ => None,
    })
}

/// Lo que dio un `ioctl` de la GPU como descriptor: `EBADF` si `fd` no está abierto y `EINVAL` si es otra cosa.
pub(crate) fn drm_objeto(fd: usize) -> Result<alloc::sync::Arc<crate::drm::Objeto>, isize> {
    con_estado(|e| match &e.abierto(fd)?.clase {
        Clase::DrmObjeto(o) => Ok(o.clone()),
        _ => Err(EINVAL),
    })
}

/// Un descriptor nuevo para lo que dio un `ioctl` de la GPU. Si no cabe, se suelta aquí, sin el cerrojo.
pub(crate) fn nuevo_drm(o: alloc::sync::Arc<crate::drm::Objeto>) -> Result<usize, isize> {
    nuevo_fd(Clase::DrmObjeto(o.clone()))
}

/// R5: `memfd_create` (el nombre no se guarda; las banderas, `MFD_CLOEXEC` y `MFD_ALLOW_SEALING`, no cambian nada).
pub fn memfd_create(_nombre: *const u8, _banderas: usize) -> usize {
    r(con_estado(|e| {
        let fd = e.fd_libre(0)?;
        let k = e.nuevo_abierto(Clase::Memoria(crate::memfd::Memfd::nuevo()));
        e.fds[fd] = Some(k);
        Ok(fd)
    }))
}

/// R5, para `mmap`: `None` si `fd` no es un `memfd`; si lo es, lo de `Memfd::para_proyectar`.
pub(crate) fn memfd_para_proyectar(fd: usize) -> Option<Option<(u32, u64, bool)>> {
    con_estado(|e| match &e.abierto(fd).ok()?.clase {
        Clase::Memoria(m) => Some(m.para_proyectar()),
        _ => None,
    })
}

/// R5, para `SCM_RIGHTS` hacia el compositor: la llave que viaja por `fd` (solo un `memfd`, y solo para leer).
pub(crate) fn llave_para_mandar(fd: usize) -> Result<u32, isize> {
    con_estado(|e| match &e.abierto(fd)?.clase {
        Clase::Memoria(m) => m.para_mandar(),
        _ => Err(EINVAL),
    })
}

/// R5, para `SCM_RIGHTS` desde el compositor: un descriptor para la llave `llave` (de memoria; si no, se cierra y
/// `None`).
pub(crate) fn descriptor_de_llave(llave: u32) -> Option<usize> {
    let Some(m) = crate::memfd::Memfd::de_llave(llave) else {
        dashos::cerrar(llave);
        return None;
    };
    con_estado(|e| {
        let fd = e.fd_libre(0).ok()?;
        let k = e.nuevo_abierto(Clase::Memoria(m));
        e.fds[fd] = Some(k);
        Some(fd)
    })
}

/// Lo que está listo de `fd` sin bloquear, con los bits de `poll` (`POLLNVAL` si no está abierto), y cuándo vence si
/// es un temporizador. Los ficheros y cajones siempre están listos; la entrada interactiva de un Shell, solo si ya hay
/// algo leído (si no, `ENTRADA_VACIA`).
pub(crate) fn listo(fd: usize) -> (u32, Option<u64>) {
    use crate::espera::*;
    if let Some(z) = zocalo(fd) {
        // SAFETY: el zócalo vive mientras su descriptor esté abierto.
        return (crate::zocalos::listo(unsafe { &mut *z }), None);
    }
    con_estado(|e| {
        let Ok(ab) = e.abierto(fd) else { return (POLLNVAL, None) };
        match &ab.clase {
            Clase::Consola(0) => {
                if !crate::consola::entrada_interactiva() || crate::consola::hay_leido() {
                    (POLLIN | POLLRDNORM, None)
                } else {
                    (ENTRADA_VACIA, None)
                }
            }
            Clase::Consola(_) => (POLLOUT | POLLWRNORM, None),
            Clase::Fichero { acceso, .. } => {
                let mut r = 0;
                if *acceso != 1 {
                    r |= POLLIN | POLLRDNORM;
                }
                if *acceso != O_RDONLY {
                    r |= POLLOUT | POLLWRNORM;
                }
                (r, None)
            }
            Clase::Cajon { .. } | Clase::Propio(_) => (POLLIN | POLLRDNORM, None),
            Clase::Memoria(_) => (POLLIN | POLLRDNORM | POLLOUT | POLLWRNORM, None),
            Clase::Objeto(o) => o.listo(),
            // Un nodo de render no da avisos por `read`: nunca hay nada que leer.
            Clase::Zocalo(_) | Clase::Drm(_) => (0, None),
            // Esperar a un `sync_file` con `poll` no está hecho: se dice, para que nadie se quede esperando.
            Clase::DrmObjeto(_) => (POLLNVAL, None),
        }
    })
}

/// P4 (`mmap` de ficheros): una referencia más al abierto de `fd`, que sigue aunque el programa cierre el descriptor.
/// Solo de un fichero: devuelve su número y el tamaño de ahora.
pub(crate) fn retener(fd: usize) -> Result<(usize, u64), isize> {
    con_estado(|e| {
        let k = e.fds.get(fd).copied().flatten().ok_or(EBADF)?;
        let ab = e.abiertos[k].as_mut().ok_or(EBADF)?;
        let Clase::Fichero { tam, .. } = ab.clase else { return Err(ENODEV) };
        ab.refs += 1;
        Ok((k, tam))
    })
}

/// Suelta lo que dio `retener`.
pub(crate) fn soltar_retenido(k: usize) {
    con_estado(|e| {
        let _ = e.soltar_abierto(k);
    });
}

/// Escribe en el fichero retenido `k`, desde `desde`, como mucho hasta su tamaño de ahora (lo de una proyección que
/// pasa del final no va al fichero, como en Linux).
pub(crate) fn escribir_retenido(k: usize, desde: u64, datos: &[u8]) -> Result<(), isize> {
    con_estado(|e| {
        let ab = e.abiertos.get_mut(k).and_then(|a| a.as_mut()).ok_or(EBADF)?;
        let Clase::Fichero { asa, tam, .. } = ab.clase else { return Err(EBADF) };
        if desde >= tam {
            return Ok(());
        }
        let n = ((tam - desde) as usize).min(datos.len());
        e.sis.as_mut().ok_or(EBADF)?.escribir(asa, desde, &datos[..n]).map_err(errno)
    })
}

/// Lee del fichero `fd` desde `desde` sin mover su posición (para `mmap`): cuántos bytes.
pub(crate) fn leer_en(fd: usize, buf: &mut [u8], desde: u64) -> Result<usize, isize> {
    leer_de(fd, buf, Some(desde))
}
