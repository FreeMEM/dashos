//! S54 (`docs/diseño/S54-opciones-gnu.md`; lo pidió el usuario): las opciones al estilo GNU de las órdenes propias de
//! DashOS (las de AmigaDOS siguen con su plantilla de `ReadArgs`). Cada orden tiene una tabla con sus opciones y, si
//! las tiene, sus subórdenes (`paq install`); de la misma tabla salen el reparto de la línea y la ayuda.
//!
//! La forma, la de `getopt_long`:
//!
//! - Corta: `-q`; varias juntas: `-qy`; con valor: `-o fichero` o `-ofichero`.
//! - Larga: `--quiet`; con valor: `--output fichero` o `--output=fichero`. Se puede acortar mientras no sea ambigua
//!   (`--qui`); el nombre entero gana siempre a un trozo de otro.
//! - `--` acaba las opciones: lo de detrás son argumentos aunque empiecen por `-`. Un `-` solo es un argumento.
//! - Opciones y argumentos pueden ir mezclados, como en GNU.
//! - Todas tienen `-h`/`--help` y `--version`, sin ponerlas en la tabla.
//!
//! Sin nada del sistema: se prueba en el PC con `rustc --edition 2024 --test ordenes/src/opciones.rs`.

#[cfg(test)]
extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Una opción de la tabla.
#[derive(Clone, Copy, Debug)]
pub struct Opcion {
    /// La corta (`'q'` para `-q`), si tiene.
    pub corta: Option<char>,
    /// La larga, sin los guiones (`"quiet"`).
    pub larga: &'static str,
    /// Si lleva valor, cómo se llama en la ayuda (`"FICHERO"`); si no, vacío.
    pub valor: &'static str,
    /// Lo que hace, en una frase corta (para la ayuda).
    pub ayuda: &'static str,
}

/// Una suborden (`install` en `paq install`).
#[derive(Clone, Copy, Debug)]
pub struct Suborden {
    pub nombre: &'static str,
    /// Otros nombres que valen (atajos).
    pub alias: &'static [&'static str],
    /// Lo que va detrás, para la ayuda (`"<nombres...>"`); vacío si nada.
    pub args: &'static str,
    pub ayuda: &'static str,
}

/// Lo que sabe una orden de sí misma.
#[derive(Clone, Copy, Debug)]
pub struct Tabla {
    /// El nombre, como se escribe en la ayuda (`"paq"`).
    pub orden: &'static str,
    /// Lo que va tras el nombre en la línea de uso (`"<orden> [opciones] [nombres...]"`).
    pub uso: &'static str,
    /// Una frase que dice qué es.
    pub resumen: &'static str,
    pub subordenes: &'static [Suborden],
    pub opciones: &'static [Opcion],
}

/// Las que tienen todas.
const AYUDA: Opcion = Opcion { corta: Some('h'), larga: "help", valor: "", ayuda: "enseña esta ayuda y acaba" };
const VERSION: Opcion = Opcion { corta: None, larga: "version", valor: "", ayuda: "dice la versión y acaba" };

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Una opción que no está en la tabla, como se escribió (`--x`, `-x`).
    Desconocida(String),
    /// Una opción que necesita valor y no lo tiene.
    FaltaValor(String),
    /// Un valor pegado (`--quiet=sí`) a una opción que no lleva.
    SobraValor(String),
    /// Un trozo de larga que es el principio de varias: lo escrito y cuáles.
    Ambigua(String, Vec<&'static str>),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self {
            Error::Desconocida(o) => write!(f, "opción desconocida: {}", o),
            Error::FaltaValor(o) => write!(f, "a la opción {} le falta su valor", o),
            Error::SobraValor(o) => write!(f, "la opción {} no lleva valor", o),
            Error::Ambigua(o, v) => {
                write!(f, "la opción {} es ambigua; puede ser", o)?;
                for (i, x) in v.iter().enumerate() {
                    write!(f, "{} --{}", if i == 0 { "" } else { "," }, x)?;
                }
                Ok(())
            }
        }
    }
}

/// La línea ya repartida.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Leido {
    /// Las opciones que se dieron, en orden: su nombre largo y su valor (si lleva).
    pub opciones: Vec<(&'static str, Option<String>)>,
    /// Los argumentos, en orden (con la suborden, si la hay, la primera).
    pub args: Vec<String>,
    /// Si se pidió `-h`/`--help`.
    pub ayuda: bool,
    /// Si se pidió `--version`.
    pub version: bool,
}

impl Leido {
    /// Si se dio la opción `larga`.
    pub fn si(&self, larga: &str) -> bool {
        self.opciones.iter().any(|(n, _)| *n == larga)
    }

    /// El valor de la opción `larga` (si se dio varias veces, el último, como en GNU).
    pub fn valor(&self, larga: &str) -> Option<&str> {
        self.opciones.iter().rev().find(|(n, _)| *n == larga).and_then(|(_, v)| v.as_deref())
    }

    /// Todos los valores de `larga`, en orden.
    pub fn valores(&self, larga: &str) -> Vec<&str> {
        self.opciones.iter().filter(|(n, _)| *n == larga).filter_map(|(_, v)| v.as_deref()).collect()
    }
}

fn todas(tabla: &[Opcion]) -> impl Iterator<Item = &Opcion> {
    tabla.iter().chain([&AYUDA, &VERSION])
}

/// La larga que es `nombre`: entera, o el principio de una sola.
fn buscar_larga<'a>(tabla: &'a [Opcion], nombre: &str) -> Result<&'a Opcion, Error> {
    if let Some(o) = todas(tabla).find(|o| o.larga == nombre) {
        return Ok(o);
    }
    let v: Vec<&Opcion> = if nombre.is_empty() { Vec::new() } else { todas(tabla).filter(|o| o.larga.starts_with(nombre)).collect() };
    match v.len() {
        0 => Err(Error::Desconocida(format!("--{}", nombre))),
        1 => Ok(v[0]),
        _ => Err(Error::Ambigua(format!("--{}", nombre), v.iter().map(|o| o.larga).collect())),
    }
}

fn apuntar(l: &mut Leido, o: &Opcion, valor: Option<String>) {
    match o.larga {
        "help" => l.ayuda = true,
        "version" => l.version = true,
        n => l.opciones.push((n, valor)),
    }
}

/// Reparte `palabras` (la línea ya partida, sin comillas) con las opciones de `tabla`.
pub fn leer(tabla: &[Opcion], palabras: &[String]) -> Result<Leido, Error> {
    let mut l = Leido::default();
    let mut i = 0;
    let mut sin_opciones = false;
    while i < palabras.len() {
        let w = &palabras[i];
        i += 1;
        if sin_opciones || w == "-" || !w.starts_with('-') {
            l.args.push(w.clone());
        } else if w == "--" {
            sin_opciones = true;
        } else if let Some(resto) = w.strip_prefix("--") {
            let (nombre, pegado) = match resto.split_once('=') {
                Some((n, v)) => (n, Some(String::from(v))),
                None => (resto, None),
            };
            let o = buscar_larga(tabla, nombre)?;
            let valor = if o.valor.is_empty() {
                if pegado.is_some() {
                    return Err(Error::SobraValor(format!("--{}", o.larga)));
                }
                None
            } else if pegado.is_some() {
                pegado
            } else if i < palabras.len() {
                i += 1;
                Some(palabras[i - 1].clone())
            } else {
                return Err(Error::FaltaValor(format!("--{}", o.larga)));
            };
            apuntar(&mut l, o, valor);
        } else {
            // Cortas, una o varias juntas; la que lleva valor se queda con lo que siga (o con la palabra de detrás).
            let letras = &w[1..];
            for (k, c) in letras.char_indices() {
                let Some(o) = todas(tabla).find(|o| o.corta == Some(c)) else {
                    return Err(Error::Desconocida(format!("-{}", c)));
                };
                if o.valor.is_empty() {
                    apuntar(&mut l, o, None);
                    continue;
                }
                let detras = &letras[k + c.len_utf8()..];
                let valor = if !detras.is_empty() {
                    String::from(detras)
                } else if i < palabras.len() {
                    i += 1;
                    palabras[i - 1].clone()
                } else {
                    return Err(Error::FaltaValor(format!("-{}", c)));
                };
                apuntar(&mut l, o, Some(valor));
                break;
            }
        }
    }
    Ok(l)
}

/// La suborden que es `palabra` (su nombre o un alias, sin distinguir mayúsculas, como las órdenes de DashOS).
pub fn suborden<'a>(tabla: &'a Tabla, palabra: &str) -> Option<&'a Suborden> {
    tabla.subordenes.iter().find(|s| s.nombre.eq_ignore_ascii_case(palabra) || s.alias.iter().any(|a| a.eq_ignore_ascii_case(palabra)))
}

/// La ayuda, como la de GNU: el uso, la frase, las subórdenes y las opciones, cada una con la suya.
pub fn ayuda(t: &Tabla) -> String {
    let mut s = format!("Uso: {} {}\n{}\n", t.orden, t.uso, t.resumen);
    if !t.subordenes.is_empty() {
        let izq: Vec<String> = t
            .subordenes
            .iter()
            .map(|x| {
                let mut n = String::from(x.nombre);
                for a in x.alias {
                    n.push_str(", ");
                    n.push_str(a);
                }
                if !x.args.is_empty() {
                    n.push(' ');
                    n.push_str(x.args);
                }
                n
            })
            .collect();
        columnas(&mut s, "\nÓrdenes:\n", &izq, t.subordenes.iter().map(|x| x.ayuda));
    }
    let izq: Vec<String> = todas(t.opciones)
        .map(|o| {
            let mut n = match o.corta {
                Some(c) => format!("-{}, --{}", c, o.larga),
                None => format!("    --{}", o.larga),
            };
            if !o.valor.is_empty() {
                n.push('=');
                n.push_str(o.valor);
            }
            n
        })
        .collect();
    columnas(&mut s, "\nOpciones:\n", &izq, todas(t.opciones).map(|o| o.ayuda));
    s
}

fn columnas<'a>(s: &mut String, titulo: &str, izq: &[String], der: impl Iterator<Item = &'a str>) {
    let ancho = izq.iter().map(|x| x.chars().count()).max().unwrap_or(0);
    s.push_str(titulo);
    for (a, b) in izq.iter().zip(der) {
        s.push_str("  ");
        s.push_str(a);
        for _ in a.chars().count()..ancho + 2 {
            s.push(' ');
        }
        s.push_str(b);
        s.push('\n');
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use alloc::vec;

    const OPS: &[Opcion] = &[
        Opcion { corta: Some('q'), larga: "quiet", valor: "", ayuda: "calla" },
        Opcion { corta: Some('y'), larga: "yes", valor: "", ayuda: "sí a todo" },
        Opcion { corta: Some('o'), larga: "output", valor: "FICHERO", ayuda: "a dónde" },
        Opcion { corta: None, larga: "home", valor: "", ayuda: "en Home:" },
        Opcion { corta: None, larga: "homedir", valor: "CAJÓN", ayuda: "otro Home" },
        Opcion { corta: Some('v'), larga: "verbose", valor: "", ayuda: "cuenta más" },
        Opcion { corta: None, larga: "versioned", valor: "", ayuda: "con versión" },
    ];

    const SUBS: &[Suborden] = &[
        Suborden { nombre: "install", alias: &["in"], args: "<nombres...>", ayuda: "instala" },
        Suborden { nombre: "list", alias: &[], args: "", ayuda: "lista" },
    ];

    const TABLA: Tabla = Tabla { orden: "prueba", uso: "<orden> [opciones]", resumen: "Una orden de prueba.", subordenes: SUBS, opciones: OPS };

    fn p(l: &str) -> Vec<String> {
        l.split_whitespace().map(String::from).collect()
    }

    fn bien(l: &str) -> Leido {
        leer(OPS, &p(l)).unwrap_or_else(|e| panic!("{l}: {e}"))
    }

    #[test]
    fn nada() {
        assert_eq!(bien(""), Leido::default());
    }

    #[test]
    fn cortas_sueltas_y_juntas() {
        let l = bien("-q -y");
        assert!(l.si("quiet") && l.si("yes") && !l.si("output"));
        let l = bien("-qy");
        assert_eq!(l.opciones, vec![("quiet", None), ("yes", None)]);
        assert!(l.args.is_empty());
    }

    #[test]
    fn corta_con_valor() {
        assert_eq!(bien("-o f").valor("output"), Some("f"));
        assert_eq!(bien("-of").valor("output"), Some("f"));
        // Juntas: la que lleva valor se queda con el resto.
        let l = bien("-qof");
        assert!(l.si("quiet"));
        assert_eq!(l.valor("output"), Some("f"));
        let l = bien("-oq");
        assert_eq!(l.valor("output"), Some("q"));
        assert!(!l.si("quiet"));
        // El valor puede empezar por guion.
        assert_eq!(bien("-o -q").valor("output"), Some("-q"));
    }

    #[test]
    fn larga_con_valor() {
        assert_eq!(bien("--output f").valor("output"), Some("f"));
        assert_eq!(bien("--output=f").valor("output"), Some("f"));
        assert_eq!(bien("--output=").valor("output"), Some(""));
        assert_eq!(bien("--output=a=b").valor("output"), Some("a=b"));
        assert_eq!(bien("--output --quiet").valor("output"), Some("--quiet"));
        // Varias veces: vale la última; todas, con `valores`.
        let l = bien("-o a --output b");
        assert_eq!(l.valor("output"), Some("b"));
        assert_eq!(l.valores("output"), vec!["a", "b"]);
    }

    #[test]
    fn acortar() {
        assert!(bien("--qui").si("quiet"));
        assert!(bien("--q").si("quiet"));
        assert_eq!(bien("--out=x").valor("output"), Some("x"));
        // El nombre entero gana a un trozo de otro (`home` es el principio de `homedir`).
        assert!(bien("--home").si("home"));
        assert_eq!(leer(OPS, &p("--hom")), Err(Error::Ambigua("--hom".into(), vec!["home", "homedir"])));
        // `--h` es el principio de `home`, `homedir` y `help`.
        assert!(matches!(leer(OPS, &p("--h")), Err(Error::Ambigua(_, v)) if v == ["home", "homedir", "help"]));
        // `--vers` puede ser `versioned` o la `version` de todas.
        assert!(matches!(leer(OPS, &p("--vers")), Err(Error::Ambigua(_, v)) if v == ["versioned", "version"]));
        assert!(bien("--version").version);
        assert!(bien("--verb").si("verbose"));
    }

    #[test]
    fn fin_de_opciones() {
        let l = bien("-q -- -y --output x");
        assert!(l.si("quiet") && !l.si("yes"));
        assert_eq!(l.args, p("-y --output x"));
        // Un `--` de después ya es un argumento.
        assert_eq!(bien("-- --").args, p("--"));
        // Un guion solo es un argumento (la entrada, en muchas órdenes).
        assert_eq!(bien("- -q").args, p("-"));
    }

    #[test]
    fn mezcladas() {
        let l = bien("install -q firefox --home gimp -y");
        assert_eq!(l.args, p("install firefox gimp"));
        assert!(l.si("quiet") && l.si("home") && l.si("yes"));
    }

    #[test]
    fn errores() {
        assert_eq!(leer(OPS, &p("--x")), Err(Error::Desconocida("--x".into())));
        assert_eq!(leer(OPS, &p("-x")), Err(Error::Desconocida("-x".into())));
        assert_eq!(leer(OPS, &p("-qx")), Err(Error::Desconocida("-x".into())));
        assert_eq!(leer(OPS, &p("-o")), Err(Error::FaltaValor("-o".into())));
        assert_eq!(leer(OPS, &p("--output")), Err(Error::FaltaValor("--output".into())));
        assert_eq!(leer(OPS, &p("--out")), Err(Error::FaltaValor("--output".into())));
        assert_eq!(leer(OPS, &p("--quiet=sí")), Err(Error::SobraValor("--quiet".into())));
        assert_eq!(leer(OPS, &p("--=x")), Err(Error::Desconocida("--".into())));
        // Mayúsculas: las opciones sí las distinguen, como en GNU.
        assert_eq!(leer(OPS, &p("--QUIET")), Err(Error::Desconocida("--QUIET".into())));
        assert_eq!(leer(OPS, &p("-Q")), Err(Error::Desconocida("-Q".into())));
        // Lo que dicen.
        assert_eq!(Error::Desconocida("--x".into()).to_string(), "opción desconocida: --x");
        assert_eq!(Error::FaltaValor("-o".into()).to_string(), "a la opción -o le falta su valor");
        assert_eq!(Error::SobraValor("--quiet".into()).to_string(), "la opción --quiet no lleva valor");
        assert_eq!(Error::Ambigua("--hom".into(), vec!["home", "homedir"]).to_string(), "la opción --hom es ambigua; puede ser --home, --homedir");
    }

    #[test]
    fn ayuda_y_version_de_todas() {
        assert!(bien("-h").ayuda);
        assert!(bien("--help").ayuda);
        assert!(bien("--he").ayuda);
        assert!(bien("-qh").ayuda);
        assert!(bien("install x --help").ayuda);
        assert!(bien("--version").version);
        // No entran en `opciones`.
        assert!(bien("-h --version -q").opciones == vec![("quiet", None)]);
        // Una tabla vacía también las tiene.
        assert!(leer(&[], &p("-h")).unwrap().ayuda);
        assert_eq!(leer(&[], &p("-q")), Err(Error::Desconocida("-q".into())));
        // Tras `--`, no.
        assert!(!bien("-- -h").ayuda);
    }

    #[test]
    fn letras_raras() {
        // Una corta que no es ASCII: se dice entera, sin partirla.
        assert_eq!(leer(OPS, &p("-ñ")), Err(Error::Desconocida("-ñ".into())));
        assert_eq!(leer(OPS, &p("-qñ")), Err(Error::Desconocida("-ñ".into())));
        assert_eq!(bien("-oñandú").valor("output"), Some("ñandú"));
        assert_eq!(leer(OPS, &p("--ñ=á")), Err(Error::Desconocida("--ñ".into())));
        // Argumentos con letras de todo tipo, tal cual.
        assert_eq!(bien("¿qué? 日本 -q").args, p("¿qué? 日本"));
    }

    #[test]
    fn subordenes() {
        assert_eq!(suborden(&TABLA, "install").map(|s| s.nombre), Some("install"));
        assert_eq!(suborden(&TABLA, "IN").map(|s| s.nombre), Some("install"));
        assert_eq!(suborden(&TABLA, "Install").map(|s| s.nombre), Some("install"));
        assert_eq!(suborden(&TABLA, "list").map(|s| s.nombre), Some("list"));
        // Sin acortar: `ins` no es nada (como apt).
        assert!(suborden(&TABLA, "ins").is_none());
        assert!(suborden(&TABLA, "").is_none());
    }

    #[test]
    fn la_ayuda() {
        let a = ayuda(&TABLA);
        assert!(a.starts_with("Uso: prueba <orden> [opciones]\nUna orden de prueba.\n"), "{a}");
        assert!(a.contains("\nÓrdenes:\n  install, in <nombres...>  instala\n  list                      lista\n"), "{a}");
        assert!(a.contains("\nOpciones:\n  -q, --quiet           calla\n"), "{a}");
        assert!(a.contains("\n      --home            en Home:\n"), "{a}");
        assert!(a.contains("\n  -o, --output=FICHERO  a dónde\n"), "{a}");
        // La columna de la derecha, a la misma altura (las letras, no los bytes: `CAJÓN`).
        assert!(a.contains("\n      --homedir=CAJÓN   otro Home\n"), "{a}");
        assert!(a.ends_with("  -h, --help            enseña esta ayuda y acaba\n      --version         dice la versión y acaba\n"), "{a}");
        // Sin subórdenes, sin su apartado.
        let t = Tabla { subordenes: &[], ..TABLA };
        assert!(!ayuda(&t).contains("Órdenes:"));
        // Cada opción de la tabla sale.
        for o in OPS {
            assert!(a.contains(&format!("--{}", o.larga)), "{}", o.larga);
        }
    }

    #[test]
    fn mil_lineas_raras() {
        // Que no se rompa con nada: guiones sueltos, `=` por todas partes, palabras vacías.
        let trozos = ["-", "--", "---", "-=", "--=", "=", "-o", "--output", "-q", "--h", "x", "", "-ñ", "--home=", "-qo", "--o"];
        let mut semilla: u32 = 12345;
        for _ in 0..1000 {
            let mut v = Vec::new();
            for _ in 0..(semilla % 6) {
                semilla = semilla.wrapping_mul(1103515245).wrapping_add(12345);
                v.push(String::from(trozos[(semilla >> 16) as usize % trozos.len()]));
            }
            semilla = semilla.wrapping_mul(1103515245).wrapping_add(12345);
            let _ = leer(OPS, &v);
        }
    }
}
