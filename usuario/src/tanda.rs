//! Una tanda de acciones de administrador (S6, S6b y S36, decisión 1 del 2026-11-16: "una tanda es una acción").
//!
//! Un programa pide a `sesiones` una lista de acciones de administrador (comprobar el disco, cerrar varios programas,
//! leer el registro de todos...). `guardian` enseña la lista entera, en llano, y pide la contraseña de un administrador
//! una vez; `sesiones` hace solo las de la lista enseñada, en orden, cada una por el servicio que la tiene a su cargo.
//! Si una falla, se para: las de después no se hacen, y quien pidió sabe cuál falló y qué pasó con las demás.
//!
//! Por qué se para y no sigue: el usuario dijo que sí a la lista entera y en ese orden. Las de después pueden contar con
//! las de antes (crear un usuario y luego ponerle grupos; instalar lo que otro paquete necesita y luego ese paquete), y
//! seguir tras un fallo haría algo que nadie vio así. Lo hecho se queda hecho (cerrar un programa no se deshace).
//!
//! La lista llega en texto, una acción por línea: el nombre de la acción y, si lo lleva, su argumento (`kill 65540`). Las palabras van en inglés, como las órdenes del Shell (S53; lo pidió el
//! usuario, 2026-12-09): `check`, `kill` y `log` son las acciones sueltas de `ADMINISTRAR`, que entre programas siguen
//! llamándose `comprobar`, `matar` y `registro` (`dashos::protocolo::sesiones::ACCIONES`, en el mismo orden).
//! Se lee entera antes de preguntar nada, y si una línea no vale (una acción que no es de administrador, un argumento
//! que falta o sobra, letras de control, una lista enorme), no se enseña ni se hace ninguna.
//!
//! Las cuentas de usuario (rama `cuentas`, S6b): `create <nombre> <uid> [nombre completo]` (uid 0, el siguiente libre),
//! `delete <nombre>` (la retira: se puede devolver unos días), `restore <nombre>`, `join <nombre> <grupo>` y
//! `leave <nombre> <grupo>`. Una cuenta nueva por tanda como mucho: `guardian` pide su contraseña en la misma ventana.
//!
//! Los paquetes de todos (S8, "un plan, una contraseña"; rama `paq`): `install`, `upgrade`, `rollback` y `remove`, con
//! las palabras de un cambio de Paq (`paq/src/cambio.rs`: nombre, versiones, repositorio, motivo), y `clean` (`all` o
//! `previous`). Aquí solo se mira su forma (palabras de letras, cifras y `. _ - + ~ : @`); lo demás lo comprueba el
//! servicio `paq`, que hace solo las líneas enseñadas, todas juntas en una generación.
//!
//! Sin `alloc` ni nada del sistema: se prueba en el PC con `rustc --edition 2024 --test usuario/src/tanda.rs` (con
//! `cuentas.rs`, `zona.rs` y `traducible.rs` al lado).

#[cfg(test)]
#[path = "cuentas.rs"]
#[allow(dead_code)]
mod cuentas;
#[cfg(not(test))]
use crate::cuentas;
#[cfg(test)]
#[path = "zona.rs"]
#[allow(dead_code)]
mod zona;
#[cfg(not(test))]
use crate::zona;
#[cfg(test)]
#[path = "traducible.rs"]
mod traducible;
#[cfg(not(test))]
use crate::traducible;
use traducible::{Limpio, Texto, Traductor};

/// Lo más que mide la lista en texto (lo que llega en la memoria del programa). Lo de más no se lee: la tanda no vale.
pub const MAX_TEXTO: usize = 4096;
/// Lo más que mide una línea de la lista.
pub const MAX_LINEA: usize = 120;
/// Cuántas acciones caben en una tanda: las que se pueden enseñar enteras en la ventana de `guardian` y las que caben,
/// con su resultado, en la respuesta (16 + 12 por acción, dentro de los 256 bytes de un mensaje).
pub const MAX_ACCIONES: usize = 16;
/// Lo que mide la respuesta a quien pidió la tanda.
pub const LARGO_RESPUESTA: usize = 16 + 12 * MAX_ACCIONES;
/// Cuántas cuentas nuevas por tanda: una (su contraseña va en la ventana de `guardian`).
pub const MAX_CREAR: usize = 1;

/// Lo que lleva cada acción detrás de su nombre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Argumento {
    Ninguno,
    /// Un número (el de un proceso).
    Numero,
    /// Una cuenta: su nombre.
    Cuenta,
    /// Una cuenta y un grupo.
    CuentaYGrupo,
    /// Una cuenta nueva: su nombre, su número (0, el siguiente libre) y, si lo lleva, su nombre completo (el resto de la
    /// línea).
    Crear,
    /// Un cambio de Paq: de una a cuatro palabras (el resto de la línea), que se guardan tal cual.
    Paquete,
    /// S48, paso 5: un paquete de la caja Linux (de `pacman`): su nombre, una palabra (`palabra_de_pacman`).
    PaqueteLinux,
    /// S56, paso 1a: una zona horaria de las que hay (`zona::ZONAS`), por su nombre de la IANA.
    Zona,
    /// Un usuario de la caja Linux (`usuario_de_linux`): el de la persona que pide `sudo` en su terminal.
    UsuarioLinux,
    /// S48: un programa de Flathub, por su identificador (`id_de_flathub`).
    AppFlathub,
}

/// Lo más que mide lo que lleva un cambio de Paq detrás de su acción.
pub const MAX_PAQ: usize = 112;

/// Las acciones de administrador que pueden ir en una tanda: la lista cerrada de S6b que existe hoy (las tres primeras son
/// las de `dashos::protocolo::sesiones::ACCIONES`, en el mismo orden, con su nombre en inglés). Lo que no esté aquí no es de administrador.
/// Rama `cuentas`: y las de las cuentas de usuario.
pub const ACCIONES: &[(&str, Argumento)] = &[
    ("check", Argumento::Ninguno),
    ("kill", Argumento::Numero),
    ("log", Argumento::Ninguno),
    ("create", Argumento::Crear),
    ("delete", Argumento::Cuenta),
    ("restore", Argumento::Cuenta),
    ("join", Argumento::CuentaYGrupo),
    ("leave", Argumento::CuentaYGrupo),
    ("install", Argumento::Paquete),
    ("upgrade", Argumento::Paquete),
    ("rollback", Argumento::Paquete),
    ("remove", Argumento::Paquete),
    ("clean", Argumento::Paquete),
    // S32: instalar DashOS con un plan (su número: el CRC-32 de su texto). Lo hace el servicio `instalador`, que solo
    // está en vivo (arrancado del pendrive), y solo con el plan de ese número. (Antes "instalar", que desde S8 es de Paq.)
    ("install-system", Argumento::Numero),
    // S56, paso 1a: la zona horaria de la máquina (`SYS:Prefs/timezone`), de `Setting zone`. La escribe `sesiones`.
    ("set-zone", Argumento::Zona),
    // S48, paso 5: instalar o quitar un paquete de Arch en la caja Linux. `sesiones` se lo pasa a la caja, y su agente lo
    // hace con `pacman` como root; lo que sale se sabe por el gancho de `pacman` (`paq list`).
    ("linux-install", Argumento::PaqueteLinux),
    ("linux-remove", Argumento::PaqueteLinux),
    // `sudo` en la terminal de la caja Linux (lo contó el usuario, 2026-12-09: todo iba como root): el usuario de Linux
    // de la persona puede hacer de root para esa orden. Solo la pide la caja Linux (`sesiones` lo mira), cuando su
    // agente le dice que `sudo` pregunta; `sesiones` no hace nada más que contestar que sí.
    ("linux-sudo", Argumento::UsuarioLinux),
    // S48: lo mismo con un programa de Flathub (instalado para todos, con Flatpak en la caja); poner la caja al día
    // (`pacman -Syu`, con una instantánea antes, y `flatpak update`), y volver a esa instantánea (S29).
    ("flathub-install", Argumento::AppFlathub),
    ("flathub-remove", Argumento::AppFlathub),
    ("linux-upgrade", Argumento::Ninguno),
    ("linux-rollback", Argumento::Ninguno),
    // Paq-sistema (S8, S14): preparar la imagen de `SYS:` nueva (su versión y su serie) para el siguiente arranque. La
    // hace el servicio `paq`, con las demás de Paq de la tanda.
    ("system-upgrade", Argumento::Paquete),
    // Un sector que el disco no devuelve nunca (lo pidió el usuario): qué se perdería, con un número y sin tocar nada; y
    // repararlo con el plan de ese número. Los dos traen una lista con la respuesta (`protocolo::archivos::REPARAR`).
    ("repair-plan", Argumento::Ninguno),
    ("repair", Argumento::Numero),
];

/// Si la acción `n` es de un sector que no se lee: la hace el comprobador, y trae una lista.
pub fn es_de_reparar(n: &str) -> bool {
    matches!(n, "repair-plan" | "repair")
}

/// Si la acción `n` es de la caja Linux (S48, paso 5): la hace su agente.
pub fn es_de_linux(n: &str) -> bool {
    matches!(n, "linux-install" | "linux-remove" | "flathub-install" | "flathub-remove" | "linux-upgrade" | "linux-rollback")
}

/// Si `p` vale como identificador de un programa de Flathub (`org.gnome.Calculator`): de tres a ocho partes separadas
/// por puntos, cada una de letras, cifras, `_` y `-` sin empezar por cifra ni por `-`, hasta 64 en total.
pub fn id_de_flathub(p: &str) -> bool {
    let partes = p.split('.').count();
    p.len() <= 64
        && (3..=8).contains(&partes)
        && p.split('.').all(|x| !x.is_empty() && !x.starts_with(|c: char| c.is_ascii_digit() || c == '-') && x.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'))
}

/// Si `t` vale como texto que buscar en la caja Linux (`pacman -Ss` y `flatpak search`): minúsculas, cifras, espacios
/// sueltos y `. _ + -`, sin empezar por `-` ni por espacio, hasta 64.
pub fn texto_de_busqueda_linux(t: &str) -> bool {
    !t.is_empty()
        && t.len() <= 64
        && !t.starts_with(['-', ' '])
        && !t.ends_with(' ')
        && !t.contains("  ")
        && t.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b" ._+-".contains(&c))
}

/// Si `p` vale como nombre de un paquete de `pacman`: letras minúsculas, cifras y `@ . _ + -`, sin empezar por `-` ni
/// por `.` (no se confunde con una opción), hasta 64.
pub fn palabra_de_pacman(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 64
        && !p.starts_with(['-', '.'])
        && p.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"@._+-".contains(&c))
}

/// Si `u` vale como nombre de usuario de la caja Linux: una letra minúscula delante, y letras minúsculas, cifras, `_` y
/// `-`, hasta 32 (lo que admite `useradd`, sin el `$` del final).
pub fn usuario_de_linux(u: &str) -> bool {
    !u.is_empty()
        && u.len() <= 32
        && u.as_bytes()[0].is_ascii_lowercase()
        && u.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
}

/// Si la acción `n` es de Paq (la hace el servicio `paq`).
pub fn es_de_paq(n: &str) -> bool {
    ACCIONES.iter().any(|a| a.0 == n && a.1 == Argumento::Paquete)
}

/// Si `p` vale como palabra de un cambio de Paq.
fn palabra_de_paq(p: &str) -> bool {
    !p.is_empty() && p.len() <= 64 && p.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-+~:@".contains(&c))
}

/// Una acción ya leída: cuál (su sitio en `ACCIONES`) y su argumento: el número (de `matar`, o el de la cuenta de
/// `crear`; 0 si no lleva), la cuenta y lo otro (el grupo de `meter` y `sacar`, o el nombre completo de `crear`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accion {
    pub cual: usize,
    pub objetivo: u64,
    cuenta: [u8; cuentas::MAX_NOMBRE],
    lc: u8,
    otro: [u8; cuentas::MAX_COMPLETO],
    lo: u8,
    paq: [u8; MAX_PAQ],
    lp: u8,
}

impl Default for Accion {
    fn default() -> Self {
        Accion { cual: 0, objetivo: 0, cuenta: [0; cuentas::MAX_NOMBRE], lc: 0, otro: [0; cuentas::MAX_COMPLETO], lo: 0, paq: [0; MAX_PAQ], lp: 0 }
    }
}

impl Accion {
    /// Una acción sin cuenta (comprobar, matar, registro).
    pub fn de(cual: usize, objetivo: u64) -> Accion {
        Accion { cual, objetivo, ..Accion::default() }
    }

    pub fn nombre(&self) -> &'static str {
        ACCIONES.get(self.cual).map_or("?", |a| a.0)
    }

    /// La cuenta de la acción (vacía si no lleva).
    pub fn cuenta(&self) -> &[u8] {
        &self.cuenta[..self.lc as usize]
    }

    /// El grupo (`meter`, `sacar`) o el nombre completo (`crear`).
    pub fn otro(&self) -> &[u8] {
        &self.otro[..self.lo as usize]
    }

    /// Lo que lleva un cambio de Paq detrás de su acción (`saludo 1.0-1 prueba explicit`).
    pub fn paq(&self) -> &[u8] {
        &self.paq[..self.lp as usize]
    }

    fn poner(&mut self, cuenta: &[u8], otro: &[u8]) {
        self.cuenta[..cuenta.len()].copy_from_slice(cuenta);
        self.lc = cuenta.len() as u8;
        self.otro[..otro.len()].copy_from_slice(otro);
        self.lo = otro.len() as u8;
    }
}

/// Lo que puede ser el nombre de una cuenta o de un grupo en la lista: lo de `cuentas::nombre_valido` sin mirar los
/// reservados (eso lo dice `sesiones`, con su motivo).
fn nombre_de_lista(n: &str) -> bool {
    !n.is_empty() && n.len() <= cuentas::MAX_NOMBRE && n.as_bytes()[0].is_ascii_alphabetic() && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

/// Por qué no vale una lista. Las líneas se cuentan desde 1, sin las vacías.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mala {
    /// Sin ninguna acción.
    Vacia,
    /// Más de `MAX_TEXTO` bytes.
    Grande,
    /// Más de `MAX_ACCIONES` acciones (cuántas había, al menos).
    Demasiadas(usize),
    /// Una línea que no se entiende: larga, con letras de control, sin UTF-8 o con espacios de más.
    Linea(usize),
    /// Una acción que no es de administrador (no está en `ACCIONES`).
    NoEsDeAdministrador(usize),
    /// Un argumento que falta, que sobra o que no es un número.
    Argumento(usize),
    /// Más de una cuenta nueva (`MAX_CREAR`): la línea de la segunda.
    DosCuentas(usize),
}

impl core::fmt::Display for Mala {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match *self {
            Mala::Vacia => f.write_str("la lista está vacía"),
            Mala::Grande => write!(f, "la lista mide más de {} bytes", MAX_TEXTO),
            Mala::Demasiadas(n) => write!(f, "{} acciones o más: caben {}", n, MAX_ACCIONES),
            Mala::Linea(l) => write!(f, "la línea {} no se entiende", l),
            Mala::NoEsDeAdministrador(l) => write!(f, "la línea {} no es una acción de administrador", l),
            Mala::Argumento(l) => write!(f, "la línea {} no lleva lo que pide su acción", l),
            Mala::DosCuentas(l) => write!(f, "la línea {} crea otra cuenta: una por tanda", l),
        }
    }
}

/// Lee la lista `texto` en `sal`. Devuelve cuántas acciones hay, o por qué no vale (y entonces no se hace ninguna).
pub fn leer(texto: &[u8], sal: &mut [Accion; MAX_ACCIONES]) -> Result<usize, Mala> {
    if texto.len() > MAX_TEXTO {
        return Err(Mala::Grande);
    }
    let mut n = 0;
    let mut numero = 0;
    let mut crear = 0;
    for linea in texto.split(|&c| c == b'\n') {
        let linea = linea.strip_suffix(b"\r").unwrap_or(linea);
        if linea.iter().all(|&c| c == b' ') {
            continue;
        }
        numero += 1;
        if linea.len() > MAX_LINEA || linea.iter().any(|&c| c < 0x20 || c == 0x7f) {
            return Err(Mala::Linea(numero));
        }
        let Ok(linea) = core::str::from_utf8(linea) else { return Err(Mala::Linea(numero)) };
        // Un solo espacio entre las partes, ninguno delante ni detrás: lo que se enseña es justo lo que se lee. Lo que
        // va tras el número de `crear` (el nombre completo) es el resto de la línea, tal cual.
        let nombre = linea.split(' ').next().unwrap_or("");
        let Some(cual) = ACCIONES.iter().position(|a| a.0 == nombre) else {
            return Err(if nombre.is_empty() || linea.contains("  ") || linea.ends_with(' ') { Mala::Linea(numero) } else { Mala::NoEsDeAdministrador(numero) });
        };
        let cuantas = match ACCIONES[cual].1 {
            Argumento::Ninguno => 1,
            Argumento::Numero | Argumento::Cuenta => 2,
            Argumento::CuentaYGrupo => 3,
            Argumento::Crear => 4,
            Argumento::Paquete => 5,
            Argumento::PaqueteLinux | Argumento::UsuarioLinux | Argumento::Zona | Argumento::AppFlathub => 2,
        };
        // Las partes: la de `crear`, hasta cuatro (el resto de la línea es el nombre completo); las demás, todas, y si
        // sobra alguna la línea no vale.
        if ACCIONES[cual].1 == Argumento::Paquete {
            let resto = &linea[nombre.len()..];
            let resto = resto.strip_prefix(' ').unwrap_or("");
            let palabras = resto.split(' ').count();
            if resto.is_empty() || resto.len() > MAX_PAQ || palabras > 4 || !resto.split(' ').all(palabra_de_paq) {
                return Err(if resto.split(' ').any(str::is_empty) && !resto.is_empty() { Mala::Linea(numero) } else { Mala::Argumento(numero) });
            }
            let mut accion = Accion::de(cual, 0);
            accion.paq[..resto.len()].copy_from_slice(resto.as_bytes());
            accion.lp = resto.len() as u8;
            if n == MAX_ACCIONES {
                return Err(Mala::Demasiadas(n + 1));
            }
            sal[n] = accion;
            n += 1;
            continue;
        }
        let crea = ACCIONES[cual].1 == Argumento::Crear;
        let partes: [Option<&str>; 4] = {
            let it: &mut dyn Iterator<Item = &str> = if crea { &mut linea.splitn(4, ' ') } else { &mut linea.split(' ') };
            core::array::from_fn(|_| it.next())
        };
        let sobran = !crea && linea.split(' ').count() > cuantas.max(2);
        if sobran || partes.iter().flatten().any(|p| p.is_empty()) || partes[1..].iter().flatten().any(|p| p.starts_with(' ') || p.ends_with(' ')) {
            return Err(Mala::Linea(numero));
        }
        let numero_de = |a: &str| (a.bytes().all(|c| c.is_ascii_digit()) && a.len() <= 19).then(|| a.parse::<u64>().ok()).flatten();
        let mut accion = Accion::de(cual, 0);
        match (ACCIONES[cual].1, partes[1], partes[2], partes[3]) {
            (Argumento::Ninguno, None, ..) => {}
            (Argumento::Numero, Some(a), None, _) => accion.objetivo = numero_de(a).ok_or(Mala::Argumento(numero))?,
            (Argumento::Cuenta, Some(c), None, _) if nombre_de_lista(c) => accion.poner(c.as_bytes(), b""),
            (Argumento::PaqueteLinux, Some(p), None, _) if palabra_de_pacman(p) => {
                accion.paq[..p.len()].copy_from_slice(p.as_bytes());
                accion.lp = p.len() as u8;
            }
            (Argumento::AppFlathub, Some(p), None, _) if id_de_flathub(p) => {
                accion.paq[..p.len()].copy_from_slice(p.as_bytes());
                accion.lp = p.len() as u8;
            }
            (Argumento::Zona, Some(z), None, _) if zona::buscar(z).is_some_and(|x| x.nombre == z) => {
                accion.paq[..z.len()].copy_from_slice(z.as_bytes());
                accion.lp = z.len() as u8;
            }
            (Argumento::UsuarioLinux, Some(u), None, _) if usuario_de_linux(u) => {
                accion.paq[..u.len()].copy_from_slice(u.as_bytes());
                accion.lp = u.len() as u8;
            }
            (Argumento::CuentaYGrupo, Some(c), Some(g), None) if nombre_de_lista(c) && nombre_de_lista(g) => accion.poner(c.as_bytes(), g.as_bytes()),
            (Argumento::Crear, Some(c), Some(u), completo) if nombre_de_lista(c) && cuentas::completo_valido(completo.unwrap_or("").as_bytes()) => {
                accion.objetivo = numero_de(u).filter(|&u| u <= u32::MAX as u64).ok_or(Mala::Argumento(numero))?;
                accion.poner(c.as_bytes(), completo.unwrap_or("").as_bytes());
                crear += 1;
                if crear > MAX_CREAR {
                    return Err(Mala::DosCuentas(numero));
                }
            }
            _ => return Err(Mala::Argumento(numero)),
        }
        if n == MAX_ACCIONES {
            return Err(Mala::Demasiadas(n + 1));
        }
        sal[n] = accion;
        n += 1;
    }
    if n == 0 { Err(Mala::Vacia) } else { Ok(n) }
}

/// La frase en llano de una acción, para la ventana de `guardian`, el registro y las órdenes `Admin` y `User`.
/// `programa` y `persona` son los del proceso que cierra `kill` (vacíos en las demás). Lo que llega de fuera, sin letras
/// de control. En inglés (el registro, la serie); con `traducida`, en el idioma de quien la lee (S53: sus textos están en
/// el catálogo de `guardian` y en el del Shell).
#[derive(Clone, Copy)]
pub struct Frase<'a> {
    pub accion: Accion,
    pub programa: &'a str,
    pub persona: &'a str,
    pub tr: Traductor,
}

impl<'a> Frase<'a> {
    /// La frase de `accion`, en inglés.
    pub fn nueva(accion: Accion, programa: &'a str, persona: &'a str) -> Self {
        Frase { accion, programa, persona, tr: traducible::sin_traducir }
    }

    /// La misma, traducida con `tr` (la función `tr` del programa que la enseña).
    pub fn traducida(self, tr: Traductor) -> Self {
        Frase { tr, ..self }
    }
}

/// Un texto de aquí (el número lo comparten los catálogos de `guardian` y del Shell, que lo enseñan).
const fn tr(numero: u32, ingles: &'static str) -> Texto {
    Texto(numero, ingles)
}

impl core::fmt::Display for Frase<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let a = &self.accion;
        // Los nombres de cuenta y de grupo ya son ASCII sin nada raro (`leer`); el nombre completo puede llevar de todo
        // menos letras de control y dos puntos, y va entre paréntesis.
        let cuenta = core::str::from_utf8(a.cuenta()).unwrap_or("?");
        let otro = core::str::from_utf8(a.otro()).unwrap_or("?");
        let paq = core::str::from_utf8(a.paq()).unwrap_or("?");
        let mut con = |t: Texto, v: &[&dyn core::fmt::Display]| traducible::escribir(f, self.tr, t, v);
        match a.nombre() {
            "create" => {
                let completo = Limpio(otro);
                match (a.objetivo, otro.is_empty()) {
                    (0, true) => con(tr(2031, "Create the account \"{}\", with the first free number and its encrypted volume"), &[&cuenta]),
                    (0, false) => con(tr(2032, "Create the account \"{}\" ({}), with the first free number and its encrypted volume"), &[&cuenta, &completo]),
                    (u, true) => con(tr(2033, "Create the account \"{}\", number {}, with its encrypted volume"), &[&cuenta, &u]),
                    (u, false) => con(tr(2034, "Create the account \"{}\" ({}), number {}, with its encrypted volume"), &[&cuenta, &completo, &u]),
                }
            }
            "delete" => con(tr(2035, "Delete the account \"{}\" (it can be restored for {} days)"), &[&cuenta, &(cuentas::PLAZO_RETIRADA_S / 86400)]),
            "restore" => con(tr(2036, "Restore the account \"{}\", which was deleted"), &[&cuenta]),
            "join" if otro == cuentas::ADMIN => con(tr(2037, "Make \"{}\" an administrator (group admin)"), &[&cuenta]),
            "join" => con(tr(2038, "Put \"{}\" in the group \"{}\""), &[&cuenta, &otro]),
            "leave" if otro == cuentas::ADMIN => con(tr(2039, "Remove \"{}\" from the administrators (group admin)"), &[&cuenta]),
            "leave" => con(tr(2040, "Take \"{}\" out of the group \"{}\""), &[&cuenta, &otro]),
            x if es_de_paq(x) => frase_de_paq(&mut con, x, paq),
            "linux-install" => con(tr(2041, "Install in the Linux box the Arch package {} (with pacman)"), &[&paq]),
            "linux-remove" => con(tr(2042, "Remove from the Linux box the Arch package {} (with pacman)"), &[&paq]),
            "linux-sudo" => con(tr(2043, "Let {} run one command as root (sudo) in the Linux box"), &[&paq]),
            "flathub-install" => con(tr(2127, "Install in the Linux box the Flathub program {} (with Flatpak, for everyone)"), &[&paq]),
            "flathub-remove" => con(tr(2128, "Remove from the Linux box the Flathub program {} (with Flatpak)"), &[&paq]),
            "linux-upgrade" => con(tr(2129, "Upgrade the Linux box: Arch (pacman -Syu, with a snapshot of the box first) and the Flathub programs"), &[]),
            "linux-rollback" => con(tr(2130, "Put the Linux box back as it was in its snapshot, before its last upgrade (what changed since then is lost)"), &[]),
            "check" => con(tr(2044, "Check the disk"), &[]),
            "install-system" => con(tr(2045, "Install DashOS on the disk, with the plan {} (what the plan says is written; other systems are not touched)"), &[&a.objetivo]),
            "repair-plan" => con(tr(2181, "Look for sectors the disk cannot read, and say what would be lost by repairing (nothing is changed)"), &[]),
            "repair" => con(tr(2182, "Repair the disk, with the plan {} (what the plan says is lost for good)"), &[&a.objetivo]),
            "log" => con(tr(2046, "Read the log of all users"), &[]),
            "set-zone" => con(tr(2047, "Set the time zone of the computer to {}"), &[&paq]),
            // Sin el nombre (quien lo escribe no lo sabe: la orden `Admin`), por su número.
            "kill" if self.programa.is_empty() => con(tr(2048, "Close the process {}"), &[&a.objetivo]),
            "kill" if self.persona.is_empty() => con(tr(2049, "Close \"{}\" (process {})"), &[&Limpio(self.programa), &a.objetivo]),
            "kill" => con(tr(2050, "Close \"{}\", owned by {} (process {})"), &[&Limpio(self.programa), &Limpio(self.persona), &a.objetivo]),
            x => write!(f, "\"{}\"", x),
        }
    }
}

impl Accion {
    /// La acción como se escribe en la lista (`kill 65540`, `create Berta 1002 Berta Gil`): `leer` la lee igual. Es lo
    /// que `sesiones` manda a `guardian`, que compone la frase en el idioma de quien la lee (S53).
    pub fn linea(&self) -> Linea<'_> {
        Linea(self)
    }
}

/// Lo que escribe `Accion::linea`.
pub struct Linea<'a>(&'a Accion);

impl core::fmt::Display for Linea<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let a = self.0;
        fn texto(b: &[u8]) -> &str {
            core::str::from_utf8(b).unwrap_or("?")
        }
        f.write_str(a.nombre())?;
        match ACCIONES.get(a.cual).map_or(Argumento::Ninguno, |x| x.1) {
            Argumento::Ninguno => Ok(()),
            Argumento::Numero => write!(f, " {}", a.objetivo),
            Argumento::Cuenta => write!(f, " {}", texto(a.cuenta())),
            Argumento::CuentaYGrupo => write!(f, " {} {}", texto(a.cuenta()), texto(a.otro())),
            Argumento::Crear if a.otro().is_empty() => write!(f, " {} {}", texto(a.cuenta()), a.objetivo),
            Argumento::Crear => write!(f, " {} {} {}", texto(a.cuenta()), a.objetivo, texto(a.otro())),
            Argumento::Paquete | Argumento::PaqueteLinux | Argumento::Zona | Argumento::UsuarioLinux | Argumento::AppFlathub => write!(f, " {}", texto(a.paq())),
        }
    }
}

/// Una versión de Paq (`[epoch:]versión-release`) para la gente: sin el epoch 0 ni el release 1.
fn version_bonita(v: &str) -> &str {
    v.strip_suffix("-1").unwrap_or(v)
}

/// La frase de un cambio de Paq: lo de todos (`Packages:`), con sus palabras (las de `paq/src/cambio.rs`).
fn frase_de_paq(con: &mut impl FnMut(Texto, &[&dyn core::fmt::Display]) -> core::fmt::Result, accion: &str, resto: &str) -> core::fmt::Result {
    let mut p = resto.split(' ');
    let (a, b, c, d) = (p.next().unwrap_or("?"), p.next().unwrap_or("?"), p.next().unwrap_or("?"), p.next().unwrap_or(""));
    let (vb, vc) = (version_bonita(b), version_bonita(c));
    match accion {
        "install" if d == "dependency" => con(tr(2051, "Install for everyone {} {} (from {}; another one needs it)"), &[&a, &vb, &c]),
        "install" => con(tr(2052, "Install for everyone {} {} (from {})"), &[&a, &vb, &c]),
        "upgrade" => con(tr(2053, "Upgrade for everyone {} from {} to {} (from {})"), &[&a, &vb, &vc, &d]),
        "rollback" => con(tr(2054, "Roll back for everyone {} from {} to {}"), &[&a, &vb, &vc]),
        "remove" => con(tr(2055, "Remove for everyone {} {}"), &[&a, &vb]),
        "system-upgrade" => con(tr(2080, "Prepare the system update to DashOS {} (it is used from the next restart)"), &[&a]),
        "clean" if a == "all" => con(tr(2056, "Delete the old versions of everyone's packages (all the generations except the current one)"), &[]),
        _ => con(tr(2057, "Delete the old versions of everyone's packages (except the current one and the one before)"), &[]),
    }
}

/// La respuesta a quien pidió la tanda: el estado (0 si se hicieron todas; si no, el de la que falló, o el de no
/// confirmarse), cuántas se hicieron, cuántas había, en cuál se paró (1 en adelante; 0 si en ninguna) y, de cada una,
/// su estado y su dato. Las que no se llegaron a hacer llevan `NO_HECHA`.
pub const NO_HECHA: i32 = i32::MIN;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resultado {
    pub estado: i32,
    pub hechas: usize,
    pub total: usize,
    pub parada: usize,
    pub de_cada: [(i32, u64); MAX_ACCIONES],
}

impl Resultado {
    pub fn nuevo(total: usize) -> Self {
        Resultado { estado: 0, hechas: 0, total: total.min(MAX_ACCIONES), parada: 0, de_cada: [(NO_HECHA, 0); MAX_ACCIONES] }
    }

    pub fn en_bytes(&self) -> [u8; LARGO_RESPUESTA] {
        let mut r = [0u8; LARGO_RESPUESTA];
        r[0..4].copy_from_slice(&self.estado.to_le_bytes());
        r[4..8].copy_from_slice(&(self.hechas as u32).to_le_bytes());
        r[8..12].copy_from_slice(&(self.total as u32).to_le_bytes());
        r[12..16].copy_from_slice(&(self.parada as u32).to_le_bytes());
        for (i, (e, d)) in self.de_cada.iter().enumerate() {
            let o = 16 + 12 * i;
            r[o..o + 4].copy_from_slice(&e.to_le_bytes());
            r[o + 4..o + 12].copy_from_slice(&d.to_le_bytes());
        }
        r
    }

    /// Desde lo que llega; lo que no cuadre (corto, cuentas que no caben), `None`.
    pub fn de_bytes(r: &[u8]) -> Option<Self> {
        let u = |i: usize| r.get(i..i + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
        let (estado, hechas, total, parada) = (u(0)? as i32, u(4)? as usize, u(8)? as usize, u(12)? as usize);
        if total > MAX_ACCIONES || hechas > total || parada > total || r.len() < 16 + 12 * total {
            return None;
        }
        let mut de_cada = [(NO_HECHA, 0); MAX_ACCIONES];
        for (i, x) in de_cada.iter_mut().enumerate().take(total) {
            let o = 16 + 12 * i;
            *x = (u(o)? as i32, u64::from_le_bytes(r[o + 4..o + 12].try_into().unwrap()));
        }
        Some(Resultado { estado, hechas, total, parada, de_cada })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn lee(t: &str) -> Result<([Accion; MAX_ACCIONES], usize), Mala> {
        let mut a = [Accion::default(); MAX_ACCIONES];
        leer(t.as_bytes(), &mut a).map(|n| (a, n))
    }

    /// S56, paso 1a: `set-zone`, con una zona que hay y escrita como se guarda.
    #[test]
    fn poner_zona() {
        let mut sal = [Accion::de(0, 0); MAX_ACCIONES];
        assert_eq!(leer(b"set-zone Europe/Madrid\n", &mut sal), Ok(1));
        assert_eq!((sal[0].nombre(), sal[0].paq()), ("set-zone", &b"Europe/Madrid"[..]));
        for malo in [&b"set-zone Mars/Olympus\n"[..], b"set-zone\n", b"set-zone europe/madrid\n", b"set-zone UTC UTC\n"] {
            assert!(leer(malo, &mut sal).is_err(), "{:?}", core::str::from_utf8(malo));
        }
    }

    /// S48: los programas de Flathub, poner al día y volver; los nombres y los textos que se buscan, hostiles incluidos.
    #[test]
    fn mundos_de_linux() {
        let mut sal = [Accion::de(0, 0); MAX_ACCIONES];
        assert_eq!(leer(b"flathub-install org.gnome.Calculator
linux-upgrade
linux-rollback
", &mut sal), Ok(3));
        assert_eq!((sal[0].nombre(), sal[0].paq()), ("flathub-install", &b"org.gnome.Calculator"[..]));
        assert_eq!(std::format!("{}", sal[0].linea()), "flathub-install org.gnome.Calculator");
        assert!(["linux-install", "flathub-remove", "linux-upgrade", "linux-rollback"].iter().all(|n| es_de_linux(n)));
        assert!(!es_de_linux("linux-sudo") && !es_de_linux("install"));
        for malo in [&b"flathub-install
"[..], b"flathub-install gimp
", b"flathub-install org.gimp
", b"flathub-install -org.a.b
",
            b"flathub-install org.a.b c
", b"flathub-install org..b.c
", b"flathub-install org.a.b;sh
", b"flathub-install org/a.b.c
",
            b"linux-upgrade now
", b"linux-rollback 1
", b"flathub-install org.1a.b
"] {
            assert!(leer(malo, &mut sal).is_err(), "{:?}", core::str::from_utf8(malo));
        }
        assert!(id_de_flathub("io.github.nokse22.minitext") && id_de_flathub("org.mozilla.firefox") && id_de_flathub("com.github.tchx84.Flatseal"));
        assert!(!id_de_flathub(&"a.b.".repeat(30)) && !id_de_flathub("a.b.c.d.e.f.g.h.i"));
        for bien in ["gimp", "text editor", "python3.12", "c++", "lib_x-y"] {
            assert!(texto_de_busqueda_linux(bien), "{bien}");
        }
        for malo in ["", "Gimp", "-Syu", " gimp", "gimp ", "a  b", "a*", "a;b", "a$(b)", "a\nb", "ñ", &"a".repeat(65)] {
            assert!(!texto_de_busqueda_linux(malo), "{malo}");
        }
    }

    #[test]
    fn las_acciones_son_las_de_sesiones() {
        let nombres: [&str; 25] = ["check", "kill", "log", "create", "delete", "restore", "join", "leave", "install", "upgrade", "rollback", "remove", "clean", "install-system", "set-zone", "linux-install", "linux-remove", "linux-sudo", "flathub-install", "flathub-remove", "linux-upgrade", "linux-rollback", "system-upgrade", "repair-plan", "repair"];
        assert_eq!(ACCIONES.iter().map(|a| a.0).collect::<std::vec::Vec<_>>(), nombres);
    }

    #[test]
    fn una_lista_buena() {
        let (a, n) = lee("check\nkill 65540\n\nlog\r\nkill 7").unwrap();
        assert_eq!(n, 4);
        assert_eq!(a[0], Accion::de(0, 0));
        assert_eq!(a[1], Accion::de(1, 65540));
        assert_eq!(a[2].nombre(), "log");
        assert_eq!(a[3].objetivo, 7);
        // La misma acción dos veces vale: se hace dos veces, en orden.
        assert_eq!(lee("kill 1\nkill 1").unwrap().1, 2);
    }

    #[test]
    fn lo_que_no_vale() {
        assert_eq!(lee("").unwrap_err(), Mala::Vacia);
        assert_eq!(lee("\n \n").unwrap_err(), Mala::Vacia);
        // Lo que no es de administrador: ni lo de un programa cualquiera ni un nombre parecido.
        for no in ["bloquear", "dar red", "Matar 3", "comprobar2", "apagar", "lanzar Programs/hola", "permiso"] {
            assert_eq!(lee(no).unwrap_err(), Mala::NoEsDeAdministrador(1), "{}", no);
        }
        // Una mala en medio tira la lista entera (con su número de línea, sin contar las vacías).
        assert_eq!(lee("log\n\nbloquear\ncheck").unwrap_err(), Mala::NoEsDeAdministrador(2));
        // Argumentos que faltan, sobran o no son números.
        for (malo, linea) in [("kill", 1), ("check 3", 1), ("log x", 1), ("kill -1", 1), ("kill 0x10", 1), ("kill 1e3", 1), ("log\nkill 99999999999999999999", 2)] {
            assert_eq!(lee(malo).unwrap_err(), Mala::Argumento(linea), "{}", malo);
        }
        // Lo que no se entiende: espacios de más, tres partes, letras de control, escapes, no UTF-8, larga.
        for malo in ["kill  3", " kill 3", "kill 3 ", "kill 3 4", "check\t", "log\x1b[2J", "kill 3\0"] {
            assert_eq!(lee(malo).unwrap_err(), Mala::Linea(1), "{:?}", malo);
        }
        let mut a = [Accion::default(); MAX_ACCIONES];
        assert_eq!(leer(b"kill \xff", &mut a).unwrap_err(), Mala::Linea(1));
        let larga = std::format!("kill {}", "1".repeat(MAX_LINEA));
        assert_eq!(lee(&larga).unwrap_err(), Mala::Linea(1));
    }

    #[test]
    fn acciones_de_cuentas() {
        let (a, n) = lee("create Berta 0 Berta Gil Núñez\njoin Berta admin\nleave Carla fotos\ndelete Carla\nrestore Carla").unwrap();
        assert_eq!(n, 5);
        assert_eq!((a[0].nombre(), a[0].cuenta(), a[0].otro(), a[0].objetivo), ("create", &b"Berta"[..], "Berta Gil Núñez".as_bytes(), 0));
        assert_eq!((a[1].nombre(), a[1].cuenta(), a[1].otro()), ("join", &b"Berta"[..], &b"admin"[..]));
        assert_eq!((a[3].nombre(), a[3].cuenta(), a[3].otro()), ("delete", &b"Carla"[..], &b""[..]));
        // Sin nombre completo, y con un número pedido.
        let (a, _) = lee("create Dora 1500").unwrap();
        assert_eq!((a[0].cuenta(), a[0].otro(), a[0].objetivo), (&b"Dora"[..], &b""[..], 1500));
        // Lo hostil: nombres con dos puntos, saltos de línea (otra línea, que no es una acción), largos, con espacios de
        // más, números que no lo son, una segunda cuenta nueva.
        for (malo, mala) in [
            ("create a:b 0", Mala::Argumento(1)),
            ("create Ana 0 con: dos puntos", Mala::Argumento(1)),
            ("create Ana 0\nAna:1000:1000:x:Ana:activa", Mala::NoEsDeAdministrador(2)),
            ("create diecisieteletrasx 0", Mala::Argumento(1)),
            ("create Ana", Mala::Argumento(1)),
            ("create Ana x", Mala::Argumento(1)),
            ("create Ana -1", Mala::Argumento(1)),
            ("create Ana 99999999999", Mala::Argumento(1)),
            ("create Ana 0 ", Mala::Linea(1)),
            ("create Ana 0  doble", Mala::Linea(1)),
            ("create Peña 0", Mala::Argumento(1)),
            ("delete", Mala::Argumento(1)),
            ("delete Ana Carla", Mala::Linea(1)),
            ("delete 1ana", Mala::Argumento(1)),
            ("join Ana", Mala::Argumento(1)),
            ("join Ana ad:min", Mala::Argumento(1)),
            ("leave Ana admin x", Mala::Linea(1)),
            ("create Eva 0\ncreate Gil 0", Mala::DosCuentas(2)),
        ] {
            assert_eq!(lee(malo).unwrap_err(), mala, "{:?}", malo);
        }
        // Los reservados pasan la lista: los dice `sesiones`, con su motivo.
        assert!(lee("create SYS 0").is_ok());
    }

    /// El castellano de las frases (el de `locale/español/guardian.ct` y `shell.ct`), para ver que la traducción sale
    /// como salía antes de S53.
    fn es(n: u32, s: &'static str) -> &'static str {
        match n {
            2031 => "Crear la cuenta \"{}\", con el primer número libre y su volumen cifrado",
            2032 => "Crear la cuenta \"{}\" ({}), con el primer número libre y su volumen cifrado",
            2033 => "Crear la cuenta \"{}\", número {}, con su volumen cifrado",
            2034 => "Crear la cuenta \"{}\" ({}), número {}, con su volumen cifrado",
            2035 => "Borrar la cuenta \"{}\" (se puede devolver durante {} días)",
            2036 => "Devolver la cuenta \"{}\", que estaba borrada",
            2037 => "Hacer administradora a \"{}\" (grupo admin)",
            2038 => "Poner a \"{}\" en el grupo \"{}\"",
            2039 => "Quitar a \"{}\" de administradora (grupo admin)",
            2040 => "Quitar a \"{}\" del grupo \"{}\"",
            2041 => "Instalar en la caja Linux el paquete de Arch {} (con pacman)",
            2042 => "Quitar de la caja Linux el paquete de Arch {} (con pacman)",
            2127 => "Instalar en la caja Linux el programa de Flathub {} (con Flatpak, para todos)",
            2128 => "Quitar de la caja Linux el programa de Flathub {} (con Flatpak)",
            2129 => "Poner al día la caja Linux: Arch (pacman -Syu, antes con una instantánea de la caja) y los programas de Flathub",
            2130 => "Volver la caja Linux a como estaba en su instantánea, antes de su última puesta al día (se pierde lo que cambió desde entonces)",
            2044 => "Comprobar el disco",
            2046 => "Leer el registro de todos los usuarios",
            2048 => "Cerrar el proceso {}",
            2049 => "Cerrar \"{}\" (proceso {})",
            2050 => "Cerrar \"{}\", de {} (proceso {})",
            2051 => "Instalar para todos {} {} (de {}; lo necesita otro)",
            2052 => "Instalar para todos {} {} (de {})",
            2053 => "Actualizar para todos {} de {} a {} (de {})",
            2054 => "Volver para todos {} de {} a {}",
            2055 => "Quitar para todos {} {}",
            // Una traducción mala (pide un valor que no hay): sale el inglés.
            2045 => "Instalar con el plan {3}",
            _ => s,
        }
    }

    #[test]
    fn frases_de_cuentas() {
        let f = |t: &str| {
            let (a, _) = lee(t).unwrap();
            std::format!("{}", Frase::nueva(a[0], "", "").traducida(es))
        };
        assert_eq!(f("create Berta 0 Berta Gil"), "Crear la cuenta \"Berta\" (Berta Gil), con el primer número libre y su volumen cifrado");
        assert_eq!(f("create Berta 1002"), "Crear la cuenta \"Berta\", número 1002, con su volumen cifrado");
        assert_eq!(f("delete Carla"), "Borrar la cuenta \"Carla\" (se puede devolver durante 30 días)");
        assert_eq!(f("restore Carla"), "Devolver la cuenta \"Carla\", que estaba borrada");
        assert_eq!(f("join Carla admin"), "Hacer administradora a \"Carla\" (grupo admin)");
        assert_eq!(f("join Carla fotos"), "Poner a \"Carla\" en el grupo \"fotos\"");
        assert_eq!(f("leave Carla admin"), "Quitar a \"Carla\" de administradora (grupo admin)");
        assert_eq!(f("linux-install cowsay"), "Instalar en la caja Linux el paquete de Arch cowsay (con pacman)");
        assert_eq!(f("linux-remove gtk3"), "Quitar de la caja Linux el paquete de Arch gtk3 (con pacman)");
        assert_eq!(f("linux-sudo ana"), "Let ana run one command as root (sudo) in the Linux box");
        assert_eq!(f("flathub-install org.gnome.Calculator"), "Instalar en la caja Linux el programa de Flathub org.gnome.Calculator (con Flatpak, para todos)");
        assert_eq!(f("flathub-remove org.gnome.Calculator"), "Quitar de la caja Linux el programa de Flathub org.gnome.Calculator (con Flatpak)");
        assert!(f("linux-upgrade").starts_with("Poner al día la caja Linux"));
        assert!(f("linux-rollback").starts_with("Volver la caja Linux"));
        assert_eq!(f("leave Carla fotos"), "Quitar a \"Carla\" del grupo \"fotos\"");
    }

    #[test]
    fn cambios_de_paq() {
        let (a, n) = lee("install saludo 1.0-1 prueba explicit\ninstall letras 1.0-1 prueba dependency\nupgrade saludo 1.0-1 1.1-1 prueba\nrollback saludo 1.1-1 1.0-1 prueba\nremove saludo 1.0-1\nclean previous").unwrap();
        assert_eq!(n, 6);
        assert_eq!((a[0].nombre(), a[0].paq()), ("install", &b"saludo 1.0-1 prueba explicit"[..]));
        let f = |a: Accion| std::format!("{}", Frase::nueva(a, "", "").traducida(es));
        assert_eq!(std::format!("{}", Frase::nueva(a[0], "", "")), "Install for everyone saludo 1.0 (from prueba)");
        assert_eq!(f(a[0]), "Instalar para todos saludo 1.0 (de prueba)");
        assert_eq!(f(a[1]), "Instalar para todos letras 1.0 (de prueba; lo necesita otro)");
        assert_eq!(f(a[2]), "Actualizar para todos saludo de 1.0 a 1.1 (de prueba)");
        assert_eq!(f(a[3]), "Volver para todos saludo de 1.1 a 1.0");
        assert_eq!(f(a[4]), "Quitar para todos saludo 1.0");
        assert!(es_de_paq("remove") && !es_de_paq("kill"));
        // Lo hostil: sin nada, con letras de fuera, con cinco palabras, espacios de más, largo.
        for (malo, mala) in [
            ("install", Mala::Argumento(1)),
            ("install saludo/../x 1.0-1", Mala::Argumento(1)),
            ("linux-install", Mala::Argumento(1)),
            ("linux-install -Syu", Mala::Argumento(1)),
            ("linux-install Cowsay", Mala::Argumento(1)),
            ("linux-install cow;sh", Mala::Argumento(1)),
            ("linux-install ../x", Mala::Argumento(1)),
            ("linux-remove a b", Mala::Linea(1)),
            ("linux-sudo", Mala::Argumento(1)),
            ("linux-sudo Ana", Mala::Argumento(1)),
            ("linux-sudo 1ana", Mala::Argumento(1)),
            ("linux-sudo ana;sh", Mala::Argumento(1)),
            ("linux-sudo ana root", Mala::Linea(1)),
            ("install a b c d e", Mala::Argumento(1)),
            ("install a\"b", Mala::Argumento(1)),
            ("remove  saludo", Mala::Linea(1)),
            ("remove saludo ", Mala::Linea(1)),
        ] {
            assert_eq!(lee(malo).unwrap_err(), mala, "{:?}", malo);
        }
        let largo = std::format!("install {} 1-1", "a".repeat(65));
        assert!(lee(&largo).is_err());
    }

    #[test]
    fn listas_enormes() {
        let justa = "log\n".repeat(MAX_ACCIONES);
        assert_eq!(lee(&justa).unwrap().1, MAX_ACCIONES);
        let una_mas = "log\n".repeat(MAX_ACCIONES + 1);
        assert_eq!(lee(&una_mas).unwrap_err(), Mala::Demasiadas(MAX_ACCIONES + 1));
        // Más de lo que se lee: ni se mira.
        let enorme = "\n".repeat(MAX_TEXTO + 1);
        assert_eq!(lee(&enorme).unwrap_err(), Mala::Grande);
        let mut a = [Accion::default(); MAX_ACCIONES];
        assert_eq!(leer(&std::vec![b'x'; 1 << 20], &mut a).unwrap_err(), Mala::Grande);
    }

    #[test]
    fn basura_al_azar_no_rompe() {
        let mut x = 0x2545_f491_4f6c_dd1du64;
        let mut a = [Accion::default(); MAX_ACCIONES];
        for _ in 0..20_000 {
            let mut b = std::vec::Vec::new();
            for _ in 0..(x % 300) {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                b.push(match x % 7 {
                    0 => b'\n',
                    1 => b' ',
                    2 => b"kill"[(x >> 8) as usize % 4],
                    3 => b'0' + (x >> 9) as u8 % 10,
                    _ => (x >> 16) as u8,
                });
            }
            if let Ok(n) = leer(&b, &mut a) {
                assert!(n >= 1 && n <= MAX_ACCIONES);
                assert!(a[..n].iter().all(|a| a.cual < ACCIONES.len()));
            }
        }
    }

    #[test]
    fn frases_en_llano() {
        let f = |a: Accion, p: &str, q: &str| std::format!("{}", Frase::nueva(a, p, q).traducida(es));
        let en = |a: Accion, p: &str, q: &str| std::format!("{}", Frase::nueva(a, p, q));
        assert_eq!(en(Accion::de(0, 0), "", ""), "Check the disk");
        assert_eq!(en(Accion::de(1, 65540), "espera", "Ana"), "Close \"espera\", owned by Ana (process 65540)");
        assert_eq!(en(Accion::de(13, 7), "", ""), "Install DashOS on the disk, with the plan 7 (what the plan says is written; other systems are not touched)");
        assert_eq!(f(Accion::de(13, 7), "", ""), en(Accion::de(13, 7), "", ""));
        assert_eq!(f(Accion::de(0, 0), "", ""), "Comprobar el disco");
        assert_eq!(f(Accion::de(2, 0), "", ""), "Leer el registro de todos los usuarios");
        assert_eq!(f(Accion::de(1, 65540), "espera", "Ana"), "Cerrar \"espera\", de Ana (proceso 65540)");
        assert_eq!(f(Accion::de(1, 3), "eco", ""), "Cerrar \"eco\" (proceso 3)");
        assert_eq!(f(Accion::de(1, 3), "", ""), "Cerrar el proceso 3");
        // Un nombre con escapes no pinta nada raro.
        assert_eq!(f(Accion::de(1, 3), "x\x1b[2J", "A\nB"), "Cerrar \"x?[2J\", de A?B (proceso 3)");
    }

    /// Lo que `sesiones` manda a `guardian` (`Accion::linea`) se lee igual.
    #[test]
    fn linea_ida_y_vuelta() {
        let lista = "check\nkill 65540\nlog\ncreate Berta 1002 Berta Gil Núñez\ndelete Carla\nrestore Carla\njoin Berta fotos\n\
                     leave Berta admin\ninstall saludo 1.0-1 prueba explicit\nclean all\ninstall-system 12345\nset-zone Europe/Madrid\n\
                     linux-install cowsay\nlinux-sudo ana";
        let (a, n) = lee(lista).unwrap();
        assert_eq!(n, 14);
        let escrita: std::vec::Vec<std::string::String> = a[..n].iter().map(|x| std::format!("{}", x.linea())).collect();
        assert_eq!(escrita.join("\n"), lista.replace("                     ", ""));
        let (b, m) = lee(&escrita.join("\n")).unwrap();
        assert_eq!((&b[..m], m), (&a[..n], n));
    }

    #[test]
    fn respuesta_ida_y_vuelta() {
        let mut r = Resultado::nuevo(3);
        r.estado = -1;
        r.hechas = 1;
        r.parada = 2;
        r.de_cada[0] = (0, 65540);
        r.de_cada[1] = (-1, 9);
        let b = r.en_bytes();
        assert_eq!(Resultado::de_bytes(&b), Some(r));
        assert_eq!(Resultado::de_bytes(&b).unwrap().de_cada[2].0, NO_HECHA);
        // Lo que no cuadra.
        assert_eq!(Resultado::de_bytes(&b[..10]), None);
        let mut mal = b;
        mal[8..12].copy_from_slice(&99u32.to_le_bytes());
        assert_eq!(Resultado::de_bytes(&mal), None);
        let mut mal = b;
        mal[4..8].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(Resultado::de_bytes(&mal), None);
    }
}
