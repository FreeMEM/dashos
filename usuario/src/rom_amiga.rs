//! M7 (`docs/CHIPS_LOOP.md`): la ROM de la máquina entera de la caja Amiga, elegida en Ajustes (lo pidió el usuario,
//! 2026-11-29). El ajuste es texto (S36, regla 1): `ENVARC:Amiga/machine`, en el formato de `kit::idioma::texto`:
//!
//! ```text
//! # The ROM of the whole machine of the Amiga box (Settings > Amiga Box). This file rules.
//! kickstart = Home:Amiga/ROM/kick40068.A1200
//! ```
//!
//! S53, paso 4: antes se llamaba `Amiga/maquina` (la clave y los valores no cambian). La máquina lo lee de `ENVARC:`,
//! que no pasa por la traducción de `ajustes_ingles` (esa va a `ENV:`): si no está con el nombre nuevo, lo busca con el
//! de antes (`FICHERO_ANTES`), hasta que la persona lo guarde de nuevo.
//!
//! Sin `kickstart` (o vacío, o `aros`), la ROM de AROS, la libre, la que lleva la imagen. La ROM no se copia ni se mira
//! por dentro (`AGENTS.md`, regla 2): solo se comprueba que mide 256 KB, 512 KB o 1 MB.
//!
//! Lo escribe el centro de control (`usuario/src/bin/centro.rs`) y lo lee la máquina al arrancar
//! (`caja/pegamento/src/maquina_rom.rs`). Sin nada de `dashos`: entra por pares (clave, valor). Se prueba en el PC con
//! `rustc --edition 2024 --test usuario/src/rom_amiga.rs`.

extern crate alloc;

use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// El fichero, dentro de `ENVARC:` (y de `ENV:`); y el de antes de S53, que la máquina aún lee si no está el nuevo.
pub const FICHERO: &str = "Amiga/machine";
pub const FICHERO_ANTES: &str = "Amiga/maquina";
/// La clave del camino de la ROM.
pub const CLAVE: &str = "kickstart";
/// El cajón donde Ajustes busca las ROM: lo que enseña "Elegir ROM...".
pub const CAJON: &str = "Home:Amiga/ROM";
/// Lo más que mide un camino (lo que cabe en el nombre de una petición del servicio de archivos, con el volumen).
pub const MAX_CAMINO: usize = 200;

/// La cabecera del fichero (comentarios).
pub const CABECERA: &str = "The ROM of the whole machine of the Amiga box (Settings > Amiga Box). This file rules; editing it by hand is the same.\n\
kickstart: the path of the ROM (your own Kickstart: 256 KB, 512 KB or 1 MB). Without it, or with \"aros\", the AROS ROM, the free one.";

/// Lo que dice el ajuste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Eleccion {
    /// La de AROS, la de la imagen (lo de serie).
    Aros,
    /// Una ROM propia, por su camino (`Home:Amiga/ROM/kick40068.A1200`).
    Rom(String),
}

/// Lo que no se entendió del fichero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problema {
    Desconocida(String),
    /// El camino no vale (sin volumen, con `..`, con letras de control o largo): queda AROS.
    CaminoMalo(String),
}

impl Problema {
    pub fn texto(&self) -> String {
        match self {
            Problema::Desconocida(c) => alloc::format!("{}: no es ningún ajuste", c),
            Problema::CaminoMalo(c) => alloc::format!("kickstart = {:?}: no es un camino que valga; queda la de AROS", c),
        }
    }
}

/// Si una ROM de `largo` bytes vale: 256 KB, 512 KB o 1 MB (la principal y la de extensión juntas, la extensión
/// primero, como la de AROS de la imagen).
pub fn largo_valido(largo: u64) -> bool {
    largo == 256 << 10 || largo == 512 << 10 || largo == 1 << 20
}

/// Si `c` vale como camino de una ROM: `Volumen:cajones/fichero`, con un nombre de volumen o asignación delante y un
/// fichero detrás; sin partes vacías, sin "." ni "..", sin '/' al principio y sin letras de control.
pub fn camino_valido(c: &str) -> bool {
    let Some((volumen, resto)) = c.split_once(':') else { return false };
    !volumen.is_empty()
        && c.len() <= MAX_CAMINO
        && volumen.bytes().all(|b| b > b' ' && b != 0x7f && !b"/=,*@".contains(&b))
        && !resto.is_empty()
        && resto.split('/').all(|p| !p.is_empty() && p != "." && p != ".." && !p.contains(':'))
        && !c.chars().any(char::is_control)
}

/// La elección de los pares (clave, valor) del fichero. Las claves no distinguen mayúsculas.
pub fn de_pares<'a>(pares: impl IntoIterator<Item = (&'a str, &'a str)>) -> (Eleccion, Vec<Problema>) {
    let mut e = Eleccion::Aros;
    let mut p = Vec::new();
    let mut vista = false;
    for (clave, v) in pares {
        let v = v.trim();
        if !clave.eq_ignore_ascii_case(CLAVE) {
            p.push(Problema::Desconocida(clave.to_string()));
            continue;
        }
        // La primera vale (la de `kit::idioma::texto`).
        if vista {
            continue;
        }
        vista = true;
        if v.is_empty() || v.eq_ignore_ascii_case("aros") {
            e = Eleccion::Aros;
        } else if camino_valido(v) {
            e = Eleccion::Rom(v.to_string());
        } else {
            p.push(Problema::CaminoMalo(v.to_string()));
        }
    }
    (e, p)
}

/// Lo que se escribe para la elección: el valor de `kickstart`, o nada (se quita la clave: sin ajuste, AROS).
pub fn valor(e: &Eleccion) -> Option<&str> {
    match e {
        Eleccion::Aros => None,
        Eleccion::Rom(c) => Some(c.as_str()),
    }
}

/// El camino de un fichero de `CAJON`.
pub fn camino_en_cajon(nombre: &str) -> String {
    alloc::format!("{}/{}", CAJON, nombre)
}

/// Un tamaño en KB, como lo enseñan Ajustes y la máquina ("512 KB", "1 MB", "3 KB").
pub fn tamano_visible(largo: u64) -> String {
    if largo == 1 << 20 { String::from("1 MB") } else { alloc::format!("{} KB", largo.div_ceil(1024)) }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn pares(t: &[(&'static str, &'static str)]) -> (Eleccion, Vec<Problema>) {
        de_pares(t.iter().copied())
    }

    #[test]
    fn de_serie_aros() {
        assert_eq!(pares(&[]).0, Eleccion::Aros);
        assert_eq!(pares(&[("kickstart", "")]).0, Eleccion::Aros);
        assert_eq!(pares(&[("Kickstart", "AROS")]).0, Eleccion::Aros);
        assert!(pares(&[("kickstart", "aros")]).1.is_empty());
    }

    #[test]
    fn una_rom() {
        let (e, p) = pares(&[("kickstart", "  Home:Amiga/ROM/kick40068.A1200 ")]);
        assert_eq!(e, Eleccion::Rom("Home:Amiga/ROM/kick40068.A1200".into()));
        assert!(p.is_empty());
        assert_eq!(valor(&e), Some("Home:Amiga/ROM/kick40068.A1200"));
        assert_eq!(valor(&Eleccion::Aros), None);
        // La primera vale; una clave que no es, se dice.
        let (e, p) = pares(&[("kickstart", "SYS:a.rom"), ("kickstart", "Home:b.rom"), ("raro", "1")]);
        assert_eq!(e, Eleccion::Rom("SYS:a.rom".into()));
        assert_eq!(p, alloc::vec![Problema::Desconocida("raro".into())]);
    }

    #[test]
    fn caminos_que_no_valen() {
        for c in ["kick.rom", ":kick.rom", "Home:", "Home:/kick.rom", "Home:a//b", "Home:../x", "Home:a/./b", "Ho me:x",
                  "Home:a:b", "Home:a\nb", "Ho/me:x", "Home:x/"] {
            assert!(!camino_valido(c), "{:?}", c);
            let (e, p) = pares(&[("kickstart", c)]);
            if !c.trim().is_empty() {
                assert_eq!(e, Eleccion::Aros, "{:?}", c);
                assert_eq!(p.len(), 1, "{:?}", c);
            }
        }
        assert!(camino_valido("Home:Amiga/ROM/kick 3.1 (A500).rom"));
        assert!(camino_valido("SYS:x"));
        assert!(!camino_valido(&alloc::format!("Home:{}", "x".repeat(MAX_CAMINO))));
    }

    #[test]
    fn largos() {
        assert!(largo_valido(262_144) && largo_valido(524_288) && largo_valido(1_048_576));
        for l in [0, 960, 262_143, 262_145, 786_432, 2 << 20] {
            assert!(!largo_valido(l));
        }
        assert_eq!(tamano_visible(1 << 20), "1 MB");
        assert_eq!(tamano_visible(512 << 10), "512 KB");
        assert_eq!(tamano_visible(960), "1 KB");
        assert_eq!(camino_en_cajon("ventana.rom"), "Home:Amiga/ROM/ventana.rom");
    }
}
