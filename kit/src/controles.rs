//! Los controles (K5) con el aspecto de Material 3, y la `Interfaz` que los junta: los objetos, cómo se colocan, el
//! tema y el ratón. Medidas de la especificación de Material 3: botón de 40 de alto con 24 de relleno a los lados y
//! esquinas redondas; casilla de 18 dentro de una zona de 40; deslizador con carril de 16 y agarre de 4 × 44; menú
//! desplegable con contorno, de 56, y su menú. Con el foco del teclado, el anillo de Material 3 (3 de grosor, 2 por
//! fuera, del color secundario).

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::grupos::{self, Medida, Nodo, SIN_MAX};
use crate::lienzo::{Lienzo, Rect};
use crate::objetos::{atr, Arbol, Atr, Clase, Obj, Valor};
use crate::tema::{self, Estado, Tema};
use crate::texto::Fuente;

/// Lo que necesitan los controles para medirse y dibujarse.
pub struct Contexto {
    pub tema: Tema,
    pub regular: Fuente,
    pub medium: Fuente,
    /// Los Material Symbols de los controles (la flecha del desplegable, los iconos de una lista), con su caché.
    pub simbolos: crate::iconos::Simbolos,
}

impl Contexto {
    pub fn new(tema: Tema) -> Self {
        Self { tema, regular: Fuente::regular(), medium: Fuente::medium(), simbolos: crate::iconos::Simbolos::new() }
    }
}

fn texto_de(attrs: &BTreeMap<Atr, Valor>) -> alloc::string::String {
    attrs.get(&atr::TEXTO).map(Valor::texto).unwrap_or_default()
}

fn desactivado(attrs: &BTreeMap<Atr, Valor>) -> bool {
    attrs.get(&atr::DESACTIVADO).is_some_and(Valor::bool)
}

/// Un texto (`TextObject` de MUI).
pub struct Texto;

impl Clase for Texto {
    fn nombre(&self) -> &'static str {
        "texto"
    }

    fn medida(&self, attrs: &BTreeMap<Atr, Valor>, ctx: &mut Contexto) -> Medida {
        let (tam, titulo, _) = estilo_texto(attrs, &ctx.tema);
        let f = if titulo { &mut ctx.medium } else { &mut ctx.regular };
        let t = texto_de(attrs);
        let m = f.medir(&t, tam);
        let alto = alto_de_linea(tam).max(m.alto());
        // S55: partido en líneas, de ancho su palabra más larga y de alto las líneas que salen con el ancho que tuvo.
        if attrs.get(&atr::PARTIR).is_some_and(Valor::bool) {
            let dado = attrs.get(&atr::ANCHO_DADO).map_or(0, Valor::int) as i32;
            let palabra = t.split([' ', '\n']).map(|p| f.medir(p, tam).ancho).max().unwrap_or(0);
            let n = partir_lineas(f, &t, tam, if dado > 0 { dado } else { SIN_MAX }).len().max(1) as i32;
            return Medida { min: (palabra, n * alto), max: (SIN_MAX, n * alto), peso: 100, arriba: 0 };
        }
        Medida { min: (m.ancho, alto), max: (SIN_MAX, alto), peso: 100, arriba: 0 }
    }

    fn dibujar(&self, attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut Contexto, _e: Estado) {
        let (tam, titulo, tinta) = estilo_texto(attrs, &ctx.tema);
        let f = if titulo { &mut ctx.medium } else { &mut ctx.regular };
        let t = texto_de(attrs);
        if attrs.get(&atr::PARTIR).is_some_and(Valor::bool) {
            let lineas = partir_lineas(f, &t, tam, r.w);
            let alto = alto_de_linea(tam).max(f.medir("Ág", tam).alto());
            let arriba = r.y + (r.h - alto * lineas.len() as i32).max(0) / 2;
            for (k, linea) in lineas.iter().enumerate() {
                let m = f.medir(linea, tam);
                let base = arriba + k as i32 * alto + (alto - m.alto()) / 2 + m.sube;
                f.dibujar(l, r.x, base, linea, tam, tinta);
            }
            return;
        }
        let m = f.medir(&t, tam);
        let base = r.y + (r.h - m.alto()) / 2 + m.sube;
        f.dibujar(l, r.x, base, &t, tam, tinta);
    }
}

/// S55: un texto partido en líneas que quepan en `ancho` (por palabras; un salto de línea parte siempre). Una palabra
/// que no cabe sola va en su línea, entera.
pub fn partir_lineas(f: &mut Fuente, t: &str, tam: u32, ancho: i32) -> Vec<alloc::string::String> {
    let mut out = Vec::new();
    for parrafo in t.split('\n') {
        let mut linea = alloc::string::String::new();
        for palabra in parrafo.split(' ').filter(|p| !p.is_empty()) {
            let prueba = if linea.is_empty() { alloc::string::String::from(palabra) } else { alloc::format!("{} {}", linea, palabra) };
            if !linea.is_empty() && f.medir(&prueba, tam).ancho > ancho {
                out.push(core::mem::replace(&mut linea, alloc::string::String::from(palabra)));
            } else {
                linea = prueba;
            }
        }
        out.push(linea);
    }
    out
}

/// S55: el texto cortado con "…" para que quepa en `ancho` (entero si cabe).
pub fn cortar_con_puntos(f: &mut Fuente, t: &str, tam: u32, ancho: i32) -> alloc::string::String {
    if f.medir(t, tam).ancho <= ancho {
        return alloc::string::String::from(t);
    }
    let puntos = if f.tiene('…') { "…" } else { "..." };
    let cortes: Vec<usize> = t.char_indices().map(|(i, _)| i).collect();
    // La parte más larga que cabe con los puntos detrás (búsqueda binaria entre los cortes).
    let (mut a, mut b) = (0usize, cortes.len());
    while a < b {
        let m = (a + b).div_ceil(2);
        let prueba = alloc::format!("{}{}", t[..cortes[m.min(cortes.len() - 1)]].trim_end(), puntos);
        if m < cortes.len() && f.medir(&prueba, tam).ancho <= ancho { a = m } else { b = m - 1 }
    }
    alloc::format!("{}{}", t[..cortes.get(a).copied().unwrap_or(0)].trim_end(), puntos)
}

/// El alto de línea de Material 3 para cada tamaño de su escala de tipos (headline small 24/32, title large 22/28,
/// body large 16/24, body medium y label large 14/20, body small 12/16).
pub fn alto_de_linea(tam: u32) -> i32 {
    match tam {
        24 => 32,
        22 => 28,
        16 => 24,
        14 => 20,
        12 => 16,
        t => (t * 4 / 3) as i32,
    }
}

/// El tamaño, si va en medium y el color de un texto según su `ESTILO`, con la escala de tipos de Material 3:
/// 1, el título de un diálogo o de una ventana (headline small: 24, regular); 2, el texto secundario (body medium: 14,
/// en el color suave); 3, el rótulo de un grupo de controles (title small: 14, medium, en el color suave); si no, el
/// cuerpo (body large: 16).
fn estilo_texto(attrs: &BTreeMap<Atr, Valor>, t: &Tema) -> (u32, bool, crate::lienzo::Color) {
    match attrs.get(&atr::ESTILO).map_or(0, Valor::int) {
        1 => (24, false, t.sobre_superficie),
        2 => (14, false, t.sobre_variante_superficie),
        3 => (14, true, t.sobre_variante_superficie),
        _ => (t.letra(), false, t.sobre_superficie),
    }
}

/// La marca de un grupo: el primer hijo de una `Hijo::Fila` o `Hijo::Columna` que se quiere ocultar entero (con
/// `atr::OCULTO`). No se ve ni ocupa sitio.
pub struct Marca;

impl Clase for Marca {
    fn nombre(&self) -> &'static str {
        "marca"
    }
}

/// Un botón de Material 3: relleno (de serie), tonal (1), de texto (2) o el principal de la ventana (3: tonal, y en azul
/// en un tema de relieves, donde los demás van neutros), según su `ESTILO`. Su `CLIC` pasa a sí y vuelve a no con cada
/// clic (para avisos con `Igual(sí)`).
pub struct Boton;

impl Clase for Boton {
    fn nombre(&self) -> &'static str {
        "botón"
    }

    fn medida(&self, attrs: &BTreeMap<Atr, Valor>, ctx: &mut Contexto) -> Medida {
        // Material 3: a su medida (24 de relleno a cada lado, 12 en los de texto), sin estirarse; con un hueco delante,
        // quedan al final de la fila.
        let md = tema::medidas();
        let relleno = if attrs.get(&atr::ESTILO).map_or(0, Valor::int) == 2 { md.boton_relleno } else { 2 * md.boton_relleno };
        let m = ctx.medium.medir(&texto_de(attrs), ctx.tema.letra_etiqueta);
        Medida { min: (m.ancho + relleno, md.boton), max: (m.ancho + relleno, md.boton), peso: 100, arriba: 0 }
    }

    fn dibujar(&self, attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut Contexto, e: Estado) {
        let t = &ctx.tema;
        let estilo = attrs.get(&atr::ESTILO).map_or(0, Valor::int);
        // S50: con piel, todo botón va en relieve; el principal de la ventana, en azul.
        if let Some(p) = t.piel {
            // (sin piel, el relleno es el principal; en el escritorio, con `boton_neutro`, hay uno en cada fila: ahí solo
            // lo es el que lo pide, `ESTILO` 3)
            let principal = estilo == 3 || estilo == 0 && !tema::medidas().boton_neutro;
            p.boton(l, r, principal, e);
            let tinta = if e.desactivado { tema::apagado(t.sobre_superficie) } else if principal { p.tinta_principal } else { p.tinta_boton };
            let tam = t.letra_etiqueta;
            let texto = texto_de(attrs);
            let m = ctx.medium.medir(&texto, tam);
            let hundido = (e.pulsado && !e.desactivado) as i32;
            ctx.medium.dibujar(l, r.x + (r.w - m.ancho) / 2, r.y + (r.h - m.alto()) / 2 + m.sube + hundido, &texto, tam, tinta);
            if e.anillo && !e.desactivado {
                p.foco(l, r.dentro(-2), p.radio_boton + 2);
            }
            return;
        }
        let (fondo, tinta) = match (e.desactivado, estilo) {
            (true, 2) => (None, tema::apagado(t.sobre_superficie)),
            (true, _) => (Some(tema::fondo_apagado(t.sobre_superficie)), tema::apagado(t.sobre_superficie)),
            (false, 1 | 3) => (Some(t.contenedor_secundario()), t.sobre_contenedor_secundario()),
            (false, 2) => (None, t.primario),
            (false, 0) if tema::medidas().boton_neutro => (Some(t.contenedor_alto()), t.sobre_superficie),
            (false, _) => (Some(t.primario), t.sobre_primario),
        };
        let radio = match tema::medidas().boton_radio {
            0 => t.radio_boton,
            r => r,
        }
        .min(r.h / 2);
        if let Some(fondo) = fondo {
            l.redondeado(r, radio, fondo);
        }
        if let Some(c) = tema::capa(e, tinta) {
            l.redondeado(r, radio, c);
        }
        let tam = t.letra_etiqueta;
        let texto = texto_de(attrs);
        let m = ctx.medium.medir(&texto, tam);
        let base = r.y + (r.h - m.alto()) / 2 + m.sube;
        ctx.medium.dibujar(l, r.x + (r.w - m.ancho) / 2, base, &texto, tam, tinta);
        // Con el foco del teclado, el anillo de Material 3: 3 de grosor, 2 por fuera.
        if e.anillo && !e.desactivado {
            l.borde(r.dentro(-5), radio + 5, 3, t.secundario);
        }
    }

    fn pulsable(&self) -> bool {
        true
    }

    fn usa_teclado(&self) -> bool {
        true
    }

    /// Con el foco, Intro o espacio lo pulsan.
    fn escribir(&self, _attrs: &BTreeMap<Atr, Valor>, tecla: crate::teclado::Tecla) -> Vec<(Atr, Valor)> {
        use crate::teclado::Tecla;
        match tecla {
            Tecla::Intro | Tecla::Letra(' ') => alloc::vec![(atr::CLIC, Valor::Bool(true)), (atr::CLIC, Valor::Bool(false))],
            _ => Vec::new(),
        }
    }

    fn clic(&self, _attrs: &BTreeMap<Atr, Valor>) -> Vec<(Atr, Valor)> {
        alloc::vec![(atr::CLIC, Valor::Bool(true)), (atr::CLIC, Valor::Bool(false))]
    }
}

/// Una casilla de Material 3: un cuadrado de 18 con esquinas de 2, con contorno de 2 sin marcar, y relleno del primario
/// con su marca si `VALOR` es sí. Con el foco, el espacio la cambia. Con `ETIQUETA`, su texto a la derecha (body large,
/// 16), y toda la fila se pulsa (Material 3: la etiqueta es parte del control); sin ella, es una casilla suelta de 40.
pub struct Casilla;

/// Donde empieza la etiqueta de una casilla: tras la zona de la casilla, el hueco y 4 más (con Material 3, 52: el
/// anillo de foco llega a 45).
fn casilla_etiqueta() -> i32 {
    let md = tema::medidas();
    md.casilla_zona + md.hueco + 4
}

impl Clase for Casilla {
    fn nombre(&self) -> &'static str {
        "casilla"
    }

    fn medida(&self, attrs: &BTreeMap<Atr, Valor>, ctx: &mut Contexto) -> Medida {
        let etiqueta = attrs.get(&atr::ETIQUETA).map(Valor::texto).unwrap_or_default();
        let z = tema::medidas().casilla_zona;
        if etiqueta.is_empty() {
            return Medida::fija(z, z);
        }
        let m = ctx.regular.medir(&etiqueta, ctx.tema.letra());
        Medida { min: (casilla_etiqueta() + m.ancho + 8, z), max: (SIN_MAX, z), peso: 100, arriba: 0 }
    }

    fn dibujar(&self, attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut Contexto, e: Estado) {
        let t = &ctx.tema;
        let marcada = attrs.get(&atr::VALOR).is_some_and(Valor::bool);
        let etiqueta = attrs.get(&atr::ETIQUETA).map(Valor::texto).unwrap_or_default();
        // Con etiqueta, la casilla a la izquierda (su zona de 40) y el texto detrás; sin ella, en el centro.
        let md = tema::medidas();
        let (z, lado) = (md.casilla_zona, md.casilla);
        let cx = if etiqueta.is_empty() { r.x + r.w / 2 } else { r.x + z / 2 };
        let cy = r.y + r.h / 2;
        if !etiqueta.is_empty() {
            let tam = t.letra();
            let m = ctx.regular.medir(&etiqueta, tam);
            let tinta = if e.desactivado { tema::apagado(t.sobre_superficie) } else { t.sobre_superficie };
            ctx.regular.dibujar(l, r.x + casilla_etiqueta(), r.y + (r.h - m.alto()) / 2 + m.sube, &etiqueta, tam, tinta);
        }
        let t = &ctx.tema;
        let caja = Rect::new(cx - lado / 2, cy - lado / 2, lado, lado);
        if let Some(p) = t.piel {
            p.casilla(l, caja, marcada, e);
            if e.anillo && !e.desactivado {
                p.foco(l, caja.dentro(-3), 3);
            }
            return;
        }
        // La capa de estado es un círculo de 40 alrededor: del primario encima o con el foco de una marcada, y al
        // pulsar una sin marcar (va a quedar marcada); del texto en lo demás.
        let capa = if marcada != e.pulsado { t.primario } else { t.sobre_superficie };
        if let Some(c) = tema::capa(e, capa) {
            l.redondeado(Rect::new(cx - z / 2, cy - z / 2, z, z), z / 2, c);
        }
        if marcada {
            let fondo = if e.desactivado { tema::apagado(t.sobre_superficie) } else { t.primario };
            l.redondeado(caja, 2, fondo);
            // La marca (el icono "check" en 18): dos trazos de 2, suavizados, en octavos de píxel.
            let tinta = if e.desactivado { t.superficie } else { t.sobre_primario };
            let p = |x: i32, y: i32| (caja.x * 8 + x * lado / 18, caja.y * 8 + y * lado / 18);
            l.trazo(p(30, 74), p(58, 102), 16, tinta);
            l.trazo(p(58, 102), p(115, 45), 16, tinta);
        } else {
            // El contorno de 2: más oscuro (el del texto) encima, con el foco o pulsada.
            let borde = if e.desactivado {
                tema::apagado(t.sobre_superficie)
            } else if e.encima || e.anillo || e.pulsado {
                t.sobre_superficie
            } else {
                t.sobre_variante_superficie
            };
            l.borde(caja, 2, 2, borde);
        }
        // Con el foco del teclado, el anillo de Material 3 alrededor de la capa: 3 de grosor, 2 por fuera.
        if e.anillo && !e.desactivado {
            let a = z / 2 + 5;
            l.borde(Rect::new(cx - a, cy - a, 2 * a, 2 * a), a, 3, t.secundario);
        }
    }

    fn pulsable(&self) -> bool {
        true
    }

    fn usa_teclado(&self) -> bool {
        true
    }

    /// Con el foco, el espacio la marca o la desmarca.
    fn escribir(&self, attrs: &BTreeMap<Atr, Valor>, tecla: crate::teclado::Tecla) -> Vec<(Atr, Valor)> {
        match tecla {
            crate::teclado::Tecla::Letra(' ') => self.clic(attrs),
            _ => Vec::new(),
        }
    }

    fn clic(&self, attrs: &BTreeMap<Atr, Valor>) -> Vec<(Atr, Valor)> {
        let v = attrs.get(&atr::VALOR).is_some_and(Valor::bool);
        alloc::vec![(atr::VALOR, Valor::Bool(!v))]
    }
}

/// El texto de cada opción (`OPCIONES`, separadas por `|`).
fn opciones_de(attrs: &BTreeMap<Atr, Valor>) -> Vec<alloc::string::String> {
    let t = attrs.get(&atr::OPCIONES).map(Valor::texto).unwrap_or_default();
    if t.is_empty() { Vec::new() } else { t.split('|').map(alloc::string::String::from).collect() }
}

/// Un interruptor de Material 3 (Ajustes, pedido por el usuario el 2026-12-01): la etiqueta a la izquierda y el
/// interruptor al final de la fila. Carril de 52 × 32 redondo; apagado, el contenedor más alto con contorno de 2 y el
/// asa de 16 en el color del contorno a la izquierda; encendido, el carril en el primario y el asa de 24 en el color
/// sobre el primario a la derecha (28 al pulsar). `VALOR` (bool); el clic y el espacio lo cambian.
pub struct Interruptor;

const INTERRUPTOR_ANCHO: i32 = 52;

impl Clase for Interruptor {
    fn nombre(&self) -> &'static str {
        "interruptor"
    }

    fn medida(&self, attrs: &BTreeMap<Atr, Valor>, ctx: &mut Contexto) -> Medida {
        let etiqueta = attrs.get(&atr::ETIQUETA).map(Valor::texto).unwrap_or_default();
        let m = if etiqueta.is_empty() { 0 } else { ctx.regular.medir(&etiqueta, ctx.tema.letra()).ancho + 16 };
        let alto = tema::medidas().interruptor;
        Medida { min: (m + INTERRUPTOR_ANCHO + 8, alto), max: (SIN_MAX, alto), peso: 100, arriba: 0 }
    }

    fn dibujar(&self, attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut Contexto, e: Estado) {
        let encendido = attrs.get(&atr::VALOR).is_some_and(Valor::bool);
        let etiqueta = attrs.get(&atr::ETIQUETA).map(Valor::texto).unwrap_or_default();
        if !etiqueta.is_empty() {
            let tam = ctx.tema.letra();
            let m = ctx.regular.medir(&etiqueta, tam);
            let tinta = if e.desactivado { tema::apagado(ctx.tema.sobre_superficie) } else { ctx.tema.sobre_superficie };
            ctx.regular.dibujar(l, r.x, r.y + (r.h - m.alto()) / 2 + m.sube, &etiqueta, tam, tinta);
        }
        let t = &ctx.tema;
        // S50: con piel, una casilla (o un interruptor) al final de la fila.
        if let Some(p) = t.piel {
            let caja = Rect::new(r.x + r.w - 4 - 18, r.y + (r.h - 18) / 2, 18, 18);
            p.si_o_no(l, caja, encendido, e);
            if e.anillo && !e.desactivado {
                p.foco(l, caja.dentro(-3), 3);
            }
            return;
        }
        let carril = Rect::new(r.x + r.w - INTERRUPTOR_ANCHO - 4, r.y + (r.h - 32) / 2, INTERRUPTOR_ANCHO, 32);
        let cy = carril.y + 16;
        if encendido {
            let fondo = if e.desactivado { tema::apagado(t.sobre_superficie) } else { t.primario };
            l.redondeado(carril, 16, fondo);
        } else {
            l.redondeado(carril, 16, if e.desactivado { tema::apagado(t.variante_superficie) } else { t.contenedor_alto() });
            l.borde(carril, 16, 2, if e.desactivado { tema::apagado(t.sobre_superficie) } else { t.contorno });
        }
        let lado = if e.pulsado { 28 } else if encendido { 24 } else { 16 };
        let cx = if encendido { carril.x + carril.w - 16 } else { carril.x + 16 };
        // La capa de estado, un círculo de 40 alrededor del asa.
        if let Some(c) = tema::capa(e, if encendido { t.primario } else { t.sobre_superficie }) {
            l.redondeado(Rect::new(cx - 20, cy - 20, 40, 40), 20, c);
        }
        let asa = if e.desactivado { t.superficie } else if encendido { t.sobre_primario } else { t.contorno };
        l.redondeado(Rect::new(cx - lado / 2, cy - lado / 2, lado, lado), lado / 2, asa);
        if e.anillo && !e.desactivado {
            l.borde(Rect::new(carril.x - 4, carril.y - 4, carril.w + 8, carril.h + 8), 20, 3, t.secundario);
        }
    }

    fn pulsable(&self) -> bool {
        true
    }

    fn usa_teclado(&self) -> bool {
        true
    }

    fn escribir(&self, attrs: &BTreeMap<Atr, Valor>, tecla: crate::teclado::Tecla) -> Vec<(Atr, Valor)> {
        match tecla {
            crate::teclado::Tecla::Letra(' ') => self.clic(attrs),
            _ => Vec::new(),
        }
    }

    fn clic(&self, attrs: &BTreeMap<Atr, Valor>) -> Vec<(Atr, Valor)> {
        let v = attrs.get(&atr::VALOR).is_some_and(Valor::bool);
        alloc::vec![(atr::VALOR, Valor::Bool(!v))]
    }
}

/// Botones segmentados de Material 3, de una sola elección: `OPCIONES` (`a|b|c`) en una fila de 40 de alto con
/// contorno y los extremos redondos; la elegida (`VALOR`, su número) en el contenedor secundario con una marca delante.
/// Pulsar elige la que está debajo; con el foco, las flechas pasan a la de al lado.
pub struct Segmentado;

impl Segmentado {
    fn tramo(r: Rect, n: usize, k: usize) -> Rect {
        let n = n.max(1) as i32;
        let x0 = r.x + r.w * k as i32 / n;
        let x1 = r.x + r.w * (k as i32 + 1) / n;
        let alto = tema::medidas().boton.min(r.h);
        Rect::new(x0, r.y + (r.h - alto) / 2, x1 - x0, alto)
    }
}

impl Clase for Segmentado {
    fn nombre(&self) -> &'static str {
        "segmentado"
    }

    fn ajustar(&self, a: Atr, valor: Valor, attrs: &BTreeMap<Atr, Valor>) -> Option<Valor> {
        if a != atr::VALOR {
            return Some(valor);
        }
        let n = opciones_de(attrs).len().max(1) as i64;
        Some(Valor::Int(valor.int().clamp(0, n - 1)))
    }

    fn medida(&self, attrs: &BTreeMap<Atr, Valor>, ctx: &mut Contexto) -> Medida {
        let tam = ctx.tema.letra_etiqueta;
        let o = opciones_de(attrs);
        // Cada tramo, del ancho de la más larga, con la marca (18 y 8) y 12 de relleno a cada lado.
        let ancho = o.iter().map(|x| ctx.medium.medir(x, tam).ancho).max().unwrap_or(0) + 18 + 8 + 24;
        let alto = tema::medidas().segmentado;
        Medida { min: (ancho * o.len().max(1) as i32, alto), max: (SIN_MAX, alto), peso: 100, arriba: 0 }
    }

    fn dibujar(&self, attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut Contexto, e: Estado) {
        let o = opciones_de(attrs);
        let elegida = attrs.get(&atr::VALOR).map_or(0, Valor::int) as usize;
        let n = o.len();
        if n == 0 {
            return;
        }
        let fila = Self::tramo(r, 1, 0);
        let tam = ctx.tema.letra_etiqueta;
        // S50: con piel, una fila de botones pegados, con el elegido puesto.
        if let Some(p) = ctx.tema.piel {
            for (k, texto) in o.iter().enumerate() {
                let tr = Self::tramo(r, n, k);
                // Cada uno tapa la línea del de al lado: entre dos, una sola.
                let tr = if k == 0 { tr } else { Rect::new(tr.x - 1, tr.y, tr.w + 1, tr.h) };
                let (izq, der) = (if k == 0 { p.radio_boton } else { 0 }, if k + 1 == n { p.radio_boton } else { 0 });
                let puesto = k == elegida;
                p.boton_esquinas(l, tr, [izq, der, izq, der], puesto, Estado { desactivado: e.desactivado, ..Estado::default() });
                let tinta = if e.desactivado { tema::apagado(ctx.tema.sobre_superficie) } else if puesto { p.tinta_principal } else { p.tinta_boton };
                let m = ctx.medium.medir(texto, tam);
                ctx.medium.dibujar(l, tr.x + (tr.w - m.ancho) / 2, tr.y + (tr.h - m.alto()) / 2 + m.sube, texto, tam, tinta);
            }
            if e.anillo && !e.desactivado {
                p.foco(l, fila.dentro(-2), p.radio_boton + 2);
            }
            return;
        }
        for (k, texto) in o.iter().enumerate() {
            let t = &ctx.tema;
            let tr = Self::tramo(r, n, k);
            let (izq, der) = (if k == 0 { 20 } else { 0 }, if k + 1 == n { 20 } else { 0 });
            if k == elegida {
                l.redondeado_lados(tr, izq, der, if e.desactivado { tema::apagado(t.sobre_superficie) } else { t.contenedor_secundario() });
            }
            let tinta = if e.desactivado { tema::apagado(t.sobre_superficie) } else if k == elegida { t.sobre_contenedor_secundario() } else { t.sobre_superficie };
            let m = ctx.medium.medir(texto, tam);
            let con_marca = k == elegida;
            let ancho = m.ancho + if con_marca { 26 } else { 0 };
            let x = tr.x + (tr.w - ancho) / 2;
            if con_marca {
                // La marca "check" en 18, como la de la casilla.
                let (cx, cy) = (x, tr.y + 11);
                let p = |a: i32, b: i32| (cx * 8 + a, cy * 8 + b);
                l.trazo(p(30, 74), p(58, 102), 16, tinta);
                l.trazo(p(58, 102), p(115, 45), 16, tinta);
            }
            ctx.medium.dibujar(l, x + if con_marca { 26 } else { 0 }, tr.y + (tr.h - m.alto()) / 2 + m.sube, texto, tam, tinta);
            if k > 0 {
                l.rellenar(Rect::new(tr.x, tr.y, 1, tr.h), ctx.tema.contorno);
            }
        }
        let t = &ctx.tema;
        l.borde(fila, 20, 1, if e.desactivado { tema::apagado(t.sobre_superficie) } else { t.contorno });
        if e.anillo && !e.desactivado {
            l.borde(Rect::new(fila.x - 3, fila.y - 3, fila.w + 6, fila.h + 6), 23, 3, t.secundario);
        }
    }

    fn pulsable(&self) -> bool {
        true
    }

    fn usa_teclado(&self) -> bool {
        true
    }

    fn arrastrar(&self, attrs: &BTreeMap<Atr, Valor>, r: Rect, x: i32, _y: i32) -> Vec<(Atr, Valor)> {
        let n = opciones_de(attrs).len();
        match (0..n).find(|&k| { let t = Self::tramo(r, n, k); x >= t.x && x < t.x + t.w }) {
            Some(k) => alloc::vec![(atr::VALOR, Valor::Int(k as i64))],
            None => Vec::new(),
        }
    }

    fn escribir(&self, attrs: &BTreeMap<Atr, Valor>, tecla: crate::teclado::Tecla) -> Vec<(Atr, Valor)> {
        let v = attrs.get(&atr::VALOR).map_or(0, Valor::int);
        match tecla {
            crate::teclado::Tecla::Izquierda => alloc::vec![(atr::VALOR, Valor::Int(v - 1))],
            crate::teclado::Tecla::Derecha => alloc::vec![(atr::VALOR, Valor::Int(v + 1))],
            crate::teclado::Tecla::Inicio => alloc::vec![(atr::VALOR, Valor::Int(0))],
            crate::teclado::Tecla::Fin => alloc::vec![(atr::VALOR, Valor::Int(i64::MAX / 2))],
            _ => Vec::new(),
        }
    }
}

/// Muestras de color de Material 3 (el acento): `OPCIONES` con los colores en hexadecimal (`6750a4|0061a4`), círculos
/// de 36 en una fila, 12 entre uno y otro; el elegido (`VALOR`; -1, ninguno) con un anillo y la marca dentro. Pulsar
/// elige el de debajo; con el foco, las flechas pasan al de al lado.
pub struct Muestras;

const MUESTRA: i32 = 36;
const MUESTRA_PASO: i32 = 48;

impl Clase for Muestras {
    fn nombre(&self) -> &'static str {
        "muestras"
    }

    fn ajustar(&self, a: Atr, valor: Valor, attrs: &BTreeMap<Atr, Valor>) -> Option<Valor> {
        if a != atr::VALOR {
            return Some(valor);
        }
        // -1: ninguno elegido (el acento sale de otro sitio, como la paleta del fondo).
        let n = opciones_de(attrs).len().max(1) as i64;
        Some(Valor::Int(valor.int().clamp(-1, n - 1)))
    }

    fn medida(&self, attrs: &BTreeMap<Atr, Valor>, _ctx: &mut Contexto) -> Medida {
        let n = opciones_de(attrs).len() as i32;
        Medida { min: (n * MUESTRA_PASO, 56), max: (SIN_MAX, 56), peso: 100, arriba: 0 }
    }

    fn dibujar(&self, attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut Contexto, e: Estado) {
        let elegida = attrs.get(&atr::VALOR).map_or(-1, Valor::int);
        let t = &ctx.tema;
        for (k, hex) in opciones_de(attrs).iter().enumerate() {
            let color = 0xff00_0000 | u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0x808080);
            let (cx, cy) = (r.x + k as i32 * MUESTRA_PASO + MUESTRA_PASO / 2, r.y + r.h / 2);
            if k as i64 == elegida {
                l.borde(Rect::new(cx - 24, cy - 24, 48, 48), 24, 2, if e.anillo { t.secundario } else { t.sobre_superficie });
            }
            l.redondeado(Rect::new(cx - MUESTRA / 2, cy - MUESTRA / 2, MUESTRA, MUESTRA), MUESTRA / 2, if e.desactivado { tema::apagado(color) } else { color });
            // Un filo fino: el negro (Monocromo) no se veía sobre el fondo oscuro, ni el blanco sobre el claro (pruebas de uso).
            l.borde(Rect::new(cx - MUESTRA / 2, cy - MUESTRA / 2, MUESTRA, MUESTRA), MUESTRA / 2, 1, t.variante_contorno);
            if k as i64 == elegida {
                let (x0, y0) = (cx - 9, cy - 9);
                let p = |a: i32, b: i32| (x0 * 8 + a, y0 * 8 + b);
                l.trazo(p(30, 74), p(58, 102), 16, 0xffff_ffff);
                l.trazo(p(58, 102), p(115, 45), 16, 0xffff_ffff);
            }
        }
    }

    fn pulsable(&self) -> bool {
        true
    }

    fn usa_teclado(&self) -> bool {
        true
    }

    fn arrastrar(&self, attrs: &BTreeMap<Atr, Valor>, r: Rect, x: i32, _y: i32) -> Vec<(Atr, Valor)> {
        let n = opciones_de(attrs).len() as i32;
        let k = (x - r.x) / MUESTRA_PASO;
        if x >= r.x && k < n { alloc::vec![(atr::VALOR, Valor::Int(k as i64))] } else { Vec::new() }
    }

    fn escribir(&self, attrs: &BTreeMap<Atr, Valor>, tecla: crate::teclado::Tecla) -> Vec<(Atr, Valor)> {
        let v = attrs.get(&atr::VALOR).map_or(0, Valor::int);
        match tecla {
            crate::teclado::Tecla::Izquierda => alloc::vec![(atr::VALOR, Valor::Int(v - 1))],
            crate::teclado::Tecla::Derecha => alloc::vec![(atr::VALOR, Valor::Int(v + 1))],
            crate::teclado::Tecla::Inicio => alloc::vec![(atr::VALOR, Valor::Int(0))],
            crate::teclado::Tecla::Fin => alloc::vec![(atr::VALOR, Valor::Int(i64::MAX / 2))],
            _ => Vec::new(),
        }
    }
}

/// Un deslizador de Material 3 (el de 2024): carril de 16 de alto y esquinas redondas, el tramo activo en el primario
/// y el otro en el contenedor secundario, separados 6 del agarre, que es una barra de 4 × 44 (de 2 al pulsar o con el
/// foco); al final del tramo inactivo, un punto de 4 (la parada). Desactivado: el activo y el agarre al 38 % y el
/// inactivo al 12 %, del color del texto. Con el foco, las flechas lo mueven de 1 en 1 e Inicio y Fin a los extremos.
pub struct Deslizador;

impl Deslizador {
    fn rango(attrs: &BTreeMap<Atr, Valor>) -> (i64, i64) {
        let min = attrs.get(&atr::MINIMO).map_or(0, Valor::int);
        let max = attrs.get(&atr::MAXIMO).map_or(100, Valor::int).max(min + 1);
        (min, max)
    }

    /// Por dónde va el centro del agarre: desde dónde y cuánto (el agarre, de 4, no se sale de `r`).
    fn carril(r: Rect) -> (i32, i32) {
        (r.x + 2, (r.w - 4).max(1))
    }
}

impl Clase for Deslizador {
    fn nombre(&self) -> &'static str {
        "deslizador"
    }

    fn ajustar(&self, a: Atr, valor: Valor, attrs: &BTreeMap<Atr, Valor>) -> Option<Valor> {
        crate::objetos::Deslizador.ajustar(a, valor, attrs)
    }

    fn medida(&self, _attrs: &BTreeMap<Atr, Valor>, _ctx: &mut Contexto) -> Medida {
        let alto = tema::medidas().deslizador;
        Medida { min: (120, alto), max: (SIN_MAX, alto), peso: 100, arriba: 0 }
    }

    fn dibujar(&self, attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut Contexto, e: Estado) {
        let t = &ctx.tema;
        let (min, max) = Self::rango(attrs);
        let v = attrs.get(&atr::VALOR).map_or(min, Valor::int).clamp(min, max);
        let (x0, ancho) = Self::carril(r);
        let x = x0 + ((v - min) * ancho as i64 / (max - min)) as i32;
        let cy = r.y + r.h / 2;
        // S50: con piel, un carril hundido de 8, lo de delante en el azul y un agarre en relieve.
        if let Some(p) = t.piel {
            let carril = Rect::new(r.x, cy - 4, r.w, 8);
            p.carril(l, carril);
            if !e.desactivado && x > r.x + 2 {
                l.degradado(Rect::new(carril.x + 1, carril.y + 1, (x - carril.x - 1).min(carril.w - 2), 6), [if p.suave { 3 } else { 0 }; 4], p.hecho);
            }
            let alto = tema::medidas().deslizador.min(22);
            let agarre = Rect::new((x - 6).clamp(r.x, r.x + r.w - 12), cy - alto / 2, 12, alto);
            p.boton(l, agarre, false, Estado { pulsado: false, encima: e.encima || e.pulsado, ..e });
            let raya = if e.desactivado { tema::apagado(p.borde_boton) } else { p.borde_boton };
            l.rellenar(Rect::new(agarre.x + 5, agarre.y + 5, 1, alto - 10), raya);
            l.rellenar(Rect::new(agarre.x + 6, agarre.y + 5, 1, alto - 10), p.filo);
            if e.anillo && !e.desactivado {
                p.foco(l, agarre.dentro(-2), p.radio_boton + 2);
            }
            return;
        }
        let (activo, inactivo, agarre) = if e.desactivado {
            let apagado = tema::apagado(t.sobre_superficie);
            (apagado, tema::fondo_apagado(t.sobre_superficie), apagado)
        } else {
            (t.primario, t.contenedor_secundario(), t.primario)
        };
        // Los dos tramos: redondos por fuera (8) y casi rectos (2) junto al agarre.
        // (el carril, de 16 con Material 3; en las medidas compactas, más fino)
        let fin = r.x + r.w;
        let alto = tema::medidas().deslizador;
        let g = (alto * 16 / 44) & !1;
        let (hasta, desde) = (x - 2 - 6, x + 2 + 6);
        if hasta > r.x {
            l.redondeado_lados(Rect::new(r.x, cy - g / 2, hasta - r.x, g), g / 2, 2, activo);
        }
        if desde < fin {
            l.redondeado_lados(Rect::new(desde, cy - g / 2, fin - desde, g), 2, g / 2, inactivo);
            // La parada: un punto de 4, a 6 del final.
            if desde + 4 < fin - 10 {
                l.redondeado(Rect::new(fin - 10, cy - 2, 4, 4), 2, if e.desactivado { activo } else { t.primario });
            }
        }
        // El agarre: de 4, o de 2 al pulsarlo o con el foco.
        let ancho_agarre = if (e.pulsado || e.anillo) && !e.desactivado { 2 } else { 4 };
        let barra = Rect::new(x - ancho_agarre / 2, cy - alto / 2, ancho_agarre, alto);
        l.redondeado(barra, 2, agarre);
        // Con el foco del teclado, el anillo de Material 3 alrededor del agarre: 3 de grosor, 2 por fuera.
        if e.anillo && !e.desactivado {
            l.borde(barra.dentro(-5), 6, 3, t.secundario);
        }
    }

    fn pulsable(&self) -> bool {
        true
    }

    fn usa_teclado(&self) -> bool {
        true
    }

    fn escribir(&self, attrs: &BTreeMap<Atr, Valor>, tecla: crate::teclado::Tecla) -> Vec<(Atr, Valor)> {
        use crate::teclado::Tecla;
        let (min, max) = Self::rango(attrs);
        let v = attrs.get(&atr::VALOR).map_or(min, Valor::int);
        let nuevo = match tecla {
            Tecla::Izquierda | Tecla::Abajo => v - 1,
            Tecla::Derecha | Tecla::Arriba => v + 1,
            Tecla::Inicio => min,
            Tecla::Fin => max,
            _ => return Vec::new(),
        };
        alloc::vec![(atr::VALOR, Valor::Int(nuevo))]
    }

    fn arrastrar(&self, attrs: &BTreeMap<Atr, Valor>, r: Rect, x: i32, _y: i32) -> Vec<(Atr, Valor)> {
        let (min, max) = Self::rango(attrs);
        let (x0, ancho) = Self::carril(r);
        let v = min + ((x - x0).clamp(0, ancho) as i64 * (max - min) + ancho as i64 / 2) / ancho as i64;
        alloc::vec![(atr::VALOR, Valor::Int(v))]
    }
}

/// Una barra de progreso de Material 3 (la de 2024): carril de 4 con los extremos redondos, lo hecho (`VALOR`, de 0 a
/// `MAXIMO`) en el primario y lo que falta en el contenedor secundario, separados 4, y un punto de 4 al final. Con
/// `TEXTO`, una línea encima. No se pulsa.
pub struct Progreso;

impl Clase for Progreso {
    fn nombre(&self) -> &'static str {
        "progreso"
    }

    fn medida(&self, attrs: &BTreeMap<Atr, Valor>, ctx: &mut Contexto) -> Medida {
        let t = attrs.get(&atr::TEXTO).map(Valor::texto).unwrap_or_default();
        let (ancho, arriba) = if t.is_empty() { (0, 0) } else { (ctx.regular.medir(&t, 14).ancho, alto_de_linea(14)) };
        Medida { min: (ancho.max(80), arriba + 12), max: (SIN_MAX, arriba + 12), peso: 100, arriba: 0 }
    }

    fn dibujar(&self, attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut Contexto, e: Estado) {
        let t = &ctx.tema;
        let max = attrs.get(&atr::MAXIMO).map_or(100, Valor::int).max(1);
        let v = attrs.get(&atr::VALOR).map_or(0, Valor::int).clamp(0, max);
        let (hecho, falta, tinta) = if e.desactivado {
            (tema::apagado(t.sobre_superficie), tema::fondo_apagado(t.sobre_superficie), tema::apagado(t.sobre_superficie))
        } else {
            (t.primario, t.contenedor_secundario(), t.sobre_superficie)
        };
        let y = r.y + r.h - 8;
        let x = r.x + (v * r.w as i64 / max) as i32;
        // S50: con piel, un hueco hundido de 12 con lo hecho en relieve dentro.
        if let Some(p) = t.piel {
            let caja = Rect::new(r.x, r.y + r.h - 12, r.w, 12);
            p.hueco(l, caja);
            let largo = (v * (caja.w - 4) as i64 / max) as i32;
            if largo > 0 && !e.desactivado {
                l.degradado(Rect::new(caja.x + 2, caja.y + 2, largo, 8), [if p.suave { 3.min(largo / 2) } else { 0 }; 4], p.hecho);
            }
        } else if x > r.x {
            l.redondeado(Rect::new(r.x, y, (x - r.x).max(4), 4), 2, hecho);
        }
        let desde = if x > r.x { x.max(r.x + 4) + 4 } else { r.x };
        let fin = r.x + r.w;
        if desde < fin && t.piel.is_none() {
            l.redondeado(Rect::new(desde, y, fin - desde, 4), 2, falta);
            if fin - desde > 4 {
                l.redondeado(Rect::new(fin - 4, y, 4, 4), 2, hecho);
            }
        }
        let texto = attrs.get(&atr::TEXTO).map(Valor::texto).unwrap_or_default();
        if !texto.is_empty() {
            let m = ctx.regular.medir(&texto, 14);
            l.recortar(r);
            ctx.regular.dibujar(l, r.x, r.y + (alto_de_linea(14) - m.alto()) / 2 + m.sube, &texto, 14, tinta);
            l.soltar_recorte();
        }
    }
}

/// Un campo de texto de Material 3, con contorno: 56 de alto, esquinas de 4, contorno de 1 (del texto encima; de 2 y
/// del primario con el foco), texto de 16 con 16 de relleno y un cursor de 2. Con `ETIQUETA`, la etiqueta flotante: de
/// 16 y dentro mientras está vacío y sin foco; de 12 y arriba, centrada sobre el borde (que se corta 4 a cada lado),
/// si tiene texto o el foco. Con `AYUDA` o `ERROR`, una línea de 12 debajo (4 de hueco, 16 de relleno); con un error,
/// el contorno, la etiqueta, el cursor y esa línea van en el color de error. Intro pone su `CLIC` a sí y a no (como
/// `MUIA_String_Acknowledge`).
/// Se selecciona arrastrando, con Mayúsculas y las flechas, con doble clic (una palabra), con triple clic o Ctrl+A
/// (todo); escribir, borrar o pegar cambia lo seleccionado, y Ctrl+C y Ctrl+X se lo llevan. Un texto más largo que el
/// campo se desplaza para que se vea el cursor (`DESPLAZADO_X`); sin el foco se ve desde el principio.
pub struct Campo;

/// El contorno de un campo o un desplegable (esquinas de 4) y, si `etiqueta` no está vacía, la etiqueta flotante de
/// Material 3: de 12 (body small), a 16 del borde izquierdo y centrada sobre la línea de arriba, que se corta 4 antes
/// y 4 después de ella.
fn contorno_con_etiqueta(
    l: &mut Lienzo,
    caja: Rect,
    grosor: i32,
    borde: crate::lienzo::Color,
    etiqueta: &str,
    color: crate::lienzo::Color,
    ctx: &mut Contexto,
) {
    if etiqueta.is_empty() {
        l.borde(caja, 4, grosor, borde);
        return;
    }
    let m = ctx.regular.medir(etiqueta, 12);
    let rel = tema::medidas().campo_relleno;
    let (x0, x1) = (caja.x + rel - 4, caja.x + rel + m.ancho + 4);
    for parte in [
        Rect::new(caja.x, caja.y, x0 - caja.x, caja.h),
        Rect::new(x1, caja.y, caja.x + caja.w - x1, caja.h),
        Rect::new(x0, caja.y + grosor, x1 - x0, caja.h - grosor),
    ] {
        l.recortar(parte);
        l.borde(caja, 4, grosor, borde);
        l.soltar_recorte();
    }
    ctx.regular.dibujar(l, caja.x + rel, caja.y - m.alto() / 2 + m.sube, etiqueta, 12, color);
}

/// S50: lo que pide de más un campo o un desplegable con piel si lleva etiqueta: va encima de la caja, no montada en su
/// línea (en un hueco hundido no queda bien).
const ETIQUETA_FUERA: i32 = 16;
fn alto_etiqueta(attrs: &BTreeMap<Atr, Valor>, t: &Tema) -> i32 {
    if t.piel.is_some() && attrs.get(&atr::ETIQUETA).is_some_and(|e| !e.texto().is_empty()) { ETIQUETA_FUERA } else { 0 }
}

/// Pinta esa etiqueta y da lo que queda para la caja.
fn caja_con_piel(l: &mut Lienzo, caja: Rect, etiqueta: &str, color: crate::lienzo::Color, ctx: &mut Contexto) -> Rect {
    if etiqueta.is_empty() {
        return caja;
    }
    let m = ctx.regular.medir(etiqueta, 12);
    ctx.regular.dibujar(l, caja.x + 1, caja.y + ETIQUETA_FUERA - 3 - m.baja, etiqueta, 12, color);
    Rect::new(caja.x, caja.y + ETIQUETA_FUERA, caja.w, caja.h - ETIQUETA_FUERA)
}

/// Lo que mide la línea de ayuda o de error de un campo: 4 de hueco y 16 de línea (body small).
const LINEA_AYUDA: i32 = 20;

impl Campo {
    fn partes(attrs: &BTreeMap<Atr, Valor>) -> (alloc::string::String, usize) {
        let t = texto_de(attrs);
        let n = t.chars().count();
        let c = attrs.get(&atr::CURSOR).map_or(n as i64, Valor::int).clamp(0, n as i64) as usize;
        (t, c)
    }

    fn texto_atr(attrs: &BTreeMap<Atr, Valor>, a: Atr) -> alloc::string::String {
        attrs.get(&a).map(Valor::texto).unwrap_or_default()
    }

    /// Lo seleccionado, de una letra a otra (sin la última), si hay algo.
    fn seleccion(attrs: &BTreeMap<Atr, Valor>) -> Option<(usize, usize)> {
        let (t, c) = Self::partes(attrs);
        let a = attrs.get(&atr::ANCLA).map_or(-1, Valor::int);
        if a < 0 {
            return None;
        }
        let a = (a as usize).min(t.chars().count());
        (a != c).then(|| (a.min(c), a.max(c)))
    }

    /// El texto seleccionado ("" si no hay nada).
    fn seleccionado(attrs: &BTreeMap<Atr, Valor>) -> alloc::string::String {
        Self::seleccion(attrs).map_or_else(Default::default, |(a, b)| texto_de(attrs).chars().skip(a).take(b - a).collect())
    }

    /// Lo ancho de las `n` primeras letras.
    fn ancho_hasta(texto: &str, n: usize, ctx: &mut Contexto) -> i32 {
        let antes: alloc::string::String = texto.chars().take(n).collect();
        let tam = ctx.tema.letra();
        ctx.regular.medir(&antes, tam).ancho
    }

    /// Lo que se desplaza el texto a la izquierda en un sitio de `ancho`, para que se vea el cursor: lo que ya estaba
    /// desplazado, si vale.
    fn desplazado(attrs: &BTreeMap<Atr, Valor>, ancho: i32, foco: bool, ctx: &mut Contexto) -> i32 {
        let (texto, cursor) = Self::partes(attrs);
        // (2: el cursor, detrás de la última letra)
        let total = Self::ancho_hasta(&texto, usize::MAX, ctx) + 2;
        if !foco || total <= ancho {
            return 0;
        }
        let x = Self::ancho_hasta(&texto, cursor, ctx);
        let d = attrs.get(&atr::DESPLAZADO_X).map_or(0, Valor::int).clamp(0, (total - ancho) as i64) as i32;
        d.min(x).max(x + 2 - ancho)
    }

    /// Entre qué letras cae `x`, en píxeles desde el principio del texto.
    fn letra_en(texto: &str, x: i32, ctx: &mut Contexto) -> usize {
        let (mut a, mut b) = (0, texto.chars().count());
        while a < b {
            let m = (a + b) / 2;
            // (la mitad de la letra m, a su izquierda: el cursor va detrás de ella)
            if (Self::ancho_hasta(texto, m, ctx) + Self::ancho_hasta(texto, m + 1, ctx)) / 2 <= x { a = m + 1 } else { b = m }
        }
        a
    }

    /// La palabra (letras y números, o los signos seguidos) donde está la letra `n`.
    fn palabra(texto: &str, n: usize) -> (usize, usize) {
        let l: Vec<char> = texto.chars().collect();
        let Some(k) = l.len().checked_sub(1).map(|u| n.min(u)) else { return (0, 0) };
        let clase = |c: char| if c.is_alphanumeric() || c == '_' { 0 } else if c.is_whitespace() { 1 } else { 2 };
        let igual = |i: &usize| clase(l[*i]) == clase(l[k]);
        let a = (0..=k).rev().take_while(igual).last().unwrap_or(k);
        let b = (k..l.len()).take_while(igual).last().unwrap_or(k);
        (a, b + 1)
    }

    /// Adónde lleva Ctrl con una flecha: al principio de la palabra (`atras`) o detrás de ella, saltando los signos.
    fn salto(l: &[char], c: usize, atras: bool) -> usize {
        let es = |c: char| c.is_alphanumeric() || c == '_';
        let mut c = c;
        if atras {
            while c > 0 && !es(l[c - 1]) {
                c -= 1;
            }
            while c > 0 && es(l[c - 1]) {
                c -= 1;
            }
        } else {
            while c < l.len() && !es(l[c]) {
                c += 1;
            }
            while c < l.len() && es(l[c]) {
                c += 1;
            }
        }
        c
    }

    /// Una tecla con sus modificadores (`teclado::MAYUS` amplía lo seleccionado, `teclado::CTRL` va por palabras).
    fn editar(attrs: &BTreeMap<Atr, Valor>, tecla: crate::teclado::Tecla, mods: u32) -> Vec<(Atr, Valor)> {
        use crate::teclado::{CTRL, MAYUS, Tecla};
        let (texto, c) = Self::partes(attrs);
        let sel = Self::seleccion(attrs);
        let mut letras: Vec<char> = texto.chars().collect();
        let n = letras.len();
        let (mayus, ctrl) = (mods & MAYUS != 0, mods & CTRL != 0);
        // Lo que se quita (un trozo), lo que se pone en su lugar, o adónde va el cursor.
        let (quitar, poner, destino) = match tecla {
            Tecla::Letra(l) => (sel.unwrap_or((c, c)), Some(l), None),
            Tecla::Retroceso if sel.is_some() || c > 0 => {
                (sel.unwrap_or_else(|| (if ctrl { Self::salto(&letras, c, true) } else { c - 1 }, c)), None, None)
            }
            Tecla::Suprimir if sel.is_some() || c < n => {
                (sel.unwrap_or_else(|| (c, if ctrl { Self::salto(&letras, c, false) } else { c + 1 })), None, None)
            }
            // (con algo seleccionado, una flecha sola va a su punta)
            Tecla::Izquierda => ((c, c), None, Some(match sel {
                Some((a, _)) if !mayus && !ctrl => a,
                _ if ctrl => Self::salto(&letras, c, true),
                _ => c.saturating_sub(1),
            })),
            Tecla::Derecha => ((c, c), None, Some(match sel {
                Some((_, b)) if !mayus && !ctrl => b,
                _ if ctrl => Self::salto(&letras, c, false),
                _ => (c + 1).min(n),
            })),
            Tecla::Inicio => ((c, c), None, Some(0)),
            Tecla::Fin => ((c, c), None, Some(n)),
            Tecla::Intro => return alloc::vec![(atr::CLIC, Valor::Bool(true)), (atr::CLIC, Valor::Bool(false))],
            _ => return alloc::vec![(atr::CURSOR, Valor::Int(c as i64))],
        };
        if let Some(d) = destino {
            let ancla = if mayus { sel.map_or(c, |(a, b)| if c == a { b } else { a }) as i64 } else { -1 };
            return alloc::vec![(atr::ANCLA, Valor::Int(ancla)), (atr::CURSOR, Valor::Int(d as i64))];
        }
        let (a, b) = quitar;
        letras.splice(a..b, poner);
        let cursor = a + poner.is_some() as usize;
        alloc::vec![
            (atr::ANCLA, Valor::Int(-1)),
            (atr::TEXTO, Valor::Texto(letras.into_iter().collect())),
            (atr::CURSOR, Valor::Int(cursor as i64)),
        ]
    }

    /// Si reserva la línea de ayuda.
    fn con_linea(attrs: &BTreeMap<Atr, Valor>) -> bool {
        attrs.contains_key(&atr::AYUDA) || attrs.contains_key(&atr::ERROR)
    }
}

impl Clase for Campo {
    fn nombre(&self) -> &'static str {
        "campo"
    }

    fn medida(&self, attrs: &BTreeMap<Atr, Valor>, ctx: &mut Contexto) -> Medida {
        let arriba = alto_etiqueta(attrs, &ctx.tema);
        let alto = tema::medidas().campo + arriba + if Self::con_linea(attrs) { LINEA_AYUDA } else { 0 };
        Medida { min: (200, alto), max: (SIN_MAX, alto), peso: 100, arriba }
    }

    fn dibujar(&self, attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut Contexto, e: Estado) {
        let t = &ctx.tema;
        let (alto, rel) = (tema::medidas().campo + alto_etiqueta(attrs, t), tema::medidas().campo_relleno);
        let caja = Rect::new(r.x, r.y, r.w, r.h.min(alto));
        let error = Self::texto_atr(attrs, atr::ERROR);
        let con_error = !error.is_empty() && !e.desactivado;
        let (borde, grosor) = if e.desactivado {
            (tema::fondo_apagado(t.sobre_superficie), 1)
        } else if e.foco {
            (if con_error { t.error } else { t.primario }, 2)
        } else if con_error {
            (t.error, 1)
        } else if e.encima {
            (t.sobre_superficie, 1)
        } else {
            (t.contorno, 1)
        };
        let tinta = if e.desactivado { tema::apagado(t.sobre_superficie) } else { t.sobre_superficie };
        let (texto, cursor) = Self::partes(attrs);
        let etiqueta = Self::texto_atr(attrs, atr::ETIQUETA);
        let flotante = !etiqueta.is_empty() && (e.foco || !texto.is_empty());
        let color_etiqueta = if e.desactivado {
            tema::apagado(t.sobre_superficie)
        } else if con_error {
            t.error
        } else if e.foco {
            t.primario
        } else if e.encima {
            t.sobre_superficie
        } else {
            t.sobre_variante_superficie
        };
        // S50: con piel, un hueco hundido; la etiqueta, siempre encima.
        let (caja, flotante) = if let Some(p) = t.piel {
            let caja = caja_con_piel(l, caja, &etiqueta, color_etiqueta, ctx);
            let borde = if e.desactivado { p.raya } else if con_error { ctx.tema.error } else if e.foco { p.seleccion } else { p.borde_hueco };
            p.hueco_de(l, caja, if e.desactivado { ctx.tema.superficie } else { p.hueco }, borde);
            if e.foco || con_error {
                l.borde(caja.dentro(1), 0, 1, tema::con_opacidad(borde, 130));
            }
            (caja, true)
        } else {
            contorno_con_etiqueta(l, caja, grosor, borde, if flotante { &etiqueta } else { "" }, color_etiqueta, ctx);
            (caja, flotante)
        };
        let t = &ctx.tema;
        let tam = t.letra();
        let m = ctx.regular.medir(&texto, tam);
        let base = caja.y + (caja.h - m.alto()) / 2 + m.sube;
        l.recortar(caja.dentro(grosor));
        if !etiqueta.is_empty() && !flotante {
            // Vacío y sin foco: la etiqueta dentro, donde irá el texto (body large, 16).
            let me = ctx.regular.medir(&etiqueta, tam);
            ctx.regular.dibujar(l, caja.x + rel, caja.y + (caja.h - me.alto()) / 2 + me.sube, &etiqueta, tam, color_etiqueta);
        }
        l.soltar_recorte();
        // El texto, desplazado si no cabe y con lo seleccionado en el color del contenedor primario.
        let x0 = caja.x + rel - Self::desplazado(attrs, caja.w - 2 * rel, e.foco, ctx);
        let t = ctx.tema;
        let visible = Rect::new(caja.x + rel - 2, caja.y + grosor, caja.w - 2 * rel + 4, caja.h - 2 * grosor);
        l.recortar(visible);
        ctx.regular.dibujar(l, x0, base, &texto, tam, tinta);
        if e.foco {
            if let Some((a, b)) = Self::seleccion(attrs) {
                let (xa, xb) = (x0 + Self::ancho_hasta(&texto, a, ctx), x0 + Self::ancho_hasta(&texto, b, ctx));
                let zona = Rect::new(xa, base - m.sube, xb - xa, m.alto());
                let (fondo, letra) = t.piel.map_or((t.contenedor_primario, t.sobre_contenedor_primario), |p| (p.seleccion, p.sobre_seleccion));
                l.rellenar(zona, fondo);
                l.recortar(zona.cruce(visible));
                ctx.regular.dibujar(l, x0, base, &texto, tam, letra);
                l.soltar_recorte();
            }
            let x = x0 + Self::ancho_hasta(&texto, cursor, ctx);
            l.rellenar(Rect::new(x, base - m.sube, 2, m.alto()), if con_error { t.error } else { t.primario });
        }
        l.soltar_recorte();
        // Debajo, el error o la ayuda (body small, 12).
        let linea = if con_error { error } else { Self::texto_atr(attrs, atr::AYUDA) };
        if r.h > alto && !linea.is_empty() {
            let color = if e.desactivado {
                tema::apagado(t.sobre_superficie)
            } else if con_error {
                t.error
            } else {
                t.sobre_variante_superficie
            };
            let m = ctx.regular.medir(&linea, 12);
            l.recortar(Rect::new(caja.x + rel, r.y + alto, caja.w - 2 * rel, LINEA_AYUDA));
            ctx.regular.dibujar(l, caja.x + rel, r.y + alto + 4 + m.sube, &linea, 12, color);
            l.soltar_recorte();
        }
    }

    fn pulsable(&self) -> bool {
        true
    }

    fn usa_teclado(&self) -> bool {
        true
    }

    fn escribir(&self, attrs: &BTreeMap<Atr, Valor>, tecla: crate::teclado::Tecla) -> Vec<(Atr, Valor)> {
        Self::editar(attrs, tecla, 0)
    }
}

/// Un ciclo (`Cycle` de MUI): enseña una de sus `OPCIONES` (la de `VALOR`, desde 0). Con Material 3 es un menú
/// desplegable con contorno (el campo de texto con contorno, que no se escribe, y la flecha a la derecha): 56 de alto,
/// esquinas de 4, texto de 16 con 16 de relleno, la flecha en el color suave en su hueco de 24 a 12 del borde, y del
/// ancho de su opción más larga. Contorno de 1 (del texto, encima), de 2 y del primario con el foco o abierto.
/// Un clic, Intro, el espacio o Alt+abajo lo abren (`ABIERTO`): la `Interfaz` pinta su menú encima de todo y lo
/// maneja (ver `Interfaz::dibujar_menu`); abierto, la flecha mira arriba. Cerrado y con el foco, abajo y a la derecha
/// pasan a la siguiente opción, y arriba y a la izquierda a la anterior, sin abrirlo (de la última a la primera).
pub struct Ciclo;

impl Ciclo {
    fn opciones(attrs: &BTreeMap<Atr, Valor>) -> Vec<alloc::string::String> {
        attrs
            .get(&atr::OPCIONES)
            .map(Valor::texto)
            .unwrap_or_default()
            .split('|')
            .map(alloc::string::String::from)
            .collect()
    }
}

impl Clase for Ciclo {
    fn nombre(&self) -> &'static str {
        "ciclo"
    }

    fn ajustar(&self, a: Atr, valor: Valor, attrs: &BTreeMap<Atr, Valor>) -> Option<Valor> {
        if a != atr::VALOR {
            return Some(valor);
        }
        let n = Self::opciones(attrs).len().max(1) as i64;
        Some(Valor::Int(valor.int().rem_euclid(n)))
    }

    fn medida(&self, attrs: &BTreeMap<Atr, Valor>, ctx: &mut Contexto) -> Medida {
        let tam = ctx.tema.letra();
        let ancho = Self::opciones(attrs).iter().map(|o| ctx.regular.medir(o, tam).ancho).max().unwrap_or(0);
        // El relleno delante (16 con Material 3), 16 hasta la flecha, su hueco de 24 y lo que queda hasta el borde (12).
        let md = tema::medidas();
        // S55: y no menos que su etiqueta (la que va sobre el borde), con su relleno a cada lado: si no, en una fila que
        // baja de línea, se montaba en la de al lado.
        let etiqueta = attrs.get(&atr::ETIQUETA).map(Valor::texto).unwrap_or_default();
        let por_etiqueta = if etiqueta.is_empty() { 0 } else { ctx.regular.medir(&etiqueta, 12).ancho + 2 * md.campo_relleno };
        let arriba = alto_etiqueta(attrs, &ctx.tema);
        Medida { min: ((ancho + md.campo_relleno + 16 + 24 + md.campo_relleno - 4).max(por_etiqueta), md.campo + arriba), max: (SIN_MAX, md.campo + arriba), peso: 100, arriba }
    }

    fn dibujar(&self, attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut Contexto, e: Estado) {
        let t = &ctx.tema;
        let abierto = attrs.get(&atr::ABIERTO).is_some_and(Valor::bool) && !e.desactivado;
        let (borde, grosor) = if e.desactivado {
            (tema::fondo_apagado(t.sobre_superficie), 1)
        } else if e.foco || abierto {
            (t.primario, 2)
        } else if e.encima || e.pulsado {
            (t.sobre_superficie, 1)
        } else {
            (t.contorno, 1)
        };
        // La etiqueta (si tiene), siempre arriba: siempre hay una opción.
        let etiqueta = attrs.get(&atr::ETIQUETA).map(Valor::texto).unwrap_or_default();
        let color_etiqueta = if e.desactivado {
            tema::apagado(t.sobre_superficie)
        } else if e.foco || abierto {
            t.primario
        } else if e.encima {
            t.sobre_superficie
        } else {
            t.sobre_variante_superficie
        };
        // S50: con piel, un botón en relieve con su etiqueta encima.
        let r = if let Some(p) = t.piel {
            let caja = caja_con_piel(l, r, &etiqueta, color_etiqueta, ctx);
            p.boton(l, caja, false, Estado { pulsado: e.pulsado || abierto, ..e });
            if e.anillo && !e.desactivado {
                p.foco(l, caja.dentro(-2), p.radio_boton + 2);
            }
            caja
        } else {
            contorno_con_etiqueta(l, r, grosor, borde, &etiqueta, color_etiqueta, ctx);
            r
        };
        let t = &ctx.tema;
        let (tinta, flecha) = if e.desactivado {
            (tema::apagado(t.sobre_superficie), tema::apagado(t.sobre_superficie))
        } else {
            (t.sobre_superficie, t.sobre_variante_superficie)
        };
        let opciones = Self::opciones(attrs);
        let v = attrs.get(&atr::VALOR).map_or(0, Valor::int) as usize;
        let texto = opciones.get(v).cloned().unwrap_or_default();
        let tam = t.letra();
        let m = ctx.regular.medir(&texto, tam);
        let base = r.y + (r.h - m.alto()) / 2 + m.sube;
        l.recortar(r.dentro(grosor).cruce(l.recorte()));
        let rel = tema::medidas().campo_relleno;
        ctx.regular.dibujar(l, r.x + rel, base, &texto, tam, tinta);
        l.soltar_recorte();
        // La flecha: el símbolo "arrow_drop_down" en su hueco de 24 (abierto, "arrow_drop_up").
        let s = if abierto { crate::iconos::simbolo::ARROW_DROP_UP } else { crate::iconos::simbolo::ARROW_DROP_DOWN };
        ctx.simbolos.pintar(l, r.x + r.w - (rel - 4) - 24, r.y + (r.h - 24) / 2, 24, s, flecha);
    }

    fn pulsable(&self) -> bool {
        true
    }

    fn usa_teclado(&self) -> bool {
        true
    }

    fn escribir(&self, attrs: &BTreeMap<Atr, Valor>, tecla: crate::teclado::Tecla) -> Vec<(Atr, Valor)> {
        use crate::teclado::Tecla;
        let v = attrs.get(&atr::VALOR).map_or(0, Valor::int);
        match tecla {
            Tecla::Intro | Tecla::Letra(' ') | Tecla::AltAbajo => alloc::vec![(atr::ABIERTO, Valor::Bool(true))],
            Tecla::Abajo | Tecla::Derecha => alloc::vec![(atr::VALOR, Valor::Int(v + 1))],
            Tecla::Arriba | Tecla::Izquierda => alloc::vec![(atr::VALOR, Valor::Int(v - 1))],
            _ => Vec::new(),
        }
    }

    /// Un clic abre el menú (o lo cierra, si un programa lo dejó abierto sin que la interfaz lo enseñe).
    fn clic(&self, attrs: &BTreeMap<Atr, Valor>) -> Vec<(Atr, Valor)> {
        let abierto = attrs.get(&atr::ABIERTO).is_some_and(Valor::bool);
        alloc::vec![(atr::ABIERTO, Valor::Bool(!abierto))]
    }
}

/// Una lista (`List` de MUI): sus `OPCIONES` (separadas por '|') en filas de 56 (Material 3, una línea), `FILAS` de
/// alto (5 si no se dice). `VALOR` es la elegida (-1, ninguna): se elige con un clic, o con las flechas si tiene el
/// foco (la elección sigue al foco), y la lista se desplaza (`PRIMERA`) para que se vea.
/// La fila actual (la del foco del teclado) es la elegida o, sin elegida, la primera que se ve. Con el foco del
/// teclado se ve: la capa de foco (10 % del texto) y el anillo del secundario por dentro de la fila (3 de grosor). La
/// elegida va en el contenedor secundario; así una fila puede ser actual sin estar elegida. El espacio elige la actual.
/// Con `ESTILO` 1, la de navegación (el cajón de navegación de Material 3, para elegir la sección de una ventana): sin
/// contenedor, el texto de etiqueta (14, medium) en el color suave, y la elegida en una píldora (esquinas de 28) del
/// contenedor secundario, con su texto.
pub struct Lista;

/// El alto de una fila (56 con Material 3).
fn fila_lista() -> i32 {
    tema::medidas().fila
}

/// El alto de una fila de esta lista: en una de ajustes, lo bastante para el interruptor (32) con aire arriba y abajo
/// (pruebas de uso, 2026-12-11: con las medidas compactas, 30, los interruptores de filas seguidas se tocaban).
fn fila_de(attrs: &BTreeMap<Atr, Valor>) -> i32 {
    let f = fila_lista();
    if attrs.get(&atr::ESTILO).map_or(0, Valor::int) == ESTILO_AJUSTES { f.max(FILA_AJUSTES) } else { f }
}
const FILA_AJUSTES: i32 = 44;

impl Lista {
    fn filas(attrs: &BTreeMap<Atr, Valor>) -> i64 {
        attrs.get(&atr::FILAS).map_or(5, Valor::int).max(1)
    }

    /// S55: las filas que se ven en el sitio que tiene (las pone `Interfaz` al colocar; al menos `FILAS`).
    fn visibles(attrs: &BTreeMap<Atr, Valor>) -> i64 {
        attrs.get(&atr::VISIBLES).map_or(0, Valor::int).max(Self::filas(attrs))
    }

    /// S55: si no tiene filas (sin opciones, o una sola vacía).
    fn vacia(attrs: &BTreeMap<Atr, Valor>) -> bool {
        let o = Ciclo::opciones(attrs);
        o.is_empty() || (o.len() == 1 && o[0].is_empty())
    }

    /// S55: si se le ve la barra (más filas que las que se ven): el carril, a la derecha.
    fn carril(attrs: &BTreeMap<Atr, Valor>, r: Rect) -> Option<Rect> {
        let n = Ciclo::opciones(attrs).len() as i64;
        (n > Self::visibles(attrs) && attrs.get(&atr::ESTILO).map_or(0, Valor::int) != 1).then(|| Rect::new(r.x + r.w - 10, r.y + 4, 6, r.h - 8))
    }

    /// La fila actual: la elegida, o la primera que se ve si no hay.
    fn actual(attrs: &BTreeMap<Atr, Valor>) -> i64 {
        let n = Ciclo::opciones(attrs).len() as i64;
        let v = attrs.get(&atr::VALOR).map_or(-1, Valor::int);
        if (0..n).contains(&v) { v } else { attrs.get(&atr::PRIMERA).map_or(0, Valor::int).clamp(0, (n - 1).max(0)) }
    }

    /// De ajustes: desde `v` hacia `paso` (1 o -1), la primera fila que no es cabecera (si no hay, la de antes).
    fn sin_cabecera(attrs: &BTreeMap<Atr, Valor>, v: i64, paso: i64) -> i64 {
        if attrs.get(&atr::ESTILO).map_or(0, Valor::int) != ESTILO_AJUSTES {
            return v;
        }
        let opciones = Ciclo::opciones(attrs);
        let mut k = v;
        while (0..opciones.len() as i64).contains(&k) {
            if !es_cabecera(&opciones[k as usize]) {
                return k;
            }
            k += paso;
        }
        v - paso
    }

    /// Elegir la opción `v` (dentro de rango) y desplazar para que se vea.
    fn elegir(attrs: &BTreeMap<Atr, Valor>, v: i64) -> Vec<(Atr, Valor)> {
        let n = Ciclo::opciones(attrs).len() as i64;
        if n == 0 {
            return Vec::new();
        }
        let v = v.clamp(0, n - 1);
        let filas = Self::visibles(attrs);
        let primera = attrs.get(&atr::PRIMERA).map_or(0, Valor::int);
        let primera = if v < primera { v } else if v >= primera + filas { v - filas + 1 } else { primera };
        alloc::vec![(atr::PRIMERA, Valor::Int(primera)), (atr::VALOR, Valor::Int(v))]
    }
}

/// El ancho de cada columna de una lista con tabuladores (trasfondo).
const COLUMNA: i32 = 76;

/// S55: lo más ancho que pide una lista elástica (`atr::ELASTICO`).
const ANCHO_ELASTICO: i32 = 240;
/// S55: lo mismo en una de ajustes (la etiqueta, cortada, y su control).
const ANCHO_ELASTICO_AJUSTES: i32 = 360;

/// Estilo 2, "de ajustes" (Ajustes, 2026-12-01): cada fila "Etiqueta: valor" es un ajuste; con sí o no, un interruptor a
/// la derecha; con otro valor, el valor y una flecha. Un clic en esa zona (`ZONA_AJUSTE` por la derecha) lo cambia, como
/// Intro o el doble clic.
const ESTILO_AJUSTES: i64 = 2;
const ZONA_AJUSTE: i32 = 96;

/// De ajustes: una fila que empieza así es la cabecera de una sección (como las tarjetas de los ajustes de DMS): se
/// pinta en el color primario, no se elige ni se cambia.
pub const CABECERA_AJUSTES: &str = "§ ";

fn es_cabecera(o: &str) -> bool {
    o.starts_with(CABECERA_AJUSTES)
}

/// Una fila de ajustes: (etiqueta, valor) si lleva ": ".
fn partir_ajuste(o: &str) -> Option<(&str, &str)> {
    o.rsplit_once(": ").filter(|(a, b)| !a.is_empty() && !b.is_empty())
}

/// Si un valor es un sí o un no (en los idiomas de DashOS).
fn si_no_de(v: &str) -> Option<bool> {
    match v.trim().to_lowercase().as_str() {
        "sí" | "si" | "yes" | "on" | "activado" => Some(true),
        "no" | "off" | "desactivado" => Some(false),
        _ => None,
    }
}

impl Clase for Lista {
    fn nombre(&self) -> &'static str {
        "lista"
    }

    fn medida(&self, attrs: &BTreeMap<Atr, Valor>, ctx: &mut Contexto) -> Medida {
        let navegacion = attrs.get(&atr::ESTILO).map_or(0, Valor::int) == 1;
        let (tam, f) = if navegacion { (ctx.tema.letra_etiqueta, &mut ctx.medium) } else { (ctx.tema.letra(), &mut ctx.regular) };
        // Con columnas (tabuladores), lo primero y una columna fija por cada parte más.
        let ancho = Ciclo::opciones(attrs)
            .iter()
            .map(|o| {
                let mut partes = o.split('\t');
                let primera = partes.next().unwrap_or("");
                f.medir(primera, tam).ancho + partes.count() as i32 * COLUMNA
            })
            .max()
            .unwrap_or(0);
        let alto = Self::filas(attrs) as i32 * fila_de(attrs);
        let con_iconos = attrs.get(&atr::ICONOS).is_some_and(|v| !v.texto().is_empty());
        let ajustes = attrs.get(&atr::ESTILO).map_or(0, Valor::int) == ESTILO_AJUSTES;
        let crece = ajustes || attrs.get(&atr::CRECE).is_some_and(Valor::bool);
        // Con iconos: 8, el de 20, 6, el texto y 6 (8 más que sin ellos). De ajustes, el sitio de su control.
        // La de ajustes (y la que crece) crece hacia abajo con lo que sobre (se ven más filas).
        let mut w = ancho + 32 + if con_iconos { 8 } else { 0 } + if ajustes { ZONA_AJUSTE / 2 } else { 0 };
        // S55: elástica: no pide todo su texto (lo que no quepa se corta con "…").
        if attrs.get(&atr::ELASTICO).is_some_and(Valor::bool) {
            w = w.min(if ajustes { ANCHO_ELASTICO_AJUSTES } else { ANCHO_ELASTICO });
        }
        Medida { min: (w, alto), max: (SIN_MAX, if crece { SIN_MAX } else { alto }), peso: 100, arriba: 0 }
    }

    fn dibujar(&self, attrs: &BTreeMap<Atr, Valor>, l: &mut Lienzo, r: Rect, ctx: &mut Contexto, e: Estado) {
        let t = &ctx.tema;
        let opciones = Ciclo::opciones(attrs);
        let elegida = attrs.get(&atr::VALOR).map_or(-1, Valor::int);
        let actual = if e.anillo && !e.desactivado { Self::actual(attrs) } else { -1 };
        let primera = attrs.get(&atr::PRIMERA).map_or(0, Valor::int).max(0) as usize;
        let navegacion = attrs.get(&atr::ESTILO).map_or(0, Valor::int) == 1;
        let ajustes = attrs.get(&atr::ESTILO).map_or(0, Valor::int) == ESTILO_AJUSTES;
        let (tam, f) = if navegacion { (t.letra_etiqueta, &mut ctx.medium) } else { (t.letra(), &mut ctx.regular) };
        let iconos = attrs.get(&atr::ICONOS).map(Valor::texto).unwrap_or_default();
        let iconos: Vec<&str> = if iconos.is_empty() { Vec::new() } else { iconos.split('|').collect() };
        // Material 3: la lista sobre un contenedor de esquinas de 12, sin marco; la fila elegida, en el contenedor
        // secundario, redondeada y separada 4 del borde. La de navegación, sin contenedor y con píldoras enteras.
        let (dentro, radio) = if navegacion { (0, fila_de(attrs) / 2) } else { (4, 12) };
        // S50: con piel, toda lista (también la de navegación) es un hueco hundido con lo elegido de lado a lado.
        let piel = t.piel;
        if let Some(p) = piel {
            p.hueco(l, r);
        } else if !navegacion {
            l.redondeado(r, 12, t.contenedor_bajo());
        }
        // S55: vacía, lo que diga `VACIA`, en el centro y en el color suave.
        if Self::vacia(attrs) {
            let dice = attrs.get(&atr::VACIA).map(Valor::texto).unwrap_or_default();
            if !dice.is_empty() {
                let tam = t.letra_etiqueta;
                let dice = cortar_con_puntos(&mut ctx.regular, &dice, tam, r.w - 32);
                let m = ctx.regular.medir(&dice, tam);
                let tinta = if e.desactivado { tema::apagado(t.sobre_variante_superficie) } else { t.sobre_variante_superficie };
                ctx.regular.dibujar(l, r.x + (r.w - m.ancho) / 2, r.y + (r.h - m.alto()) / 2 + m.sube, &dice, tam, tinta);
            }
            return;
        }
        l.recortar(r);
        let visibles = (Self::filas(attrs) as usize).max((r.h / fila_de(attrs)) as usize);
        // S55: con la barra a la vista, el texto no llega a ella.
        let carril = Self::carril(attrs, r);
        let r_texto = if carril.is_some() { Rect::new(r.x, r.y, r.w - if piel.is_some() { 14 } else { 8 }, r.h) } else { r };
        let lisa = !navegacion && !ajustes && piel.is_none();
        let hasta = l.recorte();
        // Lo que ocupa la marca de una fila con piel: toda ella, sin pisar el borde del hueco ni la barra.
        let marca_fila = |fila: Rect| fila.cruce(if carril.is_some() { Rect::new(r.x + 2, r.y + 2, r.w - 4 - 14, r.h - 4) } else { r.dentro(2) });
        for (k, o) in opciones.iter().enumerate().skip(primera).take(visibles) {
            let fila = Rect::new(r_texto.x, r.y + (k - primera) as i32 * fila_de(attrs), r_texto.w, fila_de(attrs));
            // S55: lo que no se ve (fuera del recorte: una lista larga en un grupo que se desplaza) no se pinta.
            if fila.cruce(hasta).vacio() {
                continue;
            }
            // S55: la lista de Material 3 con separadores: una raya entre filas (la variante del contorno), con 16 de
            // aire a los lados; no junto a la elegida, que va en su píldora.
            if lisa && k > primera && k as i64 != elegida && k as i64 - 1 != elegida {
                l.rellenar(Rect::new(fila.x + 16, fila.y, fila.w - 32, 1), t.variante_contorno);
            }
            if ajustes && es_cabecera(o) {
                let titulo = cortar_con_puntos(f, &o[CABECERA_AJUSTES.len()..], t.letra_etiqueta, fila.w - 32);
                let titulo = titulo.as_str();
                // La de la lista (la regular en ajustes), del tamaño de una etiqueta, pegada a la fila de debajo.
                let m = f.medir(titulo, t.letra_etiqueta);
                let base = fila.y + fila_de(attrs) - 10 - m.alto() + m.sube;
                let tinta = if e.desactivado { tema::apagado(t.primario) } else { t.primario };
                f.dibujar(l, fila.x + 16, base, titulo, t.letra_etiqueta, tinta);
                continue;
            }
            if let Some(p) = piel {
                if k as i64 != elegida {
                    p.alterna(l, marca_fila(fila), k);
                }
                if k as i64 == elegida {
                    p.elegido(l, marca_fila(fila), e.desactivado);
                } else if !e.desactivado && attrs.get(&atr::ENCIMA).map_or(-1, Valor::int) == (k - primera) as i64 {
                    p.encima(l, marca_fila(fila));
                }
                if k as i64 == actual {
                    l.borde(marca_fila(fila), 0, 2, if k as i64 == elegida { p.borde_principal } else { p.seleccion });
                }
            } else if k as i64 == elegida {
                let fondo = if e.desactivado { tema::fondo_apagado(t.sobre_superficie) } else { t.contenedor_secundario() };
                l.redondeado(fila.dentro(dentro), radio, fondo);
            }
            let tinta = if e.desactivado {
                tema::apagado(t.sobre_superficie)
            } else if k as i64 == elegida {
                t.sobre_contenedor_secundario()
            } else if navegacion && piel.is_none() {
                t.sobre_variante_superficie
            } else {
                t.sobre_superficie
            };
            // Con el ratón encima: la capa de estado (8 % del color de su texto, Material 3).
            if piel.is_none() && !e.desactivado && attrs.get(&atr::ENCIMA).map_or(-1, Valor::int) == (k - primera) as i64 {
                l.redondeado(fila.dentro(dentro), radio, tema::con_opacidad(tinta, 20));
            }
            // La actual, con el foco del teclado: la capa de foco del color de su texto y el anillo por dentro.
            if piel.is_none() && k as i64 == actual {
                l.redondeado(fila.dentro(dentro), radio, tema::con_opacidad(tinta, 26));
                l.borde(fila.dentro(dentro), radio, 3, t.secundario);
            }
            // Columnas (trasfondo): con tabuladores, lo primero a la izquierda y lo demás en columnas de `COLUMNA` a la
            // derecha, alineado a la derecha (números de una tabla). La primera fila con columnas va en el color suave.
            let mut partes = o.split('\t');
            let primera_parte = partes.next().unwrap_or("");
            let resto: Vec<&str> = partes.collect();
            let m = f.medir(primera_parte, tam);
            let base = fila.y + (fila_de(attrs) - m.alto()) / 2 + m.sube;
            // Con icono: el de 20 a 8 del borde y el texto 6 después. Material 3 pide 24 y 12 en el cajón de navegación,
            // pero así cabe en la ventana de Ajustes de siempre (560 de ancho; con 600 se salía de una pantalla de 800).
            let mut x_texto = fila.x + 16;
            if let Some(d) = iconos.get(k).filter(|d| !d.is_empty()) {
                ctx.simbolos.pintar_trazado(l, fila.x + 8, fila.y + (fila_de(attrs) - 20) / 2, 20, d, tinta);
                x_texto = fila.x + 8 + 20 + 6;
            }
            if ajustes && let Some((etiqueta, valor)) = partir_ajuste(primera_parte) {
                // La etiqueta a la izquierda; a la derecha, el interruptor (sí o no) o el valor con su flecha. S55: la
                // etiqueta, cortada con "…" si no cabe antes del control; el valor, si tampoco, también.
                let der = fila.x + fila.w - 16;
                let control = match si_no_de(valor) {
                    Some(_) => 52,
                    None => (18 + f.medir(valor, tam).ancho).min((der - x_texto) / 2),
                };
                let etiqueta = cortar_con_puntos(f, etiqueta, tam, der - control - 12 - x_texto);
                f.dibujar(l, x_texto, base, &etiqueta, tam, tinta);
                let cy = fila.y + fila_de(attrs) / 2;
                match si_no_de(valor) {
                    Some(on) if piel.is_some() => {
                        let caja = Rect::new(der - 18, cy - 9, 18, 18);
                        piel.unwrap().si_o_no(l, caja, on, Estado { desactivado: e.desactivado, ..Estado::default() });
                    }
                    Some(on) => {
                        let carril = Rect::new(der - 52, cy - 16, 52, 32);
                        if on {
                            l.redondeado(carril, 16, if e.desactivado { tema::apagado(t.sobre_superficie) } else { t.primario });
                            l.redondeado(Rect::new(carril.x + carril.w - 28, cy - 12, 24, 24), 12, t.sobre_primario);
                        } else {
                            l.redondeado(carril, 16, t.contenedor_alto());
                            l.borde(carril, 16, 2, t.contorno);
                            l.redondeado(Rect::new(carril.x + 8, cy - 8, 16, 16), 8, t.contorno);
                        }
                    }
                    None => {
                        let suave = if e.desactivado || (piel.is_some() && k as i64 == elegida) { tinta } else { t.sobre_variante_superficie };
                        let valor = cortar_con_puntos(f, valor, tam, control - 18);
                        let w = f.medir(&valor, tam).ancho;
                        f.dibujar(l, der - 18 - w, base, &valor, tam, suave);
                        // La flecha (chevron_right) en 8 × 12.
                        let p = |x: i32, y: i32| (x * 8, y * 8);
                        l.trazo(p(der - 9, cy - 6), p(der - 3, cy), 16, suave);
                        l.trazo(p(der - 3, cy), p(der - 9, cy + 6), 16, suave);
                    }
                }
                continue;
            }
            // S55: lo que no quepa (antes de las columnas), cortado con "…".
            // (con icono, como se mide: 6 hasta el borde; sin él, 16)
            let derecha = if x_texto == fila.x + 16 { 16 } else { 6 };
            let cabe = fila.x + fila.w - derecha - resto.len() as i32 * COLUMNA - x_texto - if resto.is_empty() { 0 } else { 8 };
            let corto = cortar_con_puntos(f, primera_parte, tam, cabe.max(0));
            f.dibujar(l, x_texto, base, &corto, tam, tinta);
            for (j, c) in resto.iter().enumerate() {
                let derecha = fila.x + fila.w - 16 - (resto.len() - 1 - j) as i32 * COLUMNA;
                let w = f.medir(c, tam).ancho;
                f.dibujar(l, derecha - w, base, c, tam, tinta);
            }
        }
        // S55: la barra (cuando hay más filas de las que se ven): el agarre, redondo, del color del texto al 38 %.
        if let Some(c) = carril {
            let n = opciones.len() as i32;
            let (desde, largo) = crate::cajas::agarre(c.h, visibles as i32 * fila_de(attrs), n * fila_de(attrs), primera as i32 * fila_de(attrs));
            if let Some(p) = piel {
                let franja = Rect::new(r.x + r.w - 15, r.y + 1, 14, r.h - 2);
                let (desde, largo) = crate::cajas::agarre(franja.h, visibles as i32 * fila_de(attrs), n * fila_de(attrs), primera as i32 * fila_de(attrs));
                p.barra_de_lado(l, franja, desde, largo, e.encima || e.pulsado);
            } else {
                l.redondeado(Rect::new(c.x, c.y + desde, c.w, largo), c.w / 2, tema::con_opacidad(t.sobre_superficie, 97));
            }
        }
        l.soltar_recorte();
    }

    fn pulsable(&self) -> bool {
        true
    }

    fn usa_teclado(&self) -> bool {
        true
    }

    fn zona_foco(&self, attrs: &BTreeMap<Atr, Valor>, r: Rect) -> Rect {
        let primera = attrs.get(&atr::PRIMERA).map_or(0, Valor::int);
        let k = (Self::actual(attrs) - primera).clamp(0, Self::visibles(attrs) - 1) as i32;
        Rect::new(r.x, r.y + k * fila_de(attrs), r.w, fila_de(attrs)).cruce(r)
    }

    /// La rueda desplaza la lista (`PRIMERA`) sin cambiar la elegida, sin pasar del principio ni del final.
    fn rueda(&self, attrs: &BTreeMap<Atr, Valor>, pasos: i32) -> Vec<(Atr, Valor)> {
        let n = Ciclo::opciones(attrs).len() as i64;
        let primera = attrs.get(&atr::PRIMERA).map_or(0, Valor::int);
        let nueva = (primera + pasos as i64).clamp(0, (n - Self::visibles(attrs)).max(0));
        if nueva == primera { Vec::new() } else { alloc::vec![(atr::PRIMERA, Valor::Int(nueva))] }
    }

    fn arrastrar(&self, attrs: &BTreeMap<Atr, Valor>, r: Rect, x: i32, y: i32) -> Vec<(Atr, Valor)> {
        // S55: en la barra, desplaza (el centro del agarre va al ratón) sin elegir.
        if let Some(c) = Self::carril(attrs, r).filter(|_| x >= r.x + r.w - 16) {
            let n = Ciclo::opciones(attrs).len() as i32;
            let vis = Self::visibles(attrs) as i32;
            let d = crate::cajas::desde_agarre(c.h, vis * fila_de(attrs), n * fila_de(attrs), y - c.y);
            let p = ((d + fila_de(attrs) / 2) / fila_de(attrs)).clamp(0, (n - vis).max(0));
            return alloc::vec![(atr::PRIMERA, Valor::Int(p as i64))];
        }
        if Self::vacia(attrs) {
            return Vec::new();
        }
        let primera = attrs.get(&atr::PRIMERA).map_or(0, Valor::int);
        let k = primera + ((y - r.y).max(0) / fila_de(attrs)) as i64;
        let opciones = Ciclo::opciones(attrs);
        if k >= opciones.len() as i64 {
            return Vec::new();
        }
        let ajustes = attrs.get(&atr::ESTILO).map_or(0, Valor::int) == ESTILO_AJUSTES;
        if ajustes && opciones.get(k as usize).is_some_and(|o| es_cabecera(o)) {
            return Vec::new();
        }
        let mut v = Self::elegir(attrs, k);
        // De ajustes: si se pulsa en su control (por la derecha), lo apunta (en `CURSOR`) para el clic.
        if attrs.get(&atr::ESTILO).map_or(0, Valor::int) == ESTILO_AJUSTES {
            let en_control = x >= r.x + r.w - ZONA_AJUSTE && opciones.get(k as usize).is_some_and(|o| partir_ajuste(o).is_some());
            v.push((atr::CURSOR, Valor::Int(en_control as i64)));
        }
        v
    }

    /// De ajustes: un clic en el control de una fila la cambia (como Intro o el doble clic).
    fn clic(&self, attrs: &BTreeMap<Atr, Valor>) -> Vec<(Atr, Valor)> {
        if attrs.get(&atr::ESTILO).map_or(0, Valor::int) == ESTILO_AJUSTES && attrs.get(&atr::CURSOR).map_or(0, Valor::int) == 1 {
            alloc::vec![(atr::CURSOR, Valor::Int(0)), (atr::DOBLE, Valor::Bool(true)), (atr::DOBLE, Valor::Bool(false))]
        } else {
            Vec::new()
        }
    }

    fn escribir(&self, attrs: &BTreeMap<Atr, Valor>, tecla: crate::teclado::Tecla) -> Vec<(Atr, Valor)> {
        use crate::teclado::Tecla;
        let v = attrs.get(&atr::VALOR).map_or(-1, Valor::int);
        let n = Ciclo::opciones(attrs).len() as i64;
        let elegida = (0..n).contains(&v);
        match tecla {
            // Sin elegida, las flechas y el espacio eligen la actual; con ella, la de abajo o la de arriba.
            // De ajustes, las cabeceras se saltan.
            Tecla::Abajo if elegida => Self::elegir(attrs, Self::sin_cabecera(attrs, v + 1, 1)),
            Tecla::Arriba if elegida => Self::elegir(attrs, Self::sin_cabecera(attrs, (v - 1).max(0), -1)),
            Tecla::Abajo | Tecla::Arriba | Tecla::Letra(' ') => Self::elegir(attrs, Self::actual(attrs)),
            Tecla::Inicio => Self::elegir(attrs, 0),
            Tecla::Fin => Self::elegir(attrs, i64::MAX / 2),
            // Intro: como en MUI, también es el doble clic.
            Tecla::Intro => alloc::vec![
                (atr::CLIC, Valor::Bool(true)),
                (atr::CLIC, Valor::Bool(false)),
                (atr::DOBLE, Valor::Bool(true)),
                (atr::DOBLE, Valor::Bool(false)),
            ],
            _ => Vec::new(),
        }
    }
}

/// Cómo se colocan los objetos: en filas y columnas, como los grupos de MUI. `Espacio(n)`: un hueco fijo de `n` (más
/// los 8 de siempre entre hijos), para los espacios de Material 3 que no son de 8 (16 bajo el título de un diálogo, 24
/// antes de sus botones).
pub enum Hijo {
    Obj(Obj),
    Fila(Vec<Hijo>),
    Columna(Vec<Hijo>),
    Espacio(i32),
    /// S55: lo de dentro se desplaza (con barras si no cabe); el objeto es un `cajas::Desplazable`.
    Desplazar(Obj, alloc::boxed::Box<Hijo>),
    /// S55: lo de dentro, en un marco con título; el objeto es un `cajas::Recuadro`.
    Recuadro(Obj, alloc::boxed::Box<Hijo>),
    /// S55: una fila que baja a la línea siguiente lo que no cabe; con `al_final`, pegada a la derecha (una barra de
    /// botones). Como en una fila, su primer hijo puede ser una `Marca`.
    Flujo { al_final: bool, hijos: Vec<Hijo> },
    /// Lo de dentro, con al menos el ancho que pide el objeto (aunque esté oculto): una columna que no cambia de ancho
    /// al enseñar u ocultar ese objeto (la ficha de Hangar con su desplegable "Where"; pruebas de uso, vuelta 18).
    Minimo(Obj, alloc::boxed::Box<Hijo>),
}

/// S55: lo que no cambia de un grupo que se desplaza entre colocar y colocar: cuánto se desplazó.
type Desplazados = BTreeMap<Obj, (i32, i32)>;

/// El menú de un desplegable, abierto: de qué objeto, la opción actual (la del teclado, o la que tiene el ratón
/// encima), la primera que se ve (si no caben todas), sobre cuál está el ratón y si se pulsó dentro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Menu {
    obj: Obj,
    actual: usize,
    primera: usize,
    encima: Option<usize>,
    pulsado: bool,
}

/// El menú de Material 3 (el de 2024, "menus"): contenedor bajo de superficie con esquinas de 16 y elevación 2, 2 de
/// relleno, opciones de 44 de alto con 16 de relleno a los lados y texto de etiqueta (14, medium). La elegida, en el
/// contenedor terciario con esquinas de 12; las demás, esquinas de 4, y la primera y la última de 12 por fuera.
/// El alto de una opción del menú de un desplegable (44 con Material 3).
fn menu_opcion() -> i32 {
    tema::medidas().menu_opcion
}
const MENU_RELLENO: i32 = 2;
/// Lo que separa el menú de su desplegable, y del borde de la ventana.
const MENU_HUECO: i32 = 4;
const MENU_MARGEN: i32 = 8;

/// Una interfaz: los objetos, cómo se colocan, el tema, y lo que hace el ratón.
pub struct Interfaz {
    pub arbol: Arbol,
    pub raiz: Hijo,
    pub ctx: Contexto,
    /// Dónde quedó cada objeto en la última colocación.
    pub sitios: BTreeMap<Obj, Rect>,
    encima: Option<Obj>,
    pulsado: Option<Obj>,
    pub foco: Option<Obj>,
    /// El foco vino del teclado (Tab, o una tecla que hizo algo): se dibuja su anillo. Un clic lo quita.
    pub foco_teclado: bool,
    teclado: crate::teclado::Teclado,
    /// La hora (ms) del evento del ratón que se está atendiendo, si se sabe (`raton_hora`).
    hora: Option<u32>,
    /// El último clic: objeto, su valor y cuándo; para el doble clic.
    ultimo_clic: Option<(Obj, Option<Valor>, u32)>,
    /// El radio de las esquinas de la ventana (Material 3): fuera, transparente; el búfer tiene que ser ARGB. 0, en
    /// ángulo recto (maximizada, o XRGB).
    pub esquinas: i32,
    /// El margen alrededor de todo: 16 de serie; 24 en un diálogo (Material 3).
    pub margen: i32,
    /// Todo lo que ocupa la interfaz (lo último que se pasó a `colocar`): un menú no sale de ahí.
    area: Rect,
    /// El menú abierto, si hay (el kit no tiene subsuperficies: va dentro de la ventana, encima de todo).
    menu: Option<Menu>,
    /// Un clic fuera cerró el menú: hasta soltar el botón, el ratón no hace nada más (ni pulsa lo que haya debajo).
    tragar: bool,
    /// S10: los menús de la ventana (`crate::menus`): una fila arriba, o fuera (en la barra) si `fuera`. Se ponen con
    /// `poner_menus`; lo elegido sale por `elegido_menu`.
    pub menus: Option<crate::menus::Menus>,
    elegidos: alloc::collections::VecDeque<u32>,
    /// F10 con los menús en la barra: el programa tiene que pedir al compositor que los abra allí.
    pub abrir_fuera: bool,
    /// Cómo quedó el último dibujo: con esto, `dibujar_cambios` repinta solo lo que cambió.
    dibujado: Option<Dibujado>,
    /// S55: lo que se ve de cada objeto que está dentro de un grupo que se desplaza (los demás, todo).
    pub recortes: BTreeMap<Obj, Rect>,
    /// S55: el grupo que se desplaza en el que está cada objeto (el más de dentro).
    dentro_de: BTreeMap<Obj, Obj>,
    /// S55: lo ancho que tuvo cada `Hijo::Flujo` la última vez, en orden.
    pistas_flujo: Vec<i32>,
    /// S55: lo desplazado con que se colocó cada grupo que se desplaza.
    desplazados: Desplazados,
    /// Pruebas de uso (2026-12-12): Ctrl+V en un campo de texto: el programa tiene que pedir el portapapeles y dárselo
    /// con `pegar` (lo toma con `quiere_pegar`).
    pide_pegar: bool,
    /// Ctrl+C o Ctrl+X en un campo de texto: lo que hay que poner en el portapapeles (lo toma con `quiere_copiar`).
    para_copiar: Option<alloc::string::String>,
    /// El último toque en un campo de texto (cuál, dónde y a qué hora) y cuántos van seguidos: dos eligen la palabra y
    /// tres, todo.
    toque_campo: Option<(Obj, i32, u32)>,
    toques_campo: u32,
}

/// Lo más que se pega de una vez en un campo de texto.
pub const MAX_PEGAR_CAMPO: usize = 1024;

/// Lo que hace falta saber del último dibujo para repintar solo lo que cambia: si algo de esto es distinto, se repinta
/// todo.
#[derive(Clone, PartialEq)]
struct Dibujado {
    tamano: (i32, i32),
    area: Rect,
    sitios: Vec<(Obj, Rect)>,
    tema: Tema,
    esquinas: i32,
    /// Encima, pulsado, foco y si el foco vino del teclado: lo que cambia la capa de un control.
    estado: (Option<Obj>, Option<Obj>, Option<Obj>, bool),
    /// Un desplegable o los menús de la fila abiertos: van encima de todo, se repinta entero.
    menus_abiertos: bool,
}

/// Lo que puede pintar un objeto fuera de su sitio (sombras, el anillo del foco): lo mismo que se le deja al dibujar.
const HALO: i32 = 20;
/// Con más de este tanto por ciento de la ventana por repintar, se repinta entera (un solo rectángulo).
const PARTE_MAX: i64 = 95;
/// Lo más de rectángulos que se dicen al compositor; con más, se juntan en uno.
const MAX_RECTS: usize = 8;

/// El rectángulo que cubre a los dos.
fn cubrir(a: Rect, b: Rect) -> Rect {
    if a.vacio() {
        return b;
    }
    if b.vacio() {
        return a;
    }
    let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
    let (x1, y1) = ((a.x + a.w).max(b.x + b.w), (a.y + a.h).max(b.y + b.h));
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// Junta los rectángulos que se tocan (y todos en uno si quedan más de `MAX_RECTS`).
fn juntar(mut rects: Vec<Rect>) -> Vec<Rect> {
    rects.retain(|r| !r.vacio());
    let mut hecho = false;
    while !hecho {
        hecho = true;
        'fuera: for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                if !rects[i].dentro(-1).cruce(rects[j]).vacio() {
                    let r = cubrir(rects[i], rects[j]);
                    rects[i] = r;
                    rects.swap_remove(j);
                    hecho = false;
                    break 'fuera;
                }
            }
        }
    }
    if rects.len() > MAX_RECTS {
        let todo = rects.iter().fold(Rect::default(), |a, &b| cubrir(a, b));
        return alloc::vec![todo];
    }
    rects
}

/// Lo más que separa los dos clics de un doble clic, en ms (lo de MUI y Workbench por defecto).
pub const DOBLE_MS: u32 = 500;

/// El fondo de la fila de menús de una ventana que ocupa `area`: su raya de abajo o, con piel (S50), la barra entera.
fn fondo_menus(l: &mut Lienzo, area: Rect, t: &Tema) {
    let fila = Rect::new(area.x, area.y, area.w, crate::menus::FILA);
    match t.piel {
        Some(p) => p.menus_de_ventana(l, fila),
        None => l.rellenar(Rect::new(fila.x, fila.y + fila.h - 1, fila.w, 1), t.variante_contorno),
    }
}

impl Interfaz {
    pub fn new(arbol: Arbol, raiz: Hijo, tema: Tema) -> Self {
        Self::con_contexto(arbol, raiz, Contexto::new(tema))
    }

    /// Como `new`, con un contexto ya hecho: el de una ventana que se cerró. Leer Roboto pide memoria (las dos
    /// fuentes, unos megas) y tiempo; quien abre y cierra muchas ventanas (el Workbench) las reusa.
    pub fn con_contexto(arbol: Arbol, raiz: Hijo, ctx: Contexto) -> Self {
        Self {
            arbol,
            raiz,
            ctx,
            sitios: BTreeMap::new(),
            encima: None,
            pulsado: None,
            foco: None,
            foco_teclado: false,
            teclado: crate::teclado::Teclado::new(),
            hora: None,
            ultimo_clic: None,
            esquinas: 0,
            margen: tema::medidas().margen,
            area: Rect::default(),
            menu: None,
            tragar: false,
            menus: None,
            elegidos: alloc::collections::VecDeque::new(),
            abrir_fuera: false,
            dibujado: None,
            recortes: BTreeMap::new(),
            dentro_de: BTreeMap::new(),
            pistas_flujo: Vec::new(),
            desplazados: BTreeMap::new(),
            pide_pegar: false,
            para_copiar: None,
            toque_campo: None,
            toques_campo: 0,
        }
    }

    /// Si se pulsó Ctrl+V en un campo de texto: el programa pide el portapapeles y lo da con `pegar`. Solo una vez.
    pub fn quiere_pegar(&mut self) -> bool {
        core::mem::take(&mut self.pide_pegar)
    }

    /// Lo que se copió (Ctrl+C) o cortó (Ctrl+X) de un campo de texto, para el portapapeles. Solo una vez.
    pub fn quiere_copiar(&mut self) -> Option<alloc::string::String> {
        self.para_copiar.take()
    }

    /// Pega `texto` en el campo de texto con el foco, donde está su cursor, como si se escribiera: los saltos de línea y
    /// los tabuladores, un espacio; las demás letras de control, fuera; como mucho `MAX_PEGAR_CAMPO` letras. Devuelve si
    /// hay que dibujar.
    pub fn pegar(&mut self, texto: &str) -> bool {
        let Some(o) = self.foco else { return false };
        if self.arbol.objeto(o).is_none_or(|ob| ob.clase.nombre() != "campo" || desactivado(&ob.attrs)) {
            return false;
        }
        let mut algo = false;
        for c in texto.chars().map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c }).filter(|c| !c.is_control()).take(MAX_PEGAR_CAMPO) {
            let obj = self.arbol.objeto(o).unwrap();
            let cambios = obj.clase.escribir(&obj.attrs, crate::teclado::Tecla::Letra(c));
            self.aplicar(o, cambios);
            algo = true;
        }
        self.ver_cursor(o);
        algo
    }

    fn es_campo(&self, o: Obj) -> bool {
        self.arbol.objeto(o).is_some_and(|ob| ob.clase.nombre() == "campo")
    }

    /// Desplaza el texto de un campo hasta que se vea su cursor.
    fn ver_cursor(&mut self, o: Obj) {
        let (Some(r), Some(obj)) = (self.sitios.get(&o), self.arbol.objeto(o)) else { return };
        let d = Campo::desplazado(&obj.attrs, r.w - 2 * tema::medidas().campo_relleno, true, &mut self.ctx) as i64;
        if obj.attrs.get(&atr::DESPLAZADO_X).map_or(0, Valor::int) != d {
            self.arbol.poner(o, atr::DESPLAZADO_X, Valor::Int(d));
        }
    }

    /// El ratón pulsado en un campo de texto (`primera`; `tenia`: ya con el foco) o arrastrado en él: pone el cursor y
    /// selecciona.
    fn tocar_campo(&mut self, o: Obj, x: i32, primera: bool, tenia: bool) {
        let rel = tema::medidas().campo_relleno;
        let r = self.sitios[&o];
        let obj = self.arbol.objeto(o).unwrap();
        let (texto, cursor) = Campo::partes(&obj.attrs);
        // (sin el foco se veía desde el principio)
        let d = if primera && !tenia { 0 } else { Campo::desplazado(&obj.attrs, r.w - 2 * rel, true, &mut self.ctx) };
        let pos = Campo::letra_en(&texto, x - r.x - rel + d, &mut self.ctx);
        let antes = Campo::seleccion(&obj.attrs);
        let (ancla, nuevo) = if !primera {
            if self.toques_campo > 1 {
                return;
            }
            (obj.attrs.get(&atr::ANCLA).map_or(-1, Valor::int), pos)
        } else {
            let seguido = matches!((self.toque_campo, self.hora), (Some((u, ux, t)), Some(ms)) if u == o && (ux - x).abs() <= 4 && ms.wrapping_sub(t) <= DOBLE_MS);
            self.toques_campo = if seguido { self.toques_campo + 1 } else { 1 };
            self.toque_campo = self.hora.map(|ms| (o, x, ms));
            if self.toques_campo == 2 {
                let (a, b) = Campo::palabra(&texto, Campo::letra_en(&texto, x - r.x - rel + d - 4, &mut self.ctx));
                (a as i64, b)
            } else if self.toques_campo > 2 {
                (0, texto.chars().count())
            } else if self.teclado.modificadores() & crate::teclado::MAYUS != 0 {
                (antes.map_or(cursor, |(a, b)| if cursor == a { b } else { a }) as i64, pos)
            } else {
                (pos as i64, pos)
            }
        };
        self.arbol.poner(o, atr::DESPLAZADO_X, Valor::Int(d as i64));
        self.arbol.poner(o, atr::ANCLA, Valor::Int(ancla));
        self.arbol.poner(o, atr::CURSOR, Valor::Int(nuevo as i64));
        self.ver_cursor(o);
    }

    /// Si una tecla es Ctrl con la A, la C, la X o la V en un campo de texto: suya, antes que el atajo de un menú.
    fn es_de_campo(&self, codigo: u32, pulsada: bool) -> bool {
        let m = self.teclado.modificadores();
        pulsada
            && self.menu.is_none()
            && !self.menus.as_ref().is_some_and(|mn| mn.abierto())
            && m & crate::teclado::CTRL != 0
            && m & (crate::teclado::ALT | crate::teclado::ALTGR | crate::teclado::MAYUS) == 0
            && self.foco.is_some_and(|o| self.es_campo(o) && !desactivado(&self.arbol.objeto(o).unwrap().attrs))
            && matches!(self.teclado.clone().tecla(codigo, true), Some(crate::teclado::Tecla::Letra('a' | 'c' | 'x' | 'v' | 'A' | 'C' | 'X' | 'V')))
    }

    /// Ctrl con una letra en un campo de texto: copiar o cortar lo seleccionado (sin nada, todo), pegar o seleccionarlo
    /// todo; las demás, nada (antes se escribían: Ctrl+V ponía una "v"). Devuelve `None` si no es para un campo.
    fn atajo_de_campo(&mut self, letra: char) -> Option<bool> {
        let o = self.foco?;
        let obj = self.arbol.objeto(o)?;
        if obj.clase.nombre() != "campo" || desactivado(&obj.attrs) {
            return None;
        }
        let sel = Campo::seleccionado(&obj.attrs);
        let hay = !sel.is_empty();
        let texto = if hay { sel } else { texto_de(&obj.attrs) };
        match letra.to_ascii_lowercase() {
            'v' => self.pide_pegar = true,
            'a' => {
                let n = texto_de(&obj.attrs).chars().count() as i64;
                self.aplicar(o, alloc::vec![(atr::ANCLA, Valor::Int(0)), (atr::CURSOR, Valor::Int(n))]);
                self.ver_cursor(o);
                return Some(true);
            }
            'c' if !texto.is_empty() => self.para_copiar = Some(texto),
            'x' if !texto.is_empty() => {
                self.para_copiar = Some(texto);
                if hay {
                    let cambios = Campo::editar(&obj.attrs, crate::teclado::Tecla::Suprimir, 0);
                    self.aplicar(o, cambios);
                    self.ver_cursor(o);
                    return Some(true);
                }
                self.aplicar(o, alloc::vec![(atr::TEXTO, Valor::Texto(alloc::string::String::new())), (atr::CURSOR, Valor::Int(0))]);
                return Some(true);
            }
            _ => {}
        }
        Some(false)
    }

    /// S10: lo que ocupa la fila de menús arriba (0 sin menús o con los menús fuera).
    fn alto_menus(&self) -> i32 {
        if self.menus.as_ref().is_some_and(|m| !m.fuera && !m.datos.vacio()) { crate::menus::FILA } else { 0 }
    }

    /// S10: pone (o cambia) los menús de la ventana; lo abierto sigue si sigue existiendo. Coloca otra vez en el área
    /// de antes: la fila puede salir o irse.
    pub fn poner_menus(&mut self, datos: crate::menus::Datos) {
        match self.menus.as_mut() {
            Some(m) => m.poner(datos),
            None => self.menus = Some(crate::menus::Menus::new(datos)),
        }
        if !self.area.vacio() {
            self.colocar(self.area);
        }
    }

    /// S10: los menús, dentro de la ventana (la fila) o fuera (en la barra). Lo abierto se cierra.
    pub fn menus_fuera(&mut self, fuera: bool) {
        if let Some(m) = self.menus.as_mut() {
            m.fuera = fuera;
            m.cerrar();
        }
        if !self.area.vacio() {
            self.colocar(self.area);
        }
    }

    /// S10: lo siguiente que se eligió en los menús (en la fila, con un atajo o, por `elegir_menu_fuera`, en la
    /// barra), si hay.
    pub fn elegido_menu(&mut self) -> Option<u32> {
        self.elegidos.pop_front()
    }

    /// S10: lo eligió la barra (el compositor lo dice): como si se eligiera aquí. Devuelve si se pudo.
    pub fn elegir_menu_fuera(&mut self, numero: u32) -> bool {
        let ok = self.menus.as_mut().is_some_and(|m| m.elegir_fuera(numero));
        if ok {
            self.elegidos.push_back(numero);
        }
        ok
    }

    /// Lo que devuelven los menús, en lo que entiende quien llama: `Some(dibujar)` si era suyo.
    fn de_menus(&mut self, r: crate::menus::Resultado) -> Option<bool> {
        use crate::menus::Resultado as R;
        match r {
            R::Nada => None,
            R::Hecho => Some(false),
            R::Repintar => Some(true),
            R::Elegido(n) => {
                self.elegidos.push_back(n);
                Some(true)
            }
            R::AbrirFuera => {
                self.abrir_fuera = true;
                Some(false)
            }
        }
    }

    /// El nodo de `h` y los objetos de sus hojas, en orden (un `Espacio` es una hoja sin objeto).
    fn nodo(&mut self, h: &Hijo, flujo: &mut usize) -> (Nodo, Vec<Option<Obj>>) {
        match h {
            Hijo::Obj(o) => {
                let obj = self.arbol.objeto(*o).unwrap();
                let mut m = obj.clase.medida(&obj.attrs, &mut self.ctx);
                if let Some(p) = obj.attrs.get(&atr::PESO) {
                    m.peso = p.int().max(0) as u32;
                }
                (Nodo::Hoja(m), alloc::vec![Some(*o)])
            }
            Hijo::Espacio(n) => (Nodo::Hoja(Medida::fija(*n, *n)), alloc::vec![None]),
            Hijo::Fila(hs) | Hijo::Columna(hs) => {
                let mut hijos = Vec::new();
                let mut objs = Vec::new();
                for h in hs {
                    // (lo oculto, y las marcas de los grupos, no ocupan sitio)
                    if self.oculto(h) {
                        continue;
                    }
                    let (n, o) = self.nodo(h, flujo);
                    hijos.push(n);
                    objs.extend(o);
                }
                let horizontal = matches!(h, Hijo::Fila(_));
                // Entre controles, el hueco de las medidas (8 con Material 3); el margen de dentro de un grupo, 0.
                (Nodo::Grupo { horizontal, espacio: tema::medidas().hueco, margen: 0, hijos }, objs)
            }
            Hijo::Flujo { al_final, hijos: hs } => {
                let k = *flujo;
                *flujo += 1;
                let mut hijos = Vec::new();
                let mut objs = Vec::new();
                for h in hs {
                    if self.oculto(h) {
                        continue;
                    }
                    let (n, o) = self.nodo(h, flujo);
                    hijos.push(n);
                    objs.extend(o);
                }
                let ancho = self.pistas_flujo.get(k).copied().unwrap_or(0);
                (Nodo::Flujo { espacio: tema::medidas().hueco, al_final: *al_final, ancho, hijos }, objs)
            }
            Hijo::Desplazar(o, hijo) => {
                let leer = |a| self.arbol.leer(*o, a).map_or(0, Valor::int) as i32;
                let ejes = self.arbol.leer(*o, atr::EJES).map_or(1, Valor::int).clamp(1, 3) as u8;
                let desplazado = (leer(atr::DESPLAZADO_X), leer(atr::DESPLAZADO));
                let minimo = self.arbol.leer(*o, atr::MINIMO).map_or(grupos::MIN_VISTA, |v| v.int().max(0) as i32);
                let (n, objs) = self.nodo(hijo, flujo);
                let mut todos = alloc::vec![Some(*o)];
                todos.extend(objs);
                (Nodo::Desplazar { ejes, desplazado, minimo, hijo: alloc::boxed::Box::new(n) }, todos)
            }
            Hijo::Recuadro(o, hijo) => {
                let obj = self.arbol.objeto(*o).unwrap();
                let m = obj.clase.medida(&obj.attrs, &mut self.ctx);
                let (n, objs) = self.nodo(hijo, flujo);
                let mut todos = alloc::vec![Some(*o)];
                todos.extend(objs);
                (Nodo::Marco { relleno: crate::cajas::Recuadro::relleno(), arriba: m.min.1, ancho: m.min.0, hijo: alloc::boxed::Box::new(n) }, todos)
            }
            Hijo::Minimo(o, hijo) => {
                let ancho = self.arbol.objeto(*o).map_or(0, |obj| obj.clase.medida(&obj.attrs, &mut self.ctx).min.0);
                let (n, objs) = self.nodo(hijo, flujo);
                // Un marco sin borde: su hoja (la primera) no es de nadie.
                let mut todos = alloc::vec![None];
                todos.extend(objs);
                (Nodo::Marco { relleno: 0, arriba: 0, ancho, hijo: alloc::boxed::Box::new(n) }, todos)
            }
        }
    }

    /// S55: apunta en qué grupo que se desplaza está cada objeto (el más de dentro).
    fn marcar_dentro(&self, h: &Hijo, padre: Option<Obj>, out: &mut BTreeMap<Obj, Obj>) {
        match h {
            Hijo::Obj(o) => {
                if let Some(p) = padre {
                    out.insert(*o, p);
                }
            }
            Hijo::Fila(hs) | Hijo::Columna(hs) | Hijo::Flujo { hijos: hs, .. } => {
                for x in hs.iter().filter(|x| !self.oculto(x)) {
                    self.marcar_dentro(x, padre, out);
                }
            }
            Hijo::Desplazar(o, hijo) => {
                if let Some(p) = padre {
                    out.insert(*o, p);
                }
                self.marcar_dentro(hijo, Some(*o), out);
            }
            Hijo::Recuadro(o, hijo) => {
                if let Some(p) = padre {
                    out.insert(*o, p);
                }
                self.marcar_dentro(hijo, padre, out);
            }
            Hijo::Minimo(_, hijo) => self.marcar_dentro(hijo, padre, out),
            Hijo::Espacio(_) => {}
        }
    }

    /// Si un hijo de un grupo no se coloca: un objeto oculto o una marca, o un grupo cuya marca está oculta.
    fn oculto(&self, h: &Hijo) -> bool {
        let de = |o: &Obj| self.arbol.objeto(*o).map(|x| (x.clase.nombre() == "marca", x.attrs.get(&atr::OCULTO).is_some_and(Valor::bool)));
        match h {
            Hijo::Obj(o) => de(o).is_some_and(|(marca, oculto)| marca || oculto),
            Hijo::Fila(hs) | Hijo::Columna(hs) | Hijo::Flujo { hijos: hs, .. } => matches!(hs.first(), Some(Hijo::Obj(o)) if de(o) == Some((true, true))),
            Hijo::Desplazar(o, _) | Hijo::Recuadro(o, _) => de(o).is_some_and(|(_, oculto)| oculto),
            Hijo::Espacio(_) | Hijo::Minimo(..) => false,
        }
    }

    /// Lo mínimo que mide, con el `margen` alrededor.
    pub fn medida(&mut self) -> Medida {
        let raiz = core::mem::replace(&mut self.raiz, Hijo::Fila(Vec::new()));
        let (n, _) = self.nodo(&raiz, &mut 0);
        self.raiz = raiz;
        let m = grupos::medir(&n);
        let dos = 2 * self.margen;
        let mas = |v: i32| v.saturating_add(dos).min(SIN_MAX);
        // S10: la fila de menús, arriba, a todo lo ancho (con 8 a cada lado).
        let fila = self.alto_menus();
        let ancho_fila = if fila > 0 { self.menus.as_ref().map_or(0, |mn| mn.ancho_fila(&mut self.ctx.medium)) + 16 } else { 0 };
        Medida { min: ((m.min.0 + dos).max(ancho_fila), m.min.1 + dos + fila), max: (mas(m.max.0), mas(m.max.1).saturating_add(fila).min(SIN_MAX)), peso: m.peso, arriba: 0 }
    }

    /// Coloca los objetos en `r` (con el `margen` alrededor).
    pub fn colocar(&mut self, r: Rect) {
        // S10: la fila de menús arriba; lo demás, debajo.
        let fila = self.alto_menus();
        if let Some(mn) = self.menus.as_mut() {
            mn.colocar(Rect::new(r.x + 8, r.y, r.w - 16, crate::menus::FILA), r, &mut self.ctx.regular, &mut self.ctx.medium);
        }
        let dentro = Rect::new(r.x, r.y + fila, r.w, r.h - fila).dentro(self.margen);
        // S55: lo que mide distinto según su ancho (un texto que se parte, una fila que baja de línea) se mide con el
        // ancho de la vez anterior; si el que le toca es otro, se vuelve a colocar (dos vueltas suelen bastar).
        for _ in 0..4 {
            let raiz = core::mem::replace(&mut self.raiz, Hijo::Fila(Vec::new()));
            let (n, objs) = self.nodo(&raiz, &mut 0);
            self.raiz = raiz;
            let c = grupos::colocar_todo(&n, dentro);
            self.sitios.clear();
            self.recortes.clear();
            self.desplazados.clear();
            let mut otra = false;
            for (o, h) in objs.into_iter().zip(&c.hojas) {
                let Some(o) = o else { continue };
                self.sitios.insert(o, h.rect);
                if let Some(rc) = h.recorte {
                    self.recortes.insert(o, rc);
                }
                let leer = |i: &Self, a: Atr| i.arbol.leer(o, a).map_or(0, Valor::int);
                if let Some(v) = h.vista {
                    use crate::cajas::{CONTENIDO_ALTO, CONTENIDO_ANCHO, VISTA_ALTO, VISTA_ANCHO};
                    for (a, x) in [(CONTENIDO_ANCHO, v.contenido.0), (CONTENIDO_ALTO, v.contenido.1), (VISTA_ANCHO, v.vista.w), (VISTA_ALTO, v.vista.h), (atr::DESPLAZADO_X, v.desplazado.0), (atr::DESPLAZADO, v.desplazado.1)] {
                        if leer(self, a) != x as i64 || self.arbol.leer(o, a).is_none() {
                            self.arbol.poner(o, a, Valor::Int(x as i64));
                        }
                    }
                    self.desplazados.insert(o, v.desplazado);
                }
                let es = |i: &Self, nombre: &str| i.arbol.objeto(o).is_some_and(|ob| ob.clase.nombre() == nombre);
                if self.arbol.leer(o, atr::PARTIR).is_some_and(Valor::bool) && leer(self, atr::ANCHO_DADO) != h.rect.w as i64 {
                    self.arbol.poner(o, atr::ANCHO_DADO, Valor::Int(h.rect.w as i64));
                    otra = true;
                }
                if es(self, "lista") {
                    let fila = self.arbol.objeto(o).map_or(fila_lista(), |ob| fila_de(&ob.attrs));
                    let vis = (h.rect.h / fila).max(1) as i64;
                    if self.arbol.leer(o, atr::VISIBLES).map_or(-1, Valor::int) != vis {
                        self.arbol.poner(o, atr::VISIBLES, Valor::Int(vis));
                    }
                }
            }
            if c.flujos != self.pistas_flujo {
                self.pistas_flujo = c.flujos;
                otra = true;
            }
            if !otra {
                break;
            }
        }
        let mut dentro_de = BTreeMap::new();
        let raiz = core::mem::replace(&mut self.raiz, Hijo::Fila(Vec::new()));
        self.marcar_dentro(&raiz, None, &mut dentro_de);
        self.raiz = raiz;
        self.dentro_de = dentro_de;
        self.area = r;
        // El menú, si hay, se vuelve a colocar con su desplegable: que se siga viendo la opción actual.
        if let Some(m) = self.menu {
            self.mover_menu(m.actual);
        }
    }

    fn estado(&self, o: Obj) -> Estado {
        let obj = self.arbol.objeto(o).unwrap();
        Estado {
            encima: self.encima == Some(o),
            foco: self.foco == Some(o),
            anillo: self.foco == Some(o) && self.foco_teclado,
            pulsado: self.pulsado == Some(o),
            desactivado: desactivado(&obj.attrs),
        }
    }

    /// Dibuja todo: el fondo de la superficie y cada objeto en su sitio.
    pub fn dibujar(&mut self, l: &mut Lienzo) {
        self.recolocar_si_desplazado();
        let todo = Rect::new(0, 0, l.ancho, l.alto);
        l.borrar(todo, self.ctx.tema.superficie);
        let sitios: Vec<(Obj, Rect)> = self.sitios.iter().map(|(o, r)| (*o, *r)).collect();
        for (o, r) in sitios {
            self.pintar(l, o, r);
        }
        self.sincronizar_menu();
        self.dibujar_menu(l);
        // S10: la fila de menús (con su raya debajo) y, encima de todo, lo desplegado.
        if let (Some(mn), true) = (self.menus.as_ref(), self.alto_menus() > 0) {
            let t = self.ctx.tema;
            fondo_menus(l, self.area, &t);
            mn.dibujar_fila(l, &t, &mut self.ctx.medium, (0, 0));
            mn.dibujar_abierto(l, &t, &mut self.ctx.regular, &mut self.ctx.medium, (0, 0));
        }
        l.esquinas_transparentes(todo, self.radio_de_fuera());
        self.arbol.sucios();
        self.dibujado = Some(self.foto(l));
    }

    /// Pinta un objeto en su sitio, sin salir de su halo ni (S55) de lo que se ve de él.
    fn pintar(&mut self, l: &mut Lienzo, o: Obj, r: Rect) {
        let estado = self.estado(o);
        let obj = self.arbol.objeto(o).unwrap();
        let mut zona = r.dentro(-obj.clase.halo());
        if let Some(c) = self.recortes.get(&o) {
            zona = zona.cruce(*c);
            if zona.vacio() {
                return;
            }
        }
        l.recortar(zona);
        obj.clase.dibujar(&obj.attrs, l, r, &mut self.ctx, estado);
        l.soltar_recorte();
    }

    /// S55: lo que se ve de un objeto (con su halo): su sitio, cortado por el grupo que se desplaza en el que esté.
    fn visible(&self, o: Obj, halo: i32) -> Rect {
        let r = self.sitios.get(&o).map_or(Rect::default(), |r| r.dentro(-halo));
        match self.recortes.get(&o) {
            Some(c) => r.cruce(*c),
            None => r,
        }
    }

    /// S55: si un grupo que se desplaza cambió lo desplazado (la rueda, su barra, el programa), se vuelve a colocar.
    /// Devuelve si se colocó.
    fn recolocar_si_desplazado(&mut self) -> bool {
        let movido = self.desplazados.iter().any(|(o, d)| {
            let leer = |a| self.arbol.leer(*o, a).map_or(0, Valor::int) as i32;
            (leer(atr::DESPLAZADO_X), leer(atr::DESPLAZADO)) != *d
        });
        if movido && !self.area.vacio() {
            self.colocar(self.area);
        }
        movido
    }

    /// S55: si el objeto con el foco está en un grupo que se desplaza y no se ve (su `zona_foco`), el grupo se desplaza
    /// hasta él (y el de fuera, si hay otro). Devuelve si se movió algo.
    fn mostrar_foco(&mut self) -> bool {
        let Some(f) = self.foco else { return false };
        let mut movido = false;
        let mut quien = f;
        for _ in 0..4 {
            let (Some(&d), Some(&r)) = (self.dentro_de.get(&quien), self.sitios.get(&quien)) else { break };
            let obj = self.arbol.objeto(quien).unwrap();
            let z = if quien == f { obj.clase.zona_foco(&obj.attrs, r) } else { r };
            let Some(&vr) = self.sitios.get(&d) else { break };
            let leer = |i: &Self, a| i.arbol.leer(d, a).map_or(0, Valor::int) as i32;
            let v = Rect::new(vr.x, vr.y, leer(self, crate::cajas::VISTA_ANCHO), leer(self, crate::cajas::VISTA_ALTO));
            // Con 8 de aire (el anillo del foco); si no cabe entero, que se vea su principio.
            let aire = 8;
            let nuevo = |d: i32, z0: i32, zl: i32, v0: i32, vl: i32| {
                if z0 < v0 || zl > vl { d - (v0 - z0) - aire } else if z0 + zl > v0 + vl { d + (z0 + zl - v0 - vl) + aire } else { d }
            };
            let (dx, dy) = (leer(self, atr::DESPLAZADO_X), leer(self, atr::DESPLAZADO));
            let (nx, ny) = (nuevo(dx, z.x, z.w, v.x, v.w), nuevo(dy, z.y, z.h, v.y, v.h));
            if (nx, ny) != (dx, dy) {
                self.arbol.poner(d, atr::DESPLAZADO_X, Valor::Int(nx as i64));
                self.arbol.poner(d, atr::DESPLAZADO, Valor::Int(ny as i64));
                movido |= self.recolocar_si_desplazado();
            }
            quien = d;
        }
        movido
    }

    /// El radio de las esquinas de la ventana. S50: con piel, ninguno: la cierra por abajo el borde que le pone el
    /// compositor, que es el que lleva las esquinas.
    fn radio_de_fuera(&self) -> i32 {
        if self.ctx.tema.piel.is_some() { 0 } else { self.esquinas }
    }

    /// Lo que hace falta para saber, la próxima vez, qué cambió.
    fn foto(&self, l: &Lienzo) -> Dibujado {
        Dibujado {
            tamano: (l.ancho, l.alto),
            area: self.area,
            sitios: self.sitios.iter().map(|(o, r)| (*o, *r)).collect(),
            tema: self.ctx.tema,
            esquinas: self.esquinas,
            estado: (self.encima, self.pulsado, self.foco, self.foco_teclado),
            menus_abiertos: self.menu.is_some() || self.menus.as_ref().is_some_and(|m| m.abierto()),
        }
    }

    /// Como `dibujar`, pero solo lo que cambió desde el último dibujo en este mismo búfer: los objetos sucios, los que
    /// cambian de capa (encima, pulsado, foco) y lo que tocan. Devuelve lo repintado (para el `damage` de Wayland):
    /// vacío si no cambió nada. Si cambió algo de toda la ventana (el tamaño, dónde va cada cosa, el tema, un menú
    /// abierto), lo dibuja todo. El búfer tiene que ser el mismo del último dibujo (si no, `olvidar_dibujo`).
    pub fn dibujar_cambios(&mut self, l: &mut Lienzo) -> Vec<Rect> {
        let todo = Rect::new(0, 0, l.ancho, l.alto);
        self.recolocar_si_desplazado();
        self.sincronizar_menu();
        let ahora = self.foto(l);
        let antes = match self.dibujado.take() {
            Some(d) if !d.menus_abiertos && !ahora.menus_abiertos && d.tamano == ahora.tamano && d.area == ahora.area
                && d.tema == ahora.tema && d.esquinas == ahora.esquinas && d.sitios == ahora.sitios => d,
            _ => {
                self.dibujar(l);
                self.dibujado = Some(ahora);
                return alloc::vec![todo];
            }
        };
        // Lo sucio y lo que cambia de capa.
        let mut cambiados = self.arbol.sucios();
        let (e0, e1) = (antes.estado, ahora.estado);
        for (a, b) in [(e0.0, e1.0), (e0.1, e1.1), (e0.2, e1.2)] {
            if a != b {
                cambiados.extend(a);
                cambiados.extend(b);
            }
        }
        if e0.3 != e1.3 {
            cambiados.extend(e1.2);
        }
        let halo = |i: &Self, o: Obj| i.arbol.objeto(o).map_or(HALO, |ob| ob.clase.halo());
        let mut rects: Vec<Rect> = cambiados.iter().filter(|o| self.sitios.contains_key(o)).map(|&o| self.visible(o, halo(self, o)).cruce(todo)).collect();
        // La fila de menús (lo que hay encima dentro de ella puede cambiar sin que se sepa).
        if self.alto_menus() > 0 {
            rects.push(Rect::new(self.area.x, self.area.y, self.area.w, crate::menus::FILA).cruce(todo));
        }
        let rects = juntar(rects);
        let area: i64 = rects.iter().map(|r| r.w as i64 * r.h as i64).sum();
        if area * 100 > todo.w as i64 * todo.h as i64 * PARTE_MAX {
            self.dibujar(l);
            self.dibujado = Some(ahora);
            return alloc::vec![todo];
        }
        for &d in &rects {
            l.recortar(d);
            let tapado = self.sitios.keys().any(|&o| self.visible(o, 0).cruce(d) == d && self.arbol.objeto(o).is_some_and(|ob| ob.clase.opaco()));
            if !tapado {
                l.borrar(d, self.ctx.tema.superficie);
            }
            let sitios: Vec<(Obj, Rect)> = self.sitios.iter().filter(|&(&o, _)| !self.visible(o, halo(self, o)).cruce(d).vacio()).map(|(o, r)| (*o, *r)).collect();
            for (o, r) in sitios {
                self.pintar(l, o, r);
            }
            if let (Some(mn), true) = (self.menus.as_ref(), self.alto_menus() > 0) {
                let t = self.ctx.tema;
                fondo_menus(l, self.area, &t);
                mn.dibujar_fila(l, &t, &mut self.ctx.medium, (0, 0));
            }
            l.esquinas_transparentes(todo, self.radio_de_fuera());
            l.soltar_recorte();
        }
        self.dibujado = Some(ahora);
        rects
    }

    /// Que el próximo `dibujar_cambios` lo dibuje todo (otro búfer, o lo que había en él ya no vale).
    pub fn olvidar_dibujo(&mut self) {
        self.dibujado = None;
    }

    /// Lo pulsable de debajo de (x, y) (S55: lo que se ve; un marco no tapa lo de dentro). Si es lo desactivado, nada.
    fn bajo(&self, x: i32, y: i32) -> Option<Obj> {
        self.sitios
            .iter()
            .find(|&(o, r)| {
                self.recortes.get(o).is_none_or(|c| c.contiene(x, y))
                    && self.arbol.objeto(*o).is_some_and(|ob| ob.clase.pulsable() && ob.clase.contiene(&ob.attrs, *r, x, y))
            })
            .map(|(o, _)| *o)
    }

    fn aplicar(&mut self, o: Obj, cambios: Vec<(Atr, Valor)>) {
        for (a, v) in cambios {
            self.arbol.poner(o, a, v);
        }
    }

    /// Como `raton`, con la hora del evento en ms (la de Wayland, que da la vuelta): así hay doble clic (`atr::DOBLE`).
    pub fn raton_hora(&mut self, x: i32, y: i32, pulsado: bool, ms: u32) -> bool {
        self.hora = Some(ms);
        let r = self.raton(x, y, pulsado);
        self.hora = None;
        r
    }

    /// S10 (menus-pulido): el teclado se fue a otra ventana: lo desplegado de los menús de la fila se cierra, como
    /// cualquier menú que pierde el foco. Devuelve si hay que dibujar.
    pub fn teclado_sale(&mut self) -> bool {
        match self.menus.as_mut().filter(|m| m.abierto()) {
            Some(m) => {
                m.cerrar();
                true
            }
            None => false,
        }
    }

    /// La rueda del ratón en (x, y): al primer objeto de debajo que se mueve con ella (una lista). Con un menú
    /// abierto, nada. Devuelve si hay que dibujar.
    pub fn rueda(&mut self, x: i32, y: i32, pasos: i32) -> bool {
        if self.menu.is_some() || pasos == 0 {
            return false;
        }
        if let Some(mn) = self.menus.as_mut().filter(|m| m.abierto()) {
            let r = mn.rueda(x, y, pasos);
            return self.de_menus(r).unwrap_or(false);
        }
        // S55: primero lo de debajo (una lista); si no se mueve, el grupo que se desplaza de más dentro, y luego los de fuera.
        let mut debajo: Vec<(Obj, Rect)> = self.sitios.iter().filter(|(o, r)| r.contiene(x, y) && self.recortes.get(o).is_none_or(|c| c.contiene(x, y))).map(|(o, r)| (*o, *r)).collect();
        let es_grupo = |i: &Self, o: Obj| i.arbol.objeto(o).is_some_and(|ob| ob.clase.nombre() == "desplazable");
        debajo.sort_by_key(|&(o, r)| if es_grupo(self, o) { 1 + r.w as i64 * r.h as i64 } else { 0 });
        for (o, _) in debajo {
            let obj = self.arbol.objeto(o).unwrap();
            if desactivado(&obj.attrs) {
                continue;
            }
            let cambios = obj.clase.rueda(&obj.attrs, pasos);
            if !cambios.is_empty() {
                self.aplicar(o, cambios);
                self.recolocar_si_desplazado();
                return true;
            }
        }
        false
    }

    /// El ratón en (x, y) de la superficie, con el botón izquierdo pulsado o no. Devuelve si hay que dibujar.
    pub fn raton(&mut self, x: i32, y: i32, pulsado: bool) -> bool {
        if self.tragar {
            self.tragar = pulsado;
            return false;
        }
        if self.menu.is_some() {
            return self.raton_menu(x, y, pulsado);
        }
        // S10: los menús de la ventana, antes que lo de debajo.
        let mut cambio_menus = false;
        if let Some(mn) = self.menus.as_mut() {
            let antes = mn.encima();
            let r = mn.raton(x, y, pulsado);
            cambio_menus = antes != mn.encima();
            if let Some(d) = self.de_menus(r) {
                return d || cambio_menus;
            }
        }
        let r = self.raton_sin_menu(x, y, pulsado) || cambio_menus;
        // Un clic en un desplegable lo abre.
        self.sincronizar_menu() || r
    }

    /// La fila de lista bajo el ratón (`atr::ENCIMA`): en la lista de debajo, la fila visible de `y`; en las demás
    /// listas, ninguna.
    fn fila_encima(&mut self, bajo: Option<Obj>, y: i32) {
        let listas: Vec<(Obj, Rect)> = self.sitios.iter().filter(|(o, _)| self.arbol.objeto(**o).is_some_and(|ob| ob.clase.nombre() == "lista")).map(|(o, r)| (*o, *r)).collect();
        for (o, r) in listas {
            let n = self.arbol.objeto(o).map_or(0, |ob| Ciclo::opciones(&ob.attrs).len() as i64);
            let primera = self.arbol.leer(o, atr::PRIMERA).map_or(0, Valor::int);
            let alto = self.arbol.objeto(o).map_or(fila_lista(), |ob| fila_de(&ob.attrs));
            let fila = ((y - r.y) / alto) as i64;
            let nueva = if bajo == Some(o) && y >= r.y && primera + fila < n { fila } else { -1 };
            if self.arbol.leer(o, atr::ENCIMA).map_or(-1, Valor::int) != nueva {
                self.arbol.poner(o, atr::ENCIMA, Valor::Int(nueva));
            }
        }
    }

    fn raton_sin_menu(&mut self, x: i32, y: i32, pulsado: bool) -> bool {
        let antes = (self.encima, self.pulsado, self.foco, self.foco_teclado);
        let bajo = self.bajo(x, y).filter(|o| {
            let obj = self.arbol.objeto(*o).unwrap();
            obj.clase.pulsable() && !desactivado(&obj.attrs)
        });
        self.encima = bajo;
        self.fila_encima(bajo, y);
        // (las zonas de dibujo siguen al puntero)
        let zonas: Vec<(Obj, Rect)> = self.sitios.iter().filter(|(o, _)| self.arbol.objeto(**o).is_some_and(|ob| ob.clase.nombre() == "zona")).map(|(o, r)| (*o, *r)).collect();
        let mut movida = false;
        for (o, r) in zonas {
            let obj = self.arbol.objeto(o).unwrap();
            let cambios = obj.clase.puntero(&obj.attrs, r, x, y);
            movida |= !cambios.is_empty();
            self.aplicar(o, cambios);
        }
        match (self.pulsado, pulsado) {
            (None, true) => {
                if let Some(o) = bajo {
                    let tenia = self.foco == Some(o);
                    self.pulsado = Some(o);
                    self.foco = Some(o);
                    self.foco_teclado = false;
                    self.arbol.poner(o, atr::PULSADO, Valor::Bool(true));
                    if self.es_campo(o) {
                        self.tocar_campo(o, x, true, tenia);
                    } else {
                        self.arrastre(o, x, y);
                    }
                }
            }
            (Some(o), true) if self.es_campo(o) => self.tocar_campo(o, x, false, true),
            (Some(o), true) => self.arrastre(o, x, y),
            (Some(o), false) => {
                self.pulsado = None;
                self.arbol.poner(o, atr::PULSADO, Valor::Bool(false));
                if bajo != Some(o) {
                    let obj = self.arbol.objeto(o).unwrap();
                    let cambios = obj.clase.soltado_fuera(&obj.attrs);
                    self.aplicar(o, cambios);
                }
                if bajo == Some(o) {
                    let obj = self.arbol.objeto(o).unwrap();
                    let cambios = obj.clase.clic(&obj.attrs);
                    self.aplicar(o, cambios);
                    if let Some(ms) = self.hora {
                        let valor = self.arbol.leer(o, atr::VALOR).cloned();
                        match self.ultimo_clic.take() {
                            Some((u, v, t)) if u == o && v == valor && ms.wrapping_sub(t) <= DOBLE_MS => {
                                self.aplicar(o, alloc::vec![(atr::DOBLE, Valor::Bool(true)), (atr::DOBLE, Valor::Bool(false))]);
                            }
                            _ => self.ultimo_clic = Some((o, valor, ms)),
                        }
                    }
                }
            }
            (None, false) => {}
        }
        let recolocado = self.recolocar_si_desplazado();
        recolocado || movida || antes != (self.encima, self.pulsado, self.foco, self.foco_teclado) || !self.arbol.sucios_sin_limpiar().is_empty()
    }

    /// Una tecla de Linux (lo que manda el compositor): va al objeto con el foco si usa el teclado; el tabulador pasa
    /// el foco al siguiente que lo use. Devuelve si hay que dibujar.
    pub fn tecla(&mut self, codigo: u32, pulsada: bool) -> bool {
        // S10: los menús (F10, sus atajos con Ctrl, y lo abierto) antes que el foco.
        if self.menu.is_none() && !self.es_de_campo(codigo, pulsada) && let Some(mn) = self.menus.as_mut() {
            let r = mn.tecla(codigo, pulsada);
            if let Some(d) = self.de_menus(r) {
                // La tecla también cuenta para el teclado de la interfaz (mayúsculas, teclas muertas).
                self.teclado.tecla(codigo, pulsada);
                return d;
            }
        }
        let t = self.teclado.tecla(codigo, pulsada);
        // Una zona de dibujo con el foco toma las teclas tal cual (pulsadas y soltadas).
        if self.menu.is_none() && let Some(o) = self.foco {
            let obj = self.arbol.objeto(o).unwrap();
            if !desactivado(&obj.attrs) {
                let letra = match t {
                    Some(crate::teclado::Tecla::Letra(c)) => Some(c),
                    _ => None,
                };
                if let Some(cambios) = obj.clase.tecla_cruda(&obj.attrs, codigo, pulsada, letra, self.teclado.modificadores()) {
                    self.aplicar(o, cambios);
                    return false;
                }
            }
        }
        let Some(t) = t else { return false };
        // Ctrl con una letra (sin AltGr, que escribe @, # o €) en un campo de texto: copiar, cortar y pegar.
        let m = self.teclado.modificadores();
        if self.menu.is_none()
            && m & crate::teclado::CTRL != 0
            && m & crate::teclado::ALTGR == 0
            && let crate::teclado::Tecla::Letra(c) = t
            && let Some(d) = self.atajo_de_campo(c)
        {
            return d;
        }
        let tab = t == crate::teclado::Tecla::Tabulador || t == crate::teclado::Tecla::TabuladorAtras;
        if self.menu.is_some() {
            if !tab {
                return self.tecla_menu(t);
            }
            // Tab cierra el menú sin elegir, y el foco sigue.
            self.cerrar_menu(None);
        }
        let r = self.tecla_sin_menu(t);
        self.sincronizar_menu() || r
    }

    fn tecla_sin_menu(&mut self, t: crate::teclado::Tecla) -> bool {
        if t == crate::teclado::Tecla::Tabulador || t == crate::teclado::Tecla::TabuladorAtras {
            let usan: Vec<Obj> = self
                .sitios
                .keys()
                .copied()
                .filter(|o| {
                    let obj = self.arbol.objeto(*o).unwrap();
                    obj.clase.usa_teclado() && !desactivado(&obj.attrs)
                })
                .collect();
            if usan.is_empty() {
                return false;
            }
            let atras = t == crate::teclado::Tecla::TabuladorAtras;
            let n = usan.len();
            let i = self.foco.and_then(|f| usan.iter().position(|&o| o == f)).map_or(0, |i| if atras { (i + n - 1) % n } else { (i + 1) % n });
            self.foco = Some(usan[i]);
            self.foco_teclado = true;
            if self.es_campo(usan[i]) {
                self.arbol.poner(usan[i], atr::ANCLA, Valor::Int(-1));
            }
            self.mostrar_foco();
            return true;
        }
        let Some(o) = self.foco else { return false };
        let obj = self.arbol.objeto(o).unwrap();
        if !obj.clase.usa_teclado() || desactivado(&obj.attrs) {
            return false;
        }
        let campo = obj.clase.nombre() == "campo";
        let cambios = if campo { Campo::editar(&obj.attrs, t, self.teclado.modificadores()) } else { obj.clase.escribir(&obj.attrs, t) };
        // Una tecla que hace algo enseña el anillo; otra (una letra en un botón), no.
        let algo = !cambios.is_empty();
        if algo {
            self.foco_teclado = true;
        }
        self.aplicar(o, cambios);
        if campo {
            self.ver_cursor(o);
        }
        if algo {
            self.mostrar_foco();
        }
        true
    }

    fn arrastre(&mut self, o: Obj, x: i32, y: i32) {
        let r = self.sitios[&o];
        let obj = self.arbol.objeto(o).unwrap();
        let cambios = obj.clase.arrastrar(&obj.attrs, r, x, y);
        self.aplicar(o, cambios);
    }

    /// Si hay un menú abierto, y de qué objeto.
    pub fn menu_abierto(&self) -> Option<Obj> {
        self.menu.map(|m| m.obj)
    }

    /// Dónde está ahora la opción `k` del menú abierto, si se ve (para las pruebas que pulsan en ella).
    pub fn sitio_opcion_menu(&mut self, k: usize) -> Option<Rect> {
        let (caja, filas) = self.caja_menu()?;
        Self::opcion_menu(caja, self.menu.as_ref()?, filas, k)
    }

    /// Las opciones del menú abierto.
    fn opciones_menu(&self) -> Vec<alloc::string::String> {
        self.menu.and_then(|m| self.arbol.objeto(m.obj)).map(|o| Ciclo::opciones(&o.attrs)).unwrap_or_default()
    }

    /// Abre o cierra el menú según el `ABIERTO` de los objetos (lo pone un clic, una tecla o el programa). Solo uno
    /// abierto a la vez: si hay más, se quedan cerrados. Devuelve si cambió algo.
    fn sincronizar_menu(&mut self) -> bool {
        let abierto = |i: &Self, o: Obj| {
            i.arbol.objeto(o).is_some_and(|ob| ob.attrs.get(&atr::ABIERTO).is_some_and(Valor::bool) && !desactivado(&ob.attrs))
        };
        if let Some(m) = self.menu {
            if abierto(self, m.obj) && self.sitios.contains_key(&m.obj) {
                return false;
            }
            self.menu = None;
            self.arbol.poner(m.obj, atr::ABIERTO, Valor::Bool(false));
            return true;
        }
        let abiertos: Vec<Obj> = self.sitios.keys().copied().filter(|&o| abierto(self, o)).collect();
        let Some(&o) = abiertos.first() else { return false };
        for &otro in &abiertos[1..] {
            self.arbol.poner(otro, atr::ABIERTO, Valor::Bool(false));
        }
        let n = self.arbol.objeto(o).map_or(0, |ob| Ciclo::opciones(&ob.attrs).len());
        let v = self.arbol.leer(o, atr::VALOR).map_or(0, Valor::int).clamp(0, n.saturating_sub(1) as i64) as usize;
        self.menu = Some(Menu { obj: o, actual: v, primera: 0, encima: None, pulsado: false });
        self.foco = Some(o);
        self.encima = None;
        self.mover_menu(v);
        true
    }

    /// Cierra el menú; con `Some(k)`, eligiendo la opción `k`. El foco vuelve al desplegable.
    fn cerrar_menu(&mut self, eleccion: Option<usize>) {
        let Some(m) = self.menu.take() else { return };
        if let Some(k) = eleccion {
            self.arbol.poner(m.obj, atr::VALOR, Valor::Int(k as i64));
        }
        self.arbol.poner(m.obj, atr::ABIERTO, Valor::Bool(false));
        self.foco = Some(m.obj);
    }

    /// Dónde va el menú y cuántas opciones se ven. Debajo de su desplegable; si no cabe, encima; si tampoco, donde haya
    /// más sitio, con las que quepan (se desplaza con la actual). Del ancho del desplegable, o más si una opción no
    /// cabe; dentro del área de la interfaz, con 8 de margen.
    fn caja_menu(&mut self) -> Option<(Rect, usize)> {
        let m = self.menu?;
        let r = *self.sitios.get(&m.obj)?;
        let opciones = self.opciones_menu();
        let n = opciones.len().max(1) as i32;
        let tam = self.ctx.tema.letra_etiqueta;
        let largo = opciones.iter().map(|o| self.ctx.medium.medir(o, tam).ancho).max().unwrap_or(0);
        let area = if self.area.vacio() { r } else { self.area.dentro(MENU_MARGEN) };
        let ancho = r.w.max(largo + 32 + 2 * MENU_RELLENO).min(area.w.max(r.w));
        let alto_de = |filas: i32| filas * menu_opcion() + 2 * MENU_RELLENO;
        let caben = |sitio: i32| ((sitio - 2 * MENU_RELLENO) / menu_opcion()).max(1);
        // Por arriba, con una etiqueta flotante (sobresale 8 del borde), 8 más: que no la tape.
        let con_etiqueta = self.arbol.leer(m.obj, atr::ETIQUETA).is_some_and(|e| !e.texto().is_empty());
        let hueco_arriba = MENU_HUECO + if con_etiqueta { 8 } else { 0 };
        let abajo = area.y + area.h - (r.y + r.h + MENU_HUECO);
        let arriba = r.y - hueco_arriba - area.y;
        let (y, filas) = if alto_de(n) <= abajo {
            (r.y + r.h + MENU_HUECO, n)
        } else if alto_de(n) <= arriba {
            (r.y - hueco_arriba - alto_de(n), n)
        } else if abajo >= arriba {
            (r.y + r.h + MENU_HUECO, caben(abajo).min(n))
        } else {
            let f = caben(arriba).min(n);
            (r.y - hueco_arriba - alto_de(f), f)
        };
        let x = r.x.min(area.x + area.w - ancho).max(area.x);
        Some((Rect::new(x, y, ancho, alto_de(filas)), filas as usize))
    }

    /// El rectángulo de la opción `k` del menú, si se ve.
    fn opcion_menu(caja: Rect, m: &Menu, filas: usize, k: usize) -> Option<Rect> {
        let j = k.checked_sub(m.primera).filter(|&j| j < filas)? as i32;
        Some(Rect::new(caja.x + MENU_RELLENO, caja.y + MENU_RELLENO + j * menu_opcion(), caja.w - 2 * MENU_RELLENO, menu_opcion()))
    }

    /// Pasa la opción actual a `k` y desplaza el menú para que se vea.
    fn mover_menu(&mut self, k: usize) {
        let n = self.opciones_menu().len();
        let Some((_, filas)) = self.caja_menu() else { return };
        let Some(m) = self.menu.as_mut() else { return };
        m.actual = k.min(n.saturating_sub(1));
        if m.actual < m.primera {
            m.primera = m.actual;
        } else if m.actual >= m.primera + filas {
            m.primera = m.actual + 1 - filas;
        }
        m.primera = m.primera.min(n.saturating_sub(filas));
    }

    fn raton_menu(&mut self, x: i32, y: i32, pulsado: bool) -> bool {
        let Some((caja, filas)) = self.caja_menu() else { return false };
        let antes = (self.menu, self.foco_teclado);
        let mut m = self.menu.unwrap();
        let n = self.opciones_menu().len();
        let bajo = (m.primera..(m.primera + filas).min(n))
            .find(|&k| Self::opcion_menu(caja, &m, filas, k).is_some_and(|r| r.contiene(x, y)));
        if bajo.is_some() && bajo != m.encima {
            // El ratón manda: la actual es la que tiene encima, y el anillo del teclado se va.
            m.actual = bajo.unwrap();
            self.foco_teclado = false;
        }
        m.encima = bajo;
        self.menu = Some(m);
        if pulsado && !m.pulsado {
            if caja.contiene(x, y) {
                self.menu.as_mut().unwrap().pulsado = true;
            } else {
                // Un clic fuera lo cierra sin elegir, y no hace nada más.
                self.cerrar_menu(None);
                self.tragar = true;
                return true;
            }
        } else if !pulsado && m.pulsado {
            self.menu.as_mut().unwrap().pulsado = false;
            if let Some(k) = bajo {
                self.cerrar_menu(Some(k));
                return true;
            }
        }
        antes != (self.menu, self.foco_teclado)
    }

    fn tecla_menu(&mut self, t: crate::teclado::Tecla) -> bool {
        use crate::teclado::Tecla;
        let Some(m) = self.menu else { return false };
        let opciones = self.opciones_menu();
        let n = opciones.len();
        self.foco_teclado = true;
        match t {
            Tecla::Abajo => self.mover_menu((m.actual + 1).min(n.saturating_sub(1))),
            Tecla::Arriba => self.mover_menu(m.actual.saturating_sub(1)),
            Tecla::Inicio => self.mover_menu(0),
            Tecla::Fin => self.mover_menu(n.saturating_sub(1)),
            Tecla::Intro | Tecla::Letra(' ') | Tecla::AltArriba => self.cerrar_menu(Some(m.actual)),
            Tecla::Escape => self.cerrar_menu(None),
            // Una letra: la siguiente opción que empieza por ella.
            Tecla::Letra(c) => {
                let c = c.to_lowercase().next().unwrap_or(c);
                let empieza = |k: usize| opciones[k].chars().next().and_then(|p| p.to_lowercase().next()) == Some(c);
                if let Some(k) = (1..=n).map(|d| (m.actual + d) % n).find(|&k| empieza(k)) {
                    self.mover_menu(k);
                }
            }
            _ => {}
        }
        true
    }

    /// Pinta el menú abierto encima de todo, en la misma superficie: la sombra de la elevación 2 (dos: la cercana, de
    /// 1 abajo y 2 de difuminado al 30 %, y la lejana, de 2 abajo, 2 más ancha y 6 de difuminado al 15 %), el
    /// contenedor y las opciones. Con el ratón encima de una, su capa (8 %); la actual, con el foco del teclado, la capa
    /// de foco (10 %) y el anillo del secundario por dentro.
    fn dibujar_menu(&mut self, l: &mut Lienzo) {
        let Some((caja, filas)) = self.caja_menu() else { return };
        let m = self.menu.unwrap();
        let opciones = self.opciones_menu();
        let elegida = self.arbol.leer(m.obj, atr::VALOR).map_or(-1, Valor::int);
        let t = self.ctx.tema.de_barra();
        let piel = t.piel;
        if let Some(p) = piel {
            p.menu(l, caja);
        } else {
            l.sombra(caja, 16, 2, 2, 6, 38);
            l.sombra(caja, 16, 1, 0, 2, 77);
            l.redondeado(caja, 16, t.contenedor_bajo());
        }
        l.recortar(caja);
        let n = opciones.len();
        let tam = t.letra_etiqueta;
        for k in m.primera..(m.primera + filas).min(n) {
            let Some(r) = Self::opcion_menu(caja, &m, filas, k) else { continue };
            let elegida = k as i64 == elegida;
            // S50: con piel, la que está debajo del ratón (o la del teclado), en el color de lo elegido; la que está
            // puesta, con su marca.
            if let Some(p) = piel {
                let debajo = m.encima == Some(k) || (k == m.actual && self.foco_teclado);
                if debajo {
                    p.elegido(l, r, false);
                }
                let tinta = if debajo { p.sobre_seleccion } else { t.sobre_superficie };
                let me = self.ctx.medium.medir(&opciones[k], tam);
                let base = r.y + (r.h - me.alto()) / 2 + me.sube;
                l.recortar(r.dentro(2));
                self.ctx.medium.dibujar(l, r.x + 12, base, &opciones[k], tam, tinta);
                l.soltar_recorte();
                if elegida {
                    self.ctx.simbolos.pintar(l, r.x + r.w - 26, r.y + (r.h - 18) / 2, 18, crate::iconos::simbolo::CHECK, tinta);
                }
                continue;
            }
            // Esquinas: 12 la elegida; las demás 4, y 12 por fuera en la primera y la última que se ven.
            let (primera, ultima) = (k == m.primera, k + 1 == (m.primera + filas).min(n));
            let radios = if elegida {
                [12; 4]
            } else {
                let (a, b) = (if primera { 12 } else { 4 }, if ultima { 12 } else { 4 });
                [a, a, b, b]
            };
            let tinta = if elegida {
                l.redondeado_esquinas(r, radios, t.contenedor_terciario);
                t.sobre_contenedor_terciario
            } else {
                t.sobre_superficie
            };
            let foco = k == m.actual && self.foco_teclado;
            let capa = if foco { Some(26) } else if m.encima == Some(k) { Some(20) } else { None };
            if let Some(a) = capa {
                l.redondeado_esquinas(r, radios, tema::con_opacidad(tinta, a));
            }
            if foco {
                l.borde(r, if elegida || primera || ultima { 12 } else { 4 }, 3, t.secundario);
            }
            let me = self.ctx.medium.medir(&opciones[k], tam);
            let base = r.y + (r.h - me.alto()) / 2 + me.sube;
            l.recortar(r.dentro(4));
            self.ctx.medium.dibujar(l, r.x + 16, base, &opciones[k], tam, tinta);
            l.soltar_recorte();
        }
        l.soltar_recorte();
    }
}

#[cfg(test)]
mod pruebas {
    extern crate std;
    use super::*;
    use crate::objetos::{Cuando, Que};
    use alloc::vec;

    /// Un texto, un deslizador con una casilla al lado, y dos botones; atados con avisos.
    fn ventana() -> (Interfaz, [Obj; 5]) {
        let mut a = Arbol::new();
        let texto = a.crear(Texto, &[(atr::TEXTO, Valor::Texto("Volumen: 50".into()))]);
        let desl = a.crear(Deslizador, &[(atr::VALOR, Valor::Int(50))]);
        let casilla = a.crear(Casilla, &[(atr::VALOR, Valor::Bool(false))]);
        let cancelar = a.crear(Boton, &[(atr::TEXTO, Valor::Texto("Cancelar".into()))]);
        let aceptar = a.crear(Boton, &[(atr::TEXTO, Valor::Texto("Aceptar".into()))]);
        a.notificar(desl, atr::VALOR, Cuando::Siempre, texto, atr::TEXTO, Que::Formato("Volumen: {}".into()));
        a.notificar(casilla, atr::VALOR, Cuando::Siempre, aceptar, atr::DESACTIVADO, Que::Disparo);
        a.notificar(aceptar, atr::CLIC, Cuando::Igual(Valor::Bool(true)), texto, atr::TEXTO, Que::Fijo(Valor::Texto("Aceptado".into())));
        let raiz = Hijo::Columna(vec![
            Hijo::Obj(texto),
            Hijo::Fila(vec![Hijo::Obj(desl), Hijo::Obj(casilla)]),
            Hijo::Fila(vec![Hijo::Obj(cancelar), Hijo::Obj(aceptar)]),
        ]);
        (Interfaz::new(a, raiz, Tema::CLARO), [texto, desl, casilla, cancelar, aceptar])
    }

    fn centro(i: &Interfaz, o: Obj) -> (i32, i32) {
        let r = i.sitios[&o];
        (r.x + r.w / 2, r.y + r.h / 2)
    }

    fn clic(i: &mut Interfaz, (x, y): (i32, i32)) {
        i.raton(x, y, true);
        i.raton(x, y, false);
    }

    /// Dos colores iguales salvo el redondeo (1 por canal): una capa mezclada en el lienzo y la de `tema::mezcla`.
    fn casi(a: u32, b: u32) -> bool {
        (0..4).all(|k| ((a >> (8 * k)) & 0xff).abs_diff((b >> (8 * k)) & 0xff) <= 1)
    }

    /// S10: los menús de la ventana: la fila arriba (lo demás, debajo), elegir con el ratón y con un atajo, F10, y
    /// fuera (en la barra): sin fila, lo de dentro sube, F10 pide abrirlos fuera y lo elegido en la barra llega igual.
    #[test]
    fn menus_de_la_ventana() {
        let (mut i, [texto, _, _, _, aceptar]) = ventana();
        let datos = crate::menus::Datos::leer(b"menus 1\nM\tProyecto\nE\t1\tNuevo\tCtrl+N\n-\nE\t2\tSalir\tCtrl+Q\nM\tVer\nE\t3\tRejilla\t\tc\n").unwrap();
        i.colocar(Rect::new(0, 0, 400, 300));
        let y_sin = i.sitios[&texto].y;
        let alto_sin = i.medida().min.1;
        i.poner_menus(datos);
        assert_eq!(i.sitios[&texto].y, y_sin + crate::menus::FILA, "lo de dentro no bajó con la fila");
        assert_eq!(i.medida().min.1, alto_sin + crate::menus::FILA);
        // Un clic en "Proyecto" y otro en "Salir".
        let t = i.menus.as_ref().unwrap().sitio_titulo(0).unwrap();
        assert!(t.y + t.h <= crate::menus::FILA);
        clic(&mut i, (t.x + 5, t.y + 5));
        let s = i.menus.as_ref().unwrap().sitio_entrada(2).unwrap();
        clic(&mut i, (s.x + 5, s.y + 5));
        assert_eq!(i.elegido_menu(), Some(2));
        assert_eq!(i.elegido_menu(), None);
        // Lo de debajo sigue atendiendo: el botón.
        let c = centro(&i, aceptar);
        clic(&mut i, c);
        assert_eq!(i.arbol.leer(texto, atr::TEXTO).map(Valor::texto).as_deref(), Some("Aceptado"));
        // Ctrl+N; y F10, abajo e Intro (la primera de Proyecto).
        i.tecla(29, true);
        assert!(i.tecla(49, true));
        i.tecla(49, false);
        i.tecla(29, false);
        assert_eq!(i.elegido_menu(), Some(1));
        i.tecla(68, true);
        i.tecla(28, true);
        assert_eq!(i.elegido_menu(), Some(1));
        // Fuera: sin fila; F10 pide abrirlos fuera; lo de la barra llega igual y cambia la casilla.
        i.menus_fuera(true);
        assert_eq!(i.sitios[&texto].y, y_sin);
        assert_eq!(i.medida().min.1, alto_sin);
        i.tecla(68, true);
        assert!(core::mem::take(&mut i.abrir_fuera));
        assert!(i.elegir_menu_fuera(3));
        assert_eq!(i.elegido_menu(), Some(3));
        assert_eq!(i.menus.as_ref().unwrap().datos.buscar(3).unwrap().marca, crate::menus::Marca::Casilla(true));
        assert!(!i.elegir_menu_fuera(99));
        // Pintar con la fila y lo desplegado.
        i.menus_fuera(false);
        i.tecla(68, true);
        let mut px = vec![0u32; 400 * 300];
        let mut l = Lienzo::new(&mut px, 400, 300, 400);
        i.dibujar(&mut l);
        // menus-pulido: el teclado se va a otra ventana con lo desplegado abierto: se cierra (y hay que pintar); sin
        // nada abierto, nada.
        assert!(i.menus.as_ref().unwrap().abierto());
        assert!(i.teclado_sale());
        assert!(!i.menus.as_ref().unwrap().abierto());
        assert!(!i.teclado_sale());
        // La rueda y las teclas con lo desplegado van a los menús, no a lo de debajo.
        i.tecla(68, true);
        assert!(!i.rueda(390, 290, 1), "la rueda fuera de lo desplegado hizo algo");
        assert!(i.menus.as_ref().unwrap().abierto());
        i.tecla(1, true);
        assert!(!i.menus.as_ref().unwrap().abierto(), "Esc no cerró");
    }

    #[test]
    fn una_lista() {
        let mut a = Arbol::new();
        let lista = a.crear(Lista, &[
            (atr::OPCIONES, Valor::Texto("Uno|Dos|Tres|Cuatro|Cinco|Seis|Siete|Ocho".into())),
            (atr::FILAS, Valor::Int(3)),
            (atr::VALOR, Valor::Int(-1)),
        ]);
        let texto = a.crear(Texto, &[]);
        a.notificar(lista, atr::VALOR, Cuando::Siempre, texto, atr::TEXTO, Que::Formato("elegida: {}".into()));
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(lista), Hijo::Obj(texto)]), Tema::CLARO);
        i.colocar(Rect::new(0, 0, 300, 260));
        let r = i.sitios[&lista];
        assert_eq!(r.h, 3 * 56);
        // Un clic en la segunda fila la elige (y le da el foco).
        clic(&mut i, (r.x + 20, r.y + 56 + 20));
        assert_eq!(i.arbol.leer(lista, atr::VALOR), Some(&Valor::Int(1)));
        assert_eq!(i.arbol.leer(texto, atr::TEXTO), Some(&Valor::Texto("elegida: 1".into())));
        // Las flechas bajan; al pasar de la tercera fila visible, se desplaza.
        for _ in 0..3 {
            i.tecla(108, true);
        }
        assert_eq!(i.arbol.leer(lista, atr::VALOR), Some(&Valor::Int(4)));
        assert_eq!(i.arbol.leer(lista, atr::PRIMERA), Some(&Valor::Int(2)));
        // Fin: la última, y arriba del todo con Inicio.
        i.tecla(107, true);
        assert_eq!(i.arbol.leer(lista, atr::VALOR), Some(&Valor::Int(7)));
        assert_eq!(i.arbol.leer(lista, atr::PRIMERA), Some(&Valor::Int(5)));
        i.tecla(102, true);
        assert_eq!(i.arbol.leer(lista, atr::PRIMERA), Some(&Valor::Int(0)));
        // La rueda desplaza sin elegir: dos abajo; hacia arriba no pasa de la primera ni hacia abajo de la última que
        // deja llena la lista (8 opciones, 3 filas: hasta la 5); fuera de la lista, nada.
        let elegida = i.arbol.leer(lista, atr::VALOR).cloned();
        assert!(i.rueda(r.x + 20, r.y + 20, 2));
        assert_eq!(i.arbol.leer(lista, atr::PRIMERA), Some(&Valor::Int(2)));
        assert_eq!(i.arbol.leer(lista, atr::VALOR).cloned(), elegida);
        assert!(i.rueda(r.x + 20, r.y + 20, -10));
        assert_eq!(i.arbol.leer(lista, atr::PRIMERA), Some(&Valor::Int(0)));
        assert!(!i.rueda(r.x + 20, r.y + 20, -1));
        assert!(i.rueda(r.x + 20, r.y + 20, 100));
        assert_eq!(i.arbol.leer(lista, atr::PRIMERA), Some(&Valor::Int(5)));
        assert!(!i.rueda(-50, -50, -3));
        i.rueda(r.x + 20, r.y + 20, -100);
        assert_eq!(super::pasos_rueda(15 * 256), 1);
        assert_eq!(super::pasos_rueda((-30i32 * 256) as u32), -2);
        assert_eq!(super::pasos_rueda(10), 1);
        // Con el ratón encima de la segunda fila visible, la lista lo sabe (capa de estado); fuera, ninguna.
        i.raton(r.x + 20, r.y + 56 + 20, false);
        assert_eq!(i.arbol.leer(lista, atr::ENCIMA), Some(&Valor::Int(1)));
        i.raton(-1, -1, false);
        assert_eq!(i.arbol.leer(lista, atr::ENCIMA), Some(&Valor::Int(-1)));
        // Material 3: la lista sobre el contenedor bajo, sin marco; la elegida, en el contenedor secundario. Tras un
        // clic (sin el anillo del teclado), solo eso.
        clic(&mut i, (r.x + 20, r.y + 56 + 20));
        i.raton(-1, -1, false);
        let mut px = vec![0u32; 300 * 260];
        let pintar = |i: &mut Interfaz, px: &mut [u32]| {
            let mut l = Lienzo::new(px, 300, 260, 300);
            i.dibujar(&mut l);
        };
        let en = |px: &[u32], x: i32, y: i32| px[(y * 300 + x) as usize];
        pintar(&mut i, &mut px);
        let t = Tema::CLARO;
        let medio = r.y + 56 + 28;
        assert_eq!(en(&px, r.x + r.w - 20, medio), t.contenedor_secundario());
        assert_eq!(en(&px, r.x + 2, r.y + 20), t.contenedor_bajo());
        assert_eq!(en(&px, r.x + 5, medio), t.contenedor_secundario());
        // Con el teclado, la actual (la elegida) lleva además la capa de foco y el anillo del secundario por dentro.
        i.tecla(108, true);
        i.tecla(103, true);
        pintar(&mut i, &mut px);
        assert_eq!(en(&px, r.x + 5, medio), t.secundario);
        let con_capa = en(&px, r.x + r.w - 20, medio);
        assert_ne!(con_capa, t.contenedor_secundario());
        assert!(casi(con_capa, tema::mezcla(t.contenedor_secundario(), t.sobre_contenedor_secundario(), 26)), "{con_capa:08x}");
        // Las demás filas, sin anillo.
        assert_eq!(en(&px, r.x + 5, r.y + 28), t.contenedor_bajo());
    }

    /// La fila actual (la del teclado) se distingue de la elegida: sin elegida, Tab llega a la lista y se ve la actual
    /// (la primera que se ve) con su anillo y sin el contenedor de la elegida; el espacio la elige.
    #[test]
    fn la_fila_actual_y_la_elegida() {
        let mut a = Arbol::new();
        let lista = a.crear(Lista, &[
            (atr::OPCIONES, Valor::Texto("Uno|Dos|Tres|Cuatro".into())),
            (atr::FILAS, Valor::Int(2)),
            (atr::VALOR, Valor::Int(-1)),
            (atr::PRIMERA, Valor::Int(1)),
        ]);
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(lista)]), Tema::OSCURO);
        i.colocar(Rect::new(0, 0, 300, 160));
        let r = i.sitios[&lista];
        let t = Tema::OSCURO;
        let mut px = vec![0u32; 300 * 160];
        let pintar = |i: &mut Interfaz, px: &mut [u32]| {
            let mut l = Lienzo::new(px, 300, 160, 300);
            i.dibujar(&mut l);
        };
        let en = |px: &[u32], x: i32, y: i32| px[(y * 300 + x) as usize];
        // Sin foco: ni anillo ni elegida.
        pintar(&mut i, &mut px);
        assert_eq!(en(&px, r.x + 5, r.y + 28), t.contenedor_bajo());
        i.tecla(15, true);
        assert_eq!(i.foco, Some(lista));
        pintar(&mut i, &mut px);
        // La actual es "Dos" (la primera que se ve, la fila de arriba): anillo, y dentro la capa sobre el contenedor
        // bajo, no el contenedor secundario.
        assert_eq!(en(&px, r.x + 5, r.y + 28), t.secundario);
        let dentro = en(&px, r.x + r.w - 20, r.y + 28);
        assert!(casi(dentro, tema::mezcla(t.contenedor_bajo(), t.sobre_superficie, 26)), "{dentro:08x}");
        assert_eq!(i.arbol.leer(lista, atr::VALOR), Some(&Valor::Int(-1)));
        // El espacio elige la actual; abajo, la siguiente.
        i.tecla(57, true);
        assert_eq!(i.arbol.leer(lista, atr::VALOR), Some(&Valor::Int(1)));
        i.tecla(108, true);
        assert_eq!(i.arbol.leer(lista, atr::VALOR), Some(&Valor::Int(2)));
        // Si el programa quita la elección, la actual vuelve a ser la primera que se ve; abajo la elige.
        i.arbol.poner(lista, atr::VALOR, Valor::Int(-1));
        i.tecla(108, true);
        assert_eq!(i.arbol.leer(lista, atr::VALOR), Some(&Valor::Int(1)));
    }

    /// kit-pulido: el margen de la interfaz, los `Espacio` (huecos sin objeto, que no descuadran los sitios), la
    /// casilla con etiqueta (toda la fila se pulsa, y el texto va detrás de la casilla) y la escala de tipos (el título
    /// de un diálogo, 24 regular en una línea de 32).
    #[test]
    fn margen_espacios_y_casilla_con_etiqueta() {
        let mut a = Arbol::new();
        let titulo = a.crear(Texto, &[(atr::TEXTO, Valor::Texto("Ajustes".into())), (atr::ESTILO, Valor::Int(1))]);
        let casilla = a.crear(Casilla, &[(atr::VALOR, Valor::Bool(false)), (atr::ETIQUETA, Valor::Texto("Sonido".into()))]);
        let boton = a.crear(Boton, &[(atr::TEXTO, Valor::Texto("Vale".into()))]);
        let raiz = Hijo::Columna(vec![Hijo::Obj(titulo), Hijo::Espacio(0), Hijo::Obj(casilla), Hijo::Espacio(8), Hijo::Obj(boton)]);
        let mut i = Interfaz::new(a, raiz, Tema::CLARO);
        i.margen = 24;
        // 24 + 32 (título) + 8 + 0 + 8 + 40 (casilla) + 8 + 8 + 8 + 40 (botón) + 24.
        assert_eq!(i.medida().min.1, 24 + 32 + 16 + 40 + 24 + 40 + 24);
        i.colocar(Rect::new(0, 0, 300, 400));
        assert_eq!(i.sitios.len(), 3);
        assert_eq!(i.sitios[&titulo], Rect::new(24, 24, 252, 32));
        let r = i.sitios[&casilla];
        assert_eq!((r.x, r.y, r.w, r.h), (24, 24 + 32 + 16, 252, 40));
        assert_eq!(i.sitios[&boton].y, r.y + 40 + 24);
        // Un clic en el texto, lejos de la casilla, la marca.
        i.raton(r.x + 120, r.y + 20, true);
        i.raton(r.x + 120, r.y + 20, false);
        assert_eq!(i.arbol.leer(casilla, atr::VALOR), Some(&Valor::Bool(true)));
        // La casilla, a la izquierda (centro en x + 20), y algo del texto detrás de la zona de 40.
        let mut px = vec![0u32; 300 * 400];
        let mut l = Lienzo::new(&mut px, 300, 400, 300);
        i.dibujar(&mut l);
        let en = |x: i32, y: i32| px[(y * 300 + x) as usize];
        assert_eq!(en(r.x + 14, r.y + 13), Tema::CLARO.primario);
        assert!((r.x + 52..r.x + 110).any(|x| (r.y..r.y + 40).any(|y| en(x, y) != Tema::CLARO.superficie)));
        assert!((r.x + 41..r.x + 52).all(|x| (r.y..r.y + 40).all(|y| en(x, y) == Tema::CLARO.superficie)));
    }

    /// La lista de navegación (`ESTILO` 1): sin contenedor, la elegida en una píldora del contenedor secundario.
    #[test]
    fn lista_de_navegacion() {
        let mut a = Arbol::new();
        let lista = a.crear(Lista, &[
            (atr::OPCIONES, Valor::Texto("Uno|Dos".into())),
            (atr::FILAS, Valor::Int(2)),
            (atr::VALOR, Valor::Int(1)),
            (atr::ESTILO, Valor::Int(1)),
        ]);
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(lista)]), Tema::CLARO);
        i.colocar(Rect::new(0, 0, 200, 150));
        let r = i.sitios[&lista];
        let mut px = vec![0u32; 200 * 150];
        let mut l = Lienzo::new(&mut px, 200, 150, 200);
        i.dibujar(&mut l);
        let t = Tema::CLARO;
        let en = |x: i32, y: i32| px[(y * 200 + x) as usize];
        // Sin contenedor: en la primera fila, la superficie de la ventana.
        assert_eq!(en(r.x + 2, r.y + 28), t.superficie);
        // La elegida: píldora (en la esquina de la fila no llega; en el medio del borde izquierdo, sí).
        assert_eq!(en(r.x + 1, r.y + 56 + 28), t.contenedor_secundario());
        assert_eq!(en(r.x + 1, r.y + 56 + 1), t.superficie);
        assert_eq!(en(r.x + r.w / 2, r.y + 56 + 4), t.contenedor_secundario());
    }

    /// Tab llega también a los botones; Intro o espacio los pulsan; Mayúsculas+Tab vuelve atrás.
    #[test]
    fn botones_con_el_teclado() {
        let mut a = Arbol::new();
        let lista = a.crear(Lista, &[(atr::OPCIONES, Valor::Texto("Uno|Dos".into())), (atr::FILAS, Valor::Int(2))]);
        let boton = a.crear(Boton, &[(atr::TEXTO, Valor::Texto("Vale".into()))]);
        let texto = a.crear(Texto, &[(atr::TEXTO, Valor::Texto("".into()))]);
        a.notificar(boton, atr::CLIC, Cuando::Igual(Valor::Bool(true)), texto, atr::TEXTO, Que::Fijo(Valor::Texto("pulsado".into())));
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(lista), Hijo::Obj(boton), Hijo::Obj(texto)]), Tema::CLARO);
        i.colocar(Rect::new(0, 0, 300, 260));
        i.foco = Some(lista);
        i.tecla(15, true);
        assert_eq!(i.foco, Some(boton));
        i.tecla(28, true);
        assert_eq!(i.arbol.leer(texto, atr::TEXTO), Some(&Valor::Texto("pulsado".into())));
        i.tecla(42, true);
        i.tecla(15, true);
        i.tecla(42, false);
        assert_eq!(i.foco, Some(lista));
    }

    /// Material 3: la casilla y el deslizador, con sus colores por papel, el teclado y el anillo de foco.
    #[test]
    fn casilla_y_deslizador() {
        let mut a = Arbol::new();
        let casilla = a.crear(Casilla, &[(atr::VALOR, Valor::Bool(false))]);
        let desl = a.crear(Deslizador, &[(atr::VALOR, Valor::Int(50))]);
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(casilla), Hijo::Obj(desl)]), Tema::CLARO);
        i.colocar(Rect::new(0, 0, 300, 200));
        let (rc, rd) = (i.sitios[&casilla], i.sitios[&desl]);
        assert_eq!((rc.h, rd.h), (40, 44));
        let t = Tema::CLARO;
        let mut px = vec![0u32; 300 * 200];
        let pintar = |i: &mut Interfaz, px: &mut [u32]| {
            let mut l = Lienzo::new(px, 300, 200, 300);
            i.dibujar(&mut l);
        };
        let en = |px: &[u32], x: i32, y: i32| px[(y * 300 + x) as usize];
        let (cx, cy) = (rc.x + rc.w / 2, rc.y + rc.h / 2);
        // Sin marcar: el contorno de 2 en el color suave, y dentro la superficie.
        pintar(&mut i, &mut px);
        assert_eq!(en(&px, cx - 9, cy), t.sobre_variante_superficie);
        assert_eq!(en(&px, cx, cy), t.superficie);
        // Un clic le da el foco, pero sin anillo (Material 3: solo con el teclado); la marca y se desmarca.
        clic(&mut i, (cx, cy));
        clic(&mut i, (cx, cy));
        i.raton(-1, -1, false);
        assert_eq!(i.foco, Some(casilla));
        pintar(&mut i, &mut px);
        assert_eq!(en(&px, cx - 24, cy), t.superficie);
        // Una tecla que no hace nada en ella tampoco lo enseña.
        i.tecla(30, true);
        pintar(&mut i, &mut px);
        assert_eq!(en(&px, cx - 24, cy), t.superficie);
        i.foco = None;
        // Tab le da el foco: el anillo del secundario a 22 del centro (de 22 a 25), y el espacio la marca.
        i.tecla(15, true);
        assert_eq!(i.foco, Some(casilla));
        i.tecla(57, true);
        assert_eq!(i.arbol.leer(casilla, atr::VALOR), Some(&Valor::Bool(true)));
        pintar(&mut i, &mut px);
        assert_eq!(en(&px, cx - 24, cy), t.secundario);
        assert_ne!(en(&px, cx - 21, cy), t.secundario);
        // Marcada: el primario, con la marca del color sobre el primario (en el vértice de abajo).
        assert_eq!(en(&px, cx - 7, cy - 7), t.primario);
        assert_eq!(en(&px, cx - 2, cy + 3), t.sobre_primario);
        // El deslizador, al 50 %: el tramo activo del primario, el agarre en el centro, y el inactivo del contenedor
        // secundario, con la parada del primario a 8 del final.
        let (x, my) = (rd.x + 2 + (rd.w - 4) / 2, rd.y + rd.h / 2);
        assert_eq!(en(&px, rd.x + 20, my), t.primario);
        assert_eq!(en(&px, x, rd.y + 2), t.primario);
        assert_eq!(en(&px, x - 5, my), t.superficie);
        assert_eq!(en(&px, x + 20, my), t.contenedor_secundario());
        assert_eq!(en(&px, rd.x + rd.w - 8, my), t.primario);
        // Con el foco, las flechas lo mueven de 1 en 1, Fin e Inicio a los extremos.
        i.tecla(15, true);
        assert_eq!(i.foco, Some(desl));
        i.tecla(106, true);
        assert_eq!(i.arbol.leer(desl, atr::VALOR), Some(&Valor::Int(51)));
        i.tecla(105, true);
        i.tecla(105, true);
        assert_eq!(i.arbol.leer(desl, atr::VALOR), Some(&Valor::Int(49)));
        i.tecla(107, true);
        assert_eq!(i.arbol.leer(desl, atr::VALOR), Some(&Valor::Int(100)));
        i.tecla(106, true);
        assert_eq!(i.arbol.leer(desl, atr::VALOR), Some(&Valor::Int(100)));
        i.tecla(102, true);
        assert_eq!(i.arbol.leer(desl, atr::VALOR), Some(&Valor::Int(0)));
        // Desactivado, del color del texto y translúcido: el tramo inactivo, de una pasada (igual cerca del agarre
        // que lejos, sin zonas más oscuras).
        i.arbol.poner(desl, atr::DESACTIVADO, Valor::Bool(true));
        pintar(&mut i, &mut px);
        assert_eq!(en(&px, rd.x + 30, my), en(&px, rd.x + 120, my));
        assert_ne!(en(&px, rd.x + 30, my), t.superficie);
    }

    #[test]
    fn doble_clic_en_una_lista() {
        let mut a = Arbol::new();
        let lista = a.crear(Lista, &[(atr::OPCIONES, Valor::Texto("Uno|Dos|Tres".into())), (atr::FILAS, Valor::Int(3)), (atr::VALOR, Valor::Int(-1))]);
        let texto = a.crear(Texto, &[(atr::TEXTO, Valor::Texto("".into()))]);
        a.notificar(lista, atr::DOBLE, Cuando::Igual(Valor::Bool(true)), texto, atr::TEXTO, Que::Fijo(Valor::Texto("doble".into())));
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(lista), Hijo::Obj(texto)]), Tema::CLARO);
        i.colocar(Rect::new(0, 0, 300, 260));
        let r = i.sitios[&lista];
        // Si hubo doble clic (y se borra la marca), y en qué fila está la lista.
        let doble = |i: &mut Interfaz| {
            let d = i.arbol.leer(texto, atr::TEXTO) == Some(&Valor::Texto("doble".into()));
            i.arbol.poner(texto, atr::TEXTO, Valor::Texto("".into()));
            (d, i.arbol.leer(lista, atr::VALOR).cloned())
        };
        let clic_en = |i: &mut Interfaz, fila: i32, ms: u32| {
            i.raton_hora(r.x + 20, r.y + 56 * fila + 20, true, ms);
            i.raton_hora(r.x + 20, r.y + 56 * fila + 20, false, ms.wrapping_add(30));
        };
        // Sin hora (`raton`), dos clics no son doble clic.
        clic(&mut i, (r.x + 20, r.y + 20));
        clic(&mut i, (r.x + 20, r.y + 20));
        assert_eq!(doble(&mut i), (false, Some(Valor::Int(0))));
        // Dos clics en filas distintas, tampoco; ni en la misma con 600 ms entre ellos.
        clic_en(&mut i, 0, 1000);
        clic_en(&mut i, 1, 1100);
        assert!(!doble(&mut i).0);
        clic_en(&mut i, 1, 1700);
        assert!(!doble(&mut i).0);
        // En la misma, seguidos: sí.
        clic_en(&mut i, 1, 1900);
        assert_eq!(doble(&mut i), (true, Some(Valor::Int(1))));
        // El tercero no hace otro doble con el segundo.
        clic_en(&mut i, 1, 2100);
        assert!(!doble(&mut i).0);
        // Con la hora dando la vuelta entre los dos.
        clic_en(&mut i, 2, u32::MAX - 100);
        clic_en(&mut i, 2, 200);
        assert_eq!(doble(&mut i), (true, Some(Valor::Int(2))));
        // Intro también.
        i.tecla(28, true);
        assert_eq!(doble(&mut i), (true, Some(Valor::Int(2))));
    }

    #[test]
    fn un_ciclo() {
        let mut a = Arbol::new();
        let ciclo = a.crear(Ciclo, &[(atr::OPCIONES, Valor::Texto("Claro|Oscuro|Automático".into()))]);
        let texto = a.crear(Texto, &[]);
        a.notificar(ciclo, atr::VALOR, Cuando::Igual(Valor::Int(1)), texto, atr::TEXTO, Que::Fijo(Valor::Texto("noche".into())));
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(ciclo), Hijo::Obj(texto)]), Tema::CLARO);
        // Del ancho de la opción más larga (texto de 16), más el relleno y la flecha; 56 de alto, como un campo.
        let largo = i.ctx.regular.medir("Automático", 16).ancho;
        let obj = i.arbol.objeto(ciclo).unwrap();
        assert_eq!(obj.clase.medida(&obj.attrs, &mut i.ctx).min, (largo + 68, 56));
        i.colocar(Rect::new(0, 0, 300, 150));
        // Un valor fuera de rango se queda dentro.
        i.arbol.poner(ciclo, atr::VALOR, Valor::Int(-1));
        assert_eq!(i.arbol.leer(ciclo, atr::VALOR), Some(&Valor::Int(2)));
        i.arbol.poner(ciclo, atr::VALOR, Valor::Int(0));
        // Se dibuja: el contorno (sin foco, el del tema; esquinas de 4), y dentro la flecha en el color suave (el símbolo
        // "arrow_drop_down" de Material): su fila de arriba, de 6 a 8 píxeles enteros (las puntas van redondeadas).
        let mut px = vec![0u32; 300 * 150];
        let pintar = |i: &mut Interfaz, px: &mut [u32]| {
            let mut l = Lienzo::new(px, 300, 150, 300);
            i.dibujar(&mut l);
        };
        pintar(&mut i, &mut px);
        let r = i.sitios[&ciclo];
        let t = Tema::CLARO;
        assert_eq!(px[((r.y + 20) * 300 + r.x) as usize], t.contorno);
        let fila = r.y + 26;
        let flecha = (r.x + r.w - 29..r.x + r.w - 19).filter(|&x| px[(fila * 300 + x) as usize] == t.sobre_variante_superficie).count();
        assert!((6..=8).contains(&flecha), "{flecha}");
        // Encima, el contorno del texto; con el foco, de 2 y del primario.
        i.raton(r.x + 30, r.y + 20, false);
        pintar(&mut i, &mut px);
        assert_eq!(px[((r.y + 20) * 300 + r.x) as usize], t.sobre_superficie);
        i.raton(-1, -1, false);
        i.foco = Some(ciclo);
        pintar(&mut i, &mut px);
        assert_eq!((px[((r.y + 20) * 300 + r.x) as usize], px[((r.y + 20) * 300 + r.x + 1) as usize]), (t.primario, t.primario));
        // Cerrado y con el foco, abajo pasa a la siguiente y arriba a la anterior (de la primera, a la última).
        i.tecla(108, true);
        assert_eq!(i.arbol.leer(ciclo, atr::VALOR), Some(&Valor::Int(1)));
        assert_eq!(i.arbol.leer(texto, atr::TEXTO), Some(&Valor::Texto("noche".into())));
        i.tecla(103, true);
        i.tecla(103, true);
        assert_eq!(i.arbol.leer(ciclo, atr::VALOR), Some(&Valor::Int(2)));
        assert_eq!(i.menu_abierto(), None);
    }

    /// El menú de un desplegable (Material 3): se abre con un clic, Intro, el espacio o Alt+abajo; se elige con el
    /// ratón o con las flechas e Intro; Esc, Tab o un clic fuera lo cierran sin cambiar nada.
    #[test]
    fn el_menu_de_un_desplegable() {
        let mut a = Arbol::new();
        let ciclo = a.crear(Ciclo, &[(atr::OPCIONES, Valor::Texto("Claro|Oscuro|Automático".into())), (atr::VALOR, Valor::Int(0))]);
        let boton = a.crear(Boton, &[(atr::TEXTO, Valor::Texto("Vale".into()))]);
        let texto = a.crear(Texto, &[]);
        a.notificar(boton, atr::CLIC, Cuando::Igual(Valor::Bool(true)), texto, atr::TEXTO, Que::Fijo(Valor::Texto("pulsado".into())));
        let raiz = Hijo::Columna(vec![Hijo::Obj(ciclo), Hijo::Obj(boton), Hijo::Obj(texto)]);
        let mut i = Interfaz::new(a, raiz, Tema::CLARO);
        let (w, h) = (300, 300);
        i.colocar(Rect::new(0, 0, w, h));
        let r = i.sitios[&ciclo];
        let rb = i.sitios[&boton];
        let t = Tema::CLARO;
        let mut px = vec![0u32; (w * h) as usize];
        let pintar = |i: &mut Interfaz, px: &mut [u32]| {
            let mut l = Lienzo::new(px, w, h, w as usize);
            i.dibujar(&mut l);
        };
        let en = |px: &[u32], x: i32, y: i32| px[(y * w + x) as usize];
        // Un clic lo abre, sin cambiar el valor; el menú va debajo, 4 más abajo, del ancho del desplegable, con 2 de
        // relleno y opciones de 44: tapa el botón.
        clic(&mut i, (r.x + 20, r.y + 20));
        assert_eq!(i.menu_abierto(), Some(ciclo));
        assert_eq!(i.arbol.leer(ciclo, atr::ABIERTO), Some(&Valor::Bool(true)));
        assert_eq!(i.arbol.leer(ciclo, atr::VALOR), Some(&Valor::Int(0)));
        let (caja, filas) = i.caja_menu().unwrap();
        assert_eq!((caja, filas), (Rect::new(r.x, r.y + r.h + 4, r.w, 3 * 44 + 4), 3));
        pintar(&mut i, &mut px);
        // La elegida (la primera), en el contenedor terciario; las otras, en el contenedor bajo; fuera, la sombra.
        assert_eq!(en(&px, caja.x + caja.w - 10, caja.y + 2 + 22), t.contenedor_terciario);
        assert_eq!(en(&px, caja.x + caja.w - 10, caja.y + 2 + 44 + 22), t.contenedor_bajo());
        let bajo = en(&px, caja.x + 40, caja.y + caja.h + 1);
        assert_ne!(bajo, t.superficie);
        assert!((bajo >> 8 & 0xff) < (t.superficie >> 8 & 0xff), "{bajo:08x}");
        // Abierto, la flecha mira arriba ("arrow_drop_up"): la fila ancha es la de abajo (la 13 de su hueco de 24).
        let flecha = |px: &[u32], y: i32| (r.x + r.w - 29..r.x + r.w - 19).filter(|&x| en(px, x, y) == t.sobre_variante_superficie).count();
        let (arriba, abajo) = (flecha(&px, r.y + 26), flecha(&px, r.y + 29));
        assert!(arriba < 3 && (6..=8).contains(&abajo), "{arriba} y {abajo}");
        // El ratón encima de la segunda: su capa (8 %). Un clic en ella la elige y cierra; no pulsa el botón de debajo.
        let segunda = (caja.x + 30, caja.y + 2 + 44 + 20);
        i.raton(segunda.0, segunda.1, false);
        pintar(&mut i, &mut px);
        assert!(casi(en(&px, caja.x + caja.w - 10, segunda.1), tema::mezcla(t.contenedor_bajo(), t.sobre_superficie, 20)));
        clic(&mut i, segunda);
        assert_eq!(i.menu_abierto(), None);
        assert_eq!(i.arbol.leer(ciclo, atr::VALOR), Some(&Valor::Int(1)));
        assert_eq!(i.arbol.leer(ciclo, atr::ABIERTO), Some(&Valor::Bool(false)));
        assert_eq!(i.arbol.leer(texto, atr::TEXTO), None);
        assert_eq!(i.foco, Some(ciclo));
        // Intro lo abre con el anillo en la actual (la elegida); abajo, a la siguiente; Esc cierra sin cambiar.
        i.tecla(28, true);
        assert_eq!(i.menu_abierto(), Some(ciclo));
        pintar(&mut i, &mut px);
        assert_eq!(en(&px, caja.x + 3, caja.y + 2 + 44 + 22), t.secundario);
        i.tecla(108, true);
        pintar(&mut i, &mut px);
        assert_eq!(en(&px, caja.x + 3, caja.y + 2 + 88 + 22), t.secundario);
        assert_ne!(en(&px, caja.x + 3, caja.y + 2 + 44 + 22), t.secundario);
        i.tecla(1, true);
        assert_eq!(i.menu_abierto(), None);
        assert_eq!(i.arbol.leer(ciclo, atr::VALOR), Some(&Valor::Int(1)));
        // Alt+abajo lo abre; Fin, a la última; Alt+arriba la elige y cierra.
        i.tecla(56, true);
        i.tecla(108, true);
        assert_eq!(i.menu_abierto(), Some(ciclo));
        i.tecla(107, true);
        i.tecla(103, true);
        i.tecla(56, false);
        assert_eq!(i.menu_abierto(), None);
        assert_eq!(i.arbol.leer(ciclo, atr::VALOR), Some(&Valor::Int(2)));
        // El espacio lo abre; una letra salta a la opción que empieza por ella ("o", Oscuro); Intro la elige.
        i.tecla(57, true);
        i.tecla(24, true);
        i.tecla(28, true);
        assert_eq!(i.arbol.leer(ciclo, atr::VALOR), Some(&Valor::Int(1)));
        // Un clic fuera lo cierra sin cambiar nada, y no pulsa lo que hay debajo (ni arrastrando hasta el botón).
        i.tecla(57, true);
        i.raton(rb.x + rb.w + 20, 280, true);
        assert_eq!(i.menu_abierto(), None);
        i.raton(rb.x + 10, rb.y + 10, true);
        i.raton(rb.x + 10, rb.y + 10, false);
        assert_eq!(i.arbol.leer(texto, atr::TEXTO), None);
        assert_eq!(i.arbol.leer(ciclo, atr::VALOR), Some(&Valor::Int(1)));
        // Con el menú cerrado, el botón responde otra vez.
        clic(&mut i, (rb.x + 10, rb.y + 10));
        assert_eq!(i.arbol.leer(texto, atr::TEXTO), Some(&Valor::Texto("pulsado".into())));
        // Un clic en el propio desplegable, abierto, lo cierra (y no lo vuelve a abrir).
        clic(&mut i, (r.x + 20, r.y + 20));
        assert_eq!(i.menu_abierto(), Some(ciclo));
        clic(&mut i, (r.x + 20, r.y + 20));
        assert_eq!(i.menu_abierto(), None);
        // Tab lo cierra sin elegir y el foco sigue al botón.
        i.tecla(28, true);
        i.tecla(108, true);
        i.tecla(15, true);
        assert_eq!(i.menu_abierto(), None);
        assert_eq!(i.foco, Some(boton));
        assert_eq!(i.arbol.leer(ciclo, atr::VALOR), Some(&Valor::Int(1)));
        // El programa también puede abrirlo y cerrarlo.
        i.arbol.poner(ciclo, atr::ABIERTO, Valor::Bool(true));
        pintar(&mut i, &mut px);
        assert_eq!(i.menu_abierto(), Some(ciclo));
        i.arbol.poner(ciclo, atr::ABIERTO, Valor::Bool(false));
        pintar(&mut i, &mut px);
        assert_eq!(i.menu_abierto(), None);
    }

    /// Sin sitio debajo, el menú va encima; sin sitio en ninguno de los dos, donde haya más, con las opciones que
    /// quepan, y se desplaza con la actual.
    #[test]
    fn el_menu_cabe_en_la_ventana() {
        let opciones = "Uno|Dos|Tres|Cuatro|Cinco|Seis|Siete|Ocho";
        // El desplegable abajo del todo: el menú, encima.
        let mut a = Arbol::new();
        let ciclo = a.crear(Ciclo, &[(atr::OPCIONES, Valor::Texto("Uno|Dos|Tres".into()))]);
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(ciclo)]), Tema::CLARO);
        i.colocar(Rect::new(0, 0, 300, 300));
        let r = Rect::new(16, 228, 268, 56);
        i.sitios.insert(ciclo, r);
        i.arbol.poner(ciclo, atr::ABIERTO, Valor::Bool(true));
        i.sincronizar_menu();
        let (caja, filas) = i.caja_menu().unwrap();
        assert_eq!((caja.y + caja.h, filas), (r.y - 4, 3));
        // Con etiqueta, 8 más arriba (no la tapa).
        i.arbol.poner(ciclo, atr::ETIQUETA, Valor::Texto("Modo".into()));
        assert_eq!(i.caja_menu().unwrap().0.y + caja.h, r.y - 12);
        // Una ventana de 160 de alto con ocho opciones: debajo del desplegable (de 76 al margen, en 152) cabe una; encima,
        // ninguna. Va debajo, con una.
        let mut a = Arbol::new();
        let ciclo = a.crear(Ciclo, &[(atr::OPCIONES, Valor::Texto(opciones.into())), (atr::VALOR, Valor::Int(0))]);
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(ciclo)]), Tema::CLARO);
        i.colocar(Rect::new(0, 0, 300, 160));
        let r = i.sitios[&ciclo];
        i.tecla(15, true);
        i.tecla(28, true);
        let (caja, filas) = i.caja_menu().unwrap();
        assert_eq!(filas, 1);
        assert_eq!(caja.y, r.y + r.h + 4);
        assert!(caja.y + caja.h <= 160 - 8, "{caja:?}");
        // Fin: la última, y el menú se desplaza para enseñarla; Intro la elige.
        i.tecla(107, true);
        assert_eq!(i.menu.unwrap().primera, 7);
        let mut px = vec![0u32; 300 * 160];
        let mut l = Lienzo::new(&mut px, 300, 160, 300);
        i.dibujar(&mut l);
        i.tecla(28, true);
        assert_eq!(i.arbol.leer(ciclo, atr::VALOR), Some(&Valor::Int(7)));
    }

    #[test]
    fn copiar_cortar_y_pegar_en_un_campo() {
        let mut a = Arbol::new();
        let campo = a.crear(Campo, &[(atr::TEXTO, Valor::Texto("hola".into()))]);
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(campo)]), Tema::CLARO);
        i.colocar(Rect::new(0, 0, 300, 200));
        // Sin foco, pegar no hace nada.
        assert!(!i.pegar("x"));
        let r = i.sitios[&campo];
        clic(&mut i, (r.x + 200, r.y + 20));
        // Ctrl+V (29 y 47): no escribe "v", pide el portapapeles (una vez).
        i.tecla(29, true);
        i.tecla(47, true);
        i.tecla(47, false);
        assert!(i.quiere_pegar());
        assert!(!i.quiere_pegar());
        assert_eq!(i.arbol.leer(campo, atr::TEXTO), Some(&Valor::Texto("hola".into())));
        // Lo pegado va donde el cursor (al final), con los saltos como espacios y sin letras de control.
        assert!(i.pegar(" gimp\ny\u{7}\tmás"));
        assert_eq!(i.arbol.leer(campo, atr::TEXTO), Some(&Valor::Texto("hola gimp y más".into())));
        // Ctrl+C (46): lo del campo, para el portapapeles; el campo no cambia.
        i.tecla(46, true);
        assert_eq!(i.quiere_copiar().as_deref(), Some("hola gimp y más"));
        assert_eq!(i.quiere_copiar(), None);
        // Ctrl+X (45): se lo lleva y lo vacía.
        i.tecla(45, true);
        i.tecla(29, false);
        assert_eq!(i.quiere_copiar().as_deref(), Some("hola gimp y más"));
        assert_eq!(i.arbol.leer(campo, atr::TEXTO), Some(&Valor::Texto("".into())));
        // Sin Ctrl, la "v" se escribe.
        i.tecla(47, true);
        assert_eq!(i.arbol.leer(campo, atr::TEXTO), Some(&Valor::Texto("v".into())));
        // Pegar de más: se queda en el tope.
        i.pegar(&"ñ".repeat(5000));
        assert_eq!(texto_de(&i.arbol.objeto(campo).unwrap().attrs).chars().count(), 1 + MAX_PEGAR_CAMPO);
    }

    /// Lo que hay en un campo: el texto, el cursor y lo seleccionado.
    fn estado_campo(i: &Interfaz, o: Obj) -> (alloc::string::String, usize, alloc::string::String) {
        let attrs = &i.arbol.objeto(o).unwrap().attrs;
        let (t, c) = Campo::partes(attrs);
        (t, c, Campo::seleccionado(attrs))
    }

    #[test]
    fn seleccionar_en_un_campo() {
        let mut a = Arbol::new();
        let campo = a.crear(Campo, &[(atr::TEXTO, Valor::Texto("https://aminet.net/util".into()))]);
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(campo)]), Tema::CLARO);
        i.poner_menus(crate::menus::Datos::leer(b"menus 1\nM\tProyecto\nE\t1\tPegar\tCtrl+V\nE\t2\tCopiar\tCtrl+C\n").unwrap());
        i.colocar(Rect::new(0, 0, 400, 200));
        let r = i.sitios[&campo];
        let y = r.y + 28;
        let en = |i: &mut Interfaz, n: usize| r.x + 16 + Campo::ancho_hasta("https://aminet.net/util", n, &mut i.ctx);
        let est = |i: &Interfaz| estado_campo(i, campo);
        let todo = "https://aminet.net/util";
        // Un clic pone el cursor donde se pulsa; arrastrar selecciona, en los dos sentidos.
        let (x8, x18) = (en(&mut i, 8), en(&mut i, 18));
        clic(&mut i, (x8, y));
        assert_eq!(est(&i), (todo.into(), 8, "".into()));
        i.raton(x18, y, true);
        i.raton(x8 + 9, y, true);
        i.raton(x8, y, true);
        i.raton(x8, y, false);
        assert_eq!(est(&i), (todo.into(), 8, "aminet.net".into()));
        // Ctrl+C va al campo aunque un menú tenga ese atajo, y lo seleccionado sigue.
        i.tecla(29, true);
        i.tecla(46, true);
        assert_eq!(i.quiere_copiar().as_deref(), Some("aminet.net"));
        assert_eq!(i.elegido_menu(), None);
        // Ctrl+X se lo lleva; Ctrl+V pide el portapapeles y pega ahí.
        i.tecla(45, true);
        assert_eq!(i.quiere_copiar().as_deref(), Some("aminet.net"));
        assert_eq!(est(&i), ("https:///util".into(), 8, "".into()));
        i.tecla(47, true);
        assert!(i.quiere_pegar());
        i.pegar("aminet.net");
        assert_eq!(est(&i), (todo.into(), 18, "".into()));
        // Ctrl+A, todo; pegar encima lo cambia; Ctrl+A y borrar lo vacía.
        i.tecla(30, true);
        assert_eq!(est(&i).2, todo);
        i.pegar("ab cd");
        assert_eq!(est(&i), ("ab cd".into(), 5, "".into()));
        // Ctrl y la flecha, una palabra; con Mayúsculas, seleccionándola; una letra la cambia.
        i.tecla(105, true);
        assert_eq!(est(&i), ("ab cd".into(), 3, "".into()));
        i.tecla(42, true);
        i.tecla(105, true);
        assert_eq!(est(&i), ("ab cd".into(), 0, "ab ".into()));
        i.tecla(29, false);
        i.tecla(106, true);
        assert_eq!(est(&i).2, "b ");
        i.tecla(107, true);
        assert_eq!(est(&i), ("ab cd".into(), 5, "cd".into()));
        i.tecla(42, false);
        i.tecla(29, true);
        i.tecla(30, true);
        i.tecla(29, false);
        // Una flecha sola quita lo seleccionado y va a su punta.
        i.tecla(105, true);
        assert_eq!(est(&i), ("ab cd".into(), 0, "".into()));
        i.tecla(42, true);
        i.tecla(106, true);
        i.tecla(106, true);
        i.tecla(42, false);
        i.tecla(45, true);
        assert_eq!(est(&i), ("x cd".into(), 1, "".into()));
        i.tecla(29, true);
        i.tecla(30, true);
        i.tecla(29, false);
        i.tecla(14, true);
        assert_eq!(est(&i), ("".into(), 0, "".into()));
    }

    #[test]
    fn doble_y_triple_clic_y_un_texto_largo_en_un_campo() {
        let largo = "https://aminet.net/util/arc/un_nombre_muy_largo_que_no_cabe_en_el_campo.lha?x=1";
        let mut a = Arbol::new();
        let campo = a.crear(Campo, &[(atr::TEXTO, Valor::Texto(largo.into()))]);
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(campo)]), Tema::CLARO);
        i.colocar(Rect::new(0, 0, 300, 100));
        let r = i.sitios[&campo];
        let y = r.y + 28;
        let n = largo.chars().count();
        let x10 = r.x + 16 + Campo::ancho_hasta(largo, 10, &mut i.ctx);
        // Sin el foco se ve desde el principio, y ahí cae el clic; dos seguidos, la palabra; tres, todo.
        for (k, sel) in [(0, ""), (1, "aminet"), (2, largo)] {
            i.raton_hora(x10, y, true, 1000 + k * 200);
            i.raton_hora(x10, y, false, 1050 + k * 200);
            assert_eq!(estado_campo(&i, campo).2, sel);
        }
        // El cursor está al final: el texto se ha desplazado para que se vea.
        let d = i.arbol.leer(campo, atr::DESPLAZADO_X).map_or(0, Valor::int) as i32;
        assert_eq!(d, Campo::ancho_hasta(largo, n, &mut i.ctx) + 2 - (r.w - 32));
        // Un clic en el borde derecho, con el texto desplazado: la última letra. Inicio: otra vez al principio.
        clic(&mut i, (r.x + r.w - 17, y));
        assert_eq!(estado_campo(&i, campo).1, n);
        i.tecla(102, true);
        assert_eq!(i.arbol.leer(campo, atr::DESPLAZADO_X), Some(&Valor::Int(0)));
        // Lo seleccionado se dibuja con el contenedor primario detrás.
        i.tecla(42, true);
        i.tecla(107, true);
        let mut px = vec![0u32; 300 * 100];
        let mut l = Lienzo::new(&mut px, 300, 100, 300);
        i.dibujar(&mut l);
        let c = px.iter().filter(|&&p| p == Tema::CLARO.contenedor_primario).count();
        assert!(c > 1000, "{c}");
    }

    #[test]
    fn un_campo_de_texto() {
        let mut a = Arbol::new();
        let nombre = a.crear(Campo, &[]);
        let otro = a.crear(Campo, &[(atr::TEXTO, Valor::Texto("hola".into()))]);
        let saludo = a.crear(Texto, &[]);
        a.notificar(nombre, atr::CLIC, Cuando::Igual(Valor::Bool(true)), saludo, atr::TEXTO, Que::Fijo(Valor::Texto("Enviado".into())));
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(nombre), Hijo::Obj(otro), Hijo::Obj(saludo)]), Tema::CLARO);
        i.colocar(Rect::new(0, 0, 300, 200));
        // Sin foco, las teclas no van a ninguna parte.
        assert!(!i.tecla(30, true));
        // Un clic le da el foco; se escribe "Ñandú" (con la tecla muerta del acento), se corrige y se envía.
        let r = i.sitios[&nombre];
        clic(&mut i, (r.x + 20, r.y + 20));
        assert_eq!(i.foco, Some(nombre));
        for (c, p) in [(42, true), (39, true), (39, false), (42, false), (30, true), (49, true), (32, true), (40, true), (22, true)] {
            i.tecla(c, p);
        }
        assert_eq!(i.arbol.leer(nombre, atr::TEXTO), Some(&Valor::Texto("Ñandú".into())));
        // Inicio, Suprimir: "andú"; Fin, Retroceso: "and".
        for c in [102, 111, 107, 14] {
            i.tecla(c, true);
        }
        assert_eq!(i.arbol.leer(nombre, atr::TEXTO), Some(&Valor::Texto("and".into())));
        assert_eq!(i.arbol.leer(nombre, atr::CURSOR), Some(&Valor::Int(3)));
        i.tecla(28, true);
        assert_eq!(i.arbol.leer(saludo, atr::TEXTO), Some(&Valor::Texto("Enviado".into())));
        // El tabulador pasa al otro campo, y lo escrito va allí, al final de lo que tenía.
        i.tecla(15, true);
        assert_eq!(i.foco, Some(otro));
        i.tecla(57, true);
        i.tecla(31, true);
        assert_eq!(i.arbol.leer(otro, atr::TEXTO), Some(&Valor::Texto("hola s".into())));
        // Se dibuja con su contorno del primario (tiene el foco) y su cursor; el otro, con el ratón fuera, con el
        // contorno de serie.
        i.raton(-1, -1, false);
        let mut px = vec![0u32; 300 * 200];
        let mut l = Lienzo::new(&mut px, 300, 200, 300);
        i.dibujar(&mut l);
        let ro = i.sitios[&otro];
        assert_eq!(px[((ro.y + 28) * 300 + ro.x) as usize], 0xff67_50a4);
        let rn = i.sitios[&nombre];
        assert_eq!(px[((rn.y + 28) * 300 + rn.x) as usize], 0xff79_747e);
    }

    /// Material 3: la etiqueta del campo dentro cuando está vacío y sin foco, arriba sobre el borde (que se corta) con
    /// texto o foco; la ayuda debajo, y el error en su lugar, con el contorno y la etiqueta en el color de error.
    #[test]
    fn un_campo_con_etiqueta_y_error() {
        let mut a = Arbol::new();
        let campo = a.crear(Campo, &[
            (atr::ETIQUETA, Valor::Texto("Nombre".into())),
            (atr::AYUDA, Valor::Texto("Como se verá en la barra".into())),
        ]);
        let otro = a.crear(Campo, &[(atr::TEXTO, Valor::Texto("x".into()))]);
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(campo), Hijo::Obj(otro)]), Tema::CLARO);
        // Con ayuda, 20 más de alto (4 de hueco y una línea de 16); sin ella, 56.
        i.colocar(Rect::new(0, 0, 300, 200));
        let (r, ro) = (i.sitios[&campo], i.sitios[&otro]);
        assert_eq!((r.h, ro.h), (76, 56));
        let t = Tema::CLARO;
        let mut px = vec![0u32; 300 * 200];
        let pintar = |i: &mut Interfaz, px: &mut [u32]| {
            let mut l = Lienzo::new(px, 300, 200, 300);
            i.dibujar(&mut l);
        };
        let en = |px: &[u32], x: i32, y: i32| px[(y * 300 + x) as usize];
        // Cuántos píxeles de un color hay en un rectángulo.
        let cuenta = |px: &[u32], z: Rect, c: u32| {
            (z.y..z.y + z.h).flat_map(|y| (z.x..z.x + z.w).map(move |x| (x, y))).filter(|&(x, y)| en(px, x, y) == c).count()
        };
        let etiqueta_ancho = i.ctx.regular.medir("Nombre", 12).ancho;
        // Vacío y sin foco: el borde de arriba entero; la etiqueta dentro (en el color suave), nada encima del borde.
        pintar(&mut i, &mut px);
        assert_eq!(en(&px, r.x + 20, r.y), t.contorno);
        assert!(cuenta(&px, Rect::new(r.x + 16, r.y + 18, 60, 20), t.sobre_variante_superficie) > 10);
        assert_eq!(cuenta(&px, Rect::new(r.x + 16, r.y - 7, 60, 7), t.sobre_variante_superficie), 0);
        // La ayuda, debajo, en el color suave.
        assert!(cuenta(&px, Rect::new(r.x + 16, r.y + 60, 150, 16), t.sobre_variante_superficie) > 10);
        // Con el foco: la etiqueta arriba, en el primario, y el borde cortado de 12 a 20 + su ancho; fuera del corte, el
        // contorno de 2 del primario.
        clic(&mut i, (r.x + 100, r.y + 28));
        i.raton(-1, -1, false);
        pintar(&mut i, &mut px);
        // (La etiqueta cruza la línea del borde: se miran los 4 de hueco a cada lado de sus letras.)
        assert_eq!(cuenta(&px, Rect::new(r.x + 12, r.y, 3, 2), t.primario), 0, "el borde, cortado delante");
        assert_eq!(cuenta(&px, Rect::new(r.x + 16 + etiqueta_ancho + 1, r.y, 3, 2), t.primario), 0, "y detrás");
        assert_eq!((en(&px, r.x + 10, r.y), en(&px, r.x + 10, r.y + 1)), (t.primario, t.primario));
        assert_eq!(en(&px, r.x + 16 + etiqueta_ancho + 6, r.y), t.primario);
        assert!(cuenta(&px, Rect::new(r.x + 16, r.y - 8, etiqueta_ancho, 16), t.primario) > 10);
        assert_eq!(cuenta(&px, Rect::new(r.x + 16, r.y + 18, 60, 20), t.sobre_variante_superficie), 0);
        // Con texto y sin foco, la etiqueta sigue arriba, en el color suave.
        i.tecla(30, true);
        i.tecla(15, true);
        pintar(&mut i, &mut px);
        assert!(cuenta(&px, Rect::new(r.x + 16, r.y - 8, etiqueta_ancho, 16), t.sobre_variante_superficie) > 10);
        assert_eq!(en(&px, r.x + 13, r.y), t.superficie);
        // Con un error: el contorno, la etiqueta y la línea de debajo, del color de error; la ayuda ya no se ve.
        i.arbol.poner(campo, atr::ERROR, Valor::Texto("Ese nombre ya está".into()));
        pintar(&mut i, &mut px);
        assert_eq!(en(&px, r.x, r.y + 28), t.error);
        assert!(cuenta(&px, Rect::new(r.x + 16, r.y - 8, etiqueta_ancho, 16), t.error) > 10);
        assert!(cuenta(&px, Rect::new(r.x + 16, r.y + 60, 150, 16), t.error) > 10);
        assert_eq!(cuenta(&px, Rect::new(r.x + 16, r.y + 60, 150, 16), t.sobre_variante_superficie), 0);
        // El error vacío: otra vez la ayuda.
        i.arbol.poner(campo, atr::ERROR, Valor::Texto("".into()));
        pintar(&mut i, &mut px);
        assert_eq!(en(&px, r.x, r.y + 28), t.contorno);
        assert!(cuenta(&px, Rect::new(r.x + 16, r.y + 60, 150, 16), t.sobre_variante_superficie) > 10);
    }

    #[test]
    fn con_un_contexto_de_antes() {
        // El contexto de una interfaz que ya no está (con su tema y su caché de letras) sirve para otra: mide y dibuja
        // igual que una nueva.
        let (mut vieja, _) = ventana();
        vieja.colocar(Rect::new(0, 0, 400, 200));
        let mut px = vec![0u32; 400 * 200];
        vieja.dibujar(&mut Lienzo::new(&mut px, 400, 200, 400));
        let ctx = vieja.ctx;
        let (mut nueva, _) = ventana();
        let (arbol, raiz) = (core::mem::replace(&mut nueva.arbol, Arbol::new()), core::mem::replace(&mut nueva.raiz, Hijo::Fila(Vec::new())));
        let mut reusada = Interfaz::con_contexto(arbol, raiz, ctx);
        assert_eq!(reusada.medida(), ventana().0.medida());
        assert_eq!(reusada.ctx.tema, Tema::CLARO);
        let mut px2 = vec![0u32; 400 * 200];
        reusada.colocar(Rect::new(0, 0, 400, 200));
        reusada.dibujar(&mut Lienzo::new(&mut px2, 400, 200, 400));
        assert_eq!(px, px2);
    }

    #[test]
    fn una_ventana_que_responde() {
        let (mut i, [texto, desl, casilla, _cancelar, aceptar]) = ventana();
        let m = i.medida();
        // 16 de margen arriba y abajo, el texto (body large: línea de 24), la fila del deslizador (44) y la de los
        // botones (40), con 8 entre cada cosa.
        assert_eq!(m.min.1, 32 + 24 + 8 + 44 + 8 + 40, "{m:?}");
        assert!(m.min.0 >= 200 && m.max.1 >= m.min.1, "{m:?}");
        let (w, h) = (400, 200);
        i.colocar(Rect::new(0, 0, w, h));
        let mut px = vec![0u32; (w * h) as usize];
        let pintar = |i: &mut Interfaz, px: &mut [u32]| {
            let mut l = Lienzo::new(px, w, h, w as usize);
            i.dibujar(&mut l);
        };
        pintar(&mut i, &mut px);
        let en = |px: &[u32], (x, y): (i32, i32)| px[(y * w + x) as usize];
        // El fondo es la superficie; un botón, del primario cerca de su borde izquierdo (donde no hay letras).
        assert_eq!(en(&px, (2, 2)), 0xfffe_f7ff);
        let ra = i.sitios[&aceptar];
        assert_eq!(en(&px, (ra.x + 22, ra.y + ra.h / 2)), 0xff67_50a4);
        // Los dos botones de la fila, del mismo ancho y uno al lado del otro.
        assert!(ra.w > 60 && ra.h == 40);

        // Encima del botón: su capa lo aclara.
        let antes = en(&px, (ra.x + 22, ra.y + ra.h / 2));
        assert!(i.raton(ra.x + 22, ra.y + 20, false));
        pintar(&mut i, &mut px);
        assert_ne!(en(&px, (ra.x + 22, ra.y + ra.h / 2)), antes);

        // Clic en Aceptar: el texto lo dice.
        let c = centro(&i, aceptar);
        clic(&mut i, c);
        assert_eq!(i.arbol.leer(texto, atr::TEXTO), Some(&Valor::Texto("Aceptado".into())));

        // La casilla desactiva Aceptar: un clic ya no hace nada, y se ve apagado.
        let c = centro(&i, casilla);
        clic(&mut i, c);
        assert_eq!(i.arbol.leer(casilla, atr::VALOR), Some(&Valor::Bool(true)));
        assert_eq!(i.arbol.leer(aceptar, atr::DESACTIVADO), Some(&Valor::Bool(true)));
        i.arbol.poner(texto, atr::TEXTO, Valor::Texto("otra cosa".into()));
        let c = centro(&i, aceptar);
        clic(&mut i, c);
        assert_eq!(i.arbol.leer(texto, atr::TEXTO), Some(&Valor::Texto("otra cosa".into())));
        pintar(&mut i, &mut px);
        assert_ne!(en(&px, (ra.x + 22, ra.y + ra.h / 2)), 0xff67_50a4);

        // Arrastrar el deslizador hasta su principio: 0, y el texto lo dice.
        let rd = i.sitios[&desl];
        i.raton(rd.x + rd.w / 2, rd.y + 20, true);
        i.raton(rd.x - 50, rd.y + 20, true);
        i.raton(rd.x - 50, rd.y + 20, false);
        assert_eq!(i.arbol.leer(desl, atr::VALOR), Some(&Valor::Int(0)));
        assert_eq!(i.arbol.leer(texto, atr::TEXTO), Some(&Valor::Texto("Volumen: 0".into())));
        // Y hasta tres cuartos de su carril (el centro del agarre va de 2 a 2 del borde): 75.
        i.raton(rd.x + 2 + (rd.w - 4) * 3 / 4, rd.y + 20, true);
        i.raton(rd.x + 2 + (rd.w - 4) * 3 / 4, rd.y + 20, false);
        assert_eq!(i.arbol.leer(desl, atr::VALOR), Some(&Valor::Int(75)));
        // Pulsar fuera y soltar dentro no es un clic.
        i.raton(1, 1, true);
        let rc = i.sitios[&casilla];
        i.raton(rc.x + 20, rc.y + 20, false);
        assert_eq!(i.arbol.leer(casilla, atr::VALOR), Some(&Valor::Bool(true)));
    }
}

/// Los pasos de un `wl_pointer.axis` (eje vertical, en 24.8): 15 por paso, como libinput; menos de un paso cuenta uno.
pub fn pasos_rueda(valor: u32) -> i32 {
    let v = valor as i32;
    if v.abs() >= 15 * 256 { v / (15 * 256) } else { v.signum() }
}

#[cfg(test)]
mod pruebas_ocultar {
    extern crate std;
    use super::*;
    use alloc::vec;

    /// `Hijo::Minimo`: la columna de la derecha mide lo mismo con su objeto ancho a la vista que oculto, y la lista de
    /// la izquierda no cambia de ancho (la ficha de Hangar).
    #[test]
    fn minimo_aunque_este_oculto() {
        let mut a = Arbol::new();
        let lista = a.crear(Lista, &[(atr::OPCIONES, Valor::Texto("uno|dos".into())), (atr::ELASTICO, Valor::Bool(true))]);
        let corto = a.crear(Texto, &[(atr::TEXTO, Valor::Texto("x".into()))]);
        let ancho = a.crear(Texto, &[(atr::TEXTO, Valor::Texto("un texto bastante largo que pide su sitio".into()))]);
        let raiz = Hijo::Fila(vec![
            Hijo::Obj(lista),
            Hijo::Minimo(ancho, alloc::boxed::Box::new(Hijo::Columna(vec![Hijo::Obj(corto), Hijo::Obj(ancho)]))),
        ]);
        let mut i = Interfaz::new(a, raiz, Tema::CLARO);
        i.colocar(Rect::new(0, 0, 800, 300));
        let w = i.sitios[&lista].w;
        i.arbol.poner(ancho, atr::OCULTO, Valor::Bool(true));
        i.colocar(Rect::new(0, 0, 800, 300));
        assert!(!i.sitios.contains_key(&ancho));
        assert_eq!(i.sitios[&lista].w, w, "la lista no cambia de ancho");
        assert!(i.sitios[&corto].x > i.sitios[&lista].x + i.sitios[&lista].w);
    }

    /// Lo oculto (`atr::OCULTO`) no se coloca ni ocupa sitio, y vuelve al enseñarlo; un grupo, por su marca.
    #[test]
    fn ocultar_objetos_y_grupos() {
        let mut a = Arbol::new();
        let t1 = a.crear(Texto, &[(atr::TEXTO, Valor::Texto("uno".into()))]);
        let marca = a.crear(Marca, &[]);
        let b1 = a.crear(Boton, &[(atr::TEXTO, Valor::Texto("A".into()))]);
        let b2 = a.crear(Boton, &[(atr::TEXTO, Valor::Texto("B".into()))]);
        let t2 = a.crear(Texto, &[(atr::TEXTO, Valor::Texto("dos".into()))]);
        let raiz = Hijo::Columna(vec![Hijo::Obj(t1), Hijo::Fila(vec![Hijo::Obj(marca), Hijo::Obj(b1), Hijo::Obj(b2)]), Hijo::Obj(t2)]);
        let mut i = Interfaz::new(a, raiz, Tema::CLARO);
        i.colocar(Rect::new(0, 0, 300, 300));
        assert!(!i.sitios.contains_key(&marca), "la marca no se coloca");
        let y2 = i.sitios[&t2].y;
        // el texto de arriba, oculto: lo demás sube
        i.arbol.poner(t1, atr::OCULTO, Valor::Bool(true));
        i.colocar(Rect::new(0, 0, 300, 300));
        assert!(!i.sitios.contains_key(&t1));
        assert!(i.sitios[&t2].y < y2);
        // el grupo de botones, oculto por su marca
        i.arbol.poner(marca, atr::OCULTO, Valor::Bool(true));
        i.colocar(Rect::new(0, 0, 300, 300));
        assert!(!i.sitios.contains_key(&b1) && !i.sitios.contains_key(&b2));
        // y otra vez a la vista
        i.arbol.poner(t1, atr::OCULTO, Valor::Bool(false));
        i.arbol.poner(marca, atr::OCULTO, Valor::Bool(false));
        i.colocar(Rect::new(0, 0, 300, 300));
        assert_eq!(i.sitios[&t2].y, y2);
        assert!(i.sitios.contains_key(&b1));
    }
}

#[cfg(test)]
mod pruebas_cambios {
    extern crate std;
    use super::*;
    use alloc::vec;

    /// Repintar solo lo que cambió (`dibujar_cambios`) deja la ventana igual, píxel a píxel, que dibujarla entera, paso a
    /// paso: el ratón por encima de todo, clics, el desplegable abierto y cerrado, el foco con el tabulador, textos que
    /// cambian, la rueda en una lista, la zona de dibujo pintada otra vez y los menús de la fila. Y lo repintado es
    /// poco cuando cambia poco.
    #[test]
    fn repintar_solo_lo_cambiado_es_como_dibujarlo_todo() {
        let mut a = Arbol::new();
        let texto = a.crear(Texto, &[(atr::TEXTO, Valor::Texto("Volumen: 50".into()))]);
        let desl = a.crear(Deslizador, &[(atr::VALOR, Valor::Int(50))]);
        let casilla = a.crear(Casilla, &[(atr::VALOR, Valor::Bool(false)), (atr::ETIQUETA, Valor::Texto("Casilla".into()))]);
        let campo = a.crear(Campo, &[(atr::TEXTO, Valor::Texto("DashOS".into())), (atr::ETIQUETA, Valor::Texto("Nombre".into()))]);
        let ciclo = a.crear(Ciclo, &[(atr::OPCIONES, Valor::Texto("Uno|Dos|Tres".into())), (atr::VALOR, Valor::Int(0))]);
        let lista = a.crear(Lista, &[(atr::OPCIONES, Valor::Texto("a|b|c|d|e|f|g|h|i|j|k|l|m|n|o|p".into())), (atr::FILAS, Valor::Int(4))]);
        let zona = crate::zona::Zona::new(120, 60);
        let pintura = zona.estado.clone();
        let z = a.crear(zona, &[]);
        let cancelar = a.crear(Boton, &[(atr::TEXTO, Valor::Texto("Cancelar".into())), (atr::ESTILO, Valor::Int(2))]);
        let aceptar = a.crear(Boton, &[(atr::TEXTO, Valor::Texto("Aceptar".into()))]);
        a.notificar(desl, atr::VALOR, crate::objetos::Cuando::Siempre, texto, atr::TEXTO, crate::objetos::Que::Formato("Volumen: {}".into()));
        let raiz = Hijo::Columna(vec![
            Hijo::Obj(texto),
            Hijo::Fila(vec![Hijo::Obj(desl), Hijo::Obj(casilla)]),
            Hijo::Obj(campo),
            Hijo::Obj(ciclo),
            Hijo::Fila(vec![Hijo::Obj(lista), Hijo::Obj(z)]),
            Hijo::Fila(vec![Hijo::Obj(cancelar), Hijo::Obj(aceptar)]),
        ]);
        let mut i = Interfaz::new(a, raiz, Tema::CLARO);
        i.esquinas = 16;
        i.poner_menus(crate::menus::Datos::leer(b"menus 1\nM\tProyecto\nE\t1\tNuevo\tCtrl+N\nM\tVer\nE\t3\tRejilla\t\tc\n").unwrap());
        let (w, h) = (480, 560);
        i.colocar(Rect::new(0, 0, w, h));
        let mut parcial = vec![0u32; (w * h) as usize];
        let mut entero = vec![0u32; (w * h) as usize];
        let comparar = |i: &mut Interfaz, parcial: &mut [u32], entero: &mut [u32], paso: &str| -> i64 {
            let rects = i.dibujar_cambios(&mut Lienzo::new(parcial, w, h, w as usize));
            i.dibujar(&mut Lienzo::new(entero, w, h, w as usize));
            if let Some(k) = (0..parcial.len()).find(|&k| parcial[k] != entero[k]) {
                panic!("{paso}: distinto en ({}, {}): {:08x} en vez de {:08x} (repintado: {rects:?})", k as i32 % w, k as i32 / w, parcial[k], entero[k]);
            }
            rects.iter().map(|r| r.w as i64 * r.h as i64).sum()
        };
        let centro = |i: &Interfaz, o: Obj| {
            let r = i.sitios[&o];
            (r.x + r.w / 2, r.y + r.h / 2)
        };
        assert_eq!(comparar(&mut i, &mut parcial, &mut entero, "el primero"), (w * h) as i64);
        assert_eq!(comparar(&mut i, &mut parcial, &mut entero, "sin cambios"), crate::menus::FILA as i64 * w as i64, "sin cambios, solo la fila de menús");
        // El ratón por encima de cada cosa, y por la fila de menús.
        for o in [texto, desl, casilla, campo, ciclo, lista, z, cancelar, aceptar] {
            let (x, y) = centro(&i, o);
            i.raton(x, y, false);
            let n = comparar(&mut i, &mut parcial, &mut entero, "encima");
            assert!(n < (w * h) as i64 * 3 / 4, "encima de {o}: se repintó casi todo ({n})");
        }
        let t = i.menus.as_ref().unwrap().sitio_titulo(1).unwrap();
        i.raton(t.x + 4, t.y + 4, false);
        comparar(&mut i, &mut parcial, &mut entero, "encima de un menú");
        // Clics: la casilla, el deslizador (cambia el texto), un botón.
        for o in [casilla, desl, aceptar] {
            let (x, y) = centro(&i, o);
            i.raton(x, y, true);
            comparar(&mut i, &mut parcial, &mut entero, "pulsado");
            i.raton(x, y, false);
            comparar(&mut i, &mut parcial, &mut entero, "soltado");
        }
        // El desplegable: abierto, encima de una opción, cerrado con otra elegida.
        let (x, y) = centro(&i, ciclo);
        i.raton(x, y, true);
        i.raton(x, y, false);
        comparar(&mut i, &mut parcial, &mut entero, "desplegable abierto");
        i.tecla(108, true);
        i.tecla(108, false);
        comparar(&mut i, &mut parcial, &mut entero, "abajo en el desplegable");
        i.tecla(28, true);
        i.tecla(28, false);
        comparar(&mut i, &mut parcial, &mut entero, "desplegable cerrado");
        // Un menú de la fila, abierto y cerrado.
        let t = i.menus.as_ref().unwrap().sitio_titulo(0).unwrap();
        i.raton(t.x + 4, t.y + 4, true);
        i.raton(t.x + 4, t.y + 4, false);
        comparar(&mut i, &mut parcial, &mut entero, "menú abierto");
        i.tecla(1, true);
        i.tecla(1, false);
        comparar(&mut i, &mut parcial, &mut entero, "menú cerrado");
        // El foco con el tabulador, y escribir en el campo.
        for _ in 0..4 {
            i.tecla(15, true);
            i.tecla(15, false);
            comparar(&mut i, &mut parcial, &mut entero, "tabulador");
        }
        let (x, y) = centro(&i, campo);
        i.raton(x, y, true);
        i.raton(x, y, false);
        for codigo in [30, 31, 14] {
            i.tecla(codigo, true);
            i.tecla(codigo, false);
            comparar(&mut i, &mut parcial, &mut entero, "escribir");
        }
        // La rueda en la lista; un texto puesto por el programa.
        let (x, y) = centro(&i, lista);
        i.rueda(x, y, 2);
        comparar(&mut i, &mut parcial, &mut entero, "rueda");
        i.arbol.poner(texto, atr::TEXTO, Valor::Texto("Otro texto más largo".into()));
        let n = comparar(&mut i, &mut parcial, &mut entero, "texto");
        assert!(n < (w * h) as i64 / 2, "un texto: se repintó casi todo ({n})");
        // La zona pintada por el programa y enseñada; el puntero que se mueve encima no la repinta.
        {
            let mut e = pintura.borrow_mut();
            let (px, _, _) = e.a_medida();
            for (k, p) in px.iter_mut().enumerate() {
                *p = 0xff00_0000 | (k as u32).wrapping_mul(2654435761) >> 8;
            }
        }
        let v = i.arbol.leer(z, atr::VERSION).map_or(0, Valor::int) + 1;
        i.arbol.poner(z, atr::VERSION, Valor::Int(v));
        comparar(&mut i, &mut parcial, &mut entero, "zona");
        let (x, y) = centro(&i, z);
        i.raton(x + 3, y + 1, false);
        comparar(&mut i, &mut parcial, &mut entero, "puntero que llega a la zona");
        i.raton(x + 5, y + 2, false);
        assert_eq!(comparar(&mut i, &mut parcial, &mut entero, "puntero en la zona"), crate::menus::FILA as i64 * w as i64);
        // El tema oscuro: todo.
        i.ctx.tema = Tema::OSCURO;
        assert_eq!(comparar(&mut i, &mut parcial, &mut entero, "tema"), (w * h) as i64);
    }
}

/// S55: los grupos que se desplazan, con marco, los flujos, el texto que se parte y las listas que crecen, en una
/// interfaz entera.
#[cfg(test)]
mod pruebas_s55 {
    extern crate std;
    use super::*;
    use crate::cajas::{Desplazable, Recuadro, VISTA_ALTO};
    use alloc::boxed::Box;
    use alloc::vec;

    fn dibuja(i: &mut Interfaz, w: i32, h: i32) {
        let mut px = vec![0u32; (w * h) as usize];
        let mut l = Lienzo::new(&mut px, w, h, w as usize);
        i.dibujar(&mut l);
    }

    /// Veinte botones en columna dentro de un grupo que se desplaza, y un botón fuera, debajo.
    fn columna_larga() -> (Interfaz, Obj, Vec<Obj>, Obj) {
        let mut a = Arbol::new();
        let d = a.crear(Desplazable, &[]);
        let botones: Vec<Obj> = (0..20).map(|k| a.crear(Boton, &[(atr::TEXTO, Valor::Texto(alloc::format!("Botón {k}")))])).collect();
        let fuera = a.crear(Boton, &[(atr::TEXTO, Valor::Texto("Cerrar".into()))]);
        let raiz = Hijo::Columna(vec![Hijo::Desplazar(d, Box::new(Hijo::Columna(botones.iter().map(|&b| Hijo::Obj(b)).collect()))), Hijo::Obj(fuera)]);
        (Interfaz::new(a, raiz, Tema::CLARO), d, botones, fuera)
    }

    #[test]
    fn desplazar_con_la_rueda_la_barra_y_el_foco() {
        let (mut i, d, botones, fuera) = columna_larga();
        // La ventana puede ser mucho más baja que los 20 botones.
        let m = i.medida();
        assert!(m.min.1 < 300, "pide {} de alto", m.min.1);
        // Con `MINIMO`, pide eso a lo alto (y no más que lo de dentro).
        i.arbol.poner(d, atr::MINIMO, Valor::Int(250));
        assert_eq!(i.medida().min.1, m.min.1 - grupos::MIN_VISTA + 250);
        i.arbol.poner(d, atr::MINIMO, Valor::Int(grupos::MIN_VISTA as i64));
        i.colocar(Rect::new(0, 0, 300, 300));
        dibuja(&mut i, 300, 300);
        let vista = i.sitios[&d];
        // El botón de fuera se ve entero debajo del grupo; los de dentro no pasan de la vista.
        assert!(i.sitios[&fuera].y >= vista.y + vista.h);
        let ultimo = *botones.last().unwrap();
        assert!(i.sitios[&ultimo].y > vista.y + vista.h);
        assert!(i.recortes[&ultimo].cruce(i.sitios[&ultimo]).vacio());
        // Un clic donde caería un botón que no se ve no lo pulsa (está tapado por lo de fuera de la vista).
        let r = i.sitios[&ultimo];
        assert_eq!(i.bajo(r.x + 5, r.y + 5), if i.sitios[&fuera].contiene(r.x + 5, r.y + 5) { Some(fuera) } else { None });
        // La rueda sobre el grupo lo baja; los botones suben.
        let y0 = i.sitios[&botones[5]].y;
        assert!(i.rueda(vista.x + 10, vista.y + 10, 2));
        assert!(i.sitios[&botones[5]].y < y0);
        assert!(i.arbol.leer(d, atr::DESPLAZADO).unwrap().int() > 0);
        // Hasta el final y no más: el último botón, abajo del todo de la vista.
        for _ in 0..50 {
            i.rueda(vista.x + 10, vista.y + 10, 5);
        }
        let vh = i.arbol.leer(d, VISTA_ALTO).unwrap().int() as i32;
        let r = i.sitios[&ultimo];
        assert_eq!(r.y + r.h, vista.y + vh);
        // Arrastrar la barra arriba del todo vuelve al principio.
        let barra = (vista.x + vista.w - grupos::BARRA / 2, vista.y + 2);
        assert_eq!(i.bajo(barra.0, barra.1), Some(d));
        i.raton(barra.0, vista.y + vh - 5, true);
        i.raton(barra.0, vista.y, true);
        i.raton(barra.0, vista.y, false);
        assert_eq!(i.arbol.leer(d, atr::DESPLAZADO).unwrap().int(), 0);
        // Tab hasta el botón 15: el grupo lo trae a la vista.
        for _ in 0..16 {
            i.tecla(15, true);
            i.tecla(15, false);
        }
        assert_eq!(i.foco, Some(botones[15]));
        let r = i.sitios[&botones[15]];
        assert!(r.y >= vista.y && r.y + r.h <= vista.y + vh, "el foco no se ve: {r:?} en {vista:?}");
        dibuja(&mut i, 300, 300);
    }

    #[test]
    fn un_texto_que_se_parte() {
        let mut a = Arbol::new();
        let t = a.crear(Texto, &[(atr::TEXTO, Valor::Texto("Una explicación bastante larga que no cabe en una sola línea de una ventana estrecha".into())), (atr::PARTIR, Valor::Bool(true))]);
        let b = a.crear(Boton, &[(atr::TEXTO, Valor::Texto("Debajo".into()))]);
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(t), Hijo::Obj(b)]), Tema::CLARO);
        i.colocar(Rect::new(0, 0, 900, 400));
        let una = i.sitios[&t].h;
        i.colocar(Rect::new(0, 0, 200, 400));
        let varias = i.sitios[&t];
        assert!(varias.h >= 3 * una, "{} líneas", varias.h / una);
        assert!(varias.w <= 200);
        // Lo de debajo, debajo de todas sus líneas; y pide poco ancho.
        assert!(i.sitios[&b].y >= varias.y + varias.h);
        assert!(i.medida().min.0 < 200);
        dibuja(&mut i, 200, 400);
    }

    #[test]
    fn una_barra_de_botones_que_baja_de_linea() {
        let mut a = Arbol::new();
        let bs: Vec<Obj> = ["Cancelar", "Usar", "Guardar", "Cerrar"].iter().map(|t| a.crear(Boton, &[(atr::TEXTO, Valor::Texto((*t).into()))])).collect();
        let texto = a.crear(Texto, &[(atr::TEXTO, Valor::Texto("Arriba".into()))]);
        let raiz = Hijo::Columna(vec![Hijo::Obj(texto), Hijo::Flujo { al_final: true, hijos: bs.iter().map(|&b| Hijo::Obj(b)).collect() }]);
        let mut i = Interfaz::new(a, raiz, Tema::CLARO);
        i.colocar(Rect::new(0, 0, 1000, 300));
        // Ancha: una línea, pegada a la derecha.
        assert!(bs.iter().all(|b| i.sitios[b].y == i.sitios[&bs[0]].y));
        assert_eq!(i.sitios[&bs[3]].x + i.sitios[&bs[3]].w, 1000 - i.margen);
        // Estrecha: baja de línea, nada encima de nada, y lo mínimo es el botón más ancho.
        let w = i.medida().min.0;
        i.colocar(Rect::new(0, 0, w, 600));
        assert!(i.sitios[&bs[3]].y > i.sitios[&bs[0]].y);
        let rs: Vec<Rect> = bs.iter().map(|b| i.sitios[b]).collect();
        for a in 0..4 {
            assert!(rs[a].x >= 0 && rs[a].x + rs[a].w <= w);
            for b in a + 1..4 {
                assert!(rs[a].cruce(rs[b]).vacio());
            }
        }
    }

    #[test]
    fn un_recuadro_y_una_lista_que_crece() {
        let mut a = Arbol::new();
        let marco = a.crear(Recuadro, &[(atr::TEXTO, Valor::Texto("Mosaicos".into()))]);
        let opciones: Vec<alloc::string::String> = (0..30).map(|k| alloc::format!("Fila {k}")).collect();
        let lista = a.crear(Lista, &[(atr::OPCIONES, Valor::Texto(opciones.join("|"))), (atr::FILAS, Valor::Int(3)), (atr::CRECE, Valor::Bool(true)), (atr::VALOR, Valor::Int(-1))]);
        let quitar = a.crear(Boton, &[(atr::TEXTO, Valor::Texto("Quitar".into()))]);
        let raiz = Hijo::Recuadro(marco, Box::new(Hijo::Columna(vec![Hijo::Obj(lista), Hijo::Flujo { al_final: true, hijos: vec![Hijo::Obj(quitar)] }])));
        let mut i = Interfaz::new(a, raiz, Tema::CLARO);
        i.colocar(Rect::new(0, 0, 400, 300));
        let pocas = i.arbol.leer(lista, atr::VISIBLES).unwrap().int();
        i.colocar(Rect::new(0, 0, 400, 800));
        let muchas = i.arbol.leer(lista, atr::VISIBLES).unwrap().int();
        assert!(muchas > pocas && pocas >= 3, "{pocas} y {muchas}");
        // El marco rodea la lista y el botón; un clic en una fila la elige (el marco no tapa).
        let (rm, rl) = (i.sitios[&marco], i.sitios[&lista]);
        assert!(rl.x > rm.x && rl.y > rm.y && i.sitios[&quitar].y + i.sitios[&quitar].h < rm.y + rm.h);
        i.raton(rl.x + 30, rl.y + 5, true);
        i.raton(rl.x + 30, rl.y + 5, false);
        assert_eq!(i.arbol.leer(lista, atr::VALOR).unwrap().int(), 0);
        // La rueda baja la lista hasta su final (lo que se ve), no más.
        for _ in 0..40 {
            i.rueda(rl.x + 30, rl.y + 5, 3);
        }
        assert_eq!(i.arbol.leer(lista, atr::PRIMERA).unwrap().int(), 30 - muchas);
        // Su barra: arrastrar arriba vuelve al principio sin cambiar la elegida.
        i.raton(rl.x + rl.w - 6, rl.y + 2, true);
        i.raton(rl.x + rl.w - 6, rl.y + 2, false);
        assert_eq!(i.arbol.leer(lista, atr::PRIMERA).unwrap().int(), 0);
        assert_eq!(i.arbol.leer(lista, atr::VALOR).unwrap().int(), 0);
        dibuja(&mut i, 400, 800);
    }

    #[test]
    fn una_lista_vacia_y_una_elastica() {
        let mut a = Arbol::new();
        let vacia = a.crear(Lista, &[(atr::OPCIONES, Valor::Texto(alloc::string::String::new())), (atr::VACIA, Valor::Texto("Nada que enseñar".into())), (atr::FILAS, Valor::Int(2))]);
        let larga = "Una fila con un texto larguísimo que en una ventana estrecha no cabe entero de ninguna manera";
        let elastica = a.crear(Lista, &[(atr::OPCIONES, Valor::Texto(larga.into())), (atr::ELASTICO, Valor::Bool(true)), (atr::FILAS, Valor::Int(1))]);
        let mut i = Interfaz::new(a, Hijo::Columna(vec![Hijo::Obj(vacia), Hijo::Obj(elastica)]), Tema::CLARO);
        assert!(i.medida().min.0 <= ANCHO_ELASTICO + 2 * i.margen);
        i.colocar(Rect::new(0, 0, 300, 300));
        // Un clic en la vacía no elige nada.
        let r = i.sitios[&vacia];
        i.raton(r.x + 20, r.y + 10, true);
        i.raton(r.x + 20, r.y + 10, false);
        assert!(i.arbol.leer(vacia, atr::VALOR).map_or(-1, Valor::int) < 0);
        dibuja(&mut i, 300, 300);
        // Cortar con puntos: cabe en lo que se pide.
        let corto = cortar_con_puntos(&mut i.ctx.regular, larga, 16, 120);
        assert!(i.ctx.regular.medir(&corto, 16).ancho <= 120 && corto.len() < larga.len());
        assert_eq!(cortar_con_puntos(&mut i.ctx.regular, "corto", 16, 300), "corto");
    }
}
