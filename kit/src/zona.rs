//! Una zona de dibujo (el `mui_canvas` de Dash: lo que es un `Area` de MUI con su `MUIM_Draw`). El programa pinta en
//! sus píxeles (ARGB, del tamaño de la zona) y la zona los enseña tal cual; lo que hace el ratón y el teclado sobre ella
//! queda en su `Estado` y se avisa con `atr::ENTRADA` (clic, rueda, tecla), `atr::MOVIMIENTO` (el puntero se mueve
//! encima o sale) y `atr::ARRASTRE` (se mueve con el botón pulsado, y al soltarlo). Para Tachyon en el escritorio y en DashOS (Dash 3.0, E12a).

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::grupos::{Medida, SIN_MAX};
use crate::lienzo::{Lienzo, Rect};
use crate::objetos::{atr, Atr, Clase, Valor};
use crate::tema::Estado as EstadoVisual;

/// Lo último que pasó en la zona (`Estado::que`).
pub const NADA: i32 = 0;
pub const PULSA: i32 = 1;
pub const SUELTA: i32 = 2;
pub const ARRASTRA: i32 = 3;
pub const RUEDA: i32 = 4;
pub const TECLA: i32 = 5;

/// Lo que comparten la zona y quien pinta en ella.
#[derive(Default)]
pub struct Estado {
    /// Los píxeles (ARGB opacos), `ancho` × `alto`, por filas.
    pub px: Vec<u32>,
    pub ancho: i32,
    pub alto: i32,
    /// Dónde quedó la zona en la ventana (lo último que se dibujó).
    pub sitio: Rect,
    /// Lo último que pasó: `PULSA`, `SUELTA`, `ARRASTRA`, `RUEDA` o `TECLA`.
    pub que: i32,
    /// Dónde fue el último clic o la rueda, desde la esquina de la zona.
    pub x: i32,
    pub y: i32,
    /// Dónde está el puntero ahora (desde la esquina de la zona) y si está encima.
    pub puntero_x: i32,
    pub puntero_y: i32,
    pub dentro: bool,
    pub pulsado: bool,
    /// El último arrastre (como `mui_canvas_drag`): 1 moviéndose con el botón pulsado, 2 soltado, 0 un clic sin mover.
    pub arrastre: i32,
    /// La rueda: +1 arriba, -1 abajo (como `mui_canvas_wheel`).
    pub rueda: i32,
    /// La última tecla: su código de Linux (evdev), si se pulsó o se soltó, la letra que da (o '\0') y los
    /// modificadores (`teclado::MAYUS`, `ALT`, `CTRL`...).
    pub tecla: u32,
    pub tecla_pulsada: bool,
    pub letra: char,
    pub modificadores: u32,
    /// Toma el tabulador (Tab y Mayúsculas+Tab son teclas suyas, no pasan el foco).
    pub toma_tab: bool,
    /// De tamaño fijo, el mínimo (una imagen de MUI): no crece con su grupo.
    pub fija: bool,
    /// En crudo (`dash_ui_canvas_raw` de kit-c, para SDL sobre kit-c): cada tecla es un evento al pulsarla y al
    /// soltarla (también Mayúsculas, Ctrl, Alt...), Tab siempre es suyo y los tres botones del ratón cuentan (`boton`).
    pub cruda: bool,
    /// El botón del último pulsar o soltar: 1 izquierdo, 2 derecho, 3 medio (0 si aún ninguno).
    pub boton: i32,
}

impl Estado {
    /// Los píxeles a la medida de la zona (los de antes se pierden si cambia): para pintar en ellos.
    pub fn a_medida(&mut self) -> (&mut [u32], i32, i32) {
        let (w, h) = (self.sitio.w.max(1), self.sitio.h.max(1));
        if w != self.ancho || h != self.alto {
            self.ancho = w;
            self.alto = h;
            self.px = alloc::vec![0xff00_0000; (w * h) as usize];
        }
        (&mut self.px, w, h)
    }

    /// En crudo, el botón `boton` (2 derecho, 3 medio: el izquierdo va por el kit, como siempre) se pulsó o se soltó
    /// en (x, y) desde la esquina de la zona. Devuelve si es un evento (`atr::ENTRADA`): solo en crudo.
    pub fn boton_crudo(&mut self, boton: i32, pulsado: bool, x: i32, y: i32) -> bool {
        if !self.cruda {
            return false;
        }
        self.que = if pulsado { PULSA } else { SUELTA };
        self.boton = boton;
        (self.x, self.y, self.puntero_x, self.puntero_y) = (x, y, x, y);
        self.rueda = 0;
        true
    }
}

pub struct Zona {
    pub estado: Rc<RefCell<Estado>>,
    /// Lo mínimo que mide.
    pub minimo: (i32, i32),
}

impl Zona {
    pub fn new(ancho: i32, alto: i32) -> Self {
        Self { estado: Rc::new(RefCell::new(Estado::default())), minimo: (ancho.max(1), alto.max(1)) }
    }
}

fn siguiente(attrs: &BTreeMap<Atr, Valor>, a: Atr) -> Valor {
    Valor::Int(attrs.get(&a).map_or(0, Valor::int).wrapping_add(1))
}

impl Clase for Zona {
    fn nombre(&self) -> &'static str {
        "zona"
    }

    fn medida(&self, _attrs: &BTreeMap<Atr, Valor>, _ctx: &mut crate::controles::Contexto) -> Medida {
        let max = if self.estado.borrow().fija { self.minimo } else { (SIN_MAX, SIN_MAX) };
        Medida { min: self.minimo, max, peso: 100, arriba: 0 }
    }

    fn dibujar(&self, _attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut crate::controles::Contexto, _e: EstadoVisual) {
        let mut e = self.estado.borrow_mut();
        e.sitio = r;
        l.recortar(r);
        let c = l.recorte();
        if e.ancho != r.w || e.alto != r.h {
            // (aún sin pintar a esta medida: el fondo; el programa pinta cuando se le avisa del tamaño nuevo)
            l.borrar(r, ctx.tema.superficie);
        }
        let (w, h) = (e.ancho.min(r.w), e.alto.min(r.h));
        for y in c.y.max(r.y)..(c.y + c.h).min(r.y + h) {
            let x0 = c.x.max(r.x);
            let x1 = (c.x + c.w).min(r.x + w);
            if x1 <= x0 {
                break;
            }
            let src = ((y - r.y) * e.ancho + (x0 - r.x)) as usize;
            let dst = y as usize * l.linea + x0 as usize;
            let n = (x1 - x0) as usize;
            // (lo transparente deja ver la superficie: los iconos de un botón con imagen de Dash, E12)
            for (d, &p) in l.px[dst..dst + n].iter_mut().zip(&e.px[src..src + n]) {
                *d = crate::imagen::sobre(p, ctx.tema.superficie);
            }
        }
        l.soltar_recorte();
    }

    fn pulsable(&self) -> bool {
        true
    }

    /// (pinta solo dentro de su sitio)
    fn halo(&self) -> i32 {
        0
    }

    /// (cada píxel, encima de la superficie: lo transparente deja ver su color)
    fn opaco(&self) -> bool {
        true
    }

    fn usa_teclado(&self) -> bool {
        true
    }

    fn rueda(&self, attrs: &BTreeMap<Atr, Valor>, pasos: i32) -> Vec<(Atr, Valor)> {
        let mut e = self.estado.borrow_mut();
        e.que = RUEDA;
        e.rueda = if pasos > 0 { -1 } else { 1 };
        (e.x, e.y) = (e.puntero_x, e.puntero_y);
        alloc::vec![(atr::ENTRADA, siguiente(attrs, atr::ENTRADA))]
    }

    fn arrastrar(&self, attrs: &BTreeMap<Atr, Valor>, r: Rect, x: i32, y: i32) -> Vec<(Atr, Valor)> {
        let mut e = self.estado.borrow_mut();
        let pulsa = !e.pulsado;
        e.pulsado = true;
        e.que = if pulsa { PULSA } else { ARRASTRA };
        e.arrastre = if pulsa { 0 } else { 1 };
        if pulsa {
            e.boton = 1;
        }
        (e.x, e.y, e.puntero_x, e.puntero_y) = (x - r.x, y - r.y, x - r.x, y - r.y);
        e.rueda = 0;
        let avisos: &[Atr] = if pulsa { &[atr::ENTRADA] } else { &[atr::MOVIMIENTO, atr::ARRASTRE] };
        avisos.iter().map(|&a| (a, siguiente(attrs, a))).collect()
    }

    fn clic(&self, attrs: &BTreeMap<Atr, Valor>) -> Vec<(Atr, Valor)> {
        self.soltar(attrs)
    }

    fn puntero(&self, attrs: &BTreeMap<Atr, Valor>, r: Rect, x: i32, y: i32) -> Vec<(Atr, Valor)> {
        let mut e = self.estado.borrow_mut();
        let dentro = r.contiene(x, y);
        let (px, py) = (x - r.x, y - r.y);
        if dentro == e.dentro && (!dentro || (px, py) == (e.puntero_x, e.puntero_y)) {
            return Vec::new();
        }
        e.dentro = dentro;
        (e.puntero_x, e.puntero_y) = (px, py);
        alloc::vec![(atr::MOVIMIENTO, siguiente(attrs, atr::MOVIMIENTO))]
    }

    fn soltado_fuera(&self, attrs: &BTreeMap<Atr, Valor>) -> Vec<(Atr, Valor)> {
        self.soltar(attrs)
    }

    fn tecla_cruda(&self, attrs: &BTreeMap<Atr, Valor>, codigo: u32, pulsada: bool, letra: Option<char>, mods: u32) -> Option<Vec<(Atr, Valor)>> {
        let mut e = self.estado.borrow_mut();
        // (Tab pasa el foco, salvo si la zona lo toma o va en crudo)
        if codigo == 15 && !e.toma_tab && !e.cruda {
            return None;
        }
        // En crudo, cada tecla al pulsarla y al soltarla, modificadores incluidos (SDL lleva el estado de cada una).
        if e.cruda {
            e.que = TECLA;
            e.tecla = codigo;
            e.tecla_pulsada = pulsada;
            e.letra = if pulsada { letra.unwrap_or('\0') } else { '\0' };
            e.modificadores = mods;
            e.rueda = 0;
            return Some(alloc::vec![(atr::ENTRADA, siguiente(attrs, atr::ENTRADA))]);
        }
        // (soltar una tecla, o pulsar solo un modificador, no es un evento: va con la tecla siguiente, como en MUI)
        if !pulsada || matches!(codigo, 29 | 42 | 54 | 56 | 58 | 97 | 100 | 125 | 126) {
            if codigo == e.tecla {
                e.tecla_pulsada = pulsada;
            }
            return Some(Vec::new());
        }
        e.que = TECLA;
        e.tecla = codigo;
        e.tecla_pulsada = pulsada;
        e.letra = letra.unwrap_or('\0');
        e.modificadores = mods;
        e.rueda = 0;
        Some(alloc::vec![(atr::ENTRADA, siguiente(attrs, atr::ENTRADA))])
    }
}

impl Zona {
    fn soltar(&self, attrs: &BTreeMap<Atr, Valor>) -> Vec<(Atr, Valor)> {
        let mut e = self.estado.borrow_mut();
        if !e.pulsado {
            return Vec::new();
        }
        e.pulsado = false;
        e.que = SUELTA;
        e.boton = 1;
        e.rueda = 0;
        let mut avisos = alloc::vec![(atr::ENTRADA, siguiente(attrs, atr::ENTRADA))];
        if e.arrastre == 1 {
            e.arrastre = 2;
            avisos.push((atr::ARRASTRE, siguiente(attrs, atr::ARRASTRE)));
        }
        avisos
    }
}

#[cfg(test)]
mod pruebas {
    extern crate std;
    use super::*;
    use crate::controles::{Hijo, Interfaz};
    use crate::objetos::Arbol;
    use crate::tema::Tema;
    use alloc::vec;

    /// Una zona con un botón debajo: se pinta lo suyo, y el clic, el movimiento, la rueda y las teclas llegan a su
    /// estado y a sus contadores.
    #[test]
    fn zona_pinta_y_escucha() {
        let mut a = Arbol::new();
        let zona = Zona::new(100, 60);
        let estado = zona.estado.clone();
        let z = a.crear(zona, &[]);
        let b = a.crear(crate::controles::Boton, &[(atr::TEXTO, Valor::Texto("Vale".into()))]);
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(z), Hijo::Obj(b)]), Tema::CLARO);
        let (w, h) = (300, 200);
        let mut px = vec![0u32; (w * h) as usize];
        i.colocar(Rect::new(0, 0, w, h));
        let r = i.sitios[&z];
        assert!(r.w >= 100 && r.h >= 60);
        // el programa pinta: rojo, con un píxel azul en (3, 2)
        {
            let mut e = estado.borrow_mut();
            e.sitio = r;
            let (p, pw, _) = e.a_medida();
            p.fill(0xffff_0000);
            p[(2 * pw + 3) as usize] = 0xff00_00ff;
        }
        i.dibujar(&mut Lienzo::new(&mut px, w, h, w as usize));
        assert_eq!(px[((r.y + 2) * w + r.x + 3) as usize], 0xff00_00ff);
        assert_eq!(px[((r.y + 1) * w + r.x + 1) as usize], 0xffff_0000);
        // el puntero entra y se mueve
        i.raton(r.x + 10, r.y + 5, false);
        assert!(estado.borrow().dentro);
        assert_eq!((estado.borrow().puntero_x, estado.borrow().puntero_y), (10, 5));
        let mov = i.arbol.leer(z, atr::MOVIMIENTO).map_or(0, Valor::int);
        assert!(mov >= 1);
        // un clic: pulsa y suelta, cada uno con su entrada
        i.raton(r.x + 20, r.y + 7, true);
        assert_eq!(estado.borrow().que, PULSA);
        assert_eq!((estado.borrow().x, estado.borrow().y), (20, 7));
        let ent = i.arbol.leer(z, atr::ENTRADA).map_or(0, Valor::int);
        i.raton(r.x + 20, r.y + 7, false);
        assert_eq!(estado.borrow().que, SUELTA);
        assert_eq!(i.arbol.leer(z, atr::ENTRADA).map_or(0, Valor::int), ent + 1);
        // la rueda, donde está el puntero
        i.rueda(r.x + 20, r.y + 7, 1);
        assert_eq!((estado.borrow().que, estado.borrow().rueda), (RUEDA, -1));
        // con el foco (el clic se lo dio), las teclas tal cual: Mayúsculas y la a
        i.tecla(42, true);
        i.tecla(30, true);
        {
            let e = estado.borrow();
            assert_eq!((e.que, e.tecla, e.tecla_pulsada, e.letra), (TECLA, 30, true, 'A'));
            assert_eq!(e.modificadores & crate::teclado::MAYUS, crate::teclado::MAYUS);
        }
        let ent = i.arbol.leer(z, atr::ENTRADA).map_or(0, Valor::int);
        i.tecla(30, false);
        assert!(!estado.borrow().tecla_pulsada);
        assert_eq!(i.arbol.leer(z, atr::ENTRADA).map_or(0, Valor::int), ent, "soltar no es un evento");
        // el puntero sale
        i.raton(r.x + 20, r.y + r.h + 40, false);
        assert!(!estado.borrow().dentro);
    }

    /// Arrastrar: un aviso por cada movimiento con el botón pulsado, también fuera de la zona, y otro al soltar. Un clic
    /// sin mover no es arrastre.
    #[test]
    fn zona_arrastre() {
        let mut a = Arbol::new();
        let zona = Zona::new(100, 60);
        let estado = zona.estado.clone();
        let z = a.crear(zona, &[]);
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(z)]), Tema::CLARO);
        i.colocar(Rect::new(0, 0, 300, 200));
        let r = i.sitios[&z];
        let arrastres = |i: &Interfaz| i.arbol.leer(z, atr::ARRASTRE).map_or(0, Valor::int);
        i.raton(r.x + 5, r.y + 5, true);
        i.raton(r.x + 5, r.y + 5, false);
        assert_eq!((arrastres(&i), estado.borrow().arrastre), (0, 0));
        i.raton(r.x + 5, r.y + 5, true);
        i.raton(r.x + 9, r.y + 6, true);
        assert_eq!((arrastres(&i), estado.borrow().arrastre), (1, 1));
        i.raton(r.x + r.w + 40, r.y + 6, true);
        assert_eq!((arrastres(&i), estado.borrow().x), (2, r.w + 40));
        i.raton(r.x + r.w + 40, r.y + 6, false);
        assert_eq!((arrastres(&i), estado.borrow().arrastre), (3, 2));
        // el siguiente clic empieza de nuevo
        i.raton(r.x + 5, r.y + 5, true);
        i.raton(r.x + 5, r.y + 5, false);
        assert_eq!((arrastres(&i), estado.borrow().arrastre), (3, 0));
    }

    /// En crudo (SDL sobre kit-c): soltar una tecla y pulsar un modificador son eventos, Tab es de la zona aunque no
    /// lo tome, y el botón de cada pulsar y soltar se sabe (el derecho y el medio, por `boton_crudo`).
    #[test]
    fn zona_en_crudo() {
        let mut a = Arbol::new();
        let zona = Zona::new(100, 60);
        let estado = zona.estado.clone();
        estado.borrow_mut().cruda = true;
        let z = a.crear(zona, &[]);
        let b = a.crear(crate::controles::Boton, &[(atr::TEXTO, Valor::Texto("Vale".into()))]);
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(z), Hijo::Obj(b)]), Tema::CLARO);
        i.colocar(Rect::new(0, 0, 300, 200));
        let r = i.sitios[&z];
        let entradas = |i: &Interfaz| i.arbol.leer(z, atr::ENTRADA).map_or(0, Valor::int);
        // el botón izquierdo, por el kit: pulsar y soltar con su botón
        i.raton(r.x + 5, r.y + 6, true);
        assert_eq!((estado.borrow().que, estado.borrow().boton, estado.borrow().x, estado.borrow().y), (PULSA, 1, 5, 6));
        i.raton(r.x + 5, r.y + 6, false);
        assert_eq!((estado.borrow().que, estado.borrow().boton), (SUELTA, 1));
        // el derecho, a mano (lo que hace kit-c con el botón 0x111 encima de la zona)
        assert!(estado.borrow_mut().boton_crudo(2, true, 30, 40));
        assert_eq!((estado.borrow().que, estado.borrow().boton, estado.borrow().x, estado.borrow().puntero_y), (PULSA, 2, 30, 40));
        // las teclas: Mayúsculas sola, la a, soltar la a y soltar Mayúsculas, cada una su evento
        let antes = entradas(&i);
        i.tecla(42, true);
        assert_eq!((estado.borrow().que, estado.borrow().tecla, estado.borrow().tecla_pulsada), (TECLA, 42, true));
        i.tecla(30, true);
        assert_eq!((estado.borrow().tecla, estado.borrow().letra), (30, 'A'));
        i.tecla(30, false);
        assert_eq!((estado.borrow().tecla, estado.borrow().tecla_pulsada, estado.borrow().letra), (30, false, '\0'));
        i.tecla(42, false);
        assert_eq!((estado.borrow().tecla, estado.borrow().tecla_pulsada), (42, false));
        assert_eq!(entradas(&i), antes + 4);
        // Tab no se va al botón
        i.tecla(15, true);
        assert_eq!((estado.borrow().tecla, i.foco), (15, Some(z)));
        // sin crudo, el derecho no es nada
        estado.borrow_mut().cruda = false;
        assert!(!estado.borrow_mut().boton_crudo(2, true, 1, 1));
    }
}
