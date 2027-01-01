//! Los efectos del escritorio (lo pidió el usuario el 2026-12-04): qué efecto lleva cada cosa (las ventanas, el borde de
//! las cajas, los iconos, el dock, las barras, el mosaico, los escritorios) en cada momento (siempre, al abrir, al
//! cerrar, con el puntero encima, al desplazar, al mover, al cambiar), y cómo se pintan los que pinta el compositor.
//!
//! Los ajustes van en texto, una línea por efecto, como los demás ajustes del escritorio (`ENV:Desktop/effects`; S53:
//! las claves en inglés, y se siguen entendiendo las de antes en castellano):
//!
//! ```text
//! profile = vivid
//! reduce_motion = no
//! borders.always = neon color=#c8d2dc duration=2600 intensity=100
//! windows.open = grow duration=300 curve=bezier:0.05,0.9,0.1,1.05 scale=80
//! windows.close = grow duration=220 curve=bezier:0.4,0,0.9,0.5 scale=80
//! tiling.scroll = slide curve=spring:700:0.55
//! windows.move = slide curve=spring:800:0.6
//! workspaces.switch = slide-fade duration=350 curve=bezier:0.2,0.9,0.2,1 distance=20
//! borders.active = spin duration=4000 colors=theme
//! ```
//!
//! Lo que no se entiende se salta y queda lo de fábrica (`Efectos::default`, el perfil "Vivo"). S58
//! (`docs/diseño/S58-animaciones-del-mosaico.md`) añadió el mosaico, mover, crecer, deslizar con fundido y el borde que
//! gira, cada uno con su curva (`curvas`: bézier o muelle) y su duración (la de un muelle es la suya). El compositor
//! aplica:
//!
//! - `borders.always`: el borde de las ventanas de las cajas (`solid`, `neon` o `none`).
//! - `borders.active`: el borde de la ventana activa, de todas (`spin`: un degradado de dos o tres colores, de serie los
//!   del tema, que da vueltas en `duration`; `solid` o `none`).
//! - `windows.open` y `windows.close`: `grow` (sale pequeña, al `scale` %, desde su centro y crece; al cerrar, se encoge
//!   y se desvanece), `fade`, `flash` o `none`.
//! - `tiling.scroll` y `windows.move`: `slide` (la vista del mosaico que se desplaza y las ventanas que cambian de sitio
//!   van por su curva: con un muelle poco amortiguado, se pasan y vuelven) o `none` (de golpe).
//! - `workspaces.switch`: `slide-fade` (lo que sale resbala `distance` % y se funde; lo que entra, al revés), `slide`,
//!   `fade` o `none`.
//!
//! `reduce_motion = yes` (menos movimiento): nada se mueve ni crece; abrir, cerrar y cambiar de escritorio, con un
//! fundido corto (`FUNDIDO_CORTO_MS`), y los bordes, quietos. `profile` dice de qué perfil salió (`vivid`, `sober`,
//! `none` o `custom`): lo usa Ajustes.
//!
//! Lo de los iconos, el dock y las barras se guarda y se escribe igual, para quien lo pinte.
//!
//! El borde de las cajas: una tira fina en el lado izquierdo de cada ventana de una caja, del mismo color neutro en la
//! caja Linux y en la Amiga, sin nombre. Se nota que la ventana no es de DashOS, pero no de qué caja es (lo pidió el
//! usuario: hay quien no quiere ver "Linux" en sus ventanas). De qué caja es, en el monitor de procesos.

use alloc::string::String;
use alloc::vec::Vec;

use super::Rect;
use crate::curvas::Curva;

/// A qué se aplica un efecto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Objetivo {
    /// Las ventanas (todas).
    Ventanas,
    /// Los bordes: el de las ventanas de las cajas (`Siempre`) y el de la ventana activa (`Activa`).
    Bordes,
    Iconos,
    Dock,
    Barras,
    /// La vista del mosaico (S58).
    Mosaico,
    /// Los espacios de trabajo (S58).
    Escritorios,
}

/// Cuándo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Momento {
    Siempre,
    Abrir,
    Cerrar,
    Encima,
    /// Al desplazarse (la vista del mosaico).
    Desplazar,
    /// Al cambiar de sitio.
    Mover,
    /// Al cambiar (de escritorio).
    Cambiar,
    /// La que tiene el teclado.
    Activa,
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
    /// S58: sale pequeña desde su centro y crece (y al irse, se encoge y se desvanece).
    Crecer,
    /// S58: se desliza por su curva.
    Deslizar,
    /// S58: se desliza y se funde a la vez.
    DeslizarFundido,
    /// S58: un degradado que da vueltas.
    Giro,
}

/// Un efecto: su tipo, su color (ARGB), lo que dura (o su periodo, si es continuo), su intensidad (0 a 100), su curva,
/// cuánto (el tamaño de partida de `Crecer` o lo que se desliza `DeslizarFundido`, en %) y sus colores (los de un
/// degradado; todo ceros, los del tema).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Efecto {
    pub tipo: Tipo,
    pub color: u32,
    pub duracion_ms: u32,
    pub intensidad: u8,
    pub curva: Curva,
    pub cuanto: u8,
    pub colores: [u32; 3],
}

impl Efecto {
    /// Un efecto de `tipo` con lo demás de serie.
    pub const fn de(tipo: Tipo) -> Efecto {
        Efecto { tipo, color: COLOR_DESTELLO, duracion_ms: 500, intensidad: 100, curva: Curva::Lineal, cuanto: 80, colores: [0; 3] }
    }

    pub const fn ninguno() -> Efecto {
        Efecto { duracion_ms: 0, intensidad: 0, color: 0, ..Efecto::de(Tipo::Ninguno) }
    }

    /// La curva lista para animar (`curvas::Avance`).
    pub fn avance(&self) -> crate::curvas::Avance {
        crate::curvas::Avance::new(self.curva, self.duracion_ms)
    }
}

// Los nombres de los ficheros (S53, en inglés) y, detrás, los de antes en castellano: se leen todos, se escriben los
// primeros.
const OBJETIVOS: [(Objetivo, &str); 14] = [
    (Objetivo::Ventanas, "windows"),
    (Objetivo::Bordes, "borders"),
    (Objetivo::Iconos, "icons"),
    (Objetivo::Dock, "dock"),
    (Objetivo::Barras, "bars"),
    (Objetivo::Mosaico, "tiling"),
    (Objetivo::Escritorios, "workspaces"),
    (Objetivo::Ventanas, "ventanas"),
    (Objetivo::Bordes, "bordes"),
    (Objetivo::Iconos, "iconos"),
    (Objetivo::Barras, "barras"),
    (Objetivo::Mosaico, "mosaico"),
    (Objetivo::Escritorios, "escritorios"),
    (Objetivo::Dock, "dock"),
];
const MOMENTOS: [(Momento, &str); 16] = [
    (Momento::Siempre, "always"),
    (Momento::Abrir, "open"),
    (Momento::Cerrar, "close"),
    (Momento::Encima, "hover"),
    (Momento::Desplazar, "scroll"),
    (Momento::Mover, "move"),
    (Momento::Cambiar, "switch"),
    (Momento::Activa, "active"),
    (Momento::Siempre, "siempre"),
    (Momento::Abrir, "abrir"),
    (Momento::Cerrar, "cerrar"),
    (Momento::Encima, "encima"),
    (Momento::Desplazar, "desplazar"),
    (Momento::Mover, "mover"),
    (Momento::Cambiar, "cambiar"),
    (Momento::Activa, "activa"),
];
const TIPOS: [(Tipo, &str); 18] = [
    (Tipo::Ninguno, "none"),
    (Tipo::Fijo, "solid"),
    (Tipo::Neon, "neon"),
    (Tipo::Destello, "flash"),
    (Tipo::Desvanecer, "fade"),
    (Tipo::Crecer, "grow"),
    (Tipo::Deslizar, "slide"),
    (Tipo::DeslizarFundido, "slide-fade"),
    (Tipo::Giro, "spin"),
    (Tipo::Ninguno, "ninguno"),
    (Tipo::Fijo, "fijo"),
    (Tipo::Neon, "neon"),
    (Tipo::Destello, "destello"),
    (Tipo::Desvanecer, "desvanecer"),
    (Tipo::Crecer, "crecer"),
    (Tipo::Deslizar, "deslizar"),
    (Tipo::DeslizarFundido, "deslizar-fundido"),
    (Tipo::Giro, "giro"),
];

/// Los tipos que tienen sentido en cada objetivo y momento que pinta el compositor (para las listas de Ajustes); los
/// demás, todos.
pub fn tipos_de(o: Objetivo, m: Momento) -> &'static [Tipo] {
    match (o, m) {
        (Objetivo::Bordes, Momento::Siempre) => &[Tipo::Neon, Tipo::Fijo, Tipo::Ninguno],
        (Objetivo::Bordes, Momento::Activa) => &[Tipo::Giro, Tipo::Fijo, Tipo::Ninguno],
        (Objetivo::Ventanas, Momento::Abrir | Momento::Cerrar) => &[Tipo::Crecer, Tipo::Desvanecer, Tipo::Destello, Tipo::Ninguno],
        (Objetivo::Mosaico, Momento::Desplazar) | (Objetivo::Ventanas, Momento::Mover) => &[Tipo::Deslizar, Tipo::Ninguno],
        (Objetivo::Escritorios, Momento::Cambiar) => &[Tipo::DeslizarFundido, Tipo::Deslizar, Tipo::Desvanecer, Tipo::Ninguno],
        _ => &[Tipo::Ninguno, Tipo::Fijo, Tipo::Neon, Tipo::Destello, Tipo::Desvanecer],
    }
}

/// El nombre de un tipo en el fichero (`grow`, `slide-fade`...).
pub fn nombre_tipo(t: Tipo) -> &'static str {
    nombre(&TIPOS, t)
}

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
/// S58: cada cuánto, mientras algo se mueve o crece (60 cuadros por segundo; si un cuadro no llega a tiempo, la
/// animación se salta pasos y acaba cuando toca).
pub const PASO_MOVIMIENTO_MS: u32 = 16;
/// S58: lo más largo del texto de los efectos (`dashos_tema_v1.efectos`).
pub const MAX_TEXTO: usize = 4096;
/// S58: lo más que mide (en píxeles) una imagen de crecer o encoger: la foto de la que se va, la de la que aparece y
/// su copia escalada (1,6 MB cada una). El pintor no escala, así que cada cuadro lleva su copia, y el compositor tiene
/// 16 MB. Una ventana más grande (las del mosaico a 1920 x 1080) aparece fundiéndose con sus capas, sin copias, y al
/// cerrarse se va sin más.
pub const MAX_PX_ANIMACION: i64 = 400_000;

/// S58: si una ventana de `r` cabe en `MAX_PX_ANIMACION` para crecer y encoger (con lo que se pasa una curva que
/// rebota, un 5 % por lado; si se pasa más, se pinta a su tamaño: `cuadros_apariciones`).
pub fn cabe_animada(r: Rect) -> bool {
    r.w > 0 && r.h > 0 && r.w as i64 * r.h as i64 * 110 / 100 <= MAX_PX_ANIMACION
}

/// S58: `n` bytes a cero, o `None` si no hay memoria (sin pánico: el cuadro va sin animar).
pub fn reservar(n: usize) -> Option<Vec<u8>> {
    let mut v = Vec::new();
    v.try_reserve_exact(n).ok()?;
    v.resize(n, 0);
    Some(v)
}
/// S58: el fundido de menos movimiento.
pub const FUNDIDO_CORTO_MS: u32 = 150;
/// S58: lo que mide de grueso el borde que gira, y cada cuánto se repinta (a pocos cuadros por segundo: es una tira).
pub const GRUESO_GIRO: i32 = 3;
pub const PASO_GIRO_MS: u32 = 66;

/// S58: los perfiles de Ajustes > Apariencia > Efectos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Perfil {
    /// Sin rebote ni giro: todo llega sin pasarse.
    Sobrio,
    /// Los cuatro de S58 (de serie).
    Vivo,
    /// Nada se anima (el borde de las cajas, liso: dice de qué es la ventana).
    Ninguno,
    /// Cambiado a mano.
    Propio,
}

const PERFILES: [(Perfil, &str); 4] = [(Perfil::Sobrio, "sober"), (Perfil::Vivo, "vivid"), (Perfil::Ninguno, "none"), (Perfil::Propio, "custom")];

/// Los efectos de cada cosa en cada momento.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Efectos {
    tabla: Vec<(Objetivo, Momento, Efecto)>,
    /// De qué perfil salió (lo dice el texto; `poner` no lo cambia).
    pub perfil: Perfil,
    /// Accesibilidad: menos movimiento (ver arriba).
    pub menos_movimiento: bool,
}

impl Default for Efectos {
    fn default() -> Efectos {
        Efectos::perfil(Perfil::Vivo)
    }
}

impl Efectos {
    /// Sin ningún efecto (el de las pruebas que miran daños y píxeles exactos, como sin sombras).
    pub fn ninguno() -> Efectos {
        Efectos { tabla: Vec::new(), perfil: Perfil::Propio, menos_movimiento: false }
    }

    /// Los de un perfil.
    pub fn perfil(p: Perfil) -> Efectos {
        use Momento as M;
        use Objetivo as O;
        let e = |tipo, duracion_ms, curva| Efecto { duracion_ms, curva, ..Efecto::de(tipo) };
        let tabla = match p {
            Perfil::Vivo | Perfil::Propio => alloc::vec![
                (O::Bordes, M::Siempre, Efecto { color: COLOR_BORDE, ..e(Tipo::Neon, 2600, Curva::Lineal) }),
                (O::Ventanas, M::Abrir, Efecto { cuanto: 80, ..e(Tipo::Crecer, 300, Curva::bezier(50, 900, 100, 1050)) }),
                (O::Ventanas, M::Cerrar, Efecto { cuanto: 80, ..e(Tipo::Crecer, 220, Curva::bezier(400, 0, 900, 500)) }),
                (O::Mosaico, M::Desplazar, e(Tipo::Deslizar, 500, Curva::muelle(700, 550))),
                (O::Ventanas, M::Mover, e(Tipo::Deslizar, 500, Curva::muelle(800, 600))),
                (O::Escritorios, M::Cambiar, Efecto { cuanto: 20, ..e(Tipo::DeslizarFundido, 350, Curva::bezier(200, 900, 200, 1000)) }),
                (O::Bordes, M::Activa, e(Tipo::Giro, 4000, Curva::Lineal)),
            ],
            Perfil::Sobrio => alloc::vec![
                (O::Bordes, M::Siempre, Efecto { color: COLOR_BORDE, ..e(Tipo::Fijo, 2600, Curva::Lineal) }),
                (O::Ventanas, M::Abrir, Efecto { cuanto: 92, ..e(Tipo::Crecer, 220, Curva::bezier(200, 800, 200, 1000)) }),
                (O::Ventanas, M::Cerrar, Efecto { cuanto: 92, ..e(Tipo::Crecer, 180, Curva::bezier(400, 0, 900, 500)) }),
                (O::Mosaico, M::Desplazar, e(Tipo::Deslizar, 500, Curva::muelle(800, 1000))),
                (O::Ventanas, M::Mover, e(Tipo::Deslizar, 500, Curva::muelle(800, 1000))),
                (O::Escritorios, M::Cambiar, Efecto { cuanto: 10, ..e(Tipo::DeslizarFundido, 250, Curva::bezier(200, 800, 200, 1000)) }),
                (O::Bordes, M::Activa, e(Tipo::Ninguno, 500, Curva::Lineal)),
            ],
            Perfil::Ninguno => alloc::vec![
                (O::Bordes, M::Siempre, Efecto { color: COLOR_BORDE, ..e(Tipo::Fijo, 2600, Curva::Lineal) }),
                (O::Ventanas, M::Abrir, e(Tipo::Ninguno, 500, Curva::Lineal)),
                (O::Ventanas, M::Cerrar, e(Tipo::Ninguno, 500, Curva::Lineal)),
                (O::Mosaico, M::Desplazar, e(Tipo::Ninguno, 500, Curva::Lineal)),
                (O::Ventanas, M::Mover, e(Tipo::Ninguno, 500, Curva::Lineal)),
                (O::Escritorios, M::Cambiar, e(Tipo::Ninguno, 500, Curva::Lineal)),
                (O::Bordes, M::Activa, e(Tipo::Ninguno, 500, Curva::Lineal)),
            ],
        };
        Efectos { tabla, perfil: if p == Perfil::Propio { Perfil::Vivo } else { p }, menos_movimiento: false }
    }

    /// El efecto de `o` en `m` tal como está puesto (`Tipo::Ninguno` si no hay), sin menos movimiento.
    pub fn puesto(&self, o: Objetivo, m: Momento) -> Efecto {
        self.tabla.iter().find(|e| e.0 == o && e.1 == m).map(|e| e.2).unwrap_or(Efecto::ninguno())
    }

    /// El efecto de `o` en `m` que se pinta: con menos movimiento, nada se mueve ni crece, abrir, cerrar y cambiar de
    /// escritorio van con un fundido corto y los bordes, quietos.
    pub fn de(&self, o: Objetivo, m: Momento) -> Efecto {
        let e = self.puesto(o, m);
        if !self.menos_movimiento || e.tipo == Tipo::Ninguno {
            return e;
        }
        let corto = Efecto { tipo: Tipo::Desvanecer, duracion_ms: FUNDIDO_CORTO_MS, curva: Curva::Lineal, ..e };
        match (o, m) {
            (Objetivo::Mosaico, Momento::Desplazar) | (Objetivo::Ventanas, Momento::Mover) => Efecto::ninguno(),
            (Objetivo::Ventanas, Momento::Abrir | Momento::Cerrar) | (Objetivo::Escritorios, Momento::Cambiar) => corto,
            (Objetivo::Bordes, _) if matches!(e.tipo, Tipo::Neon | Tipo::Giro) => Efecto { tipo: Tipo::Fijo, ..e },
            _ => e,
        }
    }

    /// Pone el efecto de `o` en `m`.
    pub fn poner(&mut self, o: Objetivo, m: Momento, e: Efecto) {
        match self.tabla.iter_mut().find(|x| x.0 == o && x.1 == m) {
            Some(x) => x.2 = e,
            None => self.tabla.push((o, m, e)),
        }
    }

    /// Los de fábrica con lo que diga `texto` encima (ver el formato arriba). Con `profile = ...`, se parte de los de
    /// ese perfil.
    pub fn de_texto(texto: &str) -> Efectos {
        let mut e = Efectos::default();
        // El perfil primero, esté donde esté: lo demás va encima.
        for linea in texto.lines() {
            if let Some((k, v)) = linea.split_once('=')
                && matches!(k.trim(), "profile" | "perfil")
                && let Some(p) = buscar(&PERFILES, v.trim())
            {
                e = Efectos::perfil(p);
                e.perfil = p;
            }
        }
        for linea in texto.lines() {
            let linea = linea.trim();
            if linea.is_empty() || linea.starts_with('#') {
                continue;
            }
            let Some((clave, valor)) = linea.split_once('=') else { continue };
            if matches!(clave.trim(), "reduce_motion" | "menos_movimiento") {
                e.menos_movimiento = matches!(valor.trim(), "yes" | "1" | "sí" | "si");
                continue;
            }
            let Some((o, m)) = clave.trim().split_once('.') else { continue };
            let (Some(o), Some(m)) = (buscar(&OBJETIVOS, o.trim()), buscar(&MOMENTOS, m.trim())) else { continue };
            let mut partes = valor.split_whitespace();
            let Some(tipo) = partes.next().and_then(|t| buscar(&TIPOS, t)) else { continue };
            let mut ef = e.tabla.iter().find(|x| x.0 == o && x.1 == m).map_or(Efecto::de(tipo), |x| x.2);
            ef.tipo = tipo;
            for p in partes {
                let Some((k, v)) = p.split_once('=') else { continue };
                match k {
                    "color" => {
                        if let Some(c) = color(v) {
                            ef.color = c;
                        }
                    }
                    "duration" | "duracion" => {
                        if let Ok(d) = v.parse::<u32>() {
                            ef.duracion_ms = d.clamp(50, 60_000);
                        }
                    }
                    "intensity" | "intensidad" => {
                        if let Ok(i) = v.parse::<u32>() {
                            ef.intensidad = i.min(100) as u8;
                        }
                    }
                    "curve" | "curva" => {
                        if let Some(c) = Curva::de_texto(v) {
                            ef.curva = c;
                        }
                    }
                    "scale" | "distance" | "escala" | "distancia" => {
                        if let Ok(c) = v.parse::<u32>() {
                            ef.cuanto = c.clamp(10, 100) as u8;
                        }
                    }
                    "colors" | "colores" => {
                        if v == "theme" || v == "tema" {
                            ef.colores = [0; 3];
                        } else {
                            let cs: Vec<u32> = v.split(',').filter_map(color).take(3).collect();
                            if cs.len() >= 2 {
                                ef.colores = [cs[0], cs[1], cs.get(2).copied().unwrap_or(0)];
                            }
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
        let mut s = alloc::format!("profile = {}\nreduce_motion = {}\n", nombre(&PERFILES, self.perfil), if self.menos_movimiento { "yes" } else { "no" });
        for (o, m, e) in &self.tabla {
            s.push_str(&alloc::format!(
                "{}.{} = {} color=#{:06x} duration={} intensity={}",
                nombre(&OBJETIVOS, *o),
                nombre(&MOMENTOS, *m),
                nombre(&TIPOS, e.tipo),
                e.color & 0x00ff_ffff,
                e.duracion_ms,
                e.intensidad
            ));
            if e.curva != Curva::Lineal {
                s.push_str(&alloc::format!(" curve={}", e.curva.a_texto()));
            }
            match e.tipo {
                Tipo::Crecer => s.push_str(&alloc::format!(" scale={}", e.cuanto)),
                Tipo::Deslizar | Tipo::DeslizarFundido => s.push_str(&alloc::format!(" distance={}", e.cuanto)),
                Tipo::Giro if e.colores[0] != 0 => {
                    let cs: Vec<String> = e.colores.iter().filter(|&&c| c != 0).map(|c| alloc::format!("#{:06x}", c & 0x00ff_ffff)).collect();
                    s.push_str(&alloc::format!(" colors={}", cs.join(",")));
                }
                Tipo::Giro => s.push_str(" colors=theme"),
                _ => {}
            }
            s.push('\n');
        }
        s
    }
}

/// "#rrggbb" en ARGB opaco.
fn color(v: &str) -> Option<u32> {
    v.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok()).map(|c| 0xff00_0000 | c)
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

/// La tira del borde de una caja que ocupa `caja`: por dentro, en el lado izquierdo. Con los temas que pintan el marco
/// entero (S50), de esquina a esquina sin pisarlas: si no, se sale de lo redondo.
pub fn tira_borde(caja: Rect) -> Rect {
    let m = super::decoracion::medidas();
    let esquina = if m.lado > 0 && caja.h > 4 * m.radio { m.radio } else { 0 };
    Rect { x: caja.x, y: caja.y + esquina, w: ANCHO_BORDE.min(caja.w).max(0), h: (caja.h - 2 * esquina).max(0) }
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

/// S58: lo que ocupa una ventana que ocupa `r` a `escala` milésimas de su tamaño, desde su centro.
pub fn rect_crecer(r: Rect, escala: i32) -> Rect {
    let e = escala.clamp(0, 2000);
    let (w, h) = ((r.w as i64 * e as i64 / 1000) as i32, (r.h as i64 * e as i64 / 1000) as i32);
    Rect { x: r.x + (r.w - w) / 2, y: r.y + (r.h - h) / 2, w: w.max(1), h: h.max(1) }
}

/// S58: los píxeles `px` (ARGB, `w` x `h`, `linea` bytes por fila) a `nw` x `nh`, por el vecino más cercano (es lo que
/// cuesta menos: lo de mientras crece; el último cuadro es la ventana de verdad, nítida).
pub fn escalar_vecino(px: &[u8], w: i32, h: i32, linea: usize, nw: i32, nh: i32) -> Option<Vec<u8>> {
    let (w, h, nw, nh) = (w.max(1) as usize, h.max(1) as usize, nw.max(1) as usize, nh.max(1) as usize);
    let mut out = reservar(nw * nh * 4)?;
    let xs: Vec<usize> = (0..nw).map(|x| ((2 * x + 1) * w / (2 * nw)).min(w - 1) * 4).collect();
    for y in 0..nh {
        let sy = ((2 * y + 1) * h / (2 * nh)).min(h - 1);
        let fila = &px[sy * linea..];
        let destino = &mut out[y * nw * 4..(y + 1) * nw * 4];
        for (d, &sx) in destino.chunks_exact_mut(4).zip(&xs) {
            d.copy_from_slice(&fila[sx..sx + 4]);
        }
    }
    Some(out)
}

/// S58: los colores del degradado del borde que gira: los del efecto o, si no tiene, los del tema (`tema`, hasta tres).
pub fn colores_giro(e: &Efecto, tema: [u32; 3]) -> Vec<u32> {
    let propios: Vec<u32> = e.colores.iter().copied().filter(|&c| c != 0).collect();
    if propios.len() >= 2 { propios } else { tema.iter().copied().filter(|&c| c != 0).collect() }
}

/// De `a` a `b` (ARGB opacos) en `t` milésimas.
fn mezcla(a: u32, b: u32, t: u32) -> u32 {
    let c = |s: u32| (((a >> s) & 0xff) * (1000 - t) + ((b >> s) & 0xff) * t) / 1000;
    0xff00_0000 | c(16) << 16 | c(8) << 8 | c(0)
}

/// S58: el borde que gira alrededor de una ventana que ocupa `r`, a la hora `ms`: cuatro tiras de `GRUESO_GIRO` por
/// fuera de la ventana, con un degradado de `colores` (cíclico) que da una vuelta al contorno cada `duracion_ms` del
/// efecto. La hora va a saltos de `PASO_GIRO_MS` (se repinta a pocos cuadros por segundo). Cada tira, con sus píxeles
/// (ARGB premultiplicado): el de fuera, más tenue.
pub fn pixeles_giro(e: &Efecto, colores: &[u32], r: Rect, ms: u32) -> Vec<(Rect, Vec<u8>)> {
    let g = GRUESO_GIRO;
    let fuera = Rect { x: r.x - g, y: r.y - g, w: r.w + 2 * g, h: r.h + 2 * g };
    let tiras = [
        Rect { x: fuera.x, y: fuera.y, w: fuera.w, h: g },
        Rect { x: fuera.x + fuera.w - g, y: fuera.y + g, w: g, h: (fuera.h - 2 * g).max(0) },
        Rect { x: fuera.x, y: fuera.y + fuera.h - g, w: fuera.w, h: g },
        Rect { x: fuera.x, y: fuera.y + g, w: g, h: (fuera.h - 2 * g).max(0) },
    ];
    if colores.is_empty() || fuera.w <= 0 || fuera.h <= 0 {
        return Vec::new();
    }
    let (w, h) = (fuera.w as i64, fuera.h as i64);
    let contorno = (2 * (w + h)).max(1);
    let periodo = e.duracion_ms.max(500) as i64;
    let ms = (ms / PASO_GIRO_MS * PASO_GIRO_MS) as i64;
    let fase = ms % periodo * 1000 / periodo;
    let n = colores.len() as i64;
    let color_en = |s: i64| -> u32 {
        // Dónde cae en el degradado (de 0 a 1000, una vuelta), y entre qué dos colores.
        let f = (s * 1000 / contorno + 1000 - fase).rem_euclid(1000);
        let k = f * n / 1000;
        let t = (f * n % 1000) as u32;
        mezcla(colores[k as usize], colores[((k + 1) % n) as usize], t)
    };
    let alfas: [u32; GRUESO_GIRO as usize] = [110, 255, 255];
    let mut out = Vec::new();
    for (k, t) in tiras.iter().enumerate() {
        if t.w <= 0 || t.h <= 0 {
            continue;
        }
        let mut px = Vec::with_capacity((t.w * t.h * 4) as usize);
        for y in 0..t.h as i64 {
            for x in 0..t.w as i64 {
                // El sitio en el contorno (como el destello) y lo lejos que está de la ventana (0, el de fuera).
                let (s, hondo) = match k {
                    0 => (x, y),
                    1 => (w + g as i64 + y, g as i64 - 1 - x),
                    2 => (w + h + (w - 1 - x), g as i64 - 1 - y),
                    _ => (2 * w + h + (h - 1 - g as i64 - y), x),
                };
                let a = alfas[hondo.clamp(0, g as i64 - 1) as usize] * e.intensidad as u32 / 100;
                px.extend_from_slice(&pixel(color_en(s), a));
            }
        }
        out.push((*t, px));
    }
    out
}

/// S58: las tiras del borde que gira de una ventana que ocupa `r` (lo que se daña).
pub fn tiras_giro(r: Rect) -> [Rect; 4] {
    let g = GRUESO_GIRO;
    let f = Rect { x: r.x - g, y: r.y - g, w: r.w + 2 * g, h: r.h + 2 * g };
    [
        Rect { h: g, ..f },
        Rect { x: f.x + f.w - g, y: f.y + g, w: g, h: (f.h - 2 * g).max(0) },
        Rect { y: f.y + f.h - g, h: g, ..f },
        Rect { y: f.y + g, w: g, h: (f.h - 2 * g).max(0), ..f },
    ]
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// S50: con el marco entero, la tira de las cajas no pisa las esquinas redondas; con los demás, ocupa todo el lado.
    #[test]
    fn la_tira_respeta_las_esquinas_del_marco() {
        use super::super::decoracion as d;
        let v = Rect { x: 40, y: 76, w: 822, h: 424 };
        d::poner_tema(0);
        assert_eq!(tira_borde(v), Rect { x: 40, y: 76, w: ANCHO_BORDE, h: 424 });
        for c in [d::TEMA_ZAFIRO, d::TEMA_AMBAR] {
            d::poner_tema(c);
            let r = d::radio_marco();
            assert_eq!(tira_borde(v), Rect { x: 40, y: 76 + r, w: ANCHO_BORDE, h: 424 - 2 * r });
            // Una ventana muy baja la lleva entera: que se siga viendo.
            assert_eq!(tira_borde(Rect { h: 20, ..v }).h, 20);
        }
        d::poner_tema(0);
    }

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
        e.poner(Objetivo::Dock, Momento::Encima, Efecto { tipo: Tipo::Desvanecer, color: 0xff11_2233, duracion_ms: 300, intensidad: 50, ..Efecto::de(Tipo::Ninguno) });
        e.poner(Objetivo::Bordes, Momento::Activa, Efecto { colores: [0xff10_2030, 0xff40_5060, 0], ..e.puesto(Objetivo::Bordes, Momento::Activa) });
        e.menos_movimiento = true;
        assert_eq!(Efectos::de_texto(&e.a_texto()), e);
        for p in [Perfil::Sobrio, Perfil::Vivo, Perfil::Ninguno] {
            assert_eq!(Efectos::de_texto(&Efectos::perfil(p).a_texto()), Efectos::perfil(p), "{:?}", p);
        }
    }

    #[test]
    fn texto_que_no_vale_deja_lo_de_fabrica() {
        let e = Efectos::de_texto("borders.always = solid color=#zzzzzz\nnada\nwindows.open = none\nraro.open = neon\ntiling.scroll = slide curve=nada\n");
        assert_eq!(e.de(Objetivo::Bordes, Momento::Siempre).tipo, Tipo::Fijo);
        assert_eq!(e.de(Objetivo::Bordes, Momento::Siempre).color, COLOR_BORDE);
        assert_eq!(e.de(Objetivo::Ventanas, Momento::Abrir).tipo, Tipo::Ninguno);
        assert_eq!(e.de(Objetivo::Ventanas, Momento::Cerrar).tipo, Tipo::Crecer);
        assert_eq!(e.de(Objetivo::Iconos, Momento::Abrir).tipo, Tipo::Ninguno);
        assert_eq!(e.de(Objetivo::Mosaico, Momento::Desplazar).curva, Curva::muelle(700, 550));
    }

    #[test]
    fn las_claves_de_antes_en_castellano_se_entienden() {
        let e = Efectos::de_texto("bordes.siempre = fijo\nventanas.abrir = destello duracion=600\nmosaico.desplazar = ninguno\n");
        assert_eq!(e.de(Objetivo::Bordes, Momento::Siempre).tipo, Tipo::Fijo);
        assert_eq!(e.de(Objetivo::Ventanas, Momento::Abrir).tipo, Tipo::Destello);
        assert_eq!(e.de(Objetivo::Ventanas, Momento::Abrir).duracion_ms, 600);
        assert_eq!(e.de(Objetivo::Mosaico, Momento::Desplazar).tipo, Tipo::Ninguno);
        // Y se escriben en inglés.
        assert!(e.a_texto().contains("windows.open = flash"));
    }

    #[test]
    fn perfiles() {
        let vivo = Efectos::default();
        assert_eq!(vivo.perfil, Perfil::Vivo);
        assert_eq!(vivo.de(Objetivo::Ventanas, Momento::Abrir).tipo, Tipo::Crecer);
        assert_eq!(vivo.de(Objetivo::Escritorios, Momento::Cambiar).tipo, Tipo::DeslizarFundido);
        assert_eq!(vivo.de(Objetivo::Bordes, Momento::Activa).tipo, Tipo::Giro);
        // El rebote: un muelle poco amortiguado.
        let Curva::Muelle { amortiguacion, .. } = vivo.de(Objetivo::Mosaico, Momento::Desplazar).curva else { panic!() };
        assert!(amortiguacion < 1000);
        // Sobrio: sin rebote ni giro.
        let sobrio = Efectos::perfil(Perfil::Sobrio);
        for (o, m) in [(Objetivo::Mosaico, Momento::Desplazar), (Objetivo::Ventanas, Momento::Mover)] {
            let Curva::Muelle { amortiguacion, .. } = sobrio.de(o, m).curva else { panic!() };
            assert!(amortiguacion >= 1000);
        }
        assert_ne!(sobrio.de(Objetivo::Bordes, Momento::Activa).tipo, Tipo::Giro);
        // Ninguno: nada se anima; el borde de las cajas, liso.
        let nada = Efectos::perfil(Perfil::Ninguno);
        for (o, m) in [(Objetivo::Ventanas, Momento::Abrir), (Objetivo::Ventanas, Momento::Cerrar), (Objetivo::Mosaico, Momento::Desplazar), (Objetivo::Escritorios, Momento::Cambiar), (Objetivo::Bordes, Momento::Activa)] {
            assert_eq!(nada.de(o, m).tipo, Tipo::Ninguno);
        }
        assert_eq!(nada.de(Objetivo::Bordes, Momento::Siempre).tipo, Tipo::Fijo);
        // El perfil del texto manda, y lo de encima, encima.
        let e = Efectos::de_texto("windows.open = fade\nprofile = sober\n");
        assert_eq!(e.perfil, Perfil::Sobrio);
        assert_eq!(e.de(Objetivo::Ventanas, Momento::Abrir).tipo, Tipo::Desvanecer);
        assert_eq!(e.de(Objetivo::Ventanas, Momento::Cerrar).cuanto, 92);
    }

    #[test]
    fn menos_movimiento_solo_un_fundido_corto() {
        let mut e = Efectos::default();
        e.menos_movimiento = true;
        assert_eq!(e.de(Objetivo::Mosaico, Momento::Desplazar).tipo, Tipo::Ninguno);
        assert_eq!(e.de(Objetivo::Ventanas, Momento::Mover).tipo, Tipo::Ninguno);
        for (o, m) in [(Objetivo::Ventanas, Momento::Abrir), (Objetivo::Ventanas, Momento::Cerrar), (Objetivo::Escritorios, Momento::Cambiar)] {
            assert_eq!(e.de(o, m).tipo, Tipo::Desvanecer);
            assert_eq!(e.de(o, m).duracion_ms, FUNDIDO_CORTO_MS);
        }
        assert_eq!(e.de(Objetivo::Bordes, Momento::Activa).tipo, Tipo::Fijo);
        assert_eq!(e.de(Objetivo::Bordes, Momento::Siempre).tipo, Tipo::Fijo);
        // Lo puesto no cambia (Ajustes lo enseña).
        assert_eq!(e.puesto(Objetivo::Ventanas, Momento::Abrir).tipo, Tipo::Crecer);
        assert!(Efectos::de_texto("reduce_motion = yes").menos_movimiento);
    }

    #[test]
    fn crecer_desde_el_centro_y_escalar() {
        let r = Rect { x: 100, y: 50, w: 200, h: 100 };
        assert_eq!(rect_crecer(r, 1000), r);
        assert_eq!(rect_crecer(r, 800), Rect { x: 120, y: 60, w: 160, h: 80 });
        assert_eq!(rect_crecer(r, 1050), Rect { x: 95, y: 48, w: 210, h: 105 });
        // 2x2 a 4x4: cada píxel, un cuadrado de 2x2; y vuelta.
        let px: Vec<u8> = [1u32, 2, 3, 4].iter().flat_map(|p| p.to_le_bytes()).collect();
        let g = escalar_vecino(&px, 2, 2, 8, 4, 4).unwrap();
        let v: Vec<u32> = g.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        assert_eq!(v, [1, 1, 2, 2, 1, 1, 2, 2, 3, 3, 4, 4, 3, 3, 4, 4]);
        assert_eq!(escalar_vecino(&g, 4, 4, 16, 2, 2).unwrap(), px);
    }

    #[test]
    fn el_giro_cambia_con_el_tiempo() {
        let e = Efectos::default().de(Objetivo::Bordes, Momento::Activa);
        let cs = colores_giro(&e, [0xffff_0000, 0xff00_ff00, 0xff00_00ff]);
        assert_eq!(cs.len(), 3);
        let r = Rect { x: 10, y: 10, w: 100, h: 60 };
        let a = pixeles_giro(&e, &cs, r, 0);
        assert_eq!(a.iter().map(|t| t.0).collect::<Vec<_>>(), tiras_giro(r).to_vec());
        assert_eq!(a[0].0, Rect { x: 7, y: 7, w: 106, h: 3 });
        // Al cuarto de vuelta, otro; dentro del mismo paso, igual.
        assert_ne!(a, pixeles_giro(&e, &cs, r, 1000));
        assert_eq!(pixeles_giro(&e, &cs, r, PASO_GIRO_MS - 1), a);
        // Los colores propios mandan; el de fuera, más tenue que el de dentro.
        let propio = Efecto { colores: [0xff11_1111, 0xff22_2222, 0], ..e };
        assert_eq!(colores_giro(&propio, [0xffff_0000, 0, 0]), [0xff11_1111, 0xff22_2222]);
        let px = &a[0].1;
        let fila = (a[0].0.w * 4) as usize;
        assert!(px[3] < px[fila * 2 + 3]);
    }

    #[test]
    fn el_destello_recorre_el_contorno_y_acaba() {
        let d = Destello { rect: Rect { x: 10, y: 10, w: 100, h: 60 }, desde_ms: 1000, efecto: Efecto { duracion_ms: 600, ..Efecto::de(Tipo::Destello) }, cerrar: false };
        let luz = |ms| d.pixeles(ms).iter().map(|(_, px)| px.chunks(4).filter(|p| p[3] > 0).count()).sum::<usize>();
        assert!(luz(1000) <= 6, "al empezar, solo las dos cabezas");
        assert!(luz(1300) > 50, "a media, se ve");
        assert!(!d.acabado(1599) && d.acabado(1600));
        let t = d.tiras();
        assert_eq!(t[0], Rect { x: 9, y: 9, w: 102, h: 3 });
        assert_eq!(t[3], Rect { x: 9, y: 12, w: 3, h: 56 });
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
}
