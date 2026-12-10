//! El paso de un fondo a otro, como los de DMS: fundido, barrido (con el borde suave), un círculo que crece desde un
//! punto (el ratón) y disolver (por cuadros, a lo Amiga). S57, paso 3: persiana, rombos, espiral, píxeles que crecen,
//! desplazar (lo nuevo empuja a lo de antes) y cortina (se abre desde el centro). Cada paso lleva `vista` (lo que se ve) un poco más hacia
//! `nueva` y dice qué rectángulos cambió: el compositor solo compone eso (en el barrido y el círculo, una franja o un
//! anillo; el fundido, toda la pantalla).
//!
//! Sin copia del fondo de antes: el borde suave se hace hacia lo nuevo desde lo que ya se ve. Si un píxel lleva la
//! parte `a` de lo nuevo y tiene que llevar `b`, se mueve `(b - a) / (1 - a)` de lo que le falta (`avanzar`); así el
//! resultado es el mismo que mezclar el de antes y el nuevo en `b`, y basta con dos marcos (lo que se ve y lo nuevo).
//!
//! El ritmo lo pone el reloj: cada paso mira cuánto tiempo ha pasado, así que si un cuadro llega tarde la transición
//! no se alarga, da un salto mayor. La curva es suave al empezar y al acabar.

use super::{juntar, mezcla, Marco};
use crate::lienzo::Rect;
use alloc::vec::Vec;

/// La escala del avance (4096 es entero).
pub const ENTERO: u32 = 4096;
/// El borde suave del barrido y del círculo, en píxeles.
pub const BORDE_BARRIDO: i32 = 64;
pub const BORDE_CIRCULO: i32 = 28;
/// El lado de los cuadros de disolver, y las filas de cada banda al juntar los daños.
pub const CUADRO: i32 = 16;
const BANDA: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lado {
    /// Entra por la izquierda.
    Izquierda,
    Derecha,
    Arriba,
    Abajo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clase {
    Ninguna,
    Fundido,
    Barrido(Lado),
    /// Desde (x, y) de la pantalla (puede estar fuera: crece igual hasta cubrirla).
    Circulo(i32, i32),
    Disolver,
    /// S57: tablillas horizontales que se llenan de arriba abajo, todas a la vez.
    Persiana,
    /// Rombos que crecen desde el centro de cada casilla.
    Rombos,
    /// Cuadros que pasan en espiral, de fuera hacia dentro.
    Espiral,
    /// Cuadrados que crecen desde el centro de cada casilla, cada uno a su tiempo (revuelto).
    Pixeles,
    /// Lo nuevo entra por un lado y empuja a lo de antes, que sale por el otro.
    Desplazar(Lado),
    /// Se abre desde el centro hacia los lados, con el borde suave.
    Cortina,
}

/// S57: el alto de las tablillas de la persiana, y el lado de las casillas de los rombos, la espiral y los píxeles.
pub const TABLILLA: i32 = 48;
pub const CASILLA: i32 = 64;
pub const CUADRO_ESPIRAL: i32 = 32;
pub const CASILLA_PIXELES: i32 = 32;
/// El borde suave de la cortina.
pub const BORDE_CORTINA: i32 = 48;

impl Clase {
    pub const NOMBRES: [&'static str; 12] = ["none", "fade", "wipe", "circle", "dissolve", "random", "blinds", "diamonds", "spiral", "pixels", "slide", "curtain"];

    pub fn nombre(self) -> &'static str {
        match self {
            Clase::Ninguna => "none",
            Clase::Fundido => "fade",
            Clase::Barrido(_) => "wipe",
            Clase::Circulo(..) => "circle",
            Clase::Disolver => "dissolve",
            Clase::Persiana => "blinds",
            Clase::Rombos => "diamonds",
            Clase::Espiral => "spiral",
            Clase::Pixeles => "pixels",
            Clase::Desplazar(_) => "slide",
            Clase::Cortina => "curtain",
        }
    }

    /// De su nombre en el fichero de ajustes. "random" elige una con `azar` (y el círculo sale de `punto`).
    pub fn de_nombre(t: &str, punto: (i32, i32), azar: u32) -> Option<Clase> {
        Some(match t.trim().to_ascii_lowercase().as_str() {
            "none" => Clase::Ninguna,
            "fade" => Clase::Fundido,
            "wipe" => Clase::Barrido(Lado::Izquierda),
            "circle" => Clase::Circulo(punto.0, punto.1),
            "dissolve" => Clase::Disolver,
            "blinds" => Clase::Persiana,
            "diamonds" => Clase::Rombos,
            "spiral" => Clase::Espiral,
            "pixels" => Clase::Pixeles,
            "slide" => Clase::Desplazar(Lado::Derecha),
            "curtain" => Clase::Cortina,
            "random" => match azar % 12 {
                0 => Clase::Fundido,
                1 => Clase::Barrido(Lado::Izquierda),
                2 => Clase::Barrido(Lado::Abajo),
                3 => Clase::Disolver,
                4 => Clase::Barrido(Lado::Derecha),
                5 => Clase::Persiana,
                6 => Clase::Rombos,
                7 => Clase::Espiral,
                8 => Clase::Pixeles,
                9 => Clase::Desplazar(if azar & 0x100 != 0 { Lado::Izquierda } else { Lado::Derecha }),
                10 => Clase::Cortina,
                _ => Clase::Circulo(punto.0, punto.1),
            },
            _ => return None,
        })
    }
}

pub struct Transicion {
    pub clase: Clase,
    pub dur_ms: u32,
    ancho: i32,
    alto: i32,
    /// Lo que va hecho (de 0 a `ENTERO`, ya con la curva).
    hecho: u32,
    /// Cuántos pasos se han dado (para medir).
    pub pasos: u32,
}

/// La curva: suave al empezar y al acabar (3t² − 2t³), en 1/4096.
pub fn suave(t: u32) -> u32 {
    let t = t.min(ENTERO) as u64;
    ((t * t * (3 * ENTERO as u64 - 2 * t)) / (ENTERO as u64 * ENTERO as u64)) as u32
}

/// Lleva `d` de llevar `a` de `n` a llevar `b` (en 1/4096).
#[inline]
pub fn avanzar(d: u32, n: u32, a: u32, b: u32) -> u32 {
    if b >= ENTERO {
        return n;
    }
    if b <= a {
        return d;
    }
    mezcla(d, n, (b - a) * 256 / (ENTERO - a))
}

/// Raíz entera.
fn raiz(v: i64) -> i64 {
    if v <= 0 { 0 } else { (v as u64).isqrt() as i64 }
}

impl Transicion {
    pub fn nueva(clase: Clase, dur_ms: u32, ancho: usize, alto: usize) -> Transicion {
        Transicion { clase, dur_ms: dur_ms.clamp(1, 10_000), ancho: ancho as i32, alto: alto as i32, hecho: 0, pasos: 0 }
    }

    pub fn terminada(&self) -> bool {
        self.hecho >= ENTERO
    }

    /// Da el paso de cuando han pasado `ms` desde que empezó: cambia `vista` hacia `nueva` y dice lo que cambió.
    pub fn paso(&mut self, ms: u32, vista: &mut Marco, nueva: &Marco) -> Vec<Rect> {
        if self.terminada() || vista.ancho != nueva.ancho || vista.alto != nueva.alto || vista.ancho as i32 != self.ancho || vista.alto as i32 != self.alto {
            self.hecho = ENTERO;
            return Vec::new();
        }
        let lineal = if self.clase == Clase::Ninguna { ENTERO } else { ((ms as u64 * ENTERO as u64) / self.dur_ms as u64).min(ENTERO as u64) as u32 };
        let (a, b) = (self.hecho, suave(lineal));
        if b <= a && b < ENTERO {
            return Vec::new();
        }
        self.hecho = b.max(a);
        self.pasos += 1;
        let todo = vista.rect();
        match self.clase {
            Clase::Ninguna => {
                vista.copiar_de(nueva, todo);
                alloc::vec![todo]
            }
            Clase::Fundido => {
                for y in 0..vista.alto {
                    let (v, n) = (vista.fila(y), nueva.fila_de(y));
                    for (d, &s) in v.iter_mut().zip(n) {
                        *d = avanzar(*d, s, a, b);
                    }
                }
                alloc::vec![todo]
            }
            Clase::Barrido(lado) => self.barrido(lado, a, b, vista, nueva),
            Clase::Circulo(cx, cy) => self.circulo(cx, cy, a, b, vista, nueva),
            Clase::Disolver => self.disolver(a, b, vista, nueva),
            Clase::Persiana => self.persiana(a, b, vista, nueva),
            Clase::Rombos => self.casillas(a, b, vista, nueva, true),
            Clase::Pixeles => self.casillas(a, b, vista, nueva, false),
            Clase::Espiral => self.espiral(a, b, vista, nueva),
            Clase::Desplazar(lado) => self.desplazar(lado, a, b, vista, nueva),
            Clase::Cortina => self.cortina(a, b, vista, nueva),
        }
    }

    /// El borde avanza de un lado a otro; detrás de él, `BORDE_BARRIDO` píxeles de mezcla.
    fn barrido(&self, lado: Lado, a: u32, b: u32, vista: &mut Marco, nueva: &Marco) -> Vec<Rect> {
        let horizontal = matches!(lado, Lado::Izquierda | Lado::Derecha);
        let largo = if horizontal { self.ancho } else { self.alto };
        let f = BORDE_BARRIDO;
        // Dónde está el borde (en la dirección del barrido, desde donde entra), de -f a largo + f... con `a` y con `b`.
        let borde = |p: u32| (p as i64 * (largo + f) as i64 / ENTERO as i64) as i32;
        let (e0, e1) = (borde(a), borde(b));
        // Lo que lleva de nuevo la posición `t` (contada desde donde entra) con el borde en `e`.
        let parte = |e: i32, t: i32| -> u32 {
            if t < e - f {
                ENTERO
            } else if t >= e {
                0
            } else {
                ((e - t) as u32 * ENTERO) / f as u32
            }
        };
        let (t0, t1) = ((e0 - f).max(0), e1.min(largo));
        if t1 <= t0 {
            return Vec::new();
        }
        let r = match lado {
            Lado::Izquierda => Rect::new(t0, 0, t1 - t0, self.alto),
            Lado::Derecha => Rect::new(self.ancho - t1, 0, t1 - t0, self.alto),
            Lado::Arriba => Rect::new(0, t0, self.ancho, t1 - t0),
            Lado::Abajo => Rect::new(0, self.alto - t1, self.ancho, t1 - t0),
        };
        let fin = b >= ENTERO;
        for y in r.y..r.y + r.h {
            let n = nueva.fila_de(y as usize);
            let v = vista.fila(y as usize);
            for x in r.x..r.x + r.w {
                let t = match lado {
                    Lado::Izquierda => x,
                    Lado::Derecha => self.ancho - 1 - x,
                    Lado::Arriba => y,
                    Lado::Abajo => self.alto - 1 - y,
                };
                let (pa, pb) = (parte(e0, t), if fin { ENTERO } else { parte(e1, t) });
                v[x as usize] = avanzar(v[x as usize], n[x as usize], pa, pb);
            }
        }
        alloc::vec![r]
    }

    /// Un círculo que crece desde (cx, cy) hasta cubrir la pantalla, con el borde suave. Solo se toca el anillo que
    /// cambia; los daños, dos rectángulos por banda de filas (a izquierda y derecha del centro).
    fn circulo(&self, cx: i32, cy: i32, a: u32, b: u32, vista: &mut Marco, nueva: &Marco) -> Vec<Rect> {
        let f = BORDE_CIRCULO as i64;
        let (cx6, cy6) = (cx as i64, cy as i64);
        let esquinas = [(0i64, 0i64), (self.ancho as i64, 0), (0, self.alto as i64), (self.ancho as i64, self.alto as i64)];
        let lejos = esquinas.iter().map(|&(x, y)| raiz((x - cx6) * (x - cx6) + (y - cy6) * (y - cy6))).max().unwrap_or(0) + 1;
        let radio = |p: u32| p as i64 * (lejos + f) / ENTERO as i64;
        let (r0, r1) = (radio(a), radio(b));
        let fin = b >= ENTERO;
        let parte = |r: i64, d: i64| -> u32 {
            if d <= r - f {
                ENTERO
            } else if d >= r {
                0
            } else {
                ((r - d) as u64 * ENTERO as u64 / f as u64) as u32
            }
        };
        let mut danos: Vec<Rect> = Vec::new();
        let (mut izq, mut der) = (Rect::default(), Rect::default());
        let mut banda = -1;
        let y_desde = (cy6 - r1).max(0) as i32;
        let y_hasta = ((cy6 + r1 + 1).min(self.alto as i64)) as i32;
        for y in y_desde..y_hasta {
            if y / BANDA != banda {
                for r in [izq, der] {
                    if !r.vacio() {
                        danos.push(r);
                    }
                }
                (izq, der, banda) = (Rect::default(), Rect::default(), y / BANDA);
            }
            let dy = y as i64 - cy6;
            // Fuera: lo que llega a tocar `b`; dentro: lo que ya era nuevo del todo con `a` (r0 - f).
            let fuera = raiz(r1 * r1 - dy * dy);
            if r1 <= dy.abs() {
                continue;
            }
            let dentro = if r0 - f > dy.abs() { raiz((r0 - f) * (r0 - f) - dy * dy) } else { -1 };
            let n = nueva.fila_de(y as usize);
            let v = vista.fila(y as usize);
            // Los dos tramos: [cx - fuera, cx - dentro) y (cx + dentro, cx + fuera].
            let tramos = [(cx6 - fuera, cx6 - dentro), (cx6 + dentro + 1, cx6 + fuera + 1)];
            for (k, &(x0, x1)) in tramos.iter().enumerate() {
                let (x0, x1) = (x0.max(0), x1.min(self.ancho as i64));
                if x1 <= x0 {
                    continue;
                }
                for x in x0..x1 {
                    let dx = x - cx6;
                    let d = raiz(dx * dx + dy * dy);
                    let (pa, pb) = (parte(r0, d), if fin { ENTERO } else { parte(r1, d) });
                    v[x as usize] = avanzar(v[x as usize], n[x as usize], pa, pb);
                }
                let r = Rect::new(x0 as i32, y, (x1 - x0) as i32, 1);
                if k == 0 { izq = juntar(izq, r) } else { der = juntar(der, r) }
            }
        }
        for r in [izq, der] {
            if !r.vacio() {
                danos.push(r);
            }
        }
        // Los dos de una banda que se tocan, uno solo.
        let mut juntos: Vec<Rect> = Vec::new();
        for r in danos {
            match juntos.last_mut() {
                Some(u) if u.y == r.y && u.h == r.h && r.x <= u.x + u.w => *u = juntar(*u, r),
                _ => juntos.push(r),
            }
        }
        juntos
    }

    /// Cuadros de `CUADRO` × `CUADRO` que pasan a lo nuevo en un orden revuelto (el mismo siempre), como una cortinilla
    /// de vídeo del Amiga. Daños: lo que cambió en cada fila de cuadros.
    fn disolver(&self, a: u32, b: u32, vista: &mut Marco, nueva: &Marco) -> Vec<Rect> {
        let (cw, ch) = ((self.ancho + CUADRO - 1) / CUADRO, (self.alto + CUADRO - 1) / CUADRO);
        let mut danos = Vec::new();
        for by in 0..ch {
            let mut fila = Rect::default();
            for bx in 0..cw {
                // Cuándo le toca (de 0 a 4095): un revuelto de su número.
                let mut h = (by as u32).wrapping_mul(0x9E37_79B1) ^ (bx as u32).wrapping_mul(0x85EB_CA77);
                h ^= h >> 15;
                h = h.wrapping_mul(0x2C1B_3C6D);
                h ^= h >> 12;
                let turno = h % ENTERO;
                if turno < a || (turno >= b && b < ENTERO) {
                    continue;
                }
                let r = Rect::new(bx * CUADRO, by * CUADRO, CUADRO, CUADRO).cruce(vista.rect());
                vista.copiar_de(nueva, r);
                fila = juntar(fila, r);
            }
            if !fila.vacio() {
                danos.push(fila);
            }
        }
        danos
    }
    /// S57: tablillas de `TABLILLA` filas que se llenan de arriba abajo a la vez. Solo las filas que pasan a lo nuevo
    /// en este paso; los daños, una franja por tablilla.
    fn persiana(&self, a: u32, b: u32, vista: &mut Marco, nueva: &Marco) -> Vec<Rect> {
        let filas = |p: u32| (p as i64 * TABLILLA as i64 / ENTERO as i64) as i32;
        let (f0, f1) = (filas(a), if b >= ENTERO { TABLILLA } else { filas(b) });
        if f1 <= f0 {
            return Vec::new();
        }
        let mut danos = Vec::new();
        let mut y0 = 0;
        while y0 < self.alto {
            let r = Rect::new(0, y0 + f0, self.ancho, f1 - f0).cruce(vista.rect());
            if !r.vacio() {
                vista.copiar_de(nueva, r);
                danos.push(r);
            }
            y0 += TABLILLA;
        }
        danos
    }

    /// S57: en cada casilla, una figura que crece desde su centro hasta cubrirla: un rombo (`rombo`; todas a la vez) o
    /// un cuadrado (los píxeles que crecen, cada casilla a su tiempo, revuelto). Se toca solo lo que entra en la figura
    /// en este paso; los daños, lo que cambió en cada fila de casillas.
    fn casillas(&self, a: u32, b: u32, vista: &mut Marco, nueva: &Marco, rombo: bool) -> Vec<Rect> {
        let lado = if rombo { CASILLA } else { CASILLA_PIXELES };
        let medio = lado / 2;
        let (cw, ch) = ((self.ancho + lado - 1) / lado, (self.alto + lado - 1) / lado);
        // El rombo cubre la casilla con un "radio" (|dx| + |dy|) de `lado`; el cuadrado, con medio lado.
        let max = if rombo { lado } else { medio };
        let fin = b >= ENTERO;
        let mut danos = Vec::new();
        for by in 0..ch {
            let mut fila = Rect::default();
            for bx in 0..cw {
                // Cuándo empieza y cuándo acaba esta casilla (en 1/4096 del total): los rombos, todos a la vez; los
                // cuadrados, empiezan cada uno en un momento de la primera mitad y crecen durante la otra mitad.
                let (t0, t1) = if rombo {
                    (0u32, ENTERO)
                } else {
                    let mut h = (by as u32).wrapping_mul(0x9E37_79B1) ^ (bx as u32).wrapping_mul(0x85EB_CA77) ^ 0x5bd1_e995;
                    h ^= h >> 15;
                    h = h.wrapping_mul(0x2C1B_3C6D);
                    h ^= h >> 12;
                    let t0 = h % (ENTERO / 2);
                    (t0, t0 + ENTERO / 2)
                };
                let radio = |p: u32| -> i32 {
                    if p <= t0 {
                        -1
                    } else if p >= t1 {
                        max
                    } else {
                        ((p - t0) as i64 * (max + 1) as i64 / (t1 - t0) as i64) as i32 - 1
                    }
                };
                let (r0, r1) = (radio(a), if fin { max } else { radio(b) });
                if r1 <= r0 {
                    continue;
                }
                let (cx, cy) = (bx * lado + medio, by * lado + medio);
                let casilla = Rect::new(bx * lado, by * lado, lado, lado).cruce(vista.rect());
                if casilla.vacio() {
                    continue;
                }
                let mut tocado = Rect::default();
                for y in casilla.y..casilla.y + casilla.h {
                    let dy = (y - cy).abs();
                    // El tramo de la fila dentro de la figura de radio r: [cx - m, cx + m) (m < 0: nada).
                    let ancho = |r: i32| -> i32 { if rombo { r - dy } else if dy <= r { r } else { -1 } };
                    let (m0, m1) = (ancho(r0), ancho(r1));
                    if m1 < 0 || m1 <= m0 {
                        continue;
                    }
                    let n = nueva.fila_de(y as usize);
                    let v = vista.fila(y as usize);
                    let (x_a, x_b) = (casilla.x, casilla.x + casilla.w);
                    // Lo nuevo de este paso: dentro de m1 y fuera de m0 (los dos trozos de los lados).
                    let tramos = if m0 < 0 { [(cx - m1 - 1, cx + m1 + 1), (0, 0)] } else { [(cx - m1 - 1, cx - m0 - 1), (cx + m0 + 1, cx + m1 + 1)] };
                    for (x0, x1) in tramos {
                        let (x0, x1) = (x0.max(x_a), x1.min(x_b));
                        if x1 > x0 {
                            v[x0 as usize..x1 as usize].copy_from_slice(&n[x0 as usize..x1 as usize]);
                            tocado = juntar(tocado, Rect::new(x0, y, x1 - x0, 1));
                        }
                    }
                }
                fila = juntar(fila, tocado);
            }
            if !fila.vacio() {
                danos.push(fila);
            }
        }
        danos
    }

    /// S57: cuadros de `CUADRO_ESPIRAL` que pasan a lo nuevo en espiral, de fuera hacia dentro (empezando arriba a la
    /// izquierda, en el sentido de las agujas del reloj). Daños: lo que cambió en cada fila de cuadros.
    fn espiral(&self, a: u32, b: u32, vista: &mut Marco, nueva: &Marco) -> Vec<Rect> {
        let q = CUADRO_ESPIRAL;
        let (cw, ch) = ((self.ancho + q - 1) / q, (self.alto + q - 1) / q);
        let total = (cw as u64 * ch as u64).max(1);
        let fin = b >= ENTERO;
        let mut danos = Vec::new();
        for by in 0..ch {
            let mut fila = Rect::default();
            for bx in 0..cw {
                let turno = (orden_espiral(bx, by, cw, ch) * ENTERO as u64 / total) as u32;
                if turno < a || (turno >= b && !fin) {
                    continue;
                }
                let r = Rect::new(bx * q, by * q, q, q).cruce(vista.rect());
                vista.copiar_de(nueva, r);
                fila = juntar(fila, r);
            }
            if !fila.vacio() {
                danos.push(fila);
            }
        }
        danos
    }

    /// S57: lo nuevo entra por `lado` y empuja a lo de antes, que se corre hacia el otro (en su sitio, fila a fila: no
    /// hace falta copia de lo de antes). Cambia toda la pantalla en cada paso, como el fundido.
    fn desplazar(&self, lado: Lado, a: u32, b: u32, vista: &mut Marco, nueva: &Marco) -> Vec<Rect> {
        let horizontal = matches!(lado, Lado::Izquierda | Lado::Derecha);
        let largo = if horizontal { self.ancho } else { self.alto };
        let dentro = |p: u32| (p as i64 * largo as i64 / ENTERO as i64) as i32;
        let (e0, e1) = (dentro(a), if b >= ENTERO { largo } else { dentro(b) });
        let d = e1 - e0;
        if d <= 0 {
            return Vec::new();
        }
        let (w, h) = (self.ancho as usize, self.alto as usize);
        let (d_, e1_) = (d as usize, e1 as usize);
        match lado {
            // Entra por la izquierda: lo de antes se corre a la derecha; a la izquierda, lo nuevo (su parte derecha).
            Lado::Izquierda => {
                for y in 0..h {
                    let v = vista.fila(y);
                    v.copy_within(0..w - d_, d_);
                    let n = nueva.fila_de(y);
                    v[..e1_].copy_from_slice(&n[w - e1_..]);
                }
            }
            Lado::Derecha => {
                for y in 0..h {
                    let v = vista.fila(y);
                    v.copy_within(d_.., 0);
                    let n = nueva.fila_de(y);
                    v[w - e1_..].copy_from_slice(&n[..e1_]);
                }
            }
            // Entra por arriba: las filas de lo de antes bajan (de abajo arriba, para no pisarlas).
            Lado::Arriba => {
                for y in (d_..h).rev() {
                    let fila: Vec<u32> = vista.fila_de(y - d_).to_vec();
                    vista.fila(y).copy_from_slice(&fila);
                }
                for y in 0..e1_ {
                    vista.fila(y).copy_from_slice(nueva.fila_de(h - e1_ + y));
                }
            }
            Lado::Abajo => {
                for y in 0..h - d_ {
                    let fila: Vec<u32> = vista.fila_de(y + d_).to_vec();
                    vista.fila(y).copy_from_slice(&fila);
                }
                for y in h - e1_..h {
                    vista.fila(y).copy_from_slice(nueva.fila_de(y - (h - e1_)));
                }
            }
        }
        alloc::vec![vista.rect()]
    }

    /// S57: se abre desde el centro hacia los dos lados, con `BORDE_CORTINA` píxeles de mezcla. Solo se tocan las dos
    /// franjas que cambian.
    fn cortina(&self, a: u32, b: u32, vista: &mut Marco, nueva: &Marco) -> Vec<Rect> {
        let f = BORDE_CORTINA;
        let mitad = (self.ancho + 1) / 2;
        let borde = |p: u32| (p as i64 * (mitad + f) as i64 / ENTERO as i64) as i32;
        let (e0, e1) = (borde(a), borde(b));
        let parte = |e: i32, t: i32| -> u32 {
            if t < e - f {
                ENTERO
            } else if t >= e {
                0
            } else {
                ((e - t) as u32 * ENTERO) / f as u32
            }
        };
        // `t`: lo lejos que está la columna del centro (las dos de en medio, a 0).
        let (t0, t1) = ((e0 - f).max(0), e1.min(mitad));
        if t1 <= t0 {
            return Vec::new();
        }
        let centro = self.ancho / 2;
        let izq = Rect::new(centro - t1, 0, t1 - t0, self.alto).cruce(vista.rect());
        let der = Rect::new(centro + t0, 0, t1 - t0, self.alto).cruce(vista.rect());
        let fin = b >= ENTERO;
        for r in [izq, der] {
            for y in r.y..r.y + r.h {
                let n = nueva.fila_de(y as usize);
                let v = vista.fila(y as usize);
                for x in r.x..r.x + r.w {
                    let t = if x < centro { centro - 1 - x } else { x - centro };
                    let (pa, pb) = (parte(e0, t), if fin { ENTERO } else { parte(e1, t) });
                    v[x as usize] = avanzar(v[x as usize], n[x as usize], pa, pb);
                }
            }
        }
        [izq, der].into_iter().filter(|r| !r.vacio()).collect()
    }
}

/// S57: el puesto del cuadro (bx, by) en una espiral de `cw` × `ch` cuadros, de fuera hacia dentro, empezando arriba a
/// la izquierda en el sentido de las agujas del reloj (de 0 a cw × ch − 1).
pub fn orden_espiral(bx: i32, by: i32, cw: i32, ch: i32) -> u64 {
    let anillo = bx.min(by).min(cw - 1 - bx).min(ch - 1 - by).max(0);
    // Los cuadros de los anillos de fuera: los de la caja entera menos los de la caja de dentro.
    let antes = (cw as i64 * ch as i64 - (cw - 2 * anillo).max(0) as i64 * (ch - 2 * anillo).max(0) as i64) as u64;
    let (x0, y0) = (anillo, anillo);
    let (x1, y1) = (cw - 1 - anillo, ch - 1 - anillo);
    let (w, h) = ((x1 - x0) as u64, (y1 - y0) as u64);
    let dentro = if by == y0 {
        (bx - x0) as u64
    } else if bx == x1 {
        w + (by - y0) as u64
    } else if by == y1 {
        w + h + (x1 - bx) as u64
    } else {
        2 * w + h + (y1 - by) as u64
    };
    antes + dentro
}
