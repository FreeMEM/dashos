//! Los efectos del escritorio (lo pidió el usuario el 2026-12-04): qué efecto lleva cada cosa (las ventanas, el borde de
//! las cajas, los iconos, el dock, las barras) en cada momento (siempre, al abrir, al cerrar, con el puntero encima), y
//! cómo se pintan los que ya pinta el compositor.
//!
//! Es la base del configurador de efectos que vendrá: los ajustes van en texto, una línea por efecto, como los demás
//! ajustes del escritorio (`ENV:Escritorio/efectos`):
//!
//! ```text
//! bordes.siempre = neon color=#c8d2dc duracion=2600 intensidad=100
//! ventanas.abrir = destello color=#d6ecff duracion=600 intensidad=100
//! ventanas.cerrar = destello color=#d6ecff duracion=450 intensidad=80
//! ```
//!
//! Lo que no se entiende se salta y queda lo de fábrica (`Efectos::default`). Hoy el compositor aplica `bordes.siempre`
//! (el borde de las ventanas de las cajas: `fijo`, `neon` o `ninguno`) y `ventanas.abrir` y `ventanas.cerrar`
//! (`destello` o `ninguno`). Lo de los iconos, el dock y las barras se guarda y se escribe igual, para quien lo pinte.
//!
//! El borde de las cajas: una tira fina en el lado izquierdo de cada ventana de una caja, del mismo color neutro en la
//! caja Linux y en la Amiga, sin nombre. Se nota que la ventana no es de DashOS, pero no de qué caja es (lo pidió el
//! usuario: hay quien no quiere ver "Linux" en sus ventanas). De qué caja es, en el monitor de procesos.

use alloc::string::String;
use alloc::vec::Vec;

use super::Rect;

/// A qué se aplica un efecto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Objetivo {
    /// Las ventanas (todas).
    Ventanas,
    /// El borde de las ventanas de las cajas.
    Bordes,
    Iconos,
    Dock,
    Barras,
}

/// Cuándo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Momento {
    Siempre,
    Abrir,
    Cerrar,
    Encima,
}

/// Qué efecto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    Ninguno,
    /// Un color liso, sin animar.
    Fijo,
    /// Un tubo de neón: respira despacio, el gas corre a lo largo y a ratos titila.
    Neon,
    /// Un brillo que recorre los bordes.
    Destello,
    /// Aparece o se va poco a poco.
    Desvanecer,
}

/// Un efecto: su tipo, su color (ARGB), lo que dura (o su periodo, si es continuo) y su intensidad (0 a 100).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Efecto {
    pub tipo: Tipo,
    pub color: u32,
    pub duracion_ms: u32,
    pub intensidad: u8,
}

const OBJETIVOS: [(Objetivo, &str); 5] =
    [(Objetivo::Ventanas, "ventanas"), (Objetivo::Bordes, "bordes"), (Objetivo::Iconos, "iconos"), (Objetivo::Dock, "dock"), (Objetivo::Barras, "barras")];
const MOMENTOS: [(Momento, &str); 4] = [(Momento::Siempre, "siempre"), (Momento::Abrir, "abrir"), (Momento::Cerrar, "cerrar"), (Momento::Encima, "encima")];
const TIPOS: [(Tipo, &str); 5] = [(Tipo::Ninguno, "ninguno"), (Tipo::Fijo, "fijo"), (Tipo::Neon, "neon"), (Tipo::Destello, "destello"), (Tipo::Desvanecer, "desvanecer")];

/// El color neutro del borde de las cajas: un gris frío, que no es ningún color del tema de Material de DashOS.
pub const COLOR_BORDE: u32 = 0xffc8_d2dc;
/// El del destello: blanco azulado.
pub const COLOR_DESTELLO: u32 = 0xffd6_ecff;
/// Lo que mide de ancho la tira del borde de las cajas.
pub const ANCHO_BORDE: i32 = 3;
/// Lo que mide de grueso el destello.
pub const GRUESO_DESTELLO: i32 = 3;
/// Cada cuánto se compone, como mucho, mientras algo se anima (25 cuadros por segundo: al gas le basta).
pub const PASO_MS: u32 = 40;

/// Los efectos de cada cosa en cada momento.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Efectos {
    tabla: Vec<(Objetivo, Momento, Efecto)>,
}

impl Default for Efectos {
    fn default() -> Efectos {
        Efectos {
            tabla: alloc::vec![
                (Objetivo::Bordes, Momento::Siempre, Efecto { tipo: Tipo::Neon, color: COLOR_BORDE, duracion_ms: 2600, intensidad: 100 }),
                (Objetivo::Ventanas, Momento::Abrir, Efecto { tipo: Tipo::Destello, color: COLOR_DESTELLO, duracion_ms: 600, intensidad: 100 }),
                (Objetivo::Ventanas, Momento::Cerrar, Efecto { tipo: Tipo::Destello, color: COLOR_DESTELLO, duracion_ms: 450, intensidad: 80 }),
            ],
        }
    }
}

impl Efectos {
    /// Sin ningún efecto (el de las pruebas que miran daños y píxeles exactos, como sin sombras).
    pub fn ninguno() -> Efectos {
        Efectos { tabla: Vec::new() }
    }

    /// El efecto de `o` en `m` (`Tipo::Ninguno` si no hay).
    pub fn de(&self, o: Objetivo, m: Momento) -> Efecto {
        self.tabla
            .iter()
            .find(|e| e.0 == o && e.1 == m)
            .map(|e| e.2)
            .unwrap_or(Efecto { tipo: Tipo::Ninguno, color: 0, duracion_ms: 0, intensidad: 0 })
    }

    /// Pone el efecto de `o` en `m`.
    pub fn poner(&mut self, o: Objetivo, m: Momento, e: Efecto) {
        match self.tabla.iter_mut().find(|x| x.0 == o && x.1 == m) {
            Some(x) => x.2 = e,
            None => self.tabla.push((o, m, e)),
        }
    }

    /// Los de fábrica con lo que diga `texto` encima (ver el formato arriba).
    pub fn de_texto(texto: &str) -> Efectos {
        let mut e = Efectos::default();
        for linea in texto.lines() {
            let linea = linea.trim();
            if linea.is_empty() || linea.starts_with('#') {
                continue;
            }
            let Some((clave, valor)) = linea.split_once('=') else { continue };
            let Some((o, m)) = clave.trim().split_once('.') else { continue };
            let (Some(o), Some(m)) = (buscar(&OBJETIVOS, o.trim()), buscar(&MOMENTOS, m.trim())) else { continue };
            let mut partes = valor.split_whitespace();
            let Some(tipo) = partes.next().and_then(|t| buscar(&TIPOS, t)) else { continue };
            let mut ef = e.de(o, m);
            if ef.tipo == Tipo::Ninguno {
                ef = Efecto { tipo, color: COLOR_DESTELLO, duracion_ms: 500, intensidad: 100 };
            }
            ef.tipo = tipo;
            for p in partes {
                let Some((k, v)) = p.split_once('=') else { continue };
                match k {
                    "color" => {
                        if let Some(c) = v.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok()) {
                            ef.color = 0xff00_0000 | c;
                        }
                    }
                    "duracion" => {
                        if let Ok(d) = v.parse::<u32>() {
                            ef.duracion_ms = d.clamp(50, 60_000);
                        }
                    }
                    "intensidad" => {
                        if let Ok(i) = v.parse::<u32>() {
                            ef.intensidad = i.min(100) as u8;
                        }
                    }
                    _ => {}
                }
            }
            e.poner(o, m, ef);
        }
        e
    }

    /// En texto, como lo lee `de_texto`.
    pub fn a_texto(&self) -> String {
        let mut s = String::new();
        for (o, m, e) in &self.tabla {
            s.push_str(&alloc::format!(
                "{}.{} = {} color=#{:06x} duracion={} intensidad={}\n",
                nombre(&OBJETIVOS, *o),
                nombre(&MOMENTOS, *m),
                nombre(&TIPOS, e.tipo),
                e.color & 0x00ff_ffff,
                e.duracion_ms,
                e.intensidad
            ));
        }
        s
    }
}

fn buscar<T: Copy>(tabla: &[(T, &str)], n: &str) -> Option<T> {
    tabla.iter().find(|x| x.1 == n).map(|x| x.0)
}

fn nombre<T: Copy + PartialEq>(tabla: &[(T, &'static str)], v: T) -> &'static str {
    tabla.iter().find(|x| x.0 == v).map_or("", |x| x.1)
}

/// Un seno en milésimas (de -1000 a 1000) de `fase` en milésimas de vuelta, sin coma flotante (la aproximación de
/// Bhaskara, por medias vueltas).
pub fn onda(fase: u32) -> i32 {
    let f = (fase % 1000) as i64;
    let (x, signo) = if f < 500 { (f, 1) } else { (f - 500, -1) };
    // Media vuelta: 4x(500-x) / (5·500²/4 - x(500-x)), en milésimas.
    let p = x * (500 - x);
    (signo * 4000 * p / (312_500 - p)) as i32
}

/// Un número de 0 a 999 que sale de `n` (para el titilar del neón): el mismo `n`, el mismo número.
fn azar(n: u32) -> u32 {
    let mut x = n.wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    x % 1000
}

/// Un píxel ARGB premultiplicado de `color` a `alfa` (0 a 255), en bytes como un búfer de `wl_shm`.
fn pixel(color: u32, alfa: u32) -> [u8; 4] {
    let a = alfa.min(255);
    let c = |s: u32| ((color >> s) & 0xff) * a / 255;
    (a << 24 | c(16) << 16 | c(8) << 8 | c(0)).to_le_bytes()
}

/// La tira del borde de una caja que ocupa `caja`: por dentro, en el lado izquierdo.
pub fn tira_borde(caja: Rect) -> Rect {
    Rect { x: caja.x, y: caja.y, w: ANCHO_BORDE.min(caja.w).max(0), h: caja.h.max(0) }
}

/// Los píxeles de la tira del borde (`tira_borde`) de alto `alto` a la hora `ms`: ARGB premultiplicado, `ANCHO_BORDE`
/// por fila. El de la izquierda, el núcleo del tubo; los de dentro, su halo, cada vez más tenue. Con `Tipo::Neon`, la
/// luz respira (su periodo es la duración del efecto), una onda corre hacia abajo como el gas y a ratos titila.
pub fn pixeles_borde(e: &Efecto, alto: i32, ms: u32) -> Vec<u8> {
    const HALO: [u32; ANCHO_BORDE as usize] = [255, 150, 60];
    let alto = alto.max(0) as usize;
    let mut out = Vec::with_capacity(alto * ANCHO_BORDE as usize * 4);
    let periodo = e.duracion_ms.max(200);
    // Respirar: del 78 % al 100 %. Titilar: uno de cada veinte trozos de 60 ms baja al 70 %.
    let (respira, titila) = if e.tipo == Tipo::Neon {
        (890 + onda(ms % periodo * 1000 / periodo) * 110 / 1000, if azar(ms / 60) < 50 { 700 } else { 1000 })
    } else {
        (1000, 1000)
    };
    for y in 0..alto {
        // El gas: una onda de 240 píxeles que baja en 1,6 s, del 85 % al 100 %.
        let gas = if e.tipo == Tipo::Neon { 925 + onda((y as u32 * 1000 / 240 + 1000 - ms % 1600 * 1000 / 1600) % 1000) * 75 / 1000 } else { 1000 };
        let luz = respira as u32 * gas as u32 / 1000 * titila / 1000 * e.intensidad as u32 / 100;
        for h in HALO {
            out.extend_from_slice(&pixel(e.color, h * luz / 1000));
        }
    }
    out
}

/// Un destello: el sitio de la ventana, cuándo empezó y su efecto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Destello {
    pub rect: Rect,
    pub desde_ms: u32,
    pub efecto: Efecto,
    pub cerrar: bool,
}

impl Destello {
    /// Si ya acabó a la hora `ms`.
    pub fn acabado(&self, ms: u32) -> bool {
        ms.wrapping_sub(self.desde_ms) >= self.efecto.duracion_ms
    }

    /// Las cuatro tiras por donde corre (arriba, derecha, abajo, izquierda): un píxel fuera de la ventana y dos dentro.
    pub fn tiras(&self) -> [Rect; 4] {
        let g = GRUESO_DESTELLO;
        let r = Rect { x: self.rect.x - 1, y: self.rect.y - 1, w: self.rect.w + 2, h: self.rect.h + 2 };
        [
            Rect { x: r.x, y: r.y, w: r.w, h: g },
            Rect { x: r.x + r.w - g, y: r.y + g, w: g, h: (r.h - 2 * g).max(0) },
            Rect { x: r.x, y: r.y + r.h - g, w: r.w, h: g },
            Rect { x: r.x, y: r.y + g, w: g, h: (r.h - 2 * g).max(0) },
        ]
    }

    /// Las tiras con sus píxeles a la hora `ms` (ARGB premultiplicado, cada una de su ancho por fila). Dos cometas
    /// salen de esquinas opuestas (arriba a la izquierda y abajo a la derecha) y dan media vuelta cada uno, con una cola
    /// de un cuarto del contorno que se apaga. Al cerrar, además, todo se va apagando.
    pub fn pixeles(&self, ms: u32) -> Vec<(Rect, Vec<u8>)> {
        let t = ms.wrapping_sub(self.desde_ms).min(self.efecto.duracion_ms) as i64;
        let d = self.efecto.duracion_ms.max(1) as i64;
        let tiras = self.tiras();
        let (w, h) = (tiras[0].w as i64, (tiras[1].h + 2 * GRUESO_DESTELLO) as i64);
        let contorno = 2 * (w + h);
        if contorno <= 0 {
            return Vec::new();
        }
        let cola = (contorno / 4).max(1);
        let cabeza = t * (contorno / 2 + cola) / d;
        let apagar = if self.cerrar { 1000 - t * 1000 / d } else { 1000 };
        let alfa = |s: i64| -> u32 {
            // Lo que queda detrás de la cabeza más cercana (las dos, a media vuelta una de otra).
            let mitad = contorno / 2;
            let detras = (0..2).map(|k| cabeza - (s - k * mitad).rem_euclid(contorno)).filter(|&x| (0..cola).contains(&x)).min();
            let Some(x) = detras else { return 0 };
            let f = (cola - x) * 1000 / cola;
            (255 * f * f / 1_000_000 * apagar / 1000 * self.efecto.intensidad as i64 / 100) as u32
        };
        let mut out = Vec::new();
        for (k, r) in tiras.iter().enumerate() {
            if r.w <= 0 || r.h <= 0 {
                continue;
            }
            let mut px = Vec::with_capacity((r.w * r.h * 4) as usize);
            for y in 0..r.h as i64 {
                for x in 0..r.w as i64 {
                    // Dónde cae en el contorno, contado desde arriba a la izquierda en el sentido de las agujas.
                    let s = match k {
                        0 => x,
                        1 => w + GRUESO_DESTELLO as i64 + y,
                        2 => w + h + (w - 1 - x),
                        _ => 2 * w + h + (h - 1 - GRUESO_DESTELLO as i64 - y),
                    };
                    px.extend_from_slice(&pixel(self.efecto.color, alfa(s)));
                }
            }
            out.push((*r, px));
        }
        out
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn onda_como_un_seno() {
        assert_eq!(onda(0), 0);
        assert_eq!(onda(250), 1000);
        assert_eq!(onda(500), 0);
        assert_eq!(onda(750), -1000);
        assert!((onda(125) - 707).abs() < 5, "{}", onda(125));
    }

    #[test]
    fn texto_de_ida_y_vuelta() {
        let mut e = Efectos::default();
        e.poner(Objetivo::Dock, Momento::Encima, Efecto { tipo: Tipo::Desvanecer, color: 0xff11_2233, duracion_ms: 300, intensidad: 50 });
        assert_eq!(Efectos::de_texto(&e.a_texto()), e);
    }

    #[test]
    fn texto_que_no_vale_deja_lo_de_fabrica() {
        let e = Efectos::de_texto("bordes.siempre = fijo color=#zzzzzz\nnada\nventanas.abrir = ninguno\nraro.abrir = neon\n");
        assert_eq!(e.de(Objetivo::Bordes, Momento::Siempre).tipo, Tipo::Fijo);
        assert_eq!(e.de(Objetivo::Bordes, Momento::Siempre).color, COLOR_BORDE);
        assert_eq!(e.de(Objetivo::Ventanas, Momento::Abrir).tipo, Tipo::Ninguno);
        assert_eq!(e.de(Objetivo::Ventanas, Momento::Cerrar).tipo, Tipo::Destello);
        assert_eq!(e.de(Objetivo::Iconos, Momento::Abrir).tipo, Tipo::Ninguno);
    }

    #[test]
    fn el_neon_cambia_con_el_tiempo_y_el_fijo_no() {
        let neon = Efectos::default().de(Objetivo::Bordes, Momento::Siempre);
        assert_eq!(pixeles_borde(&neon, 10, 0).len(), 10 * ANCHO_BORDE as usize * 4);
        assert_ne!(pixeles_borde(&neon, 10, 0), pixeles_borde(&neon, 10, 650));
        let fijo = Efecto { tipo: Tipo::Fijo, ..neon };
        assert_eq!(pixeles_borde(&fijo, 10, 0), pixeles_borde(&fijo, 10, 650));
        // El núcleo, opaco y del color; el halo, más tenue.
        assert_eq!(&pixeles_borde(&fijo, 1, 0)[..4], &COLOR_BORDE.to_le_bytes());
        assert!(pixeles_borde(&fijo, 1, 0)[7] < 255);
    }

    #[test]
    fn el_destello_recorre_el_contorno_y_acaba() {
        let d = Destello { rect: Rect { x: 10, y: 10, w: 100, h: 60 }, desde_ms: 1000, efecto: Efectos::default().de(Objetivo::Ventanas, Momento::Abrir), cerrar: false };
        let luz = |ms| d.pixeles(ms).iter().map(|(_, px)| px.chunks(4).filter(|p| p[3] > 0).count()).sum::<usize>();
        assert!(luz(1000) <= 6, "al empezar, solo las dos cabezas");
        assert!(luz(1300) > 50, "a media, se ve");
        assert!(!d.acabado(1599) && d.acabado(1600));
        let t = d.tiras();
        assert_eq!(t[0], Rect { x: 9, y: 9, w: 102, h: 3 });
        assert_eq!(t[3], Rect { x: 9, y: 12, w: 3, h: 56 });
    }
}
