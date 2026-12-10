//! El cursor del ratón, del lado de la escena (lo pidió el usuario, 2026-12-09): el que pone el compositor y el que
//! piden los programas.
//!
//! - **El del compositor**: la flecha; en la franja de redimensionar de una ventana con la barra de DashOS, y mientras
//!   se redimensiona, la flecha de ese borde; arrastrando una ventana, la de mover. Con el estilo y el tamaño de
//!   Ajustes > Apariencia (`cursores::Cursores`, `dashos_tema_v1.cursores`).
//! - **El de un programa**: `wl_pointer.set_cursor` (una superficie con su búfer y su punto caliente; sin superficie,
//!   oculto) o `wp_cursor_shape_device_v1.set_shape` (una forma con nombre, dibujada con el estilo de Apariencia). Vale
//!   solo con el número de serie del último `enter` que recibió y mientras el puntero sigue en su superficie: al salir
//!   (o al entrar otra vez, hasta que lo vuelva a pedir), el del compositor. Redimensionando o arrastrando, también el
//!   del compositor.
//! - **Los daños**: al componer se mira qué cursor toca y dónde; si cambia (otra imagen, otro sitio, otra fase de una
//!   animada), se daña donde estaba y donde está.

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

use super::{Cliente, Escena, PorCliente, Rect};
use crate::cursores::{forma, Estilo, Imagen, Tamano, MAX_LADO, NOMBRES};
use crate::servidor::{Conexion, ErrorProtocolo};
use crate::shm::{Bufer, Memorias, ARGB8888};
use crate::tablas::{dashos_tema_v1, wl_pointer, wp_cursor_shape_device_v1};
use crate::Valor;

/// Error de `wl_pointer` (de `wayland.xml`): la superficie ya tiene otro papel.
pub const ERROR_ROL: u32 = 0;
/// Error de `wp_cursor_shape_device_v1`: una forma que no existe (en su versión).
pub const ERROR_FORMA: u32 = 1;

/// Lo que pidió un programa para el cursor sobre sus superficies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pedido {
    /// Sin cursor (`set_cursor` sin superficie).
    Oculto,
    /// Una superficie suya con el papel de cursor.
    Superficie(u32),
    /// Una forma con nombre (número de cursor-shape).
    Forma(u32),
}

/// Una superficie con el papel de cursor: su punto caliente y su imagen, copiada de su búfer en cada commit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeSuperficie {
    pub punta: (i32, i32),
    pub img: Option<Rc<Imagen>>,
}

/// La imagen de un búfer de `wl_shm` (premultiplicado, como manda Wayland), con su punto caliente. `None` si es más
/// grande que `MAX_LADO`.
pub fn imagen_de_bufer(px: &[u8], b: Bufer, punta: (i32, i32)) -> Option<Imagen> {
    let (w, h) = (b.ancho as i32, b.alto as i32);
    if w <= 0 || h <= 0 || w > MAX_LADO || h > MAX_LADO {
        return None;
    }
    let mut v = Vec::with_capacity((w * h) as usize);
    for y in 0..h as usize {
        // `Shm::pixeles` da los bytes desde el principio del búfer.
        let fila = y * b.linea;
        let fila = px.get(fila..fila + 4 * w as usize)?;
        for o in fila.chunks_exact(4) {
            let c = u32::from_le_bytes([o[0], o[1], o[2], o[3]]);
            v.push(if b.formato == ARGB8888 { c } else { c | 0xff00_0000 });
        }
    }
    Some(Imagen::de_premultiplicados(w, h, punta, v.into_iter()))
}

/// La forma de redimensionar de unos bordes de `xdg_toplevel.resize_edge` (1 arriba, 2 abajo, 4 izquierda, 8 derecha).
pub fn forma_de_bordes(b: u32) -> u32 {
    match b {
        1 => forma::N_RESIZE,
        2 => forma::S_RESIZE,
        4 => forma::W_RESIZE,
        8 => forma::E_RESIZE,
        5 => forma::NW_RESIZE,
        10 => forma::SE_RESIZE,
        9 => forma::NE_RESIZE,
        6 => forma::SW_RESIZE,
        _ => forma::DEFAULT,
    }
}

impl<M: Memorias> Escena<M> {
    /// La forma que pone el compositor: la de redimensionar o mover si se está haciendo, la del borde si el ratón está
    /// en la franja de redimensionar de una ventana, y si no, la flecha.
    pub fn forma_del_compositor(&self) -> u32 {
        if let Some(r) = self.redimension {
            return forma_de_bordes(r.bordes);
        }
        if self.arrastre.is_some() {
            return forma::MOVE;
        }
        // S59: un panel del escritorio con Super.
        if let Some(g) = self.pn.gesto {
            return if g.bordes == 0 { forma::MOVE } else { forma_de_bordes(g.bordes) };
        }
        if self.botones == 0
            && self.bloqueo.is_none()
            && let Some((_, b)) = self.borde_bajo(self.cursor.0, self.cursor.1)
        {
            return forma_de_bordes(b);
        }
        forma::DEFAULT
    }

    /// Lo que pide el programa que tiene el puntero, si pidió algo (y no se está redimensionando ni arrastrando).
    pub fn pedido_cursor(&self) -> Option<(Cliente, Pedido)> {
        if self.redimension.is_some() || self.arrastre.is_some() || self.pn.gesto.is_some() {
            return None;
        }
        let (c, _) = self.puntero?;
        Some((c, self.clientes.get(&c)?.cursor?))
    }

    /// El cursor que se ve ahora (`None`: ninguno) y si se anima.
    pub(super) fn cursor_ahora(&mut self, ms: u32) -> Option<(Rc<Imagen>, bool)> {
        if !self.con_cursor {
            return None;
        }
        match self.pedido_cursor() {
            Some((_, Pedido::Oculto)) => None,
            Some((c, Pedido::Superficie(s))) => {
                let img = self.clientes.get(&c)?.superficies.get(&s)?.cursor.as_ref()?.img.clone()?;
                Some((img, false))
            }
            Some((_, Pedido::Forma(f))) => Some(self.cursores.imagen(f, ms)),
            None => {
                let f = self.forma_del_compositor();
                Some(self.cursores.imagen(f, ms))
            }
        }
    }

    /// Al componer, antes de mirar los daños: el cursor de ahora y, si cambió desde el último cuadro, los daños de
    /// donde estaba y de donde está. Lo que se pinta.
    pub(super) fn revisar_cursor(&mut self, ms: u32) -> Option<Rc<Imagen>> {
        let cur = self.cursor_ahora(ms);
        self.cursor_animado = cur.as_ref().is_some_and(|c| c.1);
        let ahora: Option<(Rect, Rc<Imagen>)> = cur.map(|(i, _)| (i.rect(self.cursor), i));
        let cambia = match (&self.cursor_visto, &ahora) {
            (None, None) => false,
            (Some(a), Some(b)) => a.0 != b.0 || !Rc::ptr_eq(&a.1, &b.1),
            _ => true,
        };
        if cambia {
            if let Some((r, _)) = &self.cursor_visto {
                self.danos.push(*r);
            }
            if let Some((r, _)) = &ahora {
                self.danos.push(*r);
            }
        }
        let img = ahora.as_ref().map(|a| a.1.clone());
        self.cursor_visto = ahora;
        img
    }

    /// Tras el commit de una superficie con el papel de cursor: su imagen, de su búfer (sin búfer, ninguna). Sus daños
    /// no cuentan para la pantalla (no está en ella): se tiran.
    pub(super) fn cursor_commit(&mut self, cliente: Cliente, sup: u32) {
        let Some(yo) = self.clientes.get_mut(&cliente) else { return };
        let Some(s) = yo.superficies.get(&sup) else { return };
        let Some(cs) = &s.cursor else { return };
        let punta = cs.punta;
        let img = s.bufer.and_then(|b| yo.shm.pixeles(b)).and_then(|(px, b)| imagen_de_bufer(px, b, punta)).map(Rc::new);
        let s = yo.superficies.get_mut(&sup).unwrap();
        s.danos.clear();
        if let Some(cs) = s.cursor.as_mut() {
            cs.img = img;
        }
    }

    /// Los avisos de `frame` de las superficies de cursor de todos (no están en la pantalla, pero sus programas
    /// esperan su turno para animarlas): tras cada cuadro.
    pub(super) fn avisos_de_cursores(&mut self, ms: u32, avisar: &mut dyn FnMut(Cliente, u32, u32)) {
        for (&c, cli) in self.clientes.iter_mut() {
            for s in cli.superficies.values_mut().filter(|s| s.cursor.is_some()) {
                for aviso in s.avisos.drain(..) {
                    avisar(c, aviso, ms);
                }
            }
        }
    }

    /// Ajustes > Apariencia: el estilo y el tamaño de los cursores propios.
    pub fn poner_cursores(&mut self, estilo: Estilo, tamano: Tamano) {
        self.cursores.poner(estilo, tamano);
    }
}

impl<M: Memorias> PorCliente<'_, M> {
    /// `wl_pointer.set_cursor`, `wp_cursor_shape_manager_v1`, `wp_cursor_shape_device_v1` y las peticiones de los
    /// cursores de `dashos_tema_v1`. `None` si la petición no es de aquí.
    pub(super) fn cursores(&mut self, con: &mut Conexion, interfaz: &str, objeto: u32, orden: u16, args: &[Valor]) -> Option<Result<(), ErrorProtocolo>> {
        let cliente = self.cliente;
        let escena = &mut *self.escena;
        match (interfaz, orden) {
            ("wl_pointer", wl_pointer::req::SET_CURSOR) => {
                let (serie, sup, punta) = (args[0].uint(), args[1].uint(), (args[2].int(), args[3].int()));
                let yo = escena.clientes.get_mut(&cliente)?;
                if sup != 0 {
                    let Some(s) = yo.superficies.get_mut(&sup) else { return Some(Ok(())) };
                    if s.rol.is_some() || s.madre.is_some() || s.capa.is_some() || s.bloqueo.is_some() || s.sitio.is_some() {
                        return Some(Err(ErrorProtocolo::new(objeto, ERROR_ROL, "la superficie ya tiene otro papel")));
                    }
                    // El papel se queda aunque el número de serie no valga (como en los demás compositores).
                    let cs = s.cursor.get_or_insert_with(Default::default);
                    if cs.punta != punta {
                        cs.punta = punta;
                        if let Some(img) = cs.img.as_mut() {
                            Rc::make_mut(img).punta = punta;
                        }
                    }
                }
                if yo.serie_entra == Some(serie) && escena.puntero.is_some_and(|p| p.0 == cliente) {
                    let (pedido, bit) = if sup == 0 { (Pedido::Oculto, 63) } else { (Pedido::Superficie(sup), 0) };
                    yo.cursor = Some(pedido);
                    if yo.cursores_dichos & 1 << bit == 0 {
                        yo.cursores_dichos |= 1 << bit;
                        let que = if sup == 0 { String::from("oculto") } else { alloc::format!("su superficie, punta ({}, {})", punta.0, punta.1) };
                        escena.registro_cursor.push(alloc::format!("el cliente {} pide el cursor {}", cliente, que));
                    }
                }
                Some(Ok(()))
            }
            ("wl_pointer", _) => None,
            ("wp_cursor_shape_manager_v1", _) => Some(Ok(())),
            ("wp_cursor_shape_device_v1", wp_cursor_shape_device_v1::req::SET_SHAPE) => {
                let (serie, f) = (args[0].uint(), args[1].uint());
                let tope = if con.objetos.get(&objeto).is_some_and(|o| o.version >= 2) { forma::MAX } else { forma::MAX_V1 };
                if !(1..=tope).contains(&f) {
                    return Some(Err(ErrorProtocolo::new(objeto, ERROR_FORMA, "forma de cursor que no existe")));
                }
                let yo = escena.clientes.get_mut(&cliente)?;
                if yo.serie_entra == Some(serie) && escena.puntero.is_some_and(|p| p.0 == cliente) {
                    yo.cursor = Some(Pedido::Forma(f));
                    if yo.cursores_dichos & 1 << f == 0 {
                        yo.cursores_dichos |= 1 << f;
                        escena.registro_cursor.push(alloc::format!("el cliente {} pide la forma {} ({})", cliente, f, NOMBRES[f as usize]));
                    }
                }
                Some(Ok(()))
            }
            ("wp_cursor_shape_device_v1", _) => Some(Ok(())),
            ("dashos_tema_v1", dashos_tema_v1::req::CURSORES) => {
                if !escena.ponen_tema.contains(&cliente) {
                    return Some(Err(ErrorProtocolo::new(objeto, 0, "solo el centro de control cambia los cursores")));
                }
                let (Some(e), Some(t)) = (Estilo::de_numero(args[0].uint()).filter(|e| *e != Estilo::Instalado), Tamano::de_numero(args[1].uint())) else {
                    return Some(Err(ErrorProtocolo::new(objeto, 0, "estilo o tamaño de cursor que no existe")));
                };
                escena.poner_cursores(e, t);
                escena.registro_cursor.push(alloc::format!("estilo {:?}, tamaño {:?}", e, t));
                Some(Ok(()))
            }
            ("dashos_tema_v1", dashos_tema_v1::req::CURSORES_INSTALADOS) => {
                let (llave, largo) = (args[1].uint(), args[2].uint() as usize);
                if !escena.ponen_tema.contains(&cliente) {
                    escena.memorias.soltar(llave, core::ptr::null(), 0);
                    return Some(Err(ErrorProtocolo::new(objeto, 0, "solo el centro de control cambia los cursores")));
                }
                let Some(t) = Tamano::de_numero(args[0].uint()) else {
                    escena.memorias.soltar(llave, core::ptr::null(), 0);
                    return Some(Err(ErrorProtocolo::new(objeto, 0, "tamaño de cursor que no existe")));
                };
                if largo == 0 || largo > crate::cursores::MAX_PAQUETE {
                    escena.memorias.soltar(llave, core::ptr::null(), 0);
                    return Some(Err(ErrorProtocolo::new(objeto, 0, "paquete de cursores de tamaño malo")));
                }
                let Some(base) = escena.memorias.proyectar(llave, largo) else {
                    escena.memorias.soltar(llave, core::ptr::null(), 0);
                    return Some(Err(ErrorProtocolo::new(objeto, 0, "paquete de cursores que no se puede proyectar")));
                };
                // `proyectar` da `largo` bytes legibles en `base` hasta `soltar`.
                let datos = unsafe { core::slice::from_raw_parts(base, largo) };
                let r = escena.cursores.poner_instaladas(t, datos);
                escena.memorias.soltar(llave, base, largo);
                escena.registro_cursor.push(match r {
                    Ok(n) => alloc::format!("tema instalado: {} formas, tamaño {:?}", n, t),
                    Err(e) => alloc::format!("tema instalado que no vale: {}", e),
                });
                Some(r.map(|_| ()).map_err(|e| ErrorProtocolo::new(objeto, 0, e)))
            }
            _ => None,
        }
    }
}
