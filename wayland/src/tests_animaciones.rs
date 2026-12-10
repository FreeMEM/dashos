//! Pruebas de las animaciones del compositor (S58, `docs/diseño/S58-animaciones-del-mosaico.md`): el mosaico que se
//! desplaza con muelle (se pasa y acaba en su sitio), la ventana que crece al abrir y se encoge al cerrar, el cambio de
//! escritorio que desliza y funde, el borde que gira y menos movimiento. Las ventanas son grises (0x404040) sobre un
//! fondo negro: se cuentan sus píxeles.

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
    fn proyectar(&mut self, llave: u32, t: usize) -> Option<*const u8> {
        Some(self.0.entry(llave).or_insert_with(|| vec![0x40; t.max(1 << 20)]).as_ptr())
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

fn mandar(escena: &mut Escena<Mem>, con: &mut Conexion, e: &Escritor) {
    con.juntador.meter(&e.bytes, &e.llaves).unwrap();
    con.atender(&globales(), &mut escena.de(1));
    assert!(con.roto.is_none(), "{:?}", con.roto);
}

const ANCHO: i32 = 1000;
const ALTO: i32 = 600;
const GRIS: u32 = 0xff40_4040;

/// Una escena de 1000 × 600 con los efectos de `efectos` y un programa (como en las pruebas del mosaico).
fn preparar(efectos: &str) -> (Escena<Mem>, Conexion, Vec<u32>) {
    let mut escena = Escena::new(Mem::default(), 0);
    escena.poner_efectos(efectos);
    let mut pantalla = vec![0u32; (ANCHO * ALTO) as usize];
    escena.componer(&mut pantalla, ANCHO, ALTO, ANCHO as usize, 0, &mut |_, _, _| {});
    let mut con = Conexion::new();
    let mut e = Escritor::new();
    e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
    for (n, nombre, v, id) in [(1, "wl_compositor", 6, 3), (2, "wl_shm", 1, 4), (3, "xdg_wm_base", 6, 8), (4, "wl_seat", 7, 11)] {
        e.empezar(2, wl_registry::req::BIND).uint(n).texto(Some(nombre)).uint(v).uint(id).fin();
    }
    e.empezar(11, wl_seat::req::GET_KEYBOARD).uint(13).fin();
    e.empezar(4, wl_shm::req::CREATE_POOL).uint(5).llave(70).int(100 * 100 * 4).fin();
    mandar(&mut escena, &mut con, &e);
    con.sacar();
    (escena, con, pantalla)
}

/// Una ventana de 100 × 100 en (`x`, `y`): superficie `base`, búfer `base+1`, xdg_surface `base+2`, toplevel `base+3`.
fn ventana(escena: &mut Escena<Mem>, con: &mut Conexion, base: u32, sitio: Option<(i32, i32)>) {
    let mut e = Escritor::new();
    e.empezar(5, wl_shm_pool::req::CREATE_BUFFER).uint(base + 1).int(0).int(100).int(100).int(400).uint(XRGB8888).fin();
    e.empezar(3, wl_compositor::req::CREATE_SURFACE).uint(base).fin();
    e.empezar(8, xdg_wm_base::req::GET_XDG_SURFACE).uint(base + 2).uint(base).fin();
    e.empezar(base + 2, xdg_surface::req::GET_TOPLEVEL).uint(base + 3).fin();
    e.empezar(base, wl_surface::req::COMMIT).fin();
    mandar(escena, con, &e);
    let ev = eventos(&con.sacar());
    let serie = ev.iter().rev().find(|x| x.0 == base + 2).map(|x| u32::from_le_bytes(x.2[0..4].try_into().unwrap())).unwrap();
    let mut e = Escritor::new();
    e.empezar(base + 2, xdg_surface::req::ACK_CONFIGURE).uint(serie).fin();
    e.empezar(base, wl_surface::req::ATTACH).uint(base + 1).int(0).int(0).fin();
    e.empezar(base, wl_surface::req::COMMIT).fin();
    mandar(escena, con, &e);
    con.sacar();
    if let Some((x, y)) = sitio {
        escena.colocar(1, base, x, y);
    }
    escena.revisar_mosaico();
}

fn teclas(escena: &mut Escena<Mem>, usos: &[u8]) {
    for &u in usos {
        escena.tecla(u, true);
    }
    for &u in usos.iter().rev() {
        escena.tecla(u, false);
    }
    escena.revisar_mosaico();
}

const SUPER: u8 = 0xE3;
const MAYUS: u8 = 0xE1;
const ALT: u8 = 0xE2;
const T: u8 = 0x17;
const R: u8 = 0x15;

fn sitio(escena: &Escena<Mem>, sup: u32) -> Option<(i32, i32)> {
    escena.clientes[&1].superficies.get(&sup).and_then(|s| s.sitio)
}

fn componer(escena: &mut Escena<Mem>, p: &mut [u32], ms: u32) {
    escena.componer(p, ANCHO, ALTO, ANCHO as usize, ms, &mut |_, _, _| {});
}

/// Los píxeles grises (de ventana) de la pantalla.
fn grises(p: &[u32]) -> usize {
    p.iter().filter(|&&x| x & 0xffffff == GRIS & 0xffffff).count()
}

/// Los píxeles que no son el fondo, en `r`.
fn pintados(p: &[u32], r: Rect) -> usize {
    let mut n = 0;
    for y in r.y.max(0)..(r.y + r.h).min(ALTO) {
        for x in r.x.max(0)..(r.x + r.w).min(ANCHO) {
            if p[(y * ANCHO + x) as usize] & 0xffffff != 0 {
                n += 1;
            }
        }
    }
    n
}

/// Super+R desplaza la vista del mosaico: las ventanas no saltan, van con el muelle (se pasan y vuelven) y acaban
/// exactamente en su sitio. El destino se sabe al momento.
#[test]
fn el_mosaico_se_desplaza_con_muelle_y_rebota() {
    let (mut escena, mut con, mut p) = preparar("profile = none\ntiling.scroll = slide curve=spring:700:0.4\nwindows.move = slide curve=spring:700:0.4\n");
    teclas(&mut escena, &[SUPER, ALT, T]);
    ventana(&mut escena, &mut con, 20, None);
    ventana(&mut escena, &mut con, 30, None);
    componer(&mut escena, &mut p, 1000);
    assert_eq!(sitio(&escena, 20), Some((16, 16)));
    assert_eq!(sitio(&escena, 30), Some((508, 16)));
    // La segunda a 2/3: no cabe y la vista se desplaza a la derecha.
    teclas(&mut escena, &[SUPER, R]);
    let destino = escena.destino((1, 20)).unwrap();
    assert!(destino.0 < 16, "{destino:?}");
    assert_eq!(sitio(&escena, 20), Some((16, 16)), "aún no se ha movido");
    assert!(escena.moviendo() && escena.animando());
    assert_eq!(escena.paso_ms(), crate::escena::efectos::PASO_MOVIMIENTO_MS);
    let mut xs = Vec::new();
    for t in (2000..3500).step_by(16) {
        componer(&mut escena, &mut p, t);
        xs.push(sitio(&escena, 20).unwrap().0);
    }
    assert_eq!(*xs.last().unwrap(), destino.0, "acaba en su sitio");
    assert!(!escena.moviendo());
    // Se pasa: más a la izquierda que su destino, y vuelve.
    let min = *xs.iter().min().unwrap();
    assert!(min < destino.0 - 5, "se pasa: {min} contra {}", destino.0);
    let k = xs.iter().position(|&x| x == min).unwrap();
    assert!(xs[k..].iter().any(|&x| x > min + 3), "y vuelve");
    // Mientras, se mueve poco a poco (ningún salto de más de un cuarto del camino).
    let camino = 16 - destino.0;
    assert!(xs.windows(2).all(|w| (w[1] - w[0]).abs() <= camino / 3 + 2), "{xs:?}");
}

/// Con menos movimiento, la vista salta a su sitio.
#[test]
fn con_menos_movimiento_el_mosaico_salta() {
    let (mut escena, mut con, mut p) = preparar("profile = vivid\nreduce_motion = yes\n");
    teclas(&mut escena, &[SUPER, ALT, T]);
    ventana(&mut escena, &mut con, 20, None);
    ventana(&mut escena, &mut con, 30, None);
    componer(&mut escena, &mut p, 1000);
    teclas(&mut escena, &[SUPER, R]);
    assert!(escena.an.movimientos.is_empty());
    assert_eq!(sitio(&escena, 20), escena.destino((1, 20)));
    assert!(sitio(&escena, 20).unwrap().0 < 16);
}

/// Si otro mueve la ventana mientras va (arrastrarla, maximizarla), la animación se olvida y no la pisa.
#[test]
fn mover_a_mano_corta_el_muelle() {
    let (mut escena, mut con, mut p) = preparar("profile = none\ntiling.scroll = slide curve=spring:700:0.4\n");
    teclas(&mut escena, &[SUPER, ALT, T]);
    ventana(&mut escena, &mut con, 20, None);
    ventana(&mut escena, &mut con, 30, None);
    componer(&mut escena, &mut p, 1000);
    teclas(&mut escena, &[SUPER, R]);
    componer(&mut escena, &mut p, 1100);
    componer(&mut escena, &mut p, 1150);
    escena.clientes.get_mut(&1).unwrap().superficies.get_mut(&20).unwrap().sitio = Some((300, 300));
    componer(&mut escena, &mut p, 1200);
    assert_eq!(sitio(&escena, 20), Some((300, 300)));
    assert!(escena.destino((1, 20)) == Some((300, 300)));
}

/// Al abrir, la ventana sale pequeña desde su centro y transparente, y crece hasta verse entera y nítida.
#[test]
fn la_ventana_nueva_crece_desde_su_centro() {
    let (mut escena, mut con, mut p) = preparar("profile = none\nwindows.open = grow duration=300 curve=linear scale=50\n");
    ventana(&mut escena, &mut con, 20, Some((200, 100)));
    let r = Rect { x: 200, y: 100, w: 100, h: 100 };
    componer(&mut escena, &mut p, 1000);
    assert!(escena.apareciendo((1, 20)) && escena.moviendo());
    assert_eq!(pintados(&p, r), 0, "al empezar, transparente");
    componer(&mut escena, &mut p, 1150);
    // A media: al 75 % de su tamaño, desde el centro (las esquinas, sin pintar), medio transparente.
    let medio = pintados(&p, r);
    assert!((5000..6000).contains(&medio), "{medio}");
    assert_eq!(p[(100 * ANCHO + 200) as usize] & 0xffffff, 0, "la esquina, aún no");
    assert_ne!(p[(150 * ANCHO + 250) as usize] & 0xffffff, 0, "el centro, sí");
    assert_eq!(grises(&p), 0, "aún no opaca");
    componer(&mut escena, &mut p, 1300);
    componer(&mut escena, &mut p, 1316);
    assert!(!escena.apareciendo((1, 20)));
    assert_eq!(pintados(&p, r), 100 * 100, "entera");
    assert_eq!(grises(&p), 100 * 100, "y nítida");
}

/// Al cerrarse, su foto se encoge y se desvanece donde estaba, y desaparece.
#[test]
fn la_ventana_que_se_cierra_se_encoge() {
    let (mut escena, mut con, mut p) = preparar("profile = none\nwindows.close = grow duration=200 curve=linear scale=50\n");
    ventana(&mut escena, &mut con, 20, Some((200, 100)));
    let r = Rect { x: 200, y: 100, w: 100, h: 100 };
    componer(&mut escena, &mut p, 1000);
    assert_eq!(grises(&p), 100 * 100);
    let mut e = Escritor::new();
    e.empezar(23, xdg_toplevel::req::DESTROY).fin();
    e.empezar(22, xdg_surface::req::DESTROY).fin();
    e.empezar(20, wl_surface::req::DESTROY).fin();
    mandar(&mut escena, &mut con, &e);
    // El primer cuadro sin ella, su foto entera; a media animación, al 75 %.
    componer(&mut escena, &mut p, 1100);
    assert_eq!(pintados(&p, r), 100 * 100);
    componer(&mut escena, &mut p, 1200);
    let a_medias = pintados(&p, r);
    assert!((5000..6000).contains(&a_medias), "a media, al 75 %: {a_medias}");
    assert_eq!(p[(100 * ANCHO + 200) as usize] & 0xffffff, 0);
    componer(&mut escena, &mut p, 1300);
    componer(&mut escena, &mut p, 1316);
    assert_eq!(pintados(&p, r), 0, "se fue");
    assert!(!escena.moviendo());
}

/// Una ventana demasiado grande para copiarla (800 × 500, más que `efectos::MAX_PX_ANIMACION` con lo que se pasa al
/// crecer): al abrir no crece, se funde con sus capas, entera desde el principio; al cerrar se va sin foto. Así el
/// compositor no pide megas de más (a 1920 x 1080, las del mosaico lo llevaban a su tope de 16 MB).
#[test]
fn la_ventana_grande_se_funde_sin_copias() {
    let (mut escena, mut con, mut p) = preparar("profile = none\nwindows.open = grow duration=300 curve=linear scale=50\nwindows.close = grow duration=200 curve=linear scale=50\n");
    let mut e = Escritor::new();
    e.empezar(4, wl_shm::req::CREATE_POOL).uint(200).llave(71).int(800 * 500 * 4).fin();
    e.empezar(200, wl_shm_pool::req::CREATE_BUFFER).uint(21).int(0).int(800).int(500).int(3200).uint(XRGB8888).fin();
    e.empezar(3, wl_compositor::req::CREATE_SURFACE).uint(20).fin();
    e.empezar(8, xdg_wm_base::req::GET_XDG_SURFACE).uint(22).uint(20).fin();
    e.empezar(22, xdg_surface::req::GET_TOPLEVEL).uint(23).fin();
    e.empezar(20, wl_surface::req::COMMIT).fin();
    mandar(&mut escena, &mut con, &e);
    let ev = eventos(&con.sacar());
    let serie = ev.iter().rev().find(|x| x.0 == 22).map(|x| u32::from_le_bytes(x.2[0..4].try_into().unwrap())).unwrap();
    let mut e = Escritor::new();
    e.empezar(22, xdg_surface::req::ACK_CONFIGURE).uint(serie).fin();
    e.empezar(20, wl_surface::req::ATTACH).uint(21).int(0).int(0).fin();
    e.empezar(20, wl_surface::req::COMMIT).fin();
    mandar(&mut escena, &mut con, &e);
    con.sacar();
    escena.colocar(1, 20, 100, 50);
    let r = Rect { x: 100, y: 50, w: 800, h: 500 };
    assert!(!crate::escena::efectos::cabe_animada(r));
    componer(&mut escena, &mut p, 1000);
    componer(&mut escena, &mut p, 1150);
    // A media: entera (sin escalar) y aún transparente en parte.
    assert!(escena.moviendo() && !escena.apareciendo((1, 20)));
    assert_eq!(pintados(&p, r), 800 * 500);
    assert_eq!(grises(&p), 0, "aún no opaca");
    componer(&mut escena, &mut p, 1300);
    componer(&mut escena, &mut p, 1316);
    assert_eq!(grises(&p), 800 * 500, "entera y opaca");
    // Al cerrar, sin foto: el primer cuadro sin ella ya no se ve.
    let mut e = Escritor::new();
    e.empezar(23, xdg_toplevel::req::DESTROY).fin();
    e.empezar(22, xdg_surface::req::DESTROY).fin();
    e.empezar(20, wl_surface::req::DESTROY).fin();
    mandar(&mut escena, &mut con, &e);
    componer(&mut escena, &mut p, 1400);
    assert_eq!(pintados(&p, r), 0);
    assert!(!escena.moviendo());
}

/// Al irse su programa, igual.
#[test]
fn la_ventana_de_un_programa_que_se_va_se_encoge() {
    let (mut escena, mut con, mut p) = preparar("profile = none\nwindows.close = grow duration=200 curve=linear scale=50\n");
    ventana(&mut escena, &mut con, 20, Some((200, 100)));
    componer(&mut escena, &mut p, 1000);
    escena.adios(1);
    componer(&mut escena, &mut p, 1100);
    componer(&mut escena, &mut p, 1200);
    assert!(pintados(&p, Rect { x: 200, y: 100, w: 100, h: 100 }) > 4000);
    componer(&mut escena, &mut p, 1300);
    componer(&mut escena, &mut p, 1316);
    assert_eq!(pintados(&p, Rect { x: 0, y: 0, w: ANCHO, h: ALTO }), 0);
}

/// Al cambiar de escritorio, lo que sale sube y se funde y lo que entra viene de abajo; al acabar, solo lo nuevo. Lo
/// que aparece o se va por el cambio no crece ni se encoge.
#[test]
fn cambiar_de_escritorio_desliza_y_funde() {
    let (mut escena, mut con, mut p) =
        preparar("profile = none\nworkspaces.switch = slide-fade duration=300 curve=linear distance=50\nwindows.open = grow\nwindows.close = grow\n");
    ventana(&mut escena, &mut con, 20, Some((200, 200)));
    componer(&mut escena, &mut p, 1000);
    componer(&mut escena, &mut p, 1500);
    // Otra en el espacio 2.
    escena.cambiar_espacio(2);
    escena.an.cambio = None;
    ventana(&mut escena, &mut con, 30, Some((600, 200)));
    componer(&mut escena, &mut p, 2000);
    componer(&mut escena, &mut p, 2500);
    // Al 1, con el efecto.
    escena.cambiar_espacio(1);
    componer(&mut escena, &mut p, 3000);
    assert!(escena.moviendo());
    assert!(!escena.apareciendo((1, 20)), "lo que entra por el cambio no crece");
    componer(&mut escena, &mut p, 3150);
    // A media: la del 2 (que sale) ha bajado 150 px (se va al espacio de arriba: lo de antes baja) y está a medias.
    let sale = pintados(&p, Rect { x: 600, y: 350, w: 100, h: 100 });
    assert!(sale > 9000, "la que sale, más abajo: {sale}");
    assert_eq!(pintados(&p, Rect { x: 600, y: 200, w: 100, h: 140 }), 0);
    // La del 1 (que entra) viene de arriba.
    assert!(pintados(&p, Rect { x: 200, y: 50, w: 100, h: 100 }) > 9000);
    assert_eq!(grises(&p), 0, "las dos, a medio fundir");
    componer(&mut escena, &mut p, 3300);
    componer(&mut escena, &mut p, 3316);
    assert!(!escena.moviendo());
    assert_eq!(grises(&p), 100 * 100, "solo la del 1, en su sitio");
    assert_eq!(pintados(&p, Rect { x: 200, y: 200, w: 100, h: 100 }), 100 * 100);
}

/// El borde de la ventana activa: un degradado alrededor, por fuera, que gira con el tiempo (a saltos de
/// `PASO_GIRO_MS`); al perder el teclado, se va.
#[test]
fn el_borde_de_la_activa_gira() {
    let (mut escena, mut con, mut p) = preparar("profile = none\nborders.active = spin duration=2000 colors=#ff0000,#00ff00,#0000ff\n");
    ventana(&mut escena, &mut con, 20, Some((200, 100)));
    componer(&mut escena, &mut p, 1000);
    assert_eq!(escena.teclado, Some((1, 20)));
    assert!(escena.girando() && escena.animando());
    let anillo = |p: &[u32]| -> Vec<u32> { (100..200).map(|y| p[(y * ANCHO + 198) as usize]).chain((200..300).map(|x| p[(98 * ANCHO + x) as usize])).collect() };
    let a = anillo(&p);
    assert!(a.iter().all(|&c| c & 0xffffff != 0), "alrededor, por fuera");
    assert_eq!(pintados(&p, Rect { x: 0, y: 0, w: ANCHO, h: ALTO }), 106 * 106, "la ventana y su borde de 3");
    componer(&mut escena, &mut p, 1020);
    assert_eq!(anillo(&p), a, "en el mismo paso, igual");
    componer(&mut escena, &mut p, 1500);
    assert_ne!(anillo(&p), a, "gira");
    // Sin el teclado, sin borde.
    escena.soltar_teclado(&mut Vec::new());
    componer(&mut escena, &mut p, 1600);
    assert_eq!(pintados(&p, Rect { x: 0, y: 0, w: ANCHO, h: ALTO }), 100 * 100);
    assert!(!escena.girando());
}

/// Las teclas del mosaico y Super+Mayús+T no se rompen con todo animándose a la vez.
#[test]
fn todo_a_la_vez_no_rompe_nada() {
    let (mut escena, mut con, mut p) = preparar("profile = vivid\n");
    teclas(&mut escena, &[SUPER, ALT, T]);
    for (k, base) in [20u32, 30, 40, 50].into_iter().enumerate() {
        ventana(&mut escena, &mut con, base, None);
        componer(&mut escena, &mut p, 1000 + k as u32 * 30);
    }
    teclas(&mut escena, &[SUPER, R]);
    teclas(&mut escena, &[SUPER, MAYUS, T]);
    escena.cambiar_espacio(2);
    escena.cambiar_espacio(1);
    escena.adios(1);
    for t in (1200..4000).step_by(16) {
        componer(&mut escena, &mut p, t);
    }
    assert!(!escena.moviendo());
    assert_eq!(pintados(&p, Rect { x: 0, y: 0, w: ANCHO, h: ALTO }), 0);
}

/// Por el protocolo (`dashos_tema_v1.efectos`, versión 11): solo el centro; un texto demasiado largo, error; lo que
/// manda se aplica (aquí, sin crecer al abrir).
#[test]
fn los_efectos_por_el_protocolo() {
    use crate::tablas::dashos_tema_v1;
    let (mut escena, _con, _p) = preparar("profile = vivid\n");
    let globales = [Global { nombre: 6, interfaz: &tablas::DASHOS_TEMA_V1, version: 11 }];
    let pedir = |escena: &mut Escena<Mem>, con: &mut Conexion, c: Cliente, t: &str| {
        let mut e = Escritor::new();
        e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
        e.empezar(2, wl_registry::req::BIND).uint(6).texto(Some("dashos_tema_v1")).uint(11).uint(60).fin();
        e.empezar(60, dashos_tema_v1::req::EFECTOS).texto(Some(t)).fin();
        con.juntador.meter(&e.bytes, &e.llaves).unwrap();
        con.atender(&globales, &mut escena.de(c));
    };
    let mut h = Conexion::new();
    pedir(&mut escena, &mut h, 4, "profile = none");
    assert!(h.roto.is_some(), "un programa cualquiera, no");
    assert_eq!(escena.efectos.perfil, crate::escena::efectos::Perfil::Vivo);
    escena.ponen_tema.push(5);
    let mut c = Conexion::new();
    pedir(&mut escena, &mut c, 5, &"#".repeat(5000));
    assert!(c.roto.is_some(), "demasiado largo");
    let mut c = Conexion::new();
    escena.adios(5);
    escena.ponen_tema.push(6);
    pedir(&mut escena, &mut c, 6, "profile = sober\nwindows.open = none\n");
    assert!(c.roto.is_none(), "{:?}", c.roto);
    assert_eq!(escena.efectos.perfil, crate::escena::efectos::Perfil::Sobrio);
    assert_eq!(escena.efectos.de(crate::escena::efectos::Objetivo::Ventanas, crate::escena::efectos::Momento::Abrir).tipo, crate::escena::efectos::Tipo::Ninguno);
}
