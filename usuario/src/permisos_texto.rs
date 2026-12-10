//! Los permisos concedidos en texto (regla 3 de S36; S6b, "Dónde está lo concedido y cómo se mira"), y la frase en
//! llano de cada permiso.
//!
//! Lo concedido a los programas de una persona está en su `Home:Prefs/Permissions/concedidos`; lo de los programas del
//! sistema (que no son de nadie), en `State:Prefs/Permissions/concedidos`. Una línea por permiso: el programa y el
//! permiso (y, en el del sistema, el usuario del sistema con que corre). El cajón y el fichero son de `sesiones`, que es
//! el único que los escribe; su dueño los lee. Un fichero o un cajón que no es de `sesiones` (alguien lo cambió de
//! sitio y puso otro, o lo hizo a mano) no se lee: así nadie se da permisos escribiendo una línea.
//!
//! La frase de cada permiso es la de la tabla de S6b ("Editor wants to use the network"): la ve el usuario en la pregunta
//! de `guardian` y en la orden `Permission`, en su idioma (S53: el inglés aquí, y su traducción en el catálogo de quien la
//! enseña); el registro, en inglés. El nombre interno va en "Detalles".
//!
//! Sin `alloc` ni nada del sistema: se prueba en el PC con `rustc --edition 2024 --test usuario/src/permisos_texto.rs`
//! (con `traducible.rs` al lado).

#[cfg(test)]
#[path = "traducible.rs"]
mod traducible;
#[cfg(not(test))]
use crate::traducible;
use traducible::{Texto, Traductor};

/// El cajón de lo concedido, desde la raíz del volumen de cada persona (`Home:Prefs/Permissions`).
pub const CAJON_PERSONA: &str = "Prefs/Permissions";
/// El de lo concedido a los programas del sistema, desde la raíz del disco (`State:Prefs/Permissions`).
pub const CAJON_SISTEMA: &str = "State/Prefs/Permissions";
/// El fichero, dentro de cualquiera de los dos.
pub const FICHERO: &str = "concedidos";
/// Lo que lleva delante el fichero: qué es y cómo se cambia.
pub const CABECERA: &str = "# Permisos concedidos: una línea por permiso, con el programa y el permiso.\n\
# Lo escribe el sistema (sesiones). Cambiarlo a mano no vale: para verlos y cambiarlos,\n\
# Ajustes > Permisos o la orden Permiso del Shell.\n";
/// Lo más que mide el nombre de un programa y el de un permiso (los 16 bytes de las fichas de `sesiones`).
pub const MAX_NOMBRE: usize = 16;
/// Lo más que mide el fichero que se lee: lo de más no se mira.
pub const MAX_FICHERO: usize = 8192;

/// La frase de cada permiso: lo que va tras "<programa> quiere ..." (S6b, "Lista de permisos"). Los nombres internos
/// son los de `sesiones` (los de su tabla de servicios) y los de S6b. En inglés; la traduce quien la enseña (S53).
pub const FRASES: &[(&str, Texto)] = &[
    ("red", tr(2001, "use the network")),
    ("red-escuchar", tr(2002, "let other computers connect to this one")),
    ("camara", tr(2003, "use the camera")),
    ("microfono", tr(2004, "use the microphone")),
    ("ubicacion", tr(2005, "know where you are")),
    ("ficheros", tr(2006, "see and change all your files")),
    ("volumenes", tr(2007, "use Work: and the disks you plug in")),
    ("plazo", tr(2008, "get priority so that the sound does not cut out")),
    ("ventanas", tr(2009, "see your screen and type into other windows")),
    ("inicio", tr(2010, "open by itself when you sign in")),
    ("sonido", tr(2011, "play through the speakers")),
    ("avisos", tr(2012, "show you notifications")),
    ("maquinas", tr(2013, "start virtual machines (the Linux box)")),
    ("eco", tr(2014, "use the test service \"eco\"")),
    // S10, Commodities (`docs/bitacoras/commodities.md`): poderes del compositor, sin llave.
    ("atajos", tr(2015, "use shortcut keys across the whole system")),
    ("fondo", tr(2016, "know when you are not using the computer and turn off the screen")),
    ("commodities", tr(2017, "see and manage your background utilities")),
    // S6b, S36: el modo de desarrollo de una aplicación (no da llave: con él, abierta encerrada carga de tu capa).
    ("desarrollo", tr(2018, "load libraries, commands and fonts from your Home: (development mode)")),
];

/// Lo que puede cambiar un programa de la caja Amiga con cada permiso sin llave (S28): la frase entera, con el
/// programa en el hueco.
const CLASES_CAJA: &[(&str, Texto)] = &[
    ("ejec", tr(2019, "let the Amiga program \"{}\" change executable programs")),
    ("icono", tr(2020, "let the Amiga program \"{}\" change icons")),
    ("guion", tr(2021, "let the Amiga program \"{}\" change startup scripts")),
    ("disco", tr(2022, "let the Amiga program \"{}\" change boot blocks of disk images")),
];

/// Un texto de aquí (el número lo comparten los catálogos de `guardian` y del Shell, que lo enseñan).
const fn tr(numero: u32, ingles: &'static str) -> Texto {
    Texto(numero, ingles)
}

/// La frase en llano de un permiso, para escribirla con `{}`: "use the network", "send commands to Tachyon", "let the
/// Amiga program "actualiza" change executable programs". Lo que no se conoce, "use "<nombre>"". En inglés; con
/// `traducida`, en el idioma de quien la lee.
#[derive(Clone, Copy)]
pub struct Frase<'a> {
    texto: Texto,
    nombre: &'a str,
    tr: Traductor,
}

impl Frase<'_> {
    /// La misma frase, traducida con `tr` (la función `tr` del programa que la enseña).
    pub fn traducida(self, tr: Traductor) -> Self {
        Frase { tr, ..self }
    }
}

impl core::fmt::Display for Frase<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // El nombre llega de fuera (el de un puerto ARexx o un programa 68k): sin letras de control.
        traducible::escribir(f, self.tr, self.texto, &[&traducible::Limpio(self.nombre)])
    }
}

/// La frase de `permiso`.
pub fn frase(permiso: &str) -> Frase<'_> {
    let con = |texto: Texto, nombre| Frase { texto, nombre, tr: traducible::sin_traducir };
    if let Some(&(_, t)) = FRASES.iter().find(|f| f.0 == permiso) {
        return con(t, "");
    }
    if let Some(puerto) = permiso.strip_prefix("arexx:").filter(|p| !p.is_empty()) {
        return con(tr(2023, "send commands to {}"), puerto);
    }
    if let Some((clase, prog)) = permiso.split_once(':') {
        if let Some(&(_, t)) = CLASES_CAJA.iter().find(|c| c.0 == clase).filter(|_| !prog.is_empty()) {
            return con(t, prog);
        }
    }
    con(tr(2024, "use \"{}\""), permiso)
}

/// Si `n` vale como nombre de programa o de permiso en el fichero: de 1 a `MAX_NOMBRE` bytes, sin espacios, sin letras
/// de control y sin "/" (no es un camino), UTF-8.
pub fn nombre_valido(n: &[u8]) -> bool {
    !n.is_empty()
        && n.len() <= MAX_NOMBRE
        && core::str::from_utf8(n).is_ok()
        && n.iter().all(|&c| c > b' ' && c != 0x7f && c != b'/')
        && core::str::from_utf8(n).is_ok_and(|s| !s.chars().any(char::is_control))
}

/// Una línea del fichero: `programa permiso` (con `uid`, `programa permiso uid`), con su salto, en `sal`. 0 si un nombre
/// no vale o no cabe.
pub fn escribir_linea(programa: &[u8], permiso: &[u8], uid: Option<u32>, sal: &mut [u8]) -> usize {
    if !nombre_valido(programa) || !nombre_valido(permiso) {
        return 0;
    }
    let mut num = [0u8; 10];
    let mut k = num.len();
    if let Some(mut u) = uid {
        loop {
            k -= 1;
            num[k] = b'0' + (u % 10) as u8;
            u /= 10;
            if u == 0 {
                break;
            }
        }
    }
    let partes: [&[u8]; 6] = [programa, b" ", permiso, if uid.is_some() { b" " } else { b"" }, &num[k..], b"\n"];
    let largo: usize = partes.iter().map(|p| p.len()).sum();
    if largo > sal.len() {
        return 0;
    }
    let mut o = 0;
    for p in partes {
        sal[o..o + p.len()].copy_from_slice(p);
        o += p.len();
    }
    o
}

/// Las líneas que valen del fichero, en orden: (programa, permiso, usuario si lo lleva). Lo que no se entiende (una
/// línea con más campos, un nombre que no vale, un usuario que no es un número) se salta; los comentarios ("#") y las
/// líneas vacías, también. Solo los primeros `MAX_FICHERO` bytes.
pub fn lineas(texto: &[u8]) -> impl Iterator<Item = (&[u8], &[u8], Option<u32>)> {
    texto[..texto.len().min(MAX_FICHERO)].split(|&c| c == b'\n').filter_map(|l| {
        let l = l.strip_suffix(b"\r").unwrap_or(l);
        if l.is_empty() || l[0] == b'#' {
            return None;
        }
        let mut p = l.split(|&c| c == b' ').filter(|x| !x.is_empty());
        let (programa, permiso) = (p.next()?, p.next()?);
        let uid = match p.next() {
            None => None,
            Some(u) => Some(core::str::from_utf8(u).ok().filter(|u| u.bytes().all(|c| c.is_ascii_digit()))?.parse::<u32>().ok()?),
        };
        if p.next().is_some() || !nombre_valido(programa) || !nombre_valido(permiso) {
            return None;
        }
        Some((programa, permiso, uid))
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn f(p: &str) -> String {
        format!("{}", frase(p))
    }

    #[test]
    fn frases() {
        assert_eq!(f("red"), "use the network");
        assert_eq!(f("plazo"), "get priority so that the sound does not cut out");
        assert_eq!(f("arexx:Tachyon"), "send commands to Tachyon");
        assert_eq!(f("ejec:actualiza"), "let the Amiga program \"actualiza\" change executable programs");
        assert_eq!(f("disco:x"), "let the Amiga program \"x\" change boot blocks of disk images");
        assert_eq!(f("raro"), "use \"raro\"");
        assert_eq!(f("arexx:"), "use \"arexx:\"");
        assert_eq!(f("ejec:"), "use \"ejec:\"");
        // Lo de fuera, sin letras de control.
        assert_eq!(f("arexx:a\x1b[2Jb"), "send commands to a?[2Jb");
        // Traducida, con el nombre en su hueco.
        fn es(n: u32, s: &'static str) -> &'static str {
            match n {
                2001 => "usar la red",
                2023 => "dar órdenes a {}",
                _ => s,
            }
        }
        assert_eq!(format!("{}", frase("red").traducida(es)), "usar la red");
        assert_eq!(format!("{}", frase("arexx:Tachyon").traducida(es)), "dar órdenes a Tachyon");
        assert_eq!(format!("{}", frase("camara").traducida(es)), "use the camera");
        // Cada permiso de la tabla de S6b tiene la suya, y ninguna enseña el nombre interno.
        for (n, t) in FRASES {
            assert!(!f(n).contains(&format!("\"{n}\"")) || *n == "eco", "{n}: {t:?}");
        }
    }

    #[test]
    fn ida_y_vuelta() {
        let mut b = [0u8; 64];
        let n = escribir_linea(b"pide", b"eco", None, &mut b);
        assert_eq!(&b[..n], b"pide eco\n");
        let n2 = escribir_linea(b"caja-linux", b"maquinas", Some(1), &mut b[n..]);
        let texto = [CABECERA.as_bytes(), &b[..n + n2]].concat();
        let v: Vec<_> = lineas(&texto).collect();
        assert_eq!(v, vec![(&b"pide"[..], &b"eco"[..], None), (&b"caja-linux"[..], &b"maquinas"[..], Some(1))]);
    }

    #[test]
    fn lo_hostil() {
        let mut b = [0u8; 64];
        // Nombres que no valen no se escriben.
        for (p, s) in [(&b""[..], &b"eco"[..]), (b"a b", b"eco"), (b"pide", b"e\nco"), (b"../x", b"eco"), (&[b'x'; 17], b"eco"), (b"p", b"\xff")] {
            assert_eq!(escribir_linea(p, s, None, &mut b), 0, "{p:?} {s:?}");
        }
        // No cabe: nada.
        assert_eq!(escribir_linea(b"pide", b"eco", Some(4_000_000_000), &mut b[..10]), 0);
        // Lo que no se entiende se salta; lo demás se lee.
        let texto = b"# comentario\n\npide eco\npide eco extra 1\npide\n uno dos\nx\x1by eco\npide red -1\npide red 99999999999\ncaja-linux maquinas 1\r\n";
        let v: Vec<_> = lineas(texto).collect();
        assert_eq!(v, vec![(&b"pide"[..], &b"eco"[..], None), (&b"uno"[..], &b"dos"[..], None), (&b"caja-linux"[..], &b"maquinas"[..], Some(1))]);
        // Un fichero enorme: solo se mira el principio.
        let grande = b"pide eco\n".repeat(10_000);
        assert_eq!(lineas(&grande).count(), MAX_FICHERO / 9);
        // Basura al azar: nunca un nombre que no vale.
        let mut x = 0x9e37_79b9u32;
        let mut basura = vec![0u8; 20_000];
        for c in basura.iter_mut() {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            *c = if x % 7 == 0 { b'\n' } else if x % 5 == 0 { b' ' } else { x as u8 };
        }
        for (p, s, _) in lineas(&basura) {
            assert!(nombre_valido(p) && nombre_valido(s));
        }
    }
}
