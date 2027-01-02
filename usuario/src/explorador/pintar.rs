//! El dibujo de una ventana del explorador, a mano con el lienzo del kit (Material 3, los colores del tema): la barra
//! lateral, la de arriba (Atrás, Adelante, migas o campo, Buscar, Vista, Menú, Cerrar), las pestañas, la rejilla o la
//! lista, y lo que flota encima (lo elegido, los trabajos, los avisos, los menús y los diálogos). Cada cosa que se pulsa
//! deja su rectángulo en `Ventana::zonas`.

use crate::iconos::{icono, Fichero};
use crate::logica::{fecha, tamano, tipo_texto, Entrada, Orden};
use crate::{migas, sitios, tr, trf, App, Dialogo, Foco, Icono, Linea, Ventana, Zona};
use alloc::string::String;
use alloc::vec::Vec;
use kit::lienzo::{Color, Lienzo, Rect};
use kit::tema::{self, con_opacidad, mezcla, Tema};
use kit::iconos::Simbolos;
use kit::texto::Fuente;

pub const LATERAL: i32 = 232;
pub const CABECERA: i32 = 52;
pub const PESTANAS: i32 = 40;
pub const CELDA_W: i32 = 124;
pub const CELDA_H: i32 = 140;
pub const ICONO: i32 = 72;
pub const FILA: i32 = 40;
pub const CAB_LISTA: i32 = 36;
const BOTON: i32 = 36;
/// S50, con un tema de relieves: lo que se separan la lista de sitios y el contenido del marco de la ventana, el alto
/// del pie (lo que queda libre en el disco), el de una fila de un menú y el ancho de la barra de desplazar.
const MARGEN: i32 = 10;
const CABEZA_DIALOGO: i32 = 32;
const PIE: i32 = 40;
const FILA_MENU_PIEL: i32 = 32;
const BARRA_LADO: i32 = 16;
const BORDE: i32 = 6;

/// Lo que se ve de la barra lateral: solo si la ventana es ancha.
pub fn con_lateral(w: i32) -> bool {
    w >= 560
}

pub fn que_quepa(f: &mut Fuente, texto: &str, tam: u32, ancho: i32) -> String {
    if f.medir(texto, tam).ancho <= ancho {
        return String::from(texto);
    }
    let mut t = String::from(texto);
    while !t.is_empty() {
        t.pop();
        let prueba = alloc::format!("{}…", t.trim_end());
        if f.medir(&prueba, tam).ancho <= ancho {
            return prueba;
        }
    }
    String::new()
}

/// El nombre de una celda de la rejilla en dos líneas como mucho (cortando por espacios si se puede).
fn dos_lineas(f: &mut Fuente, texto: &str, tam: u32, ancho: i32) -> Vec<String> {
    if f.medir(texto, tam).ancho <= ancho {
        return alloc::vec![String::from(texto)];
    }
    // La primera línea: lo que quepa, cortando por un espacio, un punto o un guion si lo hay.
    let mut corte = 0;
    let mut ultimo_bueno = 0;
    for (i, ch) in texto.char_indices() {
        let fin = i + ch.len_utf8();
        if f.medir(&texto[..fin], tam).ancho > ancho {
            break;
        }
        corte = fin;
        if matches!(ch, ' ' | '.' | '-' | '_') {
            ultimo_bueno = fin;
        }
    }
    if corte == 0 {
        return alloc::vec![que_quepa(f, texto, tam, ancho)];
    }
    let partir = if ultimo_bueno > corte / 2 { ultimo_bueno } else { corte };
    alloc::vec![String::from(texto[..partir].trim_end()), que_quepa(f, texto[partir..].trim_start(), tam, ancho)]
}

fn centrado(f: &mut Fuente, l: &mut Lienzo, cx: i32, base: i32, texto: &str, tam: u32, color: Color) {
    let w = f.medir(texto, tam).ancho;
    f.dibujar(l, cx - w / 2, base, texto, tam, color);
}

// ---------------------------------------------------------------------------------------------------------------
// Símbolos (los de la barra): Material Symbols Rounded, del kit (`kit::iconos`).

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Simbolo {
    Atras,
    Adelante,
    Buscar,
    Rejilla,
    Lista,
    Menu,
    Cerrar,
    Maximizar,
    Mas,
    Casa,
    Papelera,
    Disco,
    FlechaArriba,
    FlechaAbajo,
}

/// El de Material de cada uno.
fn de_material(s: Simbolo) -> kit::iconos::Simbolo {
    use kit::iconos::simbolo as m;
    match s {
        Simbolo::Atras => m::ARROW_BACK,
        Simbolo::Adelante => m::ARROW_FORWARD,
        Simbolo::Buscar => m::SEARCH,
        Simbolo::Rejilla => m::GRID_VIEW,
        Simbolo::Lista => m::VIEW_LIST,
        Simbolo::Menu => m::MENU,
        Simbolo::Cerrar => m::CLOSE,
        Simbolo::Maximizar => m::CROP_SQUARE,
        Simbolo::Mas => m::ADD,
        Simbolo::Casa => m::HOME,
        Simbolo::Papelera => m::DELETE,
        Simbolo::Disco => m::HARD_DRIVE,
        Simbolo::FlechaArriba => m::KEYBOARD_ARROW_UP,
        Simbolo::FlechaAbajo => m::KEYBOARD_ARROW_DOWN,
    }
}

/// El símbolo `s` de 20 centrado en (`cx`, `cy`) (las flechas de ordenar, de 18).
pub fn simbolo(sim: &mut Simbolos, l: &mut Lienzo, s: Simbolo, cx: i32, cy: i32, color: Color) {
    let lado = if matches!(s, Simbolo::FlechaArriba | Simbolo::FlechaAbajo | Simbolo::Maximizar) { 18 } else { 20 };
    simbolo_de(sim, l, s, cx, cy, lado, color);
}

/// El símbolo `s` de `lado` centrado en (`cx`, `cy`).
pub fn simbolo_de(sim: &mut Simbolos, l: &mut Lienzo, s: Simbolo, cx: i32, cy: i32, lado: i32, color: Color) {
    sim.pintar(l, cx - lado / 2, cy - lado / 2, lado, de_material(s), color);
}

/// Una miniatura dentro de `r`, sin deformar, con un borde fino (vecino más cercano: ya viene reducida).
pub fn miniatura(l: &mut Lienzo, img: &kit::imagen::Imagen, r: Rect, t: &Tema) {
    if img.ancho == 0 || img.alto == 0 {
        return;
    }
    let (iw, ih) = (img.ancho as i32, img.alto as i32);
    let (w, h) = if iw * r.h > ih * r.w { (r.w, (ih * r.w / iw).max(1)) } else { ((iw * r.h / ih).max(1), r.h) };
    let d = Rect::new(r.x + (r.w - w) / 2, r.y + (r.h - h) / 2, w, h);
    l.sombra(d, 3, 1, 0, 3, 50);
    let corte = l.recorte().cruce(d);
    for y in corte.y..corte.y + corte.h {
        let sy = ((y - d.y) * ih / h) as usize;
        for x in corte.x..corte.x + corte.w {
            let sx = ((x - d.x) * iw / w) as usize;
            let c = img.px[sy.min(img.alto - 1) * img.ancho + sx.min(img.ancho - 1)];
            let i = y as usize * l.linea + x as usize;
            l.px[i] = c | 0xff00_0000;
        }
    }
    l.borde(d, 3, 1, con_opacidad(t.sobre_superficie, 40));
}

// ---------------------------------------------------------------------------------------------------------------

/// Lo elegido: redondeado, o liso y recto en un tema de relieves (S50).
fn elegido(l: &mut Lienzo, r: Rect, radio: i32, t: &Tema) {
    match t.piel {
        Some(p) => p.elegido(l, r, false),
        None => l.redondeado(r, radio, t.contenedor_secundario()),
    }
}

/// Lo que está debajo del ratón (`fuerza`, la opacidad de la capa de Material).
fn encima(l: &mut Lienzo, r: Rect, radio: i32, fuerza: u32, t: &Tema) {
    match t.piel {
        Some(p) => p.encima(l, r),
        None => l.redondeado(r, radio, con_opacidad(t.sobre_superficie, fuerza)),
    }
}

/// Un botón redondo de la barra (sin fondo; al pasar por encima, una capa). En un tema de relieves (S50), de los suyos.
fn boton(sim: &mut Simbolos, l: &mut Lienzo, v: &mut Ventana, r: Rect, z: Zona, s: Simbolo, t: &Tema, activo: bool) {
    if let Some(p) = t.piel {
        let pulsado = v.encima == z && v.pulsado_en() == Some(z);
        let b = r.dentro(1);
        p.boton(l, b, false, tema::Estado { encima: v.encima == z, pulsado, desactivado: !activo, ..Default::default() });
        simbolo(sim, l, s, b.x + b.w / 2, b.y + b.h / 2 + pulsado as i32, if activo { p.tinta_boton } else { tema::apagado(p.tinta_boton) });
        if activo {
            v.zonas.push((r, z));
        }
        return;
    }
    if !activo {
        simbolo(sim, l, s, r.x + r.w / 2, r.y + r.h / 2, tema::apagado(t.sobre_superficie));
        return;
    }
    if v.encima == z {
        l.redondeado(r, r.h / 2, con_opacidad(t.sobre_superficie, 22));
    }
    simbolo(sim, l, s, r.x + r.w / 2, r.y + r.h / 2, t.sobre_superficie);
    v.zonas.push((r, z));
}

/// Un campo de texto de una línea, con su cursor y lo marcado.
fn linea(l: &mut Lienzo, f: &mut Fuente, r: Rect, ln: &Linea, t: &Tema, tam: u32, foco: bool, vacio: &str) {
    let base = r.y + r.h / 2 + tam as i32 * 36 / 100;
    if ln.texto.is_empty() {
        f.dibujar(l, r.x, base, vacio, tam, t.sobre_variante_superficie);
    }
    // Si no cabe, se ve el final (donde se escribe).
    let antes = f.medir(&ln.texto[..ln.cursor], tam).ancho;
    let corre = (antes - r.w + 4).max(0);
    l.recortar(r);
    let (m0, m1) = ln.marcado();
    if foco && m0 != m1 {
        let x0 = f.medir(&ln.texto[..m0], tam).ancho;
        let x1 = f.medir(&ln.texto[..m1], tam).ancho;
        l.rellenar(Rect::new(r.x + x0 - corre, r.y + 6, x1 - x0, r.h - 12), con_opacidad(t.primario, 70));
    }
    f.dibujar(l, r.x - corre, base, &ln.texto, tam, t.sobre_superficie);
    if foco {
        l.rellenar(Rect::new(r.x + antes - corre, r.y + 8, 2, r.h - 16), t.primario);
    }
    l.soltar_recorte();
}

/// Qué hay elegido y cuánto mide.
fn texto_elegido(p: &crate::Pestana, el: &[usize]) -> String {
    let cosas: Vec<&crate::Cosa> = el.iter().filter_map(|&i| p.cosa(i)).collect();
    let nombres: Vec<&str> = cosas.iter().map(|c| c.e.nombre.as_str()).collect();
    let bytes: u64 = cosas.iter().filter(|c| !c.e.cajon).map(|c| c.e.tam).sum();
    let carpetas = cosas.iter().filter(|c| c.e.cajon).count();
    crate::logica::texto_seleccion(&nombres, bytes, carpetas)
}

pub fn pintar(l: &mut Lienzo, v: &mut Ventana, app: &mut App, ahora: u64, ahora_us: u64) {
    let t = app.tema;
    let (w, h) = (v.w, v.h);
    v.zonas.clear();
    let todo = Rect::new(0, 0, w, h);
    l.borrar(todo, t.superficie);
    let lat = if con_lateral(w) { LATERAL } else { 0 };
    let (reg, med, sim, ico, linux) = (&mut app.regular, &mut app.medio, &mut app.simbolos, &mut app.iconos, &app.iconos_linux);

    // S50: con un tema de relieves, el marco de DashOS, la lista de sitios y el contenido hundidos, y un pie.
    let piel = t.piel;
    let (margen, pie) = if piel.is_some() { (MARGEN, PIE) } else { (0, 0) };
    // --- La barra lateral ---
    if lat > 0 {
        if let Some(p) = piel {
            p.hueco(l, Rect::new(margen, CABECERA, lat - margen, h - CABECERA - pie));
        } else {
            let fondo = t.contenedor_bajo();
            l.rellenar(Rect::new(0, 0, lat, h), fondo);
            v.zonas.push((Rect::new(0, 0, lat, CABECERA), Zona::Barra));
            med.dibujar(l, 22, CABECERA / 2 + 6, tr(4, "Files"), 16, t.sobre_superficie);
        }
        let mut y = CABECERA + 6;
        let lugar = v.p().lugar.clone();
        let busca = v.p().busca.is_some();
        for (i, s) in sitios(v.p().ocultos).iter().enumerate() {
            if i == 2 {
                y += 8;
                match piel {
                    Some(p) => p.raya_menu(l, Rect::new(margen + 10, y, lat - margen - 20, 2)),
                    None => l.rellenar(Rect::new(16, y, lat - 32, 1), t.variante_contorno),
                }
                y += 9;
            }
            let r = if piel.is_some() { Rect::new(margen + 4, y, lat - margen - 8, 40) } else { Rect::new(10, y, lat - 20, 40) };
            let actual = !busca && (lugar == s.lugar || (i != 1 && lugar.dentro_de(&s.lugar) && !lugar.dentro_de(&crate::papelera())));
            let destino = app.arrastre.as_ref().is_some_and(|a| a.sobre == v.sup && a.destino.as_ref() == Some(&s.lugar));
            if actual {
                elegido(l, r, 20, &t);
            } else if destino {
                l.redondeado(r, 20, con_opacidad(t.primario, 60));
            } else if v.encima == Zona::Lugar(i) {
                encima(l, r, 20, 20, &t);
            }
            let tinta = if actual { t.sobre_contenedor_secundario() } else { t.sobre_variante_superficie };
            let que = match s.icono {
                Icono::Casa => Simbolo::Casa,
                Icono::Papelera => Simbolo::Papelera,
                Icono::Disco | Icono::Amiga | Icono::Linux => Simbolo::Disco,
            };
            // El volumen de la caja Amiga, con el icono de su `Disk.info` si lo tiene (rama `iconos-cajas`).
            match (s.icono, app.iconos_amiga.disco()) {
                (Icono::Amiga, Some(img)) => iconos_cajas::dibujo::pintar(l, r.x + 8, r.y + 6, 28, img),
                _ => simbolo(sim, l, que, r.x + 22, r.y + 20, tinta),
            }
            let texto_tinta = if actual { t.sobre_contenedor_secundario() } else { t.sobre_superficie };
            let f = if actual { &mut *med } else { &mut *reg };
            f.dibujar(l, r.x + 44, r.y + 25, s.nombre, 14, texto_tinta);
            if let Some(m) = s.marca {
                // La marca de la caja Amiga (S29): una pastilla de su color, como en la barra de sus ventanas.
                let mw = med.medir(m, 11).ancho + 12;
                let pr = Rect::new(r.x + r.w - mw - 10, r.y + 11, mw, 18);
                // La de la caja Linux, con el suyo (el de la barra de sus ventanas y del monitor).
                let (fondo, tinta) = if m == "LINUX" { (wayland::escena::marca::COLOR_LINUX, wayland::escena::marca::TINTA) } else { (0xffd9_6b1e, 0xffff_ffff) };
                l.redondeado(pr, 9, fondo);
                med.dibujar(l, pr.x + 6, pr.y + 13, m, 11, tinta);
            }
            v.zonas.push((r, Zona::Lugar(i)));
            y += 42;
        }
        // Abajo, lo que queda libre en el disco (con un tema de relieves, en el pie).
        if app.disco.0 > 0 && piel.is_none() {
            let (total, libre) = app.disco;
            let y = h - 52;
            reg.dibujar(l, 22, y, &trf(160, "{} free of {}", &[&tamano(libre), &tamano(total)]), 12, t.sobre_variante_superficie);
            let barra = Rect::new(22, y + 10, lat - 44, 4);
            l.redondeado(barra, 2, t.variante_contorno);
            let usado = ((total - libre.min(total)) as i64 * barra.w as i64 / total.max(1) as i64) as i32;
            l.redondeado(Rect::new(barra.x, barra.y, usado.max(4), 4), 2, t.primario);
        }
        if piel.is_none() {
            l.rellenar(Rect::new(lat - 1, 0, 1, h), con_opacidad(t.variante_contorno, 160));
        }
    }

    // --- La barra de arriba ---
    let x0 = if piel.is_some() { margen - 8 } else { lat };
    if piel.is_none() {
        v.zonas.push((Rect::new(x0, 0, w - x0, CABECERA), Zona::Barra));
    }
    let cy = CABECERA / 2;
    let hay_atras = !v.p().atras.is_empty();
    let hay_adelante = !v.p().adelante.is_empty();
    boton(sim, l, v, Rect::new(x0 + 8, cy - BOTON / 2, BOTON, BOTON), Zona::Atras, Simbolo::Atras, &t, hay_atras);
    boton(sim, l, v, Rect::new(x0 + 8 + BOTON + 2, cy - BOTON / 2, BOTON, BOTON), Zona::Adelante, Simbolo::Adelante, &t, hay_adelante);
    // A la derecha: Cerrar, Maximizar, Menú, Vista, Buscar.
    let mut xr = w - if piel.is_some() { margen } else { 8 } - BOTON;
    // S50: con el marco de DashOS, cerrar y maximizar van en él.
    if piel.is_none() {
        let cerrar = Rect::new(xr, cy - BOTON / 2, BOTON, BOTON);
        if v.encima == Zona::Cerrar {
            l.redondeado(cerrar.dentro(4), (BOTON - 8) / 2, con_opacidad(t.sobre_superficie, 40));
        } else {
            l.redondeado(cerrar.dentro(6), (BOTON - 12) / 2, con_opacidad(t.sobre_superficie, 18));
        }
        simbolo(sim, l, Simbolo::Cerrar, cerrar.x + BOTON / 2, cy, t.sobre_superficie);
        v.zonas.push((cerrar, Zona::Cerrar));
        xr -= BOTON + 2;
        let maxi = Rect::new(xr, cy - BOTON / 2, BOTON, BOTON);
        if v.encima == Zona::Maximizar {
            l.redondeado(maxi.dentro(4), (BOTON - 8) / 2, con_opacidad(t.sobre_superficie, 40));
        } else {
            l.redondeado(maxi.dentro(6), (BOTON - 12) / 2, con_opacidad(t.sobre_superficie, 18));
        }
        simbolo(sim, l, Simbolo::Maximizar, maxi.x + BOTON / 2, cy, t.sobre_superficie);
        v.zonas.push((maxi, Zona::Maximizar));
        xr -= BOTON + 14;
    }
    boton(sim, l, v, Rect::new(xr, cy - BOTON / 2, BOTON, BOTON), Zona::Menu, Simbolo::Menu, &t, true);
    xr -= BOTON + 2;
    let lista = v.p().lista;
    boton(sim, l, v, Rect::new(xr, cy - BOTON / 2, BOTON, BOTON), Zona::Vista, if lista { Simbolo::Rejilla } else { Simbolo::Lista }, &t, true);
    xr -= BOTON + 2;
    let buscar = Rect::new(xr, cy - BOTON / 2, BOTON, BOTON);
    if v.foco == Foco::Buscar {
        let tinta = match piel {
            Some(p) => {
                p.boton(l, buscar.dentro(1), true, tema::Estado { pulsado: true, ..Default::default() });
                p.tinta_principal
            }
            None => {
                l.redondeado(buscar, BOTON / 2, t.contenedor_secundario());
                t.sobre_contenedor_secundario()
            }
        };
        simbolo(sim, l, Simbolo::Buscar, buscar.x + BOTON / 2, cy, tinta);
        v.zonas.push((buscar, Zona::Buscar));
    } else {
        boton(sim, l, v, buscar, Zona::Buscar, Simbolo::Buscar, &t, true);
    }
    // El camino: migas, o el campo (Ctrl+L) o la búsqueda.
    let camino = Rect::new(x0 + 8 + 2 * (BOTON + 2) + 6, cy - 18, (xr - 10 - (x0 + 8 + 2 * (BOTON + 2) + 6)).max(60), 36);
    match v.foco {
        Foco::Camino | Foco::Buscar => {
            match piel {
                Some(p) => p.hueco_de(l, camino.dentro(1), p.hueco, p.seleccion),
                None => {
                    l.redondeado(camino, 10, t.contenedor());
                    l.borde(camino, 10, 2, t.primario);
                }
            }
            let (dentro, vacio) = if v.foco == Foco::Buscar {
                simbolo(sim, l, Simbolo::Buscar, camino.x + 20, cy, t.sobre_variante_superficie);
                (Rect::new(camino.x + 38, camino.y, camino.w - 50, camino.h), trf(161, "Search in {}", &[&migas(&v.p().lugar).last().map_or(String::new(), |m| m.0.clone())]))
            } else {
                (Rect::new(camino.x + 14, camino.y, camino.w - 28, camino.h), String::from(tr(162, "Enter a path, such as Home/Privado")))
            };
            let ln = v.linea.clone();
            linea(l, reg, dentro, &ln, &t, 14, true, &vacio);
            v.zonas.push((camino, Zona::Camino));
        }
        Foco::Contenido => {
            match piel {
                Some(p) => p.hueco(l, camino.dentro(1)),
                None => l.redondeado(camino, 10, t.contenedor()),
            }
            v.zonas.push((camino, Zona::Camino));
            let m = migas(&v.p().lugar);
            // La primera (la raíz), con su icono; si hay más, solo el icono (como Nautilus). Las demás, las que quepan
            // desde la última; si no caben todas, "…" detrás del icono.
            let sim_raiz = if v.p().en_papelera() { Simbolo::Papelera } else if v.p().lugar.raiz == crate::RAIZ_HOME { Simbolo::Casa } else { Simbolo::Disco };
            let anchos: Vec<i32> = m.iter().enumerate().map(|(i, x)| {
                let f = if i == m.len() - 1 { &mut *med } else { &mut *reg };
                if i == 0 && m.len() > 1 { 40 } else if i == 0 { f.medir(&x.0, 14).ancho + 48 } else { f.medir(&x.0, 14).ancho + 20 }
            }).collect();
            let sitio = camino.w - 16 - anchos[0] - 24;
            let mut desde = m.len();
            let mut ocupa = 0;
            while desde > 1 && ocupa + anchos[desde - 1] + 14 <= sitio {
                desde -= 1;
                ocupa += anchos[desde] + 14;
            }
            let desde = desde.min(m.len() - 1).max(1);
            let mut x = camino.x + 4;
            for (i, (texto, _)) in m.iter().enumerate().filter(|(i, _)| *i == 0 || *i >= desde) {
                if i == desde && desde > 1 {
                    reg.dibujar(l, x + 2, cy + 5, "…", 14, t.sobre_variante_superficie);
                    x += 18;
                    reg.dibujar(l, x + 2, cy + 5, "/", 14, con_opacidad(t.sobre_variante_superficie, 160));
                    x += 14;
                }
                let ultima = i == m.len() - 1;
                let ancho = anchos[i].min(camino.x + camino.w - 8 - x);
                let r = Rect::new(x, camino.y + 4, ancho, camino.h - 8);
                if !ultima && v.encima == Zona::Miga(i) {
                    encima(l, r, 8, 22, &t);
                }
                let destino = app.arrastre.as_ref().is_some_and(|a| a.sobre == v.sup && a.destino.as_ref() == Some(&m[i].1));
                if destino {
                    l.redondeado(r, 8, con_opacidad(t.primario, 60));
                }
                let color = if ultima { t.sobre_superficie } else { t.sobre_variante_superficie };
                if i == 0 {
                    simbolo(sim, l, sim_raiz, x + 20, cy, color);
                }
                if i > 0 || m.len() == 1 {
                    let dx = if i == 0 { 38 } else { 10 };
                    let f = if ultima { &mut *med } else { &mut *reg };
                    let tx = que_quepa(f, texto, 14, ancho - dx - 10);
                    f.dibujar(l, x + dx, cy + 5, &tx, 14, color);
                }
                v.zonas.push((r, Zona::Miga(i)));
                x += ancho;
                if !ultima {
                    reg.dibujar(l, x + 2, cy + 5, "/", 14, con_opacidad(t.sobre_variante_superficie, 160));
                    x += 14;
                }
            }
        }
    }

    // --- Las pestañas ---
    let mut y0 = CABECERA;
    let x0 = if piel.is_some() && lat > 0 { lat } else { x0.max(0) };
    if v.pestanas.len() > 1 {
        let n = v.pestanas.len() as i32;
        let ancho_t = ((w - x0 - 16 - 40) / n).min(240);
        for (i, p) in v.pestanas.iter().enumerate() {
            let r = Rect::new(x0 + 8 + i as i32 * ancho_t, y0 + 2, ancho_t - 4, PESTANAS - 8);
            let activa = i == v.activa;
            if let Some(p) = piel {
                // Una lengüeta en relieve; la de delante, del color del contenido.
                let (arriba, r) = (v.encima == Zona::Pestana(i), Rect::new(r.x, r.y + 2, r.w, PESTANAS - 4));
                p.boton_esquinas(l, r, [p.radio_boton, p.radio_boton, 0, 0], false, tema::Estado { encima: arriba && !activa, ..Default::default() });
                if activa {
                    l.rellenar(Rect::new(r.x + 1, r.y + 3, r.w - 2, r.h - 3), p.hueco);
                    l.rellenar(Rect::new(r.x + 1, r.y + 1, r.w - 2, 3), p.seleccion);
                }
            } else if activa {
                l.redondeado(r, 10, t.contenedor_alto());
            } else if v.encima == Zona::Pestana(i) || v.encima == Zona::CerrarPestana(i) {
                l.redondeado(r, 10, con_opacidad(t.sobre_superficie, 16));
            }
            let titulo = p.titulo();
            let f = if activa { &mut *med } else { &mut *reg };
            let tx = que_quepa(f, &titulo, 13, r.w - 44);
            let tw = f.medir(&tx, 13).ancho;
            f.dibujar(l, r.x + (r.w - tw) / 2, r.y + r.h / 2 + 5, &tx, 13, if activa { t.sobre_superficie } else { t.sobre_variante_superficie });
            v.zonas.push((r, Zona::Pestana(i)));
            if activa || v.encima == Zona::Pestana(i) || v.encima == Zona::CerrarPestana(i) {
                let c = Rect::new(r.x + r.w - 28, r.y + (r.h - 22) / 2, 22, 22);
                if v.encima == Zona::CerrarPestana(i) {
                    l.redondeado(c, 11, con_opacidad(t.sobre_superficie, 30));
                }
                simbolo_de(sim, l, Simbolo::Cerrar, c.x + 11, c.y + 11, 16, t.sobre_variante_superficie);
                v.zonas.push((c, Zona::CerrarPestana(i)));
            }
        }
        let mas = Rect::new(x0 + 8 + n * ancho_t, y0 + 4, 30, 30);
        if v.encima == Zona::NuevaPestana {
            l.redondeado(mas, 15, con_opacidad(t.sobre_superficie, 22));
        }
        simbolo(sim, l, Simbolo::Mas, mas.x + 15, mas.y + 15, t.sobre_variante_superficie);
        v.zonas.push((mas, Zona::NuevaPestana));
        y0 += PESTANAS;
    }

    // --- El contenido ---
    let area = match piel {
        Some(p) => {
            let x = if lat > 0 { lat + 8 } else { margen };
            let r = Rect::new(x, y0, w - margen - x, h - y0 - pie);
            p.hueco(l, r);
            r.dentro(if p.bisel { 1 } else { 2 })
        }
        None => Rect::new(x0, y0, w - x0, h - y0),
    };
    v.contenido = area;
    v.zonas.push((area, Zona::Fondo));
    let p_lista = v.p().lista;
    let n = v.p().vista.len();
    let mut cab = 0;
    if p_lista && n > 0 {
        cab = CAB_LISTA;
    }
    let mut dentro = Rect::new(area.x, area.y + cab, area.w, area.h - cab);
    // S50: la barra de desplazar de un tema de relieves tiene su sitio, si hace falta.
    let alto_con = |ancho: i32| if p_lista { n as i32 * FILA + 16 } else { n.div_ceil(((ancho - 24) / CELDA_W).max(1) as usize) as i32 * CELDA_H + 24 };
    let area = if piel.is_some() && alto_con(dentro.w) > dentro.h {
        dentro.w -= BARRA_LADO;
        Rect::new(area.x, area.y, area.w - BARRA_LADO, area.h)
    } else {
        area
    };
    // Las columnas de la lista.
    let col_fecha = 120;
    let col_tipo = if area.w >= 620 { 150 } else { 0 };
    let col_tam = 100;
    let x_fecha = area.x + area.w - 16 - col_fecha;
    let x_tipo = x_fecha - col_tipo;
    let x_tam = x_tipo - col_tam;
    let (cols, alto_total) = if p_lista {
        (1usize, n as i32 * FILA + 16)
    } else {
        let cols = ((dentro.w - 24) / CELDA_W).max(1) as usize;
        (cols, (n.div_ceil(cols)) as i32 * CELDA_H + 24)
    };
    v.columnas = cols;
    v.filas = if p_lista { (dentro.h / FILA).max(1) as usize } else { (dentro.h / CELDA_H).max(1) as usize };
    let max_desplaz = (alto_total - dentro.h).max(0);
    // Que se vea el cursor si lo movió el teclado.
    {
        let p = v.pm();
        if p.anillo
            && let Some(c) = p.sel.cursor
        {
            let (top, bajo) = if p_lista { (c as i32 * FILA, c as i32 * FILA + FILA + 16) } else { ((c / cols) as i32 * CELDA_H, (c / cols) as i32 * CELDA_H + CELDA_H + 24) };
            if top < p.desplaz {
                p.desplaz = top;
            } else if bajo > p.desplaz + dentro.h {
                p.desplaz = bajo - dentro.h;
            }
        }
        p.desplaz = p.desplaz.clamp(0, max_desplaz);
    }
    let desplaz = v.p().desplaz;
    if p_lista && n > 0 {
        let p = v.p();
        let (orden, asc) = (p.orden, p.asc);
        let mut cabeza = |l: &mut Lienzo, f: &mut Fuente, x: i32, ancho: i32, texto: &str, o: Orden, derecha: bool, zonas: &mut Vec<(Rect, Zona)>, encima: Zona| {
            let r = Rect::new(x, area.y + 4, ancho, CAB_LISTA - 8);
            if let Some(p) = piel {
                // Una tira de botones de canto recto, de lado a lado.
                let r = Rect::new(x, area.y, ancho, CAB_LISTA - 2);
                p.boton_esquinas(l, r, [0; 4], false, tema::Estado { encima: encima == Zona::Columna(o), ..Default::default() });
            } else if encima == Zona::Columna(o) {
                l.redondeado(r, 8, con_opacidad(t.sobre_superficie, 16));
            }
            let tw = f.medir(texto, 13).ancho;
            let tx = if derecha { x + ancho - 12 - tw - if orden == o { 16 } else { 0 } } else { x + 12 };
            f.dibujar(l, tx, area.y + CAB_LISTA / 2 + 5, texto, 13, if orden == o { t.sobre_superficie } else { t.sobre_variante_superficie });
            if orden == o {
                simbolo(sim, l, if asc { Simbolo::FlechaArriba } else { Simbolo::FlechaAbajo }, tx + tw + 10, area.y + CAB_LISTA / 2, t.sobre_superficie);
            }
            zonas.push((r, Zona::Columna(o)));
        };
        let enc = v.encima;
        let izda = if piel.is_some() { 0 } else { 8 };
        cabeza(l, med, area.x + izda, x_tam - area.x - izda, tr(163, "Name"), Orden::Nombre, false, &mut v.zonas, enc);
        cabeza(l, med, x_tam, col_tam, tr(164, "Size"), Orden::Tamano, true, &mut v.zonas, enc);
        if col_tipo > 0 {
            cabeza(l, med, x_tipo, col_tipo, tr(165, "Type"), Orden::Tipo, false, &mut v.zonas, enc);
        }
        cabeza(l, med, x_fecha, col_fecha + if piel.is_some() { area.x + area.w - x_fecha - col_fecha } else { 0 }, tr(166, "Modified"), Orden::Fecha, false, &mut v.zonas, enc);
        if piel.is_none() {
            l.rellenar(Rect::new(area.x + 8, area.y + CAB_LISTA - 1, area.w - 16, 1), t.variante_contorno);
        }
    }
    l.recortar(dentro);
    if let (Some(p), false) = (piel, p_lista) {
        p.grano(l, dentro, desplaz);
    }
    let busca = v.p().busca.is_some();
    if n == 0 {
        let p = v.p();
        let (titulo, sub) = if let Some(e) = &p.error {
            (e.clone(), String::new())
        } else if let Some(b) = &p.busca {
            if b.acabada { (String::from(tr(167, "No results")), String::from(tr(168, "Try different words"))) } else { (String::from(tr(169, "Searching…")), String::new()) }
        } else if p.en_papelera() {
            (String::from(tr(170, "Trash is empty")), String::new())
        } else {
            (String::from(tr(171, "Folder is empty")), String::new())
        };
        let cx = dentro.x + dentro.w / 2;
        let cyy = dentro.y + dentro.h / 2;
        l.redondeado(Rect::new(cx - 40, cyy - 72, 80, 80), 40, t.contenedor());
        simbolo_de(sim, l, if p.en_papelera() { Simbolo::Papelera } else if p.busca.is_some() { Simbolo::Buscar } else { Simbolo::Disco }, cx, cyy - 32, 40, t.sobre_variante_superficie);
        centrado(med, l, cx, cyy + 34, &titulo, 18, t.sobre_superficie);
        if !sub.is_empty() {
            centrado(reg, l, cx, cyy + 58, &sub, 14, t.sobre_variante_superficie);
        }
    }
    let ox = if p_lista { 0 } else { (dentro.w - 24 - cols as i32 * CELDA_W) / 2 };
    let destino_arrastre = app.arrastre.as_ref().filter(|a| a.sobre == v.sup).and_then(|a| a.destino.clone());
    for i in 0..n {
        let r = if p_lista {
            Rect::new(dentro.x + 8, dentro.y + 4 + i as i32 * FILA - desplaz, dentro.w - 16, FILA)
        } else {
            let (f, c) = (i / cols, i % cols);
            Rect::new(dentro.x + 12 + ox + c as i32 * CELDA_W, dentro.y + 12 + f as i32 * CELDA_H - desplaz, CELDA_W, CELDA_H)
        };
        if r.y + r.h < dentro.y || r.y > dentro.y + dentro.h {
            continue;
        }
        let p = v.p();
        let cosa = p.cosa(i).unwrap().clone();
        let e = &cosa.e;
        let elegida = p.sel.esta(i);
        let cursor = p.anillo && p.sel.cursor == Some(i);
        let por_encima = v.encima == Zona::Cosa(i);
        let es_destino = e.cajon && destino_arrastre.as_ref() == Some(&cosa.donde.hijo(&e.nombre));
        let mini = app.miniaturas.get(&(cosa.donde.clone(), e.nombre.clone())).and_then(|m| m.as_ref());
        let info = app.iconos_amiga.de(&cosa, &p.cosas, elegida);
        if p_lista {
            if let (Some(p), false) = (piel, elegida) {
                p.alterna(l, r, i);
            }
            if elegida {
                elegido(l, r, 10, &t);
            } else if es_destino {
                l.redondeado(r, 10, con_opacidad(t.primario, 60));
            } else if por_encima {
                encima(l, r, 10, 16, &t);
            }
            if cursor {
                l.borde(r, 10, 2, t.primario);
            }
            icono(ico, linux, l, r.x + 10, r.y + 6, 28, &Fichero::de(e, &cosa.donde).con_info(info), &t, mini);
            let tinta = if elegida { t.sobre_contenedor_secundario() } else { t.sobre_superficie };
            let suave = if elegida { t.sobre_contenedor_secundario() } else { t.sobre_variante_superficie };
            let mut nombre_x = x_tam - (r.x + 50) - 12;
            let nombre = if busca {
                // En la búsqueda: el nombre y, en gris, dónde está.
                let donde = crate::lugar_visible(&cosa.donde);
                let n = que_quepa(reg, &e.nombre, 14, nombre_x);
                let nw = reg.medir(&n, 14).ancho;
                nombre_x -= nw + 12;
                if nombre_x > 40 {
                    let d = que_quepa(reg, &donde, 12, nombre_x);
                    reg.dibujar(l, r.x + 50 + nw + 12, r.y + 25, &d, 12, suave);
                }
                n
            } else {
                que_quepa(reg, &e.nombre, 14, nombre_x)
            };
            reg.dibujar(l, r.x + 50, r.y + 25, &nombre, 14, tinta);
            let tt = if e.cajon { String::from("—") } else { tamano(e.tam) };
            let tw = reg.medir(&tt, 13).ancho;
            reg.dibujar(l, x_tam + col_tam - 12 - tw - 8, r.y + 25, &tt, 13, suave);
            if col_tipo > 0 {
                let tx = que_quepa(reg, &tipo_texto(e), 13, col_tipo - 16);
                reg.dibujar(l, x_tipo + 12, r.y + 25, &tx, 13, suave);
            }
            reg.dibujar(l, x_fecha + 12, r.y + 25, &fecha(e.fecha, ahora), 13, suave);
        } else {
            let cx = r.x + r.w / 2;
            let caja = Rect::new(r.x + 4, r.y + 2, r.w - 8, r.h - 4);
            let icono_r = Rect::new(cx - ICONO / 2 - 8, r.y + 4, ICONO + 16, ICONO + 12);
            // S50: con el bisel duro, cada icono en su marco; el elegido, hundido y en azul.
            if piel.is_some_and(|p| p.marco_icono(l, icono_r, elegida)) {
                if es_destino && !elegida {
                    l.rellenar(icono_r.dentro(1), con_opacidad(t.contenedor_primario, 120));
                }
            } else if elegida {
                // S50: en un tema de relieves, el objeto se queda como es (con un velo azul) y lo elegido es su nombre.
                match piel {
                    Some(p) => p.encima(l, icono_r),
                    None => l.redondeado(icono_r, 14, t.contenedor_secundario()),
                }
            } else if es_destino {
                l.redondeado(caja, 14, con_opacidad(t.primario, 60));
            } else if por_encima && piel.is_none() {
                l.redondeado(caja, 14, con_opacidad(t.sobre_superficie, 14));
            }
            icono(ico, linux, l, cx - ICONO / 2, r.y + 10, ICONO, &Fichero::de(e, &cosa.donde).con_info(info), &t, mini);
            let lineas = dos_lineas(reg, &e.nombre, 13, r.w - 14);
            let mut base = r.y + ICONO + 34;
            for ln in &lineas {
                let lw = reg.medir(ln, 13).ancho;
                if elegida {
                    let r = Rect::new(cx - lw / 2 - 6, base - 15, lw + 12, 20);
                    let tinta = match piel {
                        Some(p) => {
                            p.elegido(l, r, false);
                            p.sobre_seleccion
                        }
                        None => {
                            l.redondeado(r, 6, t.primario);
                            t.sobre_primario
                        }
                    };
                    reg.dibujar(l, cx - lw / 2, base, ln, 13, tinta);
                } else {
                    reg.dibujar(l, cx - lw / 2, base, ln, 13, t.sobre_superficie);
                }
                base += 18;
            }
            if cursor {
                l.borde(caja, 14, 2, t.primario);
            }
        }
        v.zonas.push((r.cruce(dentro), Zona::Cosa(i)));
    }
    // El rectángulo de elegir.
    if let Some((x1, y1, x2, y2, _)) = &v.rect {
        let r = Rect::new((*x1).min(*x2), (*y1).min(*y2) - desplaz, (x1 - x2).abs(), (y1 - y2).abs());
        l.rellenar(r, con_opacidad(t.primario, 46));
        l.borde(r, 0, 1, t.primario);
    }
    // La barra de desplazar.
    if max_desplaz > 0 {
        let alto = (dentro.h * dentro.h / alto_total).max(32);
        let y = dentro.y + (dentro.h - alto) * desplaz / max_desplaz;
        if let Some(p) = piel {
            l.soltar_recorte();
            let franja = Rect::new(dentro.x + dentro.w, area.y, BARRA_LADO, area.h);
            let alto = (franja.h * dentro.h / alto_total).max(32);
            p.barra_de_lado(l, franja, (franja.h - alto) * desplaz / max_desplaz, alto, v.encima == Zona::Desplazar);
            v.zonas.push((franja, Zona::Desplazar));
            v.desplazar = (franja.h - alto, max_desplaz);
            l.recortar(dentro);
        } else {
            l.redondeado(Rect::new(dentro.x + dentro.w - 9, y + 2, 5, alto - 4), 3, con_opacidad(t.sobre_superficie, 90));
        }
    }
    l.soltar_recorte();

    // --- El pie, con un tema de relieves: lo elegido o lo que queda libre, y cuánto hay usado ---
    if let Some(p) = piel {
        let (total, libre) = app.disco;
        let usado = total - libre.min(total);
        let base = h - pie / 2 + 5;
        let mut x1 = w - margen;
        if total > 0 {
            let tanto = alloc::format!("{} %", (usado as u128 * 100 / total as u128) as u32);
            let tw = reg.medir(&tanto, 13).ancho;
            reg.dibujar(l, x1 - tw, base, &tanto, 13, t.sobre_superficie);
            let largo = (w / 3).clamp(120, 320);
            let b = Rect::new(x1 - reg.medir("100 %", 13).ancho - 12 - largo, h - pie / 2 - 7, largo, 14);
            p.hueco(l, b);
            let hecho = (usado as i64 * (b.w - 4) as i64 / total as i64) as i32;
            l.degradado(Rect::new(b.x + 2, b.y + 2, hecho.max(2), b.h - 4), [if p.suave { 3.min(hecho / 2) } else { 0 }; 4], p.hecho);
            x1 = b.x - 14;
        }
        let q = v.p();
        let el = q.sel.elegidos();
        let texto = if el.is_empty() {
            trf(160, "{} free of {}", &[&tamano(libre), &tamano(total)])
        } else {
            texto_elegido(q, &el)
        };
        if total > 0 || !el.is_empty() {
            let texto = que_quepa(reg, &texto, 13, x1 - margen - 2);
            reg.dibujar(l, margen + 2, base, &texto, 13, t.sobre_superficie);
        }
    }

    // --- Lo que flota: trabajos, lo elegido y los avisos ---
    let mut abajo = h - 16 - pie;
    for (j, m) in app.trabajos.iter().enumerate().take(3) {
        let r = Rect::new(w - 16 - 360, abajo - 76, 360, 76);
        match piel {
            Some(p) => p.menu(l, r),
            None => {
                l.sombra(r, 16, 3, 0, 10, 60);
                l.redondeado(r, 16, t.contenedor_alto());
            }
        }
        let titulo = que_quepa(med, &m.titulo, 14, r.w - 80);
        med.dibujar(l, r.x + 18, r.y + 26, &titulo, 14, t.sobre_superficie);
        let sub = if m.t.preparando() {
            String::from(tr(172, "Preparing…"))
        } else if m.t.tarea == crate::Tarea::Copiar {
            trf(173, "{} of {}", &[&tamano(m.t.bytes), &tamano(m.t.bytes_total)])
        } else {
            trf(173, "{} of {}", &[&m.t.hechos, &m.t.elementos.len()])
        };
        reg.dibujar(l, r.x + 18, r.y + 46, &sub, 12, t.sobre_variante_superficie);
        let barra = Rect::new(r.x + 18, r.y + 58, r.w - 82, 4);
        l.redondeado(barra, 2, t.contenedor_secundario());
        let hecho = barra.w * m.t.milesimas() as i32 / 1000;
        l.redondeado(Rect::new(barra.x, barra.y, hecho.max(4), 4), 2, t.primario);
        let c = Rect::new(r.x + r.w - 52, r.y + 20, 36, 36);
        l.redondeado(c, 18, if v.encima == Zona::CancelarTrabajo(j) { con_opacidad(t.sobre_superficie, 40) } else { con_opacidad(t.sobre_superficie, 18) });
        simbolo(sim, l, Simbolo::Cerrar, c.x + 18, c.y + 18, t.sobre_superficie);
        v.zonas.push((c, Zona::CancelarTrabajo(j)));
        abajo -= 84;
    }
    // Lo elegido, abajo a la derecha (como la barra flotante de Nautilus).
    {
        let p = v.p();
        let el = p.sel.elegidos();
        // Con un aviso abajo, encima de él (si no, se pisan en una ventana estrecha).
        if v.aviso.is_some() {
            abajo -= 60;
        }
        if !el.is_empty() && app.trabajos.is_empty() && piel.is_none() {
            let texto = texto_elegido(p, &el);
            let texto = que_quepa(reg, &texto, 13, (area.w - 60).max(80));
            let tw = reg.medir(&texto, 13).ancho;
            let r = Rect::new(w - 16 - tw - 28, abajo - 34, tw + 28, 34);
            l.sombra(r, 12, 2, 0, 6, 40);
            l.redondeado(r, 12, t.contenedor_alto());
            reg.dibujar(l, r.x + 14, r.y + 22, &texto, 13, t.sobre_superficie);
        }
    }
    // El aviso, abajo en el centro (como los de libadwaita), con Deshacer si se puede.
    if let Some(av) = &v.aviso {
        if av.hasta <= ahora_us {
            v.aviso = None;
        }
    }
    if let Some(av) = &v.aviso {
        let accion = av.deshacer.is_some();
        let texto = que_quepa(reg, &av.texto, 14, (area.w - 160).max(120));
        let tw = reg.medir(&texto, 14).ancho;
        let aw = if accion { med.medir(tr(174, "Undo"), 14).ancho + 32 } else { 0 };
        let r = Rect::new(area.x + (area.w - tw - aw - 40) / 2, h - 16 - pie - 48 - if app.trabajos.is_empty() { 0 } else { 84 }, tw + aw + 40, 48);
        l.sombra(r, 24, 3, 0, 10, 70);
        l.redondeado(r, 24, t.sobre_superficie);
        reg.dibujar(l, r.x + 20, r.y + 30, &texto, 14, t.superficie);
        if accion {
            let b = Rect::new(r.x + r.w - aw - 8, r.y + 6, aw, 36);
            if v.encima == Zona::Deshacer {
                l.redondeado(b, 18, con_opacidad(t.superficie, 40));
            }
            med.dibujar(l, b.x + 16, r.y + 30, tr(174, "Undo"), 14, t.contenedor_primario);
            v.zonas.push((b, Zona::Deshacer));
        }
    }
    // En la papelera, el botón de vaciar arriba a la derecha del contenido.
    if v.p().en_papelera() && n > 0 && v.dialogo.is_none() {
        let tw = med.medir(tr(85, "Empty Trash"), 13).ancho;
        let b = Rect::new(w - 16 - tw - 32, y0 + if p_lista { CAB_LISTA + 6 } else { 8 }, tw + 32, 34);
        let b = if p_lista { Rect::new(b.x, h - 16 - pie - 34 - if v.p().sel.cuantos() > 0 { 42 } else { 0 }, b.w, b.h) } else { b };
        l.sombra(b, 17, 2, 0, 6, 40);
        l.redondeado(b, 17, if v.encima == Zona::Vaciar { mezcla(t.error, 0xffff_ffff, 30) } else { t.error });
        med.dibujar(l, b.x + 16, b.y + 22, tr(85, "Empty Trash"), 13, 0xffff_ffff);
        v.zonas.push((b, Zona::Vaciar));
    }

    // --- El menú ---
    if let Some(m) = &mut v.menu {
        // (el tema de los menús: uno puede llevarlos siempre en oscuro)
        let t = t.de_barra();
        let piel = t.piel;
        let ancho = 252;
        // S50: en un tema de relieves, filas más juntas y de lado a lado.
        let (fila, aire) = if piel.is_some() { (FILA_MENU_PIEL, 4) } else { (40, 6) };
        let alto: i32 = m.opciones.len() as i32 * fila + 2 * aire;
        let x = m.x.clamp(4, (w - ancho - 4).max(4));
        let y = if m.y + alto > h - 4 { (m.y - alto).max(4) } else { m.y };
        let r = Rect::new(x, y, ancho, alto);
        match piel {
            Some(p) => p.menu(l, r),
            None => {
                l.sombra(r, 14, 4, 0, 12, 70);
                l.redondeado(r, 14, t.contenedor());
            }
        }
        for (i, (texto, _, activa, _)) in m.opciones.iter().enumerate() {
            let o = Rect::new(x + aire, y + aire + i as i32 * fila, ancho - 2 * aire, fila);
            let mut tinta = if *activa { t.sobre_superficie } else { tema::apagado(t.sobre_superficie) };
            if *activa && v.encima == Zona::Opcion(i) {
                match piel {
                    Some(p) => {
                        p.elegido(l, o, false);
                        tinta = p.sobre_seleccion;
                    }
                    None => l.redondeado(o, 10, con_opacidad(t.sobre_superficie, 22)),
                }
            }
            reg.dibujar(l, o.x + 14, o.y + fila / 2 + 5, texto, 14, tinta);
            if *activa {
                v.zonas.push((o, Zona::Opcion(i)));
            }
        }
        v.zonas.push((Rect::new(0, 0, 0, 0), Zona::Nada));
    }

    // --- El diálogo ---
    if let Some(d) = &mut v.dialogo {
        l.rellenar(todo, con_opacidad(0xff00_0000, 90));
        v.zonas.push((todo, Zona::Velo));
        match d {
            Dialogo::Propiedades { i, rect, .. } => {
                let r = *rect;
                l.sombra(r, kit::tema::RADIO_DIALOGO, 6, 0, 18, 90);
                if r.y + r.h < h && r.x + r.w <= w && r.x >= 0 && r.y >= 0 {
                    // El kit deja transparentes las esquinas de fuera del redondeo: ahí se vuelve a poner lo de debajo
                    // (si no, se vería el escritorio a través de la ventana).
                    let radio = kit::tema::RADIO_DIALOGO;
                    let esquinas = [(r.x, r.y), (r.x + r.w - radio, r.y), (r.x, r.y + r.h - radio), (r.x + r.w - radio, r.y + r.h - radio)];
                    let linea_px = l.linea;
                    let mut guardado = Vec::with_capacity((4 * radio * radio) as usize);
                    for &(ex, ey) in &esquinas {
                        for yy in ey..ey + radio {
                            for xx in ex..ex + radio {
                                guardado.push(l.px[yy as usize * linea_px + xx as usize]);
                            }
                        }
                    }
                    let inicio = r.y as usize * linea_px + r.x as usize;
                    let sub = &mut l.px[inicio..];
                    let mut sl = Lienzo::new(sub, r.w, r.h, linea_px);
                    i.ctx.tema = t;
                    i.dibujar(&mut sl);
                    let mut k = 0;
                    for &(ex, ey) in &esquinas {
                        for yy in ey..ey + radio {
                            for xx in ex..ex + radio {
                                let p = &mut l.px[yy as usize * linea_px + xx as usize];
                                let a = *p >> 24;
                                if a < 255 {
                                    *p = tema::mezcla(guardado[k] | 0xff00_0000, *p | 0xff00_0000, a);
                                }
                                k += 1;
                            }
                        }
                    }
                }
            }
            _ => {
                let ancho = 420.min(w - 32);
                let (titulo, texto, botones, filas): (String, String, [&str; 2], Vec<String>) = match d {
                    Dialogo::Nombre { titulo, boton, .. } => (String::from(*titulo), String::new(), [tr(65, "Cancel"), boton], Vec::new()),
                    Dialogo::Confirmar { titulo, texto, boton, .. } => (titulo.clone(), texto.clone(), [tr(65, "Cancel"), boton], Vec::new()),
                    Dialogo::AbrirCon { fichero, programas, .. } => (String::from(tr(175, "Open With")), trf(176, "Choose a program for {}", &[fichero]), [tr(65, "Cancel"), tr(76, "Open")], programas.clone()),
                    Dialogo::Propiedades { .. } => unreachable!(),
                };
                let campo = matches!(d, Dialogo::Nombre { .. });
                let alto_texto = if texto.is_empty() { 0 } else { 44 };
                let alto_filas = (filas.len().min(6) as i32) * 44 + if filas.is_empty() { 0 } else { 8 };
                // S50: con un tema de relieves, una ventana con su barra de título y botones más bajos.
                let (alto_titulo, alto_boton, orilla) = if piel.is_some() { (CABEZA_DIALOGO + 6, 34, 16) } else { (60, 40, 24) };
                let alto = alto_titulo + alto_texto + if campo { 92 } else { 0 } + alto_filas + 24 + alto_boton + orilla;
                let r = Rect::new((w - ancho) / 2, ((h - alto) / 2).max(8), ancho, alto);
                if let Some(p) = piel {
                    l.sombra(r, 8, 6, 0, 18, 90);
                    l.redondeado_esquinas(r, [8, 8, 2, 2], p.linea);
                    let cabeza = Rect::new(r.x, r.y, r.w, CABEZA_DIALOGO);
                    l.rellenar(Rect::new(r.x + 1, r.y + CABEZA_DIALOGO, r.w - 2, r.h - CABEZA_DIALOGO - 1), t.superficie);
                    p.barra_titulo(l, cabeza, 8, true);
                    let tt = que_quepa(med, &titulo, 14, r.w - 28);
                    let activo = p.titulo(true);
                    med.dibujar(l, r.x + 14, r.y + 22, &tt, 14, activo.sombra);
                    med.dibujar(l, r.x + 14, r.y + 21, &tt, 14, activo.tinta);
                } else {
                    l.sombra(r, kit::tema::RADIO_DIALOGO, 6, 0, 18, 90);
                    l.redondeado(r, kit::tema::RADIO_DIALOGO, t.contenedor_alto());
                    let tt = que_quepa(reg, &titulo, 22, r.w - 48);
                    reg.dibujar(l, r.x + 24, r.y + 24 + 26, &tt, 22, t.sobre_superficie);
                }
                let mut y = r.y + alto_titulo;
                if !texto.is_empty() {
                    let tx = que_quepa(reg, &texto, 14, r.w - 48);
                    reg.dibujar(l, r.x + 24, y + 26, &tx, 14, t.sobre_variante_superficie);
                    y += alto_texto;
                }
                if let Dialogo::Nombre { linea: ln, error, .. } = d {
                    // Un campo con borde (Material 3), la etiqueta encima del borde.
                    y += 10;
                    let c = Rect::new(r.x + 24, y, r.w - 48, 52);
                    let color_borde = if error.is_some() { t.error } else { t.primario };
                    let etiqueta = tr(163, "Name");
                    let ln = ln.clone();
                    if let Some(p) = piel {
                        // La etiqueta encima y el campo hundido.
                        reg.dibujar(l, c.x, c.y + 8, etiqueta, 13, t.sobre_superficie);
                        let hueco = Rect::new(c.x, c.y + 16, c.w, 36);
                        p.hueco_de(l, hueco, p.hueco, if error.is_some() { t.error } else { p.seleccion });
                        linea(l, reg, Rect::new(hueco.x + 10, hueco.y + 2, hueco.w - 20, hueco.h - 4), &ln, &t, 14, true, "");
                    } else {
                        l.borde(c, 6, 2, color_borde);
                        let ew = reg.medir(etiqueta, 12).ancho;
                        l.rellenar(Rect::new(c.x + 10, c.y - 2, ew + 8, 4), t.contenedor_alto());
                        reg.dibujar(l, c.x + 14, c.y + 4, etiqueta, 12, color_borde);
                        linea(l, reg, Rect::new(c.x + 16, c.y + 4, c.w - 32, c.h - 8), &ln, &t, 16, true, "");
                    }
                    v.zonas.push((c, Zona::CampoDialogo));
                    y += 58;
                    if let Some(e) = error {
                        reg.dibujar(l, c.x + 16, y + 14, e, 12, t.error);
                    }
                    y += 24;
                }
                if let Dialogo::AbrirCon { programas, elegido, .. } = d {
                    for (i, p) in programas.iter().take(6).enumerate() {
                        let f = Rect::new(r.x + 16, y + i as i32 * 44, r.w - 32, 44);
                        let puesto = *elegido == Some(i);
                        if puesto {
                            self::elegido(l, f, 12, &t);
                        } else if v.encima == Zona::FilaDialogo(i) {
                            encima(l, f, 12, 16, &t);
                        }
                        let e = Entrada { nombre: p.clone(), cajon: false, tam: 0, fecha: 0, modo: 0o755, bits: 0 };
                        icono(ico, linux, l, f.x + 10, f.y + 8, 28, &Fichero::de(&e, &crate::Lugar::raiz(crate::RAIZ_SISTEMA)), &t, None);
                        reg.dibujar(l, f.x + 50, f.y + 28, p, 14, if puesto && piel.is_some() { t.sobre_contenedor_secundario() } else { t.sobre_superficie });
                        v.zonas.push((f, Zona::FilaDialogo(i)));
                    }
                    if programas.is_empty() {
                        reg.dibujar(l, r.x + 24, y + 20, tr(177, "There are no programs in SYS:Programs"), 14, t.sobre_variante_superficie);
                    }
                    y += alto_filas;
                }
                // Los botones, a la derecha: Cancelar (de texto) y el de hacer (lleno; rojo si borra).
                let _ = y;
                let by = r.y + r.h - orilla - alto_boton;
                let mut bx = r.x + r.w - 24;
                for (i, b) in botones.iter().enumerate().rev() {
                    let tw = med.medir(b, 14).ancho;
                    let bw = tw + if piel.is_some() { 36 } else { 48 };
                    bx -= bw;
                    let br = Rect::new(bx, by, bw, alto_boton);
                    let peligro = i == 1 && matches!(d, Dialogo::Confirmar { .. });
                    if let Some(p) = piel {
                        let e = tema::Estado { encima: v.encima == Zona::BotonDialogo(i), ..Default::default() };
                        p.boton(l, br, i == 1, e);
                        let f = if i == 1 { &mut *med } else { &mut *reg };
                        let tw = f.medir(b, 14).ancho;
                        f.dibujar(l, bx + (bw - tw) / 2, by + alto_boton / 2 + 5, b, 14, if i == 1 { p.tinta_principal } else { p.tinta_boton });
                        v.zonas.push((br, Zona::BotonDialogo(i)));
                        bx -= 8;
                        continue;
                    }
                    if i == 1 {
                        let fondo = if peligro { t.error } else { t.primario };
                        l.redondeado(br, 20, if v.encima == Zona::BotonDialogo(i) { mezcla(fondo, 0xffff_ffff, 30) } else { fondo });
                        med.dibujar(l, bx + 24, by + 26, b, 14, if peligro { 0xffff_ffff } else { t.sobre_primario });
                    } else {
                        if v.encima == Zona::BotonDialogo(i) {
                            l.redondeado(br, 20, con_opacidad(t.primario, 30));
                        }
                        med.dibujar(l, bx + 24, by + 26, b, 14, t.primario);
                    }
                    v.zonas.push((br, Zona::BotonDialogo(i)));
                    bx -= 8;
                }
            }
        }
    }

    // --- Lo que se arrastra ---
    if let Some(a) = &app.arrastre
        && a.sobre == v.sup
        && let Some(c) = a.cosas.first()
    {
        let (x, y) = (a.x + 12, a.y + 10);
        l.redondeado(Rect::new(x - 4, y - 4, 56, 56), 12, con_opacidad(t.contenedor_alto(), 200));
        icono(ico, linux, l, x, y, 48, &Fichero::de(&c.e, &c.donde), &t, None);
        if a.cosas.len() > 1 {
            let n = alloc::format!("{}", a.cosas.len());
            let nw = med.medir(&n, 12).ancho;
            let b = Rect::new(x + 36, y - 8, (nw + 12).max(22), 22);
            l.redondeado(b, 11, t.primario);
            med.dibujar(l, b.x + (b.w - nw) / 2, b.y + 16, &n, 12, t.sobre_primario);
        }
    }

    // --- Los bordes para cambiar el tamaño y las esquinas ---
    if !v.maximizada && piel.is_none() {
        let b = BORDE;
        v.zonas.push((Rect::new(0, 0, w, b), Zona::Borde(1)));
        v.zonas.push((Rect::new(0, h - b, w, b), Zona::Borde(2)));
        v.zonas.push((Rect::new(0, 0, b, h), Zona::Borde(4)));
        v.zonas.push((Rect::new(w - b, 0, b, h), Zona::Borde(8)));
        v.zonas.push((Rect::new(0, 0, 2 * b, 2 * b), Zona::Borde(5)));
        v.zonas.push((Rect::new(w - 2 * b, 0, 2 * b, 2 * b), Zona::Borde(9)));
        v.zonas.push((Rect::new(0, h - 2 * b, 2 * b, 2 * b), Zona::Borde(6)));
        v.zonas.push((Rect::new(w - 2 * b, h - 2 * b, 2 * b, 2 * b), Zona::Borde(10)));
        l.borde(todo, kit::tema::RADIO_VENTANA, 1, con_opacidad(t.sobre_superficie, 40));
        l.esquinas_transparentes(todo, kit::tema::RADIO_VENTANA);
    }
}
