//! Pruebas de los cursores (lo pidió el usuario, 2026-12-09): las formas propias (su punto caliente, sus tamaños, el
//! color del tema), el lector de Xcursor y su paquete, y en la escena `wl_pointer.set_cursor`, cursor-shape, la forma
//! del compositor en los bordes y los ajustes de `dashos_tema_v1`. Con sus hostiles.
//!
//! `DASHOS_CAPTURAS_CURSORES=<cajón>` deja allí el mosaico de todas las formas (`cursores.ppm`): los tres tamaños del
//! estilo Amiga y del estilo Del tema con dos acentos.

extern crate std;

use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;

use crate::cursores::*;
use crate::escena::cursor::{forma_de_bordes, Pedido};
use crate::escena::decoracion::MODO_SERVIDOR;
use crate::escena::*;
use crate::servidor::*;
use crate::shm::{Memorias, ARGB8888, XRGB8888};
use crate::tablas::{
    self, dashos_tema_v1, wl_compositor, wl_display, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface, wp_cursor_shape_device_v1,
    wp_cursor_shape_manager_v1, xdg_surface, xdg_toplevel, xdg_wm_base, zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1,
};
use crate::Escritor;

// ---------------------------------------------------------------------------------------------------------------------
// Las formas propias.

const TAMANOS: [Tamano; 3] = [Tamano::Normal, Tamano::Grande, Tamano::MuyGrande];

fn alfa(img: &Imagen, x: i32, y: i32) -> u32 {
    img.pixel(x, y).map_or(0, |c| c >> 24)
}

/// Cada forma, en cada tamaño: mide lo que toca, su punto caliente cae donde toca (en la punta de la flecha y de la
/// mano, en el centro de las simétricas) y no se sale del cuadro por arriba ni por la izquierda.
#[test]
fn puntas_y_tamanos() {
    for t in TAMANOS {
        let num = t.num();
        let lado = LADO * num / 2;
        for p in PROPIAS {
            let img = dibujar(p, 0, num, &AMIGA);
            assert_eq!((img.ancho, img.alto), (lado, lado), "{p:?} {t:?}");
            let (hx, hy) = img.punta;
            let esperado = match p {
                Propia::Flecha | Propia::Progreso | Propia::Ayuda => [(1, 1), (1, 1), (2, 2)][num as usize - 2],
                Propia::Mano => [(7, 1), (11, 2), (15, 3)][num as usize - 2],
                _ => [(9, 9), (14, 14), (19, 19)][num as usize - 2],
            };
            assert_eq!((hx, hy), esperado, "{p:?} {t:?}");
            match p {
                // Lo que apunta: algo en la punta y nada antes (arriba a la izquierda).
                Propia::Flecha | Propia::Progreso | Propia::Ayuda => {
                    assert!(alfa(&img, hx, hy) > 0, "{p:?} {t:?}: la punta, vacía");
                    assert_eq!(alfa(&img, hx - 1, hy - 1), 0, "{p:?} {t:?}: algo antes de la punta");
                    assert_eq!(alfa(&img, hx + 2, hy + 3), 255, "{p:?} {t:?}: justo detrás de la punta, opaco");
                }
                Propia::Mano => {
                    assert!(alfa(&img, hx, hy) > 0, "{t:?}: la punta del índice, vacía");
                    assert_eq!(alfa(&img, hx, hy - 2), 0, "{t:?}: algo encima del índice");
                }
                // La espera: el centro del arco, hueco, y el arco alrededor.
                Propia::Espera => {
                    assert_eq!(alfa(&img, hx, hy), 0, "{t:?}: el centro de la espera");
                    let r = 6 * num / 2;
                    assert!([(r, 0), (-r, 0), (0, r), (0, -r)].iter().filter(|d| alfa(&img, hx + d.0, hy + d.1) == 255).count() >= 2, "{t:?}: sin arco");
                }
                _ => assert_eq!(alfa(&img, hx, hy), 255, "{p:?} {t:?}: el centro, vacío"),
            }
            // Nada pegado al borde de arriba ni al de la izquierda (lo de abajo a la derecha puede llevar sombra).
            for k in 0..lado {
                assert!(alfa(&img, k, 0) < 0x40 && alfa(&img, 0, k) < 0x40, "{p:?} {t:?}: tocando el borde en {k}");
            }
        }
    }
}

/// Los tamaños se dibujan otra vez desde la geometría: lo opaco crece con el área (1,5² y 2²), no es el normal estirado
/// (habría bloques de 2 × 2 iguales en el muy grande).
#[test]
fn tamanos_desde_la_geometria() {
    for p in PROPIAS {
        let opacos = |num| dibujar(p, 0, num, &AMIGA).px.iter().filter(|c| *c >> 24 == 255).count() as f64;
        let (n, g, m) = (opacos(2), opacos(3), opacos(4));
        // Lo fino gana más de lo que crece el área (en el normal, su borde suavizado no llega a opaco): solo por debajo.
        assert!(g / n >= 1.8 && m / g >= 1.4, "{p:?}: normal {n}, grande {g}, muy grande {m}");
        let img = dibujar(p, 0, 4, &AMIGA);
        let bloques = (0..20).flat_map(|y| (0..20).map(move |x| (x, y))).all(|(x, y)| {
            let c = img.px[(2 * y * 40 + 2 * x) as usize];
            [(1, 0), (0, 1), (1, 1)].iter().all(|d| img.px[((2 * y + d.1) * 40 + 2 * x + d.0) as usize] == c)
        });
        assert!(!bloques, "{p:?}: el muy grande parece el normal estirado");
    }
}

/// La flecha Amiga es la de siempre: el cuerpo rojo, el borde oscuro (fino: en el tamaño normal, mezclado con el rojo
/// por el suavizado) y el filo claro a la izquierda.
#[test]
fn la_flecha_amiga() {
    let img = dibujar(Propia::Flecha, 0, 2, &AMIGA);
    let rgb = |c: u32| ((c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff);
    let rojos = img.px.iter().filter(|c| *c >> 24 == 255 && { let (r, g, b) = rgb(**c); r > 150 && g < 80 && b < 80 }).count();
    let negros = img.px.iter().filter(|c| *c >> 24 == 255 && { let (r, g, b) = rgb(**c); r < 120 && g < 40 && b < 40 }).count();
    let claros = img.px.iter().filter(|c| *c >> 24 == 255 && { let (r, g, _) = rgb(**c); r > 230 && g > 110 }).count();
    assert!(rojos > 20 && negros > 8 && claros > 2, "rojos {rojos}, negros {negros}, claros {claros}");
}

/// Del tema: las mismas formas con el acento en el cuerpo (y su degradado); el borde, el mismo negro. El monocromo
/// (negro) se aclara para que el cuerpo no se confunda con el borde.
#[test]
fn el_color_del_tema() {
    let azul = del_acento(0xff00_61a4);
    assert_eq!(azul.claro, 0x0061a4);
    assert_eq!(azul.borde, AMIGA.borde);
    for p in PROPIAS {
        let (a, t) = (dibujar(p, 0, 2, &AMIGA), dibujar(p, 0, 2, &azul));
        assert_eq!(a.px.iter().map(|c| c >> 24).collect::<Vec<_>>(), t.px.iter().map(|c| c >> 24).collect::<Vec<_>>(), "{p:?}: otra figura");
        let mut cuerpos = 0;
        for (ca, ct) in a.px.iter().zip(&t.px) {
            let (r, b) = ((ca >> 16) & 0xff, ca & 0xff);
            if ca >> 24 == 255 && r > 140 && b < 90 {
                // Un píxel rojo del cuerpo, azul en el del tema.
                assert!((ct & 0xff) > ((ct >> 16) & 0xff), "{p:?}: {ca:08x} → {ct:08x}");
                cuerpos += 1;
            }
            if ca >> 24 == 255 && (ca & 0xff_ffff) == AMIGA.borde {
                assert_eq!(ca, ct, "{p:?}: el borde cambió");
            }
        }
        assert!(cuerpos > 0, "{p:?}: sin cuerpo");
    }
    let mono = del_acento(0xff00_0000);
    assert!(mono.claro & 0xff > 0x60, "el monocromo, sin aclarar: {:06x}", mono.claro);
}

/// `Cursores`: lo dibujado se guarda; cambiar el acento lo vuelve a dibujar solo con el estilo Del tema; las animadas
/// cambian de fase con la hora.
#[test]
fn lo_que_guarda_el_compositor() {
    let mut c = Cursores::new(0xff67_50a4);
    let (a, anim) = c.imagen(forma::TEXT, 0);
    assert!(!anim);
    assert!(Rc::ptr_eq(&a, &c.imagen(forma::TEXT, 5_000).0), "no se guardó");
    c.poner_acento(0xff00_61a4);
    assert!(Rc::ptr_eq(&a, &c.imagen(forma::TEXT, 0).0), "con el estilo Amiga, el acento no cuenta");
    c.poner(Estilo::Tema, Tamano::Normal);
    let b = c.imagen(forma::TEXT, 0).0;
    assert_ne!(*a, *b);
    c.poner_acento(0xff38_6a20);
    let v = c.imagen(forma::TEXT, 0).0;
    assert!(!Rc::ptr_eq(&b, &v) && *b != *v, "el tema cambió y el cursor no");
    c.poner(Estilo::Tema, Tamano::Grande);
    assert_eq!(c.imagen(forma::DEFAULT, 0).0.ancho, 30);
    let (e0, anim) = c.imagen(forma::WAIT, 0);
    assert!(anim);
    let e1 = c.imagen(forma::WAIT, RETARDO_MS).0;
    assert_ne!(*e0, *e1, "la espera no gira");
    assert!(Rc::ptr_eq(&e0, &c.imagen(forma::WAIT, RETARDO_MS * FASES as u32).0), "la espera no vuelve a empezar");
    // Cada forma de cursor-shape cae en alguna propia, y la desconocida en la flecha.
    assert_eq!(propia(forma::GRABBING), Propia::Mano);
    assert_eq!(propia(forma::COL_RESIZE), Propia::RedimH);
    assert_eq!(propia(forma::NE_RESIZE), Propia::RedimNesw);
    assert_eq!(propia(forma::SE_RESIZE), Propia::RedimNwse);
    assert_eq!(propia(99), Propia::Flecha);
    assert_eq!(forma_de_nombre("not-allowed"), Some(forma::NOT_ALLOWED));
    for f in 1..=forma::MAX {
        assert_eq!(nombres_xcursor(f)[0], NOMBRES[f as usize], "el primer nombre de Xcursor es el de CSS");
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Xcursor.

/// Un fichero Xcursor de prueba: 24 (dos fotogramas, animado) y 32 (uno), premultiplicados.
fn xcursor_de_prueba() -> Vec<u8> {
    let a: Vec<u32> = vec![0x8040_0000; 24 * 24];
    let b: Vec<u32> = vec![0xff00_ff00; 24 * 24];
    let c: Vec<u32> = vec![0xff00_00ff; 32 * 32];
    escribir_xcursor(&[(24, 24, 24, (3, 4), 50, &a), (24, 24, 24, (3, 4), 70, &b), (32, 32, 32, (40, 5), 0, &c)])
}

#[test]
fn lector_de_xcursor() {
    let d = xcursor_de_prueba();
    assert_eq!(tamanos_xcursor(&d).unwrap(), [24, 32]);
    // El más cercano a 24: los dos fotogramas, con su retardo, sin premultiplicar.
    let f = leer_xcursor(&d, 24).unwrap();
    assert_eq!(f.len(), 2);
    assert_eq!((f[0].retardo, f[1].retardo), (50, 70));
    assert_eq!((f[0].img.ancho, f[0].img.alto, f[0].img.punta), (24, 24, (3, 4)));
    assert_eq!(f[0].img.px[0], 0x8080_0000);
    assert_eq!(f[1].img.px[0], 0xff00_ff00);
    // 30 está más cerca de 32; 28, a igual distancia, el mayor. El punto caliente que se sale, dentro.
    for n in [30, 28, 48] {
        let f = leer_xcursor(&d, n).unwrap();
        assert_eq!((f.len(), f[0].img.ancho, f[0].img.punta), (1, 32, (31, 5)), "{n}");
    }
    // Hostiles: otra cabecera, cortado, una imagen que dice ser enorme, y una tabla que apunta fuera.
    assert!(leer_xcursor(b"Xcux\x10\0\0\0\0\0\0\0\0\0\0\0", 24).is_err());
    assert!(leer_xcursor(&d[..d.len() - 4], 32).is_err());
    let mut enorme = d.clone();
    let pos = u32::from_le_bytes(enorme[24..28].try_into().unwrap()) as usize;
    enorme[pos + 16..pos + 20].copy_from_slice(&100_000u32.to_le_bytes());
    assert!(leer_xcursor(&enorme, 24).is_err());
    let mut fuera = d.clone();
    fuera[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(leer_xcursor(&fuera, 24).is_err());
    let mut muchas = d.clone();
    muchas[12..16].copy_from_slice(&1_000_000u32.to_le_bytes());
    assert!(leer_xcursor(&muchas, 24).is_err());
}

/// El paquete del centro: cada forma con su fichero; lo que falta, del estilo Amiga; la animada se anima con su retardo.
#[test]
fn paquete_de_un_tema_instalado() {
    let d = xcursor_de_prueba();
    let p = escribir_paquete(&[(forma::DEFAULT, 0), (forma::WAIT, 0), (forma::POINTER, 1)], &[d, b"no es un Xcursor".to_vec()]);
    let mut c = Cursores::new(0xff67_50a4);
    assert_eq!(c.poner_instaladas(Tamano::Normal, &p), Ok(2), "el fichero malo se salta");
    assert_eq!(c.estilo(), Estilo::Instalado);
    let (i, anim) = c.imagen(forma::DEFAULT, 0);
    assert!(anim);
    assert_eq!(i.px[0], 0x8080_0000);
    assert_eq!(c.imagen(forma::DEFAULT, 60).0.px[0], 0xff00_ff00);
    assert_eq!(c.imagen(forma::DEFAULT, 125).0.px[0], 0x8080_0000);
    // La mano y el texto no están: del estilo Amiga.
    assert_eq!(*c.imagen(forma::POINTER, 0).0, dibujar(Propia::Mano, 0, 2, &AMIGA));
    assert_eq!(*c.imagen(forma::TEXT, 0).0, dibujar(Propia::Texto, 0, 2, &AMIGA));
    // Muy grande: el tamaño nominal más cercano a 48 (32).
    c.poner_instaladas(Tamano::MuyGrande, &p).unwrap();
    assert_eq!(c.imagen(forma::DEFAULT, 0).0.ancho, 32);
    // Hostiles: un paquete que no lo es o que apunta fuera no cambia nada.
    assert!(c.poner_instaladas(Tamano::Normal, b"DCUR").is_err());
    let mut malo = p.clone();
    let k = 16 + 8 * 3;
    malo[k..k + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(c.poner_instaladas(Tamano::Normal, &malo).is_err());
    assert_eq!(c.tamano(), Tamano::MuyGrande);
    // Volver a un estilo propio olvida el tema.
    c.poner(Estilo::Amiga, Tamano::Normal);
    assert_eq!(*c.imagen(forma::DEFAULT, 0).0, dibujar(Propia::Flecha, 0, 2, &AMIGA));
}

// ---------------------------------------------------------------------------------------------------------------------
// En la escena.

#[derive(Default)]
struct Mem(alloc::collections::BTreeMap<u32, Vec<u8>>);
impl Memorias for Mem {
    fn proyectar(&mut self, llave: u32, _t: usize) -> Option<*const u8> {
        Some(self.0.entry(llave).or_insert_with(|| vec![0x40; 1 << 16]).as_ptr())
    }
    fn soltar(&mut self, _: u32, _: *const u8, _: usize) {}
}

fn globales() -> [Global; 7] {
    [
        Global { nombre: 1, interfaz: &tablas::WL_COMPOSITOR, version: 6 },
        Global { nombre: 2, interfaz: &tablas::WL_SHM, version: 1 },
        Global { nombre: 3, interfaz: &tablas::XDG_WM_BASE, version: 6 },
        Global { nombre: 4, interfaz: &tablas::WL_SEAT, version: 7 },
        Global { nombre: 5, interfaz: &tablas::ZXDG_DECORATION_MANAGER_V1, version: 1 },
        Global { nombre: 6, interfaz: &tablas::WP_CURSOR_SHAPE_MANAGER_V1, version: 2 },
        Global { nombre: 7, interfaz: &tablas::DASHOS_TEMA_V1, version: 9 },
    ]
}

fn mandar(escena: &mut Escena<Mem>, con: &mut Conexion, c: Cliente, e: &Escritor) -> Vec<(u32, u16, Vec<u8>)> {
    con.juntador.meter(&e.bytes, &e.llaves).unwrap();
    con.atender(&globales(), &mut escena.de(c));
    eventos(&con.sacar())
}

fn bien(escena: &mut Escena<Mem>, con: &mut Conexion, c: Cliente, e: &Escritor) -> Vec<(u32, u16, Vec<u8>)> {
    let ev = mandar(escena, con, c, e);
    assert!(con.roto.is_none(), "{:?}", con.roto);
    ev
}

fn u32_en(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[4 * i..4 * i + 4].try_into().unwrap())
}

/// Un programa con asiento (11), puntero (12), cursor-shape (gestor 16, dispositivo 17) y una ventana de 100 × 80 con la
/// barra de DashOS (superficie 7, xdg_surface 9, toplevel 10). Y su superficie de cursor (30), con un búfer de 4 × 4
/// verde opaco (32, en el pool 31).
fn abrir(escena: &mut Escena<Mem>, con: &mut Conexion, c: Cliente) {
    let (w, h) = (100, 80);
    let llave = 70 + c as u32;
    let cur = 170 + c as u32;
    escena.memorias.0.insert(cur, 0xff00_ff00u32.to_le_bytes().repeat(16));
    let mut e = Escritor::new();
    e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
    for (n, nombre, v, id) in [(1, "wl_compositor", 6, 3), (2, "wl_shm", 1, 4), (3, "xdg_wm_base", 6, 8), (4, "wl_seat", 7, 11), (5, "zxdg_decoration_manager_v1", 1, 18), (6, "wp_cursor_shape_manager_v1", 2, 16)] {
        e.empezar(2, wl_registry::req::BIND).uint(n).texto(Some(nombre)).uint(v).uint(id).fin();
    }
    e.empezar(11, wl_seat::req::GET_POINTER).uint(12).fin();
    e.empezar(16, wp_cursor_shape_manager_v1::req::GET_POINTER).uint(17).uint(12).fin();
    e.empezar(4, wl_shm::req::CREATE_POOL).uint(5).llave(llave).int(w * h * 4).fin();
    e.empezar(5, wl_shm_pool::req::CREATE_BUFFER).uint(6).int(0).int(w).int(h).int(w * 4).uint(XRGB8888).fin();
    e.empezar(3, wl_compositor::req::CREATE_SURFACE).uint(7).fin();
    e.empezar(8, xdg_wm_base::req::GET_XDG_SURFACE).uint(9).uint(7).fin();
    e.empezar(9, xdg_surface::req::GET_TOPLEVEL).uint(10).fin();
    e.empezar(18, zxdg_decoration_manager_v1::req::GET_TOPLEVEL_DECORATION).uint(20).uint(10).fin();
    e.empezar(20, zxdg_toplevel_decoration_v1::req::SET_MODE).uint(MODO_SERVIDOR).fin();
    e.empezar(7, wl_surface::req::COMMIT).fin();
    e.empezar(4, wl_shm::req::CREATE_POOL).uint(31).llave(cur).int(64).fin();
    e.empezar(31, wl_shm_pool::req::CREATE_BUFFER).uint(32).int(0).int(4).int(4).int(16).uint(ARGB8888).fin();
    e.empezar(3, wl_compositor::req::CREATE_SURFACE).uint(30).fin();
    let ev = bien(escena, con, c, &e);
    let serie = ev.iter().rev().find(|x| x.0 == 9).map(|x| u32_en(&x.2, 0)).unwrap();
    let mut e = Escritor::new();
    e.empezar(9, xdg_surface::req::ACK_CONFIGURE).uint(serie).fin();
    e.empezar(7, wl_surface::req::ATTACH).uint(6).int(0).int(0).fin();
    e.empezar(7, wl_surface::req::COMMIT).fin();
    bien(escena, con, c, &e);
}

/// Lleva el cursor a (x, y) y escribe lo que toque al programa: la serie del `enter` del puntero, si lo hubo.
fn ir(escena: &mut Escena<Mem>, con: &mut Conexion, c: Cliente, x: i32, y: i32) -> Option<u32> {
    let mut ev = escena.raton(-5000, -5000, 0);
    ev.extend(escena.raton(x, y, 0));
    for (cl, e) in ev {
        if cl == c {
            escribir_entrada(con, escena.clientes.get_mut(&c).unwrap(), e, 0);
        }
    }
    eventos(&con.sacar()).iter().rev().find(|x| x.0 == 12 && x.1 == wl_pointer::ev::ENTER).map(|x| u32_en(&x.2, 0))
}

const ANCHO: i32 = 800;
const ALTO: i32 = 600;

fn componer(escena: &mut Escena<Mem>, pantalla: &mut [u32], ms: u32) -> Vec<(Cliente, u32)> {
    let mut avisos = Vec::new();
    escena.componer(pantalla, ANCHO, ALTO, ANCHO as usize, ms, &mut |c, a, _| avisos.push((c, a)));
    avisos
}

/// Si lo que hay en la pantalla con el ratón en `en` es la imagen `img` donde es opaca.
fn se_ve(pantalla: &[u32], en: (i32, i32), img: &Imagen) -> bool {
    let r = img.rect(en);
    let mut opacos = 0;
    for y in 0..img.alto {
        for x in 0..img.ancho {
            let c = img.px[(y * img.ancho + x) as usize];
            if c >> 24 == 255 {
                opacos += 1;
                if pantalla[((r.y + y) * ANCHO + r.x + x) as usize] != c {
                    return false;
                }
            }
        }
    }
    opacos > 0
}

/// `wl_pointer.set_cursor`: con la serie de su `enter`, sobre su ventana se ve su superficie (con su punto caliente);
/// al salir, la flecha del compositor; al volver, la flecha hasta que lo pida otra vez. Con otra serie, nada. Sin
/// superficie, oculto. Sus avisos de frame salen aunque no esté en la pantalla. Hostil: una superficie con otro papel.
#[test]
fn set_cursor_vale_sobre_su_superficie() {
    let mut escena = Escena::new(Mem::default(), 0xff20_4060);
    let mut a = Conexion::new();
    abrir(&mut escena, &mut a, 1);
    let mut pantalla = vec![0u32; (ANCHO * ALTO) as usize];
    componer(&mut escena, &mut pantalla, 0);
    let (sx, sy) = escena.clientes[&1].superficies[&7].sitio.unwrap();
    let dentro = (sx + 30, sy + 30);
    let serie = ir(&mut escena, &mut a, 1, dentro.0, dentro.1).expect("sin enter");
    // Con otra serie, nada.
    let mut e = Escritor::new();
    e.empezar(12, wl_pointer::req::SET_CURSOR).uint(serie + 7).uint(30).int(1).int(2).fin();
    bien(&mut escena, &mut a, 1, &e);
    assert_eq!(escena.pedido_cursor(), None);
    // Con la suya: su superficie, aún sin búfer (no se ve cursor); con búfer, el verde, con la punta en (1, 2).
    let mut e = Escritor::new();
    e.empezar(12, wl_pointer::req::SET_CURSOR).uint(serie).uint(30).int(1).int(2).fin();
    bien(&mut escena, &mut a, 1, &e);
    assert_eq!(escena.pedido_cursor(), Some((1, Pedido::Superficie(30))));
    componer(&mut escena, &mut pantalla, 10);
    let flecha = escena.cursores.imagen(forma::DEFAULT, 0).0;
    assert!(!se_ve(&pantalla, dentro, &flecha), "sin búfer, sin cursor");
    let mut e = Escritor::new();
    e.empezar(30, wl_surface::req::ATTACH).uint(32).int(0).int(0).fin();
    e.empezar(30, wl_surface::req::FRAME).uint(40).fin();
    e.empezar(30, wl_surface::req::COMMIT).fin();
    bien(&mut escena, &mut a, 1, &e);
    let avisos = componer(&mut escena, &mut pantalla, 20);
    assert!(avisos.contains(&(1, 40)), "el frame del cursor no salió: {avisos:?}");
    let px = |p: &[u32], x: i32, y: i32| p[(y * ANCHO + x) as usize];
    assert_eq!(px(&pantalla, dentro.0 - 1, dentro.1 - 2), 0xff00_ff00, "la esquina del cursor del programa");
    assert_eq!(px(&pantalla, dentro.0 + 2, dentro.1 + 1), 0xff00_ff00);
    assert_ne!(px(&pantalla, dentro.0 + 3, dentro.1 + 2), 0xff00_ff00, "el cursor mide 4 × 4");
    // Hostil: la ventana no puede ser el cursor.
    let mut h = Escritor::new();
    h.empezar(12, wl_pointer::req::SET_CURSOR).uint(serie).uint(7).int(0).int(0).fin();
    let mut otro = Conexion::new();
    abrir(&mut escena, &mut otro, 2);
    mandar(&mut escena, &mut otro, 2, &h);
    assert!(otro.roto.is_some(), "una ventana como cursor no dio error");
    escena.adios(2);
    // Fuera de la ventana: la flecha del compositor; dentro otra vez, la flecha hasta que lo pida.
    let fuera = (5, 5);
    assert!(ir(&mut escena, &mut a, 1, fuera.0, fuera.1).is_none());
    assert_eq!(escena.pedido_cursor(), None);
    componer(&mut escena, &mut pantalla, 30);
    assert!(se_ve(&pantalla, fuera, &flecha), "fuera, la flecha");
    let serie = ir(&mut escena, &mut a, 1, dentro.0, dentro.1).expect("sin enter");
    componer(&mut escena, &mut pantalla, 40);
    assert!(se_ve(&pantalla, dentro, &flecha), "al volver, la flecha hasta que pida otro");
    assert_eq!(escena.clientes[&1].serie_entra, Some(serie));
    // Sin superficie: oculto (se ve la ventana, sin flecha).
    let mut e = Escritor::new();
    e.empezar(12, wl_pointer::req::SET_CURSOR).uint(serie).uint(0).int(0).int(0).fin();
    bien(&mut escena, &mut a, 1, &e);
    componer(&mut escena, &mut pantalla, 50);
    assert_eq!(escena.pedido_cursor(), Some((1, Pedido::Oculto)));
    assert!(!se_ve(&pantalla, dentro, &flecha), "oculto y se ve la flecha");
    assert_eq!(px(&pantalla, dentro.0, dentro.1), 0xff40_4040, "oculto: la ventana");
    // La superficie del cursor que se destruye: la flecha.
    let mut e = Escritor::new();
    e.empezar(12, wl_pointer::req::SET_CURSOR).uint(serie).uint(30).int(1).int(2).fin();
    e.empezar(30, wl_surface::req::DESTROY).fin();
    bien(&mut escena, &mut a, 1, &e);
    assert_eq!(escena.pedido_cursor(), None);
}

/// cursor-shape: la forma pedida, dibujada con el estilo de Apariencia; una que no existe es un error (la 35 y la 36,
/// solo desde la versión 2).
#[test]
fn cursor_shape_escoge_la_forma() {
    let mut escena = Escena::new(Mem::default(), 0xff20_4060);
    let mut a = Conexion::new();
    abrir(&mut escena, &mut a, 1);
    let mut pantalla = vec![0u32; (ANCHO * ALTO) as usize];
    componer(&mut escena, &mut pantalla, 0);
    let (sx, sy) = escena.clientes[&1].superficies[&7].sitio.unwrap();
    let dentro = (sx + 30, sy + 30);
    let serie = ir(&mut escena, &mut a, 1, dentro.0, dentro.1).unwrap();
    let mut e = Escritor::new();
    e.empezar(17, wp_cursor_shape_device_v1::req::SET_SHAPE).uint(serie).uint(forma::TEXT).fin();
    bien(&mut escena, &mut a, 1, &e);
    assert_eq!(escena.pedido_cursor(), Some((1, Pedido::Forma(forma::TEXT))));
    // Al registro, una vez.
    assert_eq!(core::mem::take(&mut escena.registro_cursor), ["el cliente 1 pide la forma 9 (text)"]);
    bien(&mut escena, &mut a, 1, &e);
    assert!(escena.registro_cursor.is_empty());
    componer(&mut escena, &mut pantalla, 10);
    let texto = Rc::new(dibujar(Propia::Texto, 0, 2, &AMIGA));
    assert!(se_ve(&pantalla, dentro, &texto), "no se ve el cursor de texto");
    // La espera se anima: la escena compone sola mientras se vea.
    let mut e = Escritor::new();
    e.empezar(17, wp_cursor_shape_device_v1::req::SET_SHAPE).uint(serie).uint(forma::WAIT).fin();
    bien(&mut escena, &mut a, 1, &e);
    componer(&mut escena, &mut pantalla, 20);
    assert!(escena.animando());
    // Con otra serie, nada; una forma que no existe, error.
    let mut e = Escritor::new();
    e.empezar(17, wp_cursor_shape_device_v1::req::SET_SHAPE).uint(serie + 1).uint(forma::POINTER).fin();
    bien(&mut escena, &mut a, 1, &e);
    assert_eq!(escena.pedido_cursor(), Some((1, Pedido::Forma(forma::WAIT))));
    let mut e = Escritor::new();
    e.empezar(17, wp_cursor_shape_device_v1::req::SET_SHAPE).uint(serie).uint(99).fin();
    mandar(&mut escena, &mut a, 1, &e);
    assert!(a.roto.is_some(), "la forma 99 no dio error");
}

/// La forma del compositor: en la franja de redimensionar de una ventana con la barra de DashOS, la de ese borde.
#[test]
fn en_los_bordes_la_de_redimensionar() {
    assert_eq!(forma_de_bordes(1), forma::N_RESIZE);
    assert_eq!(forma_de_bordes(8), forma::E_RESIZE);
    assert_eq!(forma_de_bordes(5), forma::NW_RESIZE);
    assert_eq!(forma_de_bordes(6), forma::SW_RESIZE);
    assert_eq!(forma_de_bordes(0), forma::DEFAULT);
    let mut escena = Escena::new(Mem::default(), 0xff20_4060);
    let mut a = Conexion::new();
    abrir(&mut escena, &mut a, 1);
    let mut pantalla = vec![0u32; (ANCHO * ALTO) as usize];
    componer(&mut escena, &mut pantalla, 0);
    let v = decoracion::ventana_de(&escena.clientes[&1], 7).unwrap();
    // A la izquierda de la ventana, en su franja.
    let en = (v.x - 3, v.y + v.h / 2);
    ir(&mut escena, &mut a, 1, en.0, en.1);
    assert_eq!(escena.forma_del_compositor(), forma::W_RESIZE);
    componer(&mut escena, &mut pantalla, 10);
    assert!(se_ve(&pantalla, en, &dibujar(Propia::RedimH, 0, 2, &AMIGA)), "no se ve la de redimensionar");
    // Abajo a la derecha, la diagonal.
    ir(&mut escena, &mut a, 1, v.x + v.w + 2, v.y + v.h + 2);
    assert_eq!(escena.forma_del_compositor(), forma::SE_RESIZE);
    // Lejos, la flecha.
    ir(&mut escena, &mut a, 1, 2, 2);
    assert_eq!(escena.forma_del_compositor(), forma::DEFAULT);
}

/// `dashos_tema_v1.cursores` y `cursores_instalados`: solo el centro; el estilo Del tema sigue al tema; el tamaño; un
/// tema instalado, de su paquete. Hostiles: otro programa, números que no son nada, un paquete que no vale.
#[test]
fn ajustes_de_apariencia() {
    let mut escena = Escena::new(Mem::default(), 0xff20_4060);
    let (mut centro, mut otro) = (Conexion::new(), Conexion::new());
    for (con, c) in [(&mut centro, 5), (&mut otro, 6)] {
        let mut e = Escritor::new();
        e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
        e.empezar(2, wl_registry::req::BIND).uint(7).texto(Some("dashos_tema_v1")).uint(9).uint(60).fin();
        bien(&mut escena, con, c, &e);
    }
    escena.ponen_tema.push(5);
    let mut e = Escritor::new();
    e.empezar(60, dashos_tema_v1::req::CURSORES).uint(1).uint(2).fin();
    mandar(&mut escena, &mut otro, 6, &e);
    assert!(otro.roto.is_some(), "otro programa cambió los cursores");
    assert_eq!(escena.cursores.estilo(), Estilo::Amiga);
    bien(&mut escena, &mut centro, 5, &e);
    assert_eq!((escena.cursores.estilo(), escena.cursores.tamano()), (Estilo::Tema, Tamano::MuyGrande));
    let antes = escena.cursores.imagen(forma::DEFAULT, 0).0;
    assert_eq!(antes.ancho, 40);
    // El tema cambia: el cursor también.
    let mut e = Escritor::new();
    e.empezar(60, dashos_tema_v1::req::PONER).uint(0xff00_61a4).uint(0).fin();
    bien(&mut escena, &mut centro, 5, &e);
    let ahora = escena.cursores.imagen(forma::DEFAULT, 0).0;
    assert_eq!(*ahora, dibujar(Propia::Flecha, 0, 4, &del_acento(0xff00_61a4)));
    assert_ne!(*antes, *ahora);
    // Un tema instalado.
    let p = escribir_paquete(&[(forma::DEFAULT, 0)], &[xcursor_de_prueba()]);
    let largo = p.len() as u32;
    escena.memorias.0.insert(300, p);
    let mut e = Escritor::new();
    e.empezar(60, dashos_tema_v1::req::CURSORES_INSTALADOS).uint(0).llave(300).uint(largo).fin();
    bien(&mut escena, &mut centro, 5, &e);
    assert_eq!(escena.cursores.estilo(), Estilo::Instalado);
    assert_eq!(escena.cursores.imagen(forma::DEFAULT, 0).0.ancho, 24);
    // Hostiles: estilos y tamaños que no existen (el instalado no se pide por aquí) y un paquete que no vale.
    for (estilo, tamano) in [(2, 0), (3, 0), (0, 3)] {
        let mut c = Conexion::new();
        let mut e = Escritor::new();
        e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
        e.empezar(2, wl_registry::req::BIND).uint(7).texto(Some("dashos_tema_v1")).uint(9).uint(60).fin();
        e.empezar(60, dashos_tema_v1::req::CURSORES).uint(estilo).uint(tamano).fin();
        mandar(&mut escena, &mut c, 5, &e);
        assert!(c.roto.is_some(), "({estilo}, {tamano}) no dio error");
    }
    escena.memorias.0.insert(301, b"basura".to_vec());
    let mut c = Conexion::new();
    let mut e = Escritor::new();
    e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
    e.empezar(2, wl_registry::req::BIND).uint(7).texto(Some("dashos_tema_v1")).uint(9).uint(60).fin();
    e.empezar(60, dashos_tema_v1::req::CURSORES_INSTALADOS).uint(0).llave(301).uint(6).fin();
    mandar(&mut escena, &mut c, 5, &e);
    assert!(c.roto.is_some(), "un paquete que no vale no dio error");
    assert_eq!(escena.cursores.imagen(forma::DEFAULT, 0).0.ancho, 24, "el paquete malo cambió algo");
    // Las peticiones de la versión 9 no van en la 8.
    let mut c = Conexion::new();
    let mut e = Escritor::new();
    e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
    e.empezar(2, wl_registry::req::BIND).uint(7).texto(Some("dashos_tema_v1")).uint(8).uint(60).fin();
    e.empezar(60, dashos_tema_v1::req::CURSORES).uint(0).uint(0).fin();
    mandar(&mut escena, &mut c, 5, &e);
    assert!(c.roto.is_some());
    let _ = (xdg_toplevel::req::SET_TITLE, wl_seat::req::GET_KEYBOARD);
}

/// El mosaico para el usuario: todas las formas, los tres tamaños, el estilo Amiga y el Del tema con dos acentos (azul y
/// naranja), sobre gris claro y sobre gris oscuro. Solo con `DASHOS_CAPTURAS_CURSORES`.
#[test]
fn mosaico_de_cursores() {
    let Ok(cajon) = std::env::var("DASHOS_CAPTURAS_CURSORES") else { return };
    let paletas = [AMIGA, del_acento(0xff00_61a4), del_acento(0xff8b_5000)];
    // Las formas, con tres fases más de la espera y del progreso.
    let mut formas: Vec<(Propia, usize)> = PROPIAS.iter().map(|p| (*p, 0)).collect();
    formas.extend([(Propia::Espera, 2), (Propia::Espera, 4), (Propia::Progreso, 3)]);
    let celda = 48;
    let (w, h) = (celda * formas.len() as i32 * 2, celda * 9);
    let mut px = vec![0u32; (w * h) as usize];
    for (fila, (pal, t)) in paletas.iter().flat_map(|p| TAMANOS.iter().map(move |t| (p, t))).enumerate() {
        for (k, &(p, fase)) in formas.iter().enumerate() {
            let img = dibujar(p, fase, t.num(), pal);
            for (lado, fondo) in [(0, 0xffd8_d8d8u32), (1, 0xff30_3030)] {
                let (x0, y0) = ((2 * k as i32 + lado) * celda, fila as i32 * celda);
                for y in 0..celda {
                    for x in 0..celda {
                        let c = img.pixel(x - 4, y - 4).map_or(fondo, |c| crate::pintor::sobre(c, fondo));
                        px[((y0 + y) * w + x0 + x) as usize] = c;
                    }
                }
            }
        }
    }
    let mut ppm = std::format!("P6\n{} {}\n255\n", w, h).into_bytes();
    for c in px {
        ppm.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
    }
    std::fs::write(std::format!("{}/cursores.ppm", cajon), ppm).unwrap();
}
