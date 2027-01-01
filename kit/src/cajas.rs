//! S55: las cajas que faltaban para que una ventana se adapte a su tamaño, como en MUI, GTK o Material 3: un grupo que se
//! desplaza (`Desplazable`, el `Scrollgroup` de MUI o el `ScrolledWindow` de GTK) y un grupo con marco y título
//! (`Recuadro`, el `Group` con `Frame` de MUI o la tarjeta con contorno de Material 3). Se ponen en el árbol con
//! `Hijo::Desplazar` y `Hijo::Recuadro`; la fila que baja de línea lo que no cabe es `Hijo::Flujo` (sin objeto).
//!
//! Escrito desde lo que describe la documentación pública de MUI, GTK y Material 3, no desde su código.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::controles::Contexto;
use crate::grupos::{Medida, BARRA};
use crate::lienzo::{Lienzo, Rect};
use crate::objetos::{atr, Atr, Clase, Valor};
use crate::tema::{self, Estado};

/// Lo que mide lo de dentro de un grupo que se desplaza, y lo que se ve de ello (sin las barras). Los pone `Interfaz`
/// al colocar.
pub const CONTENIDO_ANCHO: Atr = 100;
pub const CONTENIDO_ALTO: Atr = 101;
pub const VISTA_ANCHO: Atr = 102;
pub const VISTA_ALTO: Atr = 103;

/// Lo menos que mide el agarre de una barra.
const AGARRE_MIN: i32 = 24;

fn int(attrs: &BTreeMap<Atr, Valor>, a: Atr) -> i32 {
    attrs.get(&a).map_or(0, Valor::int) as i32
}

/// Una barra de desplazamiento: dónde va el agarre (desde, largo) en un carril de `carril` para una vista de `vista`
/// sobre un contenido de `contenido`, desplazado `d`.
pub(crate) fn agarre(carril: i32, vista: i32, contenido: i32, d: i32) -> (i32, i32) {
    if contenido <= vista || contenido <= 0 {
        return (0, carril);
    }
    let largo = (carril as i64 * vista as i64 / contenido as i64) as i32;
    let largo = largo.clamp(AGARRE_MIN.min(carril), carril);
    let recorrido = carril - largo;
    let desde = (recorrido as i64 * d as i64 / (contenido - vista).max(1) as i64) as i32;
    (desde.clamp(0, recorrido), largo)
}

/// Lo desplazado que corresponde a poner el centro del agarre en `p` del carril.
pub(crate) fn desde_agarre(carril: i32, vista: i32, contenido: i32, p: i32) -> i32 {
    let (_, largo) = agarre(carril, vista, contenido, 0);
    let recorrido = (carril - largo).max(1);
    let desde = (p - largo / 2).clamp(0, recorrido);
    (desde as i64 * (contenido - vista).max(0) as i64 / recorrido as i64) as i32
}

/// Un grupo que se desplaza. Su sitio es todo el grupo; lo de dentro lo pintan sus hijos, recortados a la vista. Él
/// pinta las barras (cuando lo de dentro no cabe): un agarre redondeado de 6, del color del texto al 38 % (al 60 % con
/// el ratón encima o arrastrándolo), dentro de una franja de `grupos::BARRA` que no tapa nada. La rueda lo mueve (si lo
/// de debajo no se mueve con ella), y también arrastrar el agarre o pulsar en su carril. `DESPLAZADO` y
/// `DESPLAZADO_X` dicen cuánto; `EJES`, en qué sentidos (1 a lo alto, de serie; 2 a lo ancho; 3 los dos); `MINIMO`, lo
/// que pide en esos sentidos (`grupos::MIN_VISTA` de serie; menos si lo de dentro no llega).
pub struct Desplazable;

impl Desplazable {
    /// Las barras que tiene ahora: (a lo alto, a lo ancho), con su carril.
    fn barras(attrs: &BTreeMap<Atr, Valor>, r: Rect) -> (Option<Rect>, Option<Rect>) {
        let (cw, ch, vw, vh) = (int(attrs, CONTENIDO_ANCHO), int(attrs, CONTENIDO_ALTO), int(attrs, VISTA_ANCHO), int(attrs, VISTA_ALTO));
        let v = (ch > vh && vh > 0).then(|| Rect::new(r.x + vw, r.y, BARRA, vh));
        let h = (cw > vw && vw > 0).then(|| Rect::new(r.x, r.y + vh, vw, BARRA));
        (v, h)
    }

    /// Cuánto se mueve con un paso de la rueda: tres líneas de texto, como en GTK.
    fn paso() -> i32 {
        3 * crate::controles::alto_de_linea(16).min(tema::medidas().fila)
    }
}

impl Clase for Desplazable {
    fn nombre(&self) -> &'static str {
        "desplazable"
    }

    fn ajustar(&self, a: Atr, valor: Valor, attrs: &BTreeMap<Atr, Valor>) -> Option<Valor> {
        // Lo desplazado no sale de lo que se puede (si ya se sabe lo que mide).
        let tope = |c: Atr, v: Atr| (attrs.contains_key(&c)).then(|| (int(attrs, c) - int(attrs, v)).max(0) as i64);
        match a {
            atr::DESPLAZADO => Some(Valor::Int(valor.int().clamp(0, tope(CONTENIDO_ALTO, VISTA_ALTO).unwrap_or(i64::MAX / 4)))),
            atr::DESPLAZADO_X => Some(Valor::Int(valor.int().clamp(0, tope(CONTENIDO_ANCHO, VISTA_ANCHO).unwrap_or(i64::MAX / 4)))),
            _ => Some(valor),
        }
    }

    fn dibujar(&self, attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut Contexto, e: Estado) {
        let t = &ctx.tema;
        let (v, h) = Self::barras(attrs, r);
        let fuerte = e.encima || e.pulsado;
        let color = tema::con_opacidad(t.sobre_superficie, if fuerte { 153 } else { 97 });
        // S50: con piel, la barra entera: su carril y el agarre en relieve.
        if let Some(p) = t.piel {
            if let Some(c) = v {
                let (desde, largo) = agarre(c.h, int(attrs, VISTA_ALTO), int(attrs, CONTENIDO_ALTO), int(attrs, atr::DESPLAZADO));
                p.barra_de_lado(l, c, desde, largo, fuerte);
            }
            if let Some(c) = h {
                let (desde, largo) = agarre(c.w, int(attrs, VISTA_ANCHO), int(attrs, CONTENIDO_ANCHO), int(attrs, atr::DESPLAZADO_X));
                p.barra_de_lado(l, c, desde, largo, fuerte);
            }
            return;
        }
        if let Some(c) = v {
            let (desde, largo) = agarre(c.h - 4, int(attrs, VISTA_ALTO), int(attrs, CONTENIDO_ALTO), int(attrs, atr::DESPLAZADO));
            l.redondeado(Rect::new(c.x + (c.w - 6) / 2 + 1, c.y + 2 + desde, 6, largo), 3, color);
        }
        if let Some(c) = h {
            let (desde, largo) = agarre(c.w - 4, int(attrs, VISTA_ANCHO), int(attrs, CONTENIDO_ANCHO), int(attrs, atr::DESPLAZADO_X));
            l.redondeado(Rect::new(c.x + 2 + desde, c.y + (c.h - 6) / 2 + 1, largo, 6), 3, color);
        }
    }

    fn halo(&self) -> i32 {
        0
    }

    fn pulsable(&self) -> bool {
        true
    }

    fn contiene(&self, attrs: &BTreeMap<Atr, Valor>, r: Rect, x: i32, y: i32) -> bool {
        let (v, h) = Self::barras(attrs, r);
        v.is_some_and(|c| c.contiene(x, y)) || h.is_some_and(|c| c.contiene(x, y))
    }

    fn rueda(&self, attrs: &BTreeMap<Atr, Valor>, pasos: i32) -> Vec<(Atr, Valor)> {
        // A lo alto si puede; si no (solo a lo ancho), a lo ancho.
        let (a, c, v) = if int(attrs, CONTENIDO_ALTO) > int(attrs, VISTA_ALTO) {
            (atr::DESPLAZADO, CONTENIDO_ALTO, VISTA_ALTO)
        } else {
            (atr::DESPLAZADO_X, CONTENIDO_ANCHO, VISTA_ANCHO)
        };
        let antes = int(attrs, a);
        let nuevo = (antes + pasos * Self::paso()).clamp(0, (int(attrs, c) - int(attrs, v)).max(0));
        if nuevo == antes { Vec::new() } else { alloc::vec![(a, Valor::Int(nuevo as i64))] }
    }

    fn arrastrar(&self, attrs: &BTreeMap<Atr, Valor>, r: Rect, x: i32, y: i32) -> Vec<(Atr, Valor)> {
        let (v, h) = Self::barras(attrs, r);
        // La barra que se pulsó: la de abajo si se está en su franja, si no la de la derecha.
        if let Some(c) = h.filter(|c| y >= c.y || v.is_none()) {
            let d = desde_agarre(c.w - 4, int(attrs, VISTA_ANCHO), int(attrs, CONTENIDO_ANCHO), x - c.x - 2);
            return alloc::vec![(atr::DESPLAZADO_X, Valor::Int(d as i64))];
        }
        if let Some(c) = v {
            let d = desde_agarre(c.h - 4, int(attrs, VISTA_ALTO), int(attrs, CONTENIDO_ALTO), y - c.y - 2);
            return alloc::vec![(atr::DESPLAZADO, Valor::Int(d as i64))];
        }
        Vec::new()
    }
}

/// Un grupo con marco y título (`Hijo::Recuadro`): la tarjeta con contorno de Material 3 (contorno de 1 del color de
/// la variante del contorno, esquinas de 12) y, arriba a la izquierda, su `TEXTO` como título (title small: 14,
/// medium, en el primario). Sin título, solo el marco. Lo de dentro va con el relleno de las medidas (el margen).
pub struct Recuadro;

impl Recuadro {
    /// Lo que deja el título por arriba (además del relleno): su línea y 4 de aire; sin título, nada.
    pub fn arriba(attrs: &BTreeMap<Atr, Valor>) -> i32 {
        if attrs.get(&atr::TEXTO).is_some_and(|t| !t.texto().is_empty()) { crate::controles::alto_de_linea(14) + 4 } else { 0 }
    }

    /// El relleno de dentro: el margen de las medidas (16 con Material 3, 12 compactas).
    pub fn relleno() -> i32 {
        tema::medidas().margen
    }
}

impl Clase for Recuadro {
    fn nombre(&self) -> &'static str {
        "recuadro"
    }

    /// Lo que pide el título: su ancho con el relleno a los lados (de alto, lo de `arriba`).
    fn medida(&self, attrs: &BTreeMap<Atr, Valor>, ctx: &mut Contexto) -> Medida {
        let titulo = attrs.get(&atr::TEXTO).map(Valor::texto).unwrap_or_default();
        let w = if titulo.is_empty() { 0 } else { ctx.medium.medir(&titulo, 14).ancho + 2 * Self::relleno() };
        Medida::fija(w, Self::arriba(attrs))
    }

    fn dibujar(&self, attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut Contexto, e: Estado) {
        let t = &ctx.tema;
        let radio = 12;
        match t.piel {
            Some(p) => p.grupo(l, r),
            None => l.borde(r, radio, 1, t.variante_contorno),
        }
        let (color_titulo, sombra) = t.piel.map_or((t.primario, None), |p| p.tintas_de_grupo());
        let titulo = attrs.get(&atr::TEXTO).map(Valor::texto).unwrap_or_default();
        if !titulo.is_empty() {
            let m = ctx.medium.medir(&titulo, 14);
            let p = Self::relleno();
            let base = r.y + p + (crate::controles::alto_de_linea(14) - m.alto()) / 2 + m.sube;
            let tinta = if e.desactivado { tema::apagado(color_titulo) } else { color_titulo };
            l.recortar(r.dentro(1));
            if let (Some(c), false) = (sombra, e.desactivado) {
                ctx.medium.dibujar(l, r.x + p + 1, base + 1, &titulo, 14, c);
            }
            ctx.medium.dibujar(l, r.x + p, base, &titulo, 14, tinta);
            l.soltar_recorte();
        }
    }

    fn halo(&self) -> i32 {
        0
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_agarre() {
        // Todo cabe: el agarre es todo el carril.
        assert_eq!(agarre(100, 200, 200, 0), (0, 100));
        // La mitad a la vista: medio carril; al final, pegado abajo.
        assert_eq!(agarre(100, 200, 400, 0), (0, 50));
        assert_eq!(agarre(100, 200, 400, 200), (50, 50));
        // Muy largo: no baja del mínimo.
        assert_eq!(agarre(100, 10, 100_000, 0).1, AGARRE_MIN);
        // Ir y volver: el centro del agarre en su sitio da lo desplazado.
        assert_eq!(desde_agarre(100, 200, 400, 25 + 50), 200);
        assert_eq!(desde_agarre(100, 200, 400, 0), 0);
    }
}
