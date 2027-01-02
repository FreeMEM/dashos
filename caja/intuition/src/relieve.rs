//! S50: los relieves de un tema de DashOS que no es plano (Zafiro), para los controles de los programas Amiga que van
//! "como DashOS". Los colores son los de la piel del kit (`kit::piel`): los trae la caja (`caja/pegamento/src/tema.rs`)
//! en `Tokens::relieve`; aquí, cómo se pintan en un lienzo de intuition. Las formas son las mismas que en los programas de
//! DashOS, a la medida de un gadget de 3.x: el borde, un filo claro dentro y el degradado. Todo cabe en el rectángulo del
//! gadget: ninguno se mueve.

use crate::lienzo::{Pinta, Rect};
use crate::tema::{mezcla, trazo};

/// Un degradado de arriba abajo: (sitio de 0 a 255, color).
pub type Paradas = &'static [(u8, u32)];

/// Una barra de título, activa o no.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Barra {
    pub fondo: Paradas,
    pub tinta: u32,
    /// La raya que separa los gadgets y la de abajo, y su luz.
    pub raya: u32,
    pub luz: u32,
}

/// Los colores de los relieves, en ARGB (los que llevan alfa se mezclan con lo de debajo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relieve {
    pub titulo_activo: Barra,
    pub titulo_inactivo: Barra,
    /// La línea de fuera de ventanas y menús.
    pub linea: u32,
    pub boton: Paradas,
    pub boton_hundido: Paradas,
    pub borde_boton: u32,
    pub filo: u32,
    pub tinta_boton: u32,
    /// Una lista o un campo de texto.
    pub hueco: u32,
    pub borde_hueco: u32,
    pub sombra_hueco: u32,
    /// La raya grabada de un grupo y su luz.
    pub raya: u32,
    pub luz: u32,
    /// La marca de una casilla.
    pub acento: u32,
    pub seleccion: u32,
    pub sobre_seleccion: u32,
    /// La barra de menús y su raya de abajo; y un menú desplegado.
    pub barra: Paradas,
    pub raya_barra: u32,
    pub menu: u32,
    /// Por dónde corre el mando de un deslizador o de una barra de desplazamiento.
    pub carril: u32,
    /// Lo hecho de un deslizador; la raya de debajo del título activo (alfa 0: la del
    /// título), y si el título va en medio.
    pub hecho: Paradas,
    pub raya_activa: u32,
    pub centrado: bool,
    /// De bisel duro (Ocho colores): una línea clara arriba y a la izquierda (`filo`) y otra oscura abajo y a la derecha
    /// (`borde_boton`), y todo liso.
    pub bisel: bool,
    /// Los menús, si no van como las ventanas.
    pub menus: Option<Menus>,
}

/// Los colores de los menús de un tema que no los lleva como las ventanas (Ámbar, siempre en oscuro; Ocho colores).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Menus {
    pub barra: Paradas,
    pub raya_barra: u32,
    pub menu: u32,
    pub linea: u32,
    pub raya: u32,
    pub tinta: u32,
    pub seleccion: u32,
    pub sobre_seleccion: u32,
}

impl crate::compositor::Tokens {
    /// Los mismos, para pintar los menús.
    pub(crate) fn de_menus(&self) -> Self {
        let Some((p, m)) = self.relieve.and_then(|p| p.menus.map(|m| (p, m))) else { return *self };
        let relieve = Relieve { barra: m.barra, raya_barra: m.raya_barra, menu: m.menu, linea: m.linea, raya: m.raya, seleccion: m.seleccion, sobre_seleccion: m.sobre_seleccion, ..p };
        Self {
            sobre_superficie: m.tinta,
            contenedor_alto: m.menu,
            contenedor_secundario: m.seleccion,
            sobre_contenedor_secundario: m.sobre_seleccion,
            relieve: Some(relieve),
            ..*self
        }
    }
}

/// El color de un degradado en `en` (de 0 a 255).
fn en(paradas: Paradas, en: u32) -> u32 {
    let Some(&(_, primera)) = paradas.first() else { return 0 };
    let mut antes = (0u32, primera);
    for &(sitio, c) in paradas {
        let sitio = sitio as u32;
        if en <= sitio {
            let largo = sitio - antes.0;
            return if largo == 0 { c } else { mezcla(antes.1, c, (en - antes.0) * 255 / largo) };
        }
        antes = (sitio, c);
    }
    antes.1
}

/// Llena `r` de `c`, con su alfa.
fn tinte(l: &mut dyn Pinta, r: Rect, c: u32) {
    match c >> 24 {
        0 => {}
        255 => l.rellenar(r, c),
        a => {
            let r = r.interseccion(&l.rect());
            for y in r.y0..=r.y1 {
                for x in r.x0..=r.x1 {
                    let debajo = l.pixel(x, y);
                    l.poner(x, y, mezcla(debajo, c, a));
                }
            }
        }
    }
}

/// Un marco de un píxel, sin las cuatro esquinas si son `redondas`.
fn marco(l: &mut dyn Pinta, r: Rect, c: u32, redondas: bool) {
    let e = redondas as i32;
    tinte(l, Rect::nuevo(r.x0 + e, r.y0, r.x1 - e, r.y0), c);
    if r.y1 > r.y0 {
        tinte(l, Rect::nuevo(r.x0 + e, r.y1, r.x1 - e, r.y1), c);
    }
    tinte(l, Rect::nuevo(r.x0, r.y0 + 1, r.x0, r.y1 - 1), c);
    if r.x1 > r.x0 {
        tinte(l, Rect::nuevo(r.x1, r.y0 + 1, r.x1, r.y1 - 1), c);
    }
}

pub(crate) fn degradado(l: &mut dyn Pinta, r: Rect, paradas: Paradas) {
    let alto = (r.y1 as i64 - r.y0 as i64).max(1);
    let v = r.interseccion(&l.rect());
    for y in v.y0..=v.y1 {
        l.rellenar(Rect::nuevo(v.x0, y, v.x1, y), en(paradas, ((y as i64 - r.y0 as i64) * 255 / alto) as u32));
    }
}

fn dentro(r: Rect, n: i32) -> Rect {
    Rect::nuevo(r.x0.saturating_add(n), r.y0.saturating_add(n), r.x1.saturating_sub(n), r.y1.saturating_sub(n))
}

impl Relieve {
    /// Un botón; hundido si está pulsado. Devuelve el color de su texto.
    pub(crate) fn boton(&self, l: &mut dyn Pinta, r: Rect, pulsado: bool) -> u32 {
        let d = dentro(r, 1);
        if d.vacio() {
            l.rellenar(r, self.borde_boton);
            return self.tinta_boton;
        }
        if self.bisel {
            degradado(l, r, if pulsado { self.boton_hundido } else { self.boton });
            self.canto(l, r, pulsado);
            return self.tinta_boton;
        }
        marco(l, r, self.borde_boton, true);
        degradado(l, d, if pulsado { self.boton_hundido } else { self.boton });
        // El filo, si cabe algo dentro de él.
        if !pulsado && d.y1 - d.y0 >= 4 && d.x1 - d.x0 >= 4 {
            marco(l, d, self.filo, false);
        }
        self.tinta_boton
    }

    /// Un hueco hundido de fondo `fondo`; `borde`: el suyo o el del foco.
    pub(crate) fn hueco(&self, l: &mut dyn Pinta, r: Rect, fondo: u32, borde: u32) {
        l.rellenar(r, fondo);
        if self.bisel && borde == self.borde_hueco {
            self.canto(l, r, true);
            return;
        }
        let d = dentro(r, 1);
        if !d.vacio() {
            tinte(l, Rect::nuevo(d.x0, d.y0, d.x1, d.y0), self.sombra_hueco);
            tinte(l, Rect::nuevo(d.x0, d.y0 + 1, d.x0, d.y1), self.sombra_hueco);
        }
        marco(l, r, borde, false);
    }

    /// El canto de un punto del bisel duro, en relieve o hundido.
    fn canto(&self, l: &mut dyn Pinta, r: Rect, hundido: bool) {
        let (a, b) = if hundido { (self.borde_boton, self.filo) } else { (self.filo, self.borde_boton) };
        tinte(l, Rect::nuevo(r.x0, r.y1, r.x1, r.y1), b);
        tinte(l, Rect::nuevo(r.x1, r.y0, r.x1, r.y1 - 1), b);
        tinte(l, Rect::nuevo(r.x0, r.y0, r.x1 - 1, r.y0), a);
        tinte(l, Rect::nuevo(r.x0, r.y0 + 1, r.x0, r.y1 - 1), a);
    }

    /// Una barra de desplazamiento o un deslizador: el carril y el mando.
    pub(crate) fn barra_de(&self, l: &mut dyn Pinta, pista: Rect, mando: Rect) {
        if self.bisel {
            // El carril, del color de lo elegido; el mando, una placa clara.
            l.rellenar(pista, self.seleccion);
            self.canto(l, pista, true);
            l.rellenar(mando, self.borde_boton);
            if !dentro(mando, 1).vacio() {
                l.rellenar(dentro(mando, 1), self.filo);
            }
            return;
        }
        l.rellenar(pista, self.carril);
        marco(l, pista, self.borde_hueco, false);
        self.boton(l, mando, false);
    }

    /// El marco de un grupo (`DrawBevelBox`): la raya y su luz, en los dos píxeles del borde. Hundido, al revés.
    pub(crate) fn grupo(&self, l: &mut dyn Pinta, r: Rect, hundido: bool, cresta: bool) {
        if cresta {
            marco(l, Rect::nuevo(r.x0 + 1, r.y0 + 1, r.x1, r.y1), self.luz, false);
            marco(l, Rect::nuevo(r.x0, r.y0, r.x1 - 1, r.y1 - 1), self.raya, false);
            return;
        }
        let (a, b) = if hundido { (self.raya, self.luz) } else { (self.luz, self.raya) };
        tinte(l, Rect::nuevo(r.x0, r.y1, r.x1, r.y1), b);
        tinte(l, Rect::nuevo(r.x1, r.y0, r.x1, r.y1 - 1), b);
        tinte(l, Rect::nuevo(r.x0, r.y0, r.x1 - 1, r.y0), a);
        tinte(l, Rect::nuevo(r.x0, r.y0 + 1, r.x0, r.y1 - 1), a);
    }

    /// Un botón de opción (en octavos, su centro): un círculo en relieve y, elegido, su punto.
    pub(crate) fn opcion(&self, l: &mut dyn Pinta, (cx, cy): (i64, i64), elegido: bool) {
        use crate::tema::{Forma, forma};
        forma(l, Forma::circulo(cx, cy, 36), None, self.borde_boton);
        forma(l, Forma::circulo(cx, cy, 28), None, en(self.boton, 60));
        if elegido {
            forma(l, Forma::circulo(cx, cy, 15), None, self.acento);
        }
    }

    /// La barra de título de una ventana de `an` por `ba`, con sus gadgets; `cerrar` y `fondo`: lo que ocupan, si los hay.
    pub(crate) fn titulo(&self, l: &mut dyn Pinta, an: i32, ba: i32, activa: bool, cerrar: Option<i32>, fondo: Option<i32>) -> u32 {
        let b = if activa { &self.titulo_activo } else { &self.titulo_inactivo };
        degradado(l, Rect::nuevo(0, 0, an - 1, ba - 2), b.fondo);
        l.rellenar(Rect::nuevo(0, ba - 1, an - 1, ba - 1), if activa && self.raya_activa >> 24 != 0 { self.raya_activa } else { b.raya });
        if self.bisel {
            tinte(l, Rect::nuevo(0, 0, an - 1, 0), b.luz);
            tinte(l, Rect::nuevo(0, 0, 0, ba - 2), b.luz);
        }
        let corte = |l: &mut dyn Pinta, x: i32| {
            tinte(l, Rect::nuevo(x, 0, x, ba - 2), b.raya);
            tinte(l, Rect::nuevo(x + 1, 0, x + 1, ba - 2), b.luz);
        };
        // Cerrar, un cuadrado lleno; al fondo, dos que se tapan. Del lado que deje la barra.
        let lado = ((ba - 1) * 2 / 5).clamp(3, 8);
        let y = (ba - 1 - lado) / 2;
        if let Some(w) = cerrar {
            corte(l, w - 1);
            let x = (w - 1 - lado) / 2;
            l.rellenar(Rect::nuevo(x, y, x + lado - 1, y + lado - 1), if self.bisel { self.borde_boton } else { b.tinta });
            if self.bisel && lado > 2 {
                l.rellenar(Rect::nuevo(x + 1, y + 1, x + lado - 2, y + lado - 2), 0xffff_ffff);
            }
        }
        if let Some(w) = fondo {
            corte(l, an - w);
            let x = an - w + (w - lado - 2) / 2;
            if self.bisel && lado > 2 {
                // Dos ventanas que se tapan: la de atrás, gris; la de delante, blanca.
                for (x, y, c) in [(x, y - 1, 0xffaf_afaf), (x + 3, y + 2, 0xffff_ffff)] {
                    l.rellenar(Rect::nuevo(x, y, x + lado - 1, y + lado - 1), self.borde_boton);
                    l.rellenar(Rect::nuevo(x + 1, y + 1, x + lado - 2, y + lado - 2), c);
                }
                return b.tinta;
            }
            marco(l, Rect::nuevo(x, y - 1, x + lado - 1, y + lado - 2), b.tinta, false);
            l.rellenar(Rect::nuevo(x + 3, y + 2, x + lado + 2, y + lado + 1), b.tinta);
        }
        b.tinta
    }

    /// La marca de una casilla en `q`.
    pub(crate) fn marca(&self, l: &mut dyn Pinta, q: Rect) {
        let (x, y, n) = (q.x0 as i64 * 8, q.y0 as i64 * 8, (q.x1 as i64 - q.x0 as i64 + 1) * 8);
        let p = [(x + n * 24 / 100, y + n * 50 / 100), (x + n * 42 / 100, y + n * 70 / 100), (x + n * 76 / 100, y + n * 30 / 100)];
        trazo(l, p[0], p[1], 14, self.acento);
        trazo(l, p[1], p[2], 14, self.acento);
    }
}
