//! El fichero de ajustes del fondo: `Desktop/wallpaper` de `ENV:` (en uso) y de `ENVARC:` (guardado), en el formato de
//! siempre (`clave = valor`, `idioma::texto`). Lo escriben la herramienta de fondos y la orden `Wallpaper`; editarlo a mano
//! vale igual. Lo que no se entiende se queda con lo de serie y se avisa; nunca rompe el fondo.
//!
//! ```text
//! fondo = Home:Wallpapers/ondas.png  el de todas las pantallas (un nombre suelto es de Home:Wallpapers)
//! oscuro = SYS:Wallpapers/noche.png  el del modo oscuro (si no hay, el mismo)
//! fondo-DASHOS-2 = otro.png          el de una pantalla (por su nombre de salida)
//! oscuro-DASHOS-2 = otro-noche.png
//! ajuste = llenar                    llenar, encajar, centrar, mosaico o estirar
//! color = 204060                     el de las bandas y lo transparente
//! transicion = circulo               ninguna, fundido, barrido, circulo, disolver, azar y (S57) persiana, rombos,
//!                                    espiral, píxeles, desplazar o cortina
//! duracion = 900                     ms de la transición (de 100 a 5000)
//! pase = 0                           minutos entre fondo y fondo (0, sin pase)
//! carpeta = Home:Wallpapers          de dónde salen los del pase
//! efecto = ninguno                   encima de una imagen: luciernagas, nieve o aurora
//! cpu = 5                            tope de CPU de un fondo animado, % de un núcleo (de 1 a 50), con el compositor
//! interval-order = sequential        S57: el pase en orden o al azar (random)
//! interval-source = folder           S57: de la carpeta, de los favoritos (favorites) o del filtro (filter)
//! interval-filter = group=blue       S57: el filtro del pase (`selector::Filtro::a_texto`)
//! interval-screens = same            S57: el mismo en todas las pantallas, o uno distinto en cada una (each)
//! selector-animation = on            S57: las animaciones del selector (off: sin animar, "menos movimiento")
//! ```
//!
//! En inglés en el fichero: `image`, `dark`, `fit`, `transition`, `duration`, `interval`, `folder`, `effect`, `cpu`.
//! Las claves de S57 solo se escriben si no son las de serie.
//!
//! Un fondo animado es un nombre `animated:aurora` (y los demás de `animado::NOMBRES`).
//!
//! S53, paso 6a: los cajones `Home:Fondos` y `SYS:Fondos` pasan a `Home:Wallpapers` y `SYS:Wallpapers`. Un camino con
//! el cajón de antes, guardado o escrito a mano, se lee con el de ahora (`camino`).

use super::Ajuste;
use crate::idioma::texto::Ajustes;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub const FICHERO: &str = "Desktop/wallpaper";
pub const CABECERA: &str = "The desktop wallpaper (Settings > Appearance > Wallpapers; the command `Wallpaper`). This file rules.\nimage and dark: a picture (Home:Wallpapers/x.png, SYS:Wallpapers/x.png) or an animated wallpaper (animated:aurora), for light and dark mode; image-<screen> and dark-<screen>, the one of a screen.\nfit: fill, fit, center, tile or stretch. transition: none, fade, wipe, circle, dissolve, random, blinds, diamonds, spiral, pixels, slide or curtain.\ninterval: minutes between wallpapers of folder (0, no slideshow). effect: none, fireflies, snow or aurora. cpu: limit of an animated wallpaper (% of a core).";
pub const DE_SERIE: &str = "Home:Wallpapers/ondas.png";
pub const MAX_NOMBRE: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub fondo: String,
    pub oscuro: Option<String>,
    /// Por pantalla: (salida, claro, oscuro).
    pub pantallas: Vec<(String, Option<String>, Option<String>)>,
    pub ajuste: Ajuste,
    pub color: u32,
    pub transicion: String,
    pub duracion: u32,
    pub pase: u32,
    pub carpeta: String,
    pub efecto: Option<String>,
    /// Tope de CPU en milésimas de un núcleo.
    pub cpu: u32,
    /// S57: el pase, en orden o al azar; de dónde salen; su filtro (en texto, ya comprobado); y si cada pantalla lleva
    /// el suyo.
    pub pase_orden: super::selector::OrdenPase,
    pub pase_fuente: super::selector::FuentePase,
    pub pase_filtro: String,
    pub pase_cada_pantalla: bool,
    /// S57: las animaciones del selector (sin ellas, "menos movimiento").
    pub animar: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            fondo: DE_SERIE.to_string(),
            oscuro: None,
            pantallas: Vec::new(),
            ajuste: Ajuste::Llenar,
            color: 0xff20_4060,
            transicion: "circle".to_string(),
            duracion: 900,
            pase: 0,
            carpeta: CAJON_HOME.to_string(),
            efecto: None,
            cpu: super::ritmo::TOPE_DE_SERIE,
            pase_orden: Default::default(),
            pase_fuente: Default::default(),
            pase_filtro: String::new(),
            pase_cada_pantalla: false,
            animar: true,
        }
    }
}

/// Un nombre de fondo que vale: un camino de imagen (`Vol:Cajón/x`, o un nombre suelto) o `animado:<nombre>`. Sin
/// subir (`..`), sin letras de control y no muy largo.
pub fn nombre_vale(n: &str) -> bool {
    if n.is_empty() || n.len() > MAX_NOMBRE || n.chars().any(char::is_control) || n.starts_with('/') {
        return false;
    }
    if let Some(a) = n.strip_prefix("animated:") {
        return super::animado::NOMBRES.contains(&a);
    }
    let (vol, resto) = n.split_once(':').unwrap_or(("", n));
    !resto.is_empty() && !vol.contains('/') && resto.split('/').all(|p| !p.is_empty() && p != "." && p != "..") && !resto.contains(':')
}

/// Los cajones de los fondos, el de la persona y el del sistema.
pub const CAJON_HOME: &str = "Home:Wallpapers";
pub const CAJON_SYS: &str = "SYS:Wallpapers";
/// Los de antes de S53 (paso 6a), con el de ahora de cada uno.
const CAJONES_ANTES: [(&str, &str); 2] = [("Home:Fondos", CAJON_HOME), ("SYS:Fondos", CAJON_SYS)];

/// El camino entero de un nombre (un nombre suelto es de `Home:Wallpapers`). Con un cajón de antes (`Home:Fondos/x.png`,
/// `SYS:Fondos`), el de ahora; el volumen, sin mirar mayúsculas, como en AmigaDOS.
pub fn camino(n: &str) -> String {
    if !n.contains(':') {
        return format!("{}/{}", CAJON_HOME, n);
    }
    for (antes, ahora) in CAJONES_ANTES {
        let (vol, cajon) = antes.split_once(':').unwrap();
        let (v, resto) = n.split_once(':').unwrap();
        if !v.eq_ignore_ascii_case(vol) {
            continue;
        }
        if resto == cajon {
            return ahora.to_string();
        }
        if let Some(x) = resto.strip_prefix(cajon).and_then(|x| x.strip_prefix('/')) {
            return format!("{}/{}", ahora, x);
        }
    }
    n.to_string()
}

fn nombre(x: &Ajustes, clave: &str, avisos: &mut Vec<String>) -> Option<String> {
    let v = x.valor(clave)?.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("none") {
        return None;
    }
    if nombre_vale(v) {
        Some(camino(v))
    } else {
        avisos.push(format!("{}: {:?} no vale como fondo", clave, v));
        None
    }
}

/// La configuración de su texto, y lo que no se entendió (se queda lo de serie en eso).
pub fn de_texto(bytes: &[u8]) -> (Config, Vec<String>) {
    let mut c = Config::default();
    let mut avisos = Vec::new();
    let x = match Ajustes::leer(bytes) {
        Ok(x) => x,
        Err(_) => {
            avisos.push("no es un fichero de ajustes (texto de 64 KB como mucho)".to_string());
            return (c, avisos);
        }
    };
    if let Some(f) = nombre(&x, "image", &mut avisos) {
        c.fondo = f;
    }
    c.oscuro = nombre(&x, "dark", &mut avisos);
    let mut salidas: Vec<String> = Vec::new();
    for (k, _) in x.todos() {
        for pre in ["image-", "dark-"] {
            if let Some(s) = k.strip_prefix(pre).filter(|s| !s.is_empty()) {
                if !salidas.iter().any(|o| o.eq_ignore_ascii_case(s)) && salidas.len() < 16 {
                    salidas.push(s.to_string());
                }
            }
        }
    }
    for s in salidas {
        let claro = nombre(&x, &format!("image-{}", s), &mut avisos);
        let oscuro = nombre(&x, &format!("dark-{}", s), &mut avisos);
        if claro.is_some() || oscuro.is_some() {
            c.pantallas.push((s, claro, oscuro));
        }
    }
    if let Some(v) = x.valor("fit") {
        match Ajuste::de_nombre(v) {
            Some(a) => c.ajuste = a,
            None => avisos.push(format!("fit: {:?} no es ninguno", v)),
        }
    }
    if let Some(v) = x.valor("color") {
        match (v.trim().len() == 6).then(|| u32::from_str_radix(v.trim(), 16).ok()).flatten() {
            Some(col) => c.color = 0xff00_0000 | col,
            None => avisos.push(format!("color: {:?} no es un color (seis cifras hexadecimales)", v)),
        }
    }
    if let Some(v) = x.valor("transition") {
        let v = v.trim().to_ascii_lowercase();
        if super::transicion::Clase::NOMBRES.contains(&v.as_str()) {
            c.transicion = v;
        } else {
            avisos.push(format!("transition: {:?} no es ninguna", v));
        }
    }
    let numero = |clave: &str, min: u32, max: u32, avisos: &mut Vec<String>| -> Option<u32> {
        let v = x.valor(clave)?;
        match v.trim().parse::<u32>() {
            Ok(n) if (min..=max).contains(&n) => Some(n),
            _ => {
                avisos.push(format!("{}: {:?} no vale (de {} a {})", clave, v, min, max));
                None
            }
        }
    };
    if let Some(n) = numero("duration", 100, 5000, &mut avisos) {
        c.duracion = n;
    }
    if let Some(n) = numero("interval", 0, 24 * 60, &mut avisos) {
        c.pase = n;
    }
    if let Some(n) = numero("cpu", 1, 50, &mut avisos) {
        c.cpu = n * 10;
    }
    if let Some(v) = x.valor("folder") {
        let v = v.trim();
        if nombre_vale(v) && !v.starts_with("animated:") {
            c.carpeta = camino(v);
        } else {
            avisos.push(format!("folder: {:?} no vale", v));
        }
    }
    if let Some(v) = x.valor("effect") {
        let v = v.trim().to_ascii_lowercase();
        if v == "none" || v.is_empty() {
            c.efecto = None;
        } else if ["fireflies", "snow", "aurora"].contains(&v.as_str()) {
            c.efecto = Some(v);
        } else {
            avisos.push(format!("effect: {:?} no es ninguno", v));
        }
    }
    // S57: el pase y el selector.
    use super::selector::{Filtro, FuentePase, OrdenPase};
    if let Some(v) = x.valor("interval-order") {
        match OrdenPase::de_nombre(v) {
            Some(o) => c.pase_orden = o,
            None => avisos.push(format!("interval-order: {:?} no es ninguno (sequential o random)", v)),
        }
    }
    if let Some(v) = x.valor("interval-source") {
        match FuentePase::de_nombre(v) {
            Some(f) => c.pase_fuente = f,
            None => avisos.push(format!("interval-source: {:?} no es ninguno (folder, favorites o filter)", v)),
        }
    }
    if let Some(v) = x.valor("interval-filter") {
        let (f, malos) = Filtro::de_texto(v);
        if malos > 0 {
            avisos.push(format!("interval-filter: {} partes no se entienden", malos));
        }
        c.pase_filtro = f.a_texto();
    }
    if let Some(v) = x.valor("interval-screens") {
        match v.trim().to_ascii_lowercase().as_str() {
            "same" => c.pase_cada_pantalla = false,
            "each" => c.pase_cada_pantalla = true,
            _ => avisos.push(format!("interval-screens: {:?} no es ninguno (same o each)", v)),
        }
    }
    if let Some(v) = x.valor("selector-animation") {
        match v.trim().to_ascii_lowercase().as_str() {
            "on" => c.animar = true,
            "off" => c.animar = false,
            _ => avisos.push(format!("selector-animation: {:?} no es on ni off", v)),
        }
    }
    (c, avisos)
}

impl Config {
    /// El fondo de la pantalla `salida` en el modo `oscuro`.
    pub fn elegir(&self, salida: &str, oscuro: bool) -> &str {
        let propia = self.pantallas.iter().find(|p| p.0.eq_ignore_ascii_case(salida));
        let (claro_p, oscuro_p) = propia.map_or((None, None), |p| (p.1.as_deref(), p.2.as_deref()));
        if oscuro {
            oscuro_p.or(claro_p).or(self.oscuro.as_deref()).unwrap_or(&self.fondo)
        } else {
            claro_p.unwrap_or(&self.fondo)
        }
    }

    /// Pone el fondo de `salida` (o de todas, con `None`) para `oscuro` (o para claro).
    pub fn poner(&mut self, salida: Option<&str>, oscuro: bool, fondo: &str) {
        let f = camino(fondo);
        match salida {
            None if oscuro => self.oscuro = Some(f),
            None => self.fondo = f,
            Some(s) => {
                let i = match self.pantallas.iter().position(|p| p.0.eq_ignore_ascii_case(s)) {
                    Some(i) => i,
                    None => {
                        self.pantallas.push((s.to_string(), None, None));
                        self.pantallas.len() - 1
                    }
                };
                if oscuro { self.pantallas[i].2 = Some(f) } else { self.pantallas[i].1 = Some(f) }
            }
        }
    }

    /// Pone el fondo de `salida` (o de todas) para los dos modos: el claro, y el oscuro deja de ser otro.
    pub fn poner_los_dos(&mut self, salida: Option<&str>, fondo: &str) {
        self.poner(salida, false, fondo);
        match salida {
            None => self.oscuro = None,
            Some(s) => {
                if let Some(p) = self.pantallas.iter_mut().find(|p| p.0.eq_ignore_ascii_case(s)) {
                    p.2 = None;
                }
            }
        }
    }

    /// El texto, sobre el que había (`antes`: sus comentarios y lo que no es del fondo se quedan).
    pub fn a_texto(&self, antes: Option<&[u8]>) -> Vec<u8> {
        let mut x = antes.and_then(|b| Ajustes::leer(b).ok()).unwrap_or_else(|| {
            let mut x = Ajustes::nuevo();
            x.comentar(CABECERA);
            x
        });
        let _ = x.poner("image", &self.fondo);
        match &self.oscuro {
            Some(o) => {
                let _ = x.poner("dark", o);
            }
            None => {
                x.quitar("dark");
            }
        }
        for (s, claro, oscuro) in &self.pantallas {
            for (pre, v) in [("image-", claro), ("dark-", oscuro)] {
                let clave = format!("{}{}", pre, s);
                match v {
                    Some(v) => {
                        let _ = x.poner(&clave, v);
                    }
                    None => {
                        x.quitar(&clave);
                    }
                }
            }
        }
        let _ = x.poner("fit", self.ajuste.nombre());
        let _ = x.poner("color", &format!("{:06x}", self.color & 0xff_ffff));
        let _ = x.poner("transition", &self.transicion);
        let _ = x.poner("duration", &self.duracion.to_string());
        let _ = x.poner("interval", &self.pase.to_string());
        let _ = x.poner("folder", &self.carpeta);
        let _ = x.poner("effect", self.efecto.as_deref().unwrap_or("none"));
        let _ = x.poner("cpu", &(self.cpu / 10).max(1).to_string());
        // S57: solo si no son las de serie (y si lo son, fuera: el fichero no crece con lo que no cambia nada).
        let serie = Config::default();
        let opcionales: [(&str, bool, String); 5] = [
            ("interval-order", self.pase_orden != serie.pase_orden, self.pase_orden.nombre().to_string()),
            ("interval-source", self.pase_fuente != serie.pase_fuente, self.pase_fuente.nombre().to_string()),
            ("interval-filter", !self.pase_filtro.is_empty(), self.pase_filtro.clone()),
            ("interval-screens", self.pase_cada_pantalla, "each".to_string()),
            ("selector-animation", !self.animar, "off".to_string()),
        ];
        for (clave, poner, valor) in opcionales {
            if poner {
                let _ = x.poner(clave, &valor);
            } else {
                x.quitar(clave);
            }
        }
        x.texto().into_bytes()
    }
}
