//! S53, fase 3: los textos de los módulos compartidos (`permisos_texto`, `tanda`), que traduce quien los enseña.
//!
//! Un módulo compartido no tiene catálogo propio: sus textos están en el de cada programa que lo enseña (`guardian`, el
//! Shell). Aquí cada texto es un `Texto` (su número en esos catálogos y el inglés); lo traduce un `Traductor`, la
//! función `tr` del programa. Sin traducir (`sin_traducir`), sale el inglés: lo que va al registro y a la serie.
//!
//! Los huecos son los de `idioma::formato` (`{}` por orden, `{0}`, `{1}`... por posición, `{{` y `}}`), sin montón:
//! se escriben en un `fmt::Formatter`. Si la traducción pide un valor que el original no da, sale el original.
//!
//! Sin `alloc` ni nada del sistema: se prueba en el PC con `rustc --edition 2024 --test usuario/src/traducible.rs`.

use core::fmt::{self, Display};

/// Un texto de un módulo compartido: su número en el catálogo de quien lo enseña y el inglés.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Texto(pub u32, pub &'static str);

/// La función `tr` de un programa: el texto con ese número en su idioma, o el inglés.
pub type Traductor = fn(u32, &'static str) -> &'static str;

/// Sin traducir: el inglés (el registro, la serie).
pub fn sin_traducir(_: u32, ingles: &'static str) -> &'static str {
    ingles
}

impl Texto {
    /// El texto con `tr`; si la traducción pide un hueco que el inglés no tiene, el inglés.
    pub fn con(self, tr: Traductor) -> &'static str {
        let t = tr(self.0, self.1);
        if usa(t) & !usa(self.1) == 0 { t } else { self.1 }
    }
}

enum Parte<'a> {
    Texto(&'a str),
    Letra(char),
    Hueco(usize),
}

/// Como `idioma::formato`: los pedazos de una plantilla.
fn recorrer<'a>(plantilla: &'a str, mut cada: impl FnMut(Parte<'a>) -> fmt::Result) -> fmt::Result {
    let mut siguiente = 0;
    let mut resto = plantilla;
    while let Some(i) = resto.find(['{', '}']) {
        cada(Parte::Texto(&resto[..i]))?;
        let abre = resto.as_bytes()[i] == b'{';
        resto = &resto[i + 1..];
        if !abre {
            resto = resto.strip_prefix('}').unwrap_or(resto);
            cada(Parte::Letra('}'))?;
            continue;
        }
        if let Some(r) = resto.strip_prefix('{') {
            cada(Parte::Letra('{'))?;
            resto = r;
            continue;
        }
        match resto.find('}') {
            Some(fin) if fin <= 2 && resto[..fin].bytes().all(|b| b.is_ascii_digit()) => {
                let cual = if fin == 0 {
                    siguiente += 1;
                    siguiente - 1
                } else {
                    resto[..fin].parse().unwrap_or(usize::MAX)
                };
                cada(Parte::Hueco(cual))?;
                resto = &resto[fin + 1..];
            }
            _ => cada(Parte::Letra('{'))?,
        }
    }
    cada(Parte::Texto(resto))
}

/// Qué valores usa una plantilla: el bit n, el valor n.
fn usa(plantilla: &str) -> u64 {
    let mut bits = 0u64;
    let _ = recorrer(plantilla, |p| {
        if let Parte::Hueco(n) = p {
            bits |= 1 << n.min(63);
        }
        Ok(())
    });
    bits
}

/// Escribe `texto`, traducido con `tr`, con sus huecos llenos con `valores`.
pub fn escribir(f: &mut fmt::Formatter<'_>, tr: Traductor, texto: Texto, valores: &[&dyn Display]) -> fmt::Result {
    recorrer(texto.con(tr), |p| match p {
        Parte::Texto(t) => f.write_str(t),
        Parte::Letra(c) => f.write_fmt(format_args!("{}", c)),
        Parte::Hueco(n) => match valores.get(n) {
            Some(v) => v.fmt(f),
            None => Ok(()),
        },
    })
}

/// Un nombre que llega de fuera, sin letras de control (cada una, "?").
pub struct Limpio<'a>(pub &'a str);

impl Display for Limpio<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for c in self.0.chars() {
            f.write_fmt(format_args!("{}", if c.is_control() { '?' } else { c }))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    struct Con(Traductor, Texto, &'static [&'static str]);
    impl Display for Con {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            let v: Vec<&dyn Display> = self.2.iter().map(|s| s as &dyn Display).collect();
            escribir(f, self.0, self.1, &v)
        }
    }

    fn castellano(n: u32, s: &'static str) -> &'static str {
        match n {
            1 => "Cerrar {0} de {1}",
            2 => "Mal {3}",
            3 => "{1}, {0}",
            _ => s,
        }
    }

    #[test]
    fn huecos() {
        assert_eq!(Con(sin_traducir, Texto(1, "Close {} of {}"), &["a", "b"]).to_string(), "Close a of b");
        assert_eq!(Con(castellano, Texto(1, "Close {} of {}"), &["a", "b"]).to_string(), "Cerrar a de b");
        // De sitio, sí; uno que no da el original, no: el inglés.
        assert_eq!(Con(castellano, Texto(3, "{} {}"), &["a", "b"]).to_string(), "b, a");
        assert_eq!(Con(castellano, Texto(2, "Bad {}"), &["x"]).to_string(), "Bad x");
        // Llaves de verdad, y una suelta.
        assert_eq!(Con(sin_traducir, Texto(9, "{{x}} {"), &[]).to_string(), "{x} {");
        // Un hueco de más sale vacío.
        assert_eq!(Con(sin_traducir, Texto(9, "a{}b{}c"), &["1"]).to_string(), "a1bc");
        assert_eq!(Limpio("a\x1bb\n").to_string(), "a?b?");
    }
}
