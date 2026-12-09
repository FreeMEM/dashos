//! Los cursores del ratón (lo pidió el usuario, 2026-12-09): las formas propias, sus tres estilos y sus tres tamaños,
//! y el lector de los temas de cursores de Linux (Xcursor).
//!
//! **Las formas propias** tienen el aire del dardo rojo de siempre: dibujadas de cero, sin copiar nada de ningún tema.
//! Cada una es una geometría fija, calculada al compilar (`const`): polígonos, cápsulas (un segmento con grosor y
//! puntas redondas), anillos y rayas de borde por dentro (los dedos de la mano). Al pedirla se rasteriza con enteros
//! (el compositor no tiene FPU): por cada píxel, 4 × 4 muestras; cada muestra es cuerpo (el color con su degradado,
//! más oscuro hacia abajo a la derecha), borde (negro fino, por dentro: la figura no engorda), filo (claro, en los
//! lados que miran a la izquierda) o sombra (la figura corrida abajo a la derecha, suave). Los tamaños grandes se
//! rasterizan otra vez desde la geometría, con más muestras por unidad: no se escala el mapa de bits.
//!
//! **Los estilos**: Amiga (el rojo, de serie), Del tema (el mismo dibujo con el color de acento del tema; se recalcula
//! al cambiar de tema) e Instalado (un tema Xcursor de `Home:Icons/<tema>/cursors/`, que lee el centro de control y
//! manda al compositor en un paquete; lo que le falte, del estilo Amiga).
//!
//! **Las formas** se nombran con los números de `wp_cursor_shape_device_v1.shape` (`forma`); cada una cae en la
//! propia más cercana (`propia`) y, en un tema instalado, en el primero de sus nombres de Xcursor que tenga
//! (`nombres_xcursor`).
//!
//! **El formato Xcursor** (público, de la documentación de libXcursor; escrito aquí desde su descripción): todo en
//! palabras de 32 bits little-endian. Cabecera: "Xcur", lo que mide (16), la versión y cuántas entradas tiene la
//! tabla; la tabla, una entrada por trozo: tipo, subtipo (en las imágenes, el tamaño nominal) y dónde empieza. Un
//! trozo de imagen (tipo 0xfffd0002): su cabecera (lo que mide, 36; tipo; subtipo; versión), ancho, alto, punto
//! caliente (x, y), retardo en milisegundos (para los animados) y los píxeles, ARGB premultiplicados, fila a fila.
//! Las imágenes de un mismo tamaño nominal, por orden, son los fotogramas.

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;

use crate::escena::Rect;

/// Una imagen de cursor: ARGB sin premultiplicar, fila a fila, y su punto caliente (lo que apunta, dentro de ella).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imagen {
    pub ancho: i32,
    pub alto: i32,
    pub punta: (i32, i32),
    pub px: Vec<u32>,
}

impl Imagen {
    /// Lo que ocupa en la pantalla con el ratón en `en`.
    pub fn rect(&self, en: (i32, i32)) -> Rect {
        Rect { x: en.0 - self.punta.0, y: en.1 - self.punta.1, w: self.ancho, h: self.alto }
    }

    /// El píxel (x, y), sin premultiplicar; `None` fuera o donde es transparente del todo.
    pub fn pixel(&self, x: i32, y: i32) -> Option<u32> {
        if !(0..self.ancho).contains(&x) || !(0..self.alto).contains(&y) {
            return None;
        }
        Some(self.px[(y * self.ancho + x) as usize]).filter(|c| c >> 24 != 0)
    }

    /// De píxeles ARGB premultiplicados (los de `wl_shm` y los de Xcursor).
    pub fn de_premultiplicados(ancho: i32, alto: i32, punta: (i32, i32), px: impl Iterator<Item = u32>) -> Imagen {
        let px = px.map(sin_premultiplicar).collect();
        Imagen { ancho, alto, punta, px }
    }
}

/// Un píxel ARGB premultiplicado, sin premultiplicar.
pub fn sin_premultiplicar(c: u32) -> u32 {
    let a = c >> 24;
    if a == 0 || a == 255 {
        return if a == 0 { 0 } else { c };
    }
    let canal = |s: u32| (((c >> s) & 0xff) * 255 + a / 2) / a;
    (a << 24) | (canal(16).min(255) << 16) | (canal(8).min(255) << 8) | canal(0).min(255)
}

/// Lo más que mide de lado un cursor que se acepta (el de un programa o el de un tema instalado).
pub const MAX_LADO: i32 = 256;

/// Las formas, con los números de `wp_cursor_shape_device_v1.shape` (cursor-shape-v1, versión 2).
pub mod forma {
    pub const DEFAULT: u32 = 1;
    pub const CONTEXT_MENU: u32 = 2;
    pub const HELP: u32 = 3;
    pub const POINTER: u32 = 4;
    pub const PROGRESS: u32 = 5;
    pub const WAIT: u32 = 6;
    pub const CELL: u32 = 7;
    pub const CROSSHAIR: u32 = 8;
    pub const TEXT: u32 = 9;
    pub const VERTICAL_TEXT: u32 = 10;
    pub const ALIAS: u32 = 11;
    pub const COPY: u32 = 12;
    pub const MOVE: u32 = 13;
    pub const NO_DROP: u32 = 14;
    pub const NOT_ALLOWED: u32 = 15;
    pub const GRAB: u32 = 16;
    pub const GRABBING: u32 = 17;
    pub const E_RESIZE: u32 = 18;
    pub const N_RESIZE: u32 = 19;
    pub const NE_RESIZE: u32 = 20;
    pub const NW_RESIZE: u32 = 21;
    pub const S_RESIZE: u32 = 22;
    pub const SE_RESIZE: u32 = 23;
    pub const SW_RESIZE: u32 = 24;
    pub const W_RESIZE: u32 = 25;
    pub const EW_RESIZE: u32 = 26;
    pub const NS_RESIZE: u32 = 27;
    pub const NESW_RESIZE: u32 = 28;
    pub const NWSE_RESIZE: u32 = 29;
    pub const COL_RESIZE: u32 = 30;
    pub const ROW_RESIZE: u32 = 31;
    pub const ALL_SCROLL: u32 = 32;
    pub const ZOOM_IN: u32 = 33;
    pub const ZOOM_OUT: u32 = 34;
    /// Desde la versión 2 del protocolo.
    pub const DND_ASK: u32 = 35;
    pub const ALL_RESIZE: u32 = 36;
    /// La última de la versión 1 y la última de todas.
    pub const MAX_V1: u32 = 34;
    pub const MAX: u32 = 36;
}

/// Los nombres de las formas (los de CSS, los de cursor-shape-v1), por número; el 0 no es ninguna.
pub const NOMBRES: [&str; forma::MAX as usize + 1] = [
    "", "default", "context-menu", "help", "pointer", "progress", "wait", "cell", "crosshair", "text", "vertical-text", "alias", "copy", "move",
    "no-drop", "not-allowed", "grab", "grabbing", "e-resize", "n-resize", "ne-resize", "nw-resize", "s-resize", "se-resize", "sw-resize",
    "w-resize", "ew-resize", "ns-resize", "nesw-resize", "nwse-resize", "col-resize", "row-resize", "all-scroll", "zoom-in", "zoom-out",
    "dnd-ask", "all-resize",
];

/// La forma de un nombre de CSS (`NOMBRES`), si lo es.
pub fn forma_de_nombre(n: &str) -> Option<u32> {
    NOMBRES.iter().position(|x| !x.is_empty() && *x == n).map(|i| i as u32)
}

/// Los ficheros de un tema Xcursor que valen para una forma, por orden: su nombre de CSS y los de siempre de X11 (los
/// alias habituales de los temas: `left_ptr`, `xterm`, `hand2`, `watch`...), y después los de la forma más cercana
/// que suele tener un tema. Si no hay ninguno, la forma sale del estilo Amiga.
pub fn nombres_xcursor(f: u32) -> &'static [&'static str] {
    use forma::*;
    match f {
        DEFAULT => &["default", "left_ptr", "arrow", "top_left_arrow"],
        CONTEXT_MENU => &["context-menu", "default", "left_ptr"],
        HELP => &["help", "question_arrow", "whats_this", "left_ptr_help"],
        POINTER => &["pointer", "hand2", "hand1", "pointing_hand", "hand"],
        PROGRESS => &["progress", "left_ptr_watch", "half-busy"],
        WAIT => &["wait", "watch", "clock"],
        CELL => &["cell", "plus", "crosshair", "cross"],
        CROSSHAIR => &["crosshair", "cross", "tcross"],
        TEXT => &["text", "xterm", "ibeam"],
        VERTICAL_TEXT => &["vertical-text", "text", "xterm"],
        ALIAS => &["alias", "link", "dnd-link", "default", "left_ptr"],
        COPY => &["copy", "dnd-copy", "default", "left_ptr"],
        MOVE => &["move", "fleur", "dnd-move", "size_all", "all-scroll"],
        NO_DROP => &["no-drop", "dnd-no-drop", "not-allowed", "crossed_circle", "forbidden"],
        NOT_ALLOWED => &["not-allowed", "crossed_circle", "forbidden", "circle"],
        GRAB => &["grab", "openhand", "pointer", "hand2"],
        GRABBING => &["grabbing", "closedhand", "grab", "openhand", "pointer", "hand2"],
        E_RESIZE => &["e-resize", "right_side", "ew-resize", "sb_h_double_arrow"],
        N_RESIZE => &["n-resize", "top_side", "ns-resize", "sb_v_double_arrow"],
        NE_RESIZE => &["ne-resize", "top_right_corner", "nesw-resize", "size_bdiag"],
        NW_RESIZE => &["nw-resize", "top_left_corner", "nwse-resize", "size_fdiag"],
        S_RESIZE => &["s-resize", "bottom_side", "ns-resize", "sb_v_double_arrow"],
        SE_RESIZE => &["se-resize", "bottom_right_corner", "nwse-resize", "size_fdiag"],
        SW_RESIZE => &["sw-resize", "bottom_left_corner", "nesw-resize", "size_bdiag"],
        W_RESIZE => &["w-resize", "left_side", "ew-resize", "sb_h_double_arrow"],
        EW_RESIZE => &["ew-resize", "sb_h_double_arrow", "h_double_arrow", "size_hor", "col-resize"],
        NS_RESIZE => &["ns-resize", "sb_v_double_arrow", "v_double_arrow", "size_ver", "row-resize"],
        NESW_RESIZE => &["nesw-resize", "size_bdiag", "fd_double_arrow", "ne-resize", "sw-resize"],
        NWSE_RESIZE => &["nwse-resize", "size_fdiag", "bd_double_arrow", "nw-resize", "se-resize"],
        COL_RESIZE => &["col-resize", "split_h", "ew-resize", "sb_h_double_arrow"],
        ROW_RESIZE => &["row-resize", "split_v", "ns-resize", "sb_v_double_arrow"],
        ALL_SCROLL => &["all-scroll", "fleur", "move"],
        ZOOM_IN => &["zoom-in", "zoom_in", "default", "left_ptr"],
        ZOOM_OUT => &["zoom-out", "zoom_out", "default", "left_ptr"],
        DND_ASK => &["dnd-ask", "copy", "dnd-copy", "default", "left_ptr"],
        ALL_RESIZE => &["all-resize", "move", "fleur", "all-scroll"],
        _ => &["default", "left_ptr"],
    }
}

/// Las formas propias: las que se dibujan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Propia {
    Flecha,
    Texto,
    TextoVertical,
    Mano,
    Mover,
    Espera,
    Progreso,
    Prohibido,
    Cruz,
    Ayuda,
    RedimH,
    RedimV,
    /// La diagonal "\" (nwse).
    RedimNwse,
    /// La diagonal "/" (nesw).
    RedimNesw,
}

/// Todas, por orden (para el mosaico de las pruebas).
pub const PROPIAS: [Propia; 14] = [
    Propia::Flecha,
    Propia::Texto,
    Propia::TextoVertical,
    Propia::Mano,
    Propia::Mover,
    Propia::Espera,
    Propia::Progreso,
    Propia::Prohibido,
    Propia::Cruz,
    Propia::Ayuda,
    Propia::RedimH,
    Propia::RedimV,
    Propia::RedimNwse,
    Propia::RedimNesw,
];

/// La propia que se dibuja para una forma: la más cercana.
pub fn propia(f: u32) -> Propia {
    use forma::*;
    match f {
        HELP => Propia::Ayuda,
        POINTER | GRAB | GRABBING => Propia::Mano,
        PROGRESS => Propia::Progreso,
        WAIT => Propia::Espera,
        CELL | CROSSHAIR => Propia::Cruz,
        TEXT => Propia::Texto,
        VERTICAL_TEXT => Propia::TextoVertical,
        MOVE | ALL_SCROLL | ALL_RESIZE => Propia::Mover,
        NO_DROP | NOT_ALLOWED => Propia::Prohibido,
        E_RESIZE | W_RESIZE | EW_RESIZE | COL_RESIZE => Propia::RedimH,
        N_RESIZE | S_RESIZE | NS_RESIZE | ROW_RESIZE => Propia::RedimV,
        NW_RESIZE | SE_RESIZE | NWSE_RESIZE => Propia::RedimNwse,
        NE_RESIZE | SW_RESIZE | NESW_RESIZE => Propia::RedimNesw,
        _ => Propia::Flecha,
    }
}

/// Los fotogramas de las animadas (la espera y el progreso: el arco que gira) y cuánto dura cada uno.
pub const FASES: usize = 8;
pub const RETARDO_MS: u32 = 100;

impl Propia {
    pub fn animada(self) -> bool {
        matches!(self, Propia::Espera | Propia::Progreso)
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// La geometría, en píxeles del tamaño normal (un cuadro de 20 × 20), en coma fija de 8 bits (Q8), calculada al compilar.

/// Un punto en Q8.
type P = (i32, i32);

/// Lo que mide de lado el cuadro de una forma en el tamaño normal.
pub const LADO: i32 = 20;

const fn q(v: f32) -> i32 {
    if v >= 0.0 { (v * 256.0 + 0.5) as i32 } else { (v * 256.0 - 0.5) as i32 }
}

const fn qp(p: (f32, f32)) -> P {
    (q(p.0), q(p.1))
}

/// Una pieza de una figura. Todas en Q8.
#[derive(Clone, Copy, Debug)]
enum Pieza {
    /// Un polígono de hasta 8 vértices (par-impar).
    Poli { n: usize, p: [P; 8] },
    /// Un segmento con grosor `r` a cada lado y las puntas redondas (un punto con grosor: un círculo).
    Capsula { a: P, b: P, r: i32 },
    /// Un anillo de radio `r` y medio grueso `w`.
    Anillo { c: P, r: i32, w: i32 },
    /// Una raya de borde por dentro de la figura (no la agranda: separa los dedos).
    Raya { a: P, b: P },
}

const fn poli<const N: usize>(v: [(f32, f32); N]) -> Pieza {
    let mut p = [(0, 0); 8];
    let mut i = 0;
    while i < N {
        p[i] = qp(v[i]);
        i += 1;
    }
    Pieza::Poli { n: N, p }
}

const fn cap(a: (f32, f32), b: (f32, f32), r: f32) -> Pieza {
    Pieza::Capsula { a: qp(a), b: qp(b), r: q(r) }
}

const fn punto(c: (f32, f32), r: f32) -> Pieza {
    cap(c, c, r)
}

const fn raya(a: (f32, f32), b: (f32, f32)) -> Pieza {
    Pieza::Raya { a: qp(a), b: qp(b) }
}

/// Un giro (en pasos de 45°, en el sentido de las agujas del reloj en la pantalla), una escala (num / den) y un
/// desplazamiento, alrededor de `centro`.
#[derive(Clone, Copy)]
struct Mover {
    centro: P,
    giro: u32,
    num: i32,
    den: i32,
    mas: P,
}

const fn mover_punto(p: P, m: &Mover) -> P {
    let (mut x, mut y) = (p.0 - m.centro.0, p.1 - m.centro.1);
    let mut k = m.giro % 8;
    while k >= 2 {
        let t = x;
        x = -y;
        y = t;
        k -= 2;
    }
    if k == 1 {
        // 45°: cos y sen, 181/256 (0,70703).
        let (a, b) = ((x - y) * 181 / 256, (x + y) * 181 / 256);
        x = a;
        y = b;
    }
    (x * m.num / m.den + m.centro.0 + m.mas.0, y * m.num / m.den + m.centro.1 + m.mas.1)
}

const fn mover_pieza(p: Pieza, m: &Mover) -> Pieza {
    match p {
        Pieza::Poli { n, p } => {
            let mut o = p;
            let mut i = 0;
            while i < n {
                o[i] = mover_punto(p[i], m);
                i += 1;
            }
            Pieza::Poli { n, p: o }
        }
        Pieza::Capsula { a, b, r } => Pieza::Capsula { a: mover_punto(a, m), b: mover_punto(b, m), r: r * m.num / m.den },
        Pieza::Anillo { c, r, w } => Pieza::Anillo { c: mover_punto(c, m), r: r * m.num / m.den, w: w * m.num / m.den },
        Pieza::Raya { a, b } => Pieza::Raya { a: mover_punto(a, m), b: mover_punto(b, m) },
    }
}

const fn mover_todo<const N: usize>(f: [Pieza; N], m: Mover) -> [Pieza; N] {
    let mut o = f;
    let mut i = 0;
    while i < N {
        o[i] = mover_pieza(f[i], &m);
        i += 1;
    }
    o
}

/// El centro de las figuras simétricas: el centro del píxel 9 (su punto caliente).
const C: (f32, f32) = (9.5, 9.5);
const CQ: P = (q(9.5), q(9.5));

/// El dardo (la flecha de siempre): la punta, un ala, el entrante, la cola (dos puntos), el entrante y la otra ala.
const DARDO: [(f32, f32); 7] = {
    const E: f32 = 1.2;
    const P0: f32 = 1.2;
    [
        (P0, P0),
        (P0 + 4.4 * E, P0 + 12.6 * E),
        (P0 + 7.4 * E, P0 + 9.6 * E),
        (P0 + 11.2 * E, P0 + 13.4 * E),
        (P0 + 13.4 * E, P0 + 11.2 * E),
        (P0 + 9.6 * E, P0 + 7.4 * E),
        (P0 + 12.6 * E, P0 + 4.4 * E),
    ]
};
const PUNTA_DARDO: P = qp((1.2, 1.2));
const FLECHA: [Pieza; 1] = [poli(DARDO)];
/// El dardo pequeño de la ayuda y el progreso (0,62 del normal, con la punta en el mismo sitio).
const DARDO_PEQUENO: [Pieza; 1] = mover_todo(FLECHA, Mover { centro: (q(1.2), q(1.2)), giro: 0, num: 62, den: 100, mas: (0, 0) });

/// El texto: una I con remates arriba y abajo.
const TEXTO: [Pieza; 3] = [cap((9.5, 3.0), (9.5, 16.0), 1.5), cap((6.5, 2.4), (12.5, 2.4), 1.35), cap((6.5, 16.6), (12.5, 16.6), 1.35)];
const TEXTO_V: [Pieza; 3] = mover_todo(TEXTO, Mover { centro: CQ, giro: 2, num: 1, den: 1, mas: (0, 0) });

/// La mano que señala con el índice (la punta, arriba): el índice, tres dedos doblados, la palma, el pulgar y las rayas
/// entre los dedos.
const MANO: [Pieza; 9] = [
    cap((7.5, 3.2), (7.5, 10.0), 1.9),
    cap((10.9, 9.2), (10.9, 11.0), 1.75),
    cap((14.0, 10.0), (14.0, 11.6), 1.65),
    cap((16.7, 11.4), (16.7, 12.8), 1.45),
    poli([(5.6, 10.2), (18.15, 11.6), (18.0, 15.2), (15.8, 18.4), (9.6, 18.4), (5.6, 14.8)]),
    cap((6.2, 14.4), (3.2, 11.2), 1.6),
    raya((9.2, 9.4), (9.2, 13.2)),
    raya((12.45, 10.2), (12.45, 13.4)),
    raya((15.35, 11.4), (15.35, 13.6)),
];
const PUNTA_MANO: P = qp((7.5, 1.6));

/// Mover: la cruz con una punta de flecha en cada brazo.
const PUNTA_ARRIBA: Pieza = poli([(9.5, 1.2), (12.9, 4.9), (6.1, 4.9)]);
const MOVER: [Pieza; 6] = [
    cap((9.5, 4.0), (9.5, 15.0), 1.2),
    cap((4.0, 9.5), (15.0, 9.5), 1.2),
    PUNTA_ARRIBA,
    mover_pieza(PUNTA_ARRIBA, &Mover { centro: CQ, giro: 2, num: 1, den: 1, mas: (0, 0) }),
    mover_pieza(PUNTA_ARRIBA, &Mover { centro: CQ, giro: 4, num: 1, den: 1, mas: (0, 0) }),
    mover_pieza(PUNTA_ARRIBA, &Mover { centro: CQ, giro: 6, num: 1, den: 1, mas: (0, 0) }),
];

/// Prohibido: el anillo cruzado por la diagonal.
const PROHIBIDO: [Pieza; 2] = [Pieza::Anillo { c: CQ, r: q(6.3), w: q(1.55) }, cap((5.2, 5.2), (13.8, 13.8), 1.45)];

/// La cruz fina, con un hueco y un punto en el centro.
const CRUZ: [Pieza; 5] = [
    cap((9.5, 2.4), (9.5, 7.0), 1.25),
    cap((9.5, 12.0), (9.5, 16.6), 1.25),
    cap((2.4, 9.5), (7.0, 9.5), 1.25),
    cap((12.0, 9.5), (16.6, 9.5), 1.25),
    punto(C, 1.0),
];

/// Las direcciones de 16 en 16 (22,5°), en el sentido de las agujas del reloj desde la derecha: coseno y seno.
const DIR16: [(f32, f32); 16] = {
    const S: f32 = core::f32::consts::FRAC_1_SQRT_2;
    const A: f32 = 0.92388;
    const B: f32 = 0.38268;
    [(1.0, 0.0), (A, B), (S, S), (B, A), (0.0, 1.0), (-B, A), (-S, S), (-A, B), (-1.0, 0.0), (-A, -B), (-S, -S), (-B, -A), (0.0, -1.0), (B, -A), (S, -S), (A, -B)]
};

const fn en_circulo(c: (f32, f32), radio: f32, i: usize) -> (f32, f32) {
    let d = DIR16[i % 16];
    (c.0 + radio * d.0, c.1 + radio * d.1)
}

/// Un arco de 10 tramos (225°) del círculo de centro `c` que empieza en la dirección `desde`: el que gira.
const ARCO: usize = 10;
const fn arco(c: (f32, f32), radio: f32, r: f32, desde: usize) -> [Pieza; ARCO] {
    let mut o = [Pieza::Raya { a: (0, 0), b: (0, 0) }; ARCO];
    let mut i = 0;
    while i < ARCO {
        o[i] = cap(en_circulo(c, radio, desde + i), en_circulo(c, radio, desde + i + 1), r);
        i += 1;
    }
    o
}

const fn arcos(c: (f32, f32), radio: f32, r: f32) -> [[Pieza; ARCO]; FASES] {
    let mut o = [[Pieza::Raya { a: (0, 0), b: (0, 0) }; ARCO]; FASES];
    let mut k = 0;
    while k < FASES {
        o[k] = arco(c, radio, r, 2 * k);
        k += 1;
    }
    o
}

/// La espera: el arco grueso que gira, en `FASES` fotogramas.
const ESPERA: [[Pieza; ARCO]; FASES] = arcos(C, 6.0, 1.9);

/// El progreso: el dardo pequeño y, abajo a la derecha, un arco pequeño que gira.
const PROGRESO: [[Pieza; ARCO + 1]; FASES] = {
    let a = arcos((14.3, 14.3), 2.9, 1.2);
    let mut o = [[Pieza::Raya { a: (0, 0), b: (0, 0) }; ARCO + 1]; FASES];
    let mut k = 0;
    while k < FASES {
        o[k][0] = DARDO_PEQUENO[0];
        let mut i = 0;
        while i < ARCO {
            o[k][i + 1] = a[k][i];
            i += 1;
        }
        k += 1;
    }
    o
};

/// La ayuda: el dardo pequeño y una interrogación a su derecha (el arco de arriba, el palo y el punto).
const AYUDA: [Pieza; 14] = {
    const Q: (f32, f32) = (15.0, 5.8);
    const R: f32 = 2.6;
    const G: f32 = 1.25;
    let mut o = [Pieza::Raya { a: (0, 0), b: (0, 0) }; 14];
    o[0] = DARDO_PEQUENO[0];
    // De la izquierda (8) por arriba a abajo a la derecha (2): diez tramos.
    let mut i = 0;
    while i < 10 {
        o[1 + i] = cap(en_circulo(Q, R, 8 + i), en_circulo(Q, R, 9 + i), G);
        i += 1;
    }
    let fin = en_circulo(Q, R, 2);
    o[11] = cap(fin, (Q.0, Q.1 + R + 0.4), G);
    o[12] = cap((Q.0, Q.1 + R + 0.4), (Q.0, Q.1 + R + 2.4), G);
    o[13] = punto((Q.0, 14.8), 1.45);
    o
};

/// Redimensionar: la flecha de dos puntas, horizontal; las demás, giradas.
const REDIM_H: [Pieza; 3] = [cap((4.6, 9.5), (14.4, 9.5), 1.25), poli([(1.2, 9.5), (5.3, 5.2), (5.3, 13.8)]), poli([(17.8, 9.5), (13.7, 13.8), (13.7, 5.2)])];
const REDIM_V: [Pieza; 3] = mover_todo(REDIM_H, Mover { centro: CQ, giro: 2, num: 1, den: 1, mas: (0, 0) });
/// Las diagonales, un poco más largas (en diagonal, lo mismo de largo se ve más corto).
const REDIM_NWSE: [Pieza; 3] = mover_todo(REDIM_H, Mover { centro: CQ, giro: 1, num: 7, den: 6, mas: (0, 0) });
const REDIM_NESW: [Pieza; 3] = mover_todo(REDIM_H, Mover { centro: CQ, giro: 3, num: 7, den: 6, mas: (0, 0) });

/// La figura de una propia en la fase `fase` (solo cuenta en las animadas) y su punto caliente, en Q8. Todo calculado
/// al compilar: aquí no hay coma flotante.
fn figura(p: Propia, fase: usize) -> (&'static [Pieza], P) {
    let centro = CQ;
    match p {
        Propia::Flecha => (&FLECHA, PUNTA_DARDO),
        Propia::Texto => (&TEXTO, centro),
        Propia::TextoVertical => (&TEXTO_V, centro),
        Propia::Mano => (&MANO, PUNTA_MANO),
        Propia::Mover => (&MOVER, centro),
        Propia::Espera => (&ESPERA[fase % FASES], centro),
        Propia::Progreso => (&PROGRESO[fase % FASES], PUNTA_DARDO),
        Propia::Prohibido => (&PROHIBIDO, centro),
        Propia::Cruz => (&CRUZ, centro),
        Propia::Ayuda => (&AYUDA, PUNTA_DARDO),
        Propia::RedimH => (&REDIM_H, centro),
        Propia::RedimV => (&REDIM_V, centro),
        Propia::RedimNwse => (&REDIM_NWSE, centro),
        Propia::RedimNesw => (&REDIM_NESW, centro),
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// El rasterizado, con enteros.

/// Lo más lejos (Q8) a lo que importa la distancia exacta: más allá, basta saber de qué lado se está.
const LEJOS: i32 = 2 * 256;
/// El borde negro (por dentro), el filo claro (desde el borde hacia dentro), las rayas, la sombra (lo que se corre y su
/// alfa, de 255) y el degradado del cuerpo (en cuántos píxeles de x + y se oscurece del todo), en Q8 del tamaño normal.
const BORDE: i32 = 192;
const FILO: i32 = 371;
const RAYA: i32 = 115;
const SOMBRA: (i32, i32) = (179, 358);
const SOMBRA_ALFA: u32 = 56;
const DEGRADADO: i32 = 30;

/// El punto más cercano a `p` del segmento a-b y la distancia al cuadrado.
fn segmento(p: P, a: P, b: P) -> (P, i64) {
    let (dx, dy) = ((b.0 - a.0) as i64, (b.1 - a.1) as i64);
    let (px, py) = ((p.0 - a.0) as i64, (p.1 - a.1) as i64);
    let den = dx * dx + dy * dy;
    let t = px * dx + py * dy;
    let c = if den == 0 || t <= 0 {
        a
    } else if t >= den {
        b
    } else {
        (a.0 + (dx * t / den) as i32, a.1 + (dy * t / den) as i32)
    };
    let (ex, ey) = ((p.0 - c.0) as i64, (p.1 - c.1) as i64);
    (c, ex * ex + ey * ey)
}

fn raiz(v: i64) -> i32 {
    (v.max(0) as u64).isqrt() as i32
}

/// La distancia con signo (negativa dentro) de `p` a una pieza, y hacia dónde queda fuera (la normal, sin normalizar).
/// Más allá de `LEJOS`, solo el signo (±`LEJOS`). Las rayas no cuentan aquí.
fn distancia(pz: &Pieza, p: P) -> (i32, (i64, i64)) {
    let lejos2 = (LEJOS as i64) * (LEJOS as i64);
    match *pz {
        Pieza::Poli { n, p: v } => {
            let mut dentro = false;
            let mut mejor = (i64::MAX, (0, 0));
            let mut j = n - 1;
            for i in 0..n {
                let (a, b) = (v[i], v[j]);
                if (a.1 > p.1) != (b.1 > p.1) {
                    // El corte de la horizontal de p con el lado, comparado sin dividir.
                    let num = (b.0 - a.0) as i64 * (p.1 - a.1) as i64;
                    let den = (b.1 - a.1) as i64;
                    let x = (p.0 - a.0) as i64;
                    if (den > 0 && x * den < num) || (den < 0 && x * den > num) {
                        dentro = !dentro;
                    }
                }
                let (c, d2) = segmento(p, a, b);
                if d2 < mejor.0 {
                    mejor = (d2, c);
                }
                j = i;
            }
            let (d2, c) = mejor;
            let signo = if dentro { -1 } else { 1 };
            if d2 >= lejos2 {
                return (signo * LEJOS, (0, 0));
            }
            let n = (((p.0 - c.0) * signo) as i64, ((p.1 - c.1) * signo) as i64);
            (signo * raiz(d2), n)
        }
        Pieza::Capsula { a, b, r } => {
            // Fuera de su caja (con margen), lejos sin más cuentas.
            let m = r + LEJOS;
            if p.0 < a.0.min(b.0) - m || p.0 > a.0.max(b.0) + m || p.1 < a.1.min(b.1) - m || p.1 > a.1.max(b.1) + m {
                return (LEJOS, (0, 0));
            }
            let (c, d2) = segmento(p, a, b);
            if d2 >= ((r + LEJOS) as i64).pow(2) {
                return (LEJOS, (0, 0));
            }
            if r > LEJOS && d2 <= ((r - LEJOS) as i64).pow(2) {
                return (-LEJOS, (0, 0));
            }
            let s = (raiz(d2) - r).clamp(-LEJOS, LEJOS);
            (s, ((p.0 - c.0) as i64, (p.1 - c.1) as i64))
        }
        Pieza::Anillo { c, r, w } => {
            let (dx, dy) = ((p.0 - c.0) as i64, (p.1 - c.1) as i64);
            let d2 = dx * dx + dy * dy;
            if d2 >= ((r + w + LEJOS) as i64).pow(2) {
                return (LEJOS, (0, 0));
            }
            let d = raiz(d2);
            let s = ((d - r).abs() - w).clamp(-LEJOS, LEJOS);
            let fuera = if d >= r { 1 } else { -1 };
            (s, (dx * fuera, dy * fuera))
        }
        Pieza::Raya { .. } => (LEJOS, (0, 0)),
    }
}

/// La distancia con signo a la figura entera (la unión de sus piezas), su normal y si `p` está en una raya.
fn distancia_figura(f: &[Pieza], p: P) -> (i32, (i64, i64), bool) {
    let mut mejor = (LEJOS, (0i64, 0i64));
    for pz in f {
        let d = distancia(pz, p);
        if d.0 < mejor.0 {
            mejor = d;
        }
    }
    let mut en_raya = false;
    if mejor.0 < 0 {
        for pz in f {
            if let Pieza::Raya { a, b } = *pz
                && segmento(p, a, b).1 < (RAYA as i64).pow(2)
            {
                en_raya = true;
            }
        }
    }
    (mejor.0, mejor.1, en_raya)
}

/// Si una normal mira a la luz (de la izquierda y un poco de arriba, (-3, -1)): más de 60° de cerca.
fn a_la_luz(n: (i64, i64)) -> bool {
    let (nx, ny) = ((n.0 >> 2) as i128, (n.1 >> 2) as i128);
    let d = -3 * nx - ny;
    d > 0 && 4 * d * d > 10 * (nx * nx + ny * ny)
}

/// Los colores de un estilo propio (RGB, 0xRRGGBB): el cuerpo arriba a la izquierda y abajo a la derecha, el filo y
/// el borde.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paleta {
    pub claro: u32,
    pub oscuro: u32,
    pub filo: u32,
    pub borde: u32,
}

/// El rojo Amiga de siempre.
pub const AMIGA: Paleta = Paleta { claro: 0xED3D33, oscuro: 0xA61F1A, filo: 0xFFCCBD, borde: 0x0F0D0F };

/// `a` hacia `b` en `t` (de 256), canal a canal (RGB).
fn mezcla(a: u32, b: u32, t: i32) -> u32 {
    let c = |s: u32| {
        let (x, y) = (((a >> s) & 0xff) as i32, ((b >> s) & 0xff) as i32);
        ((x + (y - x) * t / 256).clamp(0, 255) as u32) << s
    };
    c(16) | c(8) | c(0)
}

/// La paleta del estilo Del tema: el cuerpo con el color de acento (más oscuro abajo, como el rojo), el filo, el mismo
/// aclarado del cuerpo que en el rojo (casi tres cuartos hacia el blanco), y el mismo borde. Un acento muy oscuro (el
/// monocromo es negro) se aclara antes: si no, el cuerpo se confundiría con el borde.
pub fn del_acento(acento: u32) -> Paleta {
    let mut a = acento & 0xff_ffff;
    let luz = |c: u32| (77 * ((c >> 16) & 0xff) + 150 * ((c >> 8) & 0xff) + 29 * (c & 0xff)) >> 8;
    if luz(a) < 70 {
        a = mezcla(a, 0xff_ffff, 140);
    }
    Paleta { claro: a, oscuro: mezcla(a, 0, 90), filo: mezcla(a, 0xff_ffff, 190), borde: AMIGA.borde }
}

/// Una muestra: (alfa, rojo, verde, azul), de 0 a 255, sin premultiplicar. `p` en Q8 del tamaño normal.
fn muestra(f: &[Pieza], p: P, pal: &Paleta) -> (u32, u32, u32, u32) {
    let rgb = |c: u32| ((c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff);
    let (s, n, en_raya) = distancia_figura(f, p);
    if s < 0 {
        let hondo = -s;
        let c = if hondo < BORDE || en_raya {
            pal.borde
        } else if hondo < FILO && a_la_luz(n) {
            pal.filo
        } else {
            mezcla(pal.claro, pal.oscuro, ((p.0 + p.1) / DEGRADADO).clamp(0, 384))
        };
        let (r, g, b) = rgb(c);
        return (255, r, g, b);
    }
    // La sombra: la figura corrida, que se apaga en un píxel.
    let (s2, _, _) = distancia_figura(f, (p.0 - SOMBRA.0, p.1 - SOMBRA.1));
    if s2 < 0 {
        return (SOMBRA_ALFA, 0, 0, 0);
    }
    if s2 < 256 {
        let d2 = (s2 * s2) as u32;
        return (SOMBRA_ALFA * (65536 - d2) / 65536, 0, 0, 0);
    }
    (0, 0, 0, 0)
}

/// Lo que mide de lado una forma propia con la escala `num` / 2 (2 normal, 3 grande, 4 muy grande).
pub fn lado(num: i32) -> i32 {
    LADO * num / 2
}

/// Rasteriza una forma propia con la escala `num` / 2 y una paleta.
pub fn dibujar(p: Propia, fase: usize, num: i32, pal: &Paleta) -> Imagen {
    let (f, punta) = figura(p, fase);
    let lado = lado(num);
    let mut px = vec![0u32; (lado * lado) as usize];
    for y in 0..lado {
        for x in 0..lado {
            let (mut a, mut r, mut g, mut b) = (0u32, 0u32, 0u32, 0u32);
            for sy in 0..4 {
                for sx in 0..4 {
                    // La muestra en Q8 de la pantalla, y en Q8 del tamaño normal.
                    let (mx, my) = (x * 256 + sx * 64 + 32, y * 256 + sy * 64 + 32);
                    let (ma, mr, mg, mb) = muestra(f, (mx * 2 / num, my * 2 / num), pal);
                    a += ma;
                    r += mr * ma;
                    g += mg * ma;
                    b += mb * ma;
                }
            }
            if a > 0 {
                let (r, g, b) = ((r + a / 2) / a, (g + a / 2) / a, (b + a / 2) / a);
                px[(y * lado + x) as usize] = (((a + 8) / 16).min(255) << 24) | (r << 16) | (g << 8) | b;
            }
        }
    }
    // El punto caliente: el píxel donde cae la punta.
    let punta = ((punta.0 * num / 2) >> 8, (punta.1 * num / 2) >> 8);
    Imagen { ancho: lado, alto: lado, punta, px }
}

// ---------------------------------------------------------------------------------------------------------------------
// Xcursor.

/// El tipo de los trozos de imagen.
pub const XCURSOR_IMAGEN: u32 = 0xfffd_0002;
/// Lo más de entradas de la tabla y de fotogramas que se aceptan.
pub const MAX_TOC: usize = 4096;
pub const MAX_FOTOGRAMAS: usize = 64;

/// Un fotograma: la imagen y cuánto dura (0 si no se anima).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fotograma {
    pub img: Rc<Imagen>,
    pub retardo: u32,
}

fn u32_en(d: &[u8], i: usize) -> Option<u32> {
    d.get(i..i.checked_add(4)?).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Los tamaños nominales de las imágenes de un fichero Xcursor, sin repetir, de menor a mayor.
pub fn tamanos_xcursor(d: &[u8]) -> Result<Vec<u32>, &'static str> {
    let mut t: Vec<u32> = tabla_xcursor(d)?.into_iter().filter(|e| e.0 == XCURSOR_IMAGEN).map(|e| e.1).collect();
    t.sort_unstable();
    t.dedup();
    Ok(t)
}

/// La tabla de un fichero Xcursor: (tipo, subtipo, dónde) de cada trozo.
fn tabla_xcursor(d: &[u8]) -> Result<Vec<(u32, u32, u32)>, &'static str> {
    if d.len() < 16 || &d[0..4] != b"Xcur" {
        return Err("no es un Xcursor");
    }
    let cabecera = u32_en(d, 4).ok_or("corto")? as usize;
    let n = u32_en(d, 12).ok_or("corto")? as usize;
    if cabecera < 16 || n > MAX_TOC {
        return Err("cabecera mala");
    }
    let mut t = Vec::with_capacity(n);
    for k in 0..n {
        let i = cabecera + 12 * k;
        let (Some(tipo), Some(sub), Some(pos)) = (u32_en(d, i), u32_en(d, i + 4), u32_en(d, i + 8)) else { return Err("tabla cortada") };
        t.push((tipo, sub, pos));
    }
    Ok(t)
}

/// Lee un fichero Xcursor: los fotogramas del tamaño nominal más cercano a `nominal` (a igual distancia, el mayor).
pub fn leer_xcursor(d: &[u8], nominal: u32) -> Result<Vec<Fotograma>, &'static str> {
    let tabla = tabla_xcursor(d)?;
    let mejor = tabla
        .iter()
        .filter(|e| e.0 == XCURSOR_IMAGEN)
        .map(|e| e.1)
        .min_by_key(|&s| (s.abs_diff(nominal), u32::MAX - s))
        .ok_or("sin imágenes")?;
    let mut out = Vec::new();
    for &(_, _, pos) in tabla.iter().filter(|e| e.0 == XCURSOR_IMAGEN && e.1 == mejor) {
        if out.len() >= MAX_FOTOGRAMAS {
            break;
        }
        let pos = pos as usize;
        let campo = |k: usize| u32_en(d, pos + 4 * k).ok_or("imagen cortada");
        let (cab, tipo, sub) = (campo(0)? as usize, campo(1)?, campo(2)?);
        if tipo != XCURSOR_IMAGEN || sub != mejor || cab < 36 {
            return Err("trozo de imagen malo");
        }
        let (w, h, hx, hy, retardo) = (campo(4)?, campo(5)?, campo(6)?, campo(7)?, campo(8)?);
        if w == 0 || h == 0 || w > MAX_LADO as u32 || h > MAX_LADO as u32 {
            return Err("imagen de tamaño malo");
        }
        let desde = pos.checked_add(cab).ok_or("imagen cortada")?;
        let bytes = d.get(desde..desde + (w * h * 4) as usize).ok_or("imagen cortada")?;
        let punta = (hx.min(w - 1) as i32, hy.min(h - 1) as i32);
        let px = bytes.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        out.push(Fotograma { img: Rc::new(Imagen::de_premultiplicados(w as i32, h as i32, punta, px)), retardo: retardo.min(10_000) });
    }
    if out.is_empty() {
        return Err("sin imágenes");
    }
    Ok(out)
}

/// Una imagen para `escribir_xcursor`: tamaño nominal, ancho, alto, punto caliente, retardo y píxeles premultiplicados.
pub type ParaXcursor<'a> = (u32, u32, u32, (u32, u32), u32, &'a [u32]);

/// Escribe un fichero Xcursor (para las pruebas y las herramientas).
pub fn escribir_xcursor(imagenes: &[ParaXcursor]) -> Vec<u8> {
    let mut d = Vec::new();
    let w = |d: &mut Vec<u8>, v: u32| d.extend_from_slice(&v.to_le_bytes());
    d.extend_from_slice(b"Xcur");
    w(&mut d, 16);
    w(&mut d, 0x1_0000);
    w(&mut d, imagenes.len() as u32);
    let mut pos = 16 + 12 * imagenes.len() as u32;
    for &(nominal, ancho, alto, ..) in imagenes {
        w(&mut d, XCURSOR_IMAGEN);
        w(&mut d, nominal);
        w(&mut d, pos);
        pos += 36 + 4 * ancho * alto;
    }
    for &(nominal, ancho, alto, (hx, hy), retardo, px) in imagenes {
        for v in [36, XCURSOR_IMAGEN, nominal, 1, ancho, alto, hx, hy, retardo] {
            w(&mut d, v);
        }
        for &p in px {
            w(&mut d, p);
        }
    }
    d
}

/// El paquete de un tema instalado, del centro al compositor (`dashos_tema_v1.cursores_instalados`): "DCUR", versión
/// (1), cuántas formas y cuántos ficheros; por forma, su número y el fichero que le toca; por fichero, dónde empieza
/// (desde el principio del paquete) y lo que mide; y los ficheros Xcursor tal cual. Todo en u32 little-endian.
pub const MAX_PAQUETE: usize = 32 << 20;

pub fn escribir_paquete(formas: &[(u32, usize)], ficheros: &[Vec<u8>]) -> Vec<u8> {
    let mut d = Vec::new();
    let w = |d: &mut Vec<u8>, v: u32| d.extend_from_slice(&v.to_le_bytes());
    d.extend_from_slice(b"DCUR");
    w(&mut d, 1);
    w(&mut d, formas.len() as u32);
    w(&mut d, ficheros.len() as u32);
    for &(f, k) in formas {
        w(&mut d, f);
        w(&mut d, k as u32);
    }
    let mut pos = (d.len() + 8 * ficheros.len()) as u32;
    for f in ficheros {
        w(&mut d, pos);
        w(&mut d, f.len() as u32);
        pos += f.len() as u32;
    }
    for f in ficheros {
        d.extend_from_slice(f);
    }
    d
}

/// Lee un paquete: los fotogramas de cada forma, del tamaño nominal más cercano a `nominal`. Un fichero que no se
/// entiende se salta (sus formas saldrán del estilo Amiga); un paquete mal hecho es un error.
pub fn leer_paquete(d: &[u8], nominal: u32) -> Result<BTreeMap<u32, Rc<Vec<Fotograma>>>, &'static str> {
    if d.len() < 16 || &d[0..4] != b"DCUR" || u32_en(d, 4) != Some(1) {
        return Err("no es un paquete de cursores");
    }
    let (nf, nk) = (u32_en(d, 8).unwrap() as usize, u32_en(d, 12).unwrap() as usize);
    if nf > 4 * forma::MAX as usize || nk > nf {
        return Err("paquete de cursores malo");
    }
    let mut ficheros: Vec<Option<Rc<Vec<Fotograma>>>> = Vec::with_capacity(nk);
    let base = 16 + 8 * nf;
    for k in 0..nk {
        let (Some(desde), Some(largo)) = (u32_en(d, base + 8 * k), u32_en(d, base + 8 * k + 4)) else { return Err("paquete cortado") };
        let Some(bytes) = d.get(desde as usize..(desde as usize).checked_add(largo as usize).ok_or("paquete cortado")?) else {
            return Err("paquete cortado");
        };
        ficheros.push(leer_xcursor(bytes, nominal).ok().map(Rc::new));
    }
    let mut out = BTreeMap::new();
    for i in 0..nf {
        let (f, k) = (u32_en(d, 16 + 8 * i).ok_or("paquete cortado")?, u32_en(d, 20 + 8 * i).ok_or("paquete cortado")? as usize);
        if (1..=forma::MAX).contains(&f)
            && let Some(Some(fs)) = ficheros.get(k)
        {
            out.insert(f, fs.clone());
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------------------------------
// Lo que guarda el compositor.

/// El estilo de los cursores (Ajustes > Apariencia).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Estilo {
    /// El rojo de siempre.
    #[default]
    Amiga,
    /// Con el color de acento del tema.
    Tema,
    /// Un tema Xcursor instalado (lo que le falte, del estilo Amiga).
    Instalado,
}

impl Estilo {
    pub fn de_numero(n: u32) -> Option<Estilo> {
        match n {
            0 => Some(Estilo::Amiga),
            1 => Some(Estilo::Tema),
            2 => Some(Estilo::Instalado),
            _ => None,
        }
    }
}

/// El tamaño (Ajustes > Apariencia): normal (el de siempre), grande (1,5×) y muy grande (2×).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tamano {
    #[default]
    Normal,
    Grande,
    MuyGrande,
}

impl Tamano {
    pub fn de_numero(n: u32) -> Option<Tamano> {
        match n {
            0 => Some(Tamano::Normal),
            1 => Some(Tamano::Grande),
            2 => Some(Tamano::MuyGrande),
            _ => None,
        }
    }

    /// La escala de las formas propias, en medios.
    pub fn num(self) -> i32 {
        match self {
            Tamano::Normal => 2,
            Tamano::Grande => 3,
            Tamano::MuyGrande => 4,
        }
    }

    /// El tamaño nominal que se busca en un tema Xcursor.
    pub fn nominal(self) -> u32 {
        match self {
            Tamano::Normal => 24,
            Tamano::Grande => 36,
            Tamano::MuyGrande => 48,
        }
    }
}

/// Los cursores del compositor: el estilo, el tamaño, el acento del tema, lo ya dibujado y el tema instalado.
#[derive(Debug, Default)]
pub struct Cursores {
    estilo: Estilo,
    tamano: Tamano,
    acento: u32,
    /// Lo ya dibujado con el estilo, el tamaño y el acento de ahora: (propia, fase).
    hechas: BTreeMap<(Propia, usize), Rc<Imagen>>,
    /// Las formas del tema instalado.
    instaladas: BTreeMap<u32, Rc<Vec<Fotograma>>>,
}

impl Cursores {
    pub fn new(acento: u32) -> Self {
        Cursores { acento, ..Default::default() }
    }

    pub fn estilo(&self) -> Estilo {
        self.estilo
    }

    pub fn tamano(&self) -> Tamano {
        self.tamano
    }

    /// Otro estilo propio (Amiga o Del tema) y tamaño. Con Instalado, `poner_instaladas`.
    pub fn poner(&mut self, estilo: Estilo, tamano: Tamano) {
        if (estilo, tamano) != (self.estilo, self.tamano) {
            self.hechas.clear();
        }
        if estilo != Estilo::Instalado {
            self.instaladas.clear();
        }
        self.estilo = estilo;
        self.tamano = tamano;
    }

    /// Otro color de acento (el tema cambió): con el estilo Del tema, se vuelve a dibujar todo.
    pub fn poner_acento(&mut self, acento: u32) {
        if acento != self.acento && self.estilo == Estilo::Tema {
            self.hechas.clear();
        }
        self.acento = acento;
    }

    /// Un tema instalado, de su paquete, con el tamaño `tamano`. Cuántas formas trae; si el paquete no vale, error y
    /// se queda como estaba.
    pub fn poner_instaladas(&mut self, tamano: Tamano, paquete: &[u8]) -> Result<usize, &'static str> {
        let formas = leer_paquete(paquete, tamano.nominal())?;
        self.poner(Estilo::Instalado, tamano);
        self.hechas.clear();
        let n = formas.len();
        self.instaladas = formas;
        Ok(n)
    }

    /// La paleta de lo que se dibuja: el rojo, o el del acento con el estilo Del tema.
    pub fn paleta(&self) -> Paleta {
        if self.estilo == Estilo::Tema { del_acento(self.acento) } else { AMIGA }
    }

    /// La imagen de la forma `f` (número de cursor-shape) a la hora `ms`, y si se anima (entonces hay que componer otra
    /// vez al rato).
    pub fn imagen(&mut self, f: u32, ms: u32) -> (Rc<Imagen>, bool) {
        if self.estilo == Estilo::Instalado
            && let Some(fs) = self.instaladas.get(&f)
        {
            let total: u32 = fs.iter().map(|x| x.retardo).sum();
            if fs.len() < 2 || total == 0 {
                return (fs[0].img.clone(), false);
            }
            let mut t = ms % total;
            for x in fs.iter() {
                if t < x.retardo {
                    return (x.img.clone(), true);
                }
                t -= x.retardo;
            }
            return (fs[0].img.clone(), true);
        }
        let p = propia(f);
        let fase = if p.animada() { (ms / RETARDO_MS) as usize % FASES } else { 0 };
        let (num, pal) = (self.tamano.num(), self.paleta());
        let img = self.hechas.entry((p, fase)).or_insert_with(|| Rc::new(dibujar(p, fase, num, &pal))).clone();
        (img, p.animada())
    }
}
