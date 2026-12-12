//! El arranque de un programa de C (docs/POSIX_LOOP.md). El kernel de DashOS no deja en la pila `argc`, `argv`, el
//! entorno ni el vector auxiliar (docs/referencia/kernel.md, "Formato del ELF"); relibc los espera como en Linux. El
//! `_start` de `posix/crt0` llama aquí con la pila y, en x86-64, la frecuencia del TSC que da el kernel en `rdi`. Aquí
//! se monta una pila de Linux en memoria propia y se sigue en `relibc_start_v1`.
//!
//! P1c: si quien lo lanza le da el canal de arranque ("arranque", como a las órdenes del Shell nativo,
//! `docs/bitacoras/shell-nativa.md`), de ahí salen el cajón actual, el nombre con que lo llamaron y los argumentos; y,
//! si es un Shell, la puerta por la que van la entrada y la salida (`consola.rs`). Los argumentos llegan crudos, como a
//! una orden del Amiga, y se parten aquí: por espacios, con comillas dobles y `*"`, `*n` y `**` dentro (los escapes de
//! AmigaDOS).
//!
//! Todo con memoria fija: el montón de relibc aún no está.
//!
//! El vector auxiliar lleva lo que relibc necesita para el TLS de un ejecutable estático: dónde están las cabeceras de
//! programa (`AT_PHDR`, sacado de la cabecera ELF del propio programa, que el enlazador deja en el primer segmento),
//! cuánto mide cada una y cuántas hay. Y `AT_PAGESZ` y `AT_RANDOM`.

use core::ffi::{c_char, c_int};
use shell::protocolo as p;

const AT_NULL: usize = 0;
const AT_PHDR: usize = 3;
const AT_PHENT: usize = 4;
const AT_PHNUM: usize = 5;
const AT_PAGESZ: usize = 6;
const AT_RANDOM: usize = 25;

/// Sin nombre de quien lo lanza.
const ARGV0: &[u8] = b"programa";
const ENTORNO: [&[u8]; 4] = [b"HOME=/Home", b"PATH=/C", b"TERM=dumb", b"LANG=C.UTF-8"];
const WAYLAND: [&[u8]; 2] = [b"XDG_RUNTIME_DIR=/T", b"WAYLAND_DISPLAY=wayland-0"];
const MAX_ARGS: usize = 128;
const MAX_TEXTO: usize = p::MAX_ARRANQUE + 512;

unsafe extern "C" {
    static __ehdr_start: u8;
    fn main(argc: isize, argv: *mut *mut c_char, envp: *mut *mut c_char) -> c_int;
    fn relibc_start_v1(
        sp: *const usize,
        main: unsafe extern "C" fn(isize, *mut *mut c_char, *mut *mut c_char) -> c_int,
    ) -> !;
}

/// Lo que dijo quien lo lanzó por el canal de arranque.
pub(crate) struct Lanzado {
    /// El canal de arranque (0 si no hay): por él contesta el Shell.
    pub canal: u32,
    /// La puerta del Shell (0 si no hay).
    pub puerta: u32,
    pub marcas: u32,
    pub columnas: u16,
    pub filas: u16,
    /// El cajón actual, como lo dice el Shell (`Work:proyectos`).
    actual: [u8; p::MAX_ARRANQUE],
    largo_actual: usize,
}

impl Lanzado {
    pub fn actual(&self) -> &[u8] {
        &self.actual[..self.largo_actual]
    }
}

static mut LANZADO: Lanzado =
    Lanzado { canal: 0, puerta: 0, marcas: 0, columnas: 0, filas: 0, actual: [0; p::MAX_ARRANQUE], largo_actual: 0 };

/// Lo que dijo quien lo lanzó. Solo se escribe en el arranque, antes de `main`.
pub(crate) fn lanzado() -> &'static Lanzado {
    // SAFETY: después del arranque, `LANZADO` solo se lee.
    unsafe { &*(&raw const LANZADO) }
}

static mut PILA: [usize; MAX_ARGS + 32] = [0; MAX_ARGS + 32];
static mut TEXTO: [u8; MAX_TEXTO] = [0; MAX_TEXTO];
static mut AZAR: [u8; 16] = [0; 16];

fn u32_en(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

/// Lee `ARRANQUE` y los `DATOS` del canal de arranque, si lo hay: deja la puerta y lo demás en `LANZADO` y el nombre
/// y los argumentos (pegados) en `datos`. Devuelve cuánto miden el nombre y los argumentos.
fn leer_arranque(l: &mut Lanzado, datos: &mut [u8; p::MAX_ARRANQUE]) -> Option<(usize, usize)> {
    let canal = dashos::llaves::Tabla::leer().buscar(p::NOMBRE_ARRANQUE)?;
    l.canal = canal;
    let mut b = [0u8; 256];
    let mut ll = [0u32; 8];
    let (n, k, _) = dashos::canal_leer_plazo(canal, &mut b, &mut ll, 200_000);
    let k = k.min(8);
    if n < p::LARGO_ARRANQUE as i64 || u32_en(&b, 0) != p::ARRANQUE {
        ll[..k].iter().for_each(|&x| {
            dashos::cerrar(x);
        });
        return None;
    }
    let (marcas, la, lg, ln) = (u32_en(&b, 4), u32_en(&b, 8) as usize, u32_en(&b, 12) as usize, u32_en(&b, 20) as usize);
    l.marcas = marcas;
    l.columnas = u16::from_le_bytes([b[16], b[17]]);
    l.filas = u16::from_le_bytes([b[18], b[19]]);
    let servido = marcas & p::SERVIDO != 0 && k >= 1;
    if servido {
        l.puerta = ll[0];
    }
    ll[..k].iter().skip(servido as usize).for_each(|&x| {
        dashos::cerrar(x);
    });
    let total = la + ln + lg;
    if total > p::MAX_ARRANQUE {
        return None;
    }
    let mut hecho = 0;
    while hecho < total {
        let (n, k, _) = dashos::canal_leer_plazo(canal, &mut b, &mut ll, 200_000);
        ll[..k.min(8)].iter().for_each(|&x| {
            dashos::cerrar(x);
        });
        if n < 5 || u32_en(&b, 0) != p::DATOS {
            return None;
        }
        let trozo = (n as usize - 4).min(total - hecho);
        datos[hecho..hecho + trozo].copy_from_slice(&b[4..4 + trozo]);
        hecho += trozo;
    }
    l.actual[..la].copy_from_slice(&datos[..la]);
    l.largo_actual = la;
    datos.copy_within(la..total, 0);
    Some((ln, lg))
}

/// Parte los argumentos crudos como AmigaDOS: por espacios; entre comillas dobles, con `*"` (comilla), `*n` (salto de
/// línea), `*e` (escape) y `**` (asterisco). Escribe cada uno, con su cero, en `texto` desde `*usado`, y apunta su
/// principio en `args`. Devuelve cuántos.
fn partir(crudo: &[u8], texto: &mut [u8], usado: &mut usize, args: &mut [usize]) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < crudo.len() && n < args.len() {
        while i < crudo.len() && matches!(crudo[i], b' ' | b'\t' | b'\n' | b'\r') {
            i += 1;
        }
        if i == crudo.len() {
            break;
        }
        let inicio = *usado;
        let mut poner = |c: u8| {
            if *usado < texto.len() - 1 {
                texto[*usado] = c;
                *usado += 1;
            }
        };
        if crudo[i] == b'"' {
            i += 1;
            while i < crudo.len() && crudo[i] != b'"' {
                if crudo[i] == b'*' && i + 1 < crudo.len() {
                    i += 1;
                    poner(match crudo[i] {
                        b'n' | b'N' => b'\n',
                        b'e' | b'E' => 0x1b,
                        c => c,
                    });
                } else {
                    poner(crudo[i]);
                }
                i += 1;
            }
            i += 1;
        } else {
            while i < crudo.len() && !matches!(crudo[i], b' ' | b'\t' | b'\n' | b'\r') {
                poner(crudo[i]);
                i += 1;
            }
        }
        if *usado < texto.len() {
            texto[*usado] = 0;
            *usado += 1;
        }
        args[n] = texto.as_ptr() as usize + inicio;
        n += 1;
    }
    n
}

/// Copia `s` y su cero a `texto` desde `*usado`; devuelve dónde quedó.
fn copiar(s: &[u8], texto: &mut [u8], usado: &mut usize) -> usize {
    let cabe = s.len().min(texto.len().saturating_sub(*usado + 1));
    let d = texto.as_ptr() as usize + *usado;
    texto[*usado..*usado + cabe].copy_from_slice(&s[..cabe]);
    texto[*usado + cabe] = 0;
    *usado += cabe + 1;
    d
}

/// Un número en decimal (para `COLUMNS=` y `LINES=`).
fn decimal(mut x: u32, b: &mut [u8; 10]) -> &[u8] {
    let mut i = b.len();
    loop {
        i -= 1;
        b[i] = b'0' + (x % 10) as u8;
        x /= 10;
        if x == 0 {
            return &b[i..];
        }
    }
}

/// Lo llama `_start` (`posix/crt0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __dashos_posix_arranque(_sp: usize, frecuencia: u64) -> ! {
    #[cfg(target_arch = "x86_64")]
    dashos::FRECUENCIA.store(frecuencia, core::sync::atomic::Ordering::Relaxed);
    let _ = frecuencia;

    // SAFETY: la cabecera ELF del programa está proyectada (el enlazador la pone en el primer segmento): e_phoff en
    // el byte 32 (8 bytes), e_phentsize en el 54 y e_phnum en el 56 (2 bytes cada uno).
    let (phdr, phent, phnum) = unsafe {
        let e = &raw const __ehdr_start;
        let phoff = (e.add(32) as *const u64).read_unaligned() as usize;
        let phent = (e.add(54) as *const u16).read_unaligned() as usize;
        let phnum = (e.add(56) as *const u16).read_unaligned() as usize;
        (e as usize + phoff, phent, phnum)
    };

    // SAFETY: un solo hilo todavía; `LANZADO`, `PILA`, `TEXTO` y `AZAR` solo se escriben aquí.
    unsafe {
        let lanzado = &mut *(&raw mut LANZADO);
        let texto = &mut *(&raw mut TEXTO);
        let mut datos = [0u8; p::MAX_ARRANQUE];
        let largos = leer_arranque(lanzado, &mut datos);

        let mut usado = 0;
        let mut args = [0usize; MAX_ARGS];
        let nombre = match largos {
            Some((ln, _)) if ln > 0 => &datos[..ln],
            _ => ARGV0,
        };
        args[0] = copiar(nombre, texto, &mut usado);
        let mut argc = 1;
        if let Some((ln, lg)) = largos {
            argc += partir(&datos[ln..ln + lg], texto, &mut usado, &mut args[1..]);
        }

        let mut entorno = [0usize; 10];
        let mut ne = 0;
        for e in ENTORNO {
            entorno[ne] = copiar(e, texto, &mut usado);
            ne += 1;
        }
        // R5 (docs/RUST_STD_LOOP.md): con el compositor a mano (la llave "ventanas"), dónde está para libwayland. El
        // socket no existe: `connect` a ese camino lo hace la capa (`unix.rs`).
        if crate::unix::llave_ventanas().is_some() {
            for e in WAYLAND {
                entorno[ne] = copiar(e, texto, &mut usado);
                ne += 1;
            }
        }
        let mut cifras = [0u8; 10];
        let mut linea = [0u8; 32];
        for (clave, x) in [(&b"COLUMNS="[..], lanzado.columnas), (&b"LINES="[..], lanzado.filas)] {
            if x > 0 {
                let d = decimal(x as u32, &mut cifras);
                linea[..clave.len()].copy_from_slice(clave);
                linea[clave.len()..clave.len() + d.len()].copy_from_slice(d);
                entorno[ne] = copiar(&linea[..clave.len() + d.len()], texto, &mut usado);
                ne += 1;
            }
        }

        let azar = &mut *(&raw mut AZAR);
        let _ = dashos::azar(azar);
        let pila = &mut *(&raw mut PILA);
        let mut i = 0;
        let mut poner = |x: usize| {
            pila[i] = x;
            i += 1;
        };
        poner(argc);
        args[..argc].iter().for_each(|&a| poner(a));
        poner(0);
        entorno[..ne].iter().for_each(|&e| poner(e));
        poner(0);
        for (k, x) in [(AT_PHDR, phdr), (AT_PHENT, phent), (AT_PHNUM, phnum), (AT_PAGESZ, 4096), (AT_RANDOM, azar.as_ptr() as usize), (AT_NULL, 0)] {
            poner(k);
            poner(x);
        }
        relibc_start_v1((&raw const PILA).cast(), main)
    }
}
