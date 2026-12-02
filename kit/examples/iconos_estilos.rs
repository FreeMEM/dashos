//! Las hojas de comparación de los estilos de iconos, una por categoría: `cargo run --release --example iconos_estilos
//! -- carpeta/ [acento]`. En cada fila un tipo de aplicación con sus tres diseños (A tonal, B volumen, C biselado), cada
//! uno a 72, 48, 24 y 16; a la izquierda en claro y a la derecha en oscuro. Y una hoja más con carpetas y ficheros,
//! que también cambian con el estilo.

use kit::iconos::coleccion::{Estilo, Iconos};
use kit::lienzo::{Lienzo, Rect};
use kit::tema::Tema;
use kit::texto::Fuente;

const FILA: i32 = 100;
const NOMBRE: i32 = 170;
const ESTILO: i32 = 72 + 48 + 24 + 16 + 3 * 6 + 22;
const MARGEN: i32 = 24;
const CABEZA: i32 = 92;

fn guardar(ruta: &str, px: &[u32], w: i32, h: i32) {
    let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
    for p in px {
        ppm.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
    }
    std::fs::write(ruta, ppm).expect("no se escribe");
}

#[allow(clippy::too_many_arguments)]
fn mitad(l: &mut Lienzo, x0: i32, w: i32, h: i32, t: &Tema, titulo: &str, nombres: &[&str], i: &mut Iconos, f: &mut Fuente, m: &mut Fuente) {
    l.rellenar(Rect::new(x0, 0, w, h), t.superficie);
    m.dibujar(l, x0 + MARGEN, 36, titulo, 20, t.sobre_superficie);
    for (k, e) in Estilo::TODOS.into_iter().enumerate() {
        let x = x0 + MARGEN + NOMBRE + k as i32 * ESTILO;
        m.dibujar(l, x, 74, e.nombre(), 14, t.primario);
    }
    for (fila, n) in nombres.iter().enumerate() {
        let y = CABEZA + fila as i32 * FILA;
        f.dibujar(l, x0 + MARGEN, y + 44, n, 14, t.sobre_superficie);
        for (k, e) in Estilo::TODOS.into_iter().enumerate() {
            i.poner_estilo(e);
            let mut x = x0 + MARGEN + NOMBRE + k as i32 * ESTILO;
            for lado in [72, 48, 24, 16] {
                i.pintar_nombre(l, x, y + 72 - lado, lado, n, t);
                x += lado + 6;
            }
        }
    }
}

fn hoja(ruta: &str, titulo: &str, nombres: &[&str], claro: &Tema, oscuro: &Tema, i: &mut Iconos) {
    let (mut f, mut m) = (Fuente::regular(), Fuente::medium());
    let mitad_w = 2 * MARGEN + NOMBRE + 3 * ESTILO;
    let (w, h) = (2 * mitad_w, CABEZA + nombres.len() as i32 * FILA + MARGEN);
    let mut px = vec![0u32; (w * h) as usize];
    {
        let mut l = Lienzo::new(&mut px, w, h, w as usize);
        mitad(&mut l, 0, mitad_w, h, claro, &format!("{titulo}, en claro"), nombres, i, &mut f, &mut m);
        mitad(&mut l, mitad_w, mitad_w, h, oscuro, "En oscuro", nombres, i, &mut f, &mut m);
    }
    guardar(ruta, &px, w, h);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let carpeta = args.get(1).map(String::as_str).unwrap_or(".");
    let acento = args.get(2).and_then(|a| u32::from_str_radix(a.trim_start_matches("0x"), 16).ok()).map(|c| 0xff00_0000 | c);
    let (claro, oscuro) = match acento {
        Some(c) => (Tema::desde_color(c, false), Tema::desde_color(c, true)),
        None => (Tema::CLARO, Tema::OSCURO),
    };
    let mut i = Iconos::new();
    i.poner_estilo(Estilo::B);
    let categorias = [
        ("oficina", "Oficina"),
        ("diseno", "Diseño y gráficos"),
        ("programacion", "Programación"),
        ("internet", "Internet y comunicación"),
        ("multimedia", "Multimedia y juegos"),
        ("discos", "Discos, copias y ficheros"),
        ("sistema", "Sistema y utilidades"),
        ("seguridad", "Seguridad"),
        ("cajas", "Cajas"),
    ];
    let todos: Vec<&str> = i.nombres().collect();
    let mut hechos = 0;
    for (k, (cat, titulo)) in categorias.iter().enumerate() {
        let nombres: Vec<&str> = todos.iter().copied().filter(|n| i.buscar(n).is_some_and(|x| i.categoria(x) == *cat)).collect();
        hechos += nombres.len();
        let ruta = format!("{carpeta}/{:02}-{cat}.ppm", k + 1);
        hoja(&ruta, titulo, &nombres, &claro, &oscuro, &mut i);
        eprintln!("{ruta}: {} tipos", nombres.len());
    }
    let ficheros = ["carpeta", "carpeta-casa", "carpeta-musica", "carpeta-descargas", "fichero", "texto", "documento", "imagen", "codigo", "pdf", "programa", "ordenador"];
    let ruta = format!("{carpeta}/{:02}-carpetas-y-ficheros.ppm", categorias.len() + 1);
    hoja(&ruta, "Carpetas, ficheros y aparatos", &ficheros, &claro, &oscuro, &mut i);
    eprintln!("{ruta}; {hechos} tipos de aplicación en total, caché {} bytes", i.bytes());
}
