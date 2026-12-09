//! P4: esperar a varios descriptores a la vez (`poll`, `ppoll` y `epoll`; el `select` de relibc va sobre `epoll`) y
//! los descriptores que solo sirven para eso: `timerfd` (un temporizador que se lee) y `eventfd` (un contador).
//!
//! **Cómo se espera.** DashOS no tiene una llamada para dormir hasta que se mueva cualquiera de varias cosas (canales de
//! red, la puerta del Shell, la hora). Así que se mira cada descriptor sin bloquear (`ficheros::listo`) y, si ninguno
//! está listo, se duerme un poco y se vuelve a mirar: 1 ms la primera vez, el doble cada vuelta, hasta 10 ms, y nunca
//! más allá del plazo ni del próximo vencimiento de un temporizador. Cuesta algo de CPU mientras se espera, pero vale
//! para todo lo que hay.
//!
//! **La entrada de un Shell** no se puede mirar sin bloquear (el Shell contesta `LEER` cuando hay una línea). Si lo
//! único por lo que se espera sin plazo es esa entrada (o también otras cosas, pero ninguna está lista y no hay plazo),
//! se lee una línea al búfer de la consola y entonces está lista. Mientras, lo demás no se mira: un programa que espera a
//! la vez al teclado y a la red sin plazo no ve la red hasta que se teclea algo. Con plazo, la entrada no se da por
//! lista hasta que haya algo en el búfer.
//!
//! `epoll` es de nivel: `EPOLLET` se acepta y se trata igual (el programa vuelve a ver lo que no leyó); `EPOLLONESHOT`
//! sí se cumple.

use crate::{EBADF, EFAULT, EINVAL, error};
use alloc::vec::Vec;

pub(crate) const POLLIN: u32 = 0x1;
pub(crate) const POLLOUT: u32 = 0x4;
pub(crate) const POLLERR: u32 = 0x8;
pub(crate) const POLLHUP: u32 = 0x10;
pub(crate) const POLLNVAL: u32 = 0x20;
pub(crate) const POLLRDNORM: u32 = 0x40;
pub(crate) const POLLWRNORM: u32 = 0x100;
const EPOLLRDHUP: u32 = 0x2000;
const EPOLLONESHOT: u32 = 1 << 30;
const EPOLLET: u32 = 1 << 31;
/// Interno: la entrada interactiva de un Shell, sin nada en el búfer (no se sabe sin bloquear).
pub(crate) const ENTRADA_VACIA: u32 = 1 << 20;

const EEXIST: isize = 17;
const ENOENT: isize = 2;
const EAGAIN: isize = 11;

const O_NONBLOCK: usize = 0o4000;
const TFD_TIMER_ABSTIME: usize = 1;
const EFD_SEMAPHORE: usize = 1;
const CLOCK_REALTIME: usize = 0;

/// Lo que hay detrás de un descriptor de `epoll`, `timerfd` o `eventfd`.
pub(crate) enum Objeto {
    /// Los descriptores que vigila: el descriptor, lo que quiere (con `EPOLLONESHOT`; 0 si ya saltó) y su dato.
    Epoll(Vec<(usize, u32, u64)>),
    /// `vence`: cuándo (en el reloj de `ahora_ns`; 0 desarmado); `intervalo`: cada cuánto se repite (0, una vez).
    Temporizador { real: bool, vence: u64, intervalo: u64, no_bloquea: bool },
    Evento { cuenta: u64, semaforo: bool, no_bloquea: bool },
}

impl Objeto {
    /// Lo que está listo y, si es un temporizador armado, cuándo vence.
    pub(crate) fn listo(&self) -> (u32, Option<u64>) {
        match self {
            // Un epoll dentro de otro: no se mira (lo mira `listo_fd`, fuera del cerrojo).
            Objeto::Epoll(_) => (0, None),
            Objeto::Temporizador { vence, .. } => {
                if *vence == 0 {
                    (0, None)
                } else if dashos::ahora_ns() >= *vence {
                    (POLLIN | POLLRDNORM, None)
                } else {
                    (0, Some(*vence))
                }
            }
            Objeto::Evento { cuenta, .. } => {
                let mut r = 0;
                if *cuenta > 0 {
                    r |= POLLIN | POLLRDNORM;
                }
                if *cuenta < u64::MAX - 1 {
                    r |= POLLOUT | POLLWRNORM;
                }
                (r, None)
            }
        }
    }

    /// Una lectura de 8 bytes sin bloquear: el valor, `EAGAIN` si aún no hay o el error.
    fn leer(&mut self) -> Result<u64, isize> {
        match self {
            Objeto::Temporizador { vence, intervalo, .. } => {
                let ahora = dashos::ahora_ns();
                if *vence == 0 || ahora < *vence {
                    return Err(EAGAIN);
                }
                if *intervalo == 0 {
                    *vence = 0;
                    Ok(1)
                } else {
                    let n = 1 + (ahora - *vence) / *intervalo;
                    *vence += n * *intervalo;
                    Ok(n)
                }
            }
            Objeto::Evento { cuenta, semaforo, .. } => {
                if *cuenta == 0 {
                    return Err(EAGAIN);
                }
                if *semaforo {
                    *cuenta -= 1;
                    Ok(1)
                } else {
                    Ok(core::mem::take(cuenta))
                }
            }
            Objeto::Epoll(_) => Err(EINVAL),
        }
    }

    fn no_bloquea(&self) -> bool {
        match self {
            Objeto::Temporizador { no_bloquea, .. } | Objeto::Evento { no_bloquea, .. } => *no_bloquea,
            Objeto::Epoll(_) => true,
        }
    }

    /// Cuándo vence, para dormir hasta entonces.
    fn vence(&self) -> Option<u64> {
        match self {
            Objeto::Temporizador { vence, .. } if *vence != 0 => Some(*vence),
            _ => None,
        }
    }
}

/// `read` de un descriptor de este módulo (8 bytes): `None` si no lo es.
pub(crate) fn leer(fd: usize, buf: &mut [u8]) -> Option<Result<usize, isize>> {
    let mut paso = 1_000;
    loop {
        let r = crate::ficheros::con_objeto(fd, |o| {
            if buf.len() < 8 {
                return (Err(EINVAL), true, None);
            }
            (o.leer(), o.no_bloquea(), o.vence())
        });
        match r? {
            (Ok(v), _, _) => {
                buf[..8].copy_from_slice(&v.to_ne_bytes());
                return Some(Ok(8));
            }
            (Err(EAGAIN), false, vence) => {
                let ahora = dashos::ahora_ns();
                let hasta = vence.map_or(paso, |v| (v.saturating_sub(ahora) / 1000).clamp(1, 10_000));
                dashos::dormir_us(hasta.min(paso));
                paso = (paso * 2).min(10_000);
            }
            (Err(x), _, _) => return Some(Err(x)),
        }
    }
}

/// `write` de un `eventfd` (8 bytes, el valor que se suma): `None` si no es de este módulo.
pub(crate) fn escribir(fd: usize, datos: &[u8]) -> Option<Result<usize, isize>> {
    let mut paso = 1_000;
    loop {
        let r = crate::ficheros::con_objeto(fd, |o| {
            let Objeto::Evento { cuenta, no_bloquea, .. } = o else { return Err(EINVAL) };
            if datos.len() < 8 {
                return Err(EINVAL);
            }
            let v = u64::from_ne_bytes(datos[..8].try_into().unwrap());
            if v == u64::MAX {
                return Err(EINVAL);
            }
            match cuenta.checked_add(v).filter(|&s| s < u64::MAX) {
                Some(s) => {
                    *cuenta = s;
                    Ok(Ok(8))
                }
                None if *no_bloquea => Err(EAGAIN),
                None => Ok(Err(())),
            }
        });
        match r? {
            Err(x) => return Some(Err(x)),
            Ok(Ok(n)) => return Some(Ok(n)),
            Ok(Err(())) => {
                dashos::dormir_us(paso);
                paso = (paso * 2).min(10_000);
            }
        }
    }
}

/// Lo que está listo de `fd` (los bits de `poll`) y, si es un temporizador, cuándo vence. Un `epoll` está listo para
/// leer si alguno de los suyos lo está.
pub(crate) fn listo_fd(fd: usize) -> (u32, Option<u64>) {
    if let Some(Some(lista)) = crate::ficheros::con_objeto(fd, |o| match o {
        Objeto::Epoll(v) => Some(v.clone()),
        _ => None,
    }) {
        let mut vence = None;
        for (f, quiere, _) in lista {
            if f == fd {
                continue;
            }
            let (l, v) = crate::ficheros::listo(f);
            vence = antes(vence, v);
            if l & (quiere | POLLERR | POLLHUP) & !ENTRADA_VACIA != 0 {
                return (POLLIN | POLLRDNORM, None);
            }
        }
        return (0, vence);
    }
    crate::ficheros::listo(fd)
}

fn antes(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, None) => x,
        (None, y) => y,
    }
}

/// El bucle de espera: `mirar` cuenta lo que está listo (y dice si alguno es la entrada vacía de un Shell y cuándo
/// vence el próximo temporizador). `plazo`: hasta cuándo (en `ahora_ns`), `None` sin plazo.
fn esperar(plazo: Option<u64>, mut mirar: impl FnMut() -> (usize, bool, Option<u64>)) -> usize {
    let mut paso_us = 1_000u64;
    loop {
        let (listos, entrada, vence) = mirar();
        if listos > 0 {
            return listos;
        }
        let ahora = dashos::ahora_ns();
        if plazo.is_some_and(|p| ahora >= p) {
            return 0;
        }
        if entrada && plazo.is_none() && vence.is_none() {
            // Solo queda esperar al teclado: una línea al búfer, y se vuelve a mirar.
            crate::consola::rellenar();
            continue;
        }
        let hasta = antes(plazo, vence).map_or(u64::MAX, |h| h.saturating_sub(ahora) / 1000);
        dashos::dormir_us(paso_us.min(hasta).max(1));
        paso_us = (paso_us * 2).min(10_000);
    }
}

/// El plazo de `poll` (milisegundos; negativo, sin plazo).
fn plazo_ms(ms: i32) -> Option<u64> {
    (ms >= 0).then(|| dashos::ahora_ns() + ms as u64 * 1_000_000)
}

/// El plazo de un `struct timespec` relativo (nulo, sin plazo).
fn plazo_ts(ts: *const [i64; 2]) -> Result<Option<u64>, isize> {
    if ts.is_null() {
        return Ok(None);
    }
    // SAFETY: un `struct timespec` del programa.
    let [s, ns] = unsafe { ts.read_unaligned() };
    if s < 0 || !(0..1_000_000_000).contains(&ns) {
        return Err(EINVAL);
    }
    Ok(Some(dashos::ahora_ns().saturating_add(s as u64 * 1_000_000_000 + ns as u64)))
}

/// `struct pollfd`: fd (i32), events (i16) y revents (i16).
fn poll_con(fds: *mut [i16; 4], n: usize, plazo: Option<u64>) -> usize {
    if n > 4096 {
        return error(EINVAL);
    }
    if n > 0 && fds.is_null() {
        return error(EFAULT);
    }
    // SAFETY: `n` estructuras `pollfd` del programa.
    let lista = unsafe { core::slice::from_raw_parts_mut(fds as *mut u8, n * 8) };
    esperar(plazo, || {
        let (mut listos, mut entrada, mut vence) = (0, false, None);
        for p in lista.chunks_exact_mut(8) {
            let fd = i32::from_ne_bytes(p[0..4].try_into().unwrap());
            let quiere = u16::from_ne_bytes(p[4..6].try_into().unwrap()) as u32;
            let r = if fd < 0 {
                0
            } else {
                let (l, v) = listo_fd(fd as usize);
                vence = antes(vence, v);
                if l & ENTRADA_VACIA != 0 && quiere & (POLLIN | POLLRDNORM) != 0 {
                    entrada = true;
                }
                l & (quiere | POLLERR | POLLHUP | POLLNVAL)
            };
            p[6..8].copy_from_slice(&(r as u16).to_ne_bytes());
            listos += (r != 0) as usize;
        }
        (listos, entrada, vence)
    })
}

pub fn poll(fds: usize, n: usize, ms: usize) -> usize {
    poll_con(fds as *mut [i16; 4], n, plazo_ms(ms as i32))
}

pub fn ppoll(fds: usize, n: usize, ts: usize) -> usize {
    match plazo_ts(ts as *const [i64; 2]) {
        Ok(p) => poll_con(fds as *mut [i16; 4], n, p),
        Err(x) => error(x),
    }
}

/// Un descriptor nuevo para `o`.
fn nuevo(o: Objeto) -> usize {
    crate::ficheros::nuevo_objeto(o)
}

pub fn epoll_create1(_banderas: usize) -> usize {
    nuevo(Objeto::Epoll(Vec::new()))
}

/// `struct epoll_event`: events (u32), un hueco y data (u64), 16 bytes. En Linux x86-64 va empaquetada (12 bytes),
/// pero la de relibc no (ni la de su cabecera de C), y quien la usa aquí es relibc: como ella, en las dos.
const EV: (usize, usize) = (16, 8);

pub fn epoll_ctl(epfd: usize, op: usize, fd: usize, ev: *const u8) -> usize {
    const ADD: usize = 1;
    const DEL: usize = 2;
    const MOD: usize = 3;
    if epfd == fd {
        return error(EINVAL);
    }
    // Que `fd` exista (y no sea un fichero normal, que en Linux no se vigila: aquí sí, siempre listo).
    if crate::ficheros::listo(fd).0 & POLLNVAL != 0 {
        return error(EBADF);
    }
    let (quiere, dato) = if op == DEL {
        (0, 0)
    } else {
        if ev.is_null() {
            return error(EFAULT);
        }
        // SAFETY: un `struct epoll_event` del programa.
        let b = unsafe { core::slice::from_raw_parts(ev, EV.0) };
        (u32::from_ne_bytes(b[0..4].try_into().unwrap()), u64::from_ne_bytes(b[EV.1..EV.1 + 8].try_into().unwrap()))
    };
    let r = crate::ficheros::con_objeto(epfd, |o| {
        let Objeto::Epoll(v) = o else { return Err(EINVAL) };
        let i = v.iter().position(|x| x.0 == fd);
        match (op, i) {
            (ADD, Some(_)) => Err(EEXIST),
            (ADD, None) => {
                v.push((fd, quiere & !EPOLLET, dato));
                Ok(0)
            }
            (MOD, Some(i)) => {
                v[i] = (fd, quiere & !EPOLLET, dato);
                Ok(0)
            }
            (DEL, Some(i)) => {
                v.remove(i);
                Ok(0)
            }
            (MOD | DEL, None) => Err(ENOENT),
            _ => Err(EINVAL),
        }
    });
    match r {
        None => error(EBADF),
        Some(Err(x)) => error(x),
        Some(Ok(v)) => v,
    }
}

fn epoll_con(epfd: usize, eventos: *mut u8, max: usize, plazo: Option<u64>) -> usize {
    if max == 0 || max > 1 << 20 {
        return error(EINVAL);
    }
    if eventos.is_null() {
        return error(EFAULT);
    }
    if crate::ficheros::con_objeto(epfd, |o| matches!(o, Objeto::Epoll(_))) != Some(true) {
        return error(EINVAL);
    }
    // SAFETY: `max` estructuras `epoll_event` del programa.
    let salida = unsafe { core::slice::from_raw_parts_mut(eventos, max * EV.0) };
    esperar(plazo, || {
        let lista = crate::ficheros::con_objeto(epfd, |o| match o {
            Objeto::Epoll(v) => v.clone(),
            _ => Vec::new(),
        });
        let Some(lista) = lista else { return (0, false, None) };
        let (mut n, mut entrada, mut vence) = (0, false, None);
        for (fd, quiere, dato) in lista {
            if n == max || quiere & !EPOLLONESHOT == 0 {
                continue;
            }
            let (l, v) = listo_fd(fd);
            vence = antes(vence, v);
            if l & ENTRADA_VACIA != 0 && quiere & POLLIN != 0 {
                entrada = true;
            }
            let mut r = l & (quiere | POLLERR | POLLHUP) & !(ENTRADA_VACIA | EPOLLONESHOT);
            if r & POLLHUP != 0 && quiere & EPOLLRDHUP != 0 {
                r |= EPOLLRDHUP;
            }
            if r == 0 {
                continue;
            }
            let e = &mut salida[n * EV.0..(n + 1) * EV.0];
            e[0..4].copy_from_slice(&r.to_ne_bytes());
            e[EV.1..EV.1 + 8].copy_from_slice(&dato.to_ne_bytes());
            n += 1;
            if quiere & EPOLLONESHOT != 0 {
                let _ = crate::ficheros::con_objeto(epfd, |o| {
                    if let Objeto::Epoll(v) = o
                        && let Some(x) = v.iter_mut().find(|x| x.0 == fd)
                    {
                        x.1 = EPOLLONESHOT;
                    }
                });
            }
        }
        (n, entrada, vence)
    })
}

pub fn epoll_pwait(epfd: usize, eventos: usize, max: usize, ms: usize) -> usize {
    epoll_con(epfd, eventos as *mut u8, max, plazo_ms(ms as i32))
}

pub fn epoll_pwait2(epfd: usize, eventos: usize, max: usize, ts: usize) -> usize {
    match plazo_ts(ts as *const [i64; 2]) {
        Ok(p) => epoll_con(epfd, eventos as *mut u8, max, p),
        Err(x) => error(x),
    }
}

pub fn timerfd_create(reloj: usize, banderas: usize) -> usize {
    if !matches!(reloj, 0 | 1 | 7 | 8 | 9) {
        return error(EINVAL);
    }
    nuevo(Objeto::Temporizador { real: reloj == CLOCK_REALTIME || reloj == 8, vence: 0, intervalo: 0, no_bloquea: banderas & O_NONBLOCK != 0 })
}

fn ns_de(t: [i64; 2]) -> Result<u64, isize> {
    if t[0] < 0 || !(0..1_000_000_000).contains(&t[1]) {
        return Err(EINVAL);
    }
    Ok(t[0] as u64 * 1_000_000_000 + t[1] as u64)
}

/// `struct itimerspec`: el intervalo y lo que falta, dos `timespec`.
fn poner_its(p: *mut [i64; 4], intervalo: u64, falta: u64) {
    let ts = |n: u64| [(n / 1_000_000_000) as i64, (n % 1_000_000_000) as i64];
    let (a, b) = (ts(intervalo), ts(falta));
    // SAFETY: un `struct itimerspec` del programa (comprobado no nulo).
    unsafe { p.write_unaligned([a[0], a[1], b[0], b[1]]) };
}

fn falta(vence: u64) -> u64 {
    if vence == 0 { 0 } else { vence.saturating_sub(dashos::ahora_ns()).max(1) }
}

pub fn timerfd_settime(fd: usize, banderas: usize, nuevo: *const [i64; 4], viejo: *mut [i64; 4]) -> usize {
    if nuevo.is_null() {
        return error(EFAULT);
    }
    // SAFETY: un `struct itimerspec` del programa.
    let n = unsafe { nuevo.read_unaligned() };
    let (intervalo, valor) = match (ns_de([n[0], n[1]]), ns_de([n[2], n[3]])) {
        (Ok(i), Ok(v)) => (i, v),
        _ => return error(EINVAL),
    };
    let r = crate::ficheros::con_objeto(fd, |o| {
        let Objeto::Temporizador { real, vence, intervalo: iv, .. } = o else { return Err(EINVAL) };
        if !viejo.is_null() {
            poner_its(viejo, *iv, falta(*vence));
        }
        let ahora = dashos::ahora_ns();
        *iv = intervalo;
        *vence = if valor == 0 {
            0
        } else if banderas & TFD_TIMER_ABSTIME != 0 {
            // En hora real, se pasa al reloj de `ahora_ns` con la diferencia de ahora.
            if *real { ahora + valor.saturating_sub(crate::hora_real()) } else { valor }.max(1)
        } else {
            ahora + valor
        };
        Ok(0)
    });
    match r {
        None => error(EBADF),
        Some(Err(x)) => error(x),
        Some(Ok(v)) => v,
    }
}

pub fn timerfd_gettime(fd: usize, actual: *mut [i64; 4]) -> usize {
    if actual.is_null() {
        return error(EFAULT);
    }
    let r = crate::ficheros::con_objeto(fd, |o| {
        let Objeto::Temporizador { vence, intervalo, .. } = o else { return Err(EINVAL) };
        poner_its(actual, *intervalo, falta(*vence));
        Ok(0)
    });
    match r {
        None => error(EBADF),
        Some(Err(x)) => error(x),
        Some(Ok(v)) => v,
    }
}

pub fn eventfd2(valor: usize, banderas: usize) -> usize {
    if banderas & !(EFD_SEMAPHORE | O_NONBLOCK | 0o2000000) != 0 {
        return error(EINVAL);
    }
    nuevo(Objeto::Evento { cuenta: valor as u32 as u64, semaforo: banderas & EFD_SEMAPHORE != 0, no_bloquea: banderas & O_NONBLOCK != 0 })
}
