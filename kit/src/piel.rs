//! La piel de un tema (S50): los relieves, degradados y bordes de los temas que no son planos. Un tema sin piel se pinta
//! como siempre, con Material 3; uno con ella lleva una en `Tema::piel`, y los controles del kit, los marcos de las
//! ventanas, la barra, el dock y el explorador la miran al pintar.
//!
//! Una piel es solo datos (`Piel`) más unas pocas formas que salen de ellos: un botón en relieve, un hueco hundido, un
//! grupo con su raya, lo elegido, un menú. Un tema nuevo es otra tabla, sin tocar los controles.
//!
//! Zafiro (lo pidió el usuario, 2027-01-01: "un tema AOS4 (...) para que los usuarios amantes de Amiga sientan el Look
//! and feel"): gris acero y azul, barras de título con brillo, botones con bisel, listas blancas hundidas y lo elegido en
//! azul. Todo es dibujo propio: nada sale de AmigaOS ni de sus ficheros.

use crate::lienzo::{Color, Lienzo, Rect};
use crate::iconos::objetos::{self, Objetos};
use crate::iconos::objetos_ambar;
use crate::iconos::objetos_ocho::OCHO;
use crate::iconos::puntos::{suelto, Puntos};
use crate::tema::{Estado, Tema, COLORES};

/// Un degradado de arriba abajo: (sitio de 0 a 255, color). Ver `Lienzo::degradado`.
pub type Degradado = &'static [(u8, Color)];

/// Los colores de una barra de título: activa o no.
#[derive(Debug, PartialEq, Eq)]
pub struct Titulo {
    pub fondo: Degradado,
    pub tinta: Color,
    /// La sombra de las letras, un punto por debajo (alfa 0: sin sombra).
    pub sombra: Color,
    /// La raya que separa los botones del título: la oscura y la clara de al lado.
    pub raya: Color,
    pub luz: Color,
    /// El borde de abajo de la ventana, del que se tira para cambiar su tamaño.
    pub pie: Degradado,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Piel {
    pub titulo_activo: Titulo,
    pub titulo_inactivo: Titulo,
    /// La línea de fuera de las ventanas y los menús.
    pub linea: Color,
    /// Un botón normal: su relieve, su borde y el filo claro de dentro.
    pub boton: Degradado,
    pub boton_encima: Degradado,
    pub boton_hundido: Degradado,
    pub borde_boton: Color,
    pub filo: Color,
    pub tinta_boton: Color,
    /// El botón principal de una ventana, lo que está puesto en una fila de botones y lo hecho de una barra de progreso.
    pub principal: Degradado,
    pub principal_hundido: Degradado,
    pub borde_principal: Color,
    pub filo_principal: Color,
    pub tinta_principal: Color,
    pub radio_boton: i32,
    /// Un hueco hundido (una lista, un campo): su fondo, su borde y la sombra de dentro, arriba y a la izquierda.
    pub hueco: Color,
    pub borde_hueco: Color,
    pub sombra_hueco: Color,
    /// La raya de un grupo y su luz, un punto más abajo y a la derecha.
    pub raya: Color,
    pub luz: Color,
    /// El título de un grupo y la marca de una casilla.
    pub acento: Color,
    /// Lo elegido en una lista o un menú.
    pub seleccion: Color,
    pub sobre_seleccion: Color,
    /// Los contenedores de superficie (bajo, normal y alto) de los programas que se pintan a mano.
    pub contenedores: [Color; 3],
    /// La barra de la pantalla, la fila de menús de una ventana y su raya de abajo.
    pub barra: Degradado,
    pub raya_barra: Color,
    /// Un menú desplegado.
    pub menu: Color,
    /// El dock: su fondo, el de la casilla de un programa abierto y las rayas entre casillas.
    pub dock: Degradado,
    pub dock_abierto: Degradado,
    pub dock_luz: Color,
    /// Por dónde corre el agarre de una barra de desplazamiento o de un deslizador.
    pub carril: Color,
    /// Una pantalla (las gráficas): su fondo, su rejilla y sus dos líneas.
    pub pantalla: Color,
    pub rejilla: Color,
    pub lineas: [Color; 2],
    /// Los iconos del tema (cajones, hojas, aplicaciones...).
    pub objetos: &'static Objetos,
    /// De formas suaves (Ámbar): el título en medio, los botones de la ventana redondos, interruptores en vez de casillas al
    /// final de una fila y el dock sin rayas entre casillas. Si no, las de canto de un Amiga.
    pub suave: bool,
    /// El radio de un hueco y de lo elegido dentro de él (0: de canto recto).
    pub radio_hueco: i32,
    /// El fondo de una fila sí y otra no de una lista (alfa 0: todas iguales).
    pub cebra: Color,
    /// El fondo de un grupo (alfa 0: solo su raya grabada).
    pub fondo_grupo: Color,
    /// Lo hecho de una barra de progreso, de lo usado de un disco o de un deslizador.
    pub hecho: Degradado,
    /// La fila de menús de una ventana.
    pub fila_menus: Degradado,
    /// El borde de abajo de una ventana, del color de ella (alfa 0: en relieve, como su título).
    pub fondo_pie: Color,
    /// La raya de color de debajo del título de la ventana activa (alfa 0: la del título).
    pub raya_activa: Color,
    /// Lo de la barra de la pantalla, el dock y los menús desplegados, si no van como las ventanas (`Tema::de_barra`).
    pub de_barra: Option<&'static DeBarra>,
    /// De bisel duro (Ocho colores), como en una pantalla de pocos colores: todo liso y de canto recto, con una línea clara
    /// arriba y a la izquierda (`filo`) y otra oscura abajo y a la derecha (`borde_boton`); hundido, al revés.
    pub bisel: bool,
    /// El título de un grupo y su sombra, un punto abajo y a la derecha (alfa 0: el de `acento`, sin sombra).
    pub titulo_grupo: Color,
    pub sombra_grupo: Color,
    /// El grano del fondo de los iconos en el explorador (alfa 0: liso).
    pub grano: Color,
    /// Los iconos de puntos del tema; lo que no tengan, de `objetos`.
    pub puntos: Option<&'static Puntos>,
}

/// Los colores de la barra, el dock y los menús de un tema que no los lleva como las ventanas: su piel y su esquema.
#[derive(Debug, PartialEq, Eq)]
pub struct DeBarra {
    pub piel: Piel,
    pub colores: [Color; COLORES],
    pub error: Color,
    pub oscuro: bool,
}

/// Los dibujos de los botones de una barra de título.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gadget {
    Cerrar,
    Agrandar,
    AlFondo,
}

impl Piel {
    pub fn titulo(&self, activa: bool) -> &Titulo {
        if activa { &self.titulo_activo } else { &self.titulo_inactivo }
    }

    /// Un botón en relieve; hundido si está pulsado. Desactivado, plano y sin filo.
    pub fn boton(&self, l: &mut Lienzo, r: Rect, principal: bool, e: Estado) {
        self.boton_esquinas(l, r, [self.radio_boton; 4], principal, e);
    }

    /// `boton`, con un radio por esquina (los de una fila de botones pegados).
    pub fn boton_esquinas(&self, l: &mut Lienzo, r: Rect, radios: [i32; 4], principal: bool, e: Estado) {
        let (fondo, borde, filo) = match (principal, e.pulsado && !e.desactivado) {
            (true, false) => (self.principal, self.borde_principal, self.filo_principal),
            (true, true) => (self.principal_hundido, self.borde_principal, 0),
            (false, true) => (self.boton_hundido, self.borde_boton, 0),
            (false, false) if e.encima && !e.desactivado => (self.boton_encima, self.borde_boton, self.filo),
            (false, false) => (self.boton, self.borde_boton, self.filo),
        };
        if self.bisel {
            let liso = if e.desactivado { self.boton } else { fondo };
            l.rellenar(r, liso.first().map_or(borde, |c| c.1));
            let (luz, sombra) = if principal { (self.filo_principal, self.borde_principal) } else { (self.filo, self.borde_boton) };
            match (e.desactivado, e.pulsado) {
                // Sin relieve: una línea floja.
                (true, _) => l.borde(r, 0, 1, crate::tema::con_opacidad(self.borde_boton, 110)),
                (false, true) => canto(l, r, sombra, luz),
                (false, false) => canto(l, r, luz, sombra),
            }
            return;
        }
        if e.desactivado {
            l.redondeado_esquinas(r, radios, crate::tema::con_opacidad(self.borde_boton, 40));
            marco(l, r, radios, crate::tema::con_opacidad(self.borde_boton, 110));
            return;
        }
        // El borde va debajo: el relieve, un punto más adentro, deja ver su línea también en las esquinas.
        l.redondeado_esquinas(r, radios, borde);
        let dentro = radios.map(|v| (v - 1).max(0));
        l.degradado(r.dentro(1), dentro, fondo);
        if filo >> 24 != 0 {
            marco(l, r.dentro(1), dentro, filo);
        }
    }

    /// Un hueco hundido: una lista, un campo de texto, lo de dentro de una ventana de ficheros.
    pub fn hueco(&self, l: &mut Lienzo, r: Rect) {
        self.hueco_de(l, r, self.hueco, self.borde_hueco);
    }

    /// `hueco`, con otro fondo o con otro borde (el del foco, el de un error).
    pub fn hueco_de(&self, l: &mut Lienzo, r: Rect, fondo: Color, borde: Color) {
        let radio = self.radio_hueco.min(r.h / 2).min(r.w / 2);
        if radio > 0 {
            l.redondeado(r, radio, borde);
            l.redondeado(r.dentro(1), radio - 1, fondo);
            // La sombra, solo arriba y entre las esquinas.
            l.rellenar(Rect::new(r.x + radio, r.y + 1, r.w - 2 * radio, 1), self.sombra_hueco);
            l.rellenar(Rect::new(r.x + radio, r.y + 2, r.w - 2 * radio, 1), crate::tema::con_opacidad(self.sombra_hueco, 90));
            return;
        }
        l.rellenar(r, fondo);
        if self.bisel {
            canto(l, r, borde, if borde == self.borde_hueco { self.luz } else { borde });
            return;
        }
        let d = r.dentro(1);
        // La sombra de dentro: una raya arriba y otra a la izquierda, y otra más floja arriba.
        l.rellenar(Rect::new(d.x, d.y, d.w, 1), self.sombra_hueco);
        l.rellenar(Rect::new(d.x, d.y + 1, 1, d.h - 1), self.sombra_hueco);
        l.rellenar(Rect::new(d.x + 1, d.y + 1, d.w - 1, 1), crate::tema::con_opacidad(self.sombra_hueco, 90));
        l.borde(r, 0, 1, borde);
    }

    /// El marco de un grupo: una raya grabada (la oscura y, un punto más adentro y más afuera, su luz).
    pub fn grupo(&self, l: &mut Lienzo, r: Rect) {
        if self.fondo_grupo >> 24 != 0 {
            let radio = self.radio_hueco + 3;
            l.redondeado(r, radio, self.raya);
            l.redondeado(r.dentro(1), radio - 1, self.fondo_grupo);
            return;
        }
        l.borde(Rect::new(r.x + 1, r.y + 1, r.w - 1, r.h - 1), 0, 1, self.luz);
        l.borde(Rect::new(r.x, r.y, r.w - 1, r.h - 1), 0, 1, self.raya);
    }

    /// Lo elegido: liso y de canto recto.
    pub fn elegido(&self, l: &mut Lienzo, r: Rect, desactivado: bool) {
        l.redondeado(r, self.radio_fila(), if desactivado { crate::tema::con_opacidad(self.seleccion, 97) } else { self.seleccion });
    }

    /// El radio de lo elegido.
    fn radio_fila(&self) -> i32 {
        (self.radio_hueco - 1).max(0)
    }

    /// El fondo de la fila `k` de una lista, si van alternas.
    pub fn alterna(&self, l: &mut Lienzo, r: Rect, k: usize) {
        if k % 2 == 0 && self.cebra >> 24 != 0 {
            l.redondeado(r, self.radio_fila(), self.cebra);
        }
    }

    /// Lo que está debajo del ratón en una lista o un menú, sin elegir.
    pub fn encima(&self, l: &mut Lienzo, r: Rect) {
        l.redondeado(r, self.radio_fila(), crate::tema::con_opacidad(self.seleccion, 36));
    }

    /// El foco del teclado dentro de un control: un filo del color de lo elegido.
    pub fn foco(&self, l: &mut Lienzo, r: Rect, radio: i32) {
        l.borde(r, radio, 2, self.seleccion);
    }

    /// Una barra (la de la pantalla o la fila de menús de una ventana), con su raya abajo.
    pub fn barra(&self, l: &mut Lienzo, r: Rect) {
        l.degradado(Rect::new(r.x, r.y, r.w, r.h - 1), [0; 4], self.barra);
        l.rellenar(Rect::new(r.x, r.y + r.h - 1, r.w, 1), self.raya_barra);
    }

    /// La caja de un menú: lisa, con la línea de las ventanas.
    pub fn menu(&self, l: &mut Lienzo, r: Rect) {
        let radio = if self.suave { self.radio_boton } else { 0 };
        if !self.bisel {
            l.sombra(r, radio, 3, 1, 7, 70);
        }
        l.redondeado(r, radio, self.linea);
        l.redondeado(r.dentro(1), (radio - 1).max(0), self.menu);
    }

    /// La fila de menús de una ventana, con su raya abajo.
    pub fn menus_de_ventana(&self, l: &mut Lienzo, r: Rect) {
        l.degradado(Rect::new(r.x, r.y, r.w, r.h - 1), [0; 4], self.fila_menus);
        l.rellenar(Rect::new(r.x, r.y + r.h - 1, r.w, 1), if self.suave { self.raya } else { self.raya_barra });
    }

    /// Una raya entre dos partes de un menú.
    pub fn raya_menu(&self, l: &mut Lienzo, r: Rect) {
        if self.bisel {
            // De puntos, de 2 en 2.
            for x in (r.x..r.x + r.w - 1).step_by(4) {
                l.rellenar(Rect::new(x, r.y, 2, 2), self.raya);
            }
            return;
        }
        l.rellenar(Rect::new(r.x, r.y, r.w, 1), self.raya);
        l.rellenar(Rect::new(r.x, r.y + 1, r.w, 1), self.luz);
    }

    /// El carril de una barra de desplazamiento o de un deslizador.
    pub fn carril(&self, l: &mut Lienzo, r: Rect) {
        if self.suave {
            let radio = (r.w.min(r.h) / 2).min(self.radio_hueco);
            l.redondeado(r, radio, self.borde_hueco);
            l.redondeado(r.dentro(1), radio - 1, self.carril);
            return;
        }
        l.rellenar(r, self.carril);
        l.borde(r, 0, 1, self.borde_hueco);
    }

    /// Una barra de desplazamiento entera en `franja` (de pie si es más alta que ancha), con su agarre en relieve en
    /// `desde`, de `largo`.
    pub fn barra_de_lado(&self, l: &mut Lienzo, franja: Rect, desde: i32, largo: i32, encima: bool) {
        self.carril(l, franja);
        let de_pie = franja.h >= franja.w;
        let agarre = if de_pie { Rect::new(franja.x, franja.y + desde, franja.w, largo) } else { Rect::new(franja.x + desde, franja.y, largo, franja.h) };
        if self.bisel {
            // Un carril del color de lo elegido con una placa clara dentro.
            l.rellenar(franja, self.seleccion);
            canto(l, franja, self.borde_boton, self.filo);
            let placa = agarre.dentro(2);
            l.rellenar(placa, self.borde_boton);
            l.rellenar(placa.dentro(1), if encima { self.hueco } else { self.filo });
            return;
        }
        self.boton_esquinas(l, agarre, [if self.suave { self.radio_hueco } else { 2 }; 4], false, Estado { encima, ..Estado::default() });
        // Tres muescas en el centro, si caben.
        if largo < 24 {
            return;
        }
        let (cx, cy) = (agarre.x + agarre.w / 2, agarre.y + agarre.h / 2);
        for k in -1..=1 {
            let (a, b) = if de_pie {
                (Rect::new(agarre.x + 4, cy + 3 * k, agarre.w - 8, 1), Rect::new(agarre.x + 4, cy + 3 * k + 1, agarre.w - 8, 1))
            } else {
                (Rect::new(cx + 3 * k, agarre.y + 4, 1, agarre.h - 8), Rect::new(cx + 3 * k + 1, agarre.y + 4, 1, agarre.h - 8))
            };
            l.rellenar(a, self.borde_boton);
            l.rellenar(b, self.filo);
        }
    }

    /// Un sí o no al final de una fila (`caja`, de 18 de alto, acaba donde la fila): una casilla o, suave, un interruptor.
    pub fn si_o_no(&self, l: &mut Lienzo, caja: Rect, puesto: bool, e: Estado) {
        if !self.suave {
            return self.casilla(l, caja, puesto, e);
        }
        let r = Rect::new(caja.x + caja.w - 36, caja.y, 36, caja.h);
        let radio = r.h / 2;
        let apagar = |c: Color| if e.desactivado { crate::tema::apagado(c) } else { c };
        l.redondeado(r, radio, apagar(if puesto { self.borde_principal } else { self.borde_boton }));
        if puesto && !e.desactivado {
            l.degradado(r.dentro(1), [radio - 1; 4], self.hecho);
        } else {
            l.redondeado(r.dentro(1), radio - 1, apagar(self.carril));
        }
        let boton = Rect::new(if puesto { r.x + r.w - r.h } else { r.x }, r.y, r.h, r.h);
        self.boton_esquinas(l, boton, [radio; 4], false, e);
    }

    /// La casilla de marcar, con su marca si está puesta.
    pub fn casilla(&self, l: &mut Lienzo, caja: Rect, marcada: bool, e: Estado) {
        self.boton_esquinas(l, caja, [2; 4], false, e);
        if marcada && self.bisel {
            let tinta = if e.desactivado { crate::tema::apagado(self.acento) } else { self.acento };
            suelto(l, caja.x + (caja.w - 12) / 2, caja.y + (caja.h - 9) / 2, MARCA, tinta);
        } else if marcada {
            let lado = caja.w;
            let tinta = if e.desactivado { crate::tema::apagado(self.acento) } else { self.acento };
            let p = |x: i32, y: i32| (caja.x * 8 + x * lado / 18, caja.y * 8 + y * lado / 18);
            l.trazo(p(34, 72), p(60, 98), 18, tinta);
            l.trazo(p(60, 98), p(110, 44), 18, tinta);
        }
    }

    /// El fondo de la barra de título de una ventana: el degradado, las esquinas de arriba redondas y la línea de fuera
    /// por arriba y por los lados. Abajo, la raya que la separa de la ventana.
    pub fn barra_titulo(&self, l: &mut Lienzo, r: Rect, radio: i32, activa: bool) {
        let t = self.titulo(activa);
        let radios = [radio, radio, 0, 0];
        l.redondeado_esquinas(r, radios, self.linea);
        let d = Rect::new(r.x + 1, r.y + 1, r.w - 2, r.h - 2);
        let dentro = radios.map(|v| (v - 1).max(0));
        l.degradado(d, dentro, t.fondo);
        l.rellenar(Rect::new(d.x, r.y + r.h - 1, d.w, 1), t.raya);
        if self.bisel {
            l.rellenar(Rect::new(d.x, d.y, d.w, 1), t.luz);
            l.rellenar(Rect::new(d.x, d.y, 1, d.h), t.luz);
            return;
        }
        if activa && self.raya_activa >> 24 != 0 {
            l.rellenar(Rect::new(d.x, r.y + r.h - 2, d.w, 2), self.raya_activa);
        }
        // El brillo del canto de arriba.
        l.recortar(Rect::new(d.x, d.y, d.w, 1));
        l.redondeado_esquinas(d, dentro, crate::tema::con_opacidad(t.luz, 150));
        l.soltar_recorte();
    }

    /// El borde de abajo de una ventana.
    pub fn pie(&self, l: &mut Lienzo, r: Rect, radio: i32, activa: bool) {
        let t = self.titulo(activa);
        let radios = [0, 0, radio, radio];
        // Se pinta más alto de lo que es y recortado: así la esquina puede ser tan redonda como alto sea el borde.
        l.recortar(r);
        let entero = Rect::new(r.x, r.y - r.h, r.w, 2 * r.h);
        l.redondeado_esquinas(entero, radios, self.linea);
        if self.fondo_pie >> 24 != 0 {
            let dentro = Rect::new(r.x + 1, entero.y, r.w - 2, entero.h - 1);
            l.redondeado_esquinas(dentro, radios.map(|v| (v - 1).max(0)), self.fondo_pie);
            l.soltar_recorte();
            return;
        }
        l.soltar_recorte();
        if self.bisel {
            let d = Rect::new(r.x + 1, r.y, r.w - 2, r.h - 1);
            l.degradado(d, [0; 4], t.pie);
            l.rellenar(Rect::new(d.x, d.y, d.w, 1), t.raya);
            l.rellenar(Rect::new(d.x, d.y + 1, d.w, 1), t.luz);
            l.rellenar(Rect::new(d.x, d.y + 1, 1, d.h - 1), t.luz);
            return;
        }
        l.rellenar(Rect::new(r.x + 1, r.y, r.w - 2, 1), t.raya);
        l.degradado(Rect::new(r.x + 1, r.y + 1, r.w - 2, r.h - 2), radios.map(|v| (v - 1).max(0)), t.pie);
    }

    /// El radio de las esquinas de abajo de una ventana.
    pub fn radio_pie(&self) -> i32 {
        match (self.bisel, self.suave) {
            (true, _) => 0,
            (_, true) => 8,
            _ => 2,
        }
    }

    /// El fondo de los iconos en el explorador: su grano, encima del hueco. `dx` y `dy`: lo que se ha desplazado.
    pub fn grano(&self, l: &mut Lienzo, r: Rect, dy: i32) {
        if self.grano >> 24 == 0 {
            return;
        }
        // Una losa de 16 x 16 puntos de 2 píxeles.
        const PUNTOS: [(i32, i32); 11] = [(1, 2), (6, 0), (11, 3), (3, 7), (9, 8), (14, 6), (0, 12), (6, 13), (12, 12), (4, 10), (15, 15)];
        let arriba = dy.rem_euclid(32);
        for by in (-arriba..r.h).step_by(32) {
            for bx in (0..r.w).step_by(32) {
                for (x, y) in PUNTOS {
                    l.rellenar(Rect::new(r.x + bx + 2 * x, r.y + by + 2 * y, 2, 2).cruce(r), self.grano);
                }
            }
        }
    }

    /// El marco de un icono en el explorador: con el bisel, una placa en relieve, hundida y del color de lo elegido si lo está.
    /// Falso si el tema no los lleva.
    pub fn marco_icono(&self, l: &mut Lienzo, r: Rect, elegido: bool) -> bool {
        if self.bisel {
            self.boton(l, r, elegido, Estado { pulsado: elegido, ..Estado::default() });
        }
        self.bisel
    }

    /// El título de un grupo: su color y, si lleva, el de su sombra.
    pub fn tintas_de_grupo(&self) -> (Color, Option<Color>) {
        if self.titulo_grupo >> 24 == 0 { (self.acento, None) } else { (self.titulo_grupo, Some(self.sombra_grupo).filter(|s| s >> 24 != 0)) }
    }

    /// Un panel suelto en el escritorio: una placa de `fondo` con la línea de las ventanas y el filo de un botón.
    pub fn panel(&self, l: &mut Lienzo, r: Rect, fondo: Color) {
        let radio = self.radio_boton;
        if self.bisel {
            l.rellenar(r, self.linea);
            l.rellenar(r.dentro(1), fondo);
            canto(l, r.dentro(1), self.filo, self.contenedores[1]);
            return;
        }
        l.redondeado(r, radio, self.linea);
        l.redondeado(r.dentro(1), radio - 1, fondo);
        l.borde(r.dentro(1), radio - 1, 1, self.filo);
    }

    /// Una barra de lo usado o lo hecho (`milesimas`): un hueco con su relieve dentro. `aviso`: el color, si hay que avisar.
    pub fn medida(&self, l: &mut Lienzo, r: Rect, milesimas: i32, aviso: Option<Color>) {
        self.hueco(l, r);
        let d = r.dentro(1);
        let largo = d.w * milesimas.clamp(0, 1000) / 1000;
        if largo > 0 {
            let hecho = Rect::new(d.x, d.y, largo.max(2), d.h);
            match aviso {
                Some(c) => l.rellenar(hecho, c),
                None => l.degradado(hecho, [(self.radio_hueco - 2).max(0).min(d.h / 2); 4], self.hecho),
            }
        }
    }

    /// Una pantalla para una gráfica: un hueco oscuro.
    pub fn pantalla(&self, l: &mut Lienzo, r: Rect) {
        self.hueco_de(l, r, self.pantalla, self.borde_hueco);
    }

    /// La raya que separa los botones del título, en `x`.
    pub fn corte_titulo(&self, l: &mut Lienzo, r: Rect, x: i32, activa: bool) {
        if self.suave {
            return;
        }
        let t = self.titulo(activa);
        l.rellenar(Rect::new(x, r.y + 1, 1, r.h - 2), t.raya);
        l.rellenar(Rect::new(x + 1, r.y + 2, 1, r.h - 3), t.luz);
    }

    /// El dibujo de un botón del título, de 11 puntos, centrado en `r`.
    pub fn gadget(&self, l: &mut Lienzo, r: Rect, g: Gadget, activa: bool) {
        let tinta = self.titulo(activa).tinta;
        if self.suave {
            return self.gadget_redondo(l, r, g, activa);
        }
        if self.bisel {
            let filas = match g {
                Gadget::Cerrar => CIERRA,
                Gadget::Agrandar => AGRANDA,
                Gadget::AlFondo => AL_FONDO,
            };
            let w = filas[0].len() as i32;
            return suelto(l, r.x + (r.w - w) / 2, r.y + (r.h - filas.len() as i32) / 2, filas, tinta);
        }
        let (x, y) = (r.x + (r.w - 11) / 2, r.y + (r.h - 11) / 2);
        match g {
            Gadget::Cerrar => l.rellenar(Rect::new(x + 1, y + 1, 9, 9), tinta),
            Gadget::Agrandar => {
                l.borde(Rect::new(x, y, 11, 11), 0, 2, tinta);
                l.rellenar(Rect::new(x + 5, y, 2, 7), tinta);
                l.rellenar(Rect::new(x, y + 5, 7, 2), tinta);
            }
            Gadget::AlFondo => {
                // La de detrás, solo el contorno que no tapa la de delante, que va llena.
                l.rellenar(Rect::new(x, y, 8, 2), tinta);
                l.rellenar(Rect::new(x, y, 2, 8), tinta);
                l.rellenar(Rect::new(x + 6, y, 2, 3), tinta);
                l.rellenar(Rect::new(x, y + 6, 3, 2), tinta);
                l.rellenar(Rect::new(x + 4, y + 4, 7, 7), tinta);
            }
        }
    }

    /// Un botón redondo del título, de 20, con su dibujo dentro.
    fn gadget_redondo(&self, l: &mut Lienzo, r: Rect, g: Gadget, activa: bool) {
        let t = self.titulo(activa);
        let c = Rect::new(r.x + (r.w - 20) / 2, r.y + (r.h - 20) / 2, 20, 20);
        l.redondeado(c, 10, t.raya);
        l.degradado(c.dentro(1), [9; 4], t.pie);
        let p = |x: i32, y: i32| (c.x * 8 + x, c.y * 8 + y);
        match g {
            Gadget::Cerrar => {
                l.trazo(p(54, 54), p(106, 106), 14, t.tinta);
                l.trazo(p(106, 54), p(54, 106), 14, t.tinta);
            }
            Gadget::Agrandar => l.borde(Rect::new(c.x + 6, c.y + 6, 8, 8), 0, 2, t.tinta),
            Gadget::AlFondo => {
                l.rellenar(Rect::new(c.x + 5, c.y + 5, 6, 1), t.tinta);
                l.rellenar(Rect::new(c.x + 5, c.y + 5, 1, 6), t.tinta);
                l.rellenar(Rect::new(c.x + 8, c.y + 8, 7, 7), t.tinta);
            }
        }
    }
}

/// Los dibujos de los botones del título y la marca de una casilla con el bisel, a su tamaño.
const CIERRA: &[&str] = &["KKKKKKKK", "KWWWWWWK", "KWWWWWWK", "KWWWWWWK", "KWWWWWWK", "KWWWWWWK", "KWWWWWWK", "KWWWWWWK", "KWWWWWWK", "KWWWWWWK", "KKKKKKKK"];
const AGRANDA: &[&str] = &[
    "KKKKKKKKKKKKKKK", "KWWWWWKLLLLLLLK", "KWWWWWKLLLLLLLK", "KWWWWWKLLLLLLLK", "KWWWWWKLLLLLLLK", "KKKKKKKLLLLLLLK", "KLLLLLLLLLLLLLK", "KLLLLLLLLLLLLLK", "KLLLLLLLLLLLLLK", "KLLLLLLLLLLLLLK",
    "KKKKKKKKKKKKKKK",
];
const AL_FONDO: &[&str] = &[
    "KKKKKKKKKK.....", "KLLLLLLLLK.....", "KLLLLLLLLK.....", "KLLLLLLLLK.....", "KLLLLKKKKKKKKKK", "KLLLLKWWWWWWWWK", "KKKKKKWWWWWWWWK", ".....KWWWWWWWWK", ".....KWWWWWWWWK", ".....KWWWWWWWWK",
    ".....KKKKKKKKKK",
];
const MARCA: &[&str] = &["..........##", ".........###", "........###.", "##.....###..", "###...###...", ".###.###....", "..#####.....", "...###......", "....#......."];

/// El canto de un punto: `luz` arriba y a la izquierda, `sombra` abajo y a la derecha.
fn canto(l: &mut Lienzo, r: Rect, luz: Color, sombra: Color) {
    l.rellenar(Rect::new(r.x, r.y, r.w, 1), luz);
    l.rellenar(Rect::new(r.x, r.y, 1, r.h), luz);
    l.rellenar(Rect::new(r.x + 1, r.y + r.h - 1, r.w - 1, 1), sombra);
    l.rellenar(Rect::new(r.x + r.w - 1, r.y + 1, 1, r.h - 1), sombra);
}

/// La línea de un punto de un rectángulo con un radio por esquina (lo que `Lienzo::borde` hace con uno solo para las
/// cuatro): se pinta por cuartos, cada uno con el radio de su esquina.
fn marco(l: &mut Lienzo, r: Rect, radios: [i32; 4], color: Color) {
    if radios.iter().all(|v| *v == radios[0]) {
        l.borde(r, radios[0], 1, color);
        return;
    }
    let (w, h) = (r.w / 2, r.h / 2);
    let cuartos = [
        Rect::new(r.x, r.y, w, h),
        Rect::new(r.x + w, r.y, r.w - w, h),
        Rect::new(r.x, r.y + h, w, r.h - h),
        Rect::new(r.x + w, r.y + h, r.w - w, r.h - h),
    ];
    for (c, radio) in cuartos.into_iter().zip(radios) {
        l.recortar(c);
        l.borde(r, radio, 1, color);
        l.soltar_recorte();
    }
}

/// Zafiro, claro.
pub static ZAFIRO_CLARA: Piel = Piel {
    titulo_activo: Titulo {
        fondo: &[(0, 0xff8d_b4e6), (122, 0xff4f_86c9), (133, 0xff3a_6fb3), (255, 0xff4d_83c6)],
        tinta: 0xffff_ffff,
        sombra: 0xb012_305a,
        raya: 0xff1d_3d68,
        luz: 0xffa9_c8ee,
        pie: &[(0, 0xff7e_a8dd), (255, 0xff3f_74b8)],
    },
    titulo_inactivo: Titulo {
        fondo: &[(0, 0xfff3_f5f8), (128, 0xffcb_d2db), (255, 0xffbc_c5d0)],
        tinta: 0xff2b_3644,
        sombra: 0,
        raya: 0xff8a_95a3,
        luz: 0xffff_ffff,
        pie: &[(0, 0xffe7_ebf0), (255, 0xffbc_c5d0)],
    },
    linea: 0xff17_263b,
    boton: &[(0, 0xffff_ffff), (128, 0xffe3_e8ee), (255, 0xffcc_d4de)],
    boton_encima: &[(0, 0xffff_ffff), (128, 0xffe6_eef8), (255, 0xffc6_d8ee)],
    boton_hundido: &[(0, 0xffb4_bfcc), (80, 0xffcb_d4df), (255, 0xffdd_e3ea)],
    borde_boton: 0xff6b_788a,
    filo: 0xaaff_ffff,
    tinta_boton: 0xff17_212d,
    principal: &[(0, 0xff7f_abe2), (128, 0xff44_79bd), (255, 0xff35_67a8)],
    principal_hundido: &[(0, 0xff2b_568f), (255, 0xff44_79bd)],
    borde_principal: 0xff1d_3d68,
    filo_principal: 0x40ff_ffff,
    tinta_principal: 0xffff_ffff,
    radio_boton: 4,
    hueco: 0xffff_ffff,
    borde_hueco: 0xff7f_8c9c,
    sombra_hueco: 0x506b_7888,
    raya: 0xff9a_a6b5,
    luz: 0xffff_ffff,
    acento: 0xff1d_4a86,
    seleccion: 0xff3a_6fb3,
    sobre_seleccion: 0xffff_ffff,
    contenedores: [0xfffb_fcfd, 0xffe6_eaf0, 0xfff5_f7fa],
    barra: &[(0, 0xffff_ffff), (128, 0xffe6_ebf1), (255, 0xffcd_d5df)],
    raya_barra: 0xff17_263b,
    menu: 0xfff5_f7f9,
    dock: &[(0, 0xfff2_f5f8), (128, 0xffd3_dae3), (255, 0xffbf_c9d5)],
    dock_abierto: &[(0, 0xffa9_c6ea), (255, 0xffd3_e2f5)],
    dock_luz: 0xb0ff_ffff,
    carril: 0xffc6_ced9,
    pantalla: 0xff0d_1720,
    rejilla: 0xff25_3a50,
    lineas: [0xff6f_d468, 0xfff0_b03c],
    objetos: &objetos::ZAFIRO,
    suave: false,
    radio_hueco: 0,
    cebra: 0,
    fondo_grupo: 0,
    hecho: &[(0, 0xff7f_abe2), (128, 0xff44_79bd), (255, 0xff35_67a8)],
    fila_menus: &[(0, 0xffff_ffff), (128, 0xffe6_ebf1), (255, 0xffcd_d5df)],
    fondo_pie: 0,
    raya_activa: 0,
    de_barra: None,
    bisel: false,
    titulo_grupo: 0,
    sombra_grupo: 0,
    grano: 0,
    puntos: None,
};

/// Zafiro, oscuro: el mismo azul en las barras y en lo elegido, sobre acero oscuro.
pub static ZAFIRO_OSCURA: Piel = Piel {
    titulo_activo: Titulo {
        fondo: &[(0, 0xff6f_9cd6), (122, 0xff3c_70b2), (133, 0xff2c_5b98), (255, 0xff39_6bab)],
        tinta: 0xffff_ffff,
        sombra: 0xb00a_1c36,
        raya: 0xff10_2443,
        luz: 0xff86_afe2,
        pie: &[(0, 0xff5c_8ac6), (255, 0xff2c_5b98)],
    },
    titulo_inactivo: Titulo {
        fondo: &[(0, 0xff4c_5869), (128, 0xff3d_4858), (255, 0xff33_3d4b)],
        tinta: 0xffc9_d2de,
        sombra: 0,
        raya: 0xff14_1a23,
        luz: 0xff66_7486,
        pie: &[(0, 0xff4a_5667), (255, 0xff33_3d4b)],
    },
    linea: 0xff07_0b12,
    boton: &[(0, 0xff56_6375), (128, 0xff42_4d5d), (255, 0xff36_404e)],
    boton_encima: &[(0, 0xff56_677f), (128, 0xff48_5a75), (255, 0xff3c_4f6b)],
    boton_hundido: &[(0, 0xff22_2a35), (255, 0xff3a_4453)],
    borde_boton: 0xff0f_151e,
    filo: 0x22ff_ffff,
    tinta_boton: 0xffe4_eaf2,
    principal: &[(0, 0xff6f_9cd6), (128, 0xff3a_6dae), (255, 0xff2f_5f9e)],
    principal_hundido: &[(0, 0xff24_4a7d), (255, 0xff3a_6dae)],
    borde_principal: 0xff0c_1b33,
    filo_principal: 0x33ff_ffff,
    tinta_principal: 0xffff_ffff,
    radio_boton: 4,
    hueco: 0xff18_1e28,
    borde_hueco: 0xff0b_1018,
    sombra_hueco: 0x6000_0000,
    raya: 0xff15_1b24,
    luz: 0xff46_5264,
    acento: 0xff9c_c2f2,
    seleccion: 0xff3a_6fb3,
    sobre_seleccion: 0xffff_ffff,
    contenedores: [0xff1e_2530, 0xff2c_3541, 0xff38_4352],
    barra: &[(0, 0xff4d_5969), (128, 0xff38_4251), (255, 0xff2c_3541)],
    raya_barra: 0xff07_0b12,
    menu: 0xff2b_3441,
    dock: &[(0, 0xff4d_5969), (128, 0xff38_4251), (255, 0xff2c_3541)],
    dock_abierto: &[(0, 0xff3b_6297), (255, 0xff2f_4f7c)],
    dock_luz: 0x26ff_ffff,
    carril: 0xff12_1821,
    pantalla: 0xff0d_1720,
    rejilla: 0xff25_3a50,
    lineas: [0xff6f_d468, 0xfff0_b03c],
    objetos: &objetos::ZAFIRO,
    suave: false,
    radio_hueco: 0,
    cebra: 0,
    fondo_grupo: 0,
    hecho: &[(0, 0xff6f_9cd6), (128, 0xff3a_6dae), (255, 0xff2f_5f9e)],
    fila_menus: &[(0, 0xff4d_5969), (128, 0xff38_4251), (255, 0xff2c_3541)],
    fondo_pie: 0,
    raya_activa: 0,
    de_barra: None,
    bisel: false,
    titulo_grupo: 0,
    sombra_grupo: 0,
    grano: 0,
    puntos: None,
};

// --- Ámbar: plata y pizarra, con el título en medio, botones redondos, azul petróleo y ámbar ---

const AMBAR_TITULO: Titulo = Titulo {
    fondo: &[(0, 0xff66_727f), (128, 0xff41_4c58), (255, 0xff36_404b)],
    tinta: 0xffff_ffff,
    sombra: 0xc000_0000,
    raya: 0xff12_181f,
    luz: 0xff93_9ea9,
    pie: &[(0, 0xff89_96a3), (255, 0xff4a_5662)],
};
const HECHO_AMBAR: Degradado = &[(0, 0xfff0_b65a), (255, 0xffd1_861a)];
const PIZARRA: Degradado = &[(0, 0xff3b_4651), (255, 0xff1f_272f)];

/// Ámbar, claro (lo pidió el usuario, 2027-01-01: "y otro MOS"). Como Zafiro, todo es dibujo propio.
pub static AMBAR_CLARA: Piel = Piel {
    titulo_activo: AMBAR_TITULO,
    titulo_inactivo: Titulo {
        fondo: &[(0, 0xffd5_dade), (255, 0xffb6_bec5)],
        tinta: 0xff26_303a,
        sombra: 0,
        raya: 0xff7d_8892,
        luz: 0xffff_ffff,
        pie: &[(0, 0xffd6_dbe0), (255, 0xffa9_b1b9)],
    },
    linea: 0xff0e_141a,
    boton: &[(0, 0xfffd_fdfe), (255, 0xffd5_dbe0)],
    boton_encima: &[(0, 0xffff_ffff), (255, 0xffcf_dde7)],
    boton_hundido: &[(0, 0xffb9_c2ca), (255, 0xffdd_e2e7)],
    borde_boton: 0xff8e_99a3,
    filo: 0x70ff_ffff,
    tinta_boton: 0xff1d_262e,
    principal: &[(0, 0xff4a_88b0), (255, 0xff2e_6488)],
    principal_hundido: &[(0, 0xff20_4a66), (255, 0xff37_7099)],
    borde_principal: 0xff17_3f5a,
    filo_principal: 0x28ff_ffff,
    tinta_principal: 0xffff_ffff,
    radio_boton: 7,
    hueco: 0xfffb_fcfd,
    borde_hueco: 0xffa7_b1ba,
    sombra_hueco: 0x2000_0000,
    raya: 0xffb9_c2c9,
    luz: 0xffff_ffff,
    acento: 0xff23_5472,
    seleccion: 0xff2e_6488,
    sobre_seleccion: 0xffff_ffff,
    contenedores: [0xfffb_fcfd, 0xfff3_f6f8, 0xffff_ffff],
    // (los de quien no pida `Tema::de_barra`, que los lleva oscuros)
    barra: &[(0, 0xffe9_edf0), (255, 0xffc9_d0d6)],
    raya_barra: 0xff8e_99a3,
    menu: 0xfff3_f6f8,
    dock: &[(0, 0xffdf_e4e8), (255, 0xffc3_cbd2)],
    dock_abierto: &[(0, 0xffff_ffff), (255, 0xffe3_e8ec)],
    dock_luz: 0xa0ff_ffff,
    carril: 0xffd3_d9de,
    pantalla: 0xff0d_1722,
    rejilla: 0xff24_3644,
    lineas: [0xff58_b6dd, 0xffe3_9a2d],
    objetos: &objetos_ambar::AMBAR_OBJETOS,
    suave: true,
    radio_hueco: 5,
    cebra: 0xffee_f2f5,
    fondo_grupo: 0xfff3_f6f8,
    hecho: HECHO_AMBAR,
    fila_menus: &[(0, 0xffe6_ebee), (255, 0xffdf_e4e8)],
    fondo_pie: 0xffe9_edf0,
    raya_activa: 0xffe3_9a2d,
    de_barra: Some(&AMBAR_BARRA),
    bisel: false,
    titulo_grupo: 0,
    sombra_grupo: 0,
    grano: 0,
    puntos: None,
};

const AMBAR_NOCHE: Piel = Piel {
    titulo_activo: AMBAR_TITULO,
    titulo_inactivo: Titulo {
        fondo: &[(0, 0xff3a_444f), (255, 0xff2a_333c)],
        tinta: 0xffb8_c2cb,
        sombra: 0,
        raya: 0xff0e_141a,
        luz: 0xff55_606b,
        pie: &[(0, 0xff51_5c67), (255, 0xff36_404a)],
    },
    linea: 0xff05_080b,
    boton: &[(0, 0xff4c_5863), (255, 0xff34_3e48)],
    boton_encima: &[(0, 0xff52_6475), (255, 0xff3a_4c5b)],
    boton_hundido: &[(0, 0xff1e_262d), (255, 0xff37_424c)],
    borde_boton: 0xff0e_141a,
    filo: 0x1cff_ffff,
    tinta_boton: 0xffe8_edf1,
    principal: &[(0, 0xff4a_88b0), (255, 0xff2e_6488)],
    principal_hundido: &[(0, 0xff20_4a66), (255, 0xff37_7099)],
    borde_principal: 0xff0b_2130,
    filo_principal: 0x28ff_ffff,
    tinta_principal: 0xffff_ffff,
    radio_boton: 7,
    hueco: 0xff15_1c22,
    borde_hueco: 0xff0a_0f13,
    sombra_hueco: 0x5000_0000,
    raya: 0xff3b_4651,
    luz: 0xff46_525e,
    acento: 0xfff4_b455,
    seleccion: 0xff2e_6488,
    sobre_seleccion: 0xffff_ffff,
    contenedores: [0xff1a_2229, 0xff2a_333c, 0xff35_404a],
    barra: PIZARRA,
    raya_barra: 0xff0a_0f14,
    menu: 0xff26_2f38,
    dock: &[(0, 0xff3d_4954), (255, 0xff23_2c35)],
    dock_abierto: &[(0, 0xff5c_6873), (255, 0xff47_525d)],
    dock_luz: 0x38ff_ffff,
    carril: 0xff10_161b,
    pantalla: 0xff0d_1722,
    rejilla: 0xff24_3644,
    lineas: [0xff58_b6dd, 0xffe3_9a2d],
    objetos: &objetos_ambar::AMBAR_OBJETOS,
    suave: true,
    radio_hueco: 5,
    cebra: 0xff1b_232a,
    fondo_grupo: 0xff2a_333c,
    hecho: HECHO_AMBAR,
    fila_menus: &[(0, 0xff31_3b45), (255, 0xff2a_333c)],
    fondo_pie: 0xff22_2a32,
    raya_activa: 0xffe3_9a2d,
    de_barra: None,
    bisel: false,
    titulo_grupo: 0,
    sombra_grupo: 0,
    grano: 0,
    puntos: None,
};

/// Ámbar, oscuro.
pub static AMBAR_OSCURA: Piel = Piel { de_barra: Some(&AMBAR_BARRA), ..AMBAR_NOCHE };

/// La barra, el dock y los menús de Ámbar, en los dos modos: los del oscuro, con lo elegido en ámbar.
pub static AMBAR_BARRA: DeBarra = DeBarra {
    piel: Piel { seleccion: 0xffd9_8a1c, sobre_seleccion: 0xff17_1008, ..AMBAR_NOCHE },
    colores: crate::tema::AMBAR_OSCURO,
    error: 0xffff_b4ab,
    oscuro: true,
};

// --- Ocho colores ---
//
// Lo pidió el usuario (2027-01-01: "me gustaría ver alguno del modo magicwb"): los escritorios Amiga de ocho colores de los
// noventa. Cuatro grises, blanco, negro, azul, marrón y rosa, sin degradados ni esquinas redondas: el volumen lo da una
// línea blanca y otra negra. Los dibujos son propios.

const NEGRO: Color = 0xff00_0000;
const BLANCO: Color = 0xffff_ffff;
const GRIS: Color = 0xff95_9595;
const GRIS_CLARO: Color = 0xffaf_afaf;
const AZUL: Color = 0xff3b_67a2;
const MARRON: Color = 0xffaa_907c;
const ROSA: Color = 0xffff_a997;
const AZUL_LISO: Degradado = &[(0, AZUL)];
const GRIS_LISO: Degradado = &[(0, GRIS)];

const OCHO_DIA: Piel = Piel {
    titulo_activo: Titulo { fondo: AZUL_LISO, tinta: BLANCO, sombra: 0, raya: NEGRO, luz: BLANCO, pie: AZUL_LISO },
    titulo_inactivo: Titulo { fondo: GRIS_LISO, tinta: NEGRO, sombra: 0, raya: NEGRO, luz: BLANCO, pie: GRIS_LISO },
    linea: NEGRO,
    boton: GRIS_LISO,
    boton_encima: &[(0, GRIS_CLARO)],
    boton_hundido: &[(0, 0xff7b_7b7b)],
    borde_boton: NEGRO,
    filo: BLANCO,
    tinta_boton: NEGRO,
    principal: AZUL_LISO,
    principal_hundido: AZUL_LISO,
    borde_principal: NEGRO,
    filo_principal: BLANCO,
    tinta_principal: BLANCO,
    radio_boton: 0,
    hueco: GRIS_CLARO,
    borde_hueco: NEGRO,
    sombra_hueco: 0,
    raya: NEGRO,
    luz: BLANCO,
    acento: NEGRO,
    seleccion: AZUL,
    sobre_seleccion: BLANCO,
    contenedores: [GRIS_CLARO, GRIS, GRIS_CLARO],
    barra: &[(0, BLANCO)],
    raya_barra: NEGRO,
    menu: GRIS_CLARO,
    dock: GRIS_LISO,
    dock_abierto: &[(0, GRIS_CLARO)],
    dock_luz: BLANCO,
    carril: 0xff7b_7b7b,
    pantalla: NEGRO,
    rejilla: 0xff33_3333,
    lineas: [ROSA, MARRON],
    objetos: &Objetos(&[]),
    suave: false,
    radio_hueco: 0,
    cebra: 0,
    fondo_grupo: 0,
    hecho: AZUL_LISO,
    fila_menus: &[(0, BLANCO)],
    fondo_pie: 0,
    raya_activa: 0,
    de_barra: None,
    bisel: true,
    titulo_grupo: BLANCO,
    sombra_grupo: NEGRO,
    grano: GRIS,
    puntos: Some(&OCHO),
};

const NOCHE: Color = 0xff42_4242;
const NOCHE_HONDA: Color = 0xff2c_2c2c;
const NOCHE_LUZ: Color = 0xff8e_8e8e;
const NOCHE_LISA: Degradado = &[(0, NOCHE)];

const OCHO_NOCHE: Piel = Piel {
    titulo_activo: Titulo { fondo: AZUL_LISO, tinta: BLANCO, sombra: 0, raya: NEGRO, luz: GRIS_CLARO, pie: AZUL_LISO },
    titulo_inactivo: Titulo { fondo: NOCHE_LISA, tinta: 0xffcf_cfcf, sombra: 0, raya: NEGRO, luz: NOCHE_LUZ, pie: NOCHE_LISA },
    boton: NOCHE_LISA,
    boton_encima: &[(0, 0xff55_5555)],
    boton_hundido: &[(0, NOCHE_HONDA)],
    filo: NOCHE_LUZ,
    tinta_boton: BLANCO,
    filo_principal: GRIS_CLARO,
    hueco: NOCHE_HONDA,
    luz: NOCHE_LUZ,
    acento: BLANCO,
    contenedores: [NOCHE_HONDA, NOCHE, 0xff50_5050],
    barra: &[(0, 0xff1a_1a1a)],
    menu: 0xff1a_1a1a,
    dock: NOCHE_LISA,
    dock_abierto: &[(0, 0xff5a_5a5a)],
    dock_luz: NOCHE_LUZ,
    carril: 0xff1a_1a1a,
    fila_menus: &[(0, 0xff1a_1a1a)],
    grano: 0xff36_3636,
    ..OCHO_DIA
};

/// Ocho colores, claro y oscuro.
pub static OCHO_CLARA: Piel = Piel { de_barra: Some(&OCHO_BARRA), ..OCHO_DIA };
pub static OCHO_OSCURA: Piel = Piel { de_barra: Some(&OCHO_BARRA_NOCHE), ..OCHO_NOCHE };

/// La barra y los menús, en blanco y negro: blancos con lo elegido en negro y, de noche, al revés. El dock sigue en gris.
pub static OCHO_BARRA: DeBarra = DeBarra {
    piel: Piel { seleccion: NEGRO, menu: BLANCO, hueco: BLANCO, contenedores: [BLANCO, BLANCO, 0xffe2_e2e2], ..OCHO_DIA },
    colores: [
        0xff26_4a7c, BLANCO, AZUL, BLANCO, BLANCO, NEGRO, 0xffe2_e2e2, 0xff2e_2e2e, 0xff5a_5a5a, GRIS_CLARO, //
        0xff6b_4630, ROSA, NEGRO,
    ],
    error: 0xffa8_1c12,
    oscuro: false,
};
pub static OCHO_BARRA_NOCHE: DeBarra = DeBarra {
    piel: Piel { seleccion: 0xffe2_e2e2, sobre_seleccion: NEGRO, ..OCHO_NOCHE },
    colores: [
        0xffa9_c6ee, 0xff0a_1c36, AZUL, BLANCO, 0xff1a_1a1a, BLANCO, 0xff3a_3a3a, 0xffcf_cfcf, 0xff8e_8e8e, 0xff5a_5a5a, //
        ROSA, 0xff6b_4a3a, 0xffff_e3dc,
    ],
    error: 0xffff_b4ab,
    oscuro: true,
};

/// Las formas de los programas que se pintan a mano (el menú de programas, el panel rápido, los avisos...): con un tema de
/// relieves, las de su piel; sin él, el rectángulo redondeado de siempre, con el radio y el color que se dan.
impl Tema {
    /// El tema con el que se pintan la barra de la pantalla, el dock y los menús desplegados: el mismo, o el que diga su piel
    /// (Ámbar los lleva siempre en oscuro; Ocho colores, en blanco y negro).
    pub fn de_barra(&self) -> Tema {
        match self.piel.and_then(|p| p.de_barra) {
            Some(b) => Tema { piel: Some(&b.piel), error: b.error, ..Tema::de_colores(&b.colores, b.oscuro) },
            None => *self,
        }
    }

    /// Una ventana suelta, la que se abre encima de todo: su fondo y, si lleva, su borde.
    pub fn suelta(&self, l: &mut Lienzo, r: Rect, radio: i32, fondo: Color, borde: Option<Color>) {
        if let Some(p) = self.piel {
            p.panel(l, r, self.superficie);
            return;
        }
        l.redondeado(r, radio, fondo);
        if let Some(c) = borde {
            l.borde(r, radio, 1, c);
        }
    }

    /// Una tarjeta con datos o un campo: con piel, un hueco.
    pub fn tarjeta(&self, l: &mut Lienzo, r: Rect, radios: [i32; 4], fondo: Color) {
        match self.piel {
            Some(p) => p.hueco(l, r),
            None => l.redondeado_esquinas(r, radios, fondo),
        }
    }

    /// Algo que se pulsa: con piel, un botón en relieve (el principal, en azul). Devuelve el color de su texto: el que se
    /// da con el fondo (`colores`) o el de la piel.
    pub fn placa(&self, l: &mut Lienzo, r: Rect, radio: i32, colores: (Color, Color), principal: bool, encima: bool) -> Color {
        match self.piel {
            Some(p) => {
                p.boton(l, r, principal, Estado { encima, ..Estado::default() });
                if principal { p.tinta_principal } else { p.tinta_boton }
            }
            None => {
                l.redondeado(r, radio, colores.0);
                colores.1
            }
        }
    }

    /// El fondo de una fila: la elegida, la de debajo del ratón (con `velo` de 255 del color del texto) o nada.
    pub fn fila(&self, l: &mut Lienzo, r: Rect, radio: i32, elegida: bool, encima: bool, velo: u32) {
        match (self.piel, elegida, encima) {
            (Some(p), true, _) => p.elegido(l, r, false),
            (Some(p), false, true) => p.encima(l, r),
            (None, true, _) => l.redondeado(r, radio, self.contenedor_secundario()),
            (None, false, true) => l.redondeado(r, radio, crate::tema::con_opacidad(self.sobre_superficie, velo)),
            _ => {}
        }
    }

    /// Los colores del texto de una fila: el del principal y el de lo demás.
    pub fn tintas_de_fila(&self, elegida: bool) -> (Color, Color) {
        match (self.piel, elegida) {
            (Some(p), true) => (p.sobre_seleccion, crate::tema::con_opacidad(p.sobre_seleccion, 220)),
            (None, true) => (self.sobre_contenedor_secundario(), self.sobre_variante_superficie),
            _ => (self.sobre_superficie, self.sobre_variante_superficie),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::tema::{MONOCROMO, ZAFIRO};

    fn pintado(f: impl Fn(&mut Lienzo)) -> alloc::vec::Vec<Color> {
        let mut px = alloc::vec![0u32; 40 * 40];
        f(&mut Lienzo::new(&mut px, 40, 40, 40));
        px
    }

    /// Sin piel, las formas comunes son el rectángulo redondeado de siempre, con lo que se les da; con ella, lo suyo.
    #[test]
    fn formas_comunes() {
        let r = Rect::new(4, 4, 32, 32);
        let en = |px: &[Color], x: usize, y: usize| px[y * 40 + x];
        for oscuro in [false, true] {
            let t = Tema::del_sistema(MONOCROMO, oscuro);
            assert!(t.piel.is_none());
            let liso = pintado(|l| l.redondeado(r, 8, 0xff12_3456));
            assert_eq!(pintado(|l| t.suelta(l, r, 8, 0xff12_3456, None)), liso);
            assert_eq!(pintado(|l| t.tarjeta(l, r, [8; 4], 0xff12_3456)), liso);
            assert_eq!(pintado(|l| assert_eq!(t.placa(l, r, 8, (0xff12_3456, 7), true, false), 7)), liso);
            assert_eq!(pintado(|l| t.fila(l, r, 8, true, true, 20)), pintado(|l| l.redondeado(r, 8, t.contenedor_secundario())));
            assert_eq!(pintado(|l| t.fila(l, r, 8, false, false, 20)), alloc::vec![0; 1600]);

            let t = Tema::del_sistema(ZAFIRO, oscuro);
            let p = t.piel.expect("la piel");
            let px = pintado(|l| t.suelta(l, r, 8, 1, None));
            assert_eq!((en(&px, 20, 4), en(&px, 20, 20), en(&px, 2, 20)), (p.linea, t.superficie, 0));
            let px = pintado(|l| t.tarjeta(l, r, [8; 4], 1));
            assert_eq!((en(&px, 4, 4), en(&px, 20, 20)), (p.borde_hueco, p.hueco));
            let px = pintado(|l| assert_eq!(t.placa(l, r, 8, (1, 7), true, false), p.tinta_principal));
            assert_eq!(en(&px, 20, 4), p.borde_principal);
            let px = pintado(|l| t.fila(l, r, 8, true, false, 20));
            assert_eq!((en(&px, 4, 4), t.tintas_de_fila(true).0), (p.seleccion, p.sobre_seleccion));
        }
    }
}
