//! S58, paso 1 (`docs/diseño/S58-animaciones-del-mosaico.md`): las curvas de las animaciones, con enteros (el
//! compositor no tiene FPU).
//!
//! - **Bézier cúbica**, como las de Hyprland: cuatro números, los dos puntos de control (x1, y1) y (x2, y2), con los
//!   extremos en (0, 0) y (1, 1). La x es el tiempo y la y el avance; una y que pasa de 1 se pasa del sitio y vuelve
//!   (el rebote de "overshot"). Se evalúa por una tabla de `PUNTOS_TABLA` puntos de la curva, entre los que se
//!   interpola.
//! - **Muelle amortiguado**, como niri: su rigidez y su amortiguación (la razón de amortiguación: 1 es la crítica, que
//!   llega sin pasarse; por debajo, se pasa y vuelve; por encima, llega más despacio). Se resuelve por pasos de tiempo
//!   fijos (`PASO_MUELLE_MS`) y dura lo que tarde en pararse, no lo que se le diga.
//!
//! Todo va en milésimas: el tiempo de la curva, de 0 a 1000; el avance, 0 al empezar y 1000 al acabar (por el camino
//! puede pasar de 1000 o bajar de 0).
//!
//! Lo usa el compositor (`escena`) y, por `kit::curvas`, quien quiera animar algo con las mismas curvas (la vista previa
//! de Ajustes). Vive aquí y no en el kit porque el kit depende de este crate, y no al revés.

use alloc::vec::Vec;

/// Los puntos de la tabla de una bézier (uno más que tramos).
pub const PUNTOS_TABLA: usize = 65;
/// El paso de la simulación del muelle, en milisegundos.
pub const PASO_MUELLE_MS: u32 = 1;
/// Lo más que dura un muelle, aunque no se haya parado.
pub const MAX_MUELLE_MS: u32 = 4000;
/// Cada cuánto se guarda la posición del muelle en su tabla, en milisegundos.
const MUESTRA_MUELLE_MS: u32 = 4;

/// Una curva, con sus números (todo en milésimas, salvo la rigidez).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curva {
    /// Avance proporcional al tiempo.
    Lineal,
    /// Los dos puntos de control, en milésimas. Las x se recortan a 0..=1000 (si no, la curva volvería atrás en el
    /// tiempo); las y pueden salirse (de -1000 a 3000).
    Bezier { x1: i16, y1: i16, x2: i16, y2: i16 },
    /// La rigidez (de 1 a 10000; la de niri de serie, 800) y la amortiguación en milésimas (de 50 a 3000; 1000, la
    /// crítica).
    Muelle { rigidez: u16, amortiguacion: u16 },
}

impl Curva {
    /// Una bézier con sus números tal cual (en milésimas), ya recortados.
    pub const fn bezier(x1: i16, y1: i16, x2: i16, y2: i16) -> Curva {
        const fn entre(v: i16, a: i16, b: i16) -> i16 {
            if v < a { a } else if v > b { b } else { v }
        }
        Curva::Bezier { x1: entre(x1, 0, 1000), y1: entre(y1, -1000, 3000), x2: entre(x2, 0, 1000), y2: entre(y2, -1000, 3000) }
    }

    pub const fn muelle(rigidez: u16, amortiguacion: u16) -> Curva {
        let r = if rigidez < 1 { 1 } else if rigidez > 10000 { 10000 } else { rigidez };
        let a = if amortiguacion < 50 { 50 } else if amortiguacion > 3000 { 3000 } else { amortiguacion };
        Curva::Muelle { rigidez: r, amortiguacion: a }
    }

    /// Lee una curva del texto de los ajustes: `linear`, `bezier:x1,y1,x2,y2` (con decimales, como en Hyprland:
    /// `bezier:0.05,0.9,0.1,1.05`) o `spring:rigidez:amortiguación` (`spring:800:0.6`, como niri).
    pub fn de_texto(t: &str) -> Option<Curva> {
        if t == "linear" {
            return Some(Curva::Lineal);
        }
        if let Some(r) = t.strip_prefix("bezier:") {
            let mut n = r.split(',').map(|x| milesimas(x.trim()));
            let (x1, y1, x2, y2) = (n.next()??, n.next()??, n.next()??, n.next()??);
            if n.next().is_some() {
                return None;
            }
            let c = |v: i32| v.clamp(-1000, 3000) as i16;
            return Some(Curva::bezier(c(x1), c(y1), c(x2), c(y2)));
        }
        if let Some(r) = t.strip_prefix("spring:") {
            let (k, a) = r.split_once(':')?;
            let k: u32 = k.trim().parse().ok()?;
            let a = milesimas(a.trim())?;
            return Some(Curva::muelle(k.min(10000) as u16, a.clamp(0, 3000) as u16));
        }
        None
    }

    /// En texto, como lo lee `de_texto`.
    pub fn a_texto(&self) -> alloc::string::String {
        match *self {
            Curva::Lineal => "linear".into(),
            Curva::Bezier { x1, y1, x2, y2 } => {
                alloc::format!("bezier:{},{},{},{}", decimal(x1 as i32), decimal(y1 as i32), decimal(x2 as i32), decimal(y2 as i32))
            }
            Curva::Muelle { rigidez, amortiguacion } => alloc::format!("spring:{}:{}", rigidez, decimal(amortiguacion as i32)),
        }
    }

    /// Si es un muelle (su duración es la suya, no la que se le diga).
    pub fn es_muelle(&self) -> bool {
        matches!(self, Curva::Muelle { .. })
    }
}

/// "0.05" o "-1.2" o "1" en milésimas (hasta tres decimales; los demás se ignoran).
fn milesimas(t: &str) -> Option<i32> {
    let (signo, t) = match t.strip_prefix('-') {
        Some(r) => (-1, r),
        None => (1, t),
    };
    let (ent, dec) = t.split_once('.').unwrap_or((t, ""));
    if ent.is_empty() && dec.is_empty() {
        return None;
    }
    let e: i32 = if ent.is_empty() { 0 } else { ent.parse().ok()? };
    if e > 100 || !dec.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut d = 0;
    for b in dec.bytes().chain(core::iter::repeat(b'0')).take(3) {
        d = d * 10 + (b - b'0') as i32;
    }
    Some(signo * (e * 1000 + d))
}

/// Milésimas en texto con decimales ("0.05", "1", "-0.2").
fn decimal(v: i32) -> alloc::string::String {
    let (s, a) = if v < 0 { ("-", -v) } else { ("", v) };
    let (e, d) = (a / 1000, a % 1000);
    if d == 0 {
        return alloc::format!("{}{}", s, e);
    }
    let mut t = alloc::format!("{}{}.{:03}", s, e, d);
    while t.ends_with('0') {
        t.pop();
    }
    t
}

/// Un punto de una bézier de extremos (0, 0) y (1000, 1000) a la altura `t` de 0 a `T` (en milésimas).
fn punto_bezier(p1: i32, p2: i32, t: i64) -> i32 {
    const T: i64 = 4096;
    let u = T - t;
    let v = 3 * u * u * t * p1 as i64 + 3 * u * t * t * p2 as i64 + t * t * t * 1000;
    (v / (T * T * T)) as i32
}

/// Una curva lista para evaluar: la tabla de la bézier o las posiciones del muelle, y lo que dura.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Avance {
    curva: Curva,
    duracion_ms: u32,
    /// Bézier: los puntos (x, y) en milésimas. Muelle: la posición cada `MUESTRA_MUELLE_MS`.
    tabla: Vec<(i32, i32)>,
}

impl Avance {
    /// `curva` en `duracion_ms` (la de un muelle es la suya: lo que tarda en pararse).
    pub fn new(curva: Curva, duracion_ms: u32) -> Avance {
        match curva {
            Curva::Lineal => Avance { curva, duracion_ms: duracion_ms.max(1), tabla: Vec::new() },
            Curva::Bezier { x1, y1, x2, y2 } => {
                let tabla = (0..PUNTOS_TABLA as i64)
                    .map(|k| {
                        let t = k * 4096 / (PUNTOS_TABLA as i64 - 1);
                        (punto_bezier(x1 as i32, x2 as i32, t), punto_bezier(y1 as i32, y2 as i32, t))
                    })
                    .collect();
                Avance { curva, duracion_ms: duracion_ms.max(1), tabla }
            }
            Curva::Muelle { rigidez, amortiguacion } => {
                let (tabla, d) = simular_muelle(rigidez as i64, amortiguacion as i64);
                Avance { curva, duracion_ms: d, tabla }
            }
        }
    }

    pub fn curva(&self) -> Curva {
        self.curva
    }

    /// Lo que dura, en milisegundos.
    pub fn duracion(&self) -> u32 {
        self.duracion_ms
    }

    /// Si a los `t` milisegundos ya acabó.
    pub fn acabado(&self, t: u32) -> bool {
        t >= self.duracion_ms
    }

    /// El avance a los `t` milisegundos, en milésimas: 0 al empezar, 1000 al acabar (y desde entonces).
    pub fn en(&self, t: u32) -> i32 {
        if t >= self.duracion_ms {
            return 1000;
        }
        match self.curva {
            Curva::Lineal => (t as u64 * 1000 / self.duracion_ms as u64) as i32,
            Curva::Bezier { .. } => {
                let x = (t as u64 * 1000 / self.duracion_ms as u64) as i32;
                // El tramo de la tabla donde cae x (las x crecen siempre: sus puntos de control están entre 0 y 1).
                let k = self.tabla.partition_point(|p| p.0 <= x).clamp(1, self.tabla.len() - 1);
                let ((xa, ya), (xb, yb)) = (self.tabla[k - 1], self.tabla[k]);
                if xb <= xa { yb } else { ya + (yb - ya) * (x - xa) / (xb - xa) }
            }
            Curva::Muelle { .. } => {
                let k = (t / MUESTRA_MUELLE_MS) as usize;
                let resto = (t % MUESTRA_MUELLE_MS) as i32;
                let a = self.tabla.get(k).map_or(1000, |p| p.1);
                let b = self.tabla.get(k + 1).map_or(1000, |p| p.1);
                a + (b - a) * resto / MUESTRA_MUELLE_MS as i32
            }
        }
    }

    /// Un valor de `desde` a `hasta` a los `t` milisegundos (pasándose, si la curva se pasa).
    pub fn entre(&self, desde: i32, hasta: i32, t: u32) -> i32 {
        desde + ((hasta as i64 - desde as i64) * self.en(t) as i64 / 1000) as i32
    }
}

/// El muelle de rigidez `k` y amortiguación `a` (milésimas), de 0 a 1 con masa 1, por pasos de `PASO_MUELLE_MS`
/// (Euler semiimplícito, en millonésimas). Devuelve la posición en milésimas cada `MUESTRA_MUELLE_MS` y lo que tarda
/// en pararse: cuando está a menos de una milésima del sitio y casi quieto.
fn simular_muelle(k: i64, a: i64) -> (Vec<(i32, i32)>, u32) {
    const UNO: i64 = 1_000_000;
    // La amortiguación de verdad: a · 2·√k (√k en milésimas, para no perder decimales).
    let raiz_k = ((k * 1_000_000) as u64).isqrt() as i64;
    let c = a * 2 * raiz_k / 1000; // en milésimas de 1/s
    let (mut x, mut v) = (0i64, 0i64); // millonésimas y millonésimas por segundo
    let mut tabla = alloc::vec![(0, 0)];
    let mut t = 0;
    while t < MAX_MUELLE_MS {
        let fuerza = -k * (x - UNO) - c * v / 1000;
        v += fuerza * PASO_MUELLE_MS as i64 / 1000;
        x += v * PASO_MUELLE_MS as i64 / 1000;
        t += PASO_MUELLE_MS;
        if t % MUESTRA_MUELLE_MS == 0 {
            tabla.push((t as i32, (x / 1000) as i32));
        }
        if (x - UNO).abs() < 1000 && v.abs() < 50_000 {
            break;
        }
    }
    // Que acabe en su sitio exacto.
    tabla.push((t as i32 + MUESTRA_MUELLE_MS as i32, 1000));
    (tabla, t.max(1))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_bezier_pasa_por_sus_extremos() {
        for c in [Curva::bezier(250, 100, 250, 1000), Curva::bezier(50, 900, 100, 1050), Curva::bezier(0, 0, 1000, 1000)] {
            let a = Avance::new(c, 300);
            assert_eq!(a.en(0), 0, "{:?}", c);
            assert_eq!(a.en(300), 1000, "{:?}", c);
            assert_eq!(a.en(5000), 1000, "{:?}", c);
            // Crece (estas no bajan) y a media duración está a medio camino o más (las de salida rápida).
            let mut antes = -1;
            for t in 0..=300 {
                let v = a.en(t);
                assert!(v >= antes - 2, "{:?} baja en {}: {} -> {}", c, t, antes, v);
                antes = v;
            }
        }
        // La lineal de la bézier (puntos en la diagonal): casi la lineal.
        let a = Avance::new(Curva::bezier(333, 333, 667, 667), 1000);
        for t in [100, 250, 500, 900] {
            assert!((a.en(t) - t as i32).abs() <= 3, "{}: {}", t, a.en(t));
        }
    }

    #[test]
    fn la_bezier_que_pasa_de_uno_se_pasa_y_vuelve() {
        // La "overshot" de Hyprland.
        let a = Avance::new(Curva::bezier(50, 900, 100, 1100), 400);
        let max = (0..400).map(|t| a.en(t)).max().unwrap();
        assert!(max > 1010, "{}", max);
        assert_eq!(a.en(400), 1000);
    }

    #[test]
    fn el_muelle_poco_amortiguado_se_pasa_y_acaba_en_su_sitio() {
        let a = Avance::new(Curva::muelle(800, 400), 0);
        let d = a.duracion();
        assert!(d > 200 && d < MAX_MUELLE_MS, "{}", d);
        assert_eq!(a.en(0), 0);
        let max = (0..d).map(|t| a.en(t)).max().unwrap();
        assert!(max > 1050, "se pasa: {}", max);
        // Y vuelve por debajo, como un muelle.
        let tras = (0..d).position(|t| a.en(t) == max).unwrap() as u32;
        assert!((tras..d).any(|t| a.en(t) < 1000));
        assert_eq!(a.en(d), 1000);
        assert!((a.en(d - 1) - 1000).abs() <= 2);
    }

    #[test]
    fn el_muelle_critico_no_se_pasa() {
        let a = Avance::new(Curva::muelle(800, 1000), 0);
        let d = a.duracion();
        assert!((0..=d).all(|t| a.en(t) <= 1001), "no se pasa");
        assert!(a.en(d / 4) > 300, "pero va deprisa: {}", a.en(d / 4));
        // Más rígido, más corto.
        assert!(Avance::new(Curva::muelle(2000, 1000), 0).duracion() < d);
    }

    #[test]
    fn la_lineal_y_entre() {
        let a = Avance::new(Curva::Lineal, 200);
        assert_eq!(a.en(50), 250);
        assert_eq!(a.entre(100, 300, 100), 200);
        assert_eq!(a.entre(300, 100, 100), 200);
        assert!(a.acabado(200) && !a.acabado(199));
    }

    #[test]
    fn curvas_en_texto() {
        assert_eq!(Curva::de_texto("bezier:0.05,0.9,0.1,1.05"), Some(Curva::bezier(50, 900, 100, 1050)));
        assert_eq!(Curva::de_texto("spring:800:0.6"), Some(Curva::muelle(800, 600)));
        assert_eq!(Curva::de_texto("linear"), Some(Curva::Lineal));
        assert_eq!(Curva::de_texto("bezier:0.1,0.2"), None);
        assert_eq!(Curva::de_texto("spring:x:1"), None);
        assert_eq!(Curva::de_texto("nada"), None);
        // Las x fuera de 0..1, recortadas.
        assert_eq!(Curva::de_texto("bezier:-1,0,2,1"), Some(Curva::bezier(0, 0, 1000, 1000)));
        for c in [Curva::bezier(50, 900, 100, 1050), Curva::muelle(800, 600), Curva::Lineal, Curva::bezier(0, -200, 1000, 1000)] {
            assert_eq!(Curva::de_texto(&c.a_texto()), Some(c), "{}", c.a_texto());
        }
    }
}
