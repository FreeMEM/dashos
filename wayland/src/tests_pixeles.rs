//! Que componer más deprisa no cambie ni un píxel (rama `compositor-rapido`): escenas con de todo (fondo, ventanas
//! XRGB con basura en el byte de alfa, ARGB opacas con esquinas de varios radios, ARGB a medias y sin premultiplicar,
//! ventanas con la barra de DashOS, ventanas que salen de la pantalla, dos salidas) compuestas con daños enteros,
//! parciales y arrastrando. La huella de lo compuesto se sacó con el compositor de antes (`revision` ba0c2a2e, todo
//! escalar y la sombra píxel a píxel): si cambia, cambió algún píxel.

extern crate std;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::escena::*;
use crate::servidor::*;
use crate::shm::{ARGB8888, Memorias, XRGB8888};
use crate::tablas::{
    self, wl_compositor, wl_display, wl_registry, wl_shm, wl_shm_pool, wl_surface, xdg_surface, xdg_toplevel, xdg_wm_base,
    zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1,
};
use crate::Escritor;

/// La memoria de cada cliente, llena antes de que la escena la proyecte.
#[derive(Default)]
struct Mem(alloc::collections::BTreeMap<u32, Vec<u8>>);
impl Memorias for Mem {
    fn proyectar(&mut self, llave: u32, tamano: usize) -> Option<*const u8> {
        let v = self.0.get(&llave)?;
        (tamano <= v.len()).then(|| v.as_ptr())
    }
    fn soltar(&mut self, _: u32, _: *const u8, _: usize) {}
}

fn globales() -> [Global; 4] {
    [
        Global { nombre: 1, interfaz: &tablas::WL_COMPOSITOR, version: 6 },
        Global { nombre: 2, interfaz: &tablas::WL_SHM, version: 1 },
        Global { nombre: 3, interfaz: &tablas::XDG_WM_BASE, version: 6 },
        Global { nombre: 7, interfaz: &tablas::ZXDG_DECORATION_MANAGER_V1, version: 1 },
    ]
}

/// Números al azar, siempre los mismos (xorshift).
struct Azar(u64);
impl Azar {
    fn sig(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
}

/// Cómo es lo que pinta un cliente.
#[derive(Clone, Copy)]
enum Pinta {
    /// XRGB con el byte de alfa al azar (se ignora).
    Opaca,
    /// ARGB del todo opaca salvo las esquinas, transparentes en un círculo de ese radio.
    Esquinas(i32),
    /// ARGB al azar: premultiplicada o no, de 0 a 255.
    Azar,
    /// ARGB opaca con algún píxel a medias por aquí y por allá.
    Salpicada,
}

fn pixeles(w: i32, h: i32, pinta: Pinta, azar: &mut Azar) -> Vec<u8> {
    let mut v = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let mut p = azar.sig();
            match pinta {
                Pinta::Opaca => {}
                Pinta::Esquinas(r) => {
                    let cx = if x < r { r - x } else if x >= w - r { x - (w - r) + 1 } else { 0 };
                    let cy = if y < r { r - y } else if y >= h - r { y - (h - r) + 1 } else { 0 };
                    p = if cx * cx + cy * cy > r * r { 0 } else { p | 0xFF00_0000 };
                }
                Pinta::Azar => {
                    // La mitad, premultiplicada (cada canal hasta su alfa); la otra mitad, como venga.
                    if p & 1 == 0 {
                        let a = p >> 24;
                        let c = |s: u32| ((p >> s) & 0xFF) * a / 255;
                        p = a << 24 | c(16) << 16 | c(8) << 8 | c(0);
                    }
                }
                Pinta::Salpicada => {
                    if p % 97 != 0 {
                        p |= 0xFF00_0000;
                    }
                }
            }
            let i = ((y * w + x) * 4) as usize;
            v[i..i + 4].copy_from_slice(&p.to_le_bytes());
        }
    }
    v
}

/// Un cliente con una superficie de `w` × `h` en (x, y). Con `deco`, una ventana de xdg con la barra de DashOS; si no,
/// una superficie sin papel colocada a mano.
fn cliente(escena: &mut Escena<Mem>, con: &mut Conexion, c: Cliente, (w, h): (i32, i32), pinta: Pinta, deco: bool, azar: &mut Azar) {
    let llave = 70 + c as u32;
    escena.memorias.0.insert(llave, pixeles(w, h, pinta, azar));
    let formato = if matches!(pinta, Pinta::Opaca) { XRGB8888 } else { ARGB8888 };
    let mut e = Escritor::new();
    e.empezar(1, wl_display::req::GET_REGISTRY).uint(2).fin();
    for (n, nombre, v, id) in [(1, "wl_compositor", 6, 3), (2, "wl_shm", 1, 4), (3, "xdg_wm_base", 6, 8), (7, "zxdg_decoration_manager_v1", 1, 18)] {
        e.empezar(2, wl_registry::req::BIND).uint(n).texto(Some(nombre)).uint(v).uint(id).fin();
    }
    e.empezar(4, wl_shm::req::CREATE_POOL).uint(5).llave(llave).int(w * h * 4).fin();
    e.empezar(5, wl_shm_pool::req::CREATE_BUFFER).uint(6).int(0).int(w).int(h).int(w * 4).uint(formato).fin();
    e.empezar(3, wl_compositor::req::CREATE_SURFACE).uint(7).fin();
    if deco {
        e.empezar(8, xdg_wm_base::req::GET_XDG_SURFACE).uint(9).uint(7).fin();
        e.empezar(9, xdg_surface::req::GET_TOPLEVEL).uint(10).fin();
        e.empezar(10, xdg_toplevel::req::SET_TITLE).texto(Some("Prueba")).fin();
        e.empezar(18, zxdg_decoration_manager_v1::req::GET_TOPLEVEL_DECORATION).uint(20).uint(10).fin();
        e.empezar(20, zxdg_toplevel_decoration_v1::req::SET_MODE).uint(2).fin(); // server_side
        e.empezar(7, wl_surface::req::COMMIT).fin();
        con.juntador.meter(&e.bytes, &e.llaves).unwrap();
        con.atender(&globales(), &mut escena.de(c));
        assert!(con.roto.is_none(), "{:?}", con.roto);
        let ev = eventos(&con.sacar());
        let serie = ev.iter().rev().find(|x| x.0 == 9).map(|x| u32::from_le_bytes(x.2[0..4].try_into().unwrap())).unwrap();
        e = Escritor::new();
        e.empezar(9, xdg_surface::req::ACK_CONFIGURE).uint(serie).fin();
    }
    e.empezar(7, wl_surface::req::ATTACH).uint(6).int(0).int(0).fin();
    e.empezar(7, wl_surface::req::DAMAGE).int(0).int(0).int(w).int(h).fin();
    e.empezar(7, wl_surface::req::COMMIT).fin();
    con.juntador.meter(&e.bytes, &e.llaves).unwrap();
    con.atender(&globales(), &mut escena.de(c));
    assert!(con.roto.is_none(), "{:?}", con.roto);
    con.sacar();
}

/// FNV-1a de 64 bits de la pantalla.
fn huella(p: &[u32]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &v in p {
        for b in v.to_le_bytes() {
            h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// Una escena con de todo en `w` × `h`: lo que se compone y las huellas, una por cuadro.
fn escena_con_todo(dos_salidas: bool) -> Vec<u64> {
    let (w, h) = (1280i32, 800i32);
    let mut escena = Escena::new(Mem::default(), 0xFF20_4060);
    if dos_salidas {
        let salida = |global: u32, x: i32, sw: i32, sh: i32| Salida {
            global,
            nombre: String::from("S"),
            descripcion: String::from("S"),
            rect: Rect { x, y: 0, w: sw, h: sh },
            mhz: 60_000,
        };
        escena.poner_salidas(vec![salida(1, 0, 700, 800), salida(2, 700, 580, 640)]);
        assert_eq!(escena.medidas(), (w, h));
    }
    escena.sombras = true;
    let mut azar = Azar(0x9E37_79B9_7F4A_7C15);
    let mut cons: Vec<Conexion> = (0..9).map(|_| Conexion::new()).collect();
    // (tamaño, cómo pinta, con barra, sitio)
    let ventanas: [((i32, i32), Pinta, bool, (i32, i32)); 9] = [
        ((w, h), Pinta::Opaca, false, (0, 0)),
        ((420, 300), Pinta::Opaca, false, (60, 50)),
        ((500, 380), Pinta::Esquinas(16), false, (300, 200)),
        ((360, 260), Pinta::Esquinas(28), false, (640, 90)),
        ((300, 240), Pinta::Azar, false, (520, 330)),
        ((260, 200), Pinta::Salpicada, false, (900, 480)),
        ((40, 30), Pinta::Esquinas(12), false, (1000, 100)),
        ((320, 220), Pinta::Opaca, true, (0, 0)),
        ((280, 180), Pinta::Esquinas(20), false, (-60, 700)),
    ];
    for (i, (tam, pinta, deco, sitio)) in ventanas.iter().enumerate() {
        let c = i as Cliente + 1;
        cliente(&mut escena, &mut cons[i], c, *tam, *pinta, *deco, &mut azar);
        if !*deco {
            escena.colocar(c, 7, sitio.0, sitio.1);
        }
    }
    let mut pantalla = vec![0u32; (w * h) as usize];
    let mut huellas = Vec::new();
    let mut componer = |escena: &mut Escena<Mem>, huellas: &mut Vec<u64>| {
        escena.componer(&mut pantalla, w, h, w as usize, 0, &mut |_, _, _| {});
        huellas.push(huella(&pantalla));
    };
    componer(&mut escena, &mut huellas);
    // Daños parciales: una zona del fondo, una letra en la ARGB a medias, una franja que cruza varias.
    for d in [Rect { x: 1100, y: 600, w: 120, h: 90 }, Rect { x: 530, y: 340, w: 9, h: 17 }, Rect { x: 0, y: 310, w: w, h: 40 }] {
        escena.danos.push(d);
        componer(&mut escena, &mut huellas);
    }
    // Arrastrar: la de esquinas de 16 y la a medias, por encima de las demás y hasta salir por la derecha y por abajo.
    for paso in 0..12 {
        escena.colocar(3, 7, 300 + 37 * paso, 200 + 11 * paso);
        escena.colocar(5, 7, 520 + 61 * paso, 330 + 41 * paso);
        componer(&mut escena, &mut huellas);
    }
    // Sin la de pantalla entera: el fondo liso debajo de todo.
    escena.adios(1);
    componer(&mut escena, &mut huellas);
    escena.danos.push(Rect { x: 0, y: 0, w, h });
    componer(&mut escena, &mut huellas);
    huellas
}

/// La escena con de todo, en una salida y en dos: las mismas huellas que con el compositor de antes.
#[test]
fn componer_da_los_mismos_pixeles() {
    for (dos, esperada) in [(false, HUELLAS_UNA), (true, HUELLAS_DOS)] {
        let h = escena_con_todo(dos);
        let total = h.iter().fold(0u64, |a, &x| a.rotate_left(5) ^ x);
        std::println!("huellas ({} salidas): {:#018x} {:x?}", if dos { 2 } else { 1 }, total, h);
        assert_eq!(total, esperada, "cambió algún píxel ({} salidas)", if dos { 2 } else { 1 });
    }
}

const HUELLAS_UNA: u64 = 0x602a_1763_9a70_622c;
const HUELLAS_DOS: u64 = 0x0f9b_9bac_179e_9bcb;
