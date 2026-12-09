//! La entrada, la salida y la de errores (los descriptores 0, 1 y 2). Con un Shell al otro lado (P1c: la puerta del
//! canal de arranque, `docs/bitacoras/shell-nativa.md`), van a su ventana: escribir es `ESCRIBIR` por la puerta, leer
//! es `LEER`, y el Shell contesta por el canal de arranque. Sin Shell, la salida va al registro del sistema y la
//! entrada está vacía.
//!
//! Ctrl-C en el Shell llega como la señal `ROTO` en una respuesta: el programa acaba con el código 20 (el Shell dice
//! `***Break`). Si ya nadie lee lo que escribe (la orden siguiente de una tubería acabó), acaba con 0.
//!
//! Sin montón, como el arranque: lo que el Shell da de más al leer queda en un búfer fijo.

use crate::arranque::lanzado;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};
use shell::protocolo as p;

/// Si hay un Shell al otro lado.
pub(crate) fn con_shell() -> bool {
    lanzado().puerta != 0
}

/// Si la entrada es el teclado de una consola.
pub(crate) fn entrada_interactiva() -> bool {
    con_shell() && lanzado().marcas & p::ENTRADA_NO_INTERACTIVA == 0
}

/// Si la salida va a una consola (y no a un fichero ni a otra orden).
pub(crate) fn salida_a_consola() -> bool {
    con_shell() && lanzado().marcas & p::SALIDA_NO_CONSOLA == 0
}

struct Leido {
    cerrojo: AtomicBool,
    b: UnsafeCell<([u8; p::POR_LECTURA], usize, usize)>,
}

// SAFETY: el búfer solo se toca con el cerrojo tomado.
unsafe impl Sync for Leido {}

static LEIDO: Leido = Leido { cerrojo: AtomicBool::new(false), b: UnsafeCell::new(([0; p::POR_LECTURA], 0, 0)) };

/// P4: `rellenar` vio el final de la entrada: la próxima lectura da 0 sin preguntar otra vez.
static FIN_VISTO: AtomicBool = AtomicBool::new(false);

/// Manda `orden` y `cuerpo` por la puerta y espera la respuesta: el estado, las señales y lo que traiga en `r`.
fn pedir(orden: u32, cuerpo: &[u8], r: &mut [u8; 256]) -> Option<(i32, u32, usize)> {
    let l = lanzado();
    let mut m = [0u8; 256];
    let largo = cuerpo.len().min(252);
    m[0..4].copy_from_slice(&orden.to_le_bytes());
    m[4..4 + largo].copy_from_slice(&cuerpo[..largo]);
    // La puerta es el buzón del Shell, que comparte con su ventana: si está lleno, se espera.
    let mut mandado = false;
    for _ in 0..20_000 {
        match dashos::canal_escribir(l.puerta, &m[..4 + largo], &[]) {
            0 => {
                mandado = true;
                break;
            }
            dashos::E_LIMITE => dashos::dormir_us(1_000),
            _ => break,
        }
    }
    if !mandado {
        return None;
    }
    let mut ll = [0u32; 8];
    let (n, k, _) = dashos::canal_leer_plazo(l.canal, r, &mut ll, 0);
    ll[..k.min(8)].iter().for_each(|&x| {
        dashos::cerrar(x);
    });
    if n < 8 {
        return None;
    }
    let estado = i32::from_le_bytes([r[0], r[1], r[2], r[3]]);
    let senales = u32::from_le_bytes([r[4], r[5], r[6], r[7]]);
    Some((estado, senales, n as usize - 8))
}

fn mirar(estado: i32, senales: u32) {
    if senales & p::ROTO != 0 {
        crate::salir_con(p::RC_ROTO as usize);
    }
    if estado == p::SIN_LECTOR {
        crate::salir_con(0);
    }
}

/// Bytes al registro del sistema (la llamada 1 toma como mucho 256 por vez).
pub(crate) fn al_registro(mut datos: &[u8]) {
    while !datos.is_empty() {
        let n = dashos::llamada(1, [datos.as_ptr() as u64, datos.len() as u64, 0, 0, 0]).0 as i64;
        if n <= 0 {
            return;
        }
        datos = &datos[(n as usize).min(datos.len())..];
    }
}

/// Escribe en la salida (`errores` falso) o en la de errores.
pub(crate) fn escribir(errores: bool, datos: &[u8]) {
    if !con_shell() {
        al_registro(datos);
        return;
    }
    let destino = if errores { p::ERRORES } else { p::SALIDA };
    let mut r = [0u8; 256];
    for trozo in datos.chunks(p::POR_ESCRITURA) {
        let mut c = [0u8; 4 + p::POR_ESCRITURA];
        c[0..4].copy_from_slice(&destino.to_le_bytes());
        c[4..4 + trozo.len()].copy_from_slice(trozo);
        match pedir(p::ESCRIBIR, &c[..4 + trozo.len()], &mut r) {
            Some((e, s, _)) => mirar(e, s),
            // El Shell ya no está: lo que quede, al registro.
            None => return al_registro(trozo),
        }
    }
}

/// Si hay algo leído esperando en el búfer (o el final ya visto): leer no bloquea.
pub(crate) fn hay_leido() -> bool {
    tomar();
    // SAFETY: con el cerrojo tomado.
    let (_, desde, hasta) = unsafe { &*LEIDO.b.get() };
    let r = desde < hasta || FIN_VISTO.load(Ordering::Relaxed);
    LEIDO.cerrojo.store(false, Ordering::Release);
    r
}

fn tomar() {
    while LEIDO.cerrojo.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
        core::hint::spin_loop();
    }
}

/// P4: espera a que haya algo que leer (una línea del Shell) y lo deja en el búfer, para `poll`.
pub(crate) fn rellenar() {
    if !con_shell() || hay_leido() {
        return;
    }
    let mut b = [0u8; p::POR_LECTURA];
    let n = leer(&mut b);
    tomar();
    // SAFETY: con el cerrojo tomado.
    let (guardado, desde, hasta) = unsafe { &mut *LEIDO.b.get() };
    if n == 0 {
        FIN_VISTO.store(true, Ordering::Relaxed);
    } else {
        // Delante de lo que pudiera quedar (no queda: `leer` solo pregunta con el búfer vacío).
        let resto = *hasta - *desde;
        let total = (n + resto).min(p::POR_LECTURA);
        guardado.copy_within(*desde..*desde + (total - n), n);
        guardado[..n].copy_from_slice(&b[..n]);
        (*desde, *hasta) = (0, total);
    }
    LEIDO.cerrojo.store(false, Ordering::Release);
}

/// Lee de la entrada: cuántos bytes (0 al final).
pub(crate) fn leer(buf: &mut [u8]) -> usize {
    if !con_shell() || buf.is_empty() {
        return 0;
    }
    tomar();
    // SAFETY: con el cerrojo tomado.
    let (guardado, desde, hasta) = unsafe { &mut *LEIDO.b.get() };
    let n = if *desde < *hasta {
        let n = (*hasta - *desde).min(buf.len());
        buf[..n].copy_from_slice(&guardado[*desde..*desde + n]);
        *desde += n;
        n
    } else if FIN_VISTO.swap(false, Ordering::Relaxed) {
        0
    } else {
        let mut r = [0u8; 256];
        match pedir(p::LEER, &[], &mut r) {
            Some((e, s, largo)) => {
                if s & p::ROTO != 0 {
                    LEIDO.cerrojo.store(false, Ordering::Release);
                    crate::salir_con(p::RC_ROTO as usize);
                }
                let total = if e > 0 { (e as usize).min(largo).min(p::POR_LECTURA) } else { 0 };
                let n = total.min(buf.len());
                buf[..n].copy_from_slice(&r[8..8 + n]);
                guardado[..total - n].copy_from_slice(&r[8 + n..8 + total]);
                (*desde, *hasta) = (0, total - n);
                n
            }
            None => 0,
        }
    };
    LEIDO.cerrojo.store(false, Ordering::Release);
    n
}

/// Dice al Shell que se acaba, con ese código.
pub(crate) fn despedirse(codigo: i32) {
    if !con_shell() {
        return;
    }
    let l = lanzado();
    let mut m = [0u8; 12];
    m[0..4].copy_from_slice(&p::SALIR.to_le_bytes());
    m[4..8].copy_from_slice(&codigo.to_le_bytes());
    let _ = dashos::canal_escribir(l.puerta, &m, &[]);
}

/// `ioctl` de la consola: `TCGETS` (una `termios` de modo canónico, con eco) y `TIOCGWINSZ` (las filas y columnas que
/// dio el Shell). Solo si ese descriptor es la consola de un Shell; si no, `ENOTTY`.
pub(crate) fn ioctl(fd: usize, peticion: usize, arg: usize) -> usize {
    const TCGETS: usize = 0x5401;
    const TCSETS: usize = 0x5402;
    const TCSETSW: usize = 0x5403;
    const TCSETSF: usize = 0x5404;
    const TIOCGWINSZ: usize = 0x5413;
    const TIOCGPGRP: usize = 0x540f;
    let es_consola = match fd {
        0 => entrada_interactiva(),
        1 | 2 => salida_a_consola(),
        _ => false,
    };
    if !es_consola {
        return crate::error(crate::ENOTTY);
    }
    if arg == 0 && peticion != TCSETS {
        return crate::error(crate::EFAULT);
    }
    match peticion {
        TCGETS => {
            // struct termios de Linux: c_iflag, c_oflag, c_cflag y c_lflag (u32), c_line (u8), c_cc[19], y las
            // velocidades (relibc reserva 60 bytes). ICRNL; OPOST|ONLCR; CS8|CREAD; ICANON|ECHO|ECHOE|ISIG.
            // SAFETY: el programa da una `termios`.
            unsafe {
                let t = arg as *mut u8;
                core::ptr::write_bytes(t, 0, 60);
                for (i, v) in [0o400u32, 0o5, 0o60 | 0o200, 0o2 | 0o10 | 0o20 | 0o1].iter().enumerate() {
                    (t.add(i * 4) as *mut u32).write_unaligned(*v);
                }
            }
            0
        }
        // Cambiar el modo de la consola (el modo crudo) llega con el terminal completo del Shell.
        TCSETS | TCSETSW | TCSETSF => 0,
        TIOCGWINSZ => {
            let l = lanzado();
            let (f, c) = (if l.filas > 0 { l.filas } else { 24 }, if l.columnas > 0 { l.columnas } else { 80 });
            // SAFETY: el programa da una `winsize`: filas, columnas y dos u16 más.
            unsafe { (arg as *mut [u16; 4]).write_unaligned([f, c, 0, 0]) };
            0
        }
        TIOCGPGRP => {
            // SAFETY: un `pid_t` del programa.
            unsafe { (arg as *mut i32).write_unaligned(crate::PID as i32) };
            0
        }
        _ => crate::error(crate::EINVAL),
    }
}
