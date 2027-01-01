//! S27: los ajustes del dock y de los avisos en pantalla (OSD), en texto (S36, regla 1): `ENV:Desktop/dock` y
//! `ENV:Desktop/osd` (en uso), `ENVARC:` (guardados), en el formato de `kit::idioma::texto` (`clave = valor`).
//!
//! El modelo es el de DankMaterialShell v2.1.2 (`Common/settings/DockConfig.js`: `create`, `normalize`, `pick`;
//! `Common/settings/SettingsSpec.js`: los `osd*`). Copyright (c) 2025 Avenge Media LLC, licencia MIT
//! (`docs/licencias/DankMaterialShell-MIT.txt`). Lo de serie es lo del escritorio del usuario en shiva (su
//! `dockConfigs` y sus `osd*`, decisión del usuario del 2026-11-16: "el mismo aspecto que mi escritorio"); lo que su
//! fichero no dice, lo de serie de DMS.
//!
//! Cada clave lleva al lado la de DMS. Lo que no vale (un número fuera de rango, una palabra que no es ninguna) se
//! recorta o se queda con lo de serie, como `normalize`, y se dice (`Problema`), sin romper el resto. Una clave que no se
//! conoce también se dice, y no cuenta.
//!
//! Sin `alloc` de DashOS ni nada de `dashos`: entra por pares (clave, valor) y sale por pares; quien lee el texto es
//! `kit::idioma::texto`. Se prueba en el PC con `rustc --edition 2024 --test usuario/src/dock_ajustes.rs`.

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// Los ficheros, dentro de `ENV:` y `ENVARC:`.
pub const FICHERO_DOCK: &str = "Desktop/dock";
pub const FICHERO_OSD: &str = "Desktop/osd";
/// Programas fijados, como mucho, y lo que mide cada nombre.
pub const MAX_FIJADOS: usize = 64;
pub const MAX_NOMBRE: usize = 64;
/// Monitores nombrados, como mucho.
pub const MAX_MONITORES: usize = 8;

/// Los bordes (`SettingsData.Position`: 0 arriba, 1 abajo, 2 izquierda, 3 derecha).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Borde {
    Arriba,
    Abajo,
    Izquierda,
    Derecha,
}

impl Borde {
    pub fn vertical(self) -> bool {
        matches!(self, Borde::Izquierda | Borde::Derecha)
    }
    /// Si está al final del eje (abajo o a la derecha): el indicador va por fuera, hacia ese borde.
    pub fn al_final(self) -> bool {
        matches!(self, Borde::Abajo | Borde::Derecha)
    }
    fn nombre(self) -> &'static str {
        match self {
            Borde::Arriba => "top",
            Borde::Abajo => "bottom",
            Borde::Izquierda => "left",
            Borde::Derecha => "right",
        }
    }
    fn de(t: &str) -> Option<Borde> {
        [Borde::Arriba, Borde::Abajo, Borde::Izquierda, Borde::Derecha].into_iter().find(|b| b.nombre().eq_ignore_ascii_case(t))
    }
}

/// `mode`: "compact" (del ancho de lo que lleva) o "taskbar" (de lado a lado).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo {
    Compacto,
    Barra,
}

/// `taskbarAlign`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alinear {
    Inicio,
    Centro,
    Fin,
}

/// `indicatorStyle` ("circle", "line"), y "ninguno" (`hideIndicators` de la barra de DMS).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indicador {
    Circulo,
    Linea,
    Ninguno,
}

/// `borderColor`: un papel del tema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PapelBorde {
    Texto,
    Primario,
    Secundario,
}

/// `appsDockActiveColorMode`: el color del activo, si se colorea.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorActivo {
    Primario,
    Secundario,
    ContenedorPrimario,
    Error,
    Exito,
}

impl ColorActivo {
    pub const TODOS: [ColorActivo; 5] = [ColorActivo::Primario, ColorActivo::Secundario, ColorActivo::ContenedorPrimario, ColorActivo::Error, ColorActivo::Exito];
    pub fn nombre(self) -> &'static str {
        match self {
            ColorActivo::Primario => "primary",
            ColorActivo::Secundario => "secondary",
            ColorActivo::ContenedorPrimario => "primary_container",
            ColorActivo::Error => "error",
            ColorActivo::Exito => "success",
        }
    }
}

/// `middleClickAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClicCentral {
    Cerrar,
    Abrir,
}

/// Rama dock-discos: qué hace el icono de un programa mientras se abre desde el dock (decisión del usuario,
/// 2026-11-18: de serie, el punto de abierto late, como GNOME y Windows 11; el rebote de macOS, solo si se elige).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlAbrir {
    Latido,
    Rebote,
    Nada,
}

impl AlAbrir {
    pub fn nombre(self) -> &'static str {
        match self {
            AlAbrir::Latido => "pulse",
            AlAbrir::Rebote => "bounce",
            AlAbrir::Nada => "none",
        }
    }
}

/// `magnificationProfile`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PerfilAumento {
    Parabolico,
    Coseno,
    Gauss,
}

/// Los ajustes de un dock (`dockConfigs[0]` de DMS). Las medidas, en píxeles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dock {
    /// `enabled`.
    pub activo: bool,
    /// `position`.
    pub posicion: Borde,
    /// `screenPreferences`: vacío es "todos" ("all").
    pub monitores: Vec<String>,
    /// `showOnLastDisplay`: con un solo monitor, sale en él aunque no sea el nombrado.
    pub ultimo_monitor: bool,
    pub modo: Modo,
    pub alinear: Alinear,
    /// `iconSize` (16 a 96), `spacing` (0 a 128), `itemSpacing` (0 a 32), `margin` (0 a 128), `bottomGap` (-128 a 128).
    pub iconos: i32,
    pub relleno: i32,
    pub separacion: i32,
    pub margen: i32,
    pub hueco: i32,
    /// `transparency` (0 a 1 en DMS; aquí, en %: lo que se ve del fondo del dock).
    pub opacidad: u32,
    /// `Theme.windowRadius` del dock (en shiva, el de niri: `niriLayoutRadiusOverride` 3; en DMS sin niri, 16).
    pub radio: i32,
    /// `autoHide` y `smartAutoHide` (esconderse solo si una ventana lo tapa).
    pub autoocultar: bool,
    pub ocultar_con_ventanas: bool,
    /// `groupByApp` y `separatePinnedAndRunningApps`.
    pub agrupar: bool,
    pub separar_fijados: bool,
    pub indicador: Indicador,
    /// `borderEnabled`, `borderColor`, `borderOpacity` (%), `borderThickness`.
    pub borde: bool,
    pub color_borde: PapelBorde,
    pub opacidad_borde: u32,
    pub grosor_borde: i32,
    /// `launcherEnabled`.
    pub lanzador: bool,
    /// `maxVisibleApps`, `maxVisibleRunningApps` (0 a 100; 0, sin límite) y `showOverflowBadge`.
    pub max_fijados: u32,
    pub max_abiertos: u32,
    pub insignia_desbordado: bool,
    /// `magnification`, `magnificationScale` (105 a 160 %), `magnificationProfile`.
    pub aumento: bool,
    pub escala_aumento: u32,
    pub perfil_aumento: PerfilAumento,
    /// `magnificationExpand`: los que crecen apartan a los vecinos y el dock se alarga.
    pub aumento_expandir: bool,
    /// Rama dock-discos: lo que se ve mientras se abre un programa desde el dock (no está en DMS).
    pub al_abrir: AlAbrir,
    pub clic_central: ClicCentral,
    /// `showOnFullscreen`.
    pub pantalla_completa: bool,
    /// `showRunningApps`: los abiertos que no están fijados, en el dock (si no, solo los fijados).
    pub mostrar_abiertos: bool,
    /// `appsDockColorizeActive` y `appsDockActiveColorMode`: la ventana activa, con el icono sobre un fondo de color.
    pub colorear_activo: bool,
    pub color_activo: ColorActivo,
    /// `useOverlayLayer`: en la capa de encima (sobre las ventanas siempre encima y los paneles), no en la de arriba.
    pub capa_encima: bool,
    /// `isolateDisplays`: en el dock de cada monitor, solo las ventanas de ese monitor.
    pub aislar_monitores: bool,
    /// Los programas fijados (`SessionData.pinnedApps` en DMS), por su nombre en `Programs/`.
    pub fijados: Vec<String>,
    /// S50, del tema y no del fichero (`del_tema`): el alto de los nombres, debajo de los iconos (0: sin ellos), y el ancho
    /// del asa del principio.
    pub rotulos: i32,
    pub asa: i32,
}

/// S50: el ancho de la casilla de un programa en el dock de un tema de relieves (cabe su nombre, a 12).
pub const ANCHO_CASILLA: i32 = 92;

impl Dock {
    /// Lo de serie: el `dockConfigs` de shiva (lo que no dice, lo de serie de DMS).
    pub fn de_serie() -> Dock {
        Dock {
            activo: true,
            posicion: Borde::Abajo,
            monitores: Vec::new(),
            ultimo_monitor: true,
            modo: Modo::Compacto,
            alinear: Alinear::Centro,
            iconos: 40,
            relleno: 4,
            separacion: 4,
            margen: 0,
            hueco: 0,
            opacidad: 66,
            radio: 3,
            autoocultar: true,
            ocultar_con_ventanas: false,
            agrupar: false,
            separar_fijados: false,
            indicador: Indicador::Circulo,
            borde: false,
            color_borde: PapelBorde::Texto,
            opacidad_borde: 100,
            grosor_borde: 1,
            lanzador: true,
            max_fijados: 0,
            max_abiertos: 0,
            insignia_desbordado: true,
            aumento: false,
            escala_aumento: 130,
            perfil_aumento: PerfilAumento::Parabolico,
            aumento_expandir: false,
            al_abrir: AlAbrir::Latido,
            clic_central: ClicCentral::Cerrar,
            pantalla_completa: false,
            mostrar_abiertos: true,
            colorear_activo: false,
            color_activo: ColorActivo::Primario,
            capa_encima: false,
            aislar_monitores: false,
            fijados: Vec::new(),
            rotulos: 0,
            asa: 0,
        }
    }

    /// S50: estos ajustes con la forma que pide el tema, si es de relieves (`relieves`: cómo son): opaco, una
    /// casilla por programa (la de uno abierto, distinta: sin puntos) y, echado, con el nombre debajo del icono; con esquinas
    /// pequeñas (o rectas) y un asa, o redondo y sin ella. Lo que lleva, dónde va, el tamaño de los iconos y si se esconde siguen siendo
    /// lo configurado, que no se toca.
    pub fn del_tema(&self, relieves: Option<Relieves>) -> Dock {
        let mut d = self.clone();
        if let Some(forma) = relieves {
            let suave = forma == Relieves::Suaves;
            let radio = match forma {
                Relieves::Suaves => 12,
                Relieves::DeCanto => 6,
                Relieves::DeBisel => 0,
            };
            (d.opacidad, d.radio, d.borde, d.indicador) = (100, radio, false, Indicador::Ninguno);
            if d.al_abrir == AlAbrir::Latido {
                d.al_abrir = AlAbrir::Rebote;
            }
            d.relleno = 8;
            if d.posicion.vertical() {
                d.separacion = 16;
            } else {
                (d.separacion, d.rotulos) = (ANCHO_CASILLA.max(d.iconos + 16) - d.iconos, 16);
                d.asa = if d.modo == Modo::Compacto && !suave { 18 } else { 0 };
            }
        }
        d
    }

    /// `DockConfig.effectiveThickness`: lo que mide de grueso (el icono y el relleno de los dos lados).
    pub fn grosor(&self) -> i32 {
        self.iconos + self.relleno * 2 + self.rotulos
    }

    /// Si está fijado `programa`.
    pub fn fijado(&self, programa: &str) -> bool {
        self.fijados.iter().any(|f| f == programa)
    }
}

/// S50: cómo son los relieves del tema (`kit::piel`): de canto casi recto (Zafiro), suaves (Ámbar) o de bisel duro (Ocho
/// colores).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relieves {
    DeCanto,
    Suaves,
    DeBisel,
}

/// Las ocho posiciones de un OSD (`SettingsData.Position`: 0 arriba a la derecha... ver `alinear`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PosOsd {
    /// `Top` (0): arriba a la derecha.
    ArribaDerecha,
    /// `Bottom` (1): abajo a la izquierda.
    AbajoIzquierda,
    /// `Left` (2): arriba a la izquierda.
    ArribaIzquierda,
    /// `Right` (3): abajo a la derecha.
    AbajoDerecha,
    /// `TopCenter` (4).
    ArribaCentro,
    /// `BottomCenter` (5, lo de serie de DMS).
    AbajoCentro,
    /// `LeftCenter` (6): a la izquierda, en vertical.
    IzquierdaCentro,
    /// `RightCenter` (7): a la derecha, en vertical.
    DerechaCentro,
}

pub const POSICIONES_OSD: [(PosOsd, &str); 8] = [
    (PosOsd::ArribaDerecha, "top-right"),
    (PosOsd::AbajoIzquierda, "bottom-left"),
    (PosOsd::ArribaIzquierda, "top-left"),
    (PosOsd::AbajoDerecha, "bottom-right"),
    (PosOsd::ArribaCentro, "top-center"),
    (PosOsd::AbajoCentro, "bottom-center"),
    (PosOsd::IzquierdaCentro, "left-center"),
    (PosOsd::DerechaCentro, "right-center"),
];

impl PosOsd {
    /// `DOSD.alignX` y `alignY`: -1 al principio, 0 en medio, 1 al final.
    pub fn alinear(self) -> (i32, i32) {
        match self {
            PosOsd::ArribaDerecha => (1, -1),
            PosOsd::AbajoIzquierda => (-1, 1),
            PosOsd::ArribaIzquierda => (-1, -1),
            PosOsd::AbajoDerecha => (1, 1),
            PosOsd::ArribaCentro => (0, -1),
            PosOsd::AbajoCentro => (0, 1),
            PosOsd::IzquierdaCentro => (-1, 0),
            PosOsd::DerechaCentro => (1, 0),
        }
    }
    /// `isVerticalLayout`.
    pub fn vertical(self) -> bool {
        matches!(self, PosOsd::IzquierdaCentro | PosOsd::DerechaCentro)
    }
    pub fn nombre(self) -> &'static str {
        POSICIONES_OSD.iter().find(|p| p.0 == self).unwrap().1
    }
    fn de(t: &str) -> Option<PosOsd> {
        POSICIONES_OSD.iter().find(|p| p.1.eq_ignore_ascii_case(t)).map(|p| p.0)
    }
}

/// Los ajustes de los OSD (`osd*` de DMS).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Osd {
    /// `osdPosition` (shiva: 4, arriba en el centro; de serie en DMS: abajo en el centro).
    pub posicion: PosOsd,
    /// `osdAlwaysShowValue` (shiva: sí).
    pub siempre_valor: bool,
    /// `osdVolumeEnabled`, `osdBrightnessEnabled`, `osdCapsLockEnabled`, `osdWorkspaceEnabled` (este, no de serie).
    pub volumen: bool,
    pub brillo: bool,
    pub mayusculas: bool,
    pub espacio: bool,
    /// `radiusStrength` (0 a 100; shiva 38, DMS 50): lo redondo de la píldora (50 es del todo).
    pub redondez: u32,
}

impl Osd {
    pub fn de_serie() -> Osd {
        Osd { posicion: PosOsd::ArribaCentro, siempre_valor: true, volumen: true, brillo: true, mayusculas: true, espacio: false, redondez: 38 }
    }
}

/// Lo que se dice de un ajuste que no se pudo usar como está (con su clave).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problema {
    /// No es ninguna clave de este fichero.
    Desconocida(String),
    /// No vale: se queda lo de serie.
    NoVale(String),
    /// Un número fuera de su rango: se recorta.
    Recortado(String),
}

impl Problema {
    pub fn texto(&self) -> String {
        match self {
            Problema::Desconocida(c) => format!("{}: no es ningún ajuste", c),
            Problema::NoVale(c) => format!("{}: no vale; queda lo de serie", c),
            Problema::Recortado(c) => format!("{}: fuera de su rango; recortado", c),
        }
    }
}

fn si_no(v: &str) -> Option<bool> {
    match v.to_lowercase().as_str() {
        "yes" | "sí" | "si" | "1" => Some(true),
        "no" | "0" => Some(false),
        _ => None,
    }
}

pub fn texto_si_no(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

/// Un número entero (con signo), recortado a `min..=max`.
fn numero(clave: &str, v: &str, min: i32, max: i32, problemas: &mut Vec<Problema>) -> Option<i32> {
    match v.trim().parse::<i64>() {
        Ok(n) => {
            let r = n.clamp(min as i64, max as i64) as i32;
            if r as i64 != n {
                problemas.push(Problema::Recortado(clave.to_string()));
            }
            Some(r)
        }
        Err(_) => {
            problemas.push(Problema::NoVale(clave.to_string()));
            None
        }
    }
}

/// Un nombre de programa o de monitor que vale: sin barras, sin control, sin vacíos ni puntos solos.
/// A2 (`docs/CAJA_LINUX_X86_LOOP.md`): un programa de la caja Amiga se fija como `amiga:` y su ruta de dos (la de su
/// `app_id`: `amiga:AmigaOS:Apps/hippoplayerupdate/HiP`), hasta `MAX_AMIGA` bytes, sin comas ni letras de control.
pub const PREFIJO_AMIGA: &str = "amiga:";
pub const MAX_AMIGA: usize = 160;

/// L5: un programa de la caja Linux se fija como `linux:` y el nombre de su `.desktop` (`linux:firefox`).
pub const PREFIJO_LINUX: &str = "linux:";

pub fn nombre_valido(n: &str) -> bool {
    if let Some(r) = n.strip_prefix(PREFIJO_LINUX) {
        return !r.is_empty() && r.len() <= 64 && r.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'));
    }
    if let Some(r) = n.strip_prefix(PREFIJO_AMIGA) {
        return r.contains(':') && n.len() <= MAX_AMIGA && !r.starts_with(':') && !r.contains(',') && !r.chars().any(char::is_control);
    }
    !n.is_empty() && n.len() <= MAX_NOMBRE && n != "." && n != ".." && !n.contains('/') && !n.contains(':') && !n.contains(',') && !n.chars().any(char::is_control)
}

/// Una lista separada por comas: los que valen, sin repetir, hasta `max`. `false` si quedó fuera alguno.
fn lista(v: &str, max: usize) -> (Vec<String>, bool) {
    let mut fuera = false;
    let mut l: Vec<String> = Vec::new();
    for parte in v.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if !nombre_valido(parte) || l.len() >= max {
            fuera = true;
            continue;
        }
        if !l.iter().any(|x| x == parte) {
            l.push(parte.to_string());
        }
    }
    (l, fuera)
}

macro_rules! palabra {
    ($clave:expr, $v:expr, $p:expr, $( $txt:literal => $val:expr ),+ $(,)?) => {{
        match $v.to_lowercase().as_str() {
            $( $txt => Some($val), )+
            _ => {
                $p.push(Problema::NoVale($clave.to_string()));
                None
            }
        }
    }};
}

impl Dock {
    /// Los ajustes de los pares (clave, valor) del fichero, sobre lo de serie. Las claves no distinguen mayúsculas.
    pub fn de_pares<'a>(pares: impl IntoIterator<Item = (&'a str, &'a str)>) -> (Dock, Vec<Problema>) {
        let mut d = Dock::de_serie();
        let mut p = Vec::new();
        for (clave, v) in pares {
            let c = clave.to_lowercase();
            let mal = |p: &mut Vec<Problema>| p.push(Problema::NoVale(clave.to_string()));
            match c.as_str() {
                "enabled" => match si_no(v) { Some(b) => d.activo = b, None => mal(&mut p) },
                "position" => match Borde::de(v) { Some(b) => d.posicion = b, None => mal(&mut p) },
                "monitors" => {
                    if v.eq_ignore_ascii_case("all") {
                        d.monitores.clear();
                    } else {
                        let (l, fuera) = lista(v, MAX_MONITORES);
                        if fuera || l.is_empty() {
                            mal(&mut p);
                        }
                        if !l.is_empty() {
                            d.monitores = l;
                        }
                    }
                }
                "last_monitor" => match si_no(v) { Some(b) => d.ultimo_monitor = b, None => mal(&mut p) },
                "mode" => if let Some(m) = palabra!(clave, v, p, "compact" => Modo::Compacto, "bar" => Modo::Barra) { d.modo = m },
                "align" => if let Some(a) = palabra!(clave, v, p, "start" => Alinear::Inicio, "center" => Alinear::Centro, "end" => Alinear::Fin) { d.alinear = a },
                "icons" => if let Some(n) = numero(clave, v, 16, 96, &mut p) { d.iconos = n },
                "padding" => if let Some(n) = numero(clave, v, 0, 128, &mut p) { d.relleno = n },
                "spacing" => if let Some(n) = numero(clave, v, 0, 32, &mut p) { d.separacion = n },
                "margin" => if let Some(n) = numero(clave, v, 0, 128, &mut p) { d.margen = n },
                "gap" => if let Some(n) = numero(clave, v, -128, 128, &mut p) { d.hueco = n },
                "opacity" => if let Some(n) = numero(clave, v, 0, 100, &mut p) { d.opacidad = n as u32 },
                "radius" => if let Some(n) = numero(clave, v, 0, 48, &mut p) { d.radio = n },
                "autohide" => match si_no(v) { Some(b) => d.autoocultar = b, None => mal(&mut p) },
                "hide_with_windows" => match si_no(v) { Some(b) => d.ocultar_con_ventanas = b, None => mal(&mut p) },
                "group" => match si_no(v) { Some(b) => d.agrupar = b, None => mal(&mut p) },
                "separate_pinned" => match si_no(v) { Some(b) => d.separar_fijados = b, None => mal(&mut p) },
                "indicator" => if let Some(i) = palabra!(clave, v, p, "circle" => Indicador::Circulo, "line" => Indicador::Linea, "none" => Indicador::Ninguno) { d.indicador = i },
                "border" => match si_no(v) { Some(b) => d.borde = b, None => mal(&mut p) },
                "border_color" => if let Some(c) = palabra!(clave, v, p, "text" => PapelBorde::Texto, "primary" => PapelBorde::Primario, "secondary" => PapelBorde::Secundario) { d.color_borde = c },
                "border_opacity" => if let Some(n) = numero(clave, v, 0, 100, &mut p) { d.opacidad_borde = n as u32 },
                "border_width" => if let Some(n) = numero(clave, v, 1, 8, &mut p) { d.grosor_borde = n },
                "launcher" => match si_no(v) { Some(b) => d.lanzador = b, None => mal(&mut p) },
                "max_pinned" => if let Some(n) = numero(clave, v, 0, 100, &mut p) { d.max_fijados = n as u32 },
                "max_running" => if let Some(n) = numero(clave, v, 0, 100, &mut p) { d.max_abiertos = n as u32 },
                "overflow_badge" => match si_no(v) { Some(b) => d.insignia_desbordado = b, None => mal(&mut p) },
                "magnify" => match si_no(v) { Some(b) => d.aumento = b, None => mal(&mut p) },
                "magnify_scale" => if let Some(n) = numero(clave, v, 105, 160, &mut p) { d.escala_aumento = n as u32 },
                "magnify_curve" => if let Some(x) = palabra!(clave, v, p, "parabolic" => PerfilAumento::Parabolico, "cosine" => PerfilAumento::Coseno, "gauss" => PerfilAumento::Gauss) { d.perfil_aumento = x },
                "magnify_expand" => match si_no(v) { Some(b) => d.aumento_expandir = b, None => mal(&mut p) },
                "on_open" => if let Some(x) = palabra!(clave, v, p, "pulse" => AlAbrir::Latido, "bounce" => AlAbrir::Rebote, "none" => AlAbrir::Nada) { d.al_abrir = x },
                "middle_click" => if let Some(x) = palabra!(clave, v, p, "close" => ClicCentral::Cerrar, "open" => ClicCentral::Abrir) { d.clic_central = x },
                "fullscreen" => match si_no(v) { Some(b) => d.pantalla_completa = b, None => mal(&mut p) },
                "show_running" => match si_no(v) { Some(b) => d.mostrar_abiertos = b, None => mal(&mut p) },
                "color_active" => match si_no(v) { Some(b) => d.colorear_activo = b, None => mal(&mut p) },
                "active_color" => match ColorActivo::TODOS.into_iter().find(|c| c.nombre().eq_ignore_ascii_case(v.trim())) { Some(c) => d.color_activo = c, None => mal(&mut p) },
                "on_top" => match si_no(v) { Some(b) => d.capa_encima = b, None => mal(&mut p) },
                "isolate_monitors" => match si_no(v) { Some(b) => d.aislar_monitores = b, None => mal(&mut p) },
                "pinned" => {
                    let (l, fuera) = lista(v, MAX_FIJADOS);
                    if fuera {
                        mal(&mut p);
                    }
                    d.fijados = l;
                }
                _ => p.push(Problema::Desconocida(clave.to_string())),
            }
        }
        (d, p)
    }

    /// Los pares que se escriben (todos, en el orden en que salen en Ajustes).
    pub fn a_pares(&self) -> Vec<(&'static str, String)> {
        let s = |b: bool| texto_si_no(b).to_string();
        alloc::vec![
            ("enabled", s(self.activo)),
            ("position", self.posicion.nombre().to_string()),
            ("monitors", if self.monitores.is_empty() { "all".to_string() } else { self.monitores.join(", ") }),
            ("last_monitor", s(self.ultimo_monitor)),
            ("mode", match self.modo { Modo::Compacto => "compact", Modo::Barra => "bar" }.to_string()),
            ("align", match self.alinear { Alinear::Inicio => "start", Alinear::Centro => "center", Alinear::Fin => "end" }.to_string()),
            ("icons", self.iconos.to_string()),
            ("padding", self.relleno.to_string()),
            ("spacing", self.separacion.to_string()),
            ("margin", self.margen.to_string()),
            ("gap", self.hueco.to_string()),
            ("opacity", self.opacidad.to_string()),
            ("radius", self.radio.to_string()),
            ("autohide", s(self.autoocultar)),
            ("hide_with_windows", s(self.ocultar_con_ventanas)),
            ("group", s(self.agrupar)),
            ("separate_pinned", s(self.separar_fijados)),
            ("indicator", match self.indicador { Indicador::Circulo => "circle", Indicador::Linea => "line", Indicador::Ninguno => "none" }.to_string()),
            ("border", s(self.borde)),
            ("border_color", match self.color_borde { PapelBorde::Texto => "text", PapelBorde::Primario => "primary", PapelBorde::Secundario => "secondary" }.to_string()),
            ("border_opacity", self.opacidad_borde.to_string()),
            ("border_width", self.grosor_borde.to_string()),
            ("launcher", s(self.lanzador)),
            ("max_pinned", self.max_fijados.to_string()),
            ("max_running", self.max_abiertos.to_string()),
            ("overflow_badge", s(self.insignia_desbordado)),
            ("magnify", s(self.aumento)),
            ("magnify_scale", self.escala_aumento.to_string()),
            ("magnify_curve", match self.perfil_aumento { PerfilAumento::Parabolico => "parabolic", PerfilAumento::Coseno => "cosine", PerfilAumento::Gauss => "gauss" }.to_string()),
            ("magnify_expand", s(self.aumento_expandir)),
            ("on_open", self.al_abrir.nombre().to_string()),
            ("middle_click", match self.clic_central { ClicCentral::Cerrar => "close", ClicCentral::Abrir => "open" }.to_string()),
            ("fullscreen", s(self.pantalla_completa)),
            ("show_running", s(self.mostrar_abiertos)),
            ("color_active", s(self.colorear_activo)),
            ("active_color", self.color_activo.nombre().to_string()),
            ("on_top", s(self.capa_encima)),
            ("isolate_monitors", s(self.aislar_monitores)),
            ("pinned", self.fijados.join(", ")),
        ]
    }
}

/// La cabecera del fichero del dock (comentarios), con la clave de DMS de cada ajuste.
pub const CABECERA_DOCK: &str = "The dock (Settings > Dock). This file rules; editing it by hand is the same as using the window.\n\
Like the DankMaterialShell dock (dockConfigs); its key there, in brackets.\n\
enabled: yes or no. position: bottom, top, left or right.\n\
monitors (screenPreferences): all, or names separated by commas. last_monitor (showOnLastDisplay): with one monitor, it goes there.\n\
mode: compact or bar. align (taskbarAlign): start, center or end.\n\
icons (iconSize) 16-96, padding (spacing) 0-128, spacing (itemSpacing) 0-32, margin 0-128, gap (bottomGap) -128-128, in pixels.\n\
opacity (transparency): 0-100 %. radius: the corners.\n\
autohide, hide_with_windows (smartAutoHide), group (groupByApp), separate_pinned (separatePinnedAndRunningApps): yes or no.\n\
indicator (indicatorStyle): circle, line or none. border, border_color (text, primary, secondary), border_opacity, border_width.\n\
launcher (launcherEnabled). max_pinned and max_running (maxVisibleApps, maxVisibleRunningApps; 0 for no limit). overflow_badge.\n\
magnify (magnification), magnify_scale (105-160), magnify_curve (parabolic, cosine, gauss), magnify_expand (magnificationExpand).\n\
on_open (not in DMS): pulse (the running dot pulses until the window shows), bounce or none. middle_click: close or open. fullscreen.\n\
show_running (showRunningApps). color_active (appsDockColorizeActive) and active_color (appsDockActiveColorMode): primary, secondary, primary_container, error or success. on_top (useOverlayLayer). isolate_monitors (isolateDisplays).\n\
pinned: the pinned programs, by their name in Programs (or amiga: and its path in the Amiga box, or linux: and its .desktop), separated by commas.";

impl Osd {
    pub fn de_pares<'a>(pares: impl IntoIterator<Item = (&'a str, &'a str)>) -> (Osd, Vec<Problema>) {
        let mut o = Osd::de_serie();
        let mut p = Vec::new();
        for (clave, v) in pares {
            let mal = |p: &mut Vec<Problema>| p.push(Problema::NoVale(clave.to_string()));
            match clave.to_lowercase().as_str() {
                "position" => match PosOsd::de(v) { Some(x) => o.posicion = x, None => mal(&mut p) },
                "always_value" => match si_no(v) { Some(b) => o.siempre_valor = b, None => mal(&mut p) },
                "volume" => match si_no(v) { Some(b) => o.volumen = b, None => mal(&mut p) },
                "brightness" => match si_no(v) { Some(b) => o.brillo = b, None => mal(&mut p) },
                "caps_lock" => match si_no(v) { Some(b) => o.mayusculas = b, None => mal(&mut p) },
                "workspace" => match si_no(v) { Some(b) => o.espacio = b, None => mal(&mut p) },
                "roundness" => if let Some(n) = numero(clave, v, 0, 100, &mut p) { o.redondez = n as u32 },
                _ => p.push(Problema::Desconocida(clave.to_string())),
            }
        }
        (o, p)
    }

    pub fn a_pares(&self) -> Vec<(&'static str, String)> {
        let s = |b: bool| texto_si_no(b).to_string();
        alloc::vec![
            ("position", self.posicion.nombre().to_string()),
            ("always_value", s(self.siempre_valor)),
            ("volume", s(self.volumen)),
            ("brightness", s(self.brillo)),
            ("caps_lock", s(self.mayusculas)),
            ("workspace", s(self.espacio)),
            ("roundness", self.redondez.to_string()),
        ]
    }
}

pub const CABECERA_OSD: &str = "The on-screen displays (OSD) for volume, brightness, Caps Lock and the workspace (Settings > Dock).\n\
This file rules. Like the DankMaterialShell OSDs; its key there, in brackets.\n\
position (osdPosition): top-center, bottom-center, top-left, top-right, bottom-left, bottom-right, left-center or right-center.\n\
always_value (osdAlwaysShowValue), volume, brightness, caps_lock, workspace (osd*Enabled): yes or no.\n\
roundness (radiusStrength): 0-100; 50 is a pill.";

/// `DockConfig.pick` con un solo dock: en qué monitores sale, de los que hay (por nombre). Nombrado y presente, en
/// ese; "todos", en todos; si no casa ninguno y solo hay uno, en él si `ultimo_monitor`. Si no, en ninguno.
pub fn monitores_del_dock(d: &Dock, hay: &[&str]) -> Vec<usize> {
    if !d.activo || hay.is_empty() {
        return Vec::new();
    }
    if d.monitores.is_empty() {
        return (0..hay.len()).collect();
    }
    let nombrados: Vec<usize> = (0..hay.len()).filter(|&i| d.monitores.iter().any(|m| m == hay[i])).collect();
    if !nombrados.is_empty() {
        return nombrados;
    }
    if hay.len() == 1 && d.ultimo_monitor {
        return alloc::vec![0];
    }
    Vec::new()
}

#[cfg(test)]
#[path = "ajustes_texto.rs"]
#[allow(dead_code)]
mod texto;

#[cfg(test)]
mod pruebas {
    use super::*;

    fn leer(t: &str) -> (Dock, Vec<Problema>) {
        let a = texto::Ajustes::leer(t.as_bytes()).expect("texto");
        let pares: Vec<(String, String)> = a.todos().map(|(c, v)| (c.to_string(), v.to_string())).collect();
        Dock::de_pares(pares.iter().map(|(c, v)| (c.as_str(), v.as_str())))
    }

    #[test]
    fn de_serie_es_lo_de_shiva() {
        let d = Dock::de_serie();
        // dockConfigs de shiva: position 1, iconSize 40, spacing 4, itemSpacing 4, margin 0, transparency 0.66,
        // autoHide, sin agrupar, indicador circle, lanzador.
        assert_eq!((d.posicion, d.iconos, d.relleno, d.separacion, d.margen, d.opacidad), (Borde::Abajo, 40, 4, 4, 0, 66));
        assert!(d.autoocultar && !d.agrupar && d.lanzador && d.activo);
        assert_eq!(d.grosor(), 48);
        let o = Osd::de_serie();
        assert_eq!(o.posicion, PosOsd::ArribaCentro);
        assert!(o.siempre_valor && o.volumen && o.mayusculas && !o.espacio);
    }

    /// S50: un tema de relieves cambia la forma del dock; lo que lleva y dónde va, no. Y lo suyo no llega al fichero.
    #[test]
    fn la_forma_del_tema() {
        let mut d = Dock::de_serie();
        d.fijados = alloc::vec!["shell".into()];
        assert_eq!(d.del_tema(None), d);
        let t = d.del_tema(Some(Relieves::DeCanto));
        assert_eq!((t.opacidad, t.borde, t.indicador, t.rotulos, t.iconos + t.separacion), (100, false, Indicador::Ninguno, 16, ANCHO_CASILLA));
        assert_eq!((&t.fijados, t.posicion, t.iconos, t.autoocultar), (&d.fijados, d.posicion, d.iconos, d.autoocultar));
        assert_eq!(t.del_tema(Some(Relieves::DeCanto)), t, "ponerlo dos veces es lo mismo");
        let suave = d.del_tema(Some(Relieves::Suaves));
        assert_eq!((suave.asa, suave.radio, suave.rotulos), (0, 12, t.rotulos), "de formas suaves: redondo y sin asa");
        assert!(t.a_pares().iter().all(|(c, _)| !c.contains("rotul") && !c.contains("asa")));
        // De pie, sin nombres (no caben) ni asa.
        d.posicion = Borde::Izquierda;
        assert_eq!(d.del_tema(Some(Relieves::DeBisel)), Dock { radio: 0, ..d.del_tema(Some(Relieves::DeCanto)) });
        assert_eq!((d.del_tema(Some(Relieves::DeCanto)).rotulos, d.del_tema(Some(Relieves::DeCanto)).asa), (0, 0));
    }

    #[test]
    fn al_abrir_de_serie_latido() {
        assert_eq!(Dock::de_serie().al_abrir, AlAbrir::Latido);
        let (d, p) = leer("on_open = BOUNCE\n");
        assert_eq!((d.al_abrir, p.len()), (AlAbrir::Rebote, 0));
        let (d, p) = leer("on_open = saltito\n");
        assert_eq!(d.al_abrir, AlAbrir::Latido);
        assert_eq!(p, [Problema::NoVale("on_open".into())]);
        let mut d = Dock::de_serie();
        d.al_abrir = AlAbrir::Nada;
        let pares = d.a_pares();
        assert_eq!(Dock::de_pares(pares.iter().map(|(c, v)| (*c, v.as_str()))).0.al_abrir, AlAbrir::Nada);
    }

    #[test]
    fn ida_y_vuelta() {
        let mut d = Dock::de_serie();
        d.fijados = alloc::vec!["Shell".into(), "hola".into()];
        d.posicion = Borde::Izquierda;
        d.monitores = alloc::vec!["HDMI-A-3".into()];
        let pares = d.a_pares();
        let (d2, p) = Dock::de_pares(pares.iter().map(|(c, v)| (*c, v.as_str())));
        assert!(p.is_empty(), "{p:?}");
        assert_eq!(d, d2);
        let o = Osd { posicion: PosOsd::DerechaCentro, espacio: true, ..Osd::de_serie() };
        let pares = o.a_pares();
        assert_eq!(Osd::de_pares(pares.iter().map(|(c, v)| (*c, v.as_str()))), (o, Vec::new()));
        for (pos, n) in POSICIONES_OSD {
            assert_eq!(PosOsd::de(n), Some(pos));
        }
    }

    #[test]
    fn el_texto_con_comentarios() {
        let (d, p) = leer("# El dock\nposition = left\nICONS = 56\n; otro comentario\npinned = Shell, hola , , Shell\nautohide = no\n");
        assert!(p.is_empty(), "{p:?}");
        assert_eq!(d.posicion, Borde::Izquierda);
        assert_eq!(d.iconos, 56);
        assert!(!d.autoocultar);
        assert_eq!(d.fijados, alloc::vec![String::from("Shell"), String::from("hola")]);
    }

    #[test]
    fn hostil_fichero_malo() {
        // Números fuera de rango, palabras que no son nada, claves inventadas, nombres con barras: lo demás vale.
        let (d, p) = leer("icons = 100000\npadding = -5\nposition = diagonal\nautohide = quizá\ninventada = 1\npinned = ../../etc, ok, a/b, C:x\ngap = 99999999999999999999\nopacity = treinta\nmonitors = \nradius = 7\n");
        assert_eq!(d.iconos, 96);
        assert_eq!(d.relleno, 0);
        assert_eq!(d.posicion, Borde::Abajo);
        assert!(d.autoocultar);
        assert_eq!(d.fijados, alloc::vec![String::from("ok")]);
        assert_eq!(d.hueco, 0, "un número que no cabe ni en i64 no vale");
        assert_eq!(d.opacidad, 66);
        assert_eq!(d.radio, 7);
        assert!(d.monitores.is_empty());
        for esperado in [
            Problema::Recortado("icons".into()),
            Problema::Recortado("padding".into()),
            Problema::NoVale("position".into()),
            Problema::NoVale("autohide".into()),
            Problema::Desconocida("inventada".into()),
            Problema::NoVale("pinned".into()),
            Problema::NoVale("gap".into()),
            Problema::NoVale("opacity".into()),
            Problema::NoVale("monitors".into()),
        ] {
            assert!(p.contains(&esperado), "falta {esperado:?} en {p:?}");
        }
    }

    #[test]
    fn hostil_mil_fijados_y_nombres_largos() {
        let mut v = String::new();
        for i in 0..1000 {
            v.push_str(&format!("p{},", i));
        }
        v.push_str(&"x".repeat(5000));
        let (d, p) = Dock::de_pares([("pinned", v.as_str())]);
        assert_eq!(d.fijados.len(), MAX_FIJADOS);
        assert!(p.contains(&Problema::NoVale("pinned".into())));
        let (d, _) = Dock::de_pares([("pinned", "a\u{7}b, \u{0}, ñandú")]);
        assert_eq!(d.fijados, alloc::vec![String::from("ñandú")]);
    }

    #[test]
    fn hostil_bytes_al_azar() {
        // 2000 ficheros de bytes al azar: o no son texto, o se leen sin romper nada.
        let mut x: u64 = 0x1234_5678_9abc_def0;
        for _ in 0..2000 {
            let mut b = Vec::new();
            for _ in 0..(x % 300) {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                b.push(if x % 5 == 0 { b'=' } else if x % 7 == 0 { b'\n' } else { (x >> 24) as u8 });
            }
            if let Ok(a) = texto::Ajustes::leer(&b) {
                let pares: Vec<(String, String)> = a.todos().map(|(c, v)| (c.to_string(), v.to_string())).collect();
                let (d, _) = Dock::de_pares(pares.iter().map(|(c, v)| (c.as_str(), v.as_str())));
                assert!((16..=96).contains(&d.iconos));
                let (o, _) = Osd::de_pares(pares.iter().map(|(c, v)| (c.as_str(), v.as_str())));
                assert!(o.redondez <= 100);
            }
        }
    }

    #[test]
    fn monitores() {
        let mut d = Dock::de_serie();
        assert_eq!(monitores_del_dock(&d, &["A", "B"]), alloc::vec![0, 1]);
        d.monitores = alloc::vec!["B".into()];
        assert_eq!(monitores_del_dock(&d, &["A", "B"]), alloc::vec![1]);
        // Un monitor que no existe: con uno solo, sale en él (showOnLastDisplay); con dos, en ninguno.
        d.monitores = alloc::vec!["NO-EXISTE".into()];
        assert_eq!(monitores_del_dock(&d, &["A"]), alloc::vec![0]);
        assert!(monitores_del_dock(&d, &["A", "B"]).is_empty());
        d.ultimo_monitor = false;
        assert!(monitores_del_dock(&d, &["A"]).is_empty());
        assert!(monitores_del_dock(&d, &[]).is_empty());
        d.activo = false;
        d.monitores.clear();
        assert!(monitores_del_dock(&d, &["A"]).is_empty());
    }
}
