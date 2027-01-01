//! Las decoraciones de DashOS (H9, rama `caja-linux-apps`): `zxdg_decoration_manager_v1`. Un programa que no se pinta
//! su barra (los de Linux que no la dibujan, o los que la piden al compositor) sale con la de DashOS: una barra de
//! Material 3 encima de la ventana, con el título y el botón de cerrar, esquinas de arriba redondeadas y la sombra de
//! siempre alrededor de las dos.
//!
//! Lo que dice la especificación (`xdg-decoration-unstable-v1.xml`): el programa crea el objeto de su ventana y dice el
//! modo que prefiere (`set_mode`, o `unset_mode` si le da igual); el compositor contesta con `configure` y el modo que
//! vale, seguido de un `xdg_surface.configure`. DashOS da el que pide el programa, y si le da igual, el suyo (barra del
//! compositor). Crear la decoración de una ventana que ya tiene búfer (en la versión 1) o dos para la misma ventana es
//! un error; un modo que no existe, también.
//!
//! La barra la pinta quien atiende (`Escena::pintor`, con el kit y su letra); sin él (las pruebas, el compositor del PC),
//! una barra sencilla sin letras. Se pinta de nuevo solo si cambia el título, el ancho, si tiene el teclado o el tema.
//! Pulsar en la barra coge la ventana para moverla; en el botón, se le pide que se cierre (`xdg_toplevel.close`). Desde
//! caja-linux-grandes, el botón de maximizar (y volver) a su izquierda, y una franja de `BORDE` por fuera de la ventana
//! que la redimensiona (como `xdg_toplevel.resize`).

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use super::{arbol, rect_de, Cliente, DeCliente, Escena, PorCliente, Rect};
use crate::Valor;
use crate::servidor::{Conexion, ErrorProtocolo};
use crate::shm::Memorias;
use crate::tablas::{org_kde_kwin_server_decoration, org_kde_kwin_server_decoration_manager, xdg_surface, xdg_toplevel, zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1};

/// Lo que mide de alto la barra (Material 3: la de una ventana compacta).
pub const ALTO_BARRA: i32 = 40;
/// Radio de las esquinas de arriba de la barra (y de la sombra).
pub const RADIO_MARCO: i32 = 8;
/// S50: las llaves de los temas que cambian el marco (las mismas que `kit::tema::TERMINAL`, `ZAFIRO`, `AMBAR` y `OCHO`;
/// el compositor no usa el kit). Terminal, con las esquinas casi rectas (como `kit::tema::estilo`); los otros, con el marco
/// entero (y Ocho colores, de esquinas rectas).
pub const TEMA_TERMINAL: u32 = 0xff9b_ff7f;
pub const TEMA_ZAFIRO: u32 = 0xff2f_5f9e;
pub const TEMA_AMBAR: u32 = 0xffd9_8a1c;
pub const TEMA_OCHO: u32 = 0xff3b_67a2;
pub const RADIO_TERMINAL: i32 = 2;

/// S50: lo que mide el marco de una ventana con el tema de ahora y dónde van sus botones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MedidasMarco {
    /// La barra de título.
    pub alto: i32,
    /// El radio de las esquinas de arriba (y el de las de abajo, si no hay pie).
    pub radio: i32,
    /// El borde de abajo, del que se tira para cambiar el tamaño (0: no hay).
    pub pie: i32,
    /// La línea de los lados, por fuera de la ventana (0: no hay).
    pub lado: i32,
    /// El ancho de cada botón de la barra, de arriba abajo de ella, con cerrar a la izquierda y, a la derecha, agrandar y
    /// mandar al fondo, como en el Amiga. 0: los de siempre (cuadrados de `LADO_BOTON`: agrandar y cerrar, a la derecha).
    pub gadget: i32,
}

const MARCOS: [MedidasMarco; 4] = [
    MedidasMarco { alto: ALTO_BARRA, radio: RADIO_MARCO, pie: 0, lado: 0, gadget: 0 },
    MedidasMarco { alto: ALTO_BARRA, radio: RADIO_TERMINAL, pie: 0, lado: 0, gadget: 0 },
    // La barra y el pie suman lo que la barra de siempre: al cambiar de tema, lo de dentro no cambia de tamaño.
    MedidasMarco { alto: 32, radio: RADIO_MARCO, pie: 8, lado: 1, gadget: 33 },
    MedidasMarco { alto: 32, radio: 0, pie: 8, lado: 1, gadget: 33 },
];
/// Lo que se coge de una esquina de abajo, en el pie, para cambiar a la vez el ancho y el alto.
const ESQUINA_PIE: i32 = 24;

#[cfg(not(test))]
mod actual {
    use core::sync::atomic::{AtomicUsize, Ordering};
    static ACTUAL: AtomicUsize = AtomicUsize::new(0);
    pub fn leer() -> usize {
        ACTUAL.load(Ordering::Relaxed)
    }
    pub fn poner(n: usize) {
        ACTUAL.store(n, Ordering::Relaxed);
    }
}
/// En las pruebas, uno por hilo: van varias a la vez, cada una con su tema.
#[cfg(test)]
mod actual {
    extern crate std;
    use core::cell::Cell;
    std::thread_local! { static ACTUAL: Cell<usize> = const { Cell::new(0) }; }
    pub fn leer() -> usize {
        ACTUAL.with(Cell::get)
    }
    pub fn poner(n: usize) {
        ACTUAL.with(|a| a.set(n));
    }
}

/// Las medidas del marco con el tema de ahora.
pub fn medidas() -> MedidasMarco {
    MARCOS[actual::leer()]
}

/// El radio de las esquinas de las ventanas con el tema de ahora.
pub fn radio_marco() -> i32 {
    medidas().radio
}

/// Lo llama el compositor al cambiar el tema del sistema. Da las medidas del marco de antes.
pub fn poner_tema(color: u32) -> MedidasMarco {
    let antes = medidas();
    actual::poner(match color | 0xff00_0000 {
        TEMA_TERMINAL => 1,
        TEMA_ZAFIRO | TEMA_AMBAR => 2,
        TEMA_OCHO => 3,
        _ => 0,
    });
    antes
}
/// El botón de cerrar: un cuadrado de este lado, a `MARGEN_BOTON` del borde derecho, centrado en la barra.
pub const LADO_BOTON: i32 = 32;
pub const MARGEN_BOTON: i32 = 4;
/// Lo que se puede coger por fuera de una ventana con la barra de DashOS para redimensionarla (caja-linux-grandes).
pub const BORDE: i32 = 6;
/// Los modos de `zxdg_toplevel_decoration_v1`.
pub const MODO_CLIENTE: u32 = 1;
pub const MODO_SERVIDOR: u32 = 2;
/// Los modos de `org_kde_kwin_server_decoration` (el protocolo de KDE que mira GTK 3): ninguna barra, la del programa o
/// la del compositor.
pub const KDE_NINGUNA: u32 = 0;
pub const KDE_CLIENTE: u32 = 1;
pub const KDE_SERVIDOR: u32 = 2;
/// Errores de `zxdg_toplevel_decoration_v1`.
pub const DECO_BUFER: u32 = 0;
pub const DECO_YA_HECHA: u32 = 1;
pub const DECO_MODO: u32 = 3;

/// Quien pinta el marco: píxeles ARGB premultiplicados (ancho × alto, seguidos), ancho, alto, título, si tiene el
/// teclado y el tema del sistema (color y si es oscuro). Lo alto es lo de la barra y, debajo, seguido, lo del pie
/// (`medidas()`): la misma imagen lleva los dos.
/// La marca de la caja dentro de la barra (S29, sin solapa: lo pidió el usuario el 2026-11-13): texto, color de la
/// pastilla y color de su letra.
pub type MarcaBarra = Option<(&'static str, u32, u32)>;
pub type Pintor = Box<dyn FnMut(&mut [u32], i32, i32, &str, bool, (u32, bool), MarcaBarra)>;

/// La barra pintada de una ventana.
#[derive(Default)]
pub struct Marco {
    /// La barra y, debajo, el pie: ARGB premultiplicado, en bytes (como un búfer de `wl_shm`).
    pub px: Vec<u8>,
    /// S50: la línea de un lado (los dos son iguales), del alto de la ventana.
    pub px_lado: Vec<u8>,
    /// Dónde se pintó la barra la última vez (para dañar donde estaba al moverse o irse).
    pub rect: Rect,
    /// S50: dónde están el pie y los dos lados (vacíos si el tema no los lleva).
    pub resto: [Rect; 3],
    pintado: Option<(String, bool, i32, (u32, bool), Option<&'static str>)>,
}

/// Dónde cae un punto de la barra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zona {
    Barra,
    Cerrar,
    /// El botón de maximizar (y de volver), a la izquierda del de cerrar (caja-linux-grandes).
    Maximizar,
    /// S50: el de mandar la ventana al fondo, detrás de las demás (solo con los botones como en el Amiga).
    AlFondo,
}

/// La zona de la barra de `ancho` en (x, y), relativos a su esquina.
pub fn zona(ancho: i32, x: i32, y: i32) -> Zona {
    let g = medidas().gadget;
    if g > 0 {
        return match x {
            x if x < g => Zona::Cerrar,
            x if x >= ancho - g => Zona::AlFondo,
            x if x >= ancho - 2 * g => Zona::Maximizar,
            _ => Zona::Barra,
        };
    }
    let bx = ancho - MARGEN_BOTON - LADO_BOTON;
    let by = (ALTO_BARRA - LADO_BOTON) / 2;
    let en = |bx: i32| x >= bx && x < bx + LADO_BOTON && y >= by && y < by + LADO_BOTON;
    if en(bx) {
        Zona::Cerrar
    } else if en(bx - LADO_BOTON) {
        Zona::Maximizar
    } else {
        Zona::Barra
    }
}

/// Los bordes (los de `xdg_toplevel.resize_edge`: 1 arriba, 2 abajo, 4 izquierda, 8 derecha) por los que se coge una
/// ventana que ocupa `v` si el cursor está en (x, y), en la franja de `BORDE` de fuera; 0 si no está ahí.
pub fn bordes(v: Rect, x: i32, y: i32) -> u32 {
    let fuera = Rect { x: v.x - BORDE, y: v.y - BORDE, w: v.w + 2 * BORDE, h: v.h + 2 * BORDE };
    if !fuera.tiene(x, y) || v.tiene(x, y) {
        return 0;
    }
    let mut b = 0;
    if y < v.y {
        b |= 1;
    }
    if y >= v.y + v.h {
        b |= 2;
    }
    if x < v.x {
        b |= 4;
    }
    if x >= v.x + v.w {
        b |= 8;
    }
    b
}

/// S50: los bordes por los que se coge una ventana desde su pie (`pie`): el de abajo, y cerca de una esquina también el de
/// ese lado. 0 si (x, y) no está en él.
fn borde_del_pie(pie: Rect, x: i32, y: i32) -> u32 {
    if !pie.tiene(x, y) {
        return 0;
    }
    2 | if x < pie.x + ESQUINA_PIE { 4 } else { 0 } | if x >= pie.x + pie.w - ESQUINA_PIE { 8 } else { 0 }
}

/// La barra sin letras (sin pintor): el color de superficie de Material 3, las esquinas de arriba transparentes y una
/// X en el botón.
pub fn pintar_sencillo(px: &mut [u32], w: i32, h: i32, _titulo: &str, activa: bool, (_, oscuro): (u32, bool), marca: MarcaBarra) {
    let fondo = match (oscuro, activa) {
        (true, true) => 0xff2b_2930,
        (true, false) => 0xff21_1f26,
        (false, true) => 0xffec_e6f0,
        (false, false) => 0xfff7_f2fa,
    };
    let tinta = if oscuro { 0xffe6_e0e9 } else { 0xff1d_1b20 };
    px.fill(fondo);
    // Las esquinas de arriba, fuera del círculo: transparentes.
    let r = radio_marco().min(w / 2).min(h);
    for y in 0..r {
        for x in 0..r {
            let (dx, dy) = (r - x, r - y);
            if dx * dx + dy * dy > r * r {
                px[(y * w + x) as usize] = 0;
                px[(y * w + w - 1 - x) as usize] = 0;
            }
        }
    }
    // La marca de la caja: una pastilla lisa de su color a 12 de la izquierda (con el pintor del compositor lleva letras).
    if let Some((_, color, _)) = marca {
        for y in (h / 2 - 8).max(0)..(h / 2 + 8).min(h) {
            for x in 12..(12 + 28).min(w) {
                px[(y * w + x) as usize] = color;
            }
        }
    }
    // La X del botón de cerrar: dos diagonales de 12 px. Y el cuadrado del de maximizar, de 10 px.
    let (cx, cy) = (w - MARGEN_BOTON - LADO_BOTON / 2, h / 2);
    let mx = cx - LADO_BOTON;
    let mut puntos = Vec::new();
    for d in -6..6 {
        puntos.extend([(cx + d, cy + d), (cx + d, cy - d - 1)]);
    }
    for d in -5..5 {
        puntos.extend([(mx + d, cy - 5), (mx + d, cy + 4), (mx - 5, cy + d), (mx + 4, cy + d)]);
    }
    for (x, y) in puntos {
        if x >= 0 && x < w && y >= 0 && y < h {
            px[(y * w + x) as usize] = tinta;
        }
    }
}

/// Si la ventana `sup` lleva la barra de DashOS: es una ventana (`xdg_toplevel`) con el modo del compositor.
pub(super) fn con_barra(c: &DeCliente, sup: u32) -> bool {
    c.superficies.get(&sup).and_then(|s| s.rol).and_then(|rol| c.xdg.get(&rol)).is_some_and(|x| x.ssd && x.toplevel.is_some() && x.antes_de_pantalla.is_none())
}

/// Dónde está la barra de la ventana `sup`, si la lleva y se ve.
pub fn barra_de(c: &DeCliente, sup: u32) -> Option<Rect> {
    if !con_barra(c, sup) {
        return None;
    }
    let (r, m) = (rect_de(c, sup)?, medidas());
    Some(Rect { x: r.x.saturating_sub(m.lado), y: r.y.saturating_sub(m.alto), w: r.w.saturating_add(2 * m.lado), h: m.alto })
}

/// S50: lo demás del marco de la ventana `sup`: el pie y los dos lados (vacíos si el tema no los lleva, o la ventana no
/// lleva la barra de DashOS).
pub fn resto_de(c: &DeCliente, sup: u32) -> [Rect; 3] {
    let m = medidas();
    match rect_de(c, sup) {
        Some(r) if (m.pie > 0 || m.lado > 0) && con_barra(c, sup) => [
            Rect { x: r.x.saturating_sub(m.lado), y: r.y.saturating_add(r.h), w: r.w.saturating_add(2 * m.lado), h: m.pie },
            Rect { x: r.x.saturating_sub(m.lado), y: r.y, w: m.lado, h: r.h },
            Rect { x: r.x.saturating_add(r.w), y: r.y, w: m.lado, h: r.h },
        ],
        _ => Default::default(),
    }
}

/// Lo que ocupa la ventana `sup` con su marco.
pub fn ventana_de(c: &DeCliente, sup: u32) -> Option<Rect> {
    let r = rect_de(c, sup)?;
    let m = medidas();
    Some(match barra_de(c, sup) {
        Some(b) => Rect { x: b.x, y: b.y, w: b.w, h: r.h.saturating_add(m.alto + m.pie) },
        None => r,
    })
}

/// Lo que el marco de DashOS quita a la ventana `sup`, si lo lleva: a cada lado, arriba, y en total de ancho y de alto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grosor {
    pub lado: i32,
    pub arriba: i32,
    pub ancho: i32,
    pub alto: i32,
}

pub fn grosor(lo_lleva: bool) -> Grosor {
    if !lo_lleva {
        return Grosor::default();
    }
    let m = medidas();
    Grosor { lado: m.lado, arriba: m.alto, ancho: 2 * m.lado, alto: m.alto + m.pie }
}

impl<M: Memorias> Escena<M> {
    /// Pinta las barras que cambiaron (antes de componer) y daña donde estaban las que se movieron o se fueron.
    pub(super) fn pintar_marcos(&mut self) {
        let tema = self.tema;
        let teclado = self.teclado;
        let mut vivos: Vec<(Cliente, u32)> = Vec::new();
        for &(c, sup) in &self.orden {
            let Some(cli) = self.clientes.get(&c) else { continue };
            let Some(b) = barra_de(cli, sup) else { continue };
            let titulo = cli.superficies.get(&sup).and_then(|s| s.rol).and_then(|r| cli.xdg.get(&r)).map_or("", |x| x.titulo.as_str());
            // Las de las cajas, sin pastilla (lo pidió el usuario el 2026-12-04: llevan el borde neutro de `efectos`).
            let marca: MarcaBarra = if self.de_desarrollo.contains(&c) && !self.es_de_caja(c) {
                Some((crate::escena::marca::TEXTO_DESARROLLO, crate::escena::marca::COLOR_DESARROLLO, crate::escena::marca::TINTA_DESARROLLO))
            } else {
                None
            };
            let clave = (String::from(titulo), teclado == Some((c, sup)), b.w, tema, marca.map(|m| m.0));
            vivos.push((c, sup));
            let m = self.marcos.entry((c, sup)).or_default();
            let resto = resto_de(cli, sup);
            if m.rect != b || m.resto != resto {
                self.danos.push(m.rect);
                self.danos.push(b);
                self.danos.extend(m.resto.iter().chain(&resto).filter(|r| !r.vacio()).copied());
                m.rect = b;
                m.resto = resto;
            }
            let medidas = medidas();
            let alto = medidas.alto + medidas.pie;
            if m.pintado.as_ref() != Some(&clave) {
                let mut px = alloc::vec![0u32; (b.w as usize) * alto as usize];
                match &mut self.pintor {
                    Some(p) => p(&mut px, b.w, alto, &clave.0, clave.1, tema, marca),
                    None => pintar_sencillo(&mut px, b.w, alto, &clave.0, clave.1, tema, marca),
                }
                m.px = px.iter().flat_map(|p| p.to_le_bytes()).collect();
                m.px_lado.clear();
                m.pintado = Some(clave);
                self.danos.push(b);
                self.danos.extend(resto.iter().filter(|r| !r.vacio()).copied());
            }
            // Los lados, del color de la línea de la barra (su primer píxel de la última fila).
            let pide = (resto[1].w * resto[1].h * 4) as usize;
            if m.px_lado.len() != pide {
                let en = ((medidas.alto - 1) * b.w * 4) as usize;
                let linea: Vec<u8> = m.px.get(en..en + 4).map_or(alloc::vec![0, 0, 0, 255], Vec::from);
                m.px_lado = linea.into_iter().cycle().take(pide).collect();
            }
        }
        let danos = &mut self.danos;
        self.marcos.retain(|k, m| {
            let sigue = vivos.contains(k);
            if !sigue {
                danos.push(m.rect);
                danos.extend(m.resto.iter().filter(|r| !r.vacio()).copied());
            }
            sigue
        });
    }

    /// Si en (x, y) lo de más arriba es la franja de fuera de una ventana con la barra de DashOS (y sin maximizar):
    /// cuál y por qué bordes se coge para redimensionarla (caja-linux-grandes).
    pub(super) fn borde_bajo(&self, x: i32, y: i32) -> Option<((Cliente, u32), u32)> {
        for (c, raiz) in self.raices().into_iter().rev() {
            let cli = &self.clientes[&c];
            let libre = cli.superficies.get(&raiz).and_then(|s| s.rol).and_then(|r| cli.xdg.get(&r)).is_some_and(|x| x.antes_de_maximizar.is_none());
            if let Some(v) = ventana_de(cli, raiz)
                && con_barra(cli, raiz)
                && libre
            {
                let b = match bordes(v, x, y) {
                    0 => borde_del_pie(resto_de(cli, raiz)[0], x, y),
                    b => b,
                };
                if b != 0 {
                    return Some(((c, raiz), b));
                }
                if v.tiene(x, y) {
                    return None;
                }
            }
            let Some((sx, sy)) = cli.superficies.get(&raiz).and_then(|s| s.sitio) else { continue };
            let mut a = Vec::new();
            arbol(cli, raiz, sx, sy, &mut a);
            if a.iter().any(|&(id, _, _)| rect_de(cli, id).is_some_and(|r| r.tiene(x, y))) {
                return None;
            }
        }
        None
    }

    /// El cambio de marco al poner el tema `color`, para las pruebas.
    #[cfg(test)]
    pub fn cambiar_marcos_para_pruebas(&mut self, color: u32) {
        let antes = poner_tema(color);
        self.cambiar_marcos(antes);
    }

    /// `borde_bajo`, para las pruebas.
    #[cfg(test)]
    pub fn borde_bajo_para_pruebas(&self, x: i32, y: i32) -> Option<((Cliente, u32), u32)> {
        self.borde_bajo(x, y)
    }

    /// Si en (x, y) lo de más arriba es la barra de una ventana: cuál y en qué zona.
    pub(super) fn barra_bajo(&self, x: i32, y: i32) -> Option<((Cliente, u32), Zona)> {
        for (c, raiz) in self.raices().into_iter().rev() {
            let cli = &self.clientes[&c];
            if let Some(b) = barra_de(cli, raiz) {
                if b.tiene(x, y) {
                    return Some(((c, raiz), zona(b.w, x - b.x, y - b.y)));
                }
                // S50: el pie y los lados son de esta ventana, no de la de debajo. Maximizada, el pie no cambia su tamaño:
                // pulsar en él es como pulsar en la barra (la trae delante).
                let resto = resto_de(cli, raiz);
                if resto.iter().any(|r| r.tiene(x, y)) {
                    return self.borde_bajo(x, y).is_none().then_some(((c, raiz), Zona::Barra));
                }
            }
            let Some((sx, sy)) = cli.superficies.get(&raiz).and_then(|s| s.sitio) else { continue };
            let mut a = Vec::new();
            arbol(cli, raiz, sx, sy, &mut a);
            if a.iter().any(|&(id, _, _)| rect_de(cli, id).is_some_and(|r| r.tiene(x, y))) {
                return None;
            }
        }
        None
    }
}

impl<M: Memorias> PorCliente<'_, M> {
    /// Las peticiones de las decoraciones. `None` si la interfaz no es suya.
    pub(super) fn decoraciones(&mut self, con: &mut Conexion, interfaz: &str, objeto: u32, orden: u16, args: &[Valor]) -> Option<Result<(), ErrorProtocolo>> {
        let escena = &mut *self.escena;
        let yo = escena.clientes.get_mut(&self.cliente)?;
        match (interfaz, orden) {
            ("zxdg_decoration_manager_v1", zxdg_decoration_manager_v1::req::GET_TOPLEVEL_DECORATION) => {
                let (id, toplevel) = (args[0].uint(), args[1].uint());
                let version = con.objetos.get(&id).map_or(1, |o| o.version);
                let Some(x) = yo.xdg.values_mut().find(|x| x.toplevel == Some(toplevel)) else {
                    return Some(Err(ErrorProtocolo::new(id, DECO_YA_HECHA, "no es una ventana")));
                };
                if x.deco.is_some() {
                    return Some(Err(ErrorProtocolo::new(id, DECO_YA_HECHA, "la ventana ya tiene decoración")));
                }
                let con_bufer = yo.superficies.get(&x.superficie).is_some_and(|s| s.bufer.is_some());
                if version < 2 && con_bufer {
                    return Some(Err(ErrorProtocolo::new(id, DECO_BUFER, "decoración de una ventana con búfer")));
                }
                x.deco = Some(id);
            }
            ("zxdg_toplevel_decoration_v1", zxdg_toplevel_decoration_v1::req::SET_MODE | zxdg_toplevel_decoration_v1::req::UNSET_MODE) => {
                let modo = if orden == zxdg_toplevel_decoration_v1::req::SET_MODE { args[0].uint() } else { MODO_SERVIDOR };
                if modo != MODO_CLIENTE && modo != MODO_SERVIDOR {
                    return Some(Err(ErrorProtocolo::new(objeto, DECO_MODO, "modo que no existe")));
                }
                let Some((&rol, x)) = yo.xdg.iter_mut().find(|(_, x)| x.deco == Some(objeto)) else { return Some(Ok(())) };
                x.ssd = modo == MODO_SERVIDOR;
                x.deco_modo = Some(modo);
                con.salida.empezar(objeto, zxdg_toplevel_decoration_v1::ev::CONFIGURE).uint(modo).fin();
                // Ya configurada (o esperando su primer ack): un configure más con el modo nuevo. Si no, va con el
                // primero, tras su primer commit.
                if let Some(t) = x.toplevel
                    && (x.configurada || !x.pedidos.is_empty())
                {
                    let serie = con.serie_nueva();
                    let mut estados = Vec::new();
                    if x.antes_de_maximizar.is_some() {
                        estados.extend_from_slice(&1u32.to_le_bytes());
                    }
                    if escena.teclado.is_some_and(|k| k.0 == self.cliente && k.1 == x.superficie) {
                        estados.extend_from_slice(&4u32.to_le_bytes());
                    }
                    con.salida.empezar(t, xdg_toplevel::ev::CONFIGURE).int(0).int(0).array(&estados).fin();
                    con.salida.empezar(rol, xdg_surface::ev::CONFIGURE).uint(serie).fin();
                    x.pedidos.push(serie);
                }
            }
            // GTK 3 (pruebas de uso, 2026-12-11): `org_kde_kwin_server_decoration`. Al crearla, el modo de serie (la barra
            // de DashOS); el programa pide después el que quiere (el suyo si tiene barra propia, como una de GTK con
            // botones), y se le contesta con el que vale. Un modo que no existe, el de serie.
            ("org_kde_kwin_server_decoration_manager", org_kde_kwin_server_decoration_manager::req::CREATE) => {
                let (id, sup) = (args[0].uint(), args[1].uint());
                yo.kde.insert(id, sup);
                con.salida.empezar(id, org_kde_kwin_server_decoration::ev::MODE).uint(KDE_SERVIDOR).fin();
                poner_kde(con, escena, self.cliente, sup, true);
            }
            ("org_kde_kwin_server_decoration", org_kde_kwin_server_decoration::req::REQUEST_MODE) => {
                let Some(&sup) = yo.kde.get(&objeto) else { return Some(Ok(())) };
                let modo = match args[0].uint() {
                    m @ (KDE_NINGUNA | KDE_CLIENTE) => m,
                    _ => KDE_SERVIDOR,
                };
                con.salida.empezar(objeto, org_kde_kwin_server_decoration::ev::MODE).uint(modo).fin();
                poner_kde(con, escena, self.cliente, sup, modo == KDE_SERVIDOR);
            }
            ("zxdg_decoration_manager_v1" | "zxdg_toplevel_decoration_v1" | "org_kde_kwin_server_decoration_manager" | "org_kde_kwin_server_decoration", _) => {}
            _ => return None,
        }
        Some(Ok(()))
    }

    /// Una decoración destruida: la ventana vuelve a pintarse la suya.
    pub(super) fn decoracion_destruida(&mut self, objeto: u32) {
        if let Some(yo) = self.escena.clientes.get_mut(&self.cliente)
            && let Some(sup) = yo.kde.remove(&objeto)
        {
            yo.kde_modo.remove(&sup);
            if let Some(x) = yo.xdg.values_mut().find(|x| x.superficie == sup && x.deco.is_none()) {
                x.ssd = false;
            }
        }
        if let Some(yo) = self.escena.clientes.get_mut(&self.cliente)
            && let Some(x) = yo.xdg.values_mut().find(|x| x.deco == Some(objeto))
        {
            x.deco = None;
            x.ssd = false;
        }
    }
}

/// GTK 3: la barra de DashOS (`ssd`) o la del programa para la ventana de la superficie `sup`. Si ya es una ventana
/// configurada y cambia, un configure más (lo que le cabe cambia con la barra), como con xdg-decoration; si aún no es
/// ventana, se aplica al serlo (`kde_modo`).
fn poner_kde<M: Memorias>(con: &mut Conexion, escena: &mut Escena<M>, cliente: Cliente, sup: u32, ssd: bool) {
    let teclado = escena.teclado;
    let Some(yo) = escena.clientes.get_mut(&cliente) else { return };
    yo.kde_modo.insert(sup, ssd);
    let Some((&rol, x)) = yo.xdg.iter_mut().find(|(_, x)| x.superficie == sup) else { return };
    if x.deco.is_some() || x.ssd == ssd {
        return;
    }
    x.ssd = ssd;
    if let Some(t) = x.toplevel
        && (x.configurada || !x.pedidos.is_empty())
    {
        let serie = con.serie_nueva();
        let mut estados = Vec::new();
        if x.antes_de_maximizar.is_some() {
            estados.extend_from_slice(&1u32.to_le_bytes());
        }
        if teclado.is_some_and(|k| k.0 == cliente && k.1 == x.superficie) {
            estados.extend_from_slice(&4u32.to_le_bytes());
        }
        con.salida.empezar(t, xdg_toplevel::ev::CONFIGURE).int(0).int(0).array(&estados).fin();
        con.salida.empezar(rol, xdg_surface::ev::CONFIGURE).uint(serie).fin();
        x.pedidos.push(serie);
    }
}
