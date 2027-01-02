//! S50: las tarjetas para elegir tema (Ajustes > Apariencia): una por tema, con una ventana en pequeño pintada con sus
//! colores de verdad y su nombre debajo. La elegida, con su fondo y su borde.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use crate::controles::Contexto;
use crate::grupos::{Medida, SIN_MAX};
use crate::lienzo::{Lienzo, Rect};
use crate::objetos::{atr, Atr, Clase, Valor};
use crate::tema::{self, con_opacidad, mezcla, Estado, Tema};

/// Tarjetas de temas: `OPCIONES` dice los temas, cada uno "nombre;color;modo" (el color de `Tema::del_sistema`, en
/// hexadecimal; el modo, 0 claro o 1 oscuro), y `VALOR` el elegido (-1, ninguno). Pulsar elige; con el foco, las flechas.
pub struct Tarjetas;

const MINI: (i32, i32) = (96, 60);
const ALTO: i32 = 6 + MINI.1 + 6 + 20 + 4;
const PASO: i32 = MINI.0 + 20;

fn temas(attrs: &BTreeMap<Atr, Valor>) -> Vec<(String, u32, bool)> {
    let texto = attrs.get(&atr::OPCIONES).map(Valor::texto).unwrap_or_default();
    texto
        .split('|')
        .filter(|o| !o.is_empty())
        .map(|o| {
            let mut p = o.split(';');
            let nombre = String::from(p.next().unwrap_or(""));
            let color = p.next().and_then(|c| u32::from_str_radix(c, 16).ok()).unwrap_or(0) | 0xff00_0000;
            (nombre, color, p.next() == Some("1"))
        })
        .collect()
}

/// La ventana en pequeño del tema `t` en `r` (de `MINI`): el escritorio, su barra, dos líneas y un botón.
fn miniatura(l: &mut Lienzo, r: Rect, t: &Tema, recto: bool) {
    let v = Rect::new(r.x + 14, r.y + 10, r.w - 28, r.h - 20);
    let titulo = Rect::new(v.x, v.y, v.w, 11);
    let boton = Rect::new(v.x + v.w - 24, v.y + v.h - 11, 18, 7);
    match t.piel {
        Some(p) if p.suave => {
            l.degradado(r, [0; 4], t.de_barra().piel.unwrap_or(p).barra);
            l.redondeado(v, 5, p.linea);
            l.degradado(Rect::new(v.x + 1, v.y + 1, v.w - 2, titulo.h - 1), [4, 4, 0, 0], p.titulo_activo.fondo);
            l.redondeado_esquinas(Rect::new(v.x + 1, v.y + titulo.h + 1, v.w - 2, v.h - titulo.h - 2), [0, 0, 4, 4], t.superficie);
            l.rellenar(Rect::new(v.x + 1, v.y + titulo.h, v.w - 2, 1), p.raya_activa);
            l.degradado(boton, [2; 4], p.hecho);
        }
        Some(p) if p.bisel => {
            p.boton(l, r, false, Estado::default());
            p.barra_titulo(l, Rect::new(v.x, v.y, v.w, titulo.h), 0, true);
            l.rellenar(Rect::new(v.x, v.y + titulo.h, v.w, v.h - titulo.h), p.linea);
            l.rellenar(Rect::new(v.x + 1, v.y + titulo.h, v.w - 2, v.h - titulo.h - 1), t.superficie);
            p.boton(l, boton, true, Estado::default());
        }
        Some(p) => {
            l.rellenar(r, mezcla(p.seleccion, 0xff00_0000, 90));
            l.rellenar(v, p.linea);
            l.degradado(Rect::new(v.x + 1, v.y + 1, v.w - 2, titulo.h - 1), [0; 4], p.titulo_activo.fondo);
            l.rellenar(Rect::new(v.x + 1, v.y + titulo.h + 1, v.w - 2, v.h - titulo.h - 2), t.superficie);
            l.degradado(boton, [1; 4], p.principal);
        }
        None => {
            // De canto redondo, o casi recto si el tema es de esquinas rectas (Terminal).
            let radio = if recto { 2 } else { 6 };
            l.redondeado(r, 4, t.contenedor());
            l.redondeado(v, radio, t.superficie);
            l.redondeado_esquinas(titulo, [radio, radio, 0, 0], t.contenedor_alto());
            l.borde(v, radio, 1, t.variante_contorno);
            l.redondeado(boton, if radio > 2 { 3 } else { 1 }, t.primario);
        }
    }
    l.rellenar(Rect::new(v.x + 7, v.y + 16, 30, 3), t.piel.filter(|p| p.suave).map_or(t.primario, |p| p.raya_activa));
    l.rellenar(Rect::new(v.x + 7, v.y + 22, 44, 3), con_opacidad(t.sobre_superficie, 90));
    l.borde(r, if t.piel.is_some() { 0 } else { 4 }, 1, con_opacidad(0xff00_0000, 70));
}

impl Clase for Tarjetas {
    fn nombre(&self) -> &'static str {
        "tarjetas"
    }

    fn ajustar(&self, a: Atr, valor: Valor, attrs: &BTreeMap<Atr, Valor>) -> Option<Valor> {
        if a != atr::VALOR {
            return Some(valor);
        }
        Some(Valor::Int(valor.int().clamp(-1, temas(attrs).len().max(1) as i64 - 1)))
    }

    fn medida(&self, attrs: &BTreeMap<Atr, Valor>, _ctx: &mut Contexto) -> Medida {
        let n = temas(attrs).len() as i32;
        Medida { min: (n * PASO, ALTO), max: (SIN_MAX, ALTO), peso: 100, arriba: 0 }
    }

    fn dibujar(&self, attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut Contexto, e: Estado) {
        let elegida = attrs.get(&atr::VALOR).map_or(-1, Valor::int);
        let t = ctx.tema;
        for (k, (nombre, color, oscuro)) in temas(attrs).into_iter().enumerate() {
            let c = Rect::new(r.x + k as i32 * PASO, r.y, PASO - 4, ALTO);
            let puesta = k as i64 == elegida;
            if puesta {
                match t.piel {
                    Some(p) if p.suave => {
                        l.redondeado(c, 7, p.raya_activa);
                        l.redondeado(c.dentro(2), 5, t.contenedor_primario);
                    }
                    Some(p) if p.bisel => p.boton(l, c, true, Estado { pulsado: true, ..Estado::default() }),
                    Some(p) => {
                        l.rellenar(c, con_opacidad(p.seleccion, 70));
                        l.borde(c, 0, 2, p.seleccion);
                    }
                    None => {
                        l.redondeado(c, 12, t.contenedor_secundario());
                        l.borde(c, 12, 2, t.primario);
                    }
                }
                if e.anillo {
                    l.borde(c.dentro(3), if t.piel.is_some() { 0 } else { 9 }, 1, t.sobre_superficie);
                }
            }
            miniatura(l, Rect::new(c.x + (c.w - MINI.0) / 2, c.y + 6, MINI.0, MINI.1), &Tema::de_muestra(color, oscuro), tema::estilo(color).tope_radio < 8);
            let tinta = match (puesta, t.piel) {
                (true, None) => t.sobre_contenedor_secundario(),
                (true, Some(p)) if p.suave || p.bisel => t.sobre_contenedor_primario,
                _ => t.sobre_superficie,
            };
            let f = if puesta { &mut ctx.medium } else { &mut ctx.regular };
            let ancho = f.medir(&nombre, 13).ancho;
            f.dibujar(l, c.x + (c.w - ancho) / 2, c.y + 6 + MINI.1 + 20, &nombre, 13, if e.desactivado { tema::apagado(tinta) } else { tinta });
        }
    }

    fn pulsable(&self) -> bool {
        true
    }

    fn usa_teclado(&self) -> bool {
        true
    }

    fn arrastrar(&self, attrs: &BTreeMap<Atr, Valor>, r: Rect, x: i32, _y: i32) -> Vec<(Atr, Valor)> {
        let k = (x - r.x) / PASO;
        if x >= r.x && k < temas(attrs).len() as i32 { alloc::vec![(atr::VALOR, Valor::Int(k as i64))] } else { Vec::new() }
    }

    fn escribir(&self, attrs: &BTreeMap<Atr, Valor>, tecla: crate::teclado::Tecla) -> Vec<(Atr, Valor)> {
        let v = attrs.get(&atr::VALOR).map_or(0, Valor::int);
        match tecla {
            crate::teclado::Tecla::Izquierda => alloc::vec![(atr::VALOR, Valor::Int((v - 1).max(0)))],
            crate::teclado::Tecla::Derecha => alloc::vec![(atr::VALOR, Valor::Int(v + 1))],
            crate::teclado::Tecla::Inicio => alloc::vec![(atr::VALOR, Valor::Int(0))],
            crate::teclado::Tecla::Fin => alloc::vec![(atr::VALOR, Valor::Int(i64::MAX / 2))],
            _ => Vec::new(),
        }
    }
}
