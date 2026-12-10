//! S59 (lo pidió el usuario, `docs/diseño/S59-paneles-del-escritorio.md`): los paneles del escritorio que la persona
//! mueve y redimensiona con Super (la tecla Amiga). Un programa declara una capa suya con `dashos_tema_v1.panel_movil`;
//! el gesto lo lleva el compositor, que es quien sabe si Super está pulsada y qué hay bajo el ratón (el panel del
//! sistema de `fondo` ni siquiera recibe el ratón), y al soltar se lo dice al programa (`panel_movido`), que lo guarda.
//!
//! - **Mover**: Super y el botón izquierdo dentro del panel. Va con el ratón: se le ponen anclas arriba e izquierda y
//!   los márgenes de donde va, en lo pendiente y en lo actual (un commit del programa antes de enterarse no lo devuelve).
//! - **Redimensionar**: Super y el botón izquierdo en la franja del borde (`FRANJA`), o Super y el botón derecho en
//!   cualquier sitio (desde la esquina más cercana). Hasta soltar, una guía translúcida con el tamaño nuevo (la del
//!   mosaico); al soltar, el sitio y el tamaño nuevos en el estado de la capa, y el programa pinta otro búfer.
//! - Nunca sale de lo que dejan las barras en su pantalla ni baja del mínimo que dio el programa. Al colocar la capa (en
//!   cada commit y al cambiar las pantallas) también se mete dentro, si cabe (`colocar_capa`).
//! - Si bajo el ratón hay una ventana, Super y el izquierdo la mueven a ella, como siempre: un panel tapado no se coge a
//!   través de una ventana.

use alloc::string::String;
use alloc::vec::Vec;

use super::{rect_de, Cliente, Escena, Rect, ARRIBA, ABAJO, DERECHA, IZQUIERDA};
use crate::shm::Memorias;

/// Lo ancha que es la franja de dentro del borde de un panel que lo redimensiona con el botón izquierdo.
pub const FRANJA: i32 = 12;
/// Lo menos que puede medir un panel por lado, diga lo que diga el programa.
pub const MINIMO: i32 = 32;
/// Paneles declarados como mucho por programa (un hostil no llena la memoria).
pub const MAX_POR_CLIENTE: usize = 8;

/// Una capa que se puede mover: de quién, su superficie, el objeto del tema por el que se le avisa y su mínimo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Movil {
    pub cliente: Cliente,
    pub sup: u32,
    pub tema: u32,
    pub min: (i32, i32),
}

/// El gesto en marcha: el panel, los bordes que se mueven (0: el panel entero), el botón que lo empezó (su bit), dónde
/// estaba el ratón al empezar y el rectángulo de entonces y el de ahora (en la pantalla).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gesto {
    pub panel: (Cliente, u32),
    pub bordes: u32,
    pub boton: u8,
    pub desde: (i32, i32),
    pub inicial: Rect,
    pub ahora: Rect,
}

/// Lo que se le dice al programa al soltar: el rectángulo respecto a donde se ancla su capa (`base`) y lo que mide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aviso {
    pub cliente: Cliente,
    pub tema: u32,
    pub sup: u32,
    pub rect: Rect,
    pub base: (i32, i32),
    /// El nombre de la capa (su espacio de nombres), para el registro.
    pub nombre: String,
    /// Si cambió el tamaño (si no, solo se movió).
    pub redimensionado: bool,
}

#[derive(Debug, Default)]
pub struct Estado {
    pub moviles: Vec<Movil>,
    pub gesto: Option<Gesto>,
    /// La guía del tamaño nuevo mientras se redimensiona.
    pub guia: Option<Rect>,
    /// Los avisos `panel_movido` por mandar (quien atiende los escribe y lo vacía).
    pub avisos: Vec<Aviso>,
    /// Lo que pasa, para el registro (quien atiende lo escribe y lo vacía): un panel que se declara, o Amiga y un botón
    /// sin panel debajo. Como mucho `MAX_DICHOS`.
    pub dichos: Vec<String>,
}

/// Lo más que se guarda en `dichos` sin que nadie lo vacíe.
const MAX_DICHOS: usize = 16;

impl Estado {
    fn decir(&mut self, t: String) {
        if self.dichos.len() < MAX_DICHOS {
            self.dichos.push(t);
        }
    }
}

/// Los bordes de `r` cerca de (x, y): los de la franja, con el botón izquierdo; con el derecho, los de la esquina más
/// cercana.
pub fn bordes_en(r: Rect, x: i32, y: i32, derecho: bool) -> u32 {
    if derecho {
        let h = if 2 * (x - r.x) < r.w { IZQUIERDA } else { DERECHA };
        let v = if 2 * (y - r.y) < r.h { ARRIBA } else { ABAJO };
        return h | v;
    }
    let mut b = 0;
    let franja_x = FRANJA.min(r.w / 4);
    let franja_y = FRANJA.min(r.h / 4);
    if x - r.x < franja_x {
        b |= IZQUIERDA;
    } else if r.x + r.w - 1 - x < franja_x {
        b |= DERECHA;
    }
    if y - r.y < franja_y {
        b |= ARRIBA;
    } else if r.y + r.h - 1 - y < franja_y {
        b |= ABAJO;
    }
    b
}

/// Un eje del rectángulo nuevo: desde `a` con largo `l`; `mueve_ini` y `mueve_fin` dicen qué extremo sigue al ratón
/// (los dos: se mueve entero). Dentro de [`lim_a`, `lim_a + lim_l`] y con `min` de largo como poco.
#[allow(clippy::too_many_arguments)]
fn eje(a: i32, l: i32, d: i32, mueve_ini: bool, mueve_fin: bool, lim_a: i32, lim_l: i32, min: i32) -> (i32, i32) {
    let lim_b = lim_a + lim_l;
    let min = min.min(lim_l).max(1);
    match (mueve_ini, mueve_fin) {
        (true, true) => {
            let l = l.min(lim_l);
            ((a + d).clamp(lim_a, (lim_b - l).max(lim_a)), l)
        }
        (true, false) => {
            let b = (a + l).min(lim_b);
            let ini = (a + d).clamp(lim_a, (b - min).max(lim_a));
            (ini, b - ini)
        }
        (false, true) => {
            let a = a.max(lim_a);
            let fin = (a + l + d).clamp((a + min).min(lim_b), lim_b);
            (a, fin - a)
        }
        (false, false) => (a, l),
    }
}

/// El rectángulo del gesto con el ratón desplazado (dx, dy) desde el principio, dentro de `lim`.
pub fn rect_gesto(inicial: Rect, bordes: u32, (dx, dy): (i32, i32), lim: Rect, min: (i32, i32)) -> Rect {
    let entero = bordes == 0;
    let (x, w) = eje(inicial.x, inicial.w, dx, entero || bordes & IZQUIERDA != 0, entero || bordes & DERECHA != 0, lim.x, lim.w, min.0);
    let (y, h) = eje(inicial.y, inicial.h, dy, entero || bordes & ARRIBA != 0, entero || bordes & ABAJO != 0, lim.y, lim.h, min.1);
    Rect { x, y, w, h }
}

impl<M: Memorias> Escena<M> {
    /// `panel_movil`: la capa `sup` de `cliente` se puede mover (o deja de poderse con 0 y 0). Si no es una capa suya,
    /// nada.
    pub fn panel_movil(&mut self, cliente: Cliente, tema: u32, sup: u32, ancho_min: u32, alto_min: u32) {
        let es_capa = self.clientes.get(&cliente).and_then(|c| c.superficies.get(&sup)).is_some_and(|s| s.capa.is_some());
        if !es_capa {
            return;
        }
        self.pn.moviles.retain(|m| !(m.cliente == cliente && m.sup == sup));
        if ancho_min == 0 && alto_min == 0 {
            return;
        }
        if self.pn.moviles.iter().filter(|m| m.cliente == cliente).count() >= MAX_POR_CLIENTE {
            return;
        }
        let lado = |v: u32| (v.min(super::MAX_LADO as u32) as i32).max(MINIMO);
        let min = (lado(ancho_min), lado(alto_min));
        self.pn.moviles.push(Movil { cliente, sup, tema, min });
        let nombre = self.nombre_capa(cliente, sup);
        self.pn.decir(alloc::format!("panel {} se mueve con Amiga (mínimo {}x{})", nombre, min.0, min.1));
    }

    /// El nombre de la capa de `sup` (su espacio de nombres), para el registro.
    fn nombre_capa(&self, cliente: Cliente, sup: u32) -> String {
        let cli = self.clientes.get(&cliente);
        cli.and_then(|cli| cli.superficies.get(&sup).and_then(|s| s.capa).and_then(|id| cli.capas.get(&id))).map_or(String::new(), |k| k.nombre.clone())
    }

    /// Si la capa de `sup` se puede mover.
    pub fn es_panel_movil(&self, cliente: Cliente, sup: u32) -> bool {
        self.pn.moviles.iter().any(|m| m.cliente == cliente && m.sup == sup)
    }

    /// Donde se ancla la capa de un panel (`base`: lo que usa `colocar_capa` con su zona) y de donde no sale (lo que
    /// dejan las barras en su salida).
    pub fn base_panel(&self, (c, sup): (Cliente, u32)) -> Option<(Rect, Rect)> {
        let cli = self.clientes.get(&c)?;
        let k = cli.capas.get(&cli.superficies.get(&sup)?.capa?)?;
        let i = self.indice_salida(k.salida);
        let (pantalla, area) = (self.rect_salida(i), self.area_de(i));
        let base = match k.actual.zona {
            0 => area,
            z if z > 0 && !k.barra => self.areas_antes.get(&(c, sup)).copied().unwrap_or(area),
            _ => pantalla,
        };
        Some((base, area))
    }

    /// El panel que se puede mover bajo (x, y), el de más arriba (por su capa y por orden de salida).
    pub fn panel_bajo(&self, x: i32, y: i32) -> Option<(Cliente, u32)> {
        let mut mejor: Option<((u32, usize), (Cliente, u32))> = None;
        for m in &self.pn.moviles {
            if self.oculto(m.cliente) {
                continue;
            }
            let Some(cli) = self.clientes.get(&m.cliente) else { continue };
            let Some(r) = rect_de(cli, m.sup) else { continue };
            let Some(pos) = self.capas.iter().position(|&x| x == (m.cliente, m.sup)) else { continue };
            if !r.tiene(x, y) {
                continue;
            }
            let nivel = cli.superficies.get(&m.sup).and_then(|s| s.capa).and_then(|id| cli.capas.get(&id)).map_or(0, |k| k.actual.capa);
            if mejor.is_none_or(|(o, _)| (nivel, pos) > o) {
                mejor = Some(((nivel, pos), (m.cliente, m.sup)));
            }
        }
        mejor.map(|m| m.1)
    }

    /// Con Super y el botón `bit` (0 izquierdo, 1 derecho) recién pulsado: si bajo el ratón hay un panel (y no una
    /// ventana), empieza el gesto. Si empezó.
    pub(super) fn empezar_gesto_panel(&mut self, bit: u8) -> bool {
        if self.bloqueo.is_some() || self.pn.gesto.is_some() || !matches!(bit, 0 | 1) {
            return false;
        }
        let (x, y) = self.cursor;
        // Una ventana (o un emergente) encima gana: con el izquierdo ya la arrastró `raton`; con el derecho, nada.
        if let Some(((c, s), _, _)) = self.bajo(x, y) {
            let cli = &self.clientes[&c];
            if cli.superficies.get(&super::raiz(cli, s)).is_none_or(|su| su.capa.is_none()) {
                return false;
            }
        }
        let Some(panel) = self.panel_bajo(x, y) else {
            let n = self.pn.moviles.len();
            self.pn.decir(alloc::format!("Amiga y un botón en ({}, {}): sin panel debajo ({} se mueven)", x, y, n));
            return false;
        };
        let Some(r) = self.clientes.get(&panel.0).and_then(|cli| rect_de(cli, panel.1)) else { return false };
        let bordes = bordes_en(r, x, y, bit == 1);
        self.super_sola = false;
        self.pn.gesto = Some(Gesto { panel, bordes, boton: 1 << bit, desde: (x, y), inicial: r, ahora: r });
        true
    }

    /// Mientras dura el gesto, en cada evento del ratón (con los botones de ahora): sigue al ratón y, al soltar el botón,
    /// lo acaba. Si había gesto (entonces el ratón no llega a nadie).
    pub(super) fn seguir_gesto_panel(&mut self, botones: u8) -> bool {
        let Some(g) = self.pn.gesto else { return false };
        let min = self.pn.moviles.iter().find(|m| (m.cliente, m.sup) == g.panel).map(|m| m.min);
        let base = self.base_panel(g.panel);
        let (Some(min), Some((base, lim)), true) = (min, base, self.clientes.get(&g.panel.0).and_then(|cli| rect_de(cli, g.panel.1)).is_some()) else {
            // La capa se fue (o dejó de poderse mover) a medias.
            self.cortar_gesto_panel();
            return true;
        };
        let r = rect_gesto(g.inicial, g.bordes, (self.cursor.0 - g.desde.0, self.cursor.1 - g.desde.1), lim, min);
        if r != g.ahora {
            if g.bordes == 0 {
                self.poner_panel(g.panel, base, r, false);
            } else {
                self.poner_guia_panel(Some(r));
            }
            self.pn.gesto = Some(Gesto { ahora: r, ..g });
        }
        if botones & g.boton != 0 {
            return true;
        }
        // Al soltar: el tamaño nuevo, si se redimensionó, y el aviso al programa.
        self.pn.gesto = None;
        self.poner_guia_panel(None);
        let redimensionado = (r.w, r.h) != (g.inicial.w, g.inicial.h);
        if r != g.inicial {
            self.poner_panel(g.panel, base, r, redimensionado);
        }
        let Some(m) = self.pn.moviles.iter().find(|m| (m.cliente, m.sup) == g.panel).cloned() else { return true };
        let nombre = self.nombre_capa(g.panel.0, g.panel.1);
        let rel = Rect { x: r.x - base.x, y: r.y - base.y, w: r.w, h: r.h };
        self.pn.avisos.push(Aviso { cliente: m.cliente, tema: m.tema, sup: m.sup, rect: rel, base: (base.w, base.h), nombre, redimensionado });
        true
    }

    /// Corta el gesto sin avisar (la sesión se bloquea, la capa se va).
    pub fn cortar_gesto_panel(&mut self) {
        self.pn.gesto = None;
        self.poner_guia_panel(None);
    }

    fn poner_guia_panel(&mut self, g: Option<Rect>) {
        if self.pn.guia == g {
            return;
        }
        self.danos.extend(self.pn.guia);
        self.danos.extend(g);
        self.pn.guia = g;
    }

    /// Pone el panel en `r` (en la pantalla), anclado arriba a la izquierda de `base`, como si lo pidiera el programa (en
    /// lo pendiente y en lo actual), y con `tamano`, también su tamaño (lo pintará el programa tras su configure).
    fn poner_panel(&mut self, (c, sup): (Cliente, u32), base: Rect, r: Rect, tamano: bool) {
        let Some(cli) = self.clientes.get_mut(&c) else { return };
        let Some(id) = cli.superficies.get(&sup).and_then(|s| s.capa) else { return };
        let Some(k) = cli.capas.get_mut(&id) else { return };
        for e in [&mut k.pendiente, &mut k.actual] {
            e.anclas = ARRIBA | IZQUIERDA;
            e.margenes = [r.y - base.y, 0, 0, r.x - base.x];
            if tamano {
                e.ancho = r.w.max(1) as u32;
                e.alto = r.h.max(1) as u32;
            }
        }
        // Moviéndose, sin decir en el registro cada sitio por el que pasa.
        let n = self.capas_colocadas.len();
        self.colocar_capa(c, sup);
        self.capas_colocadas.truncate(n);
    }

    /// Un programa se va: sus paneles, sus avisos y su gesto.
    pub(super) fn paneles_adios(&mut self, cliente: Cliente) {
        if self.pn.gesto.is_some_and(|g| g.panel.0 == cliente) {
            self.cortar_gesto_panel();
        }
        self.pn.moviles.retain(|m| m.cliente != cliente);
        self.pn.avisos.retain(|a| a.cliente != cliente);
    }
}
