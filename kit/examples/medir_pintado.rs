//! Cuánto cuesta repintar una ventana como la de Tachyon (una fila de botones y un campo arriba, una zona de dibujo
//! grande y una línea de estado) a 1920 × 1080, en el PC: `cargo run --release --example medir_pintado`.
//!
//! - "desplazar": el programa pinta la zona entera y la enseña (lo que hace Tachyon en cada paso de la rueda).
//! - "encima": el puntero pasa de un botón a otro (solo cambian dos botones).
//! - "estado": cambia el texto de la línea de estado.
//!
//! Para cada caso, el tiempo de un repintado y los píxeles que se le dicen al compositor que cambiaron: repintando la
//! ventana entera (como antes) y solo lo cambiado.

use kit::controles::{Boton, Campo, Hijo, Interfaz, Texto};
use kit::lienzo::{Lienzo, Rect};
use kit::objetos::{atr, Arbol, Valor};
use kit::tema::Tema;
use kit::zona::Zona;
use std::time::{Duration, Instant};

const W: i32 = 1920;
const H: i32 = 1080;
const VUELTAS: u32 = 60;

fn main() {
    let mut a = Arbol::new();
    let mut botones = Vec::new();
    for t in ["Atrás", "Adelante", "Recargar", "Inicio"] {
        botones.push(a.crear(Boton, &[(atr::TEXTO, Valor::Texto(t.into())), (atr::ESTILO, Valor::Int(2))]));
    }
    let campo = a.crear(Campo, &[(atr::TEXTO, Valor::Texto("https://www.youtube.com/results?search_query=freemem".into()))]);
    let zona = Zona::new(320, 200);
    let estado_zona = zona.estado.clone();
    let z = a.crear(zona, &[]);
    let estado = a.crear(Texto, &[(atr::TEXTO, Valor::Texto("Listo".into()))]);
    let mut fila: Vec<Hijo> = botones.iter().map(|&b| Hijo::Obj(b)).collect();
    fila.push(Hijo::Obj(campo));
    let raiz = Hijo::Columna(vec![Hijo::Fila(fila), Hijo::Obj(z), Hijo::Obj(estado)]);
    let mut i = Interfaz::new(a, raiz, Tema::CLARO);
    i.esquinas = kit::tema::RADIO_VENTANA;
    i.colocar(Rect::new(0, 0, W, H));
    let mut px = vec![0u32; (W * H) as usize];
    let mut l = Lienzo::new(&mut px, W, H, W as usize);
    let dibujar = |i: &mut Interfaz, l: &mut Lienzo| -> i64 { i.dibujar_cambios(l).iter().map(|r| r.w as i64 * r.h as i64).sum() };
    dibujar(&mut i, &mut l);
    // (la zona ya tiene su medida: el programa pinta en ella)
    estado_zona.borrow_mut().a_medida();
    dibujar(&mut i, &mut l);

    // Cada caso dos veces: "todo" (como antes: la ventana entera, que es lo que se le decía al compositor) y
    // "cambios" (`dibujar_cambios`).
    let caso = |nombre: &str, i: &mut Interfaz, l: &mut Lienzo, cambiar: &mut dyn FnMut(&mut Interfaz, u32)| {
        for todo in [true, false] {
            let mut total = Duration::ZERO;
            let mut px_dichos = 0i64;
            for k in 0..VUELTAS {
                cambiar(i, k);
                if todo {
                    i.olvidar_dibujo();
                }
                let t = Instant::now();
                px_dichos += dibujar(i, l);
                total += t.elapsed();
            }
            let ms = total.as_secs_f64() * 1000.0 / VUELTAS as f64;
            let mpx = px_dichos as f64 / VUELTAS as f64 / 1e6;
            let como = if todo { "todo" } else { "cambios" };
            println!("{nombre:10} {como:8} {ms:7.2} ms por repintado, {mpx:5.2} Mpx dichos al compositor");
        }
    };

    caso("desplazar", &mut i, &mut l, &mut |i, k| {
        {
            let mut e = estado_zona.borrow_mut();
            let (p, w, _) = e.a_medida();
            for (n, d) in p.iter_mut().enumerate() {
                *d = 0xff00_0000 | ((n as u32 / w as u32 + k * 7) & 0xff) * 0x10101;
            }
        }
        let v = i.arbol.leer(z, atr::VERSION).map_or(0, Valor::int) + 1;
        i.arbol.poner(z, atr::VERSION, Valor::Int(v));
    });
    caso("encima", &mut i, &mut l, &mut |i, k| {
        let r = i.sitios[&botones[(k % 2) as usize]];
        i.raton(r.x + 4, r.y + 4, false);
    });
    caso("estado", &mut i, &mut l, &mut |i, k| {
        i.arbol.poner(estado, atr::TEXTO, Valor::Texto(format!("Cargando {k}…")));
    });
}
