//! S8 (rama `paq`): lo de Paq en `sesiones`, aparte para tocar poco `sesiones.rs`.
//!
//! - **Las tandas de paquetes.** Las acciones de Paq de una tanda confirmada (`tanda::es_de_paq`: instalar, actualizar,
//!   volver, quitar, limpiar) las hace el servicio `paq`, todas juntas en una generación: se le mandan las líneas
//!   enseñadas, tal cual, por la copia sin marca de su canal que da `inicio` (`CANAL`). Contesta luego por el canal de
//!   `sesiones`, con `MARCA_PAQ`, y entonces sigue la tanda (como con el comprobador).
//! - **Las asignaciones de los paquetes** de todos (`Packages:Paq/Asignaciones`, que escribe Paq): se leen al arrancar
//!   y tras cada tanda de paquetes, y van en la tabla de nombres de cada proceso, encima de las de la sesión. Solo las
//!   que llevan a `Packages:` y no tapan una del sistema: un paquete no puede cambiar `LIBS:` ni `SYS:` de nadie.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use dashos::asignaciones::{self as asig, Cambio, Tabla};
use dashos::tanda;

/// La copia sin marca del canal del servicio `paq` (0 hasta que llega de `inicio`).
pub static CANAL: AtomicU32 = AtomicU32::new(0);
/// Si lo que se espera (en el hueco del comprobador) es al servicio `paq`.
pub static ESPERANDO: AtomicBool = AtomicBool::new(false);
/// Lo que se espera al servicio `paq` (bajar, comprobar y desempaquetar): más que al comprobador. Paq-sistema: hasta 15
/// minutos, lo que puede tardar en preparar una imagen de `SYS:` entera por una red lenta.
pub const PLAZO_US: u64 = 900_000_000;
/// Dónde está el fichero de las asignaciones, desde la raíz del disco (la raíz 0 de `sesiones`).
pub const CAMINO: &[u8] = b"Packages/Paq/Asignaciones";
pub const MAX: usize = 1024;
const VA_PAQ: usize = 0x68_0000_0000;
/// La orden al servicio (`ordenes::paq::APLICAR`).
const APLICAR: u32 = 1;

struct Texto(UnsafeCell<([u8; MAX], usize)>);
// SAFETY: solo lo toca el hilo principal de `sesiones`, por `poner` y `cargar`, sin dejar salir referencias.
unsafe impl Sync for Texto {}
static ASIGNACIONES: Texto = Texto(UnsafeCell::new(([0; MAX], 0)));

/// S49: dónde están las de lo de cada persona, desde la raíz de su volumen (`Home:Packages/Paq/Asignaciones`), y a qué
/// pueden llevar.
pub const CAJON_HOME: &[u8] = b"Packages/Paq";
pub const FICHERO: &[u8] = b"Asignaciones";
const DESTINO_HOME: &[u8] = b"Home:Packages/";
/// S49: las de cada persona con sesión abierta (usuario, texto, largo), leídas al entrar y quitadas al salir.
struct DePersonas(UnsafeCell<[(u32, [u8; MAX], usize); 8]>);
// SAFETY: como `Texto`: solo el hilo principal de `sesiones`, por `cargar_de`, `quitar_de` y `poner_de`.
unsafe impl Sync for DePersonas {}
static DE_PERSONAS: DePersonas = DePersonas(UnsafeCell::new([(0, [0; MAX], 0); 8]));

/// Si `l` vale como asignación de un paquete de todos: `NOMBRE=Packages:camino`, una capa, sin tapar un volumen ni una
/// asignación de la sesión.
pub fn linea_valida(l: &[u8]) -> bool {
    valida_con(l, b"Packages:")
}

/// S49: lo mismo para lo de cada persona: tiene que llevar a su `Home:Packages/`. Solo le toca a ella, pero tampoco
/// tapa `LIBS:`, `SYS:` ni nada de la sesión (S6b: eso no lo cambia un paquete).
pub fn linea_valida_home(l: &[u8]) -> bool {
    valida_con(l, DESTINO_HOME) && l.len() > l.iter().position(|&c| c == b'=').unwrap_or(0) + 1 + DESTINO_HOME.len()
}

fn valida_con(l: &[u8], prefijo: &[u8]) -> bool {
    let Some(i) = l.iter().position(|&c| c == b'=') else { return false };
    let (nombre, destino) = (&l[..i], &l[i + 1..]);
    let de_sesion = asig::DE_SESION.iter().any(|d| d.split(|&c| c == b'=').next().is_some_and(|n| asig::mismo(n, nombre)));
    asig::nombre_valido(nombre)
        && !de_sesion
        && !asig::VOLUMENES.iter().any(|v| asig::mismo(v, nombre))
        && !asig::mismo(nombre, asig::PROGDIR)
        && destino.starts_with(prefijo)
        && !destino.contains(&b',')
        && !destino.split(|&c| c == b'/').any(|t| t == b"..")
        && destino.len() <= asig::MAX_CAMINO
}

/// Se queda con las líneas que valen de `texto` (las demás no cuentan; las que empiezan por `#` son comentarios).
/// Devuelve (las que valen, las que no).
pub fn cargar(texto: &[u8]) -> (usize, usize) {
    // SAFETY: ver `Texto`.
    let (b, largo) = unsafe { &mut *ASIGNACIONES.0.get() };
    llenar(b, largo, texto, linea_valida)
}

/// S49: se queda con las líneas que valen de lo de la persona `uid` (las de su `Home:Packages`). Sin sitio (ocho
/// sesiones con algo), ninguna.
pub fn cargar_de(uid: u32, texto: &[u8]) -> (usize, usize) {
    // SAFETY: ver `DePersonas`.
    let todas = unsafe { &mut *DE_PERSONAS.0.get() };
    let i = todas.iter().position(|x| x.0 == uid).or_else(|| todas.iter().position(|x| x.0 == 0));
    let Some(i) = i else { return (0, texto.split(|&c| c == b'\n').filter(|l| !l.is_empty() && !l.starts_with(b"#")).count()) };
    let (u, b, largo) = &mut todas[i];
    *u = uid;
    llenar(b, largo, texto, linea_valida_home)
}

/// S49: al salir la persona, lo suyo fuera.
pub fn quitar_de(uid: u32) {
    // SAFETY: ver `DePersonas`.
    for x in unsafe { &mut *DE_PERSONAS.0.get() }.iter_mut().filter(|x| x.0 == uid) {
        x.0 = 0;
        x.2 = 0;
    }
}

/// S49: pone en `t`, encima de las de todos, las de lo de la persona `uid`.
pub fn poner_de(t: &mut Tabla, uid: u32) {
    // SAFETY: ver `DePersonas`.
    for (_, b, largo) in unsafe { &*DE_PERSONAS.0.get() }.iter().filter(|x| x.0 == uid && uid != 0) {
        for l in b[..*largo].split(|&c| c == b'\n').filter(|l| !l.is_empty()) {
            let _ = t.asignar(Cambio::Poner, l);
        }
    }
}

fn llenar(b: &mut [u8; MAX], largo: &mut usize, texto: &[u8], vale: fn(&[u8]) -> bool) -> (usize, usize) {
    *largo = 0;
    let (mut bien, mut mal) = (0, 0);
    for l in texto.split(|&c| c == b'\n') {
        let l = l.strip_suffix(b"\r").unwrap_or(l);
        if l.is_empty() || l.starts_with(b"#") {
            continue;
        }
        if *largo + l.len() + 1 > MAX {
            mal += 1;
            continue;
        }
        // S53, paso 6b: un destino con el nombre de antes (`Paquetes:`, `Home:Paquetes/`, hasta que Paq las vuelve a
        // escribir) se lee con el de ahora.
        let linea = &mut b[*largo..*largo + l.len()];
        linea.copy_from_slice(l);
        dashos::cajones_ingles::asignacion_al_dia(linea);
        if !vale(linea) {
            mal += 1;
            continue;
        }
        b[*largo + l.len()] = b'\n';
        *largo += l.len() + 1;
        bien += 1;
    }
    (bien, mal)
}

/// Pone en `t` las asignaciones de los paquetes de todos (las que caben).
pub fn poner(t: &mut Tabla) {
    // SAFETY: ver `Texto`.
    let (b, largo) = unsafe { &*ASIGNACIONES.0.get() };
    for l in b[..*largo].split(|&c| c == b'\n').filter(|l| !l.is_empty()) {
        let _ = t.asignar(Cambio::Poner, l);
    }
}

/// Manda al servicio `paq` las acciones de Paq seguidas de `acciones` desde la `desde`, de `programa` (usuario `uid`).
/// Contesta por `vuelta` (la copia marcada del canal de `sesiones`). Devuelve cuántas manda, o `None` si no se pudo.
pub fn pedir(acciones: &[tanda::Accion], desde: usize, programa: &[u8; 16], uid: u32, vuelta: u32) -> Option<usize> {
    let canal = CANAL.load(Ordering::Relaxed);
    if canal == 0 {
        return None;
    }
    let mut texto = [0u8; tanda::MAX_TEXTO];
    let mut largo = 0;
    let mut cuantas = 0;
    for a in acciones[desde..].iter().take_while(|a| tanda::es_de_paq(a.nombre())) {
        let (n, p) = (a.nombre().as_bytes(), a.paq());
        if largo + n.len() + 1 + p.len() + 1 > texto.len() {
            return None;
        }
        texto[largo..largo + n.len()].copy_from_slice(n);
        texto[largo + n.len()] = b' ';
        texto[largo + n.len() + 1..largo + n.len() + 1 + p.len()].copy_from_slice(p);
        largo += n.len() + 1 + p.len();
        texto[largo] = b'\n';
        largo += 1;
        cuantas += 1;
    }
    if cuantas == 0 {
        return None;
    }
    let mem = dashos::memoria_crear(largo);
    if (mem as i32) <= 0 {
        return None;
    }
    if dashos::memoria_proyectar(mem, VA_PAQ, true) != 0 {
        dashos::cerrar(mem);
        return None;
    }
    // SAFETY: recién proyectada aquí con `largo` bytes; se quita en seguida.
    unsafe { core::slice::from_raw_parts_mut(VA_PAQ as *mut u8, largo) }.copy_from_slice(&texto[..largo]);
    dashos::memoria_quitar(VA_PAQ);
    let mut m = [0u8; 32];
    m[0..4].copy_from_slice(&APLICAR.to_le_bytes());
    m[4..8].copy_from_slice(&(largo as u32).to_le_bytes());
    m[8..12].copy_from_slice(&uid.to_le_bytes());
    m[12..28].copy_from_slice(programa);
    if dashos::canal_escribir(canal, &m, &[vuelta, mem]) != 0 {
        dashos::cerrar(mem);
        return None;
    }
    ESPERANDO.store(true, Ordering::Relaxed);
    Some(cuantas)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lineas() {
        assert!(linea_valida(b"SALUDO=Packages:Saludo"));
        assert!(linea_valida(b"MUI=Packages:MUI/Libs"));
        for mala in [&b"LIBS=Packages:Malo"[..], b"SYS=Packages:x", b"PROGDIR=Packages:x", b"X=SYS:Libs", b"X=Packages:a,SYS:C", b"=Packages:x", b"X"] {
            assert!(!linea_valida(mala), "{:?}", core::str::from_utf8(mala));
        }
        assert!(linea_valida_home(b"MIO=Home:Packages/Mio"));
        assert!(linea_valida_home(b"MIO=Home:Packages/Mio/Libs"));
        for mala in [&b"MIO=Packages:Mio"[..], b"MIO=Home:Packages/", b"MIO=Home:Packages/../Privado", b"MIO=Home:Privado", b"LIBS=Home:Packages/Mio", b"HOME=Home:Packages/x"] {
            assert!(!linea_valida_home(mala), "{:?}", core::str::from_utf8(mala));
        }
    }
}
