//! S57 (`docs/diseño/S57-selector-de-fondos.md`): lo del selector de fondos que no depende de DashOS, para el programa
//! `wallpapers`, para `fondo` (el pase desde los favoritos o desde un filtro) y para sus pruebas de PC. La idea, de
//! skwd-wall (github.com/liixini/skwd-wall, MIT): solo cómo se ve y cómo se maneja; el código es nuevo.
//!
//! - **Grupos de color**: el color semilla de cada fondo (`semilla.rs`) cae en uno de 13 grupos: 12 matices (rojo,
//!   naranja, amarillo... de 30 en 30 grados) y los grises (poco color, o casi negro).
//! - **El índice** (`Home:Apps/wallpapers/index`): una línea de texto por fondo, con su camino, tamaño, fecha, medida,
//!   color y marcas (favorito, color sabido). `al_dia` lo junta con lo que hay en las carpetas: lo que cambió de tamaño
//!   o de fecha se vuelve a mirar, lo que ya no está se va, y los favoritos se quedan.
//! - **Las miniaturas** (`Home:Apps/wallpapers/thumbnails/`): una por fondo, de `MINI_ANCHO` × `MINI_ALTO`, con un nombre
//!   que sale del camino, el tamaño y la fecha: si el fichero cambia, el nombre cambia y se rehace sola.
//! - **El filtro**: grupo de color, favoritos, carpeta, tipo (imagen o animado), los que llenan la pantalla sin estirar,
//!   fecha y lo buscado por nombre; y el orden (nombre, color o recientes). En texto para el pase (`interval-filter`).
//! - **Las vistas**: franjas inclinadas en carrusel (la elegida, ancha), cuadrícula y panal de hexágonos. Cada una da
//!   las formas que se ven, con su silueta: por cada fila, el tramo que cae dentro (para pintar y para el ratón).
//! - **El pase**: el siguiente de una lista, en orden o al azar (sin repetir el de ahora).
//!
//! Todo con enteros: los programas de DashOS no tienen FPU. Los caminos son los de DashOS (`Home:Wallpapers/x.png`,
//! `animated:aurora`).

use super::Azar;
use crate::imagen::Imagen;
use crate::lienzo::Rect;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

// --- Grupos de color ----------------------------------------------------------------------------------------------------

/// 12 matices y los grises.
pub const GRUPOS: usize = 13;
pub const GRISES: u8 = 12;
/// El nombre de cada grupo (en el texto del filtro).
pub const NOMBRES_GRUPOS: [&str; GRUPOS] = ["red", "orange", "yellow", "lime", "green", "spring", "cyan", "azure", "blue", "violet", "magenta", "rose", "grey"];
/// El color del punto de cada grupo en la fila de puntos.
pub const COLORES_GRUPOS: [u32; GRUPOS] = [
    0xffe5_3935, 0xfffb_8c00, 0xfffd_d835, 0xff9c_cc35, 0xff43_a047, 0xff26_a67a, 0xff00_acc1, 0xff1e_88e5, 0xff39_49ab, 0xff7e_57c2, 0xffd8_1b60, 0xffec_407a, 0xff9e_9e9e,
];

/// El matiz de un color (de 0 a 359 grados), o `None` si tiene poco color (gris, casi negro o casi blanco).
pub fn matiz(color: u32) -> Option<u32> {
    let (r, g, b) = (((color >> 16) & 0xff) as i32, ((color >> 8) & 0xff) as i32, (color & 0xff) as i32);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let c = max - min;
    // Casi negro, o con poco color (la saturación de HSV por debajo del 18 %).
    if max < 32 || c < 20 || c * 100 < max * 18 {
        return None;
    }
    let h = if max == r {
        (g - b) * 60 / c
    } else if max == g {
        (b - r) * 60 / c + 120
    } else {
        (r - g) * 60 / c + 240
    };
    Some(h.rem_euclid(360) as u32)
}

/// El grupo de un color: el matiz de 30 en 30 grados con el rojo centrado en 0, o `GRISES`. Sin color (0), gris.
pub fn grupo(color: u32) -> u8 {
    match matiz(color) {
        Some(h) => (((h + 15) / 30) % 12) as u8,
        None => GRISES,
    }
}

/// El grupo de su nombre (`NOMBRES_GRUPOS`).
pub fn grupo_de_nombre(n: &str) -> Option<u8> {
    NOMBRES_GRUPOS.iter().position(|g| g.eq_ignore_ascii_case(n.trim())).map(|k| k as u8)
}

// --- El índice ----------------------------------------------------------------------------------------------------------

/// Lo más que lleva el índice (y lo más que se lista de una carpeta).
pub const MAX_FICHAS: usize = 4000;
/// La cabecera del fichero.
pub const CABECERA: &str = "# DashOS: the wallpapers the selector knows (S57). One line per wallpaper, tab-separated: path, size, date (s since 1970), width x height, seed color (RRGGBB), flags (f favourite, c color known).";

/// Lo que se sabe de un fondo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ficha {
    /// `Home:Wallpapers/x.png`, `SYS:Wallpapers/y.png` o `animated:aurora`.
    pub camino: String,
    pub tam: u64,
    /// Segundos desde 1970 (la fecha de modificación que da el servicio de archivos).
    pub fecha: u64,
    /// Lo que mide la imagen (0 × 0 en un animado, o si aún no se sabe).
    pub ancho: u32,
    pub alto: u32,
    /// El color semilla (ARGB; 0 si no tiene ninguno que valga).
    pub semilla: u32,
    /// Si el color y la medida ya se saben (al hacer su miniatura).
    pub sabida: bool,
    pub favorito: bool,
}

impl Ficha {
    pub fn nueva(camino: &str, tam: u64, fecha: u64) -> Ficha {
        Ficha { camino: camino.to_string(), tam, fecha, ancho: 0, alto: 0, semilla: 0, sabida: false, favorito: false }
    }

    pub fn animado(&self) -> bool {
        self.camino.starts_with("animated:")
    }

    /// El nombre que se ve: lo de tras la última barra (o tras `animated:`).
    pub fn nombre(&self) -> &str {
        let c = self.camino.strip_prefix("animated:").unwrap_or(&self.camino);
        let c = c.rsplit('/').next().unwrap_or(c);
        c.rsplit_once(':').map_or(c, |x| x.1)
    }

    /// El nombre sin la extensión (para buscar y para ordenar).
    pub fn raiz(&self) -> &str {
        let n = self.nombre();
        match n.rfind('.') {
            Some(k) if k > 0 => &n[..k],
            _ => n,
        }
    }

    /// La carpeta (`Home:Wallpapers`), o `animated` en los animados.
    pub fn carpeta(&self) -> &str {
        if self.animado() {
            return "animated";
        }
        match self.camino.rfind('/') {
            Some(k) => &self.camino[..k],
            None => self.camino.split_once(':').map_or("", |x| x.0),
        }
    }

    /// El grupo de su color (gris mientras no se sabe).
    pub fn grupo(&self) -> u8 {
        if self.sabida { grupo(self.semilla) } else { GRISES }
    }

    fn linea(&self) -> String {
        let mut marcas = String::new();
        if self.favorito {
            marcas.push('f');
        }
        if self.sabida {
            marcas.push('c');
        }
        if marcas.is_empty() {
            marcas.push('-');
        }
        format!("{}\t{}\t{}\t{}x{}\t{:06x}\t{}", self.camino, self.tam, self.fecha, self.ancho, self.alto, self.semilla & 0xff_ffff, marcas)
    }

    fn de_linea(l: &str) -> Option<Ficha> {
        let mut p = l.split('\t');
        let camino = p.next()?;
        if !camino_vale(camino) {
            return None;
        }
        let tam = p.next()?.trim().parse().ok()?;
        let fecha = p.next()?.trim().parse().ok()?;
        let (w, h) = p.next()?.trim().split_once('x')?;
        let (ancho, alto) = (w.parse().ok()?, h.parse().ok()?);
        let s = p.next()?.trim();
        if s.len() != 6 {
            return None;
        }
        let color = u32::from_str_radix(s, 16).ok()?;
        let marcas = p.next().unwrap_or("-").trim();
        let sabida = marcas.contains('c');
        let semilla = if sabida && color != 0 { 0xff00_0000 | color } else { 0 };
        Some(Ficha { camino: camino.to_string(), tam, fecha, ancho, alto, semilla, sabida, favorito: marcas.contains('f') })
    }
}

/// Un camino que puede ir en el índice: no vacío, sin letras de control (ni tabuladores) y no muy largo.
pub fn camino_vale(c: &str) -> bool {
    !c.is_empty() && c.len() <= super::ajustes::MAX_NOMBRE && !c.chars().any(char::is_control) && super::ajustes::nombre_vale(c)
}

/// Las fichas del texto del índice: las líneas que no se entienden se saltan; un camino repetido, la primera vez.
pub fn leer_indice(texto: &[u8]) -> Vec<Ficha> {
    let t = core::str::from_utf8(texto).unwrap_or("");
    let mut v: Vec<Ficha> = Vec::new();
    for l in t.lines() {
        if l.starts_with('#') || l.trim().is_empty() {
            continue;
        }
        if let Some(f) = Ficha::de_linea(l)
            && !v.iter().any(|o| o.camino.eq_ignore_ascii_case(&f.camino))
        {
            v.push(f);
            if v.len() >= MAX_FICHAS {
                break;
            }
        }
    }
    v
}

/// El texto del índice.
pub fn escribir_indice(fichas: &[Ficha]) -> Vec<u8> {
    let mut t = String::from(CABECERA);
    t.push('\n');
    for f in fichas.iter().take(MAX_FICHAS) {
        t.push_str(&f.linea());
        t.push('\n');
    }
    t.into_bytes()
}

/// El índice puesto al día con lo que hay (camino, tamaño y fecha de cada fondo, en el orden en que se quieran): lo que
/// no cambió se queda como estaba; lo que cambió de tamaño o de fecha se vuelve a mirar (color y medida), sin perder
/// el favorito; lo nuevo entra; lo que ya no está se va. Devuelve también cuántos hay que mirar.
pub fn al_dia(indice: &[Ficha], hay: &[(String, u64, u64)]) -> (Vec<Ficha>, usize) {
    let mut v: Vec<Ficha> = Vec::with_capacity(hay.len());
    let mut por_mirar = 0;
    for (camino, tam, fecha) in hay.iter().take(MAX_FICHAS) {
        if !camino_vale(camino) || v.iter().any(|o| o.camino.eq_ignore_ascii_case(camino)) {
            continue;
        }
        let f = match indice.iter().find(|f| f.camino.eq_ignore_ascii_case(camino)) {
            Some(f) if f.tam == *tam && f.fecha == *fecha => f.clone(),
            Some(f) => Ficha { favorito: f.favorito, ..Ficha::nueva(camino, *tam, *fecha) },
            None => Ficha::nueva(camino, *tam, *fecha),
        };
        if !f.sabida {
            por_mirar += 1;
        }
        v.push(f);
    }
    (v, por_mirar)
}

// --- Las miniaturas -----------------------------------------------------------------------------------------------------

/// La medida de las miniaturas (16:9): lo bastante para la franja ancha sin que se vea borrosa.
pub const MINI_ANCHO: usize = 384;
pub const MINI_ALTO: usize = 216;
const MAGIA: &[u8; 4] = b"DWT1";
const CABECERA_MINI: usize = 20;

/// FNV-1a de 64 bits.
fn huella(b: &[u8], mut h: u64) -> u64 {
    for &x in b {
        h ^= x as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// El nombre del fichero de la miniatura de un fondo: sale del camino (sin mirar mayúsculas, como los nombres del
/// disco), el tamaño, la fecha y la medida de las miniaturas. Si el fichero cambia, cambia el nombre.
pub fn nombre_miniatura(camino: &str, tam: u64, fecha: u64) -> String {
    let mut h = huella(camino.to_ascii_lowercase().as_bytes(), 0xcbf2_9ce4_8422_2325);
    h = huella(format!("|{}|{}|{}x{}", tam, fecha, MINI_ANCHO, MINI_ALTO).as_bytes(), h);
    format!("{:016x}.thumb", h)
}

/// La miniatura de una imagen: cubre `MINI_ANCHO` × `MINI_ALTO` sin deformar (recortando lo que sobra), reducida por
/// cuadros antes si es grande, como el fondo.
pub fn hacer_miniatura(img: &Imagen, fondo: u32) -> Imagen {
    let mut px = alloc::vec![0u32; MINI_ANCHO * MINI_ALTO];
    img.cubrir(MINI_ANCHO, MINI_ALTO, fondo, &mut px);
    Imagen { ancho: MINI_ANCHO, alto: MINI_ALTO, px }
}

/// Lo que se guarda de una miniatura: "DWT1", ancho y alto (u16), semilla, ancho y alto de la imagen (u32), y los
/// píxeles en RGB (3 bytes, sin alfa: es opaca).
pub fn miniatura_a_bytes(img: &Imagen, semilla: u32, medida: (u32, u32)) -> Vec<u8> {
    let mut b = Vec::with_capacity(CABECERA_MINI + img.px.len() * 3);
    b.extend_from_slice(MAGIA);
    b.extend_from_slice(&(img.ancho as u16).to_le_bytes());
    b.extend_from_slice(&(img.alto as u16).to_le_bytes());
    b.extend_from_slice(&semilla.to_le_bytes());
    b.extend_from_slice(&medida.0.to_le_bytes());
    b.extend_from_slice(&medida.1.to_le_bytes());
    for &p in &img.px {
        b.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
    }
    b
}

/// Una miniatura guardada: la imagen, su semilla y la medida del fondo. `None` si no es una (o no es de la medida de
/// ahora, o está cortada).
pub fn miniatura_de_bytes(b: &[u8]) -> Option<(Imagen, u32, (u32, u32))> {
    if b.len() < CABECERA_MINI || &b[0..4] != MAGIA {
        return None;
    }
    let u16_ = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as usize;
    let u32_ = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let (w, h) = (u16_(4), u16_(6));
    if w != MINI_ANCHO || h != MINI_ALTO || b.len() != CABECERA_MINI + w * h * 3 {
        return None;
    }
    let px = b[CABECERA_MINI..].chunks_exact(3).map(|c| 0xff00_0000 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32).collect();
    Some((Imagen { ancho: w, alto: h, px }, u32_(8), (u32_(12), u32_(16))))
}

/// Las miniaturas del cajón (`en_cajon`, sus nombres) que ya no son de ningún fondo del índice: se pueden borrar.
pub fn sobran(fichas: &[Ficha], en_cajon: &[String]) -> Vec<String> {
    let suyas: Vec<String> = fichas.iter().filter(|f| !f.animado()).map(|f| nombre_miniatura(&f.camino, f.tam, f.fecha)).collect();
    en_cajon.iter().filter(|n| n.ends_with(".thumb") && !suyas.iter().any(|s| s.eq_ignore_ascii_case(n))).cloned().collect()
}

// --- El filtro ----------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tipo {
    #[default]
    Todos,
    Imagenes,
    Animados,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Fecha {
    #[default]
    Todas,
    /// De los últimos 7 días.
    Semana,
    Mes,
    Ano,
}

impl Fecha {
    pub const TODAS: [Fecha; 4] = [Fecha::Todas, Fecha::Semana, Fecha::Mes, Fecha::Ano];

    fn segundos(self) -> Option<u64> {
        match self {
            Fecha::Todas => None,
            Fecha::Semana => Some(7 * 86_400),
            Fecha::Mes => Some(31 * 86_400),
            Fecha::Ano => Some(366 * 86_400),
        }
    }

    pub fn nombre(self) -> &'static str {
        match self {
            Fecha::Todas => "any",
            Fecha::Semana => "week",
            Fecha::Mes => "month",
            Fecha::Ano => "year",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Orden {
    #[default]
    Nombre,
    /// Por grupo de color y matiz (los grises al final), como skwd-wall.
    Color,
    /// Lo más nuevo primero.
    Recientes,
}

impl Orden {
    pub const TODOS: [Orden; 3] = [Orden::Nombre, Orden::Color, Orden::Recientes];

    pub fn nombre(self) -> &'static str {
        match self {
            Orden::Nombre => "name",
            Orden::Color => "color",
            Orden::Recientes => "recent",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Filtro {
    pub grupo: Option<u8>,
    pub favoritos: bool,
    /// Solo los de esta carpeta (`Home:Wallpapers`, `SYS:Wallpapers`, `animated`).
    pub carpeta: Option<String>,
    pub tipo: Tipo,
    /// Solo los que llenan una pantalla de esta medida sin estirar (los animados, siempre).
    pub llenan: Option<(u32, u32)>,
    pub fecha: Fecha,
    /// Lo que se busca en el nombre (cada palabra, sin mirar mayúsculas).
    pub busca: String,
    pub orden: Orden,
}

/// Lo más largo que se busca.
pub const MAX_BUSCA: usize = 40;

impl Filtro {
    /// Si no filtra nada (el orden no cuenta).
    pub fn vacio(&self) -> bool {
        Filtro { orden: self.orden, ..Filtro::default() } == *self
    }

    /// Si el fondo pasa el filtro (`ahora`, en segundos desde 1970).
    pub fn pasa(&self, f: &Ficha, ahora: u64) -> bool {
        if let Some(g) = self.grupo
            && (!f.sabida || f.grupo() != g)
        {
            return false;
        }
        if self.favoritos && !f.favorito {
            return false;
        }
        if let Some(c) = &self.carpeta
            && !f.carpeta().eq_ignore_ascii_case(c)
        {
            return false;
        }
        match self.tipo {
            Tipo::Imagenes if f.animado() => return false,
            Tipo::Animados if !f.animado() => return false,
            _ => {}
        }
        if let Some((w, h)) = self.llenan
            && !f.animado()
            && (!f.sabida || f.ancho < w || f.alto < h)
        {
            return false;
        }
        if let Some(s) = self.fecha.segundos()
            && !f.animado()
            && f.fecha.saturating_add(s) < ahora
        {
            return false;
        }
        let nombre = f.raiz().to_lowercase();
        self.busca.to_lowercase().split_whitespace().all(|p| nombre.contains(p))
    }

    /// Las posiciones de las fichas que pasan, en su orden.
    pub fn aplicar(&self, fichas: &[Ficha], ahora: u64) -> Vec<usize> {
        let mut v: Vec<usize> = (0..fichas.len()).filter(|&i| self.pasa(&fichas[i], ahora)).collect();
        let nombre = |i: usize| fichas[i].raiz().to_lowercase();
        match self.orden {
            Orden::Nombre => v.sort_by_cached_key(|&i| (nombre(i), i)),
            Orden::Color => v.sort_by_cached_key(|&i| {
                let f = &fichas[i];
                let g = f.grupo();
                // Los grises, de oscuro a claro; los demás, por su matiz.
                let fino = if g == GRISES { 400 + luz(f.semilla) } else { matiz(f.semilla).unwrap_or(0) };
                (g, fino, nombre(i), i)
            }),
            Orden::Recientes => v.sort_by_cached_key(|&i| (u64::MAX - fichas[i].fecha, nombre(i), i)),
        }
        v
    }

    /// En texto, para `interval-filter` de `Desktop/wallpaper`: `group=blue;favorites;folder=Home:Wallpapers;type=images;
    /// fills=1920x1080;date=month;search=mar;order=color`. Lo que está como de serie no se escribe.
    pub fn a_texto(&self) -> String {
        let mut p: Vec<String> = Vec::new();
        if let Some(g) = self.grupo.filter(|&g| (g as usize) < GRUPOS) {
            p.push(format!("group={}", NOMBRES_GRUPOS[g as usize]));
        }
        if self.favoritos {
            p.push("favorites".to_string());
        }
        if let Some(c) = &self.carpeta {
            p.push(format!("folder={}", c));
        }
        match self.tipo {
            Tipo::Imagenes => p.push("type=images".to_string()),
            Tipo::Animados => p.push("type=animated".to_string()),
            Tipo::Todos => {}
        }
        if let Some((w, h)) = self.llenan {
            p.push(format!("fills={}x{}", w, h));
        }
        if self.fecha != Fecha::Todas {
            p.push(format!("date={}", self.fecha.nombre()));
        }
        if !self.busca.is_empty() {
            p.push(format!("search={}", self.busca.replace([';', '='], " ")));
        }
        if self.orden != Orden::Nombre {
            p.push(format!("order={}", self.orden.nombre()));
        }
        p.join(";")
    }

    /// Del texto de `a_texto`; lo que no se entiende se salta (y se cuenta).
    pub fn de_texto(t: &str) -> (Filtro, usize) {
        let mut f = Filtro::default();
        let mut malos = 0;
        for parte in t.split(';').map(str::trim).filter(|p| !p.is_empty()) {
            let (k, v) = parte.split_once('=').map_or((parte, ""), |(k, v)| (k.trim(), v.trim()));
            let bien = match k.to_ascii_lowercase().as_str() {
                "group" => grupo_de_nombre(v).map(|g| f.grupo = Some(g)).is_some(),
                "favorites" => {
                    f.favoritos = true;
                    true
                }
                "folder" if camino_vale(v) || v == "animated" => {
                    f.carpeta = Some(v.to_string());
                    true
                }
                "type" => match v {
                    "images" => {
                        f.tipo = Tipo::Imagenes;
                        true
                    }
                    "animated" => {
                        f.tipo = Tipo::Animados;
                        true
                    }
                    _ => false,
                },
                "fills" => v.split_once('x').and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))).filter(|&(w, h)| w > 0 && h > 0 && w <= 16384 && h <= 16384).map(|m| f.llenan = Some(m)).is_some(),
                "date" => Fecha::TODAS.iter().find(|d| d.nombre() == v).map(|&d| f.fecha = d).is_some(),
                "search" => {
                    f.busca = v.chars().filter(|c| !c.is_control()).take(MAX_BUSCA).collect();
                    true
                }
                "order" => Orden::TODOS.iter().find(|o| o.nombre() == v).map(|&o| f.orden = o).is_some(),
                _ => false,
            };
            if !bien {
                malos += 1;
            }
        }
        (f, malos)
    }
}

/// La luz de un color (de 0 a 255), para ordenar los grises.
fn luz(c: u32) -> u32 {
    (((c >> 16) & 0xff) * 3 + ((c >> 8) & 0xff) * 6 + (c & 0xff)) / 10
}

// --- Las vistas ---------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Vista {
    /// Franjas inclinadas en carrusel; la elegida, ancha.
    #[default]
    Franjas,
    Cuadricula,
    Panal,
}

impl Vista {
    pub const TODAS: [Vista; 3] = [Vista::Franjas, Vista::Cuadricula, Vista::Panal];

    pub fn siguiente(self) -> Vista {
        match self {
            Vista::Franjas => Vista::Cuadricula,
            Vista::Cuadricula => Vista::Panal,
            Vista::Panal => Vista::Franjas,
        }
    }

    pub fn nombre(self) -> &'static str {
        match self {
            Vista::Franjas => "strips",
            Vista::Cuadricula => "grid",
            Vista::Panal => "honeycomb",
        }
    }

    pub fn de_nombre(n: &str) -> Option<Vista> {
        Vista::TODAS.into_iter().find(|v| v.nombre().eq_ignore_ascii_case(n.trim()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Silueta {
    Rect,
    /// Un paralelogramo: la fila de arriba corrida tantos píxeles a la derecha de la de abajo (el ancho de cada fila es
    /// el de la caja menos eso).
    Paralelogramo(i32),
    /// Un hexágono con la punta arriba, que llena la caja.
    Hexagono,
}

/// Una miniatura en pantalla: su posición en la lista filtrada, su caja y su silueta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Forma {
    pub i: usize,
    pub caja: Rect,
    pub silueta: Silueta,
}

impl Forma {
    /// El tramo `[x0, x1)` de la fila `y` que cae dentro de la forma, si alguno.
    pub fn tramo(&self, y: i32) -> Option<(i32, i32)> {
        let c = self.caja;
        if c.vacio() || y < c.y || y >= c.y + c.h {
            return None;
        }
        let r = y - c.y;
        let (x0, x1) = match self.silueta {
            Silueta::Rect => (c.x, c.x + c.w),
            Silueta::Paralelogramo(s) => {
                let s = s.clamp(-(c.w - 1), c.w - 1);
                let d = if c.h > 1 { (s.abs() as i64 * (c.h - 1 - r) as i64 / (c.h - 1) as i64) as i32 } else { 0 };
                let izq = if s >= 0 { c.x + d } else { c.x + s.abs() - d };
                (izq, izq + c.w - s.abs())
            }
            Silueta::Hexagono => {
                let cuarto = (c.h / 4).max(1);
                let medio = c.w / 2;
                let mitad = if r < cuarto {
                    medio * (r + 1) / cuarto
                } else if r >= c.h - cuarto {
                    medio * (c.h - r) / cuarto
                } else {
                    medio
                };
                (c.x + medio - mitad, c.x + c.w - medio + mitad)
            }
        };
        (x1 > x0).then_some((x0, x1))
    }

    pub fn contiene(&self, x: i32, y: i32) -> bool {
        self.tramo(y).is_some_and(|(a, b)| x >= a && x < b)
    }

    pub fn centro(&self) -> (i32, i32) {
        (self.caja.x + self.caja.w / 2, self.caja.y + self.caja.h / 2)
    }
}

/// Lo que da una vista: las formas que se ven, cuántas columnas tiene (para las flechas de arriba y abajo) y lo que
/// mide todo a lo alto (para desplazar; en las franjas, el alto del área).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Disposicion {
    pub formas: Vec<Forma>,
    pub columnas: usize,
    pub alto_total: i32,
}

impl Disposicion {
    /// La forma bajo (x, y), si alguna (la de encima si se pisan).
    pub fn en(&self, x: i32, y: i32) -> Option<usize> {
        self.formas.iter().rev().find(|f| f.contiene(x, y)).map(|f| f.i)
    }

    pub fn forma(&self, i: usize) -> Option<&Forma> {
        self.formas.iter().find(|f| f.i == i)
    }
}

/// El hueco entre miniaturas.
pub const HUECO: i32 = 12;
/// La escala de la posición del carrusel: 256 es una franja.
pub const PASO: i32 = 256;

/// El ancho de la miniatura de la cuadrícula y del panal para una pantalla de `ancho` (más en una grande).
pub fn ancho_mini(ancho_pantalla: i32) -> i32 {
    (ancho_pantalla / 8).clamp(120, 320)
}

/// Las formas de una vista de `n` fondos en `area`. `elegida` es la de las franjas (la ancha), y `pos` dónde está el
/// carrusel ahora (en 1/`PASO` de franja: va hacia `elegida * PASO` con la animación). `desplaza`, cuánto se ha bajado
/// en la cuadrícula y el panal. `pantalla`, el ancho de la pantalla (la medida de las miniaturas).
pub fn disponer(vista: Vista, n: usize, area: Rect, pos: i32, desplaza: i32, pantalla: i32) -> Disposicion {
    if n == 0 || area.vacio() {
        return Disposicion { formas: Vec::new(), columnas: 1, alto_total: 0 };
    }
    match vista {
        Vista::Franjas => franjas(n, area, pos),
        Vista::Cuadricula => cuadricula(n, area, desplaza, ancho_mini(pantalla)),
        Vista::Panal => panal(n, area, desplaza, ancho_mini(pantalla)),
    }
}

/// Lo que mide una franja: (ancho de la elegida, de las demás, inclinación), para un área de `alto`.
pub fn medidas_franjas(area: Rect) -> (i32, i32, i32) {
    let h = area.h.max(1);
    // La elegida, con la proporción de una pantalla (algo menos, para que quepan vecinas); las demás, estrechas.
    let ancha = (h * 16 / 9 * 7 / 10).min(area.w * 6 / 10).max(8);
    let estrecha = (ancha / 5).max(4);
    let inclina = h / 6;
    (ancha, estrecha, inclina)
}

fn franjas(n: usize, area: Rect, pos: i32) -> Disposicion {
    let (ancha, estrecha, s) = medidas_franjas(area);
    let cx = area.x + area.w / 2;
    let mut formas = Vec::new();
    let pos = pos.clamp(0, (n as i32 - 1) * PASO);
    // Lo que se aparta del centro la franja que está a `d` (en 1/PASO) de la posición: las estrechas, a su paso; y lo
    // que ocupa la ancha, repartido a cada lado según lo cerca que esté.
    let centro_de = |d: i32| -> i32 {
        let paso = estrecha + HUECO;
        let lejos = d.abs().min(PASO);
        let extra = (ancha - estrecha) / 2 * lejos / PASO;
        cx + d * paso / PASO + d.signum() * extra
    };
    let ancho_de = |d: i32| -> i32 { estrecha + (ancha - estrecha) * (PASO - d.abs().min(PASO)) / PASO };
    // Las que caben a cada lado, contando con que junto a un extremo todo se corre hasta media pantalla (y una más).
    let caben = area.w / (estrecha + HUECO) + 2;
    let k0 = pos / PASO;
    let desde = (k0 - caben).max(0);
    let hasta = (k0 + caben + 1).min(n as i32 - 1);
    for k in desde..=hasta {
        let d = k * PASO - pos;
        let w = ancho_de(d);
        let c = centro_de(d);
        let caja = Rect::new(c - w / 2 - s / 2, area.y, w + s, area.h);
        formas.push(Forma { i: k as usize, caja, silueta: Silueta::Paralelogramo(s) });
    }
    // Junto a los extremos de la lista, sin hueco: si la primera está entera y deja sitio a su izquierda, todo se corre a
    // la izquierda hasta el borde (y lo mismo con la última a la derecha), salvo que todas quepan: entonces, centradas.
    if let (Some(izq), Some(der)) = (formas.iter().map(|f| f.caja.x).min(), formas.iter().map(|f| f.caja.x + f.caja.w).max()) {
        let con_primera = formas.iter().any(|f| f.i == 0);
        let con_ultima = formas.iter().any(|f| f.i + 1 == n);
        let ocupa = der - izq;
        let corre = if con_primera && con_ultima && ocupa <= area.w {
            area.x + (area.w - ocupa) / 2 - izq
        } else if con_primera && izq > area.x {
            area.x - izq
        } else if con_ultima && der < area.x + area.w {
            area.x + area.w - der
        } else {
            0
        };
        for f in formas.iter_mut() {
            f.caja.x += corre;
        }
    }
    formas.retain(|f| f.caja.x + f.caja.w >= area.x && f.caja.x <= area.x + area.w);
    // La ancha, la última (encima, si se pisan).
    formas.sort_by_key(|f| -(f.i as i32 * PASO - pos).abs());
    Disposicion { formas, columnas: 1, alto_total: area.h }
}

fn cuadricula(n: usize, area: Rect, desplaza: i32, mini: i32) -> Disposicion {
    let cols = ((area.w + HUECO) / (mini + HUECO)).max(1);
    let cw = (area.w - (cols - 1) * HUECO) / cols;
    let ch = cw * 9 / 16;
    let filas = (n as i32 + cols - 1) / cols;
    let alto_total = filas * (ch + HUECO) - HUECO;
    let mut formas = Vec::new();
    let fila0 = (desplaza / (ch + HUECO)).max(0);
    for f in fila0..filas {
        let y = area.y + f * (ch + HUECO) - desplaza;
        if y > area.y + area.h {
            break;
        }
        for c in 0..cols {
            let i = (f * cols + c) as usize;
            if i >= n {
                break;
            }
            formas.push(Forma { i, caja: Rect::new(area.x + c * (cw + HUECO), y, cw, ch), silueta: Silueta::Rect });
        }
    }
    Disposicion { formas, columnas: cols as usize, alto_total }
}

/// El panal: hexágonos con la punta arriba, en filas que se encajan (las impares, corridas medio hexágono).
fn panal(n: usize, area: Rect, desplaza: i32, mini: i32) -> Disposicion {
    let hw = mini.max(16);
    // Alto de un hexágono regular: ancho × 2 / √3 (≈ 1155 / 1000).
    let hh = hw * 1155 / 1000;
    let paso_x = hw + HUECO / 2;
    let paso_y = hh * 3 / 4 + HUECO / 2;
    let cols = ((area.w - paso_x / 2) / paso_x).max(1);
    let filas = (n as i32 + cols - 1) / cols;
    let alto_total = (filas - 1).max(0) * paso_y + hh;
    // Centrado a lo ancho.
    let usado = cols * paso_x + paso_x / 2 - HUECO / 2;
    let x0 = area.x + (area.w - usado).max(0) / 2;
    let mut formas = Vec::new();
    for f in 0..filas {
        let y = area.y + f * paso_y - desplaza;
        if y + hh < area.y {
            continue;
        }
        if y > area.y + area.h {
            break;
        }
        let corre = if f % 2 == 1 { paso_x / 2 } else { 0 };
        for c in 0..cols {
            let i = (f * cols + c) as usize;
            if i >= n {
                break;
            }
            formas.push(Forma { i, caja: Rect::new(x0 + corre + c * paso_x, y, hw, hh), silueta: Silueta::Hexagono });
        }
    }
    Disposicion { formas, columnas: cols as usize, alto_total }
}

/// Hacia dónde se mueve la elegida con las flechas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hacia {
    Izquierda,
    Derecha,
    Arriba,
    Abajo,
    Inicio,
    Fin,
}

/// La elegida tras una flecha, de `n` con `columnas` por fila. En las franjas, arriba y abajo van como izquierda y
/// derecha.
pub fn vecino(vista: Vista, n: usize, columnas: usize, actual: usize, h: Hacia) -> usize {
    if n == 0 {
        return 0;
    }
    let (a, n_, c) = (actual.min(n - 1) as i64, n as i64, columnas.max(1) as i64);
    let c = if vista == Vista::Franjas { 1 } else { c };
    let r = match h {
        Hacia::Izquierda => a - 1,
        Hacia::Derecha => a + 1,
        Hacia::Arriba => a - c,
        Hacia::Abajo => a + c,
        Hacia::Inicio => 0,
        Hacia::Fin => n_ - 1,
    };
    r.clamp(0, n_ - 1) as usize
}

/// Cuánto hay que desplazar (la cuadrícula y el panal) para que se vea entera la forma de la caja `caja` (ya
/// desplazada `desplaza`) en `area`.
pub fn para_ver(caja: Rect, area: Rect, desplaza: i32, alto_total: i32) -> i32 {
    let arriba = caja.y - area.y + desplaza;
    let d = if arriba < desplaza {
        arriba
    } else if arriba + caja.h > desplaza + area.h {
        arriba + caja.h - area.h
    } else {
        desplaza
    };
    d.clamp(0, (alto_total - area.h).max(0))
}

/// Un paso de la animación hacia `meta` (el carrusel, la entrada y la salida): avanza una parte de lo que falta, y al
/// menos 1, en función de los µs que pasaron (`dt`) y lo que dura (`dur`, el tiempo de recorrer casi todo).
pub fn acercar(actual: i32, meta: i32, dt_us: u64, dur_us: u64) -> i32 {
    if actual == meta || dur_us == 0 {
        return meta;
    }
    let falta = (meta - actual) as i64;
    // Como una exponencial: en `dur` recorre ~95 % (tres "vidas" de dur/3).
    let parte = ((dt_us.min(dur_us) as i64) * 3 * 1024 / dur_us as i64).min(1024);
    let paso = falta * parte / 1024;
    let paso = if paso == 0 { falta.signum() } else { paso };
    actual + paso as i32
}

// --- El pase ------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OrdenPase {
    #[default]
    Seguido,
    Azar,
}

impl OrdenPase {
    pub fn nombre(self) -> &'static str {
        match self {
            OrdenPase::Seguido => "sequential",
            OrdenPase::Azar => "random",
        }
    }

    pub fn de_nombre(n: &str) -> Option<OrdenPase> {
        [OrdenPase::Seguido, OrdenPase::Azar].into_iter().find(|o| o.nombre().eq_ignore_ascii_case(n.trim()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FuentePase {
    /// Los de la carpeta del pase (`folder`), como siempre.
    #[default]
    Carpeta,
    Favoritos,
    /// Los que pasan el filtro de `interval-filter`.
    Filtro,
}

impl FuentePase {
    pub fn nombre(self) -> &'static str {
        match self {
            FuentePase::Carpeta => "folder",
            FuentePase::Favoritos => "favorites",
            FuentePase::Filtro => "filter",
        }
    }

    pub fn de_nombre(n: &str) -> Option<FuentePase> {
        [FuentePase::Carpeta, FuentePase::Favoritos, FuentePase::Filtro].into_iter().find(|o| o.nombre().eq_ignore_ascii_case(n.trim()))
    }
}

/// El siguiente del pase en `lista`, tras `actual`: en orden, el de después (y vuelta al primero); al azar, otro
/// cualquiera que no sea el de ahora (si hay más de uno). `None` si la lista está vacía.
pub fn siguiente_pase(lista: &[String], actual: Option<&str>, orden: OrdenPase, azar: &mut Azar) -> Option<usize> {
    if lista.is_empty() {
        return None;
    }
    let ahora = actual.and_then(|a| lista.iter().position(|x| x.eq_ignore_ascii_case(a)));
    Some(match orden {
        OrdenPase::Seguido => ahora.map_or(0, |i| (i + 1) % lista.len()),
        OrdenPase::Azar => match ahora {
            Some(i) if lista.len() > 1 => {
                let k = azar.hasta(lista.len() as u32 - 1) as usize;
                if k >= i { k + 1 } else { k }
            }
            _ => azar.hasta(lista.len() as u32) as usize,
        },
    })
}

/// Los caminos de un pase: de las fichas del índice, los favoritos o los que pasan `filtro`, en su orden. Los animados
/// también cuentan.
pub fn lista_pase(fichas: &[Ficha], fuente: FuentePase, filtro: &Filtro, ahora: u64) -> Vec<String> {
    match fuente {
        FuentePase::Carpeta => Vec::new(),
        FuentePase::Favoritos => {
            let f = Filtro { favoritos: true, ..Filtro::default() };
            f.aplicar(fichas, ahora).into_iter().map(|i| fichas[i].camino.clone()).collect()
        }
        FuentePase::Filtro => filtro.aplicar(fichas, ahora).into_iter().map(|i| fichas[i].camino.clone()).collect(),
    }
}
