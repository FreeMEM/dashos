//! Una ventana entera con la piel de un tema (S50), en claro y en oscuro, en un PPM: su barra de título, sus menús, un
//! grupo, una lista, los controles y el borde de abajo; al lado, otra sin el teclado con un menú abierto. Para compararla
//! en el PC con su boceto: `cargo run --example piel -- salida.ppm` (`… salida.ppm ambar`, la de
//! Ámbar; `ocho`, la de Ocho colores).

use kit::cajas::Recuadro;
use kit::controles::{Boton, Campo, Casilla, Ciclo, Deslizador, Hijo, Interfaz, Lista, Progreso, Segmentado, Texto};
use kit::lienzo::{Lienzo, Rect};
use kit::menus::Menus;
use kit::objetos::{atr, Arbol, Valor};
use kit::piel::Gadget;
use kit::tema::{self, Tema};
use kit::texto::Fuente;

const MENUS: &str = "menus 1\nM\tProyecto\nE\t10\tNuevo\tCtrl+N\nE\t11\tAbrir…\tCtrl+O\n-\nE\t12\tGuardar\tCtrl+S\t-\nE\t13\tSalir\tCtrl+Q\nM\tVer\nE\t20\tBarra de estado\t\tcx\nE\t21\tIconos\t\tox\nE\t22\tLista\t\to\nM\tAyuda\t-\nE\t40\tÍndice\n";
const W: i32 = 560;
const H: i32 = 520;

fn ventana(tema: Tema, activa: bool, con_menu: bool) -> Vec<u32> {
    let t = |s: &str| Valor::Texto(s.into());
    let mut a = Arbol::new();
    let lista = a.crear(Lista, &[(atr::OPCIONES, t("Apariencia|Pantalla|Sonido|Red|Usuarios|Permisos|Discos|Fecha y hora")), (atr::FILAS, Valor::Int(6)), (atr::VALOR, Valor::Int(1))]);
    let marco = a.crear(Recuadro, &[(atr::TEXTO, t("Salida"))]);
    let titulo = a.crear(Texto, &[(atr::TEXTO, t("Pantalla")), (atr::ESTILO, Valor::Int(1))]);
    let desl = a.crear(Deslizador, &[(atr::VALOR, Valor::Int(60))]);
    let casilla = a.crear(Casilla, &[(atr::VALOR, Valor::Bool(true)), (atr::ETIQUETA, t("Luz nocturna"))]);
    let casilla2 = a.crear(Casilla, &[(atr::VALOR, Valor::Bool(false)), (atr::ETIQUETA, t("Animaciones"))]);
    let nombre = a.crear(Campo, &[(atr::TEXTO, t("DashOS")), (atr::ETIQUETA, t("Nombre"))]);
    let ciclo = a.crear(Ciclo, &[(atr::OPCIONES, t("1920 × 1080|1280 × 720")), (atr::VALOR, Valor::Int(0)), (atr::ETIQUETA, t("Modo"))]);
    let partes = a.crear(Segmentado, &[(atr::OPCIONES, t("Claro|Oscuro|Auto")), (atr::VALOR, Valor::Int(1))]);
    let progreso = a.crear(Progreso, &[(atr::VALOR, Valor::Int(64)), (atr::TEXTO, t("Copiando…"))]);
    let hueco = a.crear(Texto, &[(atr::TEXTO, t(""))]);
    let cancelar = a.crear(Boton, &[(atr::TEXTO, t("Cancelar")), (atr::ESTILO, Valor::Int(2))]);
    let no = a.crear(Boton, &[(atr::TEXTO, t("Probar")), (atr::ESTILO, Valor::Int(2)), (atr::DESACTIVADO, Valor::Bool(true))]);
    let aceptar = a.crear(Boton, &[(atr::TEXTO, t("Aceptar")), (atr::ESTILO, Valor::Int(3))]);
    let derecha = Hijo::Columna(vec![
        Hijo::Obj(titulo),
        Hijo::Obj(partes),
        Hijo::Recuadro(marco, Box::new(Hijo::Columna(vec![Hijo::Obj(ciclo), Hijo::Obj(nombre), Hijo::Obj(desl), Hijo::Obj(casilla), Hijo::Obj(casilla2)]))),
        Hijo::Obj(progreso),
    ]);
    let raiz = Hijo::Columna(vec![Hijo::Fila(vec![Hijo::Obj(lista), derecha]), Hijo::Fila(vec![Hijo::Obj(hueco), Hijo::Obj(no), Hijo::Obj(cancelar), Hijo::Obj(aceptar)])]);
    let mut i = Interfaz::new(a, raiz, tema);
    i.margen = 12;
    i.foco = Some(nombre);
    i.menus = Some(Menus::new(kit::menus::Datos::leer(MENUS.as_bytes()).unwrap()));
    let p = tema.piel.expect("un tema con piel");
    let (alto, pie) = (32, 8);
    let (cw, ch) = (W - 2, H - alto - pie);
    i.colocar(Rect::new(0, 0, cw, ch));
    if con_menu {
        i.raton(30, 20, true);
        i.raton(30, 20, false);
        i.raton(40, 66, false);
    }
    let mut cpx = vec![0u32; (cw * ch) as usize];
    i.dibujar(&mut Lienzo::new(&mut cpx, cw, ch, cw as usize));
    // La ventana: el título, lo de dentro con su línea a los lados y el borde de abajo.
    let mut px = vec![0u32; (W * H) as usize];
    for y in 0..ch {
        for x in 0..cw {
            px[((y + alto) * W + x + 1) as usize] = cpx[(y * cw + x) as usize];
        }
    }
    let mut l = Lienzo::new(&mut px, W, H, W as usize);
    l.rellenar(Rect::new(0, alto, 1, ch), p.linea);
    l.rellenar(Rect::new(W - 1, alto, 1, ch), p.linea);
    p.barra_titulo(&mut l, Rect::new(0, 0, W, alto), if p.bisel { 0 } else { 8 }, activa);
    p.pie(&mut l, Rect::new(0, H - pie, W, pie), p.radio_pie(), activa);
    let barra = Rect::new(0, 0, W, alto);
    for (x, g, corte) in [(0, Gadget::Cerrar, 32), (W - 66, Gadget::Agrandar, W - 67), (W - 33, Gadget::AlFondo, W - 34)] {
        p.corte_titulo(&mut l, barra, corte, activa);
        p.gadget(&mut l, Rect::new(x, 0, 33, alto), g, activa);
    }
    let mut f = Fuente::medium();
    let m = f.medir("Ajustes", 14);
    let (x, y) = (if p.suave { (W - m.ancho) / 2 } else { 46 }, (alto + m.sube - m.baja) / 2);
    let ti = p.titulo(activa);
    f.dibujar(&mut l, x, y + 1, "Ajustes", 14, ti.sombra);
    f.dibujar(&mut l, x, y, "Ajustes", 14, ti.tinta);
    px
}

fn main() {
    let salida = std::env::args().nth(1).expect("falta el fichero de salida");
    let (w, h) = (2 * (W + 32), 2 * (H + 32));
    let mut px = vec![0xff25_528fu32; (w * h) as usize];
    let llave = match std::env::args().nth(2).as_deref() {
        Some("ambar") => tema::AMBAR,
        Some("ocho") => tema::OCHO,
        _ => tema::ZAFIRO,
    };
    for (fila, oscuro) in [false, true].into_iter().enumerate() {
        let t = Tema::del_sistema(llave, oscuro);
        for (col, (activa, menu)) in [(true, false), (false, true)].into_iter().enumerate() {
            let v = ventana(t, activa, menu);
            let (x0, y0) = (col as i32 * (W + 32) + 16, fila as i32 * (H + 32) + 16);
            for y in 0..H {
                for x in 0..W {
                    let p = v[(y * W + x) as usize];
                    let d = &mut px[((y0 + y) * w + x0 + x) as usize];
                    let a = p >> 24;
                    let canal = |s: u32| (((p >> s) & 0xff) + (((*d >> s) & 0xff) * (255 - a) + 127) / 255).min(255);
                    *d = 0xff00_0000 | canal(16) << 16 | canal(8) << 8 | canal(0);
                }
            }
        }
    }
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for p in &px {
        out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
    }
    std::fs::write(salida, out).unwrap();
}
