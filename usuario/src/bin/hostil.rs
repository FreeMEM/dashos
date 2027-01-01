//! Un cliente hostil de los servicios (R1, B6 de `docs/REVISION_ARQUITECTURA.md`). Ataca al servicio de archivos, al
//! de sonido y al compositor con lo que cualquier programa puede mandar, y después comprueba que cada uno sigue
//! contestando a una petición normal, con un plazo. Llaves, marcadas por `inicio`, en el orden en que se nombra cada
//! canal por primera vez en `PROGRAMAS` (no en el de la lista de este programa): 1 "ventanas", 2 "archivos", 3
//! "sonido".
//!
//! Ataques:
//! - un mensaje vacío (E1: el compositor leía el primer byte del mensaje anterior);
//! - cientos de mensajes con 8 llaves que el servicio no usa (E2: si no las cierra, se le llena la tabla de llaves y
//!   gira para siempre sin poder leer).
//!
//! Saca una línea por servicio: "sigue: sí" o "sigue: no".
//!
//! Y los permisos del servicio de archivos (R6): es el usuario 1001, encerrado en el cajón `Pruebas` de un disco que es todo
//! del 1000. No llega a lo de fuera de `Pruebas`, no entra en `Pruebas/Privado` (0700), no escribe, crea, borra ni protege lo
//! ajeno, y no administra volúmenes.

#![no_std]
#![no_main]

extern crate alloc;

use dashos::println;
use dashos::protocolo::archivos::*;

#[path = "../monitor.rs"]
#[allow(dead_code)]
mod monitor;
use wayland::canal::{TROZO_ADIOS, TROZO_CONECTAR, TROZO_DATOS};
use wayland::tablas::{wl_callback, wl_display};
use wayland::{Escritor, leer_cabecera};

dashos::programa!(principal);
dashos::monton!();

// Las llaves van en el orden en que se nombra cada canal por primera vez en el arranque: ventanas, archivos,
// sesiones (que va tras archivos, U3) y sonido.
const VENTANAS: u32 = 1;
/// El canal "disco" del NVMe (A13): no tiene tramo, no se le abre. Va el segundo: las llaves de los canales siguen el
/// orden en que se nombran por primera vez en el paquete, y el disco se nombra antes que archivos.
const DISCO: u32 = 2;
const ARCHIVOS: u32 = 3;
const SESIONES: u32 = 4;
/// El canal del centro de control (S10c): se nombra tras "sesiones" y antes que "sonido".
const CENTRO: u32 = 5;
const SONIDO: u32 = 6;
const SELECTOR: u32 = 7;
const E_LIMITE: i64 = -8;
/// Mensajes con 8 llaves por ataque: más que la tabla de llaves de un proceso (1.024).
const ATAQUES: usize = 160;
const PLAZO_US: u64 = 3_000_000;
const VA_SONIDO: usize = 0x40_0000_0000;

fn dormir_ms(ms: u64) {
    dashos::dormir_us(ms * 1000);
}

/// Escribe con reintentos si la cola está llena. Devuelve si se pudo.
fn escribir(canal: u32, datos: &[u8], llaves: &[u32]) -> bool {
    for _ in 0..200 {
        match dashos::canal_escribir(canal, datos, llaves) {
            0 => return true,
            -4 => return false, // cerrado: el servicio murió
            _ => dormir_ms(1),
        }
    }
    false
}

/// `n` copias de una llave de memoria, para mandarlas de relleno.
fn relleno(memoria: u32, n: usize) -> alloc::vec::Vec<u32> {
    (0..n).map(|_| dashos::llave_duplicar(memoria, dashos::LEER | dashos::TRANSFERIR, 0) as u32).collect()
}

/// Manda `ATAQUES` mensajes con `cuerpo` y 8 llaves cada uno. Para si el servicio deja de leer (cola llena mucho
/// rato); las llaves que no salen se cierran.
fn inundar(canal: u32, memoria: u32, cuerpo: &[u8]) {
    for _ in 0..ATAQUES {
        let ll = relleno(memoria, 8);
        if !escribir(canal, cuerpo, &ll) {
            ll.iter().for_each(|&l| { dashos::cerrar(l); });
            return;
        }
    }
}

/// Lee de `lectura` hasta `PLAZO_US`, con un temporizador sobre `copia` (una copia del extremo de escritura). Devuelve
/// los bytes del primer mensaje que no sea del temporizador, o `None` si vence el plazo o se cierra el canal.
fn leer_con_plazo(lectura: u32, copia: u32, buf: &mut [u8]) -> Option<usize> {
    let desde = dashos::ahora_us();
    let r = leer_con_plazo_sin_aviso(lectura, copia, buf);
    if r.is_none() {
        println!("  [hostil] sin respuesta tras {} ms", (dashos::ahora_us() - desde) / 1000);
    }
    r
}

fn leer_con_plazo_sin_aviso(lectura: u32, copia: u32, buf: &mut [u8]) -> Option<usize> {
    let t = dashos::temporizador_crear(copia, PLAZO_US, 0);
    let mut ll = [0u32; 8];
    let r = loop {
        let (n, k) = dashos::canal_leer(lectura, buf, &mut ll);
        ll[..k].iter().for_each(|&l| { dashos::cerrar(l); });
        if n < 0 {
            break None;
        }
        // El aviso del temporizador: 8 bytes. Ninguna respuesta de estos servicios mide 8.
        if n == 8 {
            break None;
        }
        break Some(n as usize);
    };
    if t > 0 {
        dashos::cerrar(t as u32);
    }
    r
}

/// Un canal de respuesta: (lectura, extremo para el servicio, copia de escritura para el temporizador).
fn canal_respuesta() -> (u32, u32, u32) {
    let (lectura, suyo) = dashos::canal_crear();
    let copia = dashos::llave_duplicar(suyo, dashos::ESCRIBIR, 0) as u32;
    (lectura, suyo, copia)
}

fn peticion_archivos(orden: u32, nombre: &str) -> alloc::vec::Vec<u8> {
    peticion_con(orden, 0, 0, 0, nombre)
}

fn peticion_con(orden: u32, asa: u32, a: u64, b: u64, nombre: &str) -> alloc::vec::Vec<u8> {
    let mut p = alloc::vec![0u8; 32 + nombre.len()];
    p[0..4].copy_from_slice(&orden.to_le_bytes());
    p[4..8].copy_from_slice(&asa.to_le_bytes());
    p[8..16].copy_from_slice(&a.to_le_bytes());
    p[16..24].copy_from_slice(&b.to_le_bytes());
    p[24..28].copy_from_slice(&(nombre.len() as u32).to_le_bytes());
    p[32..].copy_from_slice(nombre.as_bytes());
    p
}

/// Una orden al servicio de archivos: (estado, asa), o `None` si no contesta a tiempo.
fn pedir(lectura: u32, copia: u32, orden: u32, asa: u32, a: u64, b: u64, nombre: &str) -> Option<(i32, u32)> {
    let mut r = [0u8; 64];
    if !escribir(ARCHIVOS, &peticion_con(orden, asa, a, b, nombre), &[]) || leer_con_plazo(lectura, copia, &mut r) != Some(32) {
        return None;
    }
    Some((i32::from_le_bytes(r[0..4].try_into().unwrap()), u32::from_le_bytes(r[4..8].try_into().unwrap())))
}


/// U5: el selector le cede la lectura de `Pruebas/Privado/nota.txt` (su raíz es `Pruebas`: para él, `Privado/nota.txt`). Con esa
/// asa lee, pero no escribe ni la cede; y el fichero sigue sin abrirse por su nombre. Devuelve lo que falló, o "bien".
fn cedida(lectura: u32, copia: u32) -> &'static str {
    let p = |orden, asa, a, b, nombre| pedir(lectura, copia, orden, asa, a, b, nombre);
    let (sel_l, suyo) = dashos::canal_crear();
    let mut r = [0u8; 4];
    // Elige el usuario en la ventana del selector: se espera hasta 65 s (el selector cancela al minuto).
    let asa = if escribir(SELECTOR, b"abrir", &[suyo]) && dashos::canal_leer_plazo(sel_l, &mut r, &mut [], 65_000_000).0 == 4 {
        u32::from_le_bytes(r)
    } else {
        0
    };
    dashos::cerrar(sel_l);
    if asa == 0 {
        return "el selector no le dio nada";
    }
    if p(LEER, asa, 0, 18, "").map(|r| r.0) != Some(BIEN) {
        return "no lee lo que le cedieron";
    }
    if p(ESCRIBIR, asa, 0, 4, "").map(|r| r.0) != Some(PROTEGIDO) {
        return "escribe en lo que le cedieron para leer";
    }
    if p(dashos::protocolo::archivos::CEDER, asa, 1, 4, "").map(|r| r.0) != Some(PROTEGIDO) {
        return "cede sin el derecho de repartir";
    }
    if p(BUSCAR, 0, 0, 0, "Privado/nota.txt").map(|r| r.0) != Some(PROTEGIDO) {
        return "abre el fichero por su nombre";
    }
    // (S10c probaba aquí que no abre la apariencia que el centro guarda para Ana: desde S44, parte 2, va en su volumen
    // cifrado, fuera de la raíz del hostil.)
    p(CERRAR, asa, 0, 0, "");
    // S6b, capa 2: el selector le cede `Pruebas` como raíz 2, solo para leer. Por ella lista, pero no crea ni la cierra; un
    // hueco de raíz vacío no lleva a nada; no puede darse raíces él (sin el derecho de repartir); y el hueco no se
    // pisa con una segunda cesión.
    let pedir_raiz = || {
        let (sel_l, suyo) = dashos::canal_crear();
        let mut r = [0u8; 4];
        let hueco = if escribir(SELECTOR, b"raiz", &[suyo]) && dashos::canal_leer_plazo(sel_l, &mut r, &mut [], 3_000_000).0 == 4 {
            u32::from_le_bytes(r)
        } else {
            u32::MAX
        };
        dashos::cerrar(sel_l);
        hueco
    };
    if pedir_raiz() != 2 {
        return "el selector no le dio la raíz 2";
    }
    if p(LISTAR, 2, 0, 0, "").map(|r| r.0) != Some(BIEN) {
        return "no lista por su raíz de leer";
    }
    if p(CREAR, 2, 1, 0, "mio.txt").map(|r| r.0) != Some(PROTEGIDO) {
        return "crea por una raíz de solo leer";
    }
    if p(CERRAR, 2, 0, 0, "").map(|r| r.0) == Some(BIEN) {
        return "cierra una raíz";
    }
    // U2: un alta con raíces solo vale sin marca (de `inicio` o `sesiones`): la suya, con el disco entero para
    // escribir en el hueco 5, no le da nada.
    let mut alta = [0u8; 40];
    alta[0..4].copy_from_slice(&ALTA.to_le_bytes());
    alta[8..16].copy_from_slice(&u64::MAX.to_le_bytes());
    alta[32..36].copy_from_slice(&[5, 6, 0, 0]);
    escribir(ARCHIVOS, &alta[..36], &[]);
    let _ = leer_con_plazo(lectura, copia, &mut [0u8; 32]);
    if p(LISTAR, 5, 0, 0, "").map(|r| r.0) != Some(ASA_MALA) {
        return "se da raíces con un alta suya";
    }
    if p(BUSCAR, 7, 0, 0, "grande.txt").map(|r| r.0) != Some(ASA_MALA) {
        return "usa un hueco de raíz vacío";
    }
    if p(CEDER, 0, YO, 4 | 3 << 8, "").map(|r| r.0) != Some(PROTEGIDO) {
        return "se da una raíz sin el derecho de repartir";
    }
    if pedir_raiz() != 0 {
        return "una segunda raíz pisa la primera";
    }
    // U5: una carpeta para guardar, que elige el usuario (en la prueba, Pruebas/Privado): llega como raíz 3, para leer y
    // escribir. En una raíz siguen valiendo los permisos del fichero, y Privado es 0700 de Ana: el hostil (otro usuario)
    // no ve ni crea nada dentro; tampoco sube por encima (".." no es un nombre).
    let (sel_l, suyo) = dashos::canal_crear();
    let mut r = [0u8; 4];
    let hueco = if escribir(SELECTOR, b"carpeta", &[suyo]) && dashos::canal_leer_plazo(sel_l, &mut r, &mut [], 65_000_000).0 == 4 {
        u32::from_le_bytes(r)
    } else {
        u32::MAX
    };
    dashos::cerrar(sel_l);
    if hueco != 3 {
        return "el selector no le dio la carpeta como raíz 3";
    }
    if p(BUSCAR, 3, 0, 0, "nota.txt").map(|r| r.0) != Some(PROTEGIDO) || p(LISTAR, 3, 0, 0, "").map(|r| r.0) != Some(PROTEGIDO) {
        return "ve lo de una carpeta 0700 de otro usuario";
    }
    if p(CREAR, 3, 1, 0, "del_hostil.txt").map(|r| r.0) != Some(PROTEGIDO) {
        return "crea en una carpeta 0700 de otro usuario";
    }
    if p(BUSCAR, 3, 0, 0, "../grande.txt").map(|r| r.0) == Some(BIEN) || p(BUSCAR, 3, 0, 0, "../Prefs/apariencia").map(|r| r.0) == Some(BIEN) {
        return "sube por encima de la carpeta elegida";
    }
    "bien"
}

const VA_PRESTADO: usize = 0x41_0000_0000;

/// A7: pide prestado `asa` desde `desde`; (estado, llaves recibidas).
fn prestar(lectura: u32, asa: u32, desde: u64) -> (i32, alloc::vec::Vec<u32>) {
    let mut b = [0u8; 32];
    let mut ll = [0u32; 8];
    if !escribir(ARCHIVOS, &peticion_con(PRESTAR, asa, desde, 0, ""), &[]) {
        return (i32::MIN, alloc::vec::Vec::new());
    }
    let (n, k, _) = dashos::canal_leer_plazo(lectura, &mut b, &mut ll, PLAZO_US);
    if n != 32 {
        return (i32::MIN, ll[..k].to_vec());
    }
    (i32::from_le_bytes(b[0..4].try_into().unwrap()), ll[..k].to_vec())
}

/// A7, lo que no debe poder con las páginas prestadas: escribir en ellas, quedarse con más de `MAX_PRESTADOS`,
/// seguir usándolas tras cerrar la asa, o pedirlas de un cajón, de un fichero pequeño o de una asa cerrada. Devuelve lo que falló, o "bien".
fn prestamos(lectura: u32, copia: u32) -> &'static str {
    let p = |orden, asa, a, b, nombre| pedir(lectura, copia, orden, asa, a, b, nombre);
    if prestar(lectura, 0, 0).0 != ES_CAJON {
        return "presta un cajón";
    }
    // grande.txt (313.890 bytes) es pequeño para prestar: con LEER.
    let Some((0, pequeno)) = p(BUSCAR, 0, 0, 0, "grande.txt") else { return "no abre grande.txt" };
    let (estado, nada) = prestar(lectura, pequeno, 0);
    p(CERRAR, pequeno, 0, 0, "");
    if estado != SIN_SITIO || !nada.is_empty() {
        return "presta un fichero pequeño";
    }
    // datos.bin mide 614.400 bytes, el byte i es (7i + 3) % 251: dos trozos.
    const TAM: usize = 614_400;
    let Some((0, grande)) = p(BUSCAR, 0, 0, 0, "datos.bin") else { return "no abre datos.bin" };
    let (estado, primeras) = prestar(lectura, grande, 0);
    if estado != BIEN || primeras.len() != 2 {
        return "no presta datos.bin";
    }
    if dashos::memoria_proyectar(primeras[0], VA_PRESTADO, true) == 0 {
        return "escribe en lo prestado";
    }
    if dashos::memoria_proyectar(primeras[0], VA_PRESTADO, false) != 0 {
        return "no proyecta lo prestado";
    }
    // Una orden de administrar que el servicio rechaza (este programa no tiene el derecho) no toca lo prestado: antes
    // vaciaba la caché de páginas y retiraba lo prestado a todos, y la lectura de abajo moría a medias.
    if p(COMPROBAR, 0, 0, 0, "").map(|r| r.0) != Some(PROTEGIDO) {
        return "comprueba el disco sin el derecho";
    }
    // Se lee lo que es (y lo de después del final, en el último trozo, son ceros).
    let trozo = unsafe { core::slice::from_raw_parts(VA_PRESTADO as *const u8, TROZO_PRESTADO) };
    let bien = trozo.iter().enumerate().all(|(i, &b)| b as usize == (i * 7 + 3) % 251);
    dashos::memoria_quitar(VA_PRESTADO);
    if !bien {
        return "lo prestado no es el fichero";
    }
    if dashos::memoria_proyectar(primeras[1], VA_PRESTADO, false) != 0 {
        return "no proyecta el último trozo";
    }
    let cola = unsafe { core::slice::from_raw_parts((VA_PRESTADO + TAM - TROZO_PRESTADO) as *const u8, 2 * TROZO_PRESTADO - TAM) };
    let ceros = cola.iter().all(|&b| b == 0);
    dashos::memoria_quitar(VA_PRESTADO);
    if !ceros {
        return "tras el final del fichero hay algo";
    }
    // Pide y pide sin soltar: el servicio no le deja más de `MAX_PRESTADOS`; las primeras dejan de valer.
    let mut todas = primeras.clone();
    for _ in 0..6 {
        let (e, mas) = prestar(lectura, grande, 0);
        if e != BIEN {
            return "deja de prestar a quien pide de más";
        }
        todas.extend(mas);
    }
    if dashos::memoria_proyectar(primeras[0], VA_PRESTADO, false) == 0 {
        return "se queda con más de MAX_PRESTADOS";
    }
    let ultima = *todas.last().unwrap();
    if dashos::memoria_proyectar(ultima, VA_PRESTADO, false) != 0 {
        return "la última prestada no vale";
    }
    dashos::memoria_quitar(VA_PRESTADO);
    // Cerrada la asa, nada de lo prestado vale; y con la asa cerrada no se presta.
    p(CERRAR, grande, 0, 0, "");
    if dashos::memoria_proyectar(ultima, VA_PRESTADO, false) == 0 {
        return "lo prestado vale tras cerrar";
    }
    for l in todas {
        dashos::cerrar(l);
    }
    if prestar(lectura, grande, 0).0 != ASA_MALA {
        return "presta con una asa cerrada";
    }
    "bien"
}

/// Los permisos del servicio de archivos (R6). Devuelve lo que falló, o "bien".
fn permisos(lectura: u32, copia: u32) -> &'static str {
    let p = |orden, asa, a, b, nombre| pedir(lectura, copia, orden, asa, a, b, nombre);
    // Lo de fuera de su raíz no existe para él.
    if p(BUSCAR, 0, 0, 0, "LEEME.txt").map(|r| r.0) != Some(NO_EXISTE) {
        return "sale de su raíz";
    }
    if p(BUSCAR, 0, 0, 0, "Privado/nota.txt").map(|r| r.0) != Some(PROTEGIDO) || p(28, 0, 0, 64, "Privado/nota.txt").map(|r| r.0) != Some(PROTEGIDO) {
        return "entra en lo privado";
    }
    let Some((0, privado)) = p(BUSCAR, 0, 0, 0, "Privado") else { return "no ve el cajón privado" };
    let listar = p(LISTAR, privado, 0, 0, "").map(|r| r.0);
    p(CERRAR, privado, 0, 0, "");
    if listar != Some(PROTEGIDO) {
        return "lista lo privado";
    }
    let Some((0, grande)) = p(BUSCAR, 0, 0, 0, "grande.txt") else { return "no lee lo de todos" };
    let escribir = p(ESCRIBIR, grande, 0, 1, "").map(|r| r.0);
    let proteger = p(PROTEGER, grande, 0, 0o777, "").map(|r| r.0);
    p(CERRAR, grande, 0, 0, "");
    if escribir != Some(PROTEGIDO) {
        return "escribe lo ajeno";
    }
    if proteger != Some(PROTEGIDO) {
        return "cambia los permisos de lo ajeno";
    }
    if p(CREAR, 0, 1, 0, "mio.txt").map(|r| r.0) != Some(PROTEGIDO) {
        return "crea en un cajón ajeno";
    }
    if p(BORRAR, 0, 0, 0, "grande.txt").map(|r| r.0) != Some(PROTEGIDO) {
        return "borra lo ajeno";
    }
    if p(VOLUMENES, 0, 0, 0, "").map(|r| r.0) != Some(PROTEGIDO) || p(VOLUMEN, 0, 0, 0, "Ana").map(|r| r.0) != Some(PROTEGIDO) {
        return "administra volúmenes";
    }
    // A15: sujetar el disco dejaría sin reusar lo que se borra hasta llenarlo.
    if p(SUJETAR, 0, 0, 0, "").map(|r| r.0) != Some(PROTEGIDO) || p(SOLTAR, 0, 0, 0, "").map(|r| r.0) != Some(PROTEGIDO) {
        return "sujeta el disco";
    }
    "bien"
}

/// Archivos: sesión, ataques y, después, buscar `grande.txt` (en su raíz, `Pruebas`) tiene que contestar bien.
fn archivos(memoria: u32) -> bool {
    let (lectura, suyo, copia) = canal_respuesta();
    let mut b = [0u8; 64];
    // Pide una ventana enorme (A4): se queda en 1 MB.
    if !escribir(ARCHIVOS, &peticion_con(0, 0, u64::MAX, 0, ""), &[suyo]) {
        println!("  [hostil] archivos: no se puede pedir la sesión");
        return false;
    }
    let r = leer_con_plazo(lectura, copia, &mut b);
    if r != Some(32) {
        println!("  [hostil] archivos: sin sesión ({:?})", r);
        return false;
    }
    let ventana = u64::from_le_bytes(b[8..16].try_into().unwrap());
    if ventana != 1 << 20 {
        println!("  [hostil] archivos: pidió una ventana enorme y le dieron {} bytes", ventana);
        return false;
    }
    escribir(ARCHIVOS, &[], &[]);
    // Una orden que no existe, con 8 llaves.
    inundar(ARCHIVOS, memoria, &peticion_archivos(999, ""));
    // Las respuestas a los ataques: se tiran.
    loop {
        let t = dashos::temporizador_crear(copia, 200_000, 0);
        let mut ll = [0u32; 8];
        let (n, k) = dashos::canal_leer(lectura, &mut b, &mut ll);
        ll[..k].iter().for_each(|&l| { dashos::cerrar(l); });
        dashos::cerrar(t as u32);
        if n == 8 || n < 0 {
            break;
        }
    }
    // Archivos suelta a un cliente que no lee sus respuestas (la cola llena): es lo previsto. Se abre sesión otra vez,
    // por otro canal, y se le pide algo normal.
    let (lectura, suyo, copia) = canal_respuesta();
    let r = if escribir(ARCHIVOS, &peticion_archivos(0, ""), &[suyo]) { leer_con_plazo(lectura, copia, &mut b) } else { None };
    if r != Some(32) {
        println!("  [hostil] archivos: sin sesión tras los ataques ({:?})", r);
        return false;
    }
    let r = if escribir(ARCHIVOS, &peticion_archivos(BUSCAR, "grande.txt"), &[]) { leer_con_plazo(lectura, copia, &mut b) } else { None };
    let vivo = r == Some(32) && i32::from_le_bytes(b[0..4].try_into().unwrap()) == 0;
    if !vivo {
        println!("  [hostil] archivos: buscar grande.txt da {:?}, estado {}", r, i32::from_le_bytes(b[0..4].try_into().unwrap()));
    }
    if vivo {
        let asa = u32::from_le_bytes(b[4..8].try_into().unwrap());
        pedir(lectura, copia, CERRAR, asa, 0, 0, "");
        println!("  [hostil] archivos, permisos: {}", permisos(lectura, copia));
        println!("  [hostil] A7 préstamos: {}", prestamos(lectura, copia));
        println!("  [hostil] selector: {}", cedida(lectura, copia));
        println!("  [hostil] asignaciones: {}", nombres_hostiles(lectura, copia));
    }
    vivo
}

/// El servicio de archivos para `dashos::asignaciones`, por las órdenes de siempre del hostil.
struct PorNombres {
    lectura: u32,
    copia: u32,
}

impl dashos::asignaciones::Fs for PorNombres {
    fn pedir(&mut self, orden: u32, asa: u32, x: u64, y: u64, nombre: &[u8]) -> dashos::asignaciones::Resp {
        let e = core::str::from_utf8(nombre).ok().and_then(|n| pedir(self.lectura, self.copia, orden, asa, x, y, n));
        match e {
            Some((e, asa)) => dashos::asignaciones::Resp { e, asa, ..Default::default() },
            None => dashos::asignaciones::Resp { e: i32::MIN, ..Default::default() },
        }
    }

    fn ventana(&self) -> &[u8] {
        &[]
    }
}

/// Paso 2 de las asignaciones: el hostil (Carla, lanzado por `inicio` con su cajón como única raíz) pide su tabla: trae
/// las asignaciones de la sesión pero ningún volumen (no tiene sus raíces), y por ellas no llega a nada. Con una tabla
/// escrita a mano que dice que `SYS:` es una raíz que no tiene, tampoco. Y `ASIGNAR` no tapa volúmenes, no pone raíces,
/// no admite caminos que suben ni bucles, ni lo mal formado; `sesiones` sigue contestando. Devuelve lo que falló, o
/// "bien".
fn nombres_hostiles(lectura: u32, copia: u32) -> &'static str {
    use dashos::asignaciones::{self as asig, Cambio, Tabla};
    let Some(t) = asig::pedir_tabla(SESIONES) else { return "sin tabla de nombres" };
    if t.volumenes().count() != 0 || t.buscar(b"LIBS").is_none() || t.buscar(b"PROGDIR").is_some() {
        return "su tabla no es la de un programa sin raíces";
    }
    let mut fs = PorNombres { lectura, copia };
    for c in [&b"LIBS:x"[..], b"C:Commands", b"ENVARC:", b"Programs:hola", b"T:"] {
        if asig::abrir(&mut fs, &t, c).is_ok() {
            return "llega a algo por un nombre de su tabla";
        }
    }
    let falsa = Tabla::desde(b"*SYS=@9\n*Home=@15\nLIBS=Home:Libs,SYS:Libs\n").unwrap();
    if asig::abrir(&mut fs, &falsa, b"SYS:").is_ok() || asig::abrir(&mut fs, &falsa, b"LIBS:").is_ok() || asig::crear(&mut fs, &falsa, b"Home:x", FICHERO).is_ok() {
        return "llega a algo con una tabla falsa";
    }
    let largo = {
        let mut l = alloc::vec![b'N'; asig::MAX_NOMBRE + 1];
        l.extend_from_slice(b"=SYS:");
        l
    };
    let casos: [(Cambio, &[u8], i32); 13] = [
        (Cambio::Poner, b"SYS=C:", PROTEGIDO),
        (Cambio::Poner, b"home=LIBS:", PROTEGIDO),
        (Cambio::Quitar, b"Work", PROTEGIDO),
        (Cambio::Poner, b"PROGDIR=SYS:", PROTEGIDO),
        (Cambio::Poner, b"X=@1", MAL_FORMADO),
        (Cambio::Anadir, b"LIBS=@2/Libs", MAL_FORMADO),
        (Cambio::Poner, b"X=Home:../DeCarla", MAL_FORMADO),
        (Cambio::Poner, b"X=Home:/a", MAL_FORMADO),
        (Cambio::Poner, b"X:Y=SYS:", MAL_FORMADO),
        (Cambio::Poner, &largo, MAL_FORMADO),
        (Cambio::Poner, b"Uno=Dos:", 0),
        (Cambio::Poner, b"Dos=Uno:", asig::BUCLE),
        (Cambio::Anadir, b"Uno=Uno:x", asig::BUCLE),
    ];
    for (cambio, texto, quiere) in casos {
        let e = asig::asignar_en_sesiones(SESIONES, cambio, texto);
        if e != quiere {
            println!("  [hostil] asignar \"{}\" da {} (tenía que dar {})", core::str::from_utf8(texto).unwrap_or("?"), e, quiere);
            return "ASIGNAR deja algo que no debe";
        }
    }
    // A mano: un cambio que no existe y un largo que no cabe en el mensaje.
    for (cambio, largo) in [(99u32, 3u32), (0, u32::MAX), (0, 300)] {
        let mut p = [0u8; 20];
        p[0..4].copy_from_slice(&dashos::protocolo::sesiones::ASIGNAR.to_le_bytes());
        p[4..8].copy_from_slice(&cambio.to_le_bytes());
        p[8..12].copy_from_slice(&largo.to_le_bytes());
        p[12..17].copy_from_slice(b"X=C:a");
        let (l, suyo) = dashos::canal_crear();
        let mut r = [0u8; 4];
        let n = if escribir(SESIONES, &p, &[suyo]) { dashos::canal_leer_plazo(l, &mut r, &mut [], 2_000_000).0 } else { -1 };
        dashos::cerrar(l);
        if n != 4 || i32::from_le_bytes(r) != MAL_FORMADO {
            return "ASIGNAR a mano con basura no da mal formado";
        }
    }
    match asig::pedir_tabla(SESIONES) {
        Some(t) if t.buscar(b"Uno").is_some() && t.buscar(b"Dos").is_none() && t.buscar(b"X").is_none() && t.volumenes().count() == 0 => "bien",
        Some(_) => "su tabla quedó con lo que no debía",
        None => "sesiones ya no contesta la tabla",
    }
}

/// Sonido: ataques y, después, abrir un flujo tiene que dar el aviso de "pide muestras".
fn sonido(memoria: u32) -> bool {
    escribir(SONIDO, &[], &[]);
    // C2: el volumen general a 0 (solo lo pone el panel rápido). Si colara, la prueba del sonido lo vería en silencio.
    let general: [u32; 2] = [13, 0.0f32.to_bits()];
    let bytes: alloc::vec::Vec<u8> = general.iter().flat_map(|w| w.to_le_bytes()).collect();
    escribir(SONIDO, &bytes, &[]);
    // VOLUMEN sin flujo abierto, con 8 llaves.
    let volumen: [u32; 3] = [11, 0, 0];
    let bytes: alloc::vec::Vec<u8> = volumen.iter().flat_map(|w| w.to_le_bytes()).collect();
    inundar(SONIDO, memoria, &bytes);
    let tam = 4096;
    let m = dashos::memoria_crear(64 + tam);
    if (m as i32) <= 0 || dashos::memoria_proyectar(m, VA_SONIDO, true) != 0 {
        println!("  [hostil] sonido: sin memoria para el anillo");
        return false;
    }
    let cab = VA_SONIDO as *mut u32;
    unsafe {
        cab.write_volatile(0);
        cab.add(1).write_volatile(0);
        cab.add(2).write_volatile(tam as u32);
    }
    let (lectura, suyo, copia) = canal_respuesta();
    let abrir: [u32; 4] = [10, 0, 1, 48_000];
    let bytes: alloc::vec::Vec<u8> = abrir.iter().flat_map(|w| w.to_le_bytes()).collect();
    let anillo = dashos::llave_duplicar(m, dashos::LEER | dashos::ESCRIBIR | dashos::TRANSFERIR, 0) as u32;
    if !escribir(SONIDO, &bytes, &[anillo, suyo]) {
        println!("  [hostil] sonido: no se puede pedir el flujo");
        return false;
    }
    let mut b = [0u8; 16];
    let r = leer_con_plazo(lectura, copia, &mut b);
    let vivo = r == Some(4);
    if !vivo {
        println!("  [hostil] sonido: el flujo no pide muestras ({:?})", r);
    }
    escribir(SONIDO, &12u32.to_le_bytes(), &[]);
    vivo && sonido_pro(memoria, m)
}

/// Rama sonido-pro: lo que solo puede el mezclador (el volumen, el silencio y la salida de otro, los efectos con valores
/// absurdos, ver el estado, mandar órdenes a otro programa, sonidos del sistema), lo que suena con basura, y mil flujos.
/// Después, abrir un flujo más tiene que seguir funcionando: el servicio sigue.
fn sonido_pro(memoria: u32, anillo: u32) -> bool {
    let palabras = |w: &[u32]| -> alloc::vec::Vec<u8> { w.iter().flat_map(|x| x.to_le_bytes()).collect() };
    // El volumen de otro (los nodos 1 a 3: los primeros de alguien), su silencio, su salida, la salida del sistema.
    for id in 1..4u32 {
        escribir(SONIDO, &palabras(&[21, id, 0, 0]), &[]);
    }
    escribir(SONIDO, &palabras(&[22, 1, 1]), &[]);
    escribir(SONIDO, &palabras(&[23, 1, 2]), &[]);
    escribir(SONIDO, &palabras(&[24, 1]), &[]);
    // Efectos con valores absurdos y un período que no existe.
    escribir(SONIDO, &palabras(&[25, 0x100, i32::MAX as u32]), &[]);
    escribir(SONIDO, &palabras(&[26, u32::MAX]), &[]);
    // Ver el estado (con una memoria), mandar a otro programa, un sonido del sistema, abrir la ventana del mezclador.
    let estado = dashos::llave_duplicar(memoria, dashos::LEER | dashos::ESCRIBIR | dashos::TRANSFERIR, 0) as u32;
    let (lectura, suyo, copia) = canal_respuesta();
    escribir(SONIDO, &palabras(&[20]), &[estado, suyo]);
    escribir(SONIDO, &palabras(&[31, 1, 1]), &[]);
    escribir(SONIDO, &palabras(&[40, 1]), &[]);
    escribir(SONIDO, &palabras(&[27]), &[]);
    // Lo que suena, con largos que no caben y con texto que no es UTF-8.
    escribir(SONIDO, &palabras(&[30, 1, 7, 0, 0, u32::MAX, 5]), &[]);
    let mut malo = palabras(&[30, 9, 0xff, 0, 0, 4, 0]);
    malo.extend_from_slice(&[0xff, 0xfe, 0xc0, 0x80]);
    escribir(SONIDO, &malo, &[]);
    // Mil flujos (el mismo anillo, proyectado una vez por cada uno que se acepte): el servicio para en su tope.
    let abrir = palabras(&[10, 0, 1, 48_000]);
    let mut pedidos = 0;
    let (avisos, extremo) = dashos::canal_crear();
    for _ in 0..1000 {
        let m = dashos::llave_duplicar(anillo, dashos::LEER | dashos::ESCRIBIR | dashos::TRANSFERIR, 0);
        let c = dashos::llave_duplicar(extremo, dashos::ESCRIBIR | dashos::TRANSFERIR, 0);
        if m <= 0 || c <= 0 || !escribir(SONIDO, &abrir, &[m as u32, c as u32]) {
            break;
        }
        pedidos += 1;
    }
    for i in 0..8u32 {
        escribir(SONIDO, &palabras(&[12, i]), &[]);
    }
    dashos::cerrar(lectura);
    dashos::cerrar(copia);
    dashos::cerrar(avisos);
    dashos::cerrar(extremo);
    // Sigue: el volumen general a lo de siempre (que no le toca) tiene que seguir llegando sin cortar nada; y que
    // `hostil` pueda volver a abrir uno (sus flujos se cerraron).
    let sigue = escribir(SONIDO, &palabras(&[13, 1.0f32.to_bits()]), &[]);
    println!("  [hostil] sonido: {} flujos pedidos, el servicio sigue: {}", pedidos, si(sigue));
    sigue
}

/// Conecta con el compositor; devuelve (lectura, copia de escritura).
fn conectar() -> Option<(u32, u32)> {
    let (lectura, suyo, copia) = canal_respuesta();
    escribir(VENTANAS, &[TROZO_CONECTAR], &[suyo]).then_some((lectura, copia))
}

fn sync(id: u32) -> alloc::vec::Vec<u8> {
    let mut e = Escritor::new();
    e.empezar(1, wl_display::req::SYNC).uint(id).fin();
    let mut t = alloc::vec![TROZO_DATOS];
    t.extend_from_slice(&e.bytes);
    t
}

/// Manda un `sync` y espera su `done`.
fn compositor_contesta(lectura: u32, copia: u32, id: u32) -> bool {
    if !escribir(VENTANAS, &sync(id), &[]) {
        return false;
    }
    let mut b = [0u8; 256];
    let mut flujo = alloc::vec::Vec::new();
    while let Some(n) = leer_con_plazo(lectura, copia, &mut b) {
        if b[0] != TROZO_DATOS {
            continue;
        }
        flujo.extend_from_slice(&b[1..n]);
        while let Ok((objeto, orden, tam)) = leer_cabecera(&flujo) {
            if objeto == id && orden == wl_callback::ev::DONE {
                return true;
            }
            flujo.drain(..tam);
        }
    }
    false
}

/// Compositor: un mensaje vacío justo después de uno de datos (E1), y llaves que se acumulan en una conexión (E2).
fn compositor(memoria: u32) -> bool {
    let Some((lectura, copia)) = conectar() else { return false };
    if !compositor_contesta(lectura, copia, 50) {
        return false;
    }
    // E1: datos y, detrás, un mensaje vacío.
    escribir(VENTANAS, &sync(51), &[]);
    escribir(VENTANAS, &[], &[]);
    if !compositor_contesta(lectura, copia, 52) {
        return false;
    }
    // E2: la cabecera de un mensaje de 4.000 bytes y, después, de byte en byte, cada trozo con 8 llaves.
    let mut cabecera = alloc::vec![TROZO_DATOS];
    cabecera.extend_from_slice(&1u32.to_le_bytes());
    cabecera.extend_from_slice(&((4000u32 << 16) | 0).to_le_bytes());
    escribir(VENTANAS, &cabecera, &[]);
    inundar(VENTANAS, memoria, &[TROZO_DATOS, 0]);
    // Esta conexión ya no vale: se cierra y se abre otra.
    escribir(VENTANAS, &[TROZO_ADIOS], &[]);
    let Some((lectura, copia)) = conectar() else { return false };
    compositor_contesta(lectura, copia, 53) && tema_ajeno() && barra_ajena() && menus_ajenos()
}

/// S10, los menús de los programas (`docs/bitacoras/menus.md`): ser la barra o poner el sitio sin serlo, un menú mal
/// formado, uno de más de 16 KB y elegir sin tener objeto de barra son errores de protocolo; uno que vale y llega casi
/// a los 16 KB (en muchos trozos del canal), no. El global de los menús es el 40 de cualquier cliente.
fn menus_ajenos() -> bool {
    use wayland::menus::MAX_DATOS;
    use wayland::tablas::{dashos_menu_v1, dashos_menus_barra_v1, dashos_menus_v1, wl_compositor, wl_registry};
    const GLOBAL_MENUS: u32 = 40;
    // Manda `e` troceado (un mensaje grande no cabe en uno del canal) y un sync (70); dice si hubo error (en el objeto
    // que sea) antes del sync, y su texto.
    let probar = |e: &mut Escritor| -> Option<(bool, alloc::string::String)> {
        escribir(VENTANAS, &[TROZO_ADIOS], &[]);
        let (lectura, copia) = conectar()?;
        e.empezar(1, wl_display::req::SYNC).uint(70).fin();
        for t in wayland::canal::trocear(e).ok()? {
            if !escribir(VENTANAS, &t.bytes, &t.llaves) {
                return None;
            }
        }
        let mut b = [0u8; 256];
        let mut flujo = alloc::vec::Vec::new();
        while let Some(n) = leer_con_plazo(lectura, copia, &mut b) {
            if b[0] != TROZO_DATOS {
                continue;
            }
            flujo.extend_from_slice(&b[1..n]);
            while let Ok((o, ord, tam)) = leer_cabecera(&flujo) {
                if o == 1 && ord == wl_display::ev::ERROR {
                    let texto = flujo.get(20..tam).map(|t| alloc::string::String::from_utf8_lossy(t).trim_end_matches('\0').into()).unwrap_or_default();
                    return Some((true, texto));
                }
                if o == 70 && ord == wl_callback::ev::DONE {
                    return Some((false, alloc::string::String::new()));
                }
                flujo.drain(..tam);
            }
        }
        None
    };
    let empezar = |e: &mut Escritor| {
        e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
        e.empezar(2, wl_registry::req::BIND).uint(GLOBAL_MENUS).texto(Some("dashos_menus_v1")).uint(1).uint(60).fin();
    };
    // Con una superficie suya (la 7) y su menú (61), un texto de menú.
    let con_menu = |datos: &[u8]| {
        let mut e = Escritor::new();
        empezar(&mut e);
        e.empezar(2, wl_registry::req::BIND).uint(1).texto(Some("wl_compositor")).uint(6).uint(3).fin();
        e.empezar(3, wl_compositor::req::CREATE_SURFACE).uint(7).fin();
        e.empezar(60, dashos_menus_v1::req::MENU).uint(61).uint(7).fin();
        e.empezar(61, dashos_menu_v1::req::PONER).array(datos).fin();
        e
    };
    let mut e = Escritor::new();
    empezar(&mut e);
    e.empezar(60, dashos_menus_v1::req::BARRA).uint(62).fin();
    let barra = probar(&mut e).is_some_and(|r| r.0);
    let mut e = Escritor::new();
    empezar(&mut e);
    e.empezar(60, dashos_menus_v1::req::PONER_SITIO).uint(1).fin();
    let sitio = probar(&mut e).is_some_and(|r| r.0);
    let mal = probar(&mut con_menu(b"menus 1\nE\t1\tSin menu\n")).is_some_and(|r| r.0 && r.1.contains("no vale"));
    let mut enorme = alloc::vec::Vec::from(&b"menus 1\nM\tA\n"[..]);
    while enorme.len() <= MAX_DATOS {
        enorme.extend_from_slice(b"-\n");
    }
    let grande = probar(&mut con_menu(&enorme)).is_some_and(|r| r.0 && r.1.contains("demasiado grande"));
    // Uno que vale, casi del tope: 16 menús de 30 entradas con títulos largos.
    let mut vale = alloc::string::String::from("menus 1\n");
    let mut n = 0;
    'lleno: for m in 0..16 {
        vale.push_str(&alloc::format!("M\tMenú {m}\n"));
        for _ in 0..30 {
            n += 1;
            let linea = alloc::format!("E\t{n}\tUna entrada con un título bastante largo {n}\tCtrl+Mayús+F12\n");
            if vale.len() + linea.len() > MAX_DATOS {
                break 'lleno;
            }
            vale.push_str(&linea);
        }
    }
    let lleno = probar(&mut con_menu(vale.as_bytes())).is_some_and(|r| !r.0);
    // Elegir en un menú sin ser la barra: no hay objeto de barra al que mandarlo.
    let mut e = Escritor::new();
    empezar(&mut e);
    e.empezar(62, dashos_menus_barra_v1::req::ELEGIR).uint(1).uint(1).fin();
    let elegir = probar(&mut e).is_some_and(|r| r.0);
    escribir(VENTANAS, &[TROZO_ADIOS], &[]);
    // En dos líneas: el kernel toma 256 bytes por llamada, y si otro programa escribe entre los dos trozos, la línea
    // sale partida y la prueba no la encuentra.
    println!(
        "  [hostil] compositor: menús: ser la barra sin serlo da error: {}; poner su sitio sin ser el centro, también: {}; un menú mal formado, también: {}",
        si(barra), si(sitio), si(mal)
    );
    println!(
        "  [hostil] compositor: menús: uno de más de 16 KB, también: {}; elegir sin objeto de barra, también: {}; uno que vale casi del tope, no: {} ({} bytes)",
        si(grande), si(elegir), si(lleno), vale.len()
    );
    barra && sitio && mal && grande && lleno && elegir
}

/// S10: ponerse de barra. Sin el poder de escritorio (que el compositor da por el nombre que pone `inicio`), las capas
/// no se anuncian, y enlazarlas igual es un error de protocolo; pedir el panel rápido como lo pide el botón de la barra,
/// también.
fn barra_ajena() -> bool {
    use wayland::tablas::{dashos_tema_v1, wl_registry, WL_REGISTRY};
    // Lo que llega por `lectura` hasta un sync (id 70): los globales anunciados y si hubo error en el objeto `objeto`.
    let leer = |lectura: u32, copia: u32, objeto: u32| -> (alloc::vec::Vec<alloc::string::String>, bool) {
        let mut b = [0u8; 256];
        let mut flujo = alloc::vec::Vec::new();
        let mut globales = alloc::vec::Vec::new();
        while let Some(n) = leer_con_plazo(lectura, copia, &mut b) {
            if b[0] != TROZO_DATOS {
                continue;
            }
            flujo.extend_from_slice(&b[1..n]);
            while let Ok((o, ord, tam)) = leer_cabecera(&flujo) {
                if o == 2 && ord == wl_registry::ev::GLOBAL
                    && let Ok(a) = wayland::leer_args(&WL_REGISTRY.events[0], &flujo[8..tam], &mut core::iter::empty())
                {
                    globales.push(alloc::string::String::from(a[1].texto()));
                }
                if o == 1 && ord == wl_display::ev::ERROR && flujo.get(8..12).is_some_and(|x| u32::from_le_bytes(x.try_into().unwrap()) == objeto) {
                    return (globales, true);
                }
                if o == 70 && ord == wl_callback::ev::DONE {
                    return (globales, false);
                }
                flujo.drain(..tam);
            }
        }
        (globales, false)
    };
    let mandar = |e: &Escritor| {
        let mut t = alloc::vec![TROZO_DATOS];
        t.extend_from_slice(&e.bytes);
        escribir(VENTANAS, &t, &[]);
    };
    // Los globales, y enlazar la capa con el número del último que se ve más uno y con el del tema.
    escribir(VENTANAS, &[TROZO_ADIOS], &[]);
    let Some((lectura, copia)) = conectar() else { return false };
    let mut e = Escritor::new();
    e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
    e.empezar(1, wl_display::req::SYNC).uint(70).fin();
    mandar(&e);
    let (globales, _) = leer(lectura, copia, 0);
    let sin_capas = !globales.is_empty() && !globales.iter().any(|g| g == "zwlr_layer_shell_v1" || g == "ext_session_lock_manager_v1");
    let mut e = Escritor::new();
    e.empezar(2, wl_registry::req::BIND).uint(7).texto(Some("zwlr_layer_shell_v1")).uint(4).uint(60).fin();
    e.empezar(1, wl_display::req::SYNC).uint(70).fin();
    mandar(&e);
    let (_, capa_negada) = leer(lectura, copia, 2);
    // Otra conexión: el tema, y pedir el panel rápido.
    escribir(VENTANAS, &[TROZO_ADIOS], &[]);
    let Some((lectura, copia)) = conectar() else { return false };
    let mut e = Escritor::new();
    e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
    e.empezar(2, wl_registry::req::BIND).uint(7).texto(Some("dashos_tema_v1")).uint(1).uint(60).fin();
    e.empezar(60, dashos_tema_v1::req::PANEL).fin();
    e.empezar(1, wl_display::req::SYNC).uint(70).fin();
    mandar(&e);
    let (_, panel_negado) = leer(lectura, copia, 60);
    escribir(VENTANAS, &[TROZO_ADIOS], &[]);
    println!(
        "  [hostil] compositor: sin el poder de escritorio no hay capas (ni se anuncian ni se enlazan): {}; pedir el panel rápido da error: {}",
        si(sin_capas && capa_negada),
        si(panel_negado)
    );
    // S27: cambiar de espacio de trabajo como la barra (con la versión 3 del tema, que todos ven), ni con un número raro.
    let mut espacio_negado = true;
    for n in [2u32, 0, u32::MAX] {
        let Some((lectura, copia)) = conectar() else { return false };
        let mut e = Escritor::new();
        e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
        e.empezar(2, wl_registry::req::BIND).uint(7).texto(Some("dashos_tema_v1")).uint(4).uint(60).fin();
        e.empezar(60, dashos_tema_v1::req::ESPACIO).uint(n).fin();
        e.empezar(1, wl_display::req::SYNC).uint(70).fin();
        mandar(&e);
        espacio_negado &= leer(lectura, copia, 60).1;
        escribir(VENTANAS, &[TROZO_ADIOS], &[]);
    }
    println!("  [hostil] compositor: cambiar de espacio de trabajo sin ser la barra da error: {}", si(espacio_negado));
    // S27, oleada 2: dar el estado de la red y del volumen como el panel (la barra lo enseñaría).
    let estado_negado = {
        let Some((lectura, copia)) = conectar() else { return false };
        let mut e = Escritor::new();
        e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
        e.empezar(2, wl_registry::req::BIND).uint(7).texto(Some("dashos_tema_v1")).uint(5).uint(60).fin();
        e.empezar(60, dashos_tema_v1::req::ESTADO).uint(0).uint(0).uint(1).fin();
        e.empezar(1, wl_display::req::SYNC).uint(70).fin();
        mandar(&e);
        let negado = leer(lectura, copia, 60).1;
        escribir(VENTANAS, &[TROZO_ADIOS], &[]);
        negado
    };
    println!("  [hostil] compositor: dar el estado de la red y del volumen sin ser el panel da error: {}", si(estado_negado));
    sin_capas && capa_negada && panel_negado && espacio_negado && estado_negado
}

/// S10c: el tema del sistema solo lo cambia el centro de control. El hostil se suscribe (`dashos_tema_v1`, el global
/// 7 de un cliente normal) e intenta ponerlo: el compositor contesta con un error de protocolo y le cierra la
/// conexión. Por otra conexión, el tema sigue siendo el de serie.
fn tema_ajeno() -> bool {
    use wayland::tablas::{dashos_tema_v1, wl_registry};
    // Lo que llega por `lectura` hasta encontrar (objeto, orden): sus argumentos.
    let esperar = |lectura: u32, copia: u32, objeto: u32, orden: u16| -> Option<alloc::vec::Vec<u8>> {
        let mut b = [0u8; 256];
        let mut flujo = alloc::vec::Vec::new();
        while let Some(n) = leer_con_plazo(lectura, copia, &mut b) {
            if b[0] != TROZO_DATOS {
                continue;
            }
            flujo.extend_from_slice(&b[1..n]);
            while let Ok((o, ord, tam)) = leer_cabecera(&flujo) {
                if o == objeto && ord == orden {
                    return Some(flujo[8..tam].to_vec());
                }
                flujo.drain(..tam);
            }
        }
        None
    };
    let suscribir = |e: &mut Escritor| {
        e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
        e.empezar(2, wl_registry::req::BIND).uint(7).texto(Some("dashos_tema_v1")).uint(1).uint(60).fin();
    };
    // La conexión de antes, fuera: el compositor solo atiende una por programa.
    escribir(VENTANAS, &[TROZO_ADIOS], &[]);
    let Some((lectura, copia)) = conectar() else { return false };
    let mut e = Escritor::new();
    suscribir(&mut e);
    e.empezar(60, dashos_tema_v1::req::PONER).uint(0xff00_0000).uint(1).fin();
    let mut t = alloc::vec![TROZO_DATOS];
    t.extend_from_slice(&e.bytes);
    escribir(VENTANAS, &t, &[]);
    let error = esperar(lectura, copia, 1, wl_display::ev::ERROR).is_some_and(|a| a.len() >= 8 && u32::from_le_bytes(a[0..4].try_into().unwrap()) == 60);
    // Otra conexión: el tema de ahora, que no es el del hostil.
    let Some((lectura, copia)) = conectar() else { return false };
    let mut e = Escritor::new();
    suscribir(&mut e);
    let mut t = alloc::vec![TROZO_DATOS];
    t.extend_from_slice(&e.bytes);
    escribir(VENTANAS, &t, &[]);
    let tema = esperar(lectura, copia, 60, dashos_tema_v1::ev::TEMA);
    escribir(VENTANAS, &[TROZO_ADIOS], &[]);
    // No el que intentó poner el hostil (negro y oscuro). No se exige el de serie: con el PC cargado, el centro puede
    // haber puesto ya el suyo (era una carrera de la prueba).
    let intacto = tema.as_deref().is_some_and(|a| a.len() >= 8 && !(a[0..4] == 0xff00_0000u32.to_le_bytes() && a[4..8] == 1u32.to_le_bytes()));
    println!("  [hostil] compositor: poner el tema sin ser el centro da error: {}; el tema sigue: {}", si(error), si(intacto));
    // S26: el aspecto de los programas de las cajas (versión 3), tampoco: ni "todo original" ni un texto roto.
    let mut cajas_error = true;
    for malo in ["general original", "program linux original ../../bin/sh"] {
        let Some((lectura, copia)) = conectar() else { return false };
        let mut e = Escritor::new();
        e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
        e.empezar(2, wl_registry::req::BIND).uint(7).texto(Some("dashos_tema_v1")).uint(3).uint(60).fin();
        e.empezar(60, dashos_tema_v1::req::CAJAS).texto(Some(malo)).fin();
        let mut t = alloc::vec![TROZO_DATOS];
        t.extend_from_slice(&e.bytes);
        escribir(VENTANAS, &t, &[]);
        cajas_error &= esperar(lectura, copia, 1, wl_display::ev::ERROR).is_some_and(|a| a.len() >= 8 && u32::from_le_bytes(a[0..4].try_into().unwrap()) == 60);
    }
    let Some((lectura, copia)) = conectar() else { return false };
    let mut e = Escritor::new();
    e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
    e.empezar(2, wl_registry::req::BIND).uint(7).texto(Some("dashos_tema_v1")).uint(3).uint(60).fin();
    let mut t = alloc::vec![TROZO_DATOS];
    t.extend_from_slice(&e.bytes);
    escribir(VENTANAS, &t, &[]);
    let cajas = esperar(lectura, copia, 60, dashos_tema_v1::ev::CAJAS);
    escribir(VENTANAS, &[TROZO_ADIOS], &[]);
    let texto = cajas.as_deref().and_then(|a| a.get(4..)).map(|b| alloc::string::String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
    let cajas_intacto = texto.starts_with("general dashos");
    println!("  [hostil] compositor: cambiar el aspecto de las cajas sin ser el centro da error: {}; sigue como DashOS: {}", si(cajas_error), si(cajas_intacto));
    error && intacto && cajas_error && cajas_intacto
}

fn si(b: bool) -> &'static str {
    if b { "sí" } else { "no" }
}

/// U2: por `sesiones`, la lista de procesos y matar. Al compositor (un servicio, usuario 1) no puede; a `presa`
/// (1001, el suyo), sí; a uno que no existe, tampoco. `caida-cliente`, que acabó solo, ya no está (su baja llegó con
/// el aviso de fin). Devuelve si todo fue como debe.
fn sesiones(memoria: u32) -> bool {
    // Antes, una inundación de peticiones que no existen con 8 llaves cada una (E2): tiene que seguir contestando.
    inundar(SESIONES, memoria, &[99, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let pedir = |orden: u32, objetivo: u64, buf: &mut [u8]| -> i64 {
        let (lectura, suyo) = dashos::canal_crear();
        let mut p = [0u8; 12];
        p[0..4].copy_from_slice(&orden.to_le_bytes());
        p[4..12].copy_from_slice(&objetivo.to_le_bytes());
        // Con reintentos: tras la inundación, la cola de `sesiones` puede estar llena un rato.
        let n = if escribir(SESIONES, &p, &[suyo]) {
            dashos::canal_leer_plazo(lectura, buf, &mut [], 2_000_000).0
        } else {
            -1
        };
        dashos::cerrar(lectura);
        n
    };
    // La lista, por páginas de hasta 7 fichas (un mensaje son 256 bytes).
    let mut lista = [[0u8; 32]; 64];
    let mut cuantos = 0;
    loop {
        let mut b = [0u8; 256];
        let n = pedir(dashos::protocolo::sesiones::PROCESOS, cuantos as u64, &mut b);
        if n < 8 {
            println!("  [hostil] sesiones: sin lista de procesos ({})", n);
            return false;
        }
        let van = u32::from_le_bytes(b[0..4].try_into().unwrap()) as usize;
        let total = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
        for i in 0..van.min(7) {
            if cuantos < lista.len() {
                lista[cuantos].copy_from_slice(&b[8 + 32 * i..8 + 32 * i + 32]);
                cuantos += 1;
            }
        }
        if van == 0 || cuantos >= total.min(lista.len()) {
            break;
        }
    }
    let marca_de = |nombre: &[u8]| {
        lista[..cuantos].iter().find(|f| &f[16..16 + nombre.len()] == nombre && f.get(16 + nombre.len()) == Some(&0)).map(|f| u64::from_le_bytes(f[..8].try_into().unwrap()))
    };
    let (Some(ajeno), Some(presa)) = (marca_de(b"compositor"), marca_de(b"presa")) else {
        println!("  [hostil] sesiones: en la lista no están el compositor y presa ({} procesos)", cuantos);
        return false;
    };
    let sin_baja = marca_de(b"caida-cliente").is_some();
    let mut r = [0u8; 4];
    let matar = |m: u64, r: &mut [u8; 4]| if pedir(dashos::protocolo::sesiones::MATAR, m, r) == 4 { i32::from_le_bytes(*r) } else { i32::MIN };
    let (a, c, d) = (matar(ajeno, &mut r), matar(presa, &mut r), matar(u64::MAX, &mut r));
    use dashos::protocolo::sesiones as s;
    // U3: entrar como Carla, con su contraseña buena: solo `guardian` puede pedirlo.
    let mut p = [0u8; 40];
    let (usuario, clave) = (b"Carla", b"clave de Carla");
    p[0..4].copy_from_slice(&s::ENTRAR.to_le_bytes());
    p[4..8].copy_from_slice(&(usuario.len() as u32).to_le_bytes());
    p[8..12].copy_from_slice(&(clave.len() as u32).to_le_bytes());
    p[12..17].copy_from_slice(usuario);
    p[17..31].copy_from_slice(clave);
    let (lectura, suyo) = dashos::canal_crear();
    let mut r4 = [0u8; 4];
    let entrar = if escribir(SESIONES, &p[..31], &[suyo]) && dashos::canal_leer_plazo(lectura, &mut r4, &mut [], 2_000_000).0 == 4 {
        i32::from_le_bytes(r4)
    } else {
        i32::MIN
    };
    dashos::cerrar(lectura);
    if entrar != dashos::protocolo::archivos::PROTEGIDO {
        println!("  [hostil] sesiones: entrar como Carla da {} (tenía que dar -12)", entrar);
    }
    // U4: la llave de `eco`, sin tener el permiso.
    let mut p = [0u8; 16];
    p[0..4].copy_from_slice(&s::SERVICIO.to_le_bytes());
    p[4..8].copy_from_slice(&3u32.to_le_bytes());
    p[12..15].copy_from_slice(b"eco");
    let (lectura, suyo) = dashos::canal_crear();
    let mut llave = [0u32; 1];
    let (servicio, k) = if escribir(SESIONES, &p[..15], &[suyo]) {
        // Contesta el usuario (U4): hasta 30 s.
        let (n, k, _) = dashos::canal_leer_plazo(lectura, &mut r4, &mut llave, 35_000_000);
        (if n == 4 { i32::from_le_bytes(r4) } else { i32::MIN }, k)
    } else {
        (i32::MIN, 0)
    };
    dashos::cerrar(lectura);
    if servicio != s::PROTEGIDO || k != 0 {
        println!("  [hostil] sesiones: la llave de eco sin permiso da {} con {} llaves (tenía que dar -2 y ninguna)", servicio, k);
    }
    // Y otra vez: el "no" vale mientras siga abierto, así que contesta sin volver a preguntar al usuario (que tarda más de
    // un segundo: lo que la pregunta tiene que llevar a la vista).
    let (lectura, suyo) = dashos::canal_crear();
    let otra_vez = if escribir(SESIONES, &p[..15], &[suyo]) && dashos::canal_leer_plazo(lectura, &mut r4, &mut llave, 900_000).0 == 4 {
        i32::from_le_bytes(r4)
    } else {
        i32::MIN
    };
    dashos::cerrar(lectura);
    if otra_vez != s::PROTEGIDO {
        println!("  [hostil] sesiones: pedir eco otra vez tras el no da {} (tenía que dar -2 sin preguntar)", otra_vez);
    }
    // U4: retirar a otro un permiso, sin ser `guardian`.
    let mut p = [0u8; 19];
    p[0..4].copy_from_slice(&s::RETIRAR.to_le_bytes());
    p[4..8].copy_from_slice(&4u32.to_le_bytes());
    p[8..12].copy_from_slice(&3u32.to_le_bytes());
    p[12..16].copy_from_slice(b"pide");
    p[16..19].copy_from_slice(b"eco");
    let (lectura, suyo) = dashos::canal_crear();
    let retirar = if escribir(SESIONES, &p, &[suyo]) && dashos::canal_leer_plazo(lectura, &mut r4, &mut [], 2_000_000).0 == 4 {
        i32::from_le_bytes(r4)
    } else {
        i32::MIN
    };
    dashos::cerrar(lectura);
    if retirar != s::PROTEGIDO {
        println!("  [hostil] sesiones: retirar a pide su permiso da {} (tenía que dar -2)", retirar);
    }
    // U5: una acción de administrador, dos veces: `guardian` contesta con una contraseña mala y luego con la de quien
    // no es administradora. Las dos, -2. Se espera hasta 30 s: `guardian` pregunta de una en una, y delante puede tener
    // otra que contesta el guion (la de `pide`, en x86 con la parte 2 de S44).
    let administrar = || {
        let mut p = [0u8; 21];
        p[0..4].copy_from_slice(&s::ADMINISTRAR.to_le_bytes());
        p[4..8].copy_from_slice(&9u32.to_le_bytes());
        p[12..21].copy_from_slice(b"comprobar");
        let (lectura, suyo) = dashos::canal_crear();
        let mut r = [0u8; 12];
        let e = if escribir(SESIONES, &p, &[suyo]) && dashos::canal_leer_plazo(lectura, &mut r, &mut [], 30_000_000).0 == 12 {
            i32::from_le_bytes(r[0..4].try_into().unwrap())
        } else {
            i32::MIN
        };
        dashos::cerrar(lectura);
        e
    };
    let (admin1, admin2) = (administrar(), administrar());
    if admin1 != s::PROTEGIDO || admin2 != s::PROTEGIDO {
        println!("  [hostil] sesiones: acciones de administrador {} y {} (tenían que dar -2)", admin1, admin2);
    }
    // Y matar al compositor como acción de administrador: `guardian` da la contraseña de Carla, que no lo es.
    let mut p = [0u8; 25];
    p[0..4].copy_from_slice(&s::ADMINISTRAR.to_le_bytes());
    p[4..8].copy_from_slice(&5u32.to_le_bytes());
    p[12..17].copy_from_slice(b"matar");
    p[17..25].copy_from_slice(&ajeno.to_le_bytes());
    let (lectura, suyo) = dashos::canal_crear();
    let mut r12 = [0u8; 12];
    let admin3 = if escribir(SESIONES, &p, &[suyo]) && dashos::canal_leer_plazo(lectura, &mut r12, &mut [], 5_000_000).0 == 12 {
        i32::from_le_bytes(r12[0..4].try_into().unwrap())
    } else {
        i32::MIN
    };
    dashos::cerrar(lectura);
    if admin3 != s::PROTEGIDO {
        println!("  [hostil] sesiones: matar al compositor como administrador da {} (tenía que dar -2)", admin3);
    }
    // U4: la llave de plazo, sin permiso (`guardian` dice que no).
    let mut p = [0u8; 17];
    p[0..4].copy_from_slice(&s::SERVICIO.to_le_bytes());
    p[4..8].copy_from_slice(&5u32.to_le_bytes());
    p[12..17].copy_from_slice(b"plazo");
    let (lectura, suyo) = dashos::canal_crear();
    let mut llave_plazo = [0u32; 1];
    let (plazo, kp) = if escribir(SESIONES, &p, &[suyo]) {
        // Contesta el usuario (U4): hasta 30 s.
        let (n, k, _) = dashos::canal_leer_plazo(lectura, &mut r4, &mut llave_plazo, 35_000_000);
        (if n == 4 { i32::from_le_bytes(r4) } else { i32::MIN }, k)
    } else {
        (i32::MIN, 0)
    };
    dashos::cerrar(lectura);
    if plazo != s::PROTEGIDO || kp != 0 {
        println!("  [hostil] sesiones: la llave de plazo sin permiso da {} con {} llaves (tenía que dar -2 y ninguna)", plazo, kp);
    }
    // U6: leer el registro de seguridad, sin ser `guardian`.
    let mut p = [0u8; 12];
    p[0..4].copy_from_slice(&s::REGISTRO.to_le_bytes());
    let (lectura, suyo) = dashos::canal_crear();
    let mut rr = [0u8; 256];
    let registro = if escribir(SESIONES, &p, &[suyo]) { dashos::canal_leer_plazo(lectura, &mut rr, &mut [], 2_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    let registro_negado = registro == 4 && i32::from_le_bytes(rr[0..4].try_into().unwrap()) == s::PROTEGIDO;
    if !registro_negado {
        println!("  [hostil] sesiones: leer el registro de seguridad da {} bytes (tenía que negarse)", registro);
    }
    // S10c: ver lo concedido, sin ser el centro de control ni `guardian`: -2 y nada más (16 bytes).
    let mut p = [0u8; 8];
    p[0..4].copy_from_slice(&s::CONCEDIDOS.to_le_bytes());
    let (lectura, suyo) = dashos::canal_crear();
    let mut rc = [0u8; 256];
    let visto = if escribir(SESIONES, &p, &[suyo]) { dashos::canal_leer_plazo(lectura, &mut rc, &mut [], 2_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    let concedidos_negado = visto == 16 && i32::from_le_bytes(rc[0..4].try_into().unwrap()) == s::PROTEGIDO && rc[4..16].iter().all(|&b| b == 0);
    if !concedidos_negado {
        println!("  [hostil] sesiones: ver lo concedido da {} bytes (tenía que negarse)", visto);
    }
    // S27, oleada 2: quién está delante, sin ser el panel ni la barra: -2 y nada más (4 bytes).
    let (lectura, suyo) = dashos::canal_crear();
    let mut rd = [0u8; 32];
    let delante = if escribir(SESIONES, &s::DELANTE.to_le_bytes(), &[suyo]) { dashos::canal_leer_plazo(lectura, &mut rd, &mut [], 2_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    let delante_negado = delante == 4 && i32::from_le_bytes(rd[0..4].try_into().unwrap()) == s::PROTEGIDO;
    println!("  [hostil] sesiones: quién está delante, sin ser el panel ni la barra: {}", if delante_negado { "-2 y nada" } else { "MAL" });
    // S27, oleada 6: los avisos de la pantalla de bloqueo, sin ser `guardian`: -2 y nada (ni cuántos ni de quién).
    let (lectura, suyo) = dashos::canal_crear();
    let mut rb = [0u8; 128];
    let bloqueo = if escribir(SESIONES, &s::AVISOS_BLOQUEO.to_le_bytes(), &[suyo]) { dashos::canal_leer_plazo(lectura, &mut rb, &mut [], 2_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    let bloqueo_negado = bloqueo == 4 && i32::from_le_bytes(rb[0..4].try_into().unwrap()) == s::PROTEGIDO;
    println!("  [hostil] sesiones: los avisos de la pantalla de bloqueo, sin ser guardian: {}", if bloqueo_negado { "-2 y nada" } else { "MAL" });
    // aviso-cajas: escuchar el aviso de memoria baja sin ser una caja del sistema: -2, y el canal que da se cierra sin
    // usarse (no le llegará nunca el aviso, ni podrá hacer soltar a nadie). Decir que ha soltado, tampoco: -2.
    let (aviso_lee, aviso_escribe) = dashos::canal_crear();
    let (lectura, suyo) = dashos::canal_crear();
    let mut ra = [0u8; 8];
    let n = if escribir(SESIONES, &s::ESCUCHAR_MEMORIA.to_le_bytes(), &[suyo, aviso_escribe]) {
        dashos::canal_leer_plazo(lectura, &mut ra, &mut [], 2_000_000).0
    } else {
        -1
    };
    dashos::cerrar(lectura);
    let escuchar_negado = n == 4 && i32::from_le_bytes(ra[0..4].try_into().unwrap()) == s::PROTEGIDO;
    let cerrado = dashos::canal_leer_plazo(aviso_lee, &mut ra, &mut [], 1_000_000).0 == dashos::E_CERRADO;
    dashos::cerrar(aviso_lee);
    let mut p = [0u8; 12];
    p[0..4].copy_from_slice(&s::SOLTADO.to_le_bytes());
    p[4..12].copy_from_slice(&u64::MAX.to_le_bytes());
    let (lectura, suyo) = dashos::canal_crear();
    let n = if escribir(SESIONES, &p, &[suyo]) { dashos::canal_leer_plazo(lectura, &mut ra, &mut [], 2_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    let soltado_negado = n == 4 && i32::from_le_bytes(ra[0..4].try_into().unwrap()) == s::PROTEGIDO;
    println!(
        "  [hostil] sesiones: escuchar el aviso de memoria baja sin ser una caja (su canal, cerrado sin usar: {}) o decir que soltó: {}",
        if cerrado { "sí" } else { "no" },
        if escuchar_negado && soltado_negado && cerrado { "-2" } else { "MAL" }
    );
    // Apagar, reiniciar o cerrar la sesión sin ser el panel: -2 (la máquina sigue).
    let mut negado = true;
    for modo in [s::MODO_APAGAR, s::MODO_REINICIAR, s::MODO_SALIR, 7] {
        let mut p = [0u8; 8];
        p[0..4].copy_from_slice(&s::APAGAR.to_le_bytes());
        p[4..8].copy_from_slice(&modo.to_le_bytes());
        let (lectura, suyo) = dashos::canal_crear();
        let mut r = [0u8; 8];
        let n = if escribir(SESIONES, &p, &[suyo]) { dashos::canal_leer_plazo(lectura, &mut r, &mut [], 2_000_000).0 } else { -1 };
        dashos::cerrar(lectura);
        negado &= n == 4 && i32::from_le_bytes(r[0..4].try_into().unwrap()) == s::PROTEGIDO;
    }
    println!("  [hostil] sesiones: apagar, reiniciar o cerrar la sesión sin ser el panel: {}", if negado { "-2" } else { "MAL" });
    // U2: lanzar un programa del disco, sin ser `guardian`.
    let mut p = [0u8; 32];
    p[0..4].copy_from_slice(&s::LANZAR.to_le_bytes());
    p[4..8].copy_from_slice(&13u32.to_le_bytes());
    p[12..25].copy_from_slice(b"Programs/hola");
    let (lectura, suyo) = dashos::canal_crear();
    let mut r12 = [0u8; 12];
    let lanzar = if escribir(SESIONES, &p[..25], &[suyo]) && dashos::canal_leer_plazo(lectura, &mut r12, &mut [], 2_000_000).0 == 12 {
        i32::from_le_bytes(r12[0..4].try_into().unwrap())
    } else {
        i32::MIN
    };
    dashos::cerrar(lectura);
    if lanzar != s::PROTEGIDO {
        println!("  [hostil] sesiones: lanzar del disco da {} (tenía que dar -2)", lanzar);
    }
    // U2: su tabla de nombres. Es la 1001 (Carla): su `Home:` es su volumen, no el de Ana. No salió del disco: sin
    // `PROGDIR:`. Y la tabla no le abre nada: solo traduce.
    let (lectura, suyo) = dashos::canal_crear();
    let mut rn = [0u8; 256];
    let n = if escribir(SESIONES, &s::NOMBRES.to_le_bytes(), &[suyo]) { dashos::canal_leer_plazo(lectura, &mut rn, &mut [], 2_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    let t = s::Nombres::desde(&rn[..n.max(0) as usize]);
    let mut sal = [0u8; 64];
    let home = matches!(t.resolver("home:Notas/a", &mut sal), Some((None, v, x)) if v == b"Carla" && x == "Notas/a");
    let nombres = n > 0 && t.len() == 3 && home && t.resolver("Ana:x", &mut sal).is_none() && t.resolver("PROGDIR:x", &mut sal).is_none();
    if !nombres {
        println!("  [hostil] sesiones: la tabla de nombres no es la suya ({} bytes, {} nombres, Home: {})", n, t.len(), home);
    }
    let bien = a == s::PROTEGIDO && c == s::BIEN && d == s::NO_EXISTE && !sin_baja && entrar == dashos::protocolo::archivos::PROTEGIDO
        && servicio == s::PROTEGIDO && k == 0 && registro_negado && concedidos_negado && delante_negado && lanzar == s::PROTEGIDO && nombres && retirar == s::PROTEGIDO
        && admin1 == s::PROTEGIDO && admin2 == s::PROTEGIDO && admin3 == s::PROTEGIDO && plazo == s::PROTEGIDO && kp == 0;
    if bien {
        println!("  [hostil] sesiones: ve {} procesos; no mata al compositor (otro usuario), sí a presa (el suyo); los que acabaron, fuera", cuantos);
    } else {
        println!("  [hostil] sesiones: MAL (compositor {}, presa {}, inexistente {}, caida-cliente en la lista: {})", a, c, d, sin_baja);
    }
    bien
}

/// A13: con la llave del disco NVMe pero sin tramo, ni se abre ni se lee el sector 0.
fn disco() -> bool {
    let pedir = |orden: u32, primero: u64| -> i32 {
        let (lectura, suyo) = dashos::canal_crear();
        let mut p = [0u8; 24];
        p[0..4].copy_from_slice(&orden.to_le_bytes());
        p[4..8].copy_from_slice(&1u32.to_le_bytes());
        p[8..16].copy_from_slice(&primero.to_le_bytes());
        let mut r = [0u8; 24];
        let mut ll = [0u32; 1];
        let e = if escribir(DISCO, &p, &[suyo]) && dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 2_000_000).0 == 24 {
            i32::from_le_bytes(r[0..4].try_into().unwrap())
        } else {
            i32::MIN
        };
        dashos::cerrar(lectura);
        e
    };
    let (abrir, leer) = (pedir(0, 0), pedir(1, 0));
    let bien = abrir == -6 && leer != 0;
    println!("  [hostil] disco NVMe sin tramo: abrir {}, leer el sector 0 {}: {}", abrir, leer, if bien { "bien" } else { "MAL" });
    bien
}

/// A14: nadie pone la hora con la llamada de leerla (ni con otros valores), y la hora no va hacia atrás. En `virt`, la
/// del reloj de la placa: creíble. S13: con 1 la llamada pone la hora, pero pide el permiso del reloj, que solo tiene
/// `hora`: con cada llave del hostil (y con números que no son llaves) da error y la hora no salta.
fn hora() -> bool {
    let antes = dashos::hora_ns();
    let rechazos = [2u64, u64::MAX, 1 << 63].iter().all(|&q| dashos::llamada(39, [q, 1_000_000_000, 0, 0, 0]).0 as i64 == -1)
        && (0..64u64).chain([1_000_000_000, u64::MAX]).all(|l| (dashos::llamada(39, [1, l, 1_900_000_000_000_000_000, 0, 0]).0 as i64) < 0);
    let despues = dashos::hora_ns();
    let rechazos = rechazos && despues - antes.min(despues) < 60_000_000_000;
    let creible = antes == 0 || antes / 1_000_000_000 >= 1_704_067_200;
    rechazos && despues >= antes && creible && (antes == 0) == (despues == 0)
}

fn principal() -> u64 {
    // Se deja pasar a las demás pruebas del arranque: lo que sigue carga a los servicios.
    dormir_ms(2000);
    let disco_bien = disco();
    let memoria = dashos::memoria_crear(4096);
    let ses = sesiones(memoria);
    println!("  [hostil] A14 hora: {}", if hora() { "bien" } else { "mal" });
    // Apagar o reiniciar la máquina (llamada 51) con cada una de sus llaves y con números que no son llaves: todas dan
    // error (solo `sesiones` tiene el permiso). Si alguna funcionara, la prueba se cortaría aquí.
    let mut malas = 0;
    for llave in 0..64u32 {
        for reiniciar in [true, false] {
            let r = dashos::apagar(llave, reiniciar);
            if r >= 0 {
                malas += 1;
            }
        }
    }
    println!("  [hostil] apagar la máquina sin el permiso: {} de 128 funcionaron: {}", malas, if malas == 0 { "bien" } else { "MAL" });
    let a = archivos(memoria);
    println!("  [hostil] archivos sigue: {}", si(a));
    let s = sonido(memoria);
    println!("  [hostil] sonido sigue: {}", si(s));
    let c = compositor(memoria);
    println!("  [hostil] compositor sigue: {}", si(c));
    let ce = centro(memoria);
    println!("  [hostil] centro: pedidos malos rechazados sin abrir nada, y sigue contestando tras la inundación: {}", if ce { "bien" } else { "MAL" });
    let m = monton_grande();
    println!("  [hostil] montón: lo grande va aparte y vuelve al kernel al soltarlo, lo que no cabe da error y el colchón aguanta: {}", if m { "bien" } else { "MAL" });
    // Trasfondo: la prueba del monitor, la última. Al principio, sus páginas cargaban a `sesiones` justo cuando contesta
    // las preguntas de permisos de las demás pruebas, y el arranque se desacompasaba (Ajustes no llegaba a maximizarse).
    let mon = monitor_ajeno();
    println!("  [hostil] monitor: solo lo suyo con nombre, lo ajeno sumado, sin cerrar lo ajeno y sin dejarse pedir muy deprisa: {}", if mon { "bien" } else { "MAL" });
    let _ = E_LIMITE;
    if a && s && c && ses && disco_bien && ce && m && mon { 0 } else { 1 }
}

/// Trasfondo: el monitor de `sesiones` (`MONITOR`) a un programa cualquiera de una persona. Tiene que ver con nombre solo
/// lo suyo (y las cajas); el sistema y las demás personas, sumados y sin nombres; no puede cerrar una caja ni una suma;
/// pedir muy deprisa da `OCUPADO` sin tumbar nada, y una página que no existe viene vacía.
fn monitor_ajeno() -> bool {
    use dashos::protocolo::sesiones as s;
    // `plazo`: lo que se espera la respuesta. Las cien seguidas esperan poco (20 ms): si `sesiones` no contesta a las
    // que corta por ir deprisa, con 2 s cada una la prueba se alargaba hasta 200 s y lo que viene detrás se cruzaba con
    // otros pasos del guion de arranque-virt.
    let pagina_plazo = |desde: u32, plazo: u64| -> (i64, [u8; 256]) {
        let mut p = [0u8; 8];
        p[0..4].copy_from_slice(&s::MONITOR.to_le_bytes());
        p[4..8].copy_from_slice(&desde.to_le_bytes());
        let (lectura, suyo) = dashos::canal_crear();
        let mut r = [0u8; 256];
        let n = if escribir(SESIONES, &p, &[suyo]) { dashos::canal_leer_plazo(lectura, &mut r, &mut [], plazo).0 } else { -1 };
        dashos::cerrar(lectura);
        (n, r)
    };
    let pagina = |desde: u32| pagina_plazo(desde, 2_000_000);
    dormir_ms(300);
    // Todas las páginas (tras la primera, las demás se dejan pedir seguidas).
    let mut todas = alloc::vec::Vec::new();
    let mut total = usize::MAX;
    while todas.len() < total && todas.len() < 128 {
        let (n, r) = pagina(todas.len() as u32);
        let Some((t, v)) = (n > 0).then(|| monitor::leer_pagina(&r[..n as usize])).flatten() else {
            println!("  [hostil] monitor: página que no se entiende ({})", n);
            return false;
        };
        total = t;
        if v.is_empty() {
            break;
        }
        todas.extend(v);
    }
    let propios: alloc::vec::Vec<&monitor::Entrada> = todas.iter().filter(|e| e.clase == monitor::M_PROPIO).collect();
    let un_usuario = propios.iter().all(|e| e.uid == propios[0].uid && e.uid >= s::PRIMERA_PERSONA);
    let con_hostil = propios.iter().any(|e| e.nombre == "hostil");
    let sumas_mudas = todas.iter().filter(|e| matches!(e.clase, monitor::M_SISTEMA | monitor::M_OTROS)).all(|e| e.marca == 0 && e.nombre.is_empty() && e.uid == 0);
    let hay_sistema = todas.iter().any(|e| e.clase == monitor::M_SISTEMA && e.cuantos > 0);
    let sin_compositor = !todas.iter().any(|e| e.nombre == "compositor" || e.nombre == "sesiones");
    // Pedir la primera página otra vez en el acto: `OCUPADO`. Y cien seguidas: tampoco tumban nada.
    let (n, r) = pagina(0);
    let ocupado = n == 4 && i32::from_le_bytes(r[0..4].try_into().unwrap()) == s::OCUPADO;
    let cien = dashos::ahora_us();
    for _ in 0..100 {
        pagina_plazo(0, 20_000);
    }
    let cien_ms = (dashos::ahora_us() - cien) / 1000;
    println!("  [hostil] monitor: cien peticiones seguidas en {} ms", cien_ms);
    let lejos = pagina(1_000_000);
    let vacia = lejos.0 == 8 && u32::from_le_bytes(lejos.1[0..4].try_into().unwrap()) == 0;
    dormir_ms(300);
    let otra_vez = pagina(0).0 > 8;
    // Cerrar una caja (del sistema) o una suma: no.
    let matar = |m: u64| -> i32 {
        let mut p = [0u8; 12];
        p[0..4].copy_from_slice(&s::MATAR.to_le_bytes());
        p[4..12].copy_from_slice(&m.to_le_bytes());
        let (lectura, suyo) = dashos::canal_crear();
        let mut r = [0u8; 4];
        let n = if escribir(SESIONES, &p, &[suyo]) { dashos::canal_leer_plazo(lectura, &mut r, &mut [], 2_000_000).0 } else { -1 };
        dashos::cerrar(lectura);
        if n == 4 { i32::from_le_bytes(r) } else { i32::MIN }
    };
    let caja = todas.iter().find(|e| matches!(e.clase, monitor::M_CAJA_AMIGA | monitor::M_CAJA_LINUX)).map(|e| (alloc::format!("{} ({})", e.nombre, e.marca), matar(e.marca)));
    let suma = matar(0);
    let caja_bien = caja.as_ref().is_none_or(|c| c.1 == s::PROTEGIDO || c.1 == s::NO_EXISTE);
    println!(
        "  [hostil] monitor: {} entradas ({} suyas, de un usuario: {}, con hostil: {}); sumas sin nombres: {}; con el sistema sumado: {}; sin el compositor ni sesiones: {}; otra vez en el acto: {}; página lejana vacía: {}; luego sí: {}; cerrar {}: {}; cerrar una suma: {}",
        todas.len(), propios.len(), si(un_usuario), si(con_hostil), si(sumas_mudas), si(hay_sistema), si(sin_compositor),
        if ocupado { "ocupado" } else { "contesta" }, si(vacia), si(otra_vez),
        caja.as_ref().map_or("una caja", |c| c.0.as_str()), caja.as_ref().map_or(0, |c| c.1), suma
    );
    un_usuario && con_hostil && sumas_mudas && hay_sistema && sin_compositor && ocupado && vacia && otra_vez && caja_bien && suma == s::NO_EXISTE
}

/// Lo grande del montón (desde 256 KB) va en su objeto, fuera del montón, y al soltarlo se devuelve: lo reservado
/// vuelve a lo de antes. Tres a la vez, escritos y leídos enteros, y uno pequeño que sigue en el montón.
fn monton_grande() -> bool {
    let antes = dashos::monton::uso().reservado;
    let mut bloques: alloc::vec::Vec<alloc::vec::Vec<u8>> = alloc::vec::Vec::new();
    for k in 0..3u8 {
        bloques.push(alloc::vec![k ^ 0x5a; (3 << 20) + 4097 * k as usize]);
    }
    let pequeno = alloc::vec![1u8; 1000];
    let aparte = bloques.iter().all(|b| (0x78_0000_0000..0x7c_0000_0000).contains(&(b.as_ptr() as usize)));
    let enteros = bloques.iter().enumerate().all(|(k, b)| b.iter().all(|&x| x == k as u8 ^ 0x5a));
    let durante = dashos::monton::uso().reservado;
    let en_monton = !(0x78_0000_0000..0x7c_0000_0000).contains(&(pequeno.as_ptr() as usize));
    drop(bloques);
    drop(pequeno);
    let despues = dashos::monton::uso().reservado;
    // Rama `archivos-memoria`: lo que no cabe (17 MB con el grupo de 16 de este programa, y 2 GB) da error a quien lo
    // pide con `try_reserve`, cuenta como fallo y no deja el montón crecido (antes crecía a trozos de 4 MB hasta el tope
    // y se los quedaba). Y después, lo pequeño sigue cabiendo.
    let fallos = dashos::monton::uso().fallos;
    let mut v: alloc::vec::Vec<u8> = alloc::vec::Vec::new();
    let no_cabe = v.try_reserve_exact(17 << 20).is_err() && v.try_reserve_exact(2 << 30).is_err();
    let sin_crecer = dashos::monton::uso().reservado == despues;
    let contados = dashos::monton::uso().fallos >= fallos + 2;
    let sigue = alloc::vec![7u8; 100_000].iter().all(|&x| x == 7);
    let colchon = colchon();
    let bien = aparte && enteros && en_monton && durante >= antes + (9 << 20) && despues == antes && no_cabe && sin_crecer && contados && sigue && colchon;
    if !bien {
        println!("  [hostil] montón: aparte {} enteros {} pequeño en el montón {}; reservado {} → {} → {} KB; no cabe {} sin crecer {} contados {} sigue {} colchón {}", aparte, enteros, en_monton,
            antes >> 10, durante >> 10, despues >> 10, no_cabe, sin_crecer, contados, sigue, colchon);
    }
    bien
}

/// El colchón del montón (rama `archivos-memoria`): con el grupo lleno (objetos de memoria hasta que el kernel dice
/// que no), lo pequeño que no puede fallar sigue cabiendo gracias al colchón, que queda gastado (`en_apuro`); soltando
/// lo que llenaba el grupo, se repone.
fn colchon() -> bool {
    let puesto = dashos::monton::colchon(&MONTON, 512 << 10);
    let mut cajas: alloc::vec::Vec<alloc::boxed::Box<[u8; 1024]>> = alloc::vec::Vec::with_capacity(8192);
    let mut llaves = [0u32; 256];
    let mut n = 0;
    for tam in [1 << 20, 64 << 10, 4 << 10] {
        while n < llaves.len() {
            let k = dashos::memoria_crear(tam);
            if (k as i32) <= 0 {
                break;
            }
            llaves[n] = k;
            n += 1;
        }
    }
    let gastados = dashos::monton::uso().colchones;
    // Hasta 8 MB de cajas de 1 KB: en algún momento el montón tiene que crecer, y el kernel ya no da.
    while cajas.len() < cajas.capacity() && !dashos::monton::en_apuro() {
        cajas.push(alloc::boxed::Box::new([cajas.len() as u8; 1024]));
    }
    let gastado = dashos::monton::en_apuro() && dashos::monton::uso().colchones == gastados + 1;
    let enteras = cajas.iter().enumerate().all(|(i, c)| c.iter().all(|&b| b == i as u8));
    for &k in &llaves[..n] {
        dashos::cerrar(k);
    }
    drop(cajas);
    let repuesto = dashos::monton::rearmar(&MONTON) && !dashos::monton::en_apuro();
    let quitado = dashos::monton::colchon(&MONTON, 0);
    let bien = puesto && n > 0 && gastado && enteras && repuesto && quitado;
    if !bien {
        println!("  [hostil] colchón: puesto {} objetos {} gastado {} enteras {} repuesto {} quitado {}", puesto, n, gastado, enteras, repuesto, quitado);
    }
    bien
}

/// S10c: al centro de control solo se le pide abrir una categoría. Pedidos que no valen (categoría que no existe,
/// caminos, vacío, basura, la buena con algo detrás) se contestan -1 sin abrir ventana; tras una inundación con 8
/// llaves por mensaje, sigue contestando.
fn centro(memoria: u32) -> bool {
    let pedir = |p: &[u8]| -> i32 {
        let (lectura, suyo) = dashos::canal_crear();
        let mut r = [0u8; 4];
        let e = if escribir(CENTRO, p, &[suyo]) && dashos::canal_leer_plazo(lectura, &mut r, &mut [], 3_000_000).0 == 4 {
            i32::from_le_bytes(r)
        } else {
            i32::MIN
        };
        dashos::cerrar(lectura);
        e
    };
    // C2: el modo solo lo pide el panel rápido; al hostil, -1.
    let malos: [&[u8]; 7] = [b"abrir ../../Estado", b"abrir", b"", &[0xff; 200], b"abrir permisos\0x", b"abrir Permisos", b"modo oscuro"];
    let rechazos: [i32; 7] = core::array::from_fn(|k| pedir(malos[k]));
    inundar(CENTRO, memoria, b"abrir nada");
    let despues = pedir(b"cerrar todo");
    let bien = rechazos.iter().all(|&e| e == -1) && despues == -1;
    if !bien {
        println!("  [hostil] centro: rechazos {:?}, tras la inundación {}", rechazos, despues);
    }
    // C2 y S27 (oleada 3): el centro de control del panel, tampoco: ni vigilarlo (dando una puerta suya), ni guardarlo
    // (con uno que vale, roto o vacío), ni vigilar los ajustes de los avisos como la barra. A todo, -1, y por la puerta
    // que dio no le llega nada.
    let (oigo, puerta) = dashos::canal_crear();
    let vigilar = |p: &[u8], puerta: u32| -> i32 {
        let (lectura, suyo) = dashos::canal_crear();
        let mut r = [0u8; 4];
        let otra = dashos::llave_duplicar(puerta, dashos::ESCRIBIR | dashos::TRANSFERIR, 0).max(0) as u32;
        let e = if escribir(CENTRO, p, &[suyo, otra]) && dashos::canal_leer_plazo(lectura, &mut r, &mut [], 3_000_000).0 == 4 { i32::from_le_bytes(r) } else { i32::MIN };
        dashos::cerrar(lectura);
        e
    };
    let mut bueno = alloc::vec::Vec::from(&b"cc guardar "[..]);
    bueno.extend_from_slice(&[1, 8, 1, 0, 2, 2, 1, 0, 0]);
    let panel: [&[u8]; 6] = [b"panel leer", &bueno, b"cc guardar ", b"cc guardar \x01\x08\x05", b"cc vigilar", b"avisos vigilar"];
    let mut rechazos_panel: [i32; 8] = [0; 8];
    for (k, p) in panel.iter().enumerate() {
        rechazos_panel[k] = pedir(p);
    }
    rechazos_panel[6] = vigilar(b"cc vigilar", puerta);
    rechazos_panel[7] = vigilar(b"avisos vigilar", puerta);
    let mut nada = [0u8; 64];
    let llega = dashos::canal_leer_plazo(oigo, &mut nada, &mut [], 500_000).0;
    dashos::cerrar(oigo);
    dashos::cerrar(puerta);
    let panel_bien = rechazos_panel.iter().all(|&e| e == -1) && llega < 0;
    println!("  [hostil] centro: el centro de control del panel y los ajustes de los avisos sin ser el panel ni la barra: {}", if panel_bien { "-1 y nada" } else { "MAL" });
    // La barra de DMS (docs/bitacoras/dms-barra.md): suscribirse a las barras (y que el centro escriba en una memoria
    // suya) solo lo hace la barra. Al hostil, -1 y nada.
    let barras = pedir(b"barra suscribir");
    println!("  [hostil] centro: suscribirse a las barras sin ser la barra: {}", barras);
    if !panel_bien {
        println!("  [hostil] centro: a los mosaicos del panel, {:?}", rechazos_panel);
    }
    bien && panel_bien
}
