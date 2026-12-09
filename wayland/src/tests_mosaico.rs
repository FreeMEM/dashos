//! Pruebas del mosaico del lado del compositor (S52, `docs/diseño/S52-mosaico.md`): meter y sacar con Super+Mayús+T,
//! dónde quedan y qué tamaño se les pide, las teclas del niri del usuario, las nuevas de un espacio en mosaico, cerrar
//! una de la tira y arrastrarla fuera. Hostiles: una de tamaño fijo no entra, y las teclas sin ventana no rompen nada.

extern crate std;

use alloc::vec;
use alloc::vec::Vec;

use crate::escena::*;
use crate::servidor::*;
use crate::shm::{Memorias, XRGB8888};
use crate::tablas::{self, wl_compositor, wl_display, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface, xdg_surface, xdg_toplevel, xdg_wm_base};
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

fn globales() -> [Global; 4] {
    [
        Global { nombre: 1, interfaz: &tablas::WL_COMPOSITOR, version: 6 },
        Global { nombre: 2, interfaz: &tablas::WL_SHM, version: 1 },
        Global { nombre: 3, interfaz: &tablas::XDG_WM_BASE, version: 6 },
        Global { nombre: 4, interfaz: &tablas::WL_SEAT, version: 7 },
    ]
}

fn mandar(escena: &mut Escena<Mem>, con: &mut Conexion, c: Cliente, e: &Escritor) {
    con.juntador.meter(&e.bytes, &e.llaves).unwrap();
    con.atender(&globales(), &mut escena.de(c));
    assert!(con.roto.is_none(), "{:?}", con.roto);
}

/// Una escena de 1000 × 600 y un programa con sus globales (registro 2, compositor 3, shm 4 con su pool 5,
/// xdg_wm_base 8, asiento 11 con teclado 13).
fn preparar() -> (Escena<Mem>, Conexion) {
    let mut escena = Escena::new(Mem::default(), 0);
    let mut pantalla = vec![0u32; 1000 * 600];
    escena.componer(&mut pantalla, 1000, 600, 1000, 0, &mut |_, _, _| {});
    let mut con = Conexion::new();
    let mut e = Escritor::new();
    e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
    for (n, nombre, v, id) in [(1, "wl_compositor", 6, 3), (2, "wl_shm", 1, 4), (3, "xdg_wm_base", 6, 8), (4, "wl_seat", 7, 11)] {
        e.empezar(2, wl_registry::req::BIND).uint(n).texto(Some(nombre)).uint(v).uint(id).fin();
    }
    e.empezar(11, wl_seat::req::GET_KEYBOARD).uint(13).fin();
    e.empezar(4, wl_shm::req::CREATE_POOL).uint(5).llave(70).int(100 * 100 * 4).fin();
    mandar(&mut escena, &mut con, 1, &e);
    con.sacar();
    (escena, con)
}

/// Una ventana de 100 × 100 en pantalla: superficie `base`, búfer `base+1`, xdg_surface `base+2`, toplevel `base+3`.
/// Con `fija`, de tamaño fijo (mínimo y máximo 100 × 100).
fn ventana(escena: &mut Escena<Mem>, con: &mut Conexion, base: u32, fija: bool) {
    let mut e = Escritor::new();
    e.empezar(5, wl_shm_pool::req::CREATE_BUFFER).uint(base + 1).int(0).int(100).int(100).int(400).uint(XRGB8888).fin();
    e.empezar(3, wl_compositor::req::CREATE_SURFACE).uint(base).fin();
    e.empezar(8, xdg_wm_base::req::GET_XDG_SURFACE).uint(base + 2).uint(base).fin();
    e.empezar(base + 2, xdg_surface::req::GET_TOPLEVEL).uint(base + 3).fin();
    if fija {
        e.empezar(base + 3, xdg_toplevel::req::SET_MIN_SIZE).int(100).int(100).fin();
        e.empezar(base + 3, xdg_toplevel::req::SET_MAX_SIZE).int(100).int(100).fin();
    }
    e.empezar(base, wl_surface::req::COMMIT).fin();
    mandar(escena, con, 1, &e);
    let ev = eventos(&con.sacar());
    let serie = ev.iter().rev().find(|x| x.0 == base + 2).map(|x| u32::from_le_bytes(x.2[0..4].try_into().unwrap())).unwrap();
    let mut e = Escritor::new();
    e.empezar(base + 2, xdg_surface::req::ACK_CONFIGURE).uint(serie).fin();
    e.empezar(base, wl_surface::req::ATTACH).uint(base + 1).int(0).int(0).fin();
    e.empezar(base, wl_surface::req::COMMIT).fin();
    mandar(escena, con, 1, &e);
    con.sacar();
    escena.revisar_mosaico();
}

/// Pulsa las teclas (usos de HID) en orden y las suelta al revés; lo que salió al pulsar la última.
fn teclas(escena: &mut Escena<Mem>, usos: &[u8]) -> Vec<(Cliente, Entrada)> {
    let mut ultimo = Vec::new();
    for &u in usos {
        ultimo = escena.tecla(u, true);
    }
    for &u in usos.iter().rev() {
        escena.tecla(u, false);
    }
    escena.revisar_mosaico();
    ultimo
}

const SUPER: u8 = 0xE3;
const MAYUS: u8 = 0xE1;
const ALT: u8 = 0xE2;
const T: u8 = 0x17;
const R: u8 = 0x15;
const Q: u8 = 0x14;
const DERECHA: u8 = 0x4F;
const IZQUIERDA: u8 = 0x50;
const H: u8 = 0x0B;

fn sitio(escena: &Escena<Mem>, sup: u32) -> Option<(i32, i32)> {
    escena.clientes[&1].superficies.get(&sup).and_then(|s| s.sitio)
}

fn configura(escena: &mut Escena<Mem>, xdg: u32) -> Option<(i32, i32)> {
    let p = core::mem::take(&mut escena.pendientes);
    p.iter().rev().find_map(|e| match e.1 {
        Entrada::Configura { xdg: x, ancho, alto, .. } if x == xdg => Some((ancho, alto)),
        _ => None,
    })
}

#[test]
fn meter_mover_y_sacar_con_teclas() {
    let (mut escena, mut con) = preparar();
    ventana(&mut escena, &mut con, 20, false);
    let antes = sitio(&escena, 20);
    // Super+Mayús+T: entra; una columna de medio ancho, con 16 de hueco.
    teclas(&mut escena, &[SUPER, MAYUS, T]);
    assert_eq!(sitio(&escena, 20), Some((16, 16)));
    assert_eq!(configura(&mut escena, 22), Some((476, 568)));
    // Otra: tras la del foco.
    ventana(&mut escena, &mut con, 30, false);
    teclas(&mut escena, &[SUPER, MAYUS, T]);
    assert_eq!(sitio(&escena, 30), Some((508, 16)));
    assert_eq!(escena.teclado, Some((1, 30)));
    // Super+Izquierda (y Super+H) llevan el foco a la columna de al lado.
    teclas(&mut escena, &[SUPER, IZQUIERDA]);
    assert_eq!(escena.teclado, Some((1, 20)));
    teclas(&mut escena, &[SUPER, DERECHA]);
    assert_eq!(escena.teclado, Some((1, 30)));
    teclas(&mut escena, &[SUPER, H]);
    assert_eq!(escena.teclado, Some((1, 20)));
    // Super+Mayús+Derecha mueve la columna: cambian de sitio.
    escena.pendientes.clear();
    teclas(&mut escena, &[SUPER, MAYUS, DERECHA]);
    assert_eq!(sitio(&escena, 20), Some((508, 16)));
    assert_eq!(sitio(&escena, 30), Some((16, 16)));
    // Super+R: 2/3 de ancho; la vista se desplaza para que se vea entera.
    teclas(&mut escena, &[SUPER, R]);
    assert_eq!(configura(&mut escena, 22), Some((640, 568)));
    let s = sitio(&escena, 20).unwrap();
    assert_eq!(s.0 + 640 + 16, 1000, "{s:?}");
    // Super+Mayús+T: sale, a su sitio y a su tamaño de antes; la otra se queda sola a la izquierda.
    teclas(&mut escena, &[SUPER, MAYUS, T]);
    assert_eq!(sitio(&escena, 20), antes);
    let p = core::mem::take(&mut escena.pendientes);
    assert!(p.contains(&(1, Entrada::Configura { xdg: 22, ancho: 100, alto: 100, maximizada: false })), "{p:?}");
    assert_eq!(sitio(&escena, 30), Some((16, 16)));
    // Super+Q la cierra (se le pide).
    let ev = teclas(&mut escena, &[SUPER, Q]);
    assert!(ev.contains(&(1, Entrada::Cerrar { xdg: 22 })), "{ev:?}");
}

#[test]
fn las_nuevas_de_un_espacio_en_mosaico_y_cerrar_una() {
    let (mut escena, mut con) = preparar();
    // Super+Alt+T: en este espacio, las nuevas entran solas.
    teclas(&mut escena, &[SUPER, ALT, T]);
    assert_eq!(escena.tr.nuevas_en_mosaico, 1);
    ventana(&mut escena, &mut con, 20, false);
    assert_eq!(sitio(&escena, 20), Some((16, 16)));
    ventana(&mut escena, &mut con, 30, false);
    assert_eq!(sitio(&escena, 30), Some((508, 16)));
    ventana(&mut escena, &mut con, 40, false);
    assert_eq!(escena.teclado, Some((1, 40)));
    // La tercera no cabe: la vista se desplaza; la primera queda fuera por la izquierda.
    assert_eq!(sitio(&escena, 40), Some((508, 16)));
    assert!(sitio(&escena, 20).unwrap().0 < 0);
    // Una de tamaño fijo no entra.
    ventana(&mut escena, &mut con, 50, true);
    assert!(escena.tr.tiras.values().all(|t| t.esta((1, 50)).is_none()));
    // Se cierra la del medio: las demás cierran el hueco.
    let mut e = Escritor::new();
    e.empezar(33, xdg_toplevel::req::DESTROY).fin();
    e.empezar(32, xdg_surface::req::DESTROY).fin();
    e.empezar(30, wl_surface::req::DESTROY).fin();
    mandar(&mut escena, &mut con, 1, &e);
    escena.revisar_mosaico();
    let t = escena.tr.tiras.values().next().unwrap();
    assert_eq!(t.columnas.len(), 2);
    assert_eq!(sitio(&escena, 20), Some((16, 16)));
    assert_eq!(sitio(&escena, 40), Some((508, 16)));
    // Y otra vez Super+Alt+T: las nuevas, flotando.
    teclas(&mut escena, &[SUPER, ALT, T]);
    assert_eq!(escena.tr.nuevas_en_mosaico, 0);
}

#[test]
fn arrastrar_la_saca_y_sin_ventanas_nada_se_rompe() {
    let (mut escena, mut con) = preparar();
    // Sin ninguna ventana, las teclas no hacen nada (y no llegan a nadie).
    for t in [&[SUPER, DERECHA][..], &[SUPER, MAYUS, T], &[SUPER, R], &[SUPER, Q]] {
        assert!(teclas(&mut escena, t).is_empty());
    }
    ventana(&mut escena, &mut con, 20, false);
    ventana(&mut escena, &mut con, 30, false);
    teclas(&mut escena, &[SUPER, MAYUS, T]);
    teclas(&mut escena, &[SUPER, IZQUIERDA]);
    escena.activar((1, 20), &mut Vec::new());
    teclas(&mut escena, &[SUPER, MAYUS, T]);
    assert_eq!(escena.tr.tiras.values().next().unwrap().columnas.len(), 2);
    escena.pendientes.clear();
    // Super y el botón izquierdo sobre la primera (en 16..492): sale de la tira, con su tamaño de antes.
    escena.raton(100 - escena.cursor.0, 100 - escena.cursor.1, 0);
    escena.tecla(SUPER, true);
    escena.raton(0, 0, 1);
    escena.raton(700, 20, 1);
    escena.raton(0, 0, 0);
    escena.tecla(SUPER, false);
    escena.revisar_mosaico();
    let t = escena.tr.tiras.values().next().unwrap();
    assert_eq!(t.columnas.len(), 1);
    let fuera = if t.esta((1, 20)).is_some() { 30 } else { 20 };
    assert!(escena.pendientes.contains(&(1, Entrada::Configura { xdg: fuera + 2, ancho: 100, alto: 100, maximizada: false })), "{:?}", escena.pendientes);
}

/// Arrastra la ventana `sup` con Super y el botón izquierdo desde cerca de su esquina (la de encima, en cascada, no la
/// tapa ahí) hasta (`x`, `y`), en dos pasos; antes de
/// soltar, la guía que se ve y un píxel de la pantalla en (`px`, `py`).
fn arrastrar(escena: &mut Escena<Mem>, sup: u32, x: i32, y: i32, mira: (i32, i32)) -> (Option<crate::escena::tira::Guia>, u32) {
    escena.activar((1, sup), &mut Vec::new());
    let s = sitio(escena, sup).unwrap();
    let (cx, cy) = (s.0 + 5, s.1 + 5);
    escena.raton(cx - escena.cursor.0, cy - escena.cursor.1, 0);
    escena.tecla(SUPER, true);
    escena.raton(0, 0, 1);
    escena.raton((x - cx) / 2, (y - cy) / 2, 1);
    let (cx, cy) = escena.cursor;
    escena.raton(x - cx, y - cy, 1);
    let guia = escena.tr.guia.map(|g| g.0);
    let mut pantalla = vec![0u32; 1000 * 600];
    escena.componer(&mut pantalla, 1000, 600, 1000, 0, &mut |_, _, _| {});
    // Otra vez entera: el primer cuadro solo pinta lo dañado.
    escena.danos.push(Rect { x: 0, y: 0, w: 1000, h: 600 });
    escena.componer(&mut pantalla, 1000, 600, 1000, 0, &mut |_, _, _| {});
    let p = pantalla[(mira.1 * 1000 + mira.0) as usize];
    escena.raton(0, 0, 0);
    escena.tecla(SUPER, false);
    escena.revisar_mosaico();
    (guia, p)
}

#[test]
fn soltar_en_las_guias() {
    use crate::escena::tira::Guia;
    use crate::mosaico::Donde;
    let (mut escena, mut con) = preparar();
    escena.tema = (0xFF00_00FF, false);
    ventana(&mut escena, &mut con, 20, false);
    ventana(&mut escena, &mut con, 30, false);
    let fondo_sin_guia = {
        let mut p = vec![0u32; 1000 * 600];
        escena.componer(&mut p, 1000, 600, 1000, 0, &mut |_, _, _| {});
        p[300 * 1000 + 30]
    };
    // La 20 al borde izquierdo: la guía es la mitad izquierda (azul encima del fondo); al soltar, primera columna.
    let (g, p) = arrastrar(&mut escena, 20, 5, 300, (30, 300));
    assert_eq!(g, Some(Guia::Tira((1, 0), Donde::Principio)));
    assert_ne!(p, fondo_sin_guia, "la guía se pinta");
    assert!(p & 0xFF > fondo_sin_guia & 0xFF, "más azul: {p:08x} sobre {fondo_sin_guia:08x}");
    assert_eq!(sitio(&escena, 20), Some((16, 16)));
    assert!(escena.tr.guia.is_none(), "al soltar, se va");
    // La 30 sobre la mitad derecha de esa columna: una columna nueva después.
    let (g, _) = arrastrar(&mut escena, 30, 400, 200, (0, 0));
    assert_eq!(g, Some(Guia::Tira((1, 0), Donde::Despues(0))));
    assert_eq!(sitio(&escena, 30), Some((508, 16)));
    // La 30 (ya en la tira: sale al empezar) a la parte de abajo de la 20: apilada debajo.
    let (g, _) = arrastrar(&mut escena, 30, 200, 550, (0, 0));
    assert_eq!(g, Some(Guia::Tira((1, 0), Donde::En(0, false))));
    let t = escena.tr.tiras.values().next().unwrap();
    assert_eq!(t.columnas.len(), 1);
    assert_eq!(t.columnas[0].ventanas, [(1, 20), (1, 30)]);
    // Arriba: sale de la tira y se maximiza.
    let (g, _) = arrastrar(&mut escena, 30, 500, 5, (0, 0));
    assert_eq!(g, Some(Guia::Maximizar));
    assert!(escena.tr.tiras.values().all(|t| t.esta((1, 30)).is_none()));
    assert_eq!(sitio(&escena, 30), Some((0, 0)), "maximizada");
    // En medio de la nada (sin tira debajo): flotando, sin guía.
    let mut out = Vec::new();
    escena.maximizar_esta((1, 30), false, &mut out);
    let (g, _) = arrastrar(&mut escena, 30, 800, 300, (0, 0));
    assert_eq!(g, None);
    // Una de tamaño fijo no tiene guías.
    ventana(&mut escena, &mut con, 50, true);
    let (g, _) = arrastrar(&mut escena, 50, 5, 300, (0, 0));
    assert_eq!(g, None);
}

/// Firefox o GTK se arrastran por su barra propia (`xdg_toplevel.move`): la ventana sale de la tira igual.
#[test]
fn arrastrar_por_su_barra_la_saca() {
    let (mut escena, mut con) = preparar();
    // El puntero del asiento (12), para que el programa reciba el clic.
    let mut e = Escritor::new();
    e.empezar(11, wl_seat::req::GET_POINTER).uint(12).fin();
    mandar(&mut escena, &mut con, 1, &e);
    teclas(&mut escena, &[SUPER, ALT, T]);
    ventana(&mut escena, &mut con, 20, false);
    ventana(&mut escena, &mut con, 30, false);
    assert_eq!(escena.tr.tiras.values().next().unwrap().columnas.len(), 2);
    // Botón pulsado sobre la 20 (en 16..492) y el programa pide moverse.
    escena.raton(100 - escena.cursor.0, 100 - escena.cursor.1, 0);
    escena.raton(0, 0, 1);
    let mut e = Escritor::new();
    e.empezar(23, xdg_toplevel::req::MOVE).uint(11).uint(1).fin();
    mandar(&mut escena, &mut con, 1, &e);
    // Lejos de la otra columna (que cerró el hueco): sin guía, flotando.
    escena.raton(700, 0, 1);
    escena.raton(0, 0, 0);
    escena.revisar_mosaico();
    let t = escena.tr.tiras.values().next().unwrap();
    assert_eq!(t.columnas.len(), 1);
    assert!(t.esta((1, 20)).is_none(), "{:?}", escena.tr.registro);
}

/// Una ventana que cambia el margen de su geometría (Firefox quita su sombra al maximizarse): lo que se ve se queda
/// donde estaba. Maximizada, sigue pegada a la esquina del área.
#[test]
fn el_margen_de_la_geometria_no_mueve_lo_que_se_ve() {
    let (mut escena, mut con) = preparar();
    ventana(&mut escena, &mut con, 20, false);
    // Margen de 10 (su sombra): 80 x 80 de ventana dentro del búfer de 100.
    let mut e = Escritor::new();
    e.empezar(22, xdg_surface::req::SET_WINDOW_GEOMETRY).int(10).int(10).int(80).int(80).fin();
    e.empezar(20, wl_surface::req::COMMIT).fin();
    mandar(&mut escena, &mut con, 1, &e);
    let mut out = Vec::new();
    escena.maximizar_esta((1, 20), true, &mut out);
    assert_eq!(sitio(&escena, 20), Some((-10, -10)));
    // Maximizada, sin sombra: margen 0.
    let mut e = Escritor::new();
    e.empezar(22, xdg_surface::req::SET_WINDOW_GEOMETRY).int(0).int(0).int(100).int(100).fin();
    e.empezar(20, wl_surface::req::COMMIT).fin();
    mandar(&mut escena, &mut con, 1, &e);
    assert_eq!(sitio(&escena, 20), Some((0, 0)));
    // El mismo margen otra vez: nada se mueve.
    let mut e = Escritor::new();
    e.empezar(22, xdg_surface::req::SET_WINDOW_GEOMETRY).int(0).int(0).int(90).int(90).fin();
    mandar(&mut escena, &mut con, 1, &e);
    assert_eq!(sitio(&escena, 20), Some((0, 0)));
    // Vuelve: a su sitio de antes; con la sombra otra vez (margen 10), lo que se ve, donde estaba antes de maximizar.
    let antes = escena.clientes[&1].xdg[&22].antes_de_maximizar.unwrap();
    escena.maximizar_esta((1, 20), false, &mut out);
    let mut e = Escritor::new();
    e.empezar(22, xdg_surface::req::SET_WINDOW_GEOMETRY).int(10).int(10).int(80).int(80).fin();
    mandar(&mut escena, &mut con, 1, &e);
    assert_eq!(sitio(&escena, 20), Some(antes));
}

const CTRL: u8 = 0xE0;
const U: u8 = 0x18;
const I: u8 = 0x0C;

/// S52, parte 5: los espacios como niri. Super+U/I cambia; con Ctrl la columna se va al de al lado y se va con ella;
/// con Mayús el espacio entero cambia de número; Super y la rueda, con su pausa.
#[test]
fn espacios_como_niri() {
    let (mut escena, mut con) = preparar();
    assert_eq!(escena.espacio, 1);
    teclas(&mut escena, &[SUPER, I]);
    assert_eq!(escena.espacio, 1, "no hay espacio 0");
    teclas(&mut escena, &[SUPER, U]);
    assert_eq!(escena.espacio, 2);
    teclas(&mut escena, &[SUPER, I]);
    assert_eq!(escena.espacio, 1);
    // Dos en la tira del 1; la 30 (con el teclado) se va al 2 con su ancho, y la vista con ella.
    teclas(&mut escena, &[SUPER, ALT, T]);
    ventana(&mut escena, &mut con, 20, false);
    ventana(&mut escena, &mut con, 30, false);
    teclas(&mut escena, &[SUPER, R]);
    teclas(&mut escena, &[SUPER, CTRL, U]);
    assert_eq!(escena.espacio, 2);
    assert_eq!(escena.espacio_de((1, 30)), 2);
    assert_eq!(escena.espacio_de((1, 20)), 1);
    assert!(escena.tr.tiras[&(2, 0)].esta((1, 30)).is_some());
    assert!(escena.tr.tiras[&(1, 0)].esta((1, 20)).is_some());
    assert_eq!(escena.tr.tiras[&(2, 0)].columnas[0].ancho, crate::mosaico::Ancho::Parte(667));
    assert_eq!(escena.teclado, Some((1, 30)));
    // Mayús: el 2 pasa a ser el 3 (con su tira), y se sigue viendo.
    teclas(&mut escena, &[SUPER, MAYUS, U]);
    assert_eq!(escena.espacio, 3);
    assert_eq!(escena.espacio_de((1, 30)), 3);
    assert!(escena.tr.tiras.contains_key(&(3, 0)) && !escena.tr.tiras.contains_key(&(2, 0)));
    // La rueda con Super: hacia atrás, el de abajo; enseguida otra vez, nada; pasada la pausa, sí.
    escena.reloj_ms = 10_000;
    escena.tecla(SUPER, true);
    escena.rueda(-1);
    assert_eq!(escena.espacio, 4);
    escena.rueda(-1);
    assert_eq!(escena.espacio, 4, "dentro de la pausa");
    escena.reloj_ms += 200;
    escena.rueda(1);
    assert_eq!(escena.espacio, 3);
    escena.tecla(SUPER, false);
    // Sin Super, la rueda no cambia de espacio.
    escena.reloj_ms += 200;
    escena.rueda(1);
    assert_eq!(escena.espacio, 3);
}

/// S52, parte 4: Ajustes > Ventanas llega del centro por `dashos_tema_v1.ventanas` (versión 8). Solo el centro; un
/// texto que no vale corta la conexión; lo que dice se aplica a las tiras.
#[test]
fn ajustes_de_las_ventanas() {
    use crate::escena::tira::AjusteVentanas;
    use crate::tablas::dashos_tema_v1;
    // Leer el texto.
    let a = AjusteVentanas::entender("# de Ajustes\ntiling = 1, 3\ngap = 8\nwidths = 1000, 500\nguides = no\nnueva = x\n").unwrap();
    assert_eq!(a, AjusteVentanas { mosaico: Some(0b101), hueco: Some(8), anchos: Some(vec![500, 1000]), guias: Some(false) });
    assert_eq!(AjusteVentanas::entender("tiling =").unwrap().mosaico, Some(0));
    assert_eq!(AjusteVentanas::entender("guides = yes").unwrap().guias, Some(true));
    assert_eq!(AjusteVentanas::entender("guides = 1").unwrap().guias, Some(true));
    // Las claves de antes (S53) ya no se leen: las pasa `ajustes_ingles` al entrar.
    assert_eq!(AjusteVentanas::entender("hueco = 8").unwrap(), AjusteVentanas::default());
    for malo in ["tiling = 0", "tiling = 10", "gap = 65", "gap = -1", "widths = 50", "widths = 100,200,300,400,500,600", "widths =", "sin igual", &"x".repeat(600)] {
        assert!(AjusteVentanas::entender(malo).is_err(), "aceptó {malo:?}");
    }
    // Por el protocolo.
    let (mut escena, mut con) = preparar();
    let globales = [Global { nombre: 6, interfaz: &tablas::DASHOS_TEMA_V1, version: 8 }];
    let pedir = |escena: &mut Escena<Mem>, con: &mut Conexion, c: Cliente, t: &str| {
        let mut e = Escritor::new();
        e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
        e.empezar(2, wl_registry::req::BIND).uint(6).texto(Some("dashos_tema_v1")).uint(8).uint(60).fin();
        e.empezar(60, dashos_tema_v1::req::VENTANAS).texto(Some(t)).fin();
        con.juntador.meter(&e.bytes, &e.llaves).unwrap();
        con.atender(&globales, &mut escena.de(c));
    };
    // Un programa cualquiera no lo cambia.
    let mut h = Conexion::new();
    pedir(&mut escena, &mut h, 4, "gap = 0");
    assert!(h.roto.is_some());
    assert_eq!(escena.tr.medidas.hueco, 16);
    escena.adios(4);
    // El centro, con un texto que no vale: cortado, y nada cambia.
    escena.ponen_tema.push(5);
    let mut c = Conexion::new();
    pedir(&mut escena, &mut c, 5, "gap = 100");
    assert!(c.roto.is_some());
    assert_eq!(escena.tr.medidas.hueco, 16);
    escena.adios(5);
    // Con uno que vale: dos ventanas en la tira se recolocan con el hueco nuevo.
    ventana(&mut escena, &mut con, 20, false);
    ventana(&mut escena, &mut con, 30, false);
    teclas(&mut escena, &[SUPER, MAYUS, T]);
    escena.ponen_tema.push(3);
    let mut centro = Conexion::new();
    pedir(&mut escena, &mut centro, 3, "tiling = 1,3\ngap = 0\nwidths = 500, 1000\nguides = no");
    assert!(centro.roto.is_none(), "{:?}", centro.roto);
    assert_eq!(escena.tr.nuevas_en_mosaico, 0b101);
    assert_eq!(escena.tr.medidas.lista(), [500, 1000]);
    assert!(escena.tr.sin_guias);
    assert_eq!(sitio(&escena, 30), Some((0, 0)), "sin hueco, pegada a la esquina");
    // Super+R pasa por los anchos nuevos: de 1/2 a entera.
    teclas(&mut escena, &[SUPER, R]);
    assert_eq!(configura(&mut escena, 32), Some((1000, 600)));
    // Sin guías: arrastrar al borde no la mete en la tira.
    let (g, _) = arrastrar(&mut escena, 20, 990, 300, (0, 0));
    assert_eq!(g, None);
}
