//! Pruebas de los paneles del escritorio que se mueven y redimensionan con Super (S59,
//! `docs/diseño/S59-paneles-del-escritorio.md`): mover en vivo, redimensionar por un borde y con el botón derecho, los
//! mínimos, no salir de lo que dejan las barras, una ventana encima gana, sin Super no pasa nada, el lanzador no se
//! abre, cambiar de resolución, y lo hostil (una superficie que no es una capa suya, irse a medias, versiones viejas).

extern crate std;

use alloc::vec;
use alloc::vec::Vec;

use crate::escena::*;
use crate::servidor::*;
use crate::shm::{Memorias, XRGB8888};
use crate::tablas::{self, dashos_tema_v1, wl_compositor, wl_display, wl_registry, wl_shm, wl_shm_pool, wl_surface, xdg_surface, xdg_toplevel, xdg_wm_base, zwlr_layer_shell_v1, zwlr_layer_surface_v1};
use crate::Escritor;

#[derive(Default)]
struct Mem(alloc::collections::BTreeMap<u32, Vec<u8>>);
impl Memorias for Mem {
    fn proyectar(&mut self, llave: u32, _t: usize) -> Option<*const u8> {
        Some(self.0.entry(llave).or_insert_with(|| vec![0x40; 1 << 20]).as_ptr())
    }
    fn soltar(&mut self, _: u32, _: *const u8, _: usize) {}
    fn llave_con(&mut self, _datos: &'static [u8]) -> Option<u32> {
        Some(98)
    }
}

fn globales() -> [Global; 6] {
    [
        Global { nombre: 1, interfaz: &tablas::WL_COMPOSITOR, version: 6 },
        Global { nombre: 2, interfaz: &tablas::WL_SHM, version: 1 },
        Global { nombre: 3, interfaz: &tablas::XDG_WM_BASE, version: 6 },
        Global { nombre: 4, interfaz: &tablas::WL_SEAT, version: 7 },
        Global { nombre: 5, interfaz: &tablas::ZWLR_LAYER_SHELL_V1, version: 4 },
        Global { nombre: 6, interfaz: &tablas::DASHOS_TEMA_V1, version: 12 },
    ]
}

fn mandar(escena: &mut Escena<Mem>, con: &mut Conexion, c: Cliente, e: &Escritor) -> Vec<(u32, u16, Vec<u8>)> {
    con.juntador.meter(&e.bytes, &e.llaves).unwrap();
    con.atender(&globales(), &mut escena.de(c));
    assert!(con.roto.is_none(), "{:?}", con.roto);
    eventos(&con.sacar())
}

const SUPER: u8 = 0xE3;
const PANEL_SUP: u32 = 31;
const PANEL_CAPA: u32 = 32;

/// Un programa con el registro (2), el compositor (3), shm (4), las capas (30) y el tema (60, de la versión `v`); y
/// una capa suya de `capa` con `tam`, sus anclas, zona y márgenes, ya con su búfer (superficie 31, capa 32, pool 33 de
/// 1 MB, búfer 34).
#[allow(clippy::too_many_arguments)]
fn capa(escena: &mut Escena<Mem>, con: &mut Conexion, c: Cliente, v: u32, nivel: u32, nombre: &str, tam: (u32, u32), anclas: u32, zona: i32, margenes: [i32; 4]) {
    let mut e = Escritor::new();
    e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
    e.empezar(2, wl_registry::req::BIND).uint(1).texto(Some("wl_compositor")).uint(6).uint(3).fin();
    e.empezar(2, wl_registry::req::BIND).uint(2).texto(Some("wl_shm")).uint(1).uint(4).fin();
    e.empezar(2, wl_registry::req::BIND).uint(5).texto(Some("zwlr_layer_shell_v1")).uint(4).uint(30).fin();
    e.empezar(2, wl_registry::req::BIND).uint(6).texto(Some("dashos_tema_v1")).uint(v).uint(60).fin();
    e.empezar(3, wl_compositor::req::CREATE_SURFACE).uint(PANEL_SUP).fin();
    e.empezar(30, zwlr_layer_shell_v1::req::GET_LAYER_SURFACE).uint(PANEL_CAPA).uint(PANEL_SUP).uint(0).uint(nivel).texto(Some(nombre)).fin();
    e.empezar(PANEL_CAPA, zwlr_layer_surface_v1::req::SET_SIZE).uint(tam.0).uint(tam.1).fin();
    e.empezar(PANEL_CAPA, zwlr_layer_surface_v1::req::SET_ANCHOR).uint(anclas).fin();
    e.empezar(PANEL_CAPA, zwlr_layer_surface_v1::req::SET_EXCLUSIVE_ZONE).int(zona).fin();
    e.empezar(PANEL_CAPA, zwlr_layer_surface_v1::req::SET_MARGIN).int(margenes[0]).int(margenes[1]).int(margenes[2]).int(margenes[3]).fin();
    e.empezar(PANEL_SUP, wl_surface::req::COMMIT).fin();
    let ev = mandar(escena, con, c, &e);
    let conf = ev.iter().find(|x| (x.0, x.1) == (PANEL_CAPA, zwlr_layer_surface_v1::ev::CONFIGURE)).expect("sin configure");
    let serie = u32::from_le_bytes(conf.2[..4].try_into().unwrap());
    let (w, h) = (u32::from_le_bytes(conf.2[4..8].try_into().unwrap()), u32::from_le_bytes(conf.2[8..12].try_into().unwrap()));
    let mut e = Escritor::new();
    e.empezar(PANEL_CAPA, zwlr_layer_surface_v1::req::ACK_CONFIGURE).uint(serie).fin();
    e.empezar(4, wl_shm::req::CREATE_POOL).uint(33).llave(70 + c as u32).int(1 << 20).fin();
    e.empezar(33, wl_shm_pool::req::CREATE_BUFFER).uint(34).int(0).int(w as i32).int(h as i32).int(w as i32 * 4).uint(XRGB8888).fin();
    e.empezar(PANEL_SUP, wl_surface::req::ATTACH).uint(34).int(0).int(0).fin();
    e.empezar(PANEL_SUP, wl_surface::req::COMMIT).fin();
    mandar(escena, con, c, &e);
}

/// Declara la capa del programa `c` como panel que se mueve, con su mínimo.
fn movil(escena: &mut Escena<Mem>, con: &mut Conexion, c: Cliente, sup: u32, min: (u32, u32)) {
    let mut e = Escritor::new();
    e.empezar(60, dashos_tema_v1::req::PANEL_MOVIL).uint(sup).uint(min.0).uint(min.1).fin();
    mandar(escena, con, c, &e);
}

/// Una escena de 1000 × 600 con una barra arriba de 40 (el programa 2, que también recibe Super sola) y el panel del
/// programa 1: 200 × 150, en la capa de fondo, abajo a la izquierda con 20 de margen y sin zona (-1, como el de `fondo`),
/// declarado con 100 × 80 de mínimo.
fn preparar() -> (Escena<Mem>, Conexion, Conexion) {
    let mut escena = Escena::new(Mem::default(), 0);
    let mut pantalla = vec![0u32; 1000 * 600];
    escena.componer(&mut pantalla, 1000, 600, 1000, 0, &mut |_, _, _| {});
    let (mut panel, mut barra) = (Conexion::new(), Conexion::new());
    capa(&mut escena, &mut barra, 2, 12, 2, "barra", (0, 40), ARRIBA | IZQUIERDA | DERECHA, 40, [0; 4]);
    escena.barras.push(2);
    capa(&mut escena, &mut panel, 1, 12, 0, "monitor", (200, 150), ABAJO | IZQUIERDA, -1, [0, 0, 20, 20]);
    movil(&mut escena, &mut panel, 1, PANEL_SUP, (100, 80));
    (escena, panel, barra)
}

fn rect(escena: &Escena<Mem>, c: Cliente) -> (i32, i32, i32, i32) {
    let cli = &escena.clientes[&c];
    let s = &cli.superficies[&PANEL_SUP];
    let (x, y) = s.sitio.expect("sin sitio");
    let (_, b) = cli.shm.pixeles(s.bufer.unwrap()).unwrap();
    (x, y, b.ancho as i32, b.alto as i32)
}

/// Lleva el ratón a (x, y) con los botones `b`.
fn ir(escena: &mut Escena<Mem>, x: i32, y: i32, b: u8) -> Vec<(Cliente, Entrada)> {
    let (cx, cy) = escena.cursor;
    escena.raton(x - cx, y - cy, b)
}

#[test]
fn mover_con_super_y_el_izquierdo() {
    let (mut escena, mut panel, _barra) = preparar();
    assert_eq!(rect(&escena, 1), (20, 430, 200, 150));
    // Super sola, pulsada y soltada: el lanzador (para ver que el gesto luego lo anula).
    escena.tecla(SUPER, true);
    escena.tecla(SUPER, false);
    assert_eq!(core::mem::take(&mut escena.avisos_lanzador).len(), 1);
    // Super y el izquierdo en medio del panel; el ratón va 300 a la derecha y 100 arriba: el panel con él.
    ir(&mut escena, 120, 500, 0);
    escena.tecla(SUPER, true);
    let ev = ir(&mut escena, 120, 500, 1);
    assert!(ev.is_empty(), "el clic no llega a nadie: {ev:?}");
    assert!(escena.pn.gesto.is_some_and(|g| g.bordes == 0), "sin gesto de mover");
    ir(&mut escena, 300, 450, 1);
    ir(&mut escena, 420, 400, 1);
    assert_eq!(rect(&escena, 1), (320, 330, 200, 150), "no va con el ratón");
    assert!(escena.pn.guia.is_none(), "moviendo no hay guía");
    let k = &escena.clientes[&1].capas[&PANEL_CAPA].actual;
    assert_eq!((k.anclas, k.margenes), (ARRIBA | IZQUIERDA, [330, 0, 0, 320]));
    assert!(escena.pn.avisos.is_empty(), "el aviso, al soltar");
    // Al soltar, el aviso: respecto a la pantalla (zona -1), con lo que mide.
    ir(&mut escena, 420, 400, 0);
    escena.tecla(SUPER, false);
    assert!(escena.avisos_lanzador.is_empty(), "el gesto anula Super sola");
    let a = core::mem::take(&mut escena.pn.avisos);
    assert_eq!(a.len(), 1);
    assert_eq!((a[0].cliente, a[0].tema, a[0].sup), (1, 60, PANEL_SUP));
    assert_eq!(a[0].rect, Rect { x: 320, y: 330, w: 200, h: 150 });
    assert_eq!(a[0].base, (1000, 600));
    assert_eq!(a[0].nombre, "monitor");
    assert!(!a[0].redimensionado);
    // Por el protocolo: con la versión 12, `panel_movido`.
    avisar_panel_movido(&mut panel, &a[0]);
    let ev = eventos(&panel.sacar());
    assert_eq!(ev.len(), 1);
    assert_eq!((ev[0].0, ev[0].1), (60, dashos_tema_v1::ev::PANEL_MOVIDO));
    let n = |i: usize| u32::from_le_bytes(ev[0].2[4 * i..4 * i + 4].try_into().unwrap());
    assert_eq!([n(0), n(1), n(2), n(3), n(4), n(5), n(6)], [PANEL_SUP, 320, 330, 200, 150, 1000, 600]);
    // Un commit del programa (otro cuadro) no lo devuelve a su sitio.
    let mut e = Escritor::new();
    e.empezar(PANEL_SUP, wl_surface::req::DAMAGE).int(0).int(0).int(10).int(10).fin();
    e.empezar(PANEL_SUP, wl_surface::req::COMMIT).fin();
    mandar(&mut escena, &mut panel, 1, &e);
    assert_eq!(rect(&escena, 1), (320, 330, 200, 150));
}

#[test]
fn no_sale_de_lo_que_dejan_las_barras() {
    let (mut escena, _panel, _barra) = preparar();
    escena.tecla(SUPER, true);
    ir(&mut escena, 120, 500, 1);
    // Muy arriba a la izquierda: queda bajo la barra (40), pegado al borde.
    ir(&mut escena, -500, -500, 1);
    assert_eq!(rect(&escena, 1), (0, 40, 200, 150));
    // Muy abajo a la derecha: pegado a la esquina.
    ir(&mut escena, 5000, 5000, 1);
    assert_eq!(rect(&escena, 1), (800, 450, 200, 150));
    ir(&mut escena, 5000, 5000, 0);
    escena.tecla(SUPER, false);
    let a = core::mem::take(&mut escena.pn.avisos);
    assert_eq!(a[0].rect, Rect { x: 800, y: 450, w: 200, h: 150 });
}

#[test]
fn redimensionar_por_el_borde_con_guia() {
    let (mut escena, _panel, _barra) = preparar();
    // La esquina de abajo a la derecha (dentro de la franja): crece hacia abajo a la derecha. Pero abajo no cabe más
    // (el panel está a 20 del borde): solo 20.
    escena.tecla(SUPER, true);
    ir(&mut escena, 215, 575, 1);
    assert_eq!(escena.pn.gesto.map(|g| g.bordes), Some(ABAJO | DERECHA));
    ir(&mut escena, 315, 675, 1);
    assert_eq!(rect(&escena, 1), (20, 430, 200, 150), "el panel no cambia hasta soltar");
    assert_eq!(escena.pn.guia, Some(Rect { x: 20, y: 430, w: 300, h: 170 }));
    assert!(!escena.capas_guia().is_empty(), "la guía se pinta");
    ir(&mut escena, 315, 675, 0);
    escena.tecla(SUPER, false);
    assert!(escena.pn.guia.is_none());
    let a = core::mem::take(&mut escena.pn.avisos);
    assert_eq!(a[0].rect, Rect { x: 20, y: 430, w: 300, h: 170 });
    assert!(a[0].redimensionado);
    let k = &escena.clientes[&1].capas[&PANEL_CAPA].actual;
    assert_eq!((k.ancho, k.alto, k.anclas, k.margenes), (300, 170, ARRIBA | IZQUIERDA, [430, 0, 0, 20]));
    // El borde izquierdo, hacia dentro: no baja del mínimo (100).
    escena.tecla(SUPER, true);
    ir(&mut escena, 22, 500, 1);
    assert_eq!(escena.pn.gesto.map(|g| g.bordes), Some(IZQUIERDA));
    ir(&mut escena, 900, 500, 1);
    assert_eq!(escena.pn.guia, Some(Rect { x: 120, y: 430, w: 100, h: 150 }));
    ir(&mut escena, 900, 500, 0);
    escena.tecla(SUPER, false);
    assert_eq!(core::mem::take(&mut escena.pn.avisos)[0].rect, Rect { x: 120, y: 430, w: 100, h: 150 });
}

#[test]
fn redimensionar_con_el_derecho_desde_la_esquina_cercana() {
    let (mut escena, _panel, _barra) = preparar();
    // En el cuarto de arriba a la izquierda, con el derecho: se mueven el borde de arriba y el izquierdo.
    escena.tecla(SUPER, true);
    ir(&mut escena, 60, 470, 2);
    assert_eq!(escena.pn.gesto.map(|g| g.bordes), Some(ARRIBA | IZQUIERDA));
    ir(&mut escena, 50, 400, 2);
    assert_eq!(escena.pn.guia, Some(Rect { x: 10, y: 360, w: 210, h: 220 }));
    // El izquierdo no cuenta: el gesto es del derecho.
    ir(&mut escena, 50, 400, 3);
    assert!(escena.pn.gesto.is_some());
    ir(&mut escena, 50, 400, 0);
    escena.tecla(SUPER, false);
    assert_eq!(core::mem::take(&mut escena.pn.avisos)[0].rect, Rect { x: 10, y: 360, w: 210, h: 220 });
}

#[test]
fn una_ventana_encima_gana_y_sin_super_nada() {
    let (mut escena, mut panel, _barra) = preparar();
    // Sin Super: un clic en el panel no empieza nada.
    ir(&mut escena, 120, 500, 1);
    ir(&mut escena, 300, 300, 1);
    ir(&mut escena, 300, 300, 0);
    assert!(escena.pn.gesto.is_none() && escena.pn.avisos.is_empty());
    assert_eq!(rect(&escena, 1), (20, 430, 200, 150));
    // Una ventana del mismo programa encima del panel: Super y el izquierdo la arrastran a ella.
    let mut e = Escritor::new();
    e.empezar(2, wl_registry::req::BIND).uint(3).texto(Some("xdg_wm_base")).uint(6).uint(8).fin();
    e.empezar(33, wl_shm_pool::req::CREATE_BUFFER).uint(41).int(0).int(100).int(100).int(400).uint(XRGB8888).fin();
    e.empezar(3, wl_compositor::req::CREATE_SURFACE).uint(40).fin();
    e.empezar(8, xdg_wm_base::req::GET_XDG_SURFACE).uint(42).uint(40).fin();
    e.empezar(42, xdg_surface::req::GET_TOPLEVEL).uint(43).fin();
    e.empezar(43, xdg_toplevel::req::SET_TITLE).texto(Some("encima")).fin();
    e.empezar(40, wl_surface::req::COMMIT).fin();
    let ev = mandar(&mut escena, &mut panel, 1, &e);
    let serie = ev.iter().rev().find(|x| x.0 == 42).map(|x| u32::from_le_bytes(x.2[0..4].try_into().unwrap())).unwrap();
    let mut e = Escritor::new();
    e.empezar(42, xdg_surface::req::ACK_CONFIGURE).uint(serie).fin();
    e.empezar(40, wl_surface::req::ATTACH).uint(41).int(0).int(0).fin();
    e.empezar(40, wl_surface::req::COMMIT).fin();
    mandar(&mut escena, &mut panel, 1, &e);
    let (vx2, vy2) = escena.clientes[&1].superficies[&40].sitio.unwrap();
    // El panel, debajo de la ventana (arriba a la izquierda).
    escena.tecla(SUPER, true);
    ir(&mut escena, 120, 500, 1);
    ir(&mut escena, -500, -500, 1);
    ir(&mut escena, -500, -500, 0);
    escena.tecla(SUPER, false);
    escena.pn.avisos.clear();
    assert_eq!(rect(&escena, 1), (0, 40, 200, 150));
    assert!(vx2 + 50 < 200 && vy2 + 50 < 190, "la ventana no tapa el panel: ({vx2}, {vy2})");
    escena.tecla(SUPER, true);
    ir(&mut escena, vx2 + 50, vy2 + 50, 1);
    assert!(escena.pn.gesto.is_none(), "cogió el panel a través de la ventana");
    assert!(escena.arrastrando());
    ir(&mut escena, vx2 + 60, vy2 + 50, 0);
    // Con el derecho tampoco.
    ir(&mut escena, vx2 + 50, vy2 + 50, 2);
    assert!(escena.pn.gesto.is_none());
    ir(&mut escena, vx2 + 50, vy2 + 50, 0);
    escena.tecla(SUPER, false);
    assert_eq!(rect(&escena, 1), (0, 40, 200, 150));
}

#[test]
fn al_cambiar_de_resolucion_sigue_a_la_vista() {
    let (mut escena, _panel, _barra) = preparar();
    escena.tecla(SUPER, true);
    ir(&mut escena, 120, 500, 1);
    ir(&mut escena, 900, 520, 1);
    ir(&mut escena, 900, 520, 0);
    escena.tecla(SUPER, false);
    assert_eq!(rect(&escena, 1), (800, 450, 200, 150));
    // A 640 × 480: anclado arriba a la izquierda a (800, 450) quedaría fuera; el compositor lo mete dentro.
    let pantalla = |w, h| Salida { global: 0, nombre: "DASHOS-1".into(), descripcion: "prueba".into(), rect: Rect { x: 0, y: 0, w, h }, mhz: 60_000 };
    escena.poner_salidas(vec![pantalla(640, 480)]);
    assert_eq!(rect(&escena, 1), (440, 330, 200, 150));
    // Más pequeña que el panel: arriba a la izquierda de lo que dejan las barras (lo recorta el programa).
    escena.poner_salidas(vec![pantalla(150, 100)]);
    assert_eq!(rect(&escena, 1).0..rect(&escena, 1).2, 0..200);
    assert_eq!(rect(&escena, 1).1, 40);
    // Una capa que no se declaró, sí puede quedar fuera (como siempre).
    let mut otro = Conexion::new();
    capa(&mut escena, &mut otro, 3, 12, 0, "otra", (50, 50), ARRIBA | IZQUIERDA, -1, [0, 0, 0, 900]);
    assert_eq!(rect(&escena, 3).0, 900);
}

#[test]
fn hostiles_y_versiones() {
    let (mut escena, mut panel, mut barra) = preparar();
    // Una superficie que no es una capa, una que no existe y la de otro programa (los números son de cada uno): nada.
    let mut e = Escritor::new();
    e.empezar(3, wl_compositor::req::CREATE_SURFACE).uint(50).fin();
    mandar(&mut escena, &mut panel, 1, &e);
    movil(&mut escena, &mut panel, 1, 50, (10, 10));
    assert!(!escena.es_panel_movil(1, 50));
    assert!(!escena.es_panel_movil(2, PANEL_SUP));
    // La barra declara la suya con un mínimo absurdo: se recorta y vale (al menos 32).
    movil(&mut escena, &mut barra, 2, PANEL_SUP, (0, u32::MAX));
    assert!(escena.pn.moviles.iter().any(|m| m.cliente == 2 && m.min == (paneles::MINIMO, MAX_LADO)));
    // Con 0 y 0, deja de poderse.
    movil(&mut escena, &mut barra, 2, PANEL_SUP, (0, 0));
    assert!(!escena.es_panel_movil(2, PANEL_SUP));
    // Con versión 11, el aviso no sale.
    let mut viejo = Conexion::new();
    capa(&mut escena, &mut viejo, 4, 11, 0, "viejo", (60, 60), ARRIBA | DERECHA, -1, [100, 100, 0, 0]);
    let a = paneles::Aviso { cliente: 4, tema: 60, sup: PANEL_SUP, rect: Rect { x: 1, y: 2, w: 3, h: 4 }, base: (5, 6), nombre: "viejo".into(), redimensionado: false };
    avisar_panel_movido(&mut viejo, &a);
    assert!(eventos(&viejo.sacar()).is_empty());
    // El programa se va a mitad de un gesto: se corta, sin guía ni aviso, y el ratón vuelve a ir a los demás.
    escena.tecla(SUPER, true);
    ir(&mut escena, 215, 575, 1);
    ir(&mut escena, 300, 590, 1);
    assert!(escena.pn.guia.is_some());
    escena.adios(1);
    assert!(escena.pn.gesto.is_none() && escena.pn.guia.is_none() && escena.pn.moviles.iter().all(|m| m.cliente != 1));
    ir(&mut escena, 300, 590, 0);
    escena.tecla(SUPER, false);
    assert!(escena.pn.avisos.is_empty());
    // La sesión se bloquea a mitad: también se corta.
    let (mut escena, _panel, _barra) = preparar();
    escena.tecla(SUPER, true);
    ir(&mut escena, 120, 500, 1);
    escena.cortar_gesto_panel();
    ir(&mut escena, 400, 500, 0);
    assert_eq!(rect(&escena, 1), (20, 430, 200, 150));
}

/// Pruebas de uso (2026-12-12): un clic fuera del panel rápido abierto lo cierra (un aviso `panel`); dentro de él, o en
/// la barra (su botón ya lo cierra), no; ni sin el panel abierto, ni de otro programa con una capa "panel".
#[test]
fn un_clic_fuera_cierra_el_panel_rapido() {
    let mut escena = Escena::new(Mem::default(), 0);
    let mut pantalla = vec![0u32; 1000 * 600];
    escena.componer(&mut pantalla, 1000, 600, 1000, 0, &mut |_, _, _| {});
    let (mut barra, mut panel, mut otro) = (Conexion::new(), Conexion::new(), Conexion::new());
    capa(&mut escena, &mut barra, 2, 12, 2, "barra", (0, 40), ARRIBA | IZQUIERDA | DERECHA, 40, [0; 4]);
    escena.barras.push(2);
    escena.abren_panel.push(3);
    // Un programa cualquiera con una capa que se llama "panel": no es el panel rápido.
    capa(&mut escena, &mut otro, 4, 12, 0, "panel", (100, 100), ABAJO | IZQUIERDA, -1, [0; 4]);
    ir(&mut escena, 500, 300, 1);
    ir(&mut escena, 500, 300, 0);
    assert!(escena.avisos_panel.is_empty(), "sin el panel rápido abierto");
    // El panel rápido, abierto arriba a la derecha: 300 x 200 bajo la barra.
    capa(&mut escena, &mut panel, 3, 12, 2, "panel", (300, 200), ARRIBA | DERECHA, 0, [0; 4]);
    let (x, y, w, h) = rect(&escena, 3);
    // Dentro: nada.
    ir(&mut escena, x + w / 2, y + h / 2, 1);
    ir(&mut escena, x + w / 2, y + h / 2, 0);
    assert!(escena.avisos_panel.is_empty(), "un clic dentro lo cerró");
    // En la barra: nada (lo hace su botón).
    ir(&mut escena, 100, 20, 1);
    ir(&mut escena, 100, 20, 0);
    assert!(escena.avisos_panel.is_empty(), "un clic en la barra lo cerró");
    // Fuera: se cierra, una vez por clic (no al soltar).
    ir(&mut escena, 200, 400, 1);
    assert_eq!(core::mem::take(&mut escena.avisos_panel), [(3, 60)]);
    ir(&mut escena, 200, 400, 0);
    assert!(escena.avisos_panel.is_empty(), "al soltar, otra vez");
}
