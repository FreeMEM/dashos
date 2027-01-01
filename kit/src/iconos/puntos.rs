//! S50: dibujos de puntos, para el tema que imita las pantallas de ocho colores. Un dibujo son filas de letras, una por
//! punto, y se amplía por un número entero (cada punto, un cuadrado): así sale nítido. Un icono puede traer varios tamaños
//! del mismo dibujo; se usa el que mejor llena el sitio. Encima puede ir la marca del icono (la nota del cajón de la
//! música), también de puntos.

use crate::lienzo::{Color, Lienzo, Rect};

/// Un dibujo: el nombre del icono o el de su forma en la colección, sus filas y dónde va su marca de 9 x 9, si lleva.
#[derive(Debug, PartialEq, Eq)]
pub struct Dibujo {
    pub nombre: &'static str,
    pub marca: Option<(i32, i32)>,
    pub filas: &'static [&'static str],
}

/// Los dibujos de un tema y las marcas, por el nombre de su símbolo.
#[derive(Debug, PartialEq, Eq)]
pub struct Puntos {
    pub dibujos: &'static [Dibujo],
    pub marcas: &'static [(&'static str, [&'static str; 9])],
}

/// El lado de una marca.
const MARCA: i32 = 9;

/// El color de un punto.
fn color(letra: u8) -> Option<Color> {
    Some(match letra {
        b'K' => 0xff00_0000,
        b'W' => 0xffff_ffff,
        b'G' => 0xff95_9595,
        b'D' => 0xff7b_7b7b,
        b'L' => 0xffaf_afaf,
        b'B' => 0xff3b_67a2,
        b'T' => 0xffaa_907c,
        b'P' => 0xffff_a997,
        _ => return None,
    })
}

fn punto(filas: &[&str], x: i32, y: i32) -> Option<Color> {
    let fila = filas.get(usize::try_from(y).ok()?)?;
    color(*fila.as_bytes().get(usize::try_from(x).ok()?)?)
}

impl Dibujo {
    fn medidas(&self) -> (i32, i32) {
        (self.filas.iter().map(|f| f.len()).max().unwrap_or(0) as i32, self.filas.len() as i32)
    }

    /// Cuánto se amplía en un cuadro de `lado` (0: no cabe) y cuánto de él llena así, en centésimas.
    fn escala(&self, lado: i32) -> (i32, i32) {
        let (w, h) = self.medidas();
        let mayor = w.max(h).max(1);
        let e = lado / mayor;
        (e, e * mayor * 100 / lado.max(1))
    }
}

impl Puntos {
    /// El dibujo de un icono, por su nombre o por el de su `forma`, que mejor llena un cuadro de `lado`.
    pub fn buscar(&self, icono: &str, forma: &str, lado: i32) -> Option<&'static Dibujo> {
        let de = |n: &str| self.dibujos.iter().filter(|d| !n.is_empty() && d.nombre == n).max_by_key(|d| d.escala(lado).1);
        de(icono).or_else(|| de(forma))
    }

    /// Pinta un dibujo en el cuadro de `lado` con la esquina en (`x`, `y`), en medio, con la marca de ese símbolo. Si no
    /// hay marca para él, da su sitio (esquina y lado): ahí va el símbolo de siempre.
    pub fn pintar(&self, l: &mut Lienzo, x: i32, y: i32, lado: i32, d: &Dibujo, simbolo: Option<&str>) -> Option<(i32, i32, i32)> {
        let (w, h) = d.medidas();
        let marca = d.marca.zip(simbolo.and_then(|s| self.marcas.iter().find(|m| m.0 == s)));
        let en = |px: i32, py: i32| {
            let encima = marca.and_then(|((mx, my), m)| if (0..MARCA).contains(&(px - mx)) { punto(&m.1, px - mx, py - my) } else { None });
            encima.or_else(|| punto(d.filas, px, py))
        };
        let (e, llena) = d.escala(lado);
        // El sitio del símbolo sin marca, un punto más por cada lado que ella.
        let sin_marca = |x0: i32, y0: i32, escala: &dyn Fn(i32) -> i32| {
            let (mx, my) = d.marca.filter(|_| marca.is_none() && simbolo.is_some())?;
            Some((x0 + escala(mx - 1), y0 + escala(my - 1), escala(MARCA + 2)))
        };
        if llena >= 55 {
            let (x0, y0) = (x + (lado - w * e) / 2, y + (lado - h * e) / 2);
            pintar(l, x0, y0, e, w, h, en);
            return sin_marca(x0, y0, &|n| n * e);
        }
        // No hay un entero que lo llene: cada píxel, la media de los puntos que le tocan.
        let mayor = w.max(h).max(1);
        let (ancho, alto) = ((w * lado / mayor).max(1), (h * lado / mayor).max(1));
        let (x0, y0) = (x + (lado - ancho) / 2, y + (lado - alto) / 2);
        for py in 0..alto {
            for px in 0..ancho {
                // En partes de 1/`lado` de punto: el píxel `px` va de `px * mayor` a `(px + 1) * mayor`.
                let (ax, bx, ay, by) = (px * mayor, (px + 1) * mayor, py * mayor, (py + 1) * mayor);
                let (mut suma, mut peso) = ([0i64; 3], 0i64);
                for cy in ay / lado..=(by - 1) / lado {
                    for cx in ax / lado..=(bx - 1) / lado {
                        let Some(c) = en(cx, cy) else { continue };
                        let p = ((bx.min((cx + 1) * lado) - ax.max(cx * lado)) as i64) * ((by.min((cy + 1) * lado) - ay.max(cy * lado)) as i64);
                        for (s, k) in suma.iter_mut().zip([16, 8, 0]) {
                            *s += ((c >> k) & 0xff) as i64 * p;
                        }
                        peso += p;
                    }
                }
                if peso > 0 {
                    let canal = |k: usize| (suma[k] / peso) as u32;
                    let alfa = (peso * 255 / (mayor as i64 * mayor as i64)).min(255) as u32;
                    l.rellenar(Rect::new(x0 + px, y0 + py, 1, 1), alfa << 24 | canal(0) << 16 | canal(1) << 8 | canal(2));
                }
            }
        }
        sin_marca(x0, y0, &|n| n * lado / mayor)
    }
}

/// El color de un símbolo sin marca de puntos, en su placa.
pub const SIN_MARCA: Color = 0xff3b_67a2;

/// Pinta `w` x `h` puntos, cada uno de `e` x `e`, por tramos del mismo color.
fn pintar(l: &mut Lienzo, x: i32, y: i32, e: i32, w: i32, h: i32, en: impl Fn(i32, i32) -> Option<Color>) {
    for py in 0..h {
        let mut px = 0;
        while px < w {
            let c = en(px, py);
            let desde = px;
            while px < w && en(px, py) == c {
                px += 1;
            }
            if let Some(c) = c {
                l.rellenar(Rect::new(x + desde * e, y + py * e, (px - desde) * e, e), c);
            }
        }
    }
}

/// Un dibujo suelto de un solo color o de los de la paleta, a su tamaño: donde hay `#`, `tinta`.
pub fn suelto(l: &mut Lienzo, x: i32, y: i32, filas: &[&str], tinta: Color) {
    let w = filas.iter().map(|f| f.len()).max().unwrap_or(0) as i32;
    pintar(l, x, y, 1, w, filas.len() as i32, |px, py| match filas[py as usize].as_bytes().get(px as usize) {
        Some(b'#') => Some(tinta),
        Some(c) => color(*c),
        None => None,
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::iconos::objetos_ocho::OCHO;

    /// Las filas de cada dibujo miden lo mismo, sin letras que no sean de la paleta, y las marcas caben en él.
    #[test]
    fn dibujos_bien_hechos() {
        let letras = |f: &str| f.bytes().all(|c| c == b'.' || color(c).is_some());
        for d in OCHO.dibujos {
            let (w, h) = d.medidas();
            assert!(d.filas.iter().all(|f| f.len() as i32 == w && letras(f)), "{}", d.nombre);
            assert!(d.marca.is_none_or(|(x, y)| x + MARCA <= w && y + MARCA <= h), "{}", d.nombre);
        }
        for (n, m) in OCHO.marcas {
            assert!(m.iter().all(|f| f.len() == MARCA as usize && letras(f)), "{n}");
        }
    }

    /// A los tamaños de DashOS (72 en el explorador, 40 en el dock) sale ampliado por un entero; a uno raro, entero y dentro.
    #[test]
    fn tamanos() {
        assert_eq!(OCHO.buscar("carpeta-musica", "carpeta", 72).unwrap().escala(72), (2, 100));
        assert_eq!(OCHO.buscar("terminal-app", "baldosa", 40).unwrap().escala(40), (2, 100));
        assert!(OCHO.buscar("nada", "", 40).is_none());
        for lado in [1, 7, 16, 28, 33, 36, 40, 72, 100] {
            for (icono, marca) in [("carpeta", "music_note"), ("terminal-app", ""), ("hoja", "pdf-no")] {
                let n = (lado + 2) as usize;
                let mut px = alloc::vec![0u32; n * n];
                let d = OCHO.buscar(icono, "", lado).unwrap();
                OCHO.pintar(&mut Lienzo::new(&mut px, n as i32, n as i32, n), 1, 1, lado, d, Some(marca));
                assert!(d.marca.is_none() || marca == "pdf-no" || OCHO.marcas.iter().any(|m| m.0 == marca));
                assert!(px.iter().any(|p| *p != 0), "{icono} a {lado}");
                assert!((0..n).all(|k| px[k] == 0 && px[(n - 1) * n + k] == 0 && px[k * n] == 0 && px[k * n + n - 1] == 0), "{icono} a {lado}: se sale");
            }
        }
    }
}
