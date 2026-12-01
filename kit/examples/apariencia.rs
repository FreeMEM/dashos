//! Ajustes > Apariencia con controles de verdad (lo pidió el usuario el 2026-12-01): el modo con botones segmentados,
//! el acento con muestras de color, los interruptores y un desplegable. Lo dibuja en un PPM para mirarlo en el PC:
//! `cargo run --example apariencia -- salida.ppm [oscuro]`.

use kit::controles::{Ciclo, Deslizador, Hijo, Interfaz, Interruptor, Muestras, Segmentado, Texto};
use kit::lienzo::{Lienzo, Rect};
use kit::objetos::{atr, Arbol, Valor};
use kit::tema::Tema;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let oscuro = args.get(2).map(String::as_str) == Some("oscuro");
    let tema = if oscuro { Tema::OSCURO } else { Tema::CLARO };
    let mut a = Arbol::new();
    let t = |a: &mut Arbol, s: &str, estilo: i64| a.crear(Texto, &[(atr::TEXTO, Valor::Texto(s.into())), (atr::ESTILO, Valor::Int(estilo))]);
    let titulo = t(&mut a, "Apariencia", 1);
    let explica = t(&mut a, "El modo, el color y cómo se ven los programas de las cajas.", 2);
    let modo_t = t(&mut a, "Modo", 0);
    let modo = a.crear(Segmentado, &[(atr::OPCIONES, Valor::Texto("Claro|Oscuro".into())), (atr::VALOR, Valor::Int(oscuro as i64))]);
    let color_t = t(&mut a, "Color de acento", 0);
    let color = a.crear(Muestras, &[(atr::OPCIONES, Valor::Texto("6750a4|0061a4|006a6a|386a20|7d5260|984061|8b5000".into())), (atr::VALOR, Valor::Int(1))]);
    let fondo = a.crear(Interruptor, &[(atr::ETIQUETA, Valor::Texto("Paleta del fondo".into())), (atr::VALOR, Valor::Bool(false))]);
    let cajas = a.crear(Interruptor, &[(atr::ETIQUETA, Valor::Texto("Programas de las cajas como DashOS".into())), (atr::VALOR, Valor::Bool(true))]);
    let escala = a.crear(Ciclo, &[(atr::OPCIONES, Valor::Texto("Automático|1x|2x|3x".into())), (atr::VALOR, Valor::Int(0)), (atr::ETIQUETA, Valor::Texto("Ampliar ventanas Amiga".into()))]);
    let mem_t = t(&mut a, "Memoria de la caja Amiga: 256 MB", 0);
    let mem = a.crear(Deslizador, &[(atr::VALOR, Valor::Int(25))]);
    let raiz = Hijo::Columna(vec![
        Hijo::Obj(titulo),
        Hijo::Obj(explica),
        Hijo::Espacio(8),
        Hijo::Obj(modo_t),
        Hijo::Obj(modo),
        Hijo::Obj(color_t),
        Hijo::Obj(color),
        Hijo::Obj(fondo),
        Hijo::Obj(cajas),
        Hijo::Obj(escala),
        Hijo::Obj(mem_t),
        Hijo::Obj(mem),
    ]);
    let mut i = Interfaz::new(a, raiz, tema);
    i.esquinas = 16;
    i.margen = 24;
    i.foco = Some(color);
    let (w, h) = (520, 640);
    eprintln!("medida: {:?}", i.medida());
    i.colocar(Rect::new(0, 0, w, h));
    let mut px = vec![0u32; (w * h) as usize];
    let mut l = Lienzo::new(&mut px, w, h, w as usize);
    i.dibujar(&mut l);
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for p in &px {
        out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
    }
    std::fs::write(&args[1], out).unwrap();
}
