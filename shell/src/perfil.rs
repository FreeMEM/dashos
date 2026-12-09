//! El perfil de la ventana del Shell: la letra, los colores y el tamaño con que se abre. Un fichero de texto,
//! `ENVARC:Shell/Profile`:
//!
//! ```text
//! ; The Shell profile
//! font_size 13          ; the size of the text, from 9 to 28
//! colors system         ; system (those of the desktop theme), light or dark
//! columns 80            ; the size the window opens with, in characters
//! rows 25
//! transparency 0        ; from 0 to 90: how much shows through (if the compositor allows it)
//! ```
//!
//! Lo que no se entiende se dice y se salta; lo que se sale de sus límites se ajusta a ellos.
//!
//! S53, paso 5: antes se llamaba `Shell/Perfil`, con las claves en castellano (`letra`, `colores sistema`, `columnas`,
//! `filas`, `translucidez`). Este lector solo entiende las nuevas: el Shell traduce el de antes al leerlo
//! (`dashos::ajustes_ingles`).

use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colores {
    Sistema,
    Claro,
    Oscuro,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Perfil {
    pub letra: u32,
    pub colores: Colores,
    pub columnas: usize,
    pub filas: usize,
    pub translucidez: u32,
}

impl Default for Perfil {
    fn default() -> Self {
        Perfil { letra: 13, colores: Colores::Sistema, columnas: 80, filas: 25, translucidez: 0 }
    }
}

impl Perfil {
    pub fn leer(datos: &[u8], avisos: &mut Vec<String>) -> Perfil {
        let mut p = Perfil::default();
        let Ok(texto) = core::str::from_utf8(&datos[..datos.len().min(4096)]) else {
            avisos.push(String::from(crate::tr(1, "the file is not text")));
            return p;
        };
        for (n, linea) in texto.lines().enumerate() {
            let linea = linea.split(';').next().unwrap_or("").trim();
            let palabras: Vec<&str> = linea.split_whitespace().collect();
            let [clave, valor] = palabras[..] else {
                if !palabras.is_empty() && avisos.len() < 16 {
                    avisos.push(crate::trf(2, "line {}: cannot understand \"{}\"", &[&(n + 1), &linea.chars().take(40).collect::<String>()]));
                }
                continue;
            };
            let numero = valor.parse::<u32>().ok();
            let bien = match (clave.to_ascii_lowercase().as_str(), numero) {
                ("font_size", Some(v)) => {
                    p.letra = v.clamp(9, 28);
                    true
                }
                ("columns", Some(v)) => {
                    p.columnas = v.clamp(20, 400) as usize;
                    true
                }
                ("rows", Some(v)) => {
                    p.filas = v.clamp(4, 200) as usize;
                    true
                }
                ("transparency", Some(v)) => {
                    p.translucidez = v.min(90);
                    true
                }
                ("colors", None) => match valor.to_ascii_lowercase().as_str() {
                    "system" => {
                        p.colores = Colores::Sistema;
                        true
                    }
                    "light" => {
                        p.colores = Colores::Claro;
                        true
                    }
                    "dark" => {
                        p.colores = Colores::Oscuro;
                        true
                    }
                    _ => false,
                },
                _ => false,
            };
            if !bien && avisos.len() < 16 {
                avisos.push(crate::trf(2, "line {}: cannot understand \"{}\"", &[&(n + 1), &linea.chars().take(40).collect::<String>()]));
            }
        }
        p
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn leer_un_perfil() {
        let mut avisos = Vec::new();
        let p = Perfil::leer(b"; my profile\nfont_size 16\nColors dark ; at night\ncolumns 120\nrows 40\ntransparency 20\n", &mut avisos);
        assert_eq!(p, Perfil { letra: 16, colores: Colores::Oscuro, columnas: 120, filas: 40, translucidez: 20 });
        assert!(avisos.is_empty());
        assert_eq!(Perfil::leer(b"", &mut avisos), Perfil::default());
        // Las claves de antes (S53) ya no valen aquí: el Shell traduce el fichero de antes al leerlo.
        assert_eq!(Perfil::leer(b"letra 16\ncolores oscuro\n", &mut avisos), Perfil::default());
        assert_eq!(avisos.len(), 2);
    }

    #[test]
    fn un_perfil_roto() {
        let mut avisos = Vec::new();
        // Fuera de sus límites, se ajusta; lo que no se entiende, se dice.
        let p = Perfil::leer(b"font_size 4000\ncolumns 0\nrows 99999999999\ntransparency 100\ncolors fuchsia\nfont_size\nfont_size big\nother 3\nfont_size 12 13\n", &mut avisos);
        assert_eq!(p, Perfil { letra: 28, colores: Colores::Sistema, columnas: 20, filas: 25, translucidez: 90 });
        assert_eq!(avisos.len(), 6);
        avisos.clear();
        assert_eq!(Perfil::leer(&[0xc0, 0x80], &mut avisos), Perfil::default());
        assert_eq!(avisos.len(), 1);
        avisos.clear();
        let _ = Perfil::leer("x y\n".repeat(10_000).as_bytes(), &mut avisos);
        assert_eq!(avisos.len(), 16);
    }
}
