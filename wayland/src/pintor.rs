//! El pintor (G3 de S38): quien pinta un cuadro que el compositor ya ha decidido.
//!
//! `Escena::componer_con` decide qué se ve y dónde (ventanas, subsuperficies, barras de DashOS, marcas de las cajas,
//! sombras, cursor, daños) y lo describe como un `Cuadro`: una lista de capas de abajo arriba, cada una con lo que
//! ocupa en la pantalla, de dónde salen sus píxeles, sus esquinas y su opacidad, y los daños (lo único que hay que
//! pintar). Un `Pintor` lo ejecuta. El de siempre es `PintorCpu`: la composición por CPU de E8, sacada de
//! `Escena::componer` sin cambiar un píxel. El remoto (`pintor_remoto`) manda el cuadro por un canal al servidor de
//! composición del dominio de gráficos (`caja-linux/invitado/componer_gl.c`), que lo pinta con la GPU.

use alloc::vec::Vec;

use crate::escena::{decoracion, mezclar, Cliente, Rect};
use crate::shm::{Bufer, ARGB8888};

/// Lo que dibuja una capa.
#[derive(Clone, Copy, Debug)]
pub enum Fuente<'a> {
    /// Píxeles ARGB (premultiplicados, como manda Wayland) o XRGB, en `px` con las medidas, el paso y el formato de
    /// `bufer` (con paso 0, cada fila repite la primera: las tiras de color de las marcas). `superficie`: de qué
    /// superficie de un cliente son y lo que cambió en ellos desde el cuadro anterior; `None` si son del compositor
    /// (barras, pestañas, tiras).
    Pixeles { px: &'a [u8], bufer: Bufer, superficie: Option<DeSuperficie<'a>> },
    /// La sombra que echa la ventana `ventana`, con esquinas de radio `radio` (Material 3, elevación baja).
    Sombra { ventana: Rect, radio: i32 },
}

/// De qué superficie son unos píxeles, para quien guarda sus copias (la GPU): la superficie y sus daños en
/// coordenadas del búfer (lo que el cliente dijo que cambió desde el cuadro anterior).
#[derive(Clone, Copy, Debug)]
pub struct DeSuperficie<'a> {
    pub clave: (Cliente, u32),
    pub danos: &'a [Rect],
}

/// Una capa del cuadro.
#[derive(Clone, Copy, Debug)]
pub struct Capa<'a> {
    /// Lo que ocupa en la pantalla (ya recortado: a la marca de su caja, a su salida).
    pub rect: Rect,
    /// Dónde cae en la pantalla el píxel (0, 0) de su fuente.
    pub origen: (i32, i32),
    pub fuente: Fuente<'a>,
    /// H9: las esquinas de abajo redondeadas de la ventana que ocupa este rectángulo (con la barra de DashOS).
    pub esquinas: Option<Rect>,
    /// De 0 a 255. Hoy la escena siempre da 255; el protocolo y los dos pintores ya la saben.
    pub opacidad: u8,
}

impl<'a> Capa<'a> {
    /// Una capa de píxeles del compositor, opaca del todo y sin esquinas.
    pub fn propia(rect: Rect, origen: (i32, i32), px: &'a [u8], bufer: Bufer) -> Self {
        Capa { rect, origen, fuente: Fuente::Pixeles { px, bufer, superficie: None }, esquinas: None, opacidad: 255 }
    }
}

/// Un cuadro descrito: lo que hay que pintar.
#[derive(Clone, Copy, Debug)]
pub struct Cuadro<'a> {
    /// Lo que mide la pantalla común (todas las salidas).
    pub medidas: (i32, i32),
    /// El color de lo que no tapa ninguna capa.
    pub fondo: u32,
    /// Lo que hay que pintar, cada uno entero dentro de una zona.
    pub danos: &'a [Rect],
    /// Las salidas: "todo" (lo que se pinta si hay que pintarlo todo).
    pub zonas: &'a [Rect],
    /// De abajo arriba.
    pub capas: &'a [Capa<'a>],
    /// S10: la pantalla apagada (Blanker): negro encima de todo y sin cursor.
    pub oscuro: bool,
    /// Dónde está el cursor, si se ve.
    pub cursor: Option<(i32, i32)>,
}

/// Lo que hizo un pintor con un cuadro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pintado {
    /// Pintó los daños del cuadro.
    Danos,
    /// Pintó todas las zonas (el remoto cayó y el de CPU lo repintó todo): hay que presentar todo.
    Todo,
    /// No pintó nada: el cuadro se perdió y hay que repintarlo todo en el siguiente.
    Fallo,
}

/// Quien pinta los cuadros.
pub trait Pintor {
    fn pintar(&mut self, cuadro: &Cuadro) -> Pintado;
}

/// El pintor por CPU (E8): pinta en un búfer propio (`pantalla`, `linea` píxeles por fila).
pub struct PintorCpu<'p> {
    pub pantalla: &'p mut [u32],
    pub linea: usize,
}

impl Pintor for PintorCpu<'_> {
    fn pintar(&mut self, cuadro: &Cuadro) -> Pintado {
        pintar_cpu(cuadro, self.pantalla, self.linea);
        Pintado::Danos
    }
}

/// Lo que se queda fuera de las esquinas de abajo en la fila `fila` de la ventana `r` (0: nada; fuera de esas filas,
/// `None`).
pub(crate) fn radio_abajo(r: Rect, fila: i32) -> Option<i32> {
    let rr = decoracion::radio_marco().min(r.w / 2).min(r.h / 2);
    let j = r.y + r.h - 1 - fila;
    if j < 0 || j >= rr {
        return None;
    }
    let d = 2 * (rr - j) - 1;
    Some(rr - ((4 * rr * rr - d * d) as u32 / 4).isqrt() as i32)
}

/// Un píxel premultiplicado por una opacidad (0 a 255), cada canal redondeado como `mezclar`.
pub(crate) fn con_opacidad(p: u32, opacidad: u8) -> u32 {
    let op = opacidad as u32;
    let c = |s: u32| {
        let t = ((p >> s) & 0xFF) * op + 128;
        ((t + (t >> 8)) >> 8) << s
    };
    c(0) | c(8) | c(16) | c(24)
}

/// E8: por cada fila dañada, tramos entre los bordes de las capas. En cada tramo se empieza por la capa opaca (XRGB)
/// más alta que lo cubre, o por el fondo si no hay: lo que queda debajo de una opaca no se pinta.
pub fn pintar_cpu(cuadro: &Cuadro, pantalla: &mut [u32], linea: usize) {
    let capas = cuadro.capas;
    let fondo = cuadro.fondo;
    let mut bordes: Vec<i32> = Vec::new();
    let mut activas: Vec<usize> = Vec::new();
    for d in cuadro.danos {
        for fila in d.y..d.y + d.h {
            activas.clear();
            bordes.clear();
            bordes.push(d.x);
            bordes.push(d.x + d.w);
            for (k, c) in capas.iter().enumerate() {
                let r = &c.rect;
                if fila >= r.y && fila < r.y + r.h && r.x < d.x + d.w && r.x + r.w > d.x {
                    activas.push(k);
                    bordes.push(r.x.max(d.x));
                    bordes.push((r.x + r.w).min(d.x + d.w));
                }
            }
            bordes.sort_unstable();
            bordes.dedup();
            let base_fila = fila as usize * linea;
            for t in bordes.windows(2) {
                let (a, b) = (t[0], t[1]);
                let cubre = |k: &usize| {
                    let r = &capas[*k].rect;
                    r.x <= a && r.x + r.w >= b
                };
                // Un tramo ARGB del todo opaco también tapa (las ventanas del kit son ARGB por sus esquinas
                // redondeadas: si no, se pintaría debajo, sombra incluida, toda su superficie).
                let opaco_en = |k: usize| {
                    let c = &capas[k];
                    let Fuente::Pixeles { px, bufer, .. } = c.fuente else { return false };
                    if c.opacidad != 255 || c.esquinas.and_then(|r| radio_abajo(r, fila)).is_some() {
                        return false;
                    }
                    if bufer.formato != ARGB8888 {
                        return true;
                    }
                    let origen = (fila - c.origen.1) as usize * bufer.linea + (a - c.origen.0) as usize * 4;
                    px[origen..origen + 4 * (b - a) as usize].chunks_exact(4).all(|o| o[3] == 255)
                };
                let desde = activas.iter().rposition(|k| cubre(k) && opaco_en(*k));
                let destino = &mut pantalla[base_fila + a as usize..base_fila + b as usize];
                if desde.is_none() {
                    destino.fill(fondo);
                }
                for k in activas[desde.unwrap_or(0)..].iter().filter(|k| cubre(k)) {
                    let c = &capas[*k];
                    let (px, bufer) = match c.fuente {
                        Fuente::Sombra { ventana: v, radio } => {
                            for (j, d) in destino.iter_mut().enumerate() {
                                let al = alfa_sombra(v, radio, a + j as i32, fila);
                                if al > 0 {
                                    *d = mezclar(al << 24, *d);
                                }
                            }
                            continue;
                        }
                        Fuente::Pixeles { px, bufer, .. } => (px, bufer),
                    };
                    let (x, y) = c.origen;
                    let origen = (fila - y) as usize * bufer.linea + (a - x) as usize * 4;
                    let de = &px[origen..origen + 4 * destino.len()];
                    let alfa = if bufer.formato != ARGB8888 { 0xFF00_0000 } else { 0 };
                    // Con una opacidad (hoy, ninguna capa de la escena la lleva): cada píxel, escalado y mezclado.
                    if c.opacidad != 255 {
                        let fuera = c.esquinas.and_then(|r| radio_abajo(r, fila).map(|f| (r, f)));
                        for (j, (d, o)) in destino.iter_mut().zip(de.chunks_exact(4)).enumerate() {
                            let xx = a + j as i32;
                            if fuera.is_some_and(|(r, f)| xx < r.x + f || xx >= r.x + r.w - f) {
                                continue;
                            }
                            *d = mezclar(con_opacidad(u32::from_le_bytes([o[0], o[1], o[2], o[3]]) | alfa, c.opacidad), *d);
                        }
                        continue;
                    }
                    // H9: en las filas de las esquinas de abajo, solo lo de dentro.
                    if let Some((r, fuera)) = c.esquinas.and_then(|r| radio_abajo(r, fila).map(|f| (r, f))) {
                        for (j, (d, o)) in destino.iter_mut().zip(de.chunks_exact(4)).enumerate() {
                            let xx = a + j as i32;
                            if xx >= r.x + fuera && xx < r.x + r.w - fuera {
                                *d = mezclar(u32::from_le_bytes([o[0], o[1], o[2], o[3]]) | alfa, *d);
                            }
                        }
                        continue;
                    }
                    // Un tramo ARGB del todo opaco (en una ventana, casi siempre) se copia; si no, se mezcla entero,
                    // sin saltos por píxel.
                    let opaco = bufer.formato != ARGB8888 || de.chunks_exact(4).all(|o| o[3] == 255);
                    if !opaco {
                        for (d, o) in destino.iter_mut().zip(de.chunks_exact(4)) {
                            *d = mezclar(u32::from_le_bytes([o[0], o[1], o[2], o[3]]), *d);
                        }
                    } else {
                        for (d, o) in destino.iter_mut().zip(de.chunks_exact(4)) {
                            *d = u32::from_le_bytes([o[0], o[1], o[2], o[3]]) | 0xFF00_0000;
                        }
                    }
                }
            }
        }
    }
    // S10: con la pantalla apagada (Blanker), negro encima de todo y sin cursor.
    if cuadro.oscuro {
        for d in cuadro.danos {
            for fila in d.y..d.y + d.h {
                let i = fila as usize * linea + d.x as usize;
                pantalla[i..i + d.w as usize].fill(0xFF00_0000);
            }
        }
    }
    // El cursor, encima de todo.
    for d in cuadro.danos.iter().filter(|_| !cuadro.oscuro) {
        let Some(cur) = cuadro.cursor else { break };
        let r0 = cursor_rect(cur);
        let r = r0.cruce(*d);
        for fila in r.y..r.y + r.h {
            for col in r.x..r.x + r.w {
                if let Some(c) = cursor_pixel(col - r0.x, fila - r0.y) {
                    let i = fila as usize * linea + col as usize;
                    pantalla[i] = sobre(c, pantalla[i]);
                }
            }
        }
    }
}

/// La sombra de una ventana (Material 3, elevación baja): 4 abajo, difuminada en `SOMBRA_BORROSA`, con las esquinas de
/// la ventana (`radio_de`; 16 si es opaca, como las de antes del kit).
pub const SOMBRA_BAJA: i32 = 4;
pub const SOMBRA_BORROSA: i32 = 14;
pub const SOMBRA_RADIO: i32 = 16;
/// Lo más oscura (de 255), bajo la ventana.
pub const SOMBRA_ALFA: u32 = 70;

/// Lo que ocupa la sombra de la ventana `v` en la pantalla.
pub fn sombra_fuera(v: Rect) -> Rect {
    Rect { x: v.x - SOMBRA_BORROSA, y: v.y + SOMBRA_BAJA - SOMBRA_BORROSA, w: v.w + 2 * SOMBRA_BORROSA, h: v.h + 2 * SOMBRA_BORROSA }
}

/// El alfa de la sombra de `v` en (x, y): por la distancia al rectángulo redondeado (bajado `SOMBRA_BAJA`), cayendo
/// en cuadrado. Sin coma flotante (el compositor no tiene FPU): la raíz, entera.
pub fn alfa_sombra(v: Rect, radio: i32, x: i32, y: i32) -> u32 {
    let r = radio.max(0).min(v.w / 2).min(v.h / 2);
    let (x0, y0, x1, y1) = (v.x + r, v.y + SOMBRA_BAJA + r, v.x + v.w - r, v.y + SOMBRA_BAJA + v.h - r);
    let dx = if x < x0 { x0 - x } else if x >= x1 { x - x1 + 1 } else { 0 };
    let dy = if y < y0 { y0 - y } else if y >= y1 { y - y1 + 1 } else { 0 };
    let q = (dx * dx + dy * dy) as u32;
    let lejos = (r + SOMBRA_BORROSA) as u32;
    if q >= lejos * lejos {
        return 0;
    }
    let dist = q.isqrt() as i32 - r;
    if dist <= 0 {
        return SOMBRA_ALFA;
    }
    let f = (SOMBRA_BORROSA - dist).max(0) as u32;
    SOMBRA_ALFA * f * f / (SOMBRA_BORROSA * SOMBRA_BORROSA) as u32
}

/// El cursor (lo pidió el usuario: con aire de Amiga, dibujado de nuevo; fino y estilizado): un dardo rojo, esbelto,
/// que apunta arriba a la izquierda, simétrico respecto a la diagonal y con una cola estrecha; borde negro fino, un filo
/// claro en el lado de la izquierda y una sombra suave. Suavizado (4 × 4 muestras por píxel). Se calcula al compilar
/// (`CURSOR`), en ARGB sin premultiplicar.
pub const CURSOR_LADO: i32 = 20;
/// Dónde está la punta dentro de su cuadro: lo que el cuadro se corre respecto a la posición del ratón.
pub const CURSOR_PUNTA: i32 = 1;

/// El dardo, en píxeles: la punta, un ala, el entrante, la cola (dos puntos), el entrante y la otra ala.
const DARDO: [(f32, f32); 7] = {
    const E: f32 = 1.2;
    const P: f32 = 1.2;
    [
        (P, P),
        (P + 4.4 * E, P + 12.6 * E),
        (P + 7.4 * E, P + 9.6 * E),
        (P + 11.2 * E, P + 13.4 * E),
        (P + 13.4 * E, P + 11.2 * E),
        (P + 9.6 * E, P + 7.4 * E),
        (P + 12.6 * E, P + 4.4 * E),
    ]
};

const fn dentro_dardo(x: f32, y: f32) -> bool {
    let mut dentro = false;
    let mut i = 0;
    let mut j = DARDO.len() - 1;
    while i < DARDO.len() {
        let (xi, yi) = DARDO[i];
        let (xj, yj) = DARDO[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            dentro = !dentro;
        }
        j = i;
        i += 1;
    }
    dentro
}

/// La distancia al cuadrado de (x, y) al lado `i` del dardo (del punto `i` al siguiente).
const fn dist2_lado(x: f32, y: f32, i: usize) -> f32 {
    let (ax, ay) = DARDO[i];
    let (bx, by) = DARDO[(i + 1) % DARDO.len()];
    let (dx, dy) = (bx - ax, by - ay);
    let mut t = ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy);
    if t < 0.0 {
        t = 0.0;
    }
    if t > 1.0 {
        t = 1.0;
    }
    let (px, py) = (ax + t * dx - x, ay + t * dy - y);
    px * px + py * py
}

const fn dist2_dardo(x: f32, y: f32) -> f32 {
    let mut m = f32::MAX;
    let mut i = 0;
    while i < DARDO.len() {
        let d = dist2_lado(x, y, i);
        if d < m {
            m = d;
        }
        i += 1;
    }
    m
}

/// Una muestra: (alfa, rojo, verde, azul), de 0 a 1. El borde va por dentro del dardo: la figura no engorda.
const fn muestra(x: f32, y: f32) -> (f32, f32, f32, f32) {
    const BORDE: f32 = 0.75;
    const FILO: f32 = BORDE + 0.7;
    if dentro_dardo(x, y) {
        if dist2_dardo(x, y) < BORDE * BORDE {
            return (1.0, 0.06, 0.05, 0.06);
        }
        if dist2_lado(x, y, 0) < FILO * FILO {
            return (1.0, 1.0, 0.80, 0.74);
        }
        // Rojo, más oscuro hacia la cola.
        let t = (x + y) / 30.0;
        return (1.0, 0.93 - 0.28 * t, 0.24 - 0.12 * t, 0.20 - 0.10 * t);
    }
    // La sombra: el dardo corrido 0,7 a la derecha y 1,4 abajo, que se apaga en un píxel.
    let (sx, sy) = (x - 0.7, y - 1.4);
    if dentro_dardo(sx, sy) {
        return (0.22, 0.0, 0.0, 0.0);
    }
    let d = dist2_dardo(sx, sy);
    if d < 1.0 {
        return (0.22 * (1.0 - d), 0.0, 0.0, 0.0);
    }
    (0.0, 0.0, 0.0, 0.0)
}

const fn canal_u8(v: f32) -> u32 {
    (v * 255.0 + 0.5) as u32
}

const fn generar_cursor() -> [u32; (CURSOR_LADO * CURSOR_LADO) as usize] {
    let mut t = [0u32; (CURSOR_LADO * CURSOR_LADO) as usize];
    let mut py = 0;
    while py < CURSOR_LADO {
        let mut px = 0;
        while px < CURSOR_LADO {
            let (mut a, mut r, mut g, mut b) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            let mut sy = 0;
            while sy < 4 {
                let mut sx = 0;
                while sx < 4 {
                    let (ma, mr, mg, mb) = muestra(px as f32 + (sx as f32 + 0.5) / 4.0, py as f32 + (sy as f32 + 0.5) / 4.0);
                    a += ma;
                    r += mr * ma;
                    g += mg * ma;
                    b += mb * ma;
                    sx += 1;
                }
                sy += 1;
            }
            if a > 0.0 {
                let (r, g, b) = (r / a, g / a, b / a);
                let a = a / 16.0;
                t[(py * CURSOR_LADO + px) as usize] = (canal_u8(a) << 24) | (canal_u8(r) << 16) | (canal_u8(g) << 8) | canal_u8(b);
            }
            px += 1;
        }
        py += 1;
    }
    t
}

const CURSOR: [u32; (CURSOR_LADO * CURSOR_LADO) as usize] = generar_cursor();

/// El píxel (x, y) del cuadro del cursor, en ARGB sin premultiplicar. `None` donde es transparente del todo.
pub fn cursor_pixel(x: i32, y: i32) -> Option<u32> {
    if !(0..CURSOR_LADO).contains(&x) || !(0..CURSOR_LADO).contains(&y) {
        return None;
    }
    Some(CURSOR[(y * CURSOR_LADO + x) as usize]).filter(|c| c >> 24 != 0)
}

/// `c` (ARGB sin premultiplicar) encima de `fondo` (opaco).
pub fn sobre(c: u32, fondo: u32) -> u32 {
    let a = c >> 24;
    if a == 255 {
        return c;
    }
    let canal = |s: u32| -> u32 {
        let (f, b) = ((c >> s) & 0xff, (fondo >> s) & 0xff);
        (f * a + b * (255 - a) + 127) / 255
    };
    0xff00_0000 | (canal(16) << 16) | (canal(8) << 8) | canal(0)
}

/// El cuadro del cursor con el ratón en `c` (la punta, en `CURSOR_PUNTA` dentro del cuadro).
pub fn cursor_rect(c: (i32, i32)) -> Rect {
    Rect { x: c.0 - CURSOR_PUNTA, y: c.1 - CURSOR_PUNTA, w: CURSOR_LADO, h: CURSOR_LADO }
}
