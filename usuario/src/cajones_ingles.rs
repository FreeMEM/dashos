//! S53, fase 2, paso 6a: los cajones del `Home:` de cada persona con los nombres de antes (`Música`, `Fondos`...), que
//! `sesiones` pasa al nombre nuevo al entrar ella (con `VOL_MUDAR` del servicio de archivos). Si está el viejo y no el
//! nuevo, el viejo cambia de nombre con todo lo que tenga; si están los dos, no se toca nada y se dice; nunca se borra
//! nada. La tabla, en `docs/diseño/S53-todo-en-ingles.md`.
//!
//! Los nombres van en UTF-8 compuesto (NFC: `ú` es un solo carácter), como los escribe DashOS en el disco.
//!
//! Sin dependencias (ni `alloc`): se prueba en el PC con `rustc --edition 2024 --test usuario/src/cajones_ingles.rs`.

/// Los cajones del `Home:` de la persona: (antes, ahora), desde la raíz de su volumen. Los dos de cada par, en el mismo
/// cajón padre (solo cambia la última parte).
/// Van por orden: `.Trash/archivos` se mira después de pasar `.Papelera`.
pub const HOME: [(&str, &str); 8] = [
    ("Música", "Music"),
    ("Imágenes", "Pictures"),
    ("Descargas", "Downloads"),
    (".Papelera", ".Trash"),
    (".Trash/archivos", ".Trash/files"),
    ("Fondos", "Wallpapers"),
    ("Iconos", "Icons"),
    ("S/Shell-Complementos", "S/Shell-Plugins"),
];

/// Lo que hay que hacer con un par, según lo que hay en el disco.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Paso {
    /// No está el viejo: nada que pasar.
    Nada,
    /// Está el viejo (un cajón) y no el nuevo: el viejo pasa a llamarse como el nuevo.
    Renombrar,
    /// Están los dos: no se mezclan; se queda como está y se dice.
    LosDos,
    /// El viejo es un fichero, no un cajón: no se toca.
    NoEsCajon,
}

/// Qué hacer: `viejo` es `None` si no está, `Some(true)` si es un cajón y `Some(false)` si es un fichero.
pub fn paso(viejo: Option<bool>, nuevo_esta: bool) -> Paso {
    match (viejo, nuevo_esta) {
        (None, _) => Paso::Nada,
        (Some(_), true) => Paso::LosDos,
        (Some(false), false) => Paso::NoEsCajon,
        (Some(true), false) => Paso::Renombrar,
    }
}

/// Una parte de un camino que vale: no vacía, de hasta 64 bytes, sin `.` ni `..`, sin `:`, `\` ni caracteres de control.
fn parte_vale(p: &str) -> bool {
    !p.is_empty() && p.len() <= 64 && p != "." && p != ".." && !p.chars().any(|c| c == ':' || c == '\\' || c.is_control())
}

/// Un par (viejo, nuevo) partido en (padre, última parte del viejo, del nuevo). El padre (vacío: la raíz) tiene que
/// ser el mismo en los dos, y las dos últimas partes, distintas. `None` si no vale (caminos raros, padres distintos,
/// más de cuatro partes).
pub fn partes<'a>(viejo: &'a str, nuevo: &'a str) -> Option<(&'a str, &'a str, &'a str)> {
    let (pv, hv) = viejo.rsplit_once('/').unwrap_or(("", viejo));
    let (pn, hn) = nuevo.rsplit_once('/').unwrap_or(("", nuevo));
    // Con `/`, el padre no puede ser vacío (`/x`); y como mucho tres partes (cuatro con la última).
    let padre_vale = if viejo.contains('/') { pv.split('/').count() <= 3 && pv.split('/').all(parte_vale) } else { true };
    (pv == pn && padre_vale && parte_vale(hv) && parte_vale(hn) && hv != hn).then_some((pv, hv, hn))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_tabla_vale() {
        for (v, n) in HOME {
            assert!(partes(v, n).is_some(), "{} → {}", v, n);
            // Lo nuevo, en inglés y en ASCII; ningún nombre nuevo es viejo de otro (no se encadenan).
            assert!(n.is_ascii(), "{}", n);
            assert!(!HOME.iter().any(|(v2, _)| v2 == &n), "{}", n);
        }
        // Sin repetidos.
        for (i, (v, n)) in HOME.iter().enumerate() {
            assert!(!HOME[i + 1..].iter().any(|(v2, n2)| v2 == v || n2 == n));
        }
    }

    #[test]
    fn acentos_compuestos() {
        // `Música` con `ú` de un carácter (U+00FA, C3 BA en UTF-8), no `u` y el acento suelto (U+0301).
        assert_eq!(HOME[0].0.as_bytes(), b"M\xc3\xbasica");
        assert_eq!(HOME[1].0.as_bytes(), b"Im\xc3\xa1genes");
        assert!(!HOME.iter().any(|(v, _)| v.contains('\u{301}')));
    }

    #[test]
    fn partir() {
        assert_eq!(partes("Música", "Music"), Some(("", "Música", "Music")));
        assert_eq!(partes("S/Shell-Complementos", "S/Shell-Plugins"), Some(("S", "Shell-Complementos", "Shell-Plugins")));
        assert_eq!(partes("a/b/c/x", "a/b/c/y"), Some(("a/b/c", "x", "y")));
    }

    #[test]
    fn hostiles() {
        for (v, n) in [
            ("", "x"),
            ("x", ""),
            ("x", "x"),
            ("S/x", "T/y"),
            ("S/x", "y"),
            ("x", "S/y"),
            ("..", "x"),
            ("x", ".."),
            ("../x", "../y"),
            ("./x", "./y"),
            ("a//x", "a//y"),
            ("/x", "/y"),
            ("x/", "y/"),
            ("Vol:x", "Vol:y"),
            ("a\\x", "a\\y"),
            ("x\n", "y"),
            ("a/b/c/d/x", "a/b/c/d/y"),
        ] {
            assert_eq!(partes(v, n), None, "{:?} → {:?}", v, n);
        }
        let largo = "x".repeat(65);
        assert_eq!(partes(&largo, "y"), None);
        assert_eq!(partes("y", &largo), None);
    }

    #[test]
    fn que_hacer() {
        assert_eq!(paso(None, false), Paso::Nada);
        assert_eq!(paso(None, true), Paso::Nada);
        assert_eq!(paso(Some(true), false), Paso::Renombrar);
        assert_eq!(paso(Some(true), true), Paso::LosDos);
        assert_eq!(paso(Some(false), true), Paso::LosDos);
        assert_eq!(paso(Some(false), false), Paso::NoEsCajon);
    }
}
