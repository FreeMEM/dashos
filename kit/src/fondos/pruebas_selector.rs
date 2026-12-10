//! Pruebas de PC del selector de fondos (S57): grupos de color, índice, miniaturas, filtro, vistas y pase, con las
//! hostiles (líneas rotas, caminos raros, medidas absurdas).

use super::selector::*;
use super::Azar;
use crate::imagen::Imagen;
use crate::lienzo::Rect;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

#[test]
fn grupos_de_color() {
    assert_eq!(grupo(0xffff_0000), 0);
    assert_eq!(grupo(0xffff_8000), 1);
    assert_eq!(grupo(0xffff_ff00), 2);
    assert_eq!(grupo(0xff80_ff00), 3);
    assert_eq!(grupo(0xff00_ff00), 4);
    assert_eq!(grupo(0xff00_ff80), 5);
    assert_eq!(grupo(0xff00_ffff), 6);
    assert_eq!(grupo(0xff00_80ff), 7);
    assert_eq!(grupo(0xff00_00ff), 8);
    assert_eq!(grupo(0xff80_00ff), 9);
    assert_eq!(grupo(0xffff_00ff), 10);
    assert_eq!(grupo(0xffff_0080), 11);
    // El rojo de un poco antes de 360 grados es rojo, no rosa.
    assert_eq!(grupo(0xffff_0010), 0);
    // Grises: sin color, casi negro, poco saturado, casi blanco.
    for c in [0, 0xff00_0000, 0xff80_8080, 0xff10_0018, 0xff9a_9090, 0xfff8_f8ff, 0xffff_ffff] {
        assert_eq!(grupo(c), GRISES, "{:08x}", c);
    }
    // El azul de serie de DashOS (204060) y un atardecer.
    assert_eq!(grupo(0xff20_4060), 7);
    assert_eq!(grupo(0xffe0_7030), 1);
    assert_eq!(grupo_de_nombre(" Blue "), Some(8));
    assert_eq!(grupo_de_nombre("vaya"), None);
    // Todos los colores caen en algún grupo.
    for c in (0..0x100_0000u32).step_by(9973) {
        assert!((grupo(0xff00_0000 | c) as usize) < GRUPOS);
    }
}

fn ficha(camino: &str, w: u32, h: u32, semilla: u32, fecha: u64) -> Ficha {
    Ficha { camino: camino.to_string(), tam: 1000, fecha, ancho: w, alto: h, semilla, sabida: true, favorito: false }
}

#[test]
fn ficha_nombre_y_carpeta() {
    let f = ficha("Home:Wallpapers/Mar azul.png", 0, 0, 0, 0);
    assert_eq!((f.nombre(), f.raiz(), f.carpeta()), ("Mar azul.png", "Mar azul", "Home:Wallpapers"));
    let a = ficha("animated:aurora", 0, 0, 0, 0);
    assert_eq!((a.nombre(), a.carpeta(), a.animado()), ("aurora", "animated", true));
    let s = ficha("SYS:Wallpapers/x/y.png", 0, 0, 0, 0);
    assert_eq!(s.carpeta(), "SYS:Wallpapers/x");
    let raro = ficha("Home:.oculto", 0, 0, 0, 0);
    assert_eq!(raro.raiz(), ".oculto");
}

#[test]
fn indice_ida_y_vuelta() {
    let mut a = ficha("Home:Wallpapers/ondas.png", 1920, 1080, 0xff20_4060, 1_765_000_000);
    a.favorito = true;
    let b = Ficha::nueva("SYS:Wallpapers/mar.png", 5000, 1_700_000_000);
    let c = ficha("animated:aurora", 0, 0, 0xff33_aa66, 0);
    let t = escribir_indice(&[a.clone(), b.clone(), c.clone()]);
    let s = core::str::from_utf8(&t).unwrap();
    assert!(s.starts_with("# "));
    assert!(s.contains("Home:Wallpapers/ondas.png\t1000\t1765000000\t1920x1080\t204060\tfc\n"));
    assert_eq!(leer_indice(&t), vec![a, b, c]);
}

#[test]
fn indice_hostil() {
    let mut t = String::from("# cabecera\n\nbasura\nHome:Wallpapers/a.png\t1\t2\t3x4\t00ff00\tc\n");
    // Repetido (con otras mayúsculas): la primera vez.
    t.push_str("home:wallpapers/A.PNG\t9\t9\t9x9\t000000\t-\n");
    // Campos que no valen.
    t.push_str("Home:Wallpapers/b.png\tx\t2\t3x4\t00ff00\tc\n");
    t.push_str("Home:Wallpapers/c.png\t1\t2\t34\t00ff00\tc\n");
    t.push_str("Home:Wallpapers/d.png\t1\t2\t3x4\t0ff00\tc\n");
    t.push_str("Home:../e.png\t1\t2\t3x4\t00ff00\tc\n");
    t.push_str("animated:nada\t0\t0\t0x0\t000000\t-\n");
    t.push_str("Home:Wallpapers/f.png\t1\t2\t3x4\t00ff00\n");
    let v = leer_indice(t.as_bytes());
    assert_eq!(v.len(), 2, "{:?}", v);
    assert_eq!(v[0].semilla, 0xff00_ff00);
    // Sin marcas: ni favorito ni color sabido.
    assert!(!v[1].sabida && !v[1].favorito);
    // Bytes que no son UTF-8, o nada.
    assert!(leer_indice(&[0xff, 0xfe, b'\n']).is_empty());
    assert!(leer_indice(b"").is_empty());
    // Demasiadas líneas: hasta MAX_FICHAS.
    let mut mucho = String::new();
    for k in 0..MAX_FICHAS + 50 {
        mucho.push_str(&alloc::format!("Home:Wallpapers/{}.png\t1\t2\t3x4\t000000\t-\n", k));
    }
    assert_eq!(leer_indice(mucho.as_bytes()).len(), MAX_FICHAS);
}

#[test]
fn indice_al_dia() {
    let mut fav = ficha("Home:Wallpapers/a.png", 10, 20, 0xff00_00ff, 100);
    fav.favorito = true;
    let quieto = ficha("Home:Wallpapers/b.png", 10, 20, 0xffff_0000, 100);
    let se_va = ficha("Home:Wallpapers/c.png", 10, 20, 0xffff_0000, 100);
    let indice = vec![fav.clone(), quieto.clone(), se_va];
    let hay = vec![
        // a cambió de fecha: se vuelve a mirar, sigue siendo favorito.
        ("Home:Wallpapers/a.png".to_string(), 1000, 200),
        ("Home:Wallpapers/b.png".to_string(), 1000, 100),
        ("Home:Wallpapers/nuevo.png".to_string(), 5, 300),
        // Repetido y raro: fuera.
        ("Home:Wallpapers/B.png".to_string(), 1, 1),
        ("Home:../x.png".to_string(), 1, 1),
    ];
    let (v, por_mirar) = al_dia(&indice, &hay);
    assert_eq!(v.len(), 3);
    assert_eq!(por_mirar, 2);
    assert!(v[0].favorito && !v[0].sabida && v[0].fecha == 200);
    assert_eq!(v[1], quieto);
    assert_eq!(v[2], Ficha::nueva("Home:Wallpapers/nuevo.png", 5, 300));
}

#[test]
fn miniaturas() {
    // Un nombre por camino, tamaño y fecha; el camino, sin mirar mayúsculas.
    let a = nombre_miniatura("Home:Wallpapers/a.png", 1, 2);
    assert_eq!(a, nombre_miniatura("home:wallpapers/A.png", 1, 2));
    assert_ne!(a, nombre_miniatura("Home:Wallpapers/a.png", 1, 3));
    assert_ne!(a, nombre_miniatura("Home:Wallpapers/a.png", 2, 2));
    assert!(a.ends_with(".thumb") && a.len() == 16 + 6);
    // Hacer una de una imagen grande y pequeña (cubre sin deformar).
    let grande = Imagen { ancho: 1920, alto: 1080, px: (0..1920 * 1080).map(|i| if (i % 1920) < 960 { 0xffff_0000 } else { 0xff00_00ff }).collect() };
    let m = hacer_miniatura(&grande, 0xff00_0000);
    assert_eq!((m.ancho, m.alto), (MINI_ANCHO, MINI_ALTO));
    assert_eq!(m.px[MINI_ANCHO / 4] & 0xff_ffff, 0xff_0000);
    assert_eq!(m.px[MINI_ANCHO * 3 / 4] & 0xff_ffff, 0x00_00ff);
    let alta = Imagen { ancho: 3, alto: 500, px: vec![0x8000_ff00; 1500] };
    let m2 = hacer_miniatura(&alta, 0xff00_0000);
    assert!(m2.px.iter().all(|&p| p >> 24 == 0xff));
    // Ida y vuelta.
    let b = miniatura_a_bytes(&m, 0xff12_3456, (1920, 1080));
    let (img, semilla, medida) = miniatura_de_bytes(&b).unwrap();
    assert_eq!((semilla, medida), (0xff12_3456, (1920, 1080)));
    assert_eq!(img.px, m.px);
    // Cortada, de otra medida o de otra cosa: no.
    assert!(miniatura_de_bytes(&b[..b.len() - 1]).is_none());
    assert!(miniatura_de_bytes(b"DWT1").is_none());
    let mut otra = b.clone();
    otra[4] = 10;
    assert!(miniatura_de_bytes(&otra).is_none());
    let mut magia = b.clone();
    magia[0] = b'X';
    assert!(miniatura_de_bytes(&magia).is_none());
    // Las que sobran: las que no son de ningún fondo del índice (y solo las .thumb).
    let f = vec![Ficha::nueva("Home:Wallpapers/a.png", 1, 2), Ficha::nueva("animated:aurora", 0, 0)];
    let en_cajon = vec![a.clone(), nombre_miniatura("Home:Wallpapers/a.png", 1, 3), "notas.txt".to_string()];
    assert_eq!(sobran(&f, &en_cajon), vec![nombre_miniatura("Home:Wallpapers/a.png", 1, 3)]);
}

fn coleccion() -> Vec<Ficha> {
    let mut v = vec![
        ficha("Home:Wallpapers/rojo.png", 1920, 1080, 0xffe0_2020, 1_000_000),
        ficha("Home:Wallpapers/azul grande.png", 3840, 2160, 0xff20_40e0, 2_000_000),
        ficha("SYS:Wallpapers/azul pequeño.png", 800, 600, 0xff20_40e0, 3_000_000),
        ficha("SYS:Wallpapers/gris.png", 1920, 1080, 0xff80_8080, 4_000_000),
        ficha("animated:aurora", 0, 0, 0xff20_c080, 0),
        Ficha::nueva("Home:Wallpapers/sin mirar.png", 1, 5_000_000),
    ];
    v[1].favorito = true;
    v[4].favorito = true;
    v
}

#[test]
fn filtrar() {
    let v = coleccion();
    let ahora = 5_000_000;
    let todos = Filtro::default();
    assert!(todos.vacio());
    // Por nombre: azul grande, azul pequeño, aurora, gris, rojo, sin mirar.
    assert_eq!(todos.aplicar(&v, ahora), vec![4, 1, 2, 3, 0, 5]);
    let por = |f: Filtro| f.aplicar(&v, ahora);
    assert_eq!(por(Filtro { grupo: Some(8), ..Default::default() }), vec![1, 2]);
    assert_eq!(por(Filtro { grupo: Some(GRISES), ..Default::default() }), vec![3]);
    assert_eq!(por(Filtro { favoritos: true, ..Default::default() }), vec![4, 1]);
    assert_eq!(por(Filtro { carpeta: Some("sys:wallpapers".to_string()), ..Default::default() }), vec![2, 3]);
    assert_eq!(por(Filtro { tipo: Tipo::Animados, ..Default::default() }), vec![4]);
    assert_eq!(por(Filtro { tipo: Tipo::Imagenes, ..Default::default() }), vec![1, 2, 3, 0, 5]);
    // Los que llenan 1920 × 1080 sin estirar (y los animados); el sin mirar, no se sabe: fuera.
    assert_eq!(por(Filtro { llenan: Some((1920, 1080)), ..Default::default() }), vec![4, 1, 3, 0]);
    // Del último mes (31 días = 2 678 400 s): de 2 321 600 en adelante.
    assert_eq!(por(Filtro { fecha: Fecha::Mes, ..Default::default() }), vec![4, 2, 3, 5]);
    assert_eq!(por(Filtro { busca: "AZ gra".to_string(), ..Default::default() }), vec![1]);
    assert_eq!(por(Filtro { busca: "png".to_string(), ..Default::default() }), Vec::<usize>::new());
    // Juntos.
    assert_eq!(por(Filtro { grupo: Some(8), favoritos: true, ..Default::default() }), vec![1]);
    // El orden por color: rojo (0), aurora (verde-azulado, 5), azules (8), grises (gris y el sin mirar, de oscuro a
    // claro: el sin mirar no tiene color, 0, y va antes).
    assert_eq!(por(Filtro { orden: Orden::Color, ..Default::default() }), vec![0, 4, 1, 2, 5, 3]);
    assert_eq!(por(Filtro { orden: Orden::Recientes, ..Default::default() }), vec![5, 3, 2, 1, 0, 4]);
}

#[test]
fn filtro_en_texto() {
    let f = Filtro {
        grupo: Some(8),
        favoritos: true,
        carpeta: Some("Home:Wallpapers".to_string()),
        tipo: Tipo::Imagenes,
        llenan: Some((1920, 1080)),
        fecha: Fecha::Semana,
        busca: "mar".to_string(),
        orden: Orden::Color,
    };
    let t = f.a_texto();
    assert_eq!(t, "group=blue;favorites;folder=Home:Wallpapers;type=images;fills=1920x1080;date=week;search=mar;order=color");
    assert_eq!(Filtro::de_texto(&t), (f, 0));
    assert_eq!(Filtro::default().a_texto(), "");
    assert_eq!(Filtro::de_texto(""), (Filtro::default(), 0));
    // Lo que no vale se salta y se cuenta.
    let (g, malos) = Filtro::de_texto("group=morado; fills=0x5;fills=99999x2;type=video;date=ayer;order=tamaño;folder=Home:../x;raro;;search=a\u{7}b");
    assert_eq!(malos, 8);
    assert_eq!(g, Filtro { busca: "ab".to_string(), ..Default::default() });
    // Lo buscado con ';' o '=' no rompe el texto.
    let h = Filtro { busca: "a;b=c".to_string(), ..Default::default() };
    assert_eq!(Filtro::de_texto(&h.a_texto()).0.busca, "a b c");
}

/// Que cada forma tenga tramos dentro de su caja, y que su centro esté dentro.
fn formas_sanas(d: &Disposicion) {
    for f in &d.formas {
        assert!(!f.caja.vacio());
        let (cx, cy) = f.centro();
        assert!(f.contiene(cx, cy), "{:?}", f);
        for y in f.caja.y..f.caja.y + f.caja.h {
            let (a, b) = f.tramo(y).unwrap_or_else(|| panic!("{:?} sin tramo en {}", f, y));
            assert!(a >= f.caja.x && b <= f.caja.x + f.caja.w && a < b, "{:?} {} {} {}", f, y, a, b);
        }
        assert!(f.tramo(f.caja.y - 1).is_none() && f.tramo(f.caja.y + f.caja.h).is_none());
    }
}

#[test]
fn vista_cuadricula() {
    let area = Rect::new(0, 100, 1000, 500);
    let d = disponer(Vista::Cuadricula, 50, area, 0, 0, 1920);
    formas_sanas(&d);
    // 240 de miniatura: (1000 + 12) / 252 = 4 columnas de 241.
    assert_eq!(d.columnas, 4);
    assert_eq!(d.formas[0].caja, Rect::new(0, 100, 241, 135));
    assert_eq!(d.formas[1].caja.x, 253);
    // Solo las filas que se ven: 500 / 147 → 4 filas (la última, cortada).
    assert_eq!(d.formas.len(), 16);
    assert_eq!(d.alto_total, 13 * 147 - 12);
    assert_eq!(d.en(10, 110), Some(0));
    assert_eq!(d.en(245, 110), None);
    // Desplazada: la primera que se ve es de la fila 2.
    let d2 = disponer(Vista::Cuadricula, 50, area, 0, 300, 1920);
    assert_eq!(d2.formas[0].i, 8);
    // Para ver la 40 (fila 10) hay que bajar.
    let caja = Rect::new(0, 100 + 10 * 147, 241, 135);
    assert_eq!(para_ver(caja, area, 0, d.alto_total), 10 * 147 + 135 - 500);
    assert_eq!(para_ver(Rect::new(0, 100, 10, 10), area, 0, d.alto_total), 0);
}

#[test]
fn vista_panal() {
    let area = Rect::new(20, 0, 1200, 700);
    let d = disponer(Vista::Panal, 30, area, 0, 0, 1920);
    formas_sanas(&d);
    assert!(d.columnas >= 3);
    // Las filas impares, corridas medio hexágono; las cajas no se salen del área a lo ancho.
    let c = d.columnas;
    assert!(d.formas[c].caja.x > d.formas[0].caja.x);
    for f in &d.formas {
        assert!(f.caja.x >= area.x && f.caja.x + f.caja.w <= area.x + area.w, "{:?}", f);
    }
    // Las puntas del hexágono: en la fila de arriba, solo el centro.
    let h = d.formas[0];
    let (a, b) = h.tramo(h.caja.y).unwrap();
    assert!(b - a < h.caja.w / 4);
    assert!(!h.contiene(h.caja.x + 1, h.caja.y + 1));
    // Dos hexágonos vecinos no se pisan.
    let (h0, h1) = (d.formas[0], d.formas[1]);
    for y in h0.caja.y..h0.caja.y + h0.caja.h {
        if let (Some((_, b0)), Some((a1, _))) = (h0.tramo(y), h1.tramo(y)) {
            assert!(b0 <= a1);
        }
    }
}

#[test]
fn vista_franjas() {
    let area = Rect::new(0, 200, 1920, 600);
    let (ancha, estrecha, inclina) = medidas_franjas(area);
    assert!(ancha > 3 * estrecha && inclina > 0);
    // La elegida (la 10), en el centro y ancha; las de al lado, estrechas.
    let d = disponer(Vista::Franjas, 30, area, 10 * PASO, 0, 1920);
    formas_sanas(&d);
    let e = d.forma(10).unwrap();
    assert_eq!(e.caja.w, ancha + inclina);
    assert!((e.centro().0 - 960).abs() <= 1);
    assert_eq!(d.forma(11).unwrap().caja.w, estrecha + inclina);
    // La elegida va la última (encima).
    assert_eq!(d.formas.last().unwrap().i, 10);
    // No se pisan: el tramo de cada una acaba antes que el de la siguiente, en cada fila.
    let mut orden: Vec<Forma> = d.formas.clone();
    orden.sort_by_key(|f| f.i);
    for par in orden.windows(2) {
        for y in [area.y, area.y + area.h / 2, area.y + area.h - 1] {
            let (_, b) = par[0].tramo(y).unwrap();
            let (a, _) = par[1].tramo(y).unwrap();
            assert!(b <= a, "{:?} {:?} en {}", par[0], par[1], y);
        }
    }
    // Inclinadas: arriba, más a la derecha que abajo.
    assert!(e.tramo(area.y).unwrap().0 > e.tramo(area.y + area.h - 1).unwrap().0);
    // Al principio y al final no se sale de la lista; a medio camino, las dos medio anchas.
    assert_eq!(disponer(Vista::Franjas, 30, area, -500, 0, 1920).forma(0).unwrap().caja.w, ancha + inclina);
    let medio = disponer(Vista::Franjas, 30, area, 10 * PASO + PASO / 2, 0, 1920);
    let (w10, w11) = (medio.forma(10).unwrap().caja.w, medio.forma(11).unwrap().caja.w);
    assert!((w10 - w11).abs() <= 1 && w10 < ancha && w10 > estrecha);
    // Con la primera elegida no queda hueco a la izquierda ni a la derecha: la lista empieza en el borde.
    let inicio = disponer(Vista::Franjas, 30, area, 0, 0, 1920);
    let izq = inicio.formas.iter().map(|f| f.caja.x).min().unwrap();
    let der = inicio.formas.iter().map(|f| f.caja.x + f.caja.w).max().unwrap();
    assert_eq!(izq, area.x);
    assert!(der >= area.x + area.w, "hueco a la derecha: {}", der);
    // Y con la última, lo mismo al revés.
    let fin = disponer(Vista::Franjas, 30, area, 29 * PASO, 0, 1920);
    assert_eq!(fin.formas.iter().map(|f| f.caja.x + f.caja.w).max().unwrap(), area.x + area.w);
    assert!(fin.formas.iter().map(|f| f.caja.x).min().unwrap() <= area.x);
    // Pocas que caben todas: centradas.
    let pocas = disponer(Vista::Franjas, 3, area, 0, 0, 1920);
    let (a, b) = (pocas.formas.iter().map(|f| f.caja.x).min().unwrap(), pocas.formas.iter().map(|f| f.caja.x + f.caja.w).max().unwrap());
    assert!((a - area.x - (area.x + area.w - b)).abs() <= 1);
    // Una sola, y ninguna.
    assert_eq!(disponer(Vista::Franjas, 1, area, 0, 0, 1920).formas.len(), 1);
    assert!(disponer(Vista::Franjas, 0, area, 0, 0, 1920).formas.is_empty());
    assert!(disponer(Vista::Panal, 5, Rect::default(), 0, 0, 1920).formas.is_empty());
}

#[test]
fn vistas_con_medidas_absurdas() {
    for vista in Vista::TODAS {
        for area in [Rect::new(0, 0, 1, 1), Rect::new(-50, -50, 30, 2000), Rect::new(0, 0, 16384, 3)] {
            for n in [1, 2, 1000] {
                let d = disponer(vista, n, area, i32::MAX / 2, 1_000_000, 40);
                for f in &d.formas {
                    assert!(f.i < n);
                    for y in f.caja.y..f.caja.y + f.caja.h.min(50) {
                        if let Some((a, b)) = f.tramo(y) {
                            assert!(a < b);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn flechas_y_vistas() {
    assert_eq!(vecino(Vista::Cuadricula, 10, 4, 5, Hacia::Abajo), 9);
    assert_eq!(vecino(Vista::Cuadricula, 10, 4, 7, Hacia::Abajo), 9);
    assert_eq!(vecino(Vista::Cuadricula, 10, 4, 2, Hacia::Arriba), 0);
    assert_eq!(vecino(Vista::Franjas, 10, 4, 2, Hacia::Abajo), 3);
    assert_eq!(vecino(Vista::Panal, 10, 3, 0, Hacia::Izquierda), 0);
    assert_eq!(vecino(Vista::Panal, 10, 3, 99, Hacia::Derecha), 9);
    assert_eq!(vecino(Vista::Panal, 10, 3, 4, Hacia::Fin), 9);
    assert_eq!(vecino(Vista::Panal, 0, 3, 4, Hacia::Fin), 0);
    assert_eq!(Vista::Franjas.siguiente().siguiente().siguiente(), Vista::Franjas);
    assert_eq!(Vista::de_nombre("Honeycomb"), Some(Vista::Panal));
    // La animación llega, sin pasarse, y sin quedarse quieta.
    let mut x = 0;
    for _ in 0..200 {
        x = acercar(x, 1000, 16_000, 200_000);
        assert!(x <= 1000);
    }
    assert_eq!(x, 1000);
    assert_eq!(acercar(5, 0, 1, 1_000_000), 4);
    assert_eq!(acercar(5, 9, 0, 0), 9);
}

#[test]
fn pase() {
    let lista: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
    let mut azar = Azar(7);
    assert_eq!(siguiente_pase(&lista, Some("b"), OrdenPase::Seguido, &mut azar), Some(2));
    assert_eq!(siguiente_pase(&lista, Some("C"), OrdenPase::Seguido, &mut azar), Some(0));
    assert_eq!(siguiente_pase(&lista, None, OrdenPase::Seguido, &mut azar), Some(0));
    assert_eq!(siguiente_pase(&[], Some("b"), OrdenPase::Azar, &mut azar), None);
    // Al azar: nunca el de ahora, y salen todos los demás.
    let mut vistos = [0; 3];
    for _ in 0..300 {
        let k = siguiente_pase(&lista, Some("b"), OrdenPase::Azar, &mut azar).unwrap();
        assert_ne!(k, 1);
        vistos[k] += 1;
    }
    assert!(vistos[0] > 50 && vistos[2] > 50);
    assert_eq!(siguiente_pase(&lista[..1], Some("a"), OrdenPase::Azar, &mut azar), Some(0));
    assert_eq!(OrdenPase::de_nombre("RANDOM"), Some(OrdenPase::Azar));
    assert_eq!(FuentePase::de_nombre("filter"), Some(FuentePase::Filtro));
    // Las listas del pase, del índice.
    let v = coleccion();
    assert_eq!(lista_pase(&v, FuentePase::Favoritos, &Filtro::default(), 0), vec!["animated:aurora".to_string(), "Home:Wallpapers/azul grande.png".to_string()]);
    let f = Filtro { grupo: Some(8), ..Default::default() };
    assert_eq!(lista_pase(&v, FuentePase::Filtro, &f, 0).len(), 2);
    assert!(lista_pase(&v, FuentePase::Carpeta, &f, 0).is_empty());
}
