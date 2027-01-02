//! Los sockets (P3, docs/POSIX_LOOP.md): la API de Berkeley sobre el servicio de red de DashOS
//! (`dashos::red_cliente`). TCP con `Conexion` (conectar) y `Oido` (escuchar y aceptar), UDP con `Udp`.
//!
//! **El permiso.** La red no viene de serie: el primer socket pide a `sesiones` el servicio "red" (y escuchar, o UDP en
//! un puerto elegido, "red-escuchar"), que pregunta al usuario si el programa no lo tiene concedido. Sin él, `EACCES`.
//!
//! **Los nombres.** relibc resuelve con su propio DNS, por UDP, al servidor de `/etc/resolv.conf`. Ese fichero lo da
//! la capa (`ficheros.rs`) con una dirección que no es de nadie, `127.0.0.53`: lo que se manda ahí no sale a la red,
//! sino que se contesta aquí con el resolvedor del servicio (`hosts`, la caché y el servidor del DHCP), como un
//! servidor DNS (RFC 1035: la pregunta de vuelta y una respuesta A o AAAA por dirección).
//!
//! **La memoria.** Cada conexión es una memoria del servicio (sus anillos) que se proyecta en un tramo reservado
//! (`memoria::reservar`). Los anillos miden 64 KB.
//!
//! **Esperar.** Bloquea como en Linux (con `SO_RCVTIMEO`, con plazo), salvo con `O_NONBLOCK` o `MSG_DONTWAIT`, que dan
//! `EAGAIN`. Escuchar atiende hasta `OIDOS` entradas a la vez (el servicio da una por `ESCUCHAR`).

use crate::{EAGAIN, EFAULT, EINVAL, error};
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};
use dashos::protocolo::red as p;
use dashos::red_cliente::{Conexion, Oido, Udp};

const EACCES: isize = 13;
const ENOTSOCK: isize = 88;
const EDESTADDRREQ: isize = 89;
const EPROTONOSUPPORT: isize = 93;
const EOPNOTSUPP: isize = 95;
const EAFNOSUPPORT: isize = 97;
const EADDRINUSE: isize = 98;
const ENOBUFS: isize = 105;
const EISCONN: isize = 106;
const ENOTCONN: isize = 107;
const ETIMEDOUT: isize = 110;
const ECONNREFUSED: isize = 111;
const EHOSTUNREACH: isize = 113;
const ECONNRESET: isize = 104;
const EPIPE: isize = 32;

const AF_UNIX: u16 = 1;
const AF_INET: u16 = 2;
const AF_INET6: u16 = 10;
const SOCK_STREAM: usize = 1;
const SOCK_DGRAM: usize = 2;
const SOCK_NONBLOCK: usize = 0o4000;
const MSG_DONTWAIT: usize = 0x40;

const TAM: usize = 64 * 1024;
const OIDOS: usize = 4;
const PLAZO_CONECTAR_US: u64 = 30_000_000;
/// El servidor de nombres de `/etc/resolv.conf`: no sale a la red, lo contesta la capa.
pub(crate) const DNS_PROPIO: [u8; 4] = [127, 0, 0, 53];

static RED: AtomicU32 = AtomicU32::new(0);
static RED_ESCUCHAR: AtomicU32 = AtomicU32::new(0);

/// Un estado del servicio de red como error de Linux.
fn errno(e: i32) -> isize {
    match e {
        p::RECHAZADA => ECONNREFUSED,
        p::SIN_DIRECCION => EHOSTUNREACH,
        p::LIMITE => ENOBUFS,
        p::CORTADA => ECONNRESET,
        p::NO_EXISTE => ENOTCONN,
        p::NO_SOPORTADA => EAFNOSUPPORT,
        p::OCUPADO => EADDRINUSE,
        p::SIN_PERMISO => EACCES,
        p::SIN_RESPUESTA => ETIMEDOUT,
        _ => crate::EIO,
    }
}

/// La llave del servicio `nombre` ("red" o "red-escuchar"), pedida a `sesiones` la primera vez (puede preguntar al
/// usuario: hasta 35 s).
pub(crate) fn servicio(nombre: &str, cache: &AtomicU32) -> Result<u32, isize> {
    let l = cache.load(Ordering::Relaxed);
    if l != 0 {
        return Ok(l);
    }
    let sesiones = dashos::llaves::Tabla::leer().buscar("sesiones").ok_or(EACCES)?;
    let mut m = [0u8; 32];
    m[0..4].copy_from_slice(&dashos::protocolo::sesiones::SERVICIO.to_le_bytes());
    m[4..8].copy_from_slice(&(nombre.len() as u32).to_le_bytes());
    m[12..12 + nombre.len()].copy_from_slice(nombre.as_bytes());
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 4];
    let mut ll = [0u32; 1];
    let (n, k, _) = if dashos::canal_pedir(sesiones, &m[..12 + nombre.len()], &[suyo]) == 0 {
        dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 35_000_000)
    } else {
        dashos::cerrar(suyo);
        (-1, 0, 0)
    };
    dashos::cerrar(lectura);
    if n != 4 || i32::from_le_bytes(r) != 0 || k != 1 {
        return Err(EACCES);
    }
    match cache.compare_exchange(0, ll[0], Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => Ok(ll[0]),
        // Otro hilo la pidió a la vez: vale la suya.
        Err(otra) => {
            dashos::cerrar(ll[0]);
            Ok(otra)
        }
    }
}

/// Una dirección de Linux (`sockaddr_in` o `sockaddr_in6`): dirección (16 bytes; IPv4 en los 4 primeros), familia del
/// servicio (`IPV4`, `IPV6`) y puerto.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Dir {
    ip: [u8; 16],
    familia: u32,
    puerto: u16,
}

fn leer_dir(a: *const u8, largo: usize) -> Result<Dir, isize> {
    if a.is_null() || largo < 2 {
        return Err(EFAULT);
    }
    // SAFETY: la dirección y su largo, del programa.
    let b = unsafe { core::slice::from_raw_parts(a, largo) };
    let familia = u16::from_le_bytes([b[0], b[1]]);
    match familia {
        AF_INET if largo >= 16 => {
            let mut ip = [0u8; 16];
            ip[..4].copy_from_slice(&b[4..8]);
            Ok(Dir { ip, familia: p::IPV4, puerto: u16::from_be_bytes([b[2], b[3]]) })
        }
        AF_INET6 if largo >= 28 => {
            let mut ip = [0u8; 16];
            ip.copy_from_slice(&b[8..24]);
            Ok(Dir { ip, familia: p::IPV6, puerto: u16::from_be_bytes([b[2], b[3]]) })
        }
        AF_INET | AF_INET6 => Err(EINVAL),
        _ => Err(EAFNOSUPPORT),
    }
}

/// Escribe `d` en la dirección del programa (`a`, con su largo en `*largo`), cortada a lo que quepa.
fn poner_dir(d: &Dir, a: *mut u8, largo: *mut u32) {
    if a.is_null() || largo.is_null() {
        return;
    }
    let mut b = [0u8; 28];
    let n = if d.familia == p::IPV6 {
        b[0..2].copy_from_slice(&AF_INET6.to_le_bytes());
        b[8..24].copy_from_slice(&d.ip);
        28
    } else {
        b[0..2].copy_from_slice(&AF_INET.to_le_bytes());
        b[4..8].copy_from_slice(&d.ip[..4]);
        16
    };
    b[2..4].copy_from_slice(&d.puerto.to_be_bytes());
    // SAFETY: la dirección y su largo, del programa.
    unsafe {
        let cabe = (*largo as usize).min(n);
        core::ptr::copy_nonoverlapping(b.as_ptr(), a, cabe);
        *largo = n as u32;
    }
}

enum Clase {
    Nada,
    Tcp(Conexion, usize),
    Udp(Udp, usize),
    /// Los oídos que esperan, y las entradas que ya llegaron (las que vio `poll`) y aún no se aceptaron.
    Oyente(Vec<(Oido, usize)>, VecDeque<(Conexion, usize)>),
    /// Un UDP "conectado" a `DNS_PROPIO`: las respuestas que esperan a que se lean.
    Dns(VecDeque<Vec<u8>>),
    /// R5: un socket de Unix conectado al compositor (`unix.rs`).
    Wayland(crate::unix::Wayland),
}

pub(crate) struct Zocalo {
    familia: u16,
    tipo: usize,
    pub(crate) no_bloquea: bool,
    puerto_local: u16,
    remoto: Option<Dir>,
    plazo_us: u64,
    clase: Clase,
}

fn tramo() -> usize {
    (p::DATOS + 2 * TAM).div_ceil(4096) * 4096
}

fn reservar() -> Result<usize, isize> {
    crate::memoria::reservar(tramo()).ok_or(crate::ENOMEM)
}

fn soltar_tramo(va: usize) {
    crate::memoria::munmap(va, tramo());
}

impl Drop for Zocalo {
    fn drop(&mut self) {
        match core::mem::replace(&mut self.clase, Clase::Nada) {
            Clase::Tcp(c, va) => {
                c.cerrar();
                soltar_tramo(va);
            }
            Clase::Udp(u, va) => {
                u.cerrar();
                soltar_tramo(va);
            }
            Clase::Oyente(v, listas) => {
                for (o, va) in v {
                    o.cerrar();
                    soltar_tramo(va);
                }
                for (c, va) in listas {
                    c.cerrar();
                    soltar_tramo(va);
                }
            }
            Clase::Nada | Clase::Dns(_) | Clase::Wayland(_) => {}
        }
    }
}

pub fn socket(dominio: usize, tipo: usize, _proto: usize) -> usize {
    if dominio != AF_INET as usize && dominio != AF_INET6 as usize && dominio != AF_UNIX as usize {
        return error(EAFNOSUPPORT);
    }
    let t = tipo & 0xf;
    // R5: de Unix, solo de flujo (el del compositor).
    if dominio == AF_UNIX as usize && t != SOCK_STREAM {
        return error(EPROTONOSUPPORT);
    }
    if t != SOCK_STREAM && t != SOCK_DGRAM {
        return error(EPROTONOSUPPORT);
    }
    let z = Zocalo { familia: dominio as u16, tipo: t, no_bloquea: tipo & SOCK_NONBLOCK != 0, puerto_local: 0, remoto: None, plazo_us: 0, clase: Clase::Nada };
    crate::ficheros::nuevo_zocalo(Box::new(z))
}

/// El zócalo del descriptor `fd`. El descriptor no se cierra mientras se usa (`close` en otro hilo a la vez es un
/// fallo del programa, como en Linux).
fn zocalo<'a>(fd: usize) -> Result<&'a mut Zocalo, isize> {
    // SAFETY: el puntero es de un `Box` que vive mientras el descriptor esté abierto (`ficheros::soltar`).
    crate::ficheros::zocalo(fd).map(|z| unsafe { &mut *z }).ok_or(ENOTSOCK)
}

fn abrir_udp(z: &mut Zocalo) -> Result<(), isize> {
    if !matches!(z.clase, Clase::Nada) {
        return Ok(());
    }
    // Un puerto elegido es escuchar: otro permiso.
    let s = if z.puerto_local != 0 { servicio("red-escuchar", &RED_ESCUCHAR)? } else { servicio("red", &RED)? };
    let va = reservar()?;
    match Udp::abrir(s, z.puerto_local, va, TAM, PLAZO_CONECTAR_US) {
        Ok(u) => {
            z.puerto_local = u.puerto();
            z.clase = Clase::Udp(u, va);
            Ok(())
        }
        Err(e) => {
            soltar_tramo(va);
            Err(errno(e))
        }
    }
}

pub fn connect(fd: usize, a: *const u8, largo: usize) -> usize {
    let r = (|| {
        let z = zocalo(fd)?;
        if z.familia == AF_UNIX {
            return conectar_unix(z, a, largo);
        }
        let d = leer_dir(a, largo)?;
        if z.tipo == SOCK_DGRAM {
            if d.familia == p::IPV4 && d.ip[..4] == DNS_PROPIO && d.puerto == 53 {
                if !matches!(z.clase, Clase::Nada | Clase::Dns(_)) {
                    return Err(EISCONN);
                }
                z.clase = Clase::Dns(VecDeque::new());
            } else {
                abrir_udp(z)?;
            }
            z.remoto = Some(d);
            return Ok(0);
        }
        if !matches!(z.clase, Clase::Nada) {
            return Err(EISCONN);
        }
        let s = servicio("red", &RED)?;
        let va = reservar()?;
        let c = if d.familia == p::IPV6 {
            Conexion::conectar6(s, d.ip, d.puerto, va, TAM, PLAZO_CONECTAR_US)
        } else {
            Conexion::conectar(s, [d.ip[0], d.ip[1], d.ip[2], d.ip[3]], d.puerto, va, TAM, PLAZO_CONECTAR_US)
        };
        match c {
            Ok(c) => {
                z.puerto_local = c.puerto();
                z.remoto = Some(d);
                z.clase = Clase::Tcp(c, va);
                Ok(0)
            }
            Err(e) => {
                soltar_tramo(va);
                Err(errno(e))
            }
        }
    })();
    match r {
        Ok(v) => v,
        Err(e) => error(e),
    }
}

pub fn bind(fd: usize, a: *const u8, largo: usize) -> usize {
    let r = (|| {
        let z = zocalo(fd)?;
        let d = leer_dir(a, largo)?;
        if !matches!(z.clase, Clase::Nada) {
            return Err(EINVAL);
        }
        z.puerto_local = d.puerto;
        if z.tipo == SOCK_DGRAM {
            abrir_udp(z)?;
        }
        Ok(0)
    })();
    r.unwrap_or_else(error)
}

fn nuevo_oido(s: u32, puerto: u16) -> Result<(Oido, usize), isize> {
    let va = reservar()?;
    match Oido::escuchar(s, puerto, va, TAM, PLAZO_CONECTAR_US) {
        Ok(o) => Ok((o, va)),
        Err(e) => {
            soltar_tramo(va);
            Err(errno(e))
        }
    }
}

pub fn listen(fd: usize, cola: usize) -> usize {
    let r = (|| {
        let z = zocalo(fd)?;
        if z.tipo != SOCK_STREAM {
            return Err(EOPNOTSUPP);
        }
        if matches!(z.clase, Clase::Oyente(..)) {
            return Ok(0);
        }
        if !matches!(z.clase, Clase::Nada) || z.puerto_local == 0 {
            return Err(EINVAL);
        }
        let s = servicio("red-escuchar", &RED_ESCUCHAR)?;
        let mut v = Vec::new();
        for _ in 0..cola.clamp(1, OIDOS) {
            v.push(nuevo_oido(s, z.puerto_local)?);
        }
        z.clase = Clase::Oyente(v, VecDeque::new());
        Ok(0)
    })();
    r.unwrap_or_else(error)
}

/// Mira (como mucho `espera` µs) si entró alguien por alguno de los oídos: la conexión y su tramo. El oído que la dio
/// se cambia por otro, para el siguiente.
fn aceptar_uno(oidos: &mut Vec<(Oido, usize)>, puerto: u16, espera: u64) -> Result<Option<(Conexion, usize)>, isize> {
    for i in 0..oidos.len() {
        match oidos[i].0.aceptar(espera) {
            Ok(None) => {}
            Ok(Some(c)) => {
                let va = oidos[i].1;
                let s = servicio("red-escuchar", &RED_ESCUCHAR)?;
                match nuevo_oido(s, puerto) {
                    Ok(n) => {
                        let viejo = core::mem::replace(&mut oidos[i], n);
                        viejo.0.cerrar();
                    }
                    Err(_) => {
                        let (viejo, _) = oidos.remove(i);
                        viejo.cerrar();
                    }
                }
                return Ok(Some((c, va)));
            }
            Err(e) => return Err(errno(e)),
        }
    }
    Ok(None)
}

/// P4: lo que está listo de un zócalo, con los bits de `poll`, sin bloquear.
pub(crate) fn listo(z: &mut Zocalo) -> u32 {
    use crate::espera::*;
    let (puerto, tipo) = (z.puerto_local, z.tipo);
    match &mut z.clase {
        Clase::Tcp(c, _) => {
            let (rec, sitio) = c.pendiente();
            let mut r = 0;
            if rec > 0 {
                r |= POLLIN | POLLRDNORM;
            }
            match c.fase() {
                p::ABIERTA => {
                    if sitio > 0 {
                        r |= POLLOUT | POLLWRNORM;
                    }
                }
                p::CONECTANDO => {}
                p::CORTADA => r |= POLLIN | POLLERR | POLLHUP,
                _ => r |= POLLIN | POLLRDNORM | POLLHUP,
            }
            r
        }
        Clase::Udp(u, _) => POLLOUT | POLLWRNORM | if u.pendiente().0 > 0 { POLLIN | POLLRDNORM } else { 0 },
        Clase::Dns(respuestas) => POLLOUT | POLLWRNORM | if respuestas.is_empty() { 0 } else { POLLIN | POLLRDNORM },
        Clase::Wayland(w) => w.listo(),
        Clase::Oyente(oidos, listas) => {
            if listas.is_empty()
                && let Ok(Some(x)) = aceptar_uno(oidos, puerto, 0)
            {
                listas.push_back(x);
            }
            if listas.is_empty() { 0 } else { POLLIN | POLLRDNORM }
        }
        // Sin conectar: se puede escribir (UDP) o nada aún (TCP sin `connect`).
        Clase::Nada => if tipo == SOCK_DGRAM { POLLOUT | POLLWRNORM } else { POLLOUT | POLLHUP },
    }
}

pub fn accept4(fd: usize, a: *mut u8, largo: *mut u32, banderas: usize) -> usize {
    let r = (|| {
        let z = zocalo(fd)?;
        let (no_bloquea, plazo, puerto, familia) = (z.no_bloquea, z.plazo_us, z.puerto_local, z.familia);
        let Clase::Oyente(oidos, listas) = &mut z.clase else { return Err(EINVAL) };
        let fin = if plazo > 0 { dashos::ahora_us() + plazo } else { u64::MAX };
        loop {
            let espera = if no_bloquea || oidos.len() > 1 { 0 } else { 100_000 };
            let ya = match listas.pop_front() {
                Some(x) => Some(x),
                None => aceptar_uno(oidos, puerto, espera)?,
            };
            {
                if let Some((c, va)) = ya {
                    {
                        let (ip, fam, pr) = c.remoto();
                        let d = Dir { ip, familia: fam, puerto: pr };
                        poner_dir(&d, a, largo);
                        let nuevo = Zocalo {
                            familia,
                            tipo: SOCK_STREAM,
                            no_bloquea: banderas & SOCK_NONBLOCK != 0,
                            puerto_local: puerto,
                            remoto: Some(d),
                            plazo_us: 0,
                            clase: Clase::Tcp(c, va),
                        };
                        let fd = crate::ficheros::nuevo_zocalo(Box::new(nuevo));
                        return if (fd as isize) < 0 { Err(-(fd as isize)) } else { Ok(fd) };
                    }
                }
            }
            if no_bloquea {
                return Err(EAGAIN);
            }
            if dashos::ahora_us() >= fin {
                return Err(EAGAIN);
            }
            if oidos.len() > 1 {
                dashos::dormir_us(5_000);
            }
        }
    })();
    r.unwrap_or_else(error)
}

/// Envía `datos` por el zócalo (`a`: a quién, en UDP). `bloquea` falso: `MSG_DONTWAIT`.
/// R5: `connect` de un socket de Unix: solo al compositor (`sockaddr_un`: la familia, u16, y el camino).
fn conectar_unix(z: &mut Zocalo, a: *const u8, largo: usize) -> Result<usize, isize> {
    if a.is_null() || largo <= 2 {
        return Err(EINVAL);
    }
    if !matches!(z.clase, Clase::Nada) {
        return Err(EISCONN);
    }
    // SAFETY: el `sockaddr_un` del programa, de `largo` bytes.
    let d = unsafe { core::slice::from_raw_parts(a, largo.min(110)) };
    let camino = &d[2..];
    let camino = &camino[..camino.iter().position(|&c| c == 0).unwrap_or(camino.len())];
    if !crate::unix::es_del_compositor(camino) {
        return Err(crate::ENOENT);
    }
    z.clase = Clase::Wayland(crate::unix::Wayland::conectar()?);
    Ok(0)
}

pub(crate) fn enviar(fd: usize, datos: &[u8], a: Option<Dir>, sin_esperar: bool) -> Result<usize, isize> {
    let z = zocalo(fd)?;
    let no_bloquea = z.no_bloquea || sin_esperar;
    match &mut z.clase {
        Clase::Wayland(w) => w.enviar(datos, &[]),
        Clase::Tcp(c, _) => {
            let mut hecho = 0;
            while hecho < datos.len() {
                if c.fase() != p::ABIERTA {
                    return if hecho > 0 { Ok(hecho) } else { Err(EPIPE) };
                }
                let n = c.enviar(&datos[hecho..]);
                hecho += n;
                if n == 0 {
                    if no_bloquea {
                        return if hecho > 0 { Ok(hecho) } else { Err(EAGAIN) };
                    }
                    c.esperar(false, true, 0);
                }
            }
            Ok(hecho)
        }
        Clase::Dns(respuestas) => {
            respuestas.push_back(dns::contestar(datos));
            Ok(datos.len())
        }
        Clase::Nada if z.tipo == SOCK_DGRAM => {
            let d = a.or(z.remoto).ok_or(EDESTADDRREQ)?;
            if d.familia == p::IPV4 && d.ip[..4] == DNS_PROPIO && d.puerto == 53 {
                // Sin conectar, a la dirección propia: también contesta la capa.
                z.clase = Clase::Dns(VecDeque::new());
                return enviar(fd, datos, a, sin_esperar);
            }
            abrir_udp(z)?;
            enviar(fd, datos, Some(d), sin_esperar)
        }
        Clase::Udp(u, _) => {
            let d = a.or(z.remoto).ok_or(EDESTADDRREQ)?;
            if datos.len() > p::MAX_DATAGRAMA {
                return Err(90); // EMSGSIZE
            }
            loop {
                if u.enviar(datos, d.ip, d.familia, d.puerto) {
                    return Ok(datos.len());
                }
                if no_bloquea {
                    return Err(EAGAIN);
                }
                u.esperar(10_000);
            }
        }
        _ => Err(ENOTCONN),
    }
}

/// Recibe del zócalo: cuántos bytes y de quién.
pub(crate) fn recibir(fd: usize, buf: &mut [u8], sin_esperar: bool) -> Result<(usize, Option<Dir>), isize> {
    let z = zocalo(fd)?;
    let no_bloquea = z.no_bloquea || sin_esperar;
    let fin = if z.plazo_us > 0 { dashos::ahora_us() + z.plazo_us } else { u64::MAX };
    let remoto = z.remoto;
    match &mut z.clase {
        Clase::Wayland(w) => w.recibir(buf, no_bloquea).map(|n| (n, None)),
        Clase::Tcp(c, _) => loop {
            let n = c.recibir(buf);
            if n > 0 || buf.is_empty() {
                return Ok((n, remoto));
            }
            match c.fase() {
                p::ABIERTA | p::CONECTANDO => {}
                p::FIN => return Ok((0, remoto)),
                e => return if e == p::CORTADA { Err(ECONNRESET) } else { Ok((0, remoto)) },
            }
            if no_bloquea {
                return Err(EAGAIN);
            }
            let ahora = dashos::ahora_us();
            if ahora >= fin {
                return Err(EAGAIN);
            }
            c.esperar(true, false, if fin == u64::MAX { 0 } else { fin - ahora });
        },
        Clase::Udp(u, _) => loop {
            if let Some((n, ip, familia, puerto)) = u.recibir(buf) {
                return Ok((n, Some(Dir { ip, familia, puerto })));
            }
            if no_bloquea {
                return Err(EAGAIN);
            }
            let ahora = dashos::ahora_us();
            if ahora >= fin {
                return Err(EAGAIN);
            }
            u.esperar(if fin == u64::MAX { 0 } else { fin - ahora });
        },
        Clase::Dns(respuestas) => match respuestas.pop_front() {
            Some(r) => {
                let n = r.len().min(buf.len());
                buf[..n].copy_from_slice(&r[..n]);
                let mut ip = [0u8; 16];
                ip[..4].copy_from_slice(&DNS_PROPIO);
                Ok((n, Some(Dir { ip, familia: p::IPV4, puerto: 53 })))
            }
            None => Err(EAGAIN),
        },
        _ => Err(ENOTCONN),
    }
}

pub fn sendto(fd: usize, buf: *const u8, n: usize, banderas: usize, a: *const u8, largo: usize) -> usize {
    let r = (|| {
        let datos = if n == 0 { &[][..] } else if buf.is_null() { return Err(EFAULT) } else {
            // SAFETY: el búfer del programa.
            unsafe { core::slice::from_raw_parts(buf, n) }
        };
        let d = if a.is_null() { None } else { Some(leer_dir(a, largo)?) };
        enviar(fd, datos, d, banderas & MSG_DONTWAIT != 0)
    })();
    r.unwrap_or_else(error)
}

pub fn recvfrom(fd: usize, buf: *mut u8, n: usize, banderas: usize, a: *mut u8, largo: *mut u32) -> usize {
    let r = (|| {
        let b = if n == 0 { &mut [][..] } else if buf.is_null() { return Err(EFAULT) } else {
            // SAFETY: el búfer del programa.
            unsafe { core::slice::from_raw_parts_mut(buf, n) }
        };
        let (leidos, de) = recibir(fd, b, banderas & MSG_DONTWAIT != 0)?;
        if let Some(d) = de {
            poner_dir(&d, a, largo);
        }
        Ok(leidos)
    })();
    r.unwrap_or_else(error)
}

/// `struct msghdr`: nombre (puntero), su largo (u32), los trozos (`iovec`) y cuántos, el control y su largo, y las
/// banderas. El control solo cuenta en los sockets de Unix (R5: `SCM_RIGHTS` hacia el compositor).
pub fn sendmsg(fd: usize, m: *const usize, banderas: usize) -> usize {
    if m.is_null() {
        return error(EFAULT);
    }
    // SAFETY: un `struct msghdr` del programa.
    let (nombre, nlargo, iov, cuantos) = unsafe { (*m, *m.add(1) as u32 as usize, *m.add(2) as *const [usize; 2], *m.add(3)) };
    let mut datos = Vec::new();
    for i in 0..cuantos {
        // SAFETY: `cuantos` iovec del programa.
        let [base, largo] = unsafe { *iov.add(i) };
        if largo > 0 {
            // SAFETY: cada trozo, del programa.
            datos.extend_from_slice(unsafe { core::slice::from_raw_parts(base as *const u8, largo) });
        }
    }
    if let Ok(z) = zocalo(fd)
        && let Clase::Wayland(w) = &mut z.clase
    {
        // SAFETY: el control y su largo, en el `msghdr`.
        let (control, clargo) = unsafe { (*m.add(4) as *const u8, *m.add(5)) };
        let llaves = match llaves_de_control(control, clargo) {
            Ok(l) => l,
            Err(e) => return error(e),
        };
        return w.enviar(&datos, &llaves).unwrap_or_else(error);
    }
    sendto(fd, datos.as_ptr(), datos.len(), banderas, nombre as *const u8, nlargo)
}

const SOL_SOCKET: i32 = 1;
const SCM_RIGHTS: i32 = 1;
/// `struct cmsghdr`: largo (usize), nivel (i32) y tipo (i32); los datos detrás, alineados a 8.
const CABECERA_CMSG: usize = 16;

/// R5: las llaves que corresponden a los descriptores de los `SCM_RIGHTS` de un control. Si uno no se puede mandar, se
/// cierran las ya sacadas y error.
fn llaves_de_control(control: *const u8, largo: usize) -> Result<Vec<u32>, isize> {
    let mut llaves = Vec::new();
    let mut i = 0;
    while !control.is_null() && i + CABECERA_CMSG <= largo {
        // SAFETY: una cabecera dentro del control del programa.
        let (clen, nivel, tipo) = unsafe { ((control.add(i) as *const usize).read_unaligned(), (control.add(i + 8) as *const i32).read_unaligned(), (control.add(i + 12) as *const i32).read_unaligned()) };
        if clen < CABECERA_CMSG || i + clen > largo {
            break;
        }
        if nivel == SOL_SOCKET && tipo == SCM_RIGHTS {
            for k in 0..(clen - CABECERA_CMSG) / 4 {
                // SAFETY: los descriptores, dentro de esa cabecera.
                let fd = unsafe { (control.add(i + CABECERA_CMSG + 4 * k) as *const i32).read_unaligned() };
                match crate::ficheros::llave_para_mandar(fd as usize) {
                    Ok(l) => llaves.push(l),
                    Err(e) => {
                        llaves.iter().for_each(|&l| {
                            dashos::cerrar(l);
                        });
                        return Err(e);
                    }
                }
            }
        }
        i += clen.div_ceil(8) * 8;
    }
    Ok(llaves)
}

/// R5: `recvmsg` de un socket de Unix: los bytes en los trozos y las llaves que llegaron, como descriptores en un
/// `SCM_RIGHTS` (las que quepan en el control; las demás, para la próxima).
fn recvmsg_unix(w: &mut crate::unix::Wayland, m: *mut usize, banderas: usize, no_bloquea: bool) -> usize {
    // SAFETY: un `struct msghdr` del programa.
    let (iov, cuantos, control, clargo) = unsafe { (*m.add(2) as *const [usize; 2], *m.add(3), *m.add(4) as *mut u8, *m.add(5)) };
    let total: usize = (0..cuantos).map(|i| unsafe { (*iov.add(i))[1] }).sum();
    let mut b = alloc::vec![0u8; total];
    let n = match w.recibir(&mut b, no_bloquea || banderas & MSG_DONTWAIT != 0) {
        Ok(n) => n,
        Err(e) => return error(e),
    };
    let mut hecho = 0;
    for i in 0..cuantos {
        // SAFETY: los trozos del programa.
        let [base, largo] = unsafe { *iov.add(i) };
        let c = largo.min(n - hecho);
        unsafe { core::ptr::copy_nonoverlapping(b.as_ptr().add(hecho), base as *mut u8, c) };
        hecho += c;
    }
    let caben = if control.is_null() || clargo < CABECERA_CMSG + 4 { 0 } else { (clargo - CABECERA_CMSG) / 4 };
    let mut fds = Vec::new();
    if n > 0 {
        for l in w.tomar_llaves(caben) {
            if let Some(fd) = crate::ficheros::descriptor_de_llave(l) {
                fds.push(fd as i32);
            }
        }
    }
    let usado = if fds.is_empty() {
        0
    } else {
        // SAFETY: cabe en el control del programa (`caben`).
        unsafe {
            (control as *mut usize).write_unaligned(CABECERA_CMSG + 4 * fds.len());
            (control.add(8) as *mut i32).write_unaligned(SOL_SOCKET);
            (control.add(12) as *mut i32).write_unaligned(SCM_RIGHTS);
            for (k, fd) in fds.iter().enumerate() {
                (control.add(CABECERA_CMSG + 4 * k) as *mut i32).write_unaligned(*fd);
            }
        }
        (CABECERA_CMSG + 4 * fds.len()).div_ceil(8) * 8
    };
    // SAFETY: el largo del nombre, del control y las banderas, en el `msghdr`.
    unsafe {
        *(m.add(1) as *mut u32) = 0;
        *m.add(5) = usado.min(clargo);
        *(m.add(6) as *mut i32) = 0;
    }
    n
}

pub fn recvmsg(fd: usize, m: *mut usize, banderas: usize) -> usize {
    if m.is_null() {
        return error(EFAULT);
    }
    if let Ok(z) = zocalo(fd) {
        let no_bloquea = z.no_bloquea;
        if let Clase::Wayland(w) = &mut z.clase {
            return recvmsg_unix(w, m, banderas, no_bloquea);
        }
    }
    // SAFETY: un `struct msghdr` del programa.
    let (nombre, iov, cuantos) = unsafe { (*m as *mut u8, *m.add(2) as *const [usize; 2], *m.add(3)) };
    let total: usize = (0..cuantos).map(|i| unsafe { (*iov.add(i))[1] }).sum();
    let mut b = alloc::vec![0u8; total];
    let mut nlargo = unsafe { *m.add(1) as u32 };
    let n = recvfrom(fd, b.as_mut_ptr(), total, banderas, nombre, &mut nlargo);
    if (n as isize) < 0 {
        return n;
    }
    let mut hecho = 0;
    for i in 0..cuantos {
        // SAFETY: como arriba.
        let [base, largo] = unsafe { *iov.add(i) };
        let c = largo.min(n - hecho);
        unsafe { core::ptr::copy_nonoverlapping(b.as_ptr().add(hecho), base as *mut u8, c) };
        hecho += c;
    }
    // SAFETY: el largo del nombre y las banderas, en el `msghdr`.
    unsafe {
        *(m.add(1) as *mut u32) = nlargo;
        *(m.add(6) as *mut i32) = 0;
    }
    n
}

pub fn getsockname(fd: usize, a: *mut u8, largo: *mut u32) -> usize {
    match zocalo(fd) {
        Ok(z) => {
            let familia = if z.familia == AF_INET6 { p::IPV6 } else { p::IPV4 };
            poner_dir(&Dir { ip: [0; 16], familia, puerto: z.puerto_local }, a, largo);
            0
        }
        Err(e) => error(e),
    }
}

pub fn getpeername(fd: usize, a: *mut u8, largo: *mut u32) -> usize {
    match zocalo(fd) {
        Ok(z) => match z.remoto {
            Some(d) => {
                poner_dir(&d, a, largo);
                0
            }
            None => error(ENOTCONN),
        },
        Err(e) => error(e),
    }
}

pub fn setsockopt(fd: usize, nivel: usize, opcion: usize, v: *const u8, largo: usize) -> usize {
    const SOL_SOCKET: usize = 1;
    const SO_RCVTIMEO: usize = 20;
    match zocalo(fd) {
        Ok(z) => {
            if nivel == SOL_SOCKET && opcion == SO_RCVTIMEO && !v.is_null() && largo >= 16 {
                // SAFETY: un `struct timeval` del programa.
                let [s, us] = unsafe { *(v as *const [i64; 2]) };
                z.plazo_us = s.max(0) as u64 * 1_000_000 + us.max(0) as u64;
            }
            0
        }
        Err(e) => error(e),
    }
}

pub fn getsockopt(fd: usize, nivel: usize, opcion: usize, v: *mut u8, largo: *mut u32) -> usize {
    const SOL_SOCKET: usize = 1;
    const SO_TYPE: usize = 3;
    match zocalo(fd) {
        Ok(z) => {
            if v.is_null() || largo.is_null() {
                return error(EFAULT);
            }
            let x: i32 = if nivel == SOL_SOCKET && opcion == SO_TYPE { z.tipo as i32 } else { 0 };
            // SAFETY: un entero y su largo, del programa.
            unsafe {
                if *largo >= 4 {
                    (v as *mut i32).write_unaligned(x);
                    *largo = 4;
                }
            }
            0
        }
        Err(e) => error(e),
    }
}

/// `shutdown`: el servicio no cierra a medias; el cierre de verdad, al cerrar el descriptor.
pub fn shutdown(fd: usize) -> usize {
    match zocalo(fd) {
        Ok(_) => 0,
        Err(e) => error(e),
    }
}

/// El resolvedor de la capa, como un servidor DNS (RFC 1035) en `DNS_PROPIO`.
mod dns {
    use super::*;

    /// La respuesta a la pregunta `q`: las direcciones del resolvedor del servicio, o "no existe".
    pub fn contestar(q: &[u8]) -> Vec<u8> {
        let mut r = Vec::new();
        if q.len() < 12 {
            return r;
        }
        // La pregunta: los nombres por etiquetas, hasta el cero; detrás, tipo y clase.
        let mut i = 12;
        let mut nombre = Vec::new();
        while i < q.len() && q[i] != 0 {
            let l = q[i] as usize;
            if l & 0xc0 != 0 || i + 1 + l > q.len() {
                return r;
            }
            if !nombre.is_empty() {
                nombre.push(b'.');
            }
            nombre.extend_from_slice(&q[i + 1..i + 1 + l]);
            i += 1 + l;
        }
        if i + 5 > q.len() {
            return r;
        }
        let fin_pregunta = i + 5;
        let tipo = u16::from_be_bytes([q[i + 1], q[i + 2]]);
        let (familia, largo) = match tipo {
            1 => (p::IPV4, 4),
            28 => (p::IPV6, 16),
            _ => (0, 0),
        };
        let dirs = match (familia, servicio("red", &RED)) {
            (0, _) | (_, Err(_)) => None,
            (f, Ok(s)) => dashos::red_cliente::resolver(s, &nombre, f, ([0; 4], 0), 10_000_000).ok(),
        };
        let n = dirs.as_ref().map_or(0, |d| d.n);
        // Cabecera: el mismo número, respuesta (QR), recursión pedida y disponible, y "no existe" (3) si no hay nada.
        r.extend_from_slice(&q[0..2]);
        let rcode = if dirs.is_none() && familia != 0 { 3 } else { 0 };
        r.extend_from_slice(&(0x8180u16 | rcode).to_be_bytes());
        r.extend_from_slice(&1u16.to_be_bytes());
        r.extend_from_slice(&(n as u16).to_be_bytes());
        r.extend_from_slice(&[0, 0, 0, 0]);
        r.extend_from_slice(&q[12..fin_pregunta]);
        if let Some(d) = dirs {
            for k in 0..n {
                r.extend_from_slice(&[0xc0, 12]);
                r.extend_from_slice(&tipo.to_be_bytes());
                r.extend_from_slice(&1u16.to_be_bytes());
                r.extend_from_slice(&d.ttl.max(1).to_be_bytes());
                r.extend_from_slice(&(largo as u16).to_be_bytes());
                r.extend_from_slice(&d.dirs[k][..largo]);
            }
        }
        r
    }
}
