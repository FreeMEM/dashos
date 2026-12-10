//! S59 (lo pidió el usuario, `docs/diseño/S59-paneles-del-escritorio.md`): el sitio y el tamaño de un panel del
//! escritorio que la persona movió o redimensionó con Super (la tecla Amiga). Lo usan `fondo` (el panel del sistema,
//! `ENV:Desktop/monitor-place`) y `workbench` (el de los discos, `ENV:Desktop/disks-place`); Ajustes los vacía con
//! "Volver a su sitio".
//!
//! El sitio se guarda pegado a los bordes más cercanos: un panel a la derecha guarda la distancia al borde derecho, y
//! al cambiar de resolución sigue a la derecha. El tamaño guardado se recorta a lo que haya.
//!
//! El fichero, en líneas `clave = valor`:
//!
//! ```text
//! x = right 148
//! y = top 68
//! width = 380
//! height = 620
//! ```
//!
//! Vacío, sin fichero o con algo que no se entiende: en su sitio de siempre (`None`).
//!
//! Sin nada de DashOS: se prueba en el PC con `rustc --edition 2024 --test usuario/src/panel_sitio.rs`.

extern crate alloc;

use alloc::format;
use alloc::string::String;

/// Lo más que se acepta de un lado o de una distancia (como `MAX_LADO` del compositor).
pub const MAX: i32 = 16384;

/// Anclas de wlr-layer-shell.
pub const ARRIBA: u32 = 1;
pub const ABAJO: u32 = 2;
pub const IZQUIERDA: u32 = 4;
pub const DERECHA: u32 = 8;

/// Dónde está un panel movido y qué tamaño tiene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sitio {
    /// Si la distancia `x` es al borde derecho (si no, al izquierdo).
    pub derecha: bool,
    pub x: i32,
    /// Si la distancia `y` es al borde de abajo (si no, al de arriba).
    pub abajo: bool,
    pub y: i32,
    pub ancho: i32,
    pub alto: i32,
}

/// Lo que se le pide al compositor: anclas, márgenes (arriba, derecha, abajo, izquierda) y tamaño.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capa {
    pub anclas: u32,
    pub margenes: [i32; 4],
    pub ancho: i32,
    pub alto: i32,
}

impl Sitio {
    /// Del rectángulo (x, y, w, h) dentro de un área de `area_w` × `area_h` (lo que dice `panel_movido`): pegado a los
    /// bordes más cercanos (por su centro).
    pub fn de_rect(x: i32, y: i32, w: i32, h: i32, area_w: i32, area_h: i32) -> Sitio {
        let (w, h) = (w.clamp(1, MAX), h.clamp(1, MAX));
        let (aw, ah) = (area_w.clamp(1, MAX), area_h.clamp(1, MAX));
        let (x, y) = (x.clamp(-MAX, MAX), y.clamp(-MAX, MAX));
        let derecha = 2 * x + w > aw;
        let abajo = 2 * y + h > ah;
        Sitio {
            derecha,
            x: if derecha { aw - x - w } else { x }.clamp(0, MAX),
            abajo,
            y: if abajo { ah - y - h } else { y }.clamp(0, MAX),
            ancho: w,
            alto: h,
        }
    }

    /// Lo que se pide en un área de `area_w` × `area_h`, con el tamaño entre `min` y `max` (y que quepa): anclas a los
    /// bordes que guarda, márgenes que no lo sacan del área.
    pub fn en(&self, area_w: i32, area_h: i32, min: (i32, i32), max: (i32, i32)) -> Capa {
        let (aw, ah) = (area_w.max(1), area_h.max(1));
        let lado = |v: i32, min: i32, max: i32, area: i32| v.min(max).min(area).max(min.min(area)).max(1);
        let ancho = lado(self.ancho, min.0, max.0, aw);
        let alto = lado(self.alto, min.1, max.1, ah);
        let mx = self.x.clamp(0, (aw - ancho).max(0));
        let my = self.y.clamp(0, (ah - alto).max(0));
        let mut margenes = [0; 4];
        if self.abajo {
            margenes[2] = my;
        } else {
            margenes[0] = my;
        }
        if self.derecha {
            margenes[1] = mx;
        } else {
            margenes[3] = mx;
        }
        let anclas = if self.abajo { ABAJO } else { ARRIBA } | if self.derecha { DERECHA } else { IZQUIERDA };
        Capa { anclas, margenes, ancho, alto }
    }

    /// El texto del fichero.
    pub fn escribir(&self) -> String {
        format!(
            "x = {} {}\ny = {} {}\nwidth = {}\nheight = {}\n",
            if self.derecha { "right" } else { "left" },
            self.x,
            if self.abajo { "bottom" } else { "top" },
            self.y,
            self.ancho,
            self.alto
        )
    }

    /// Del texto del fichero. `None` si está vacío o falta algo o algo no vale (en su sitio de siempre).
    pub fn leer(texto: &str) -> Option<Sitio> {
        let (mut x, mut y, mut ancho, mut alto) = (None, None, None, None);
        for linea in texto.lines() {
            let linea = linea.trim();
            if linea.is_empty() || linea.starts_with('#') || linea.starts_with(';') {
                continue;
            }
            let (clave, valor) = linea.split_once('=')?;
            let valor = valor.trim();
            let numero = |t: &str| t.trim().parse::<i32>().ok().filter(|n| (0..=MAX).contains(n));
            let borde = |t: &str, a: &str, b: &str| -> Option<(bool, i32)> {
                let (lado, n) = t.split_once(char::is_whitespace)?;
                let lado = lado.to_ascii_lowercase();
                let lejos = if lado == a {
                    false
                } else if lado == b {
                    true
                } else {
                    return None;
                };
                Some((lejos, numero(n)?))
            };
            match clave.trim().to_ascii_lowercase().as_str() {
                "x" => x = Some(borde(valor, "left", "right")?),
                "y" => y = Some(borde(valor, "top", "bottom")?),
                "width" => ancho = Some(numero(valor).filter(|&n| n > 0)?),
                "height" => alto = Some(numero(valor).filter(|&n| n > 0)?),
                _ => return None,
            }
        }
        let ((derecha, x), (abajo, y)) = (x?, y?);
        Some(Sitio { derecha, x, abajo, y, ancho: ancho?, alto: alto? })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn del_rectangulo_a_los_bordes_cercanos() {
        // Abajo a la izquierda en 1920 × 1080.
        let s = Sitio::de_rect(28, 600, 380, 452, 1920, 1080);
        assert_eq!(s, Sitio { derecha: false, x: 28, abajo: true, y: 28, ancho: 380, alto: 452 });
        // Arriba a la derecha.
        let s = Sitio::de_rect(1500, 50, 300, 200, 1920, 1080);
        assert_eq!(s, Sitio { derecha: true, x: 120, abajo: false, y: 50, ancho: 300, alto: 200 });
        // Ida y vuelta en la misma área: las mismas anclas y márgenes que dejan el panel donde estaba.
        let c = s.en(1920, 1080, (100, 100), (800, 1000));
        assert_eq!(c, Capa { anclas: ARRIBA | DERECHA, margenes: [50, 120, 0, 0], ancho: 300, alto: 200 });
    }

    #[test]
    fn al_bajar_de_resolucion_sigue_a_la_vista_y_en_su_lado() {
        let s = Sitio::de_rect(1500, 700, 300, 300, 1920, 1080);
        // En 800 × 600: a la derecha y abajo, a la misma distancia del borde.
        let c = s.en(800, 600, (100, 100), (800, 1000));
        assert_eq!(c, Capa { anclas: ABAJO | DERECHA, margenes: [0, 120, 80, 0], ancho: 300, alto: 300 });
        // En una pantalla más pequeña que el panel: se recorta y queda pegado.
        let c = s.en(200, 150, (100, 100), (800, 1000));
        assert_eq!(c, Capa { anclas: ABAJO | DERECHA, margenes: [0, 0, 0, 0], ancho: 200, alto: 150 });
        // Un margen guardado mayor que lo que hay no lo saca.
        let lejos = Sitio { derecha: false, x: 5000, abajo: false, y: 5000, ancho: 300, alto: 200 };
        assert_eq!(lejos.en(800, 600, (100, 100), (800, 1000)).margenes, [400, 0, 0, 500]);
    }

    #[test]
    fn minimos_y_maximos() {
        let s = Sitio { derecha: false, x: 10, abajo: false, y: 10, ancho: 50, alto: 5000 };
        let c = s.en(1920, 1080, (240, 160), (800, 1000));
        assert_eq!((c.ancho, c.alto), (240, 1000));
        // Un área de 0 (aún sin medir) no rompe nada.
        let c = s.en(0, 0, (240, 160), (800, 1000));
        assert_eq!((c.ancho, c.alto), (1, 1));
    }

    #[test]
    fn escribir_y_leer() {
        for s in [
            Sitio { derecha: true, x: 148, abajo: false, y: 68, ancho: 380, alto: 620 },
            Sitio { derecha: false, x: 0, abajo: true, y: 0, ancho: 1, alto: MAX },
        ] {
            assert_eq!(Sitio::leer(&s.escribir()), Some(s));
        }
        assert_eq!(
            Sitio::leer("# a mano\n  X = Right 148\ny=top 68\n\nWIDTH = 380\nheight=620"),
            Some(Sitio { derecha: true, x: 148, abajo: false, y: 68, ancho: 380, alto: 620 })
        );
    }

    /// Hostil: vacío, a medias, números raros, claves que no existen, bytes al azar: en su sitio de siempre.
    #[test]
    fn lo_que_no_vale() {
        for malo in [
            "",
            "\n\n",
            "x = left 10\ny = top 10\nwidth = 100",
            "x = middle 10\ny = top 10\nwidth = 100\nheight = 100",
            "x = left -5\ny = top 10\nwidth = 100\nheight = 100",
            "x = left 10\ny = top 10\nwidth = 0\nheight = 100",
            "x = left 99999999999\ny = top 10\nwidth = 100\nheight = 100",
            "x = left 10\ny = top 10\nwidth = 100\nheight = 100\ncolor = red",
            "x left 10",
            "x = left\ny = top 10\nwidth = 100\nheight = 100",
        ] {
            assert_eq!(Sitio::leer(malo), None, "{malo:?}");
        }
        let mut semilla = 0x1234_5678u32;
        for _ in 0..2000 {
            let n = (semilla % 64) as usize;
            let mut t = String::new();
            for _ in 0..n {
                semilla = semilla.wrapping_mul(1_103_515_245).wrapping_add(12345);
                t.push(char::from(b" =\nxywidthleftrightopbm0123456789-#"[(semilla >> 16) as usize % 35]));
            }
            if let Some(s) = Sitio::leer(&t) {
                let c = s.en(1920, 1080, (100, 100), (800, 800));
                assert!(c.ancho >= 1 && c.alto >= 1 && c.margenes.iter().all(|&m| m >= 0));
            }
        }
        // Rectángulos extremos del compositor.
        for (x, y, w, h) in [(i32::MIN, i32::MAX, 0, -5), (i32::MAX, i32::MIN, i32::MAX, i32::MAX)] {
            let s = Sitio::de_rect(x, y, w, h, 1920, 1080);
            assert!(s.x >= 0 && s.y >= 0 && s.ancho >= 1 && s.alto >= 1);
            assert_eq!(Sitio::leer(&s.escribir()), Some(s));
        }
    }
}
