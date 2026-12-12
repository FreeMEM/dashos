//! S53, fase 2, paso 6a: los cajones del `Home:` de cada persona con los nombres de antes (`Música`, `Fondos`...), que
//! `sesiones` pasa al nombre nuevo al entrar ella (con `VOL_MUDAR` del servicio de archivos). Si está el viejo y no el
//! nuevo, el viejo cambia de nombre con todo lo que tenga; si están los dos, no se toca nada y se dice; nunca se borra
//! nada. La tabla, en `docs/diseño/S53-todo-en-ingles.md`.
//!
//! Paso 6b: los del disco del sistema (`Estado` y lo de dentro, `Paquetes`), que pasa el servicio de archivos al
//! montar el disco, antes de atender a nadie (`SISTEMA`); `Prefs/Permisos` y `Paquetes` en el `Home:`; y los caminos guardados en las asignaciones de Paq (`CAMINOS`).
//!
//! Los nombres van en UTF-8 compuesto (NFC: `ú` es un solo carácter), como los escribe DashOS en el disco.
//!
//! Sin dependencias (ni `alloc`): se prueba en el PC con `rustc --edition 2024 --test usuario/src/cajones_ingles.rs`.

/// Los cajones del `Home:` de la persona: (antes, ahora), desde la raíz de su volumen. Los dos de cada par, en el mismo
/// cajón padre (solo cambia la última parte).
/// Van por orden: `.Trash/archivos` se mira después de pasar `.Papelera`.
pub const HOME: [(&str, &str); 14] = [
    ("Música", "Music"),
    ("Imágenes", "Pictures"),
    ("Descargas", "Downloads"),
    (".Papelera", ".Trash"),
    (".Trash/archivos", ".Trash/files"),
    ("Fondos", "Wallpapers"),
    ("Iconos", "Icons"),
    ("S/Shell-Complementos", "S/Shell-Plugins"),
    // Paso 6b: lo concedido a sus programas (`permisos_texto`) y lo que instaló para ella (S49).
    ("Prefs/Permisos", "Prefs/Permissions"),
    ("Paquetes", "Packages"),
    // Las carpetas de usuario de la caja Linux (xdg-user-dirs, `tools/caja_linux_invitado.py`), que se quedaron en
    // castellano junto a `Downloads` (pruebas de uso, vuelta 14: el cuadro de guardar de LibreOffice mezclaba idiomas).
    ("Linux/Documentos", "Linux/Documents"),
    ("Linux/Música", "Linux/Music"),
    ("Linux/Imágenes", "Linux/Pictures"),
    ("Linux/Vídeos", "Linux/Videos"),
];

/// Paso 6b: los cajones del disco del sistema (desde su raíz, `SYS:`) que se escriben en uso y no rehace la imagen. Los
/// pasa el servicio de archivos al montar el disco, antes de atender a nadie: `inicio` da raíces como
/// `State/Services/<servicio>` y `Packages` a la vez que lanza los servicios, y tienen que estar ya.
/// Van por orden: lo de dentro de `State` se mira después de pasar `Estado`.
pub const SISTEMA: [(&str, &str); 6] = [
    ("Estado", "State"),
    ("State/Cuentas", "State/Accounts"),
    ("State/Registros", "State/Logs"),
    ("State/Servicios", "State/Services"),
    ("State/Prefs/Permisos", "State/Prefs/Permissions"),
    // Lo instalado con Paq para todos (`Packages:`).
    ("Paquetes", "Packages"),
];

/// Paso 6b, "leer los dos": el comienzo de un camino guardado con el volumen o el cajón de antes, y el de ahora. Son
/// los destinos de las asignaciones que escribe Paq (`Packages:Paq/Asignaciones`, `NOMBRE=Paquetes:Saludo`), que siguen
/// con el nombre de antes hasta que Paq las vuelve a escribir. Los dos de cada par miden lo mismo: se cambia en el sitio.
pub const CAMINOS: [(&[u8], &[u8]); 2] = [(b"Paquetes:", b"Packages:"), (b"Home:Paquetes/", b"Home:Packages/")];

/// Una línea `NOMBRE=destino` con el destino al día (`CAMINOS`), cambiada en el sitio. Lo demás (el nombre, una línea
/// sin `=`, un destino que no empieza por uno de antes) se queda igual. Devuelve si cambió.
pub fn asignacion_al_dia(l: &mut [u8]) -> bool {
    let Some(i) = l.iter().position(|&c| c == b'=') else { return false };
    let destino = &mut l[i + 1..];
    for (antes, ahora) in CAMINOS {
        if destino.starts_with(antes) {
            destino[..ahora.len()].copy_from_slice(ahora);
            return true;
        }
    }
    false
}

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

    fn tabla_vale(t: &[(&str, &str)]) {
        for (i, &(v, n)) in t.iter().enumerate() {
            assert!(partes(v, n).is_some(), "{} → {}", v, n);
            // Lo nuevo, en inglés y en ASCII; ningún nombre nuevo es viejo de otro (no se encadenan).
            assert!(n.is_ascii(), "{}", n);
            assert!(!t.iter().any(|(v2, _)| v2 == &n), "{}", n);
            // Si el padre es el nuevo de otro par (`State/Cuentas`, tras `Estado`), ese va antes.
            let padre = v.rsplit_once('/').map_or("", |x| x.0);
            for (j, &(v2, n2)) in t.iter().enumerate() {
                if padre == n2 || padre.starts_with(&format!("{}/", n2)) {
                    assert!(j < i, "{} antes que {}", v2, v);
                }
            }
        }
        // Sin repetidos.
        for (i, (v, n)) in t.iter().enumerate() {
            assert!(!t[i + 1..].iter().any(|(v2, n2)| v2 == v || n2 == n));
        }
    }

    #[test]
    fn la_tabla_vale() {
        tabla_vale(&HOME);
        tabla_vale(&SISTEMA);
    }

    #[test]
    fn la_del_sistema() {
        // Primero `Estado`, y lo de dentro ya con el nombre nuevo del padre.
        assert_eq!(SISTEMA[0], ("Estado", "State"));
        for (v, n) in &SISTEMA[1..5] {
            assert!(v.starts_with("State/") && n.starts_with("State/"), "{} → {}", v, n);
        }
        assert_eq!(partes(SISTEMA[4].0, SISTEMA[4].1), Some(("State/Prefs", "Permisos", "Permissions")));
        // Ningún camino viejo nombra `Estado` por dentro: no se encuentra tras pasar el padre.
        assert!(!SISTEMA[1..].iter().any(|(v, _)| v.starts_with("Estado")));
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
    fn caminos_al_dia() {
        for (antes, ahora) in CAMINOS {
            assert_eq!(antes.len(), ahora.len());
        }
        let al_dia = |l: &[u8]| {
            let mut v = l.to_vec();
            let cambio = asignacion_al_dia(&mut v);
            (v, cambio)
        };
        assert_eq!(al_dia(b"SALUDO=Paquetes:Saludo"), (b"SALUDO=Packages:Saludo".to_vec(), true));
        assert_eq!(al_dia(b"MUI=Paquetes:MUI/Libs"), (b"MUI=Packages:MUI/Libs".to_vec(), true));
        assert_eq!(al_dia(b"MIO=Home:Paquetes/Mio"), (b"MIO=Home:Packages/Mio".to_vec(), true));
        assert_eq!(al_dia(b"X=Paquetes:"), (b"X=Packages:".to_vec(), true));
        // Lo de ahora, lo que no es de antes y lo que no es una asignación, igual.
        for igual in [&b"SALUDO=Packages:Saludo"[..], b"MIO=Home:Packages/Mio", b"X=SYS:Paquetes", b"X=Home:Paquetes", b"Paquetes=SYS:C",
            b"X=Paquetes", b"Paquetes:Saludo", b"", b"=", b"X=paquetes:x", b"X= Paquetes:x", b"# Paquetes:"] {
            assert_eq!(al_dia(igual), (igual.to_vec(), false), "{:?}", core::str::from_utf8(igual));
        }
        // Solo el destino, aunque el nombre se parezca.
        assert_eq!(al_dia(b"Paquetes:=Paquetes:x"), (b"Paquetes:=Packages:x".to_vec(), true));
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
