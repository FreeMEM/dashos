//! S50: los iconos de un tema de relieves. En lugar de las formas planas de la colección, cada cosa es un objeto pintado
//! con luz: un cajón con su tirador, una hoja con la esquina doblada, una placa, un disco... Cada tema trae los suyos
//! (`Piel::objetos`); lo que no tenga sigue saliendo de la colección.
//!
//! Un objeto son piezas en orden, de atrás adelante, en una rejilla de `caja`: un trazado relleno de un degradado, con
//! su borde, o una raya. Encima puede ir la marca del icono (el Material Symbol de la colección: la nota del cajón de
//! la música), del color que diga el objeto. Todos los dibujos son de DashOS, MPL-2.0 como el resto del kit.

use super::coleccion::Familia;
use super::trazado::{trazar, Matriz};
use crate::lienzo::Color;
use crate::piel::Degradado;
use crate::trazos::{cubrir, rayar, Contorno, Mascara};

/// Una pieza: su relleno (vacío: no se rellena), y su raya (grueso en centésimas de la rejilla; 0: sin raya).
#[derive(Debug, PartialEq, Eq)]
pub struct Pieza {
    pub fondo: Degradado,
    pub borde: Color,
    pub grueso: u16,
    pub d: &'static str,
}

/// Dónde va la marca del icono, y de qué color. Por debajo de 24 píxeles solo se pinta si es lo único que dice qué es
/// (`siempre`).
#[derive(Debug, PartialEq, Eq)]
pub struct Marca {
    pub x: i32,
    pub y: i32,
    pub lado: i32,
    pub tinta: Color,
    /// El color de cada familia que no sea la primaria; `tinta` si no está.
    pub familias: &'static [(Familia, Color)],
    pub siempre: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Objeto {
    pub caja: u8,
    pub piezas: &'static [Pieza],
    pub marca: Option<Marca>,
}

/// Los de un tema: por el nombre del icono ("papelera") o, si no está, por el de su forma en la colección ("carpeta",
/// "hoja", "baldosa", "disco").
#[derive(Debug, PartialEq, Eq)]
pub struct Objetos(pub &'static [(&'static str, Objeto)]);

impl Objetos {
    /// El sitio del objeto de un icono en la tabla.
    pub fn buscar(&self, icono: &str, forma: &str) -> Option<usize> {
        let de = |n: &str| self.0.iter().position(|(o, _)| !n.is_empty() && *o == n);
        de(icono).or_else(|| de(forma))
    }
}

/// La máscara del relleno de una pieza (`raya` falso) o de su raya, a `lado` píxeles.
pub(crate) fn mascara(o: &Objeto, p: &Pieza, raya: bool, lado: i32) -> Option<Mascara> {
    let s = lado as f32 / o.caja as f32;
    let mut c = if raya { Contorno::de_raya() } else { Contorno::nuevo(1.0) };
    trazar::<true>(p.d, &Matriz::escala(s, 0.0, 0.0), &mut c).ok()?;
    Some(if raya { rayar(&c, p.grueso as f32 * s / 100.0, lado) } else { cubrir(&c, lado) })
}

/// Rellena de un degradado, sin borde.
pub(super) const fn lleno(fondo: Degradado, d: &'static str) -> Pieza {
    Pieza { fondo, borde: 0, grueso: 0, d }
}

/// Rellena de un degradado y repasa el contorno.
pub(super) const fn cosa(fondo: Degradado, borde: Color, grueso: u16, d: &'static str) -> Pieza {
    Pieza { fondo, borde, grueso, d }
}

/// Solo una raya.
pub(super) const fn linea(borde: Color, grueso: u16, d: &'static str) -> Pieza {
    Pieza { fondo: &[], borde, grueso, d }
}

/// Un solo color, como degradado.
macro_rules! liso {
    ($c:expr) => {
        &[(0, $c)]
    };
}

// --- Zafiro: acero y azul, con la línea de fuera oscura y una sombra en el suelo ---

const SUELO: Degradado = liso!(0x480b_1626);
const AZUL: Degradado = &[(0, 0xff9c_c0ec), (255, 0xff3e_6fae)];
const TIRADOR: Degradado = &[(0, 0xffff_ffff), (255, 0xff9f_b0c4)];
const ACERO: Degradado = &[(0, 0xffff_ffff), (120, 0xffdf_e5ec), (255, 0xffb3_bfcd)];
const ACERO_HONDO: Degradado = &[(0, 0xffdf_e5ec), (255, 0xff8f_9db0)];
const HUECO: Degradado = &[(0, 0xff1b_2c44), (255, 0xff2a_3f5c)];
const PANTALLA: Degradado = &[(0, 0xff0d_1c33), (255, 0xff17_3050)];
const HOJA: Degradado = &[(0, 0xffff_ffff), (255, 0xffe9_eef5)];
const AMBAR: Degradado = &[(0, 0xfff3_ab4a), (255, 0xffcf_7412)];
const LINEA: Color = 0xff16_263c;
const LINEA_AZUL: Color = 0xff1b_3152;
const LINEA_PAPEL: Color = 0xff6b_7a8f;
const RENGLON: Color = 0xff9f_b0c6;

/// Los colores de las marcas que no van en azul.
const FAMILIAS: &[(Familia, Color)] =
    &[(Familia::Terciario, 0xffb8_6410), (Familia::Error, 0xffb0_3030), (Familia::Amiga, 0xffd9_6b1e), (Familia::Neutro, 0xff4a_5a70)];

pub static ZAFIRO: Objetos = Objetos(&[
    (
        "carpeta",
        Objeto {
            caja: 64,
            piezas: &[
                lleno(SUELO, "M33 51.500a29 4 0 1 0 .1 0z"),
                cosa(HUECO, LINEA, 120, "M6 29 13 13h38l7 16z"),
                cosa(HOJA, LINEA_PAPEL, 100, "M15 28 18 9h22l6 6 2 13z"),
                cosa(liso!(0xffdb_e3ee), LINEA_PAPEL, 100, "M40 9v6h6z"),
                linea(RENGLON, 140, "M21 16h14M20 21h20"),
                cosa(AZUL, LINEA_AZUL, 130, "M6.500 28h51a2.500 2.500 0 0 1 2.500 2.500v21a2.500 2.500 0 0 1-2.500 2.500h-51a2.500 2.500 0 0 1-2.500-2.500v-21a2.500 2.500 0 0 1 2.500-2.500z"),
                linea(0xe0e7_f1ff, 130, "M6 30h52"),
                cosa(TIRADOR, 0xff33_404f, 100, "M14.500 37h13a3.500 3.500 0 0 1 0 7h-13a3.500 3.500 0 0 1 0-7z"),
            ],
            marca: Some(Marca { x: 36, y: 32, lado: 20, tinta: 0xffff_ffff, familias: &[], siempre: false }),
        },
    ),
    (
        "hoja",
        Objeto {
            caja: 64,
            piezas: &[
                lleno(SUELO, "M33 55a22 3.500 0 1 0 .1 0z"),
                cosa(HOJA, LINEA_PAPEL, 120, "M13 4.500h27l12 12v41h-39z"),
                cosa(&[(0, 0xffff_ffff), (255, 0xffc3_cfde)], LINEA_PAPEL, 120, "M40 4.500v12h12z"),
                linea(RENGLON, 150, "M19 14h14M19 20h14M19 26h27"),
            ],
            marca: Some(Marca { x: 21, y: 30, lado: 24, tinta: 0xff2f_63a8, familias: FAMILIAS, siempre: false }),
        },
    ),
    (
        "baldosa",
        Objeto {
            caja: 64,
            piezas: &[
                lleno(SUELO, "M33 54a24 4 0 1 0 .1 0z"),
                cosa(ACERO, LINEA, 140, "M12 7h40a4 4 0 0 1 4 4v42a4 4 0 0 1-4 4H12a4 4 0 0 1-4-4V11a4 4 0 0 1 4-4z"),
                linea(0xd0ff_ffff, 120, "M10.500 54V11.500a2 2 0 0 1 2-2H53"),
            ],
            marca: Some(Marca { x: 16, y: 16, lado: 32, tinta: 0xff2f_63a8, familias: FAMILIAS, siempre: true }),
        },
    ),
    (
        "disco",
        Objeto {
            caja: 64,
            piezas: &[
                lleno(SUELO, "M33 47.500a29 4 0 1 0 .1 0z"),
                cosa(&[(0, 0xffd3_dbe5), (255, 0xfff7_f9fb)], LINEA, 120, "M5 31 14 14h36l9 17z"),
                cosa(ACERO, LINEA, 130, "M6.500 30h51a2.500 2.500 0 0 1 2.500 2.500v16a2.500 2.500 0 0 1-2.500 2.500h-51a2.500 2.500 0 0 1-2.500-2.500v-16a2.500 2.500 0 0 1 2.500-2.500z"),
                linea(0xffff_ffff, 120, "M6 32h52"),
                lleno(HUECO, "M28 39h18v3H28z"),
                cosa(&[(0, 0xffa8_ef8c), (255, 0xff3f_a73a)], 0xff1d_4a24, 90, "M52.500 38a2.500 2.500 0 1 0 .1 0z"),
            ],
            marca: Some(Marca { x: 7, y: 32, lado: 18, tinta: 0xff2f_63a8, familias: FAMILIAS, siempre: false }),
        },
    ),
    ("papelera", Objeto { caja: 64, piezas: &[CUBO_SUELO, CUBO, CUBO_RAYAS, CUBO_TAPA, CUBO_ASA], marca: None }),
    (
        "papelera-llena",
        Objeto {
            caja: 64,
            piezas: &[
                CUBO_SUELO,
                cosa(HOJA, LINEA_PAPEL, 110, "M17 22 21 6l12 3 6-4 8 17z"),
                linea(RENGLON, 130, "M24 12l7 2M36 11l4 7"),
                CUBO,
                CUBO_RAYAS,
            ],
            marca: None,
        },
    ),
    (
        "terminal-app",
        Objeto {
            caja: 48,
            piezas: &[
                lleno(SUELO, "M24 41.500a19 2.600 0 1 0 .1 0z"),
                cosa(ACERO_HONDO, LINEA, 130, "M17 36h14l3 6H14z"),
                cosa(ACERO, LINEA, 140, "M7 5h34a3 3 0 0 1 3 3v25a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3V8a3 3 0 0 1 3-3z"),
                cosa(PANTALLA, 0xff5b_6b80, 80, "M8 9h32v23H8z"),
                linea(0xff9f_e08a, 240, "M13 15l5 4-5 4M21 24h8"),
            ],
            marca: None,
        },
    ),
    (
        "gestor-ficheros",
        Objeto {
            caja: 48,
            piezas: &[
                lleno(SUELO, "M24 41.500a20 2.600 0 1 0 .1 0z"),
                cosa(HUECO, LINEA, 120, "M5 22 10 9h28l5 13z"),
                cosa(HOJA, LINEA_PAPEL, 90, "M12 21 14 6h17l5 5 1 10z"),
                linea(RENGLON, 120, "M17 11h11M17 15h15"),
                cosa(AZUL, LINEA, 130, "M6 21h36a2 2 0 0 1 2 2v17a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V23a2 2 0 0 1 2-2z"),
                linea(0xe0e7_f1ff, 110, "M6 22.600h36"),
                cosa(TIRADOR, 0xff33_404f, 90, "M19 28h10a3 3 0 0 1 0 6H19a3 3 0 0 1 0-6z"),
            ],
            marca: None,
        },
    ),
    (
        "ajustes-app",
        Objeto {
            caja: 48,
            piezas: &[
                lleno(SUELO, "M24 41.500a20 2.600 0 1 0 .1 0z"),
                cosa(ACERO, LINEA, 140, "M8 5h32a3 3 0 0 1 3 3v31a3 3 0 0 1-3 3H8a3 3 0 0 1-3-3V8a3 3 0 0 1 3-3z"),
                linea(0xff7d_8ca0, 240, "M12 14h24M12 23.500h24M12 33h24"),
                cosa(AZUL, LINEA, 130, "M15 9.500h6v9h-6zM19 28.500h6v9h-6z"),
                cosa(AMBAR, LINEA, 130, "M27 19h6v9h-6z"),
            ],
            marca: None,
        },
    ),
    (
        "navegador",
        Objeto {
            caja: 48,
            piezas: &[
                lleno(SUELO, "M24 41.500a16 2.600 0 1 0 .1 0z"),
                cosa(&[(0, 0xff86_b6ee), (255, 0xff2f_62a6)], LINEA, 140, "M24 5a18 18 0 1 0 .1 0z"),
                lleno(liso!(0xffbf_e3a0), "M9 14c5-7 11-8 15-7c3 2 1 5-2 6c-4 1-3 4-6 6c-3 1-5 0-8-1zM28 18c4-3 9-2 12 1c1 5 0 9-3 13c-4 1-5-3-8-5c-4-2-4-6-1-9zM12 27c4-1 8 1 9 5c0 3-2 5-3 7c-5-2-9-7-10-11z"),
                linea(0xb0ff_ffff, 200, "M11 13c5-6 13-7 19-5"),
            ],
            marca: None,
        },
    ),
    (
        "musica",
        Objeto {
            caja: 48,
            piezas: &[
                lleno(SUELO, "M25 41.500a19 2.600 0 1 0 .1 0z"),
                linea(LINEA, 360, "M19 35V11l19-4v23"),
                linea(LINEA, 520, "M19 16l19-4"),
                cosa(AMBAR, LINEA, 140, "M14 31a6.500 5 0 1 0 .1 0zM33 26a6.500 5 0 1 0 .1 0z"),
            ],
            marca: None,
        },
    ),
    (
        "tienda",
        Objeto {
            caja: 48,
            piezas: &[
                lleno(SUELO, "M24 41.500a20 2.600 0 1 0 .1 0z"),
                cosa(ACERO, LINEA, 140, "M4 42V24C4 12 13 6 24 6s20 6 20 18v18z"),
                cosa(HUECO, LINEA, 120, "M12 42V27h24v15z"),
                linea(0xff5b_7290, 150, "M13 32h22M13 37h22"),
                linea(0xff3b_76c0, 300, "M10 19c5-7 23-7 28 0"),
            ],
            marca: None,
        },
    ),
    (
        "monitor-sistema",
        Objeto {
            caja: 48,
            piezas: &[
                lleno(SUELO, "M24 41.500a20 2.600 0 1 0 .1 0z"),
                cosa(PANTALLA, LINEA, 140, "M7 6h34a3 3 0 0 1 3 3v30a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3V9a3 3 0 0 1 3-3z"),
                linea(0xff4d_6c96, 130, "M9 36h30M9 29h30M9 22h30M9 15h30"),
                linea(0xfff0_a23c, 260, "M9 31l7-8 6 5 7-14 5 9 5-3"),
            ],
            marca: None,
        },
    ),
]);

const CUBO_SUELO: Pieza = lleno(SUELO, "M33 55.500a20 3.500 0 1 0 .1 0z");
const CUBO: Pieza = cosa(ACERO, LINEA, 140, "M13 21h38l-3.500 34a4 4 0 0 1-4 3.500h-23a4 4 0 0 1-4-3.500z");
const CUBO_RAYAS: Pieza = linea(0xff8f_9db0, 200, "M23 28l1.500 24M32 28v24M41 28l-1.500 24");
const CUBO_TAPA: Pieza = cosa(AZUL, LINEA_AZUL, 130, "M11.500 13h41a2 2 0 0 1 2 2v5h-45v-5a2 2 0 0 1 2-2z");
const CUBO_ASA: Pieza = linea(LINEA, 300, "M25 12V8h14v4");

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn todos_los_objetos_se_pintan_a_cualquier_tamano() {
        for (nombre, o) in ZAFIRO.0.iter().chain(crate::iconos::objetos_ambar::AMBAR_OBJETOS.0) {
            for lado in [16, 24, 48, 72, 128] {
                for (i, p) in o.piezas.iter().enumerate() {
                    let hay = |raya| mascara(o, p, raya, lado).is_some_and(|m| m.bits.iter().any(|&b| b > 0));
                    assert!(p.fondo.is_empty() || hay(false), "{nombre} a {lado}: la pieza {i} no se rellena");
                    assert!(p.grueso == 0 || hay(true), "{nombre} a {lado}: la pieza {i} no tiene raya");
                    assert!(!p.fondo.is_empty() || p.grueso > 0, "{nombre}: la pieza {i} no pinta nada");
                }
            }
        }
    }

    /// Una raya plana y una de pie miden lo mismo y van donde dicen; sin Z, no se cierran.
    #[test]
    fn una_raya() {
        let o = Objeto { caja: 32, piezas: &[], marca: None };
        let de = |d| {
            let m = mascara(&o, &linea(0xffff_ffff, 200, d), true, 32).unwrap();
            let mut v = vec![0u8; 32 * 32];
            for y in 0..m.alto {
                for x in 0..m.ancho {
                    v[(y + m.y as usize) * 32 + x + m.x as usize] = m.bits[y * m.ancho + x];
                }
            }
            v
        };
        let plana = de("M8 16h16");
        assert!(plana[15 * 32 + 16] > 250 && plana[16 * 32 + 16] > 250, "dos filas enteras");
        assert!(plana[13 * 32 + 16] == 0 && plana[18 * 32 + 16] == 0, "y nada más");
        let pie = de("M16 8v16");
        assert!((0..32 * 32).all(|i| plana[i] == pie[(i % 32) * 32 + i / 32]), "girada, la misma");
        let abierta = de("M8 8h16v16");
        assert_eq!(abierta[16 * 32 + 16], 0, "la diagonal que la cerraría no está");
    }
}
