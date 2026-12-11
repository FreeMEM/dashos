//! La letra de DashOS en las ventanas Amiga ampliadas (rama `amiga-integrada`, a pedido del usuario: "no me gusta cómo
//! se ven las fuentes"). Con el aspecto "como DashOS", lo que escriben nuestras bibliotecas (las etiquetas y los textos
//! de GadTools, los menús, los EasyRequest y el título de intuition) se ve con la letra del kit (Roboto) a la
//! resolución de la pantalla, no con topaz ampliada.
//!
//! Cómo, sin que el programa se entere:
//!
//! - Intuition sigue pintando topaz/8 a 1x en el lienzo de la ventana: es lo que lee el programa con `ReadPixel` y lo que
//!   se ve si algo sale mal. Además apunta en el lienzo un **texto nítido** por cada texto que pinta: su hueco (lo que
//!   ocupa la topaz), lo que había debajo antes de pintar las letras (`antes`) y lo que quedó después (`despues`).
//! - Quien manda la ventana al compositor amplía el lienzo como siempre y, para cada texto nítido cuyo hueco sigue
//!   igual que `despues` (nadie lo ha tocado desde entonces), amplía `antes` en su lugar (el fondo sin las letras de
//!   topaz) y escribe encima el texto con la letra de DashOS, ya al tamaño de la pantalla (`componer`).
//! - Si el programa pinta encima (un `RectFill`, un `Text`, un menú que tapa la etiqueta), el hueco ya no es `despues` y
//!   sale tal cual, con la topaz que haya. Si vuelve lo de antes (el menú se cierra), vuelve la letra de DashOS.
//!
//! El texto se encaja en su hueco: la letra mide 7/8 del alto del hueco (14 px a 2x), centrada en vertical; si no cabe
//! a lo ancho, se reduce hasta 3/4 y después se recorta con "…". Nunca se sale del hueco: se pinta en un búfer del
//! tamaño del hueco. Los campos de texto (`Estilo::Celdas`) van letra a letra, cada una centrada en su celda de topaz
//! con la letra de ancho fijo: así el cursor y los clics caen en la misma letra que en topaz.
//!
//! A 1x no se hace nada: el hueco mide 8 píxeles de alto y Roboto a ese tamaño (unos 6 de mayúscula) se lee peor que
//! topaz, que está dibujada para eso.

use alloc::string::String;
use alloc::vec::Vec;

use crate::lienzo::Rect;

/// Cuántos textos nítidos guarda un lienzo como mucho: al pasar, se quitan primero los que ya no valen y después los
/// más viejos.
pub const MAX_TEXTOS: usize = 512;
/// El texto más largo que se apunta (el resto se queda en topaz).
pub const MAX_LETRAS: usize = 256;

/// Dónde va el texto dentro de su hueco cuando la letra de DashOS es más estrecha que topaz (casi siempre).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alinea {
    Izquierda,
    Centro,
    Derecha,
    /// A la izquierda, sin encoger la letra ni poner "…": lo que no cabe se corta. El texto de un programa (`Text()`),
    /// que lo midió en topaz y lo recorta como ella.
    Recorte,
}

/// Con qué letra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estilo {
    /// Roboto normal.
    Normal,
    /// Roboto Medium: las etiquetas de los botones (Material 3, "label large").
    Grueso,
    /// Roboto Mono, una letra en cada celda de topaz: los campos de texto.
    Celdas,
}

/// Un texto que pintó una biblioteca nuestra, para volverlo a escribir con la letra de DashOS al ampliar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextoNitido {
    /// El hueco en el lienzo (1x), los dos extremos incluidos.
    pub r: Rect,
    /// El texto, en Latin-1 (como lo tiene el programa).
    pub texto: Vec<u8>,
    /// El color de la letra (ARGB).
    pub color: u32,
    pub alinea: Alinea,
    pub estilo: Estilo,
    /// El hueco antes de pintar las letras de topaz y después (fila a fila, `r.ancho()` x `r.alto()`).
    pub antes: Vec<u32>,
    pub despues: Vec<u32>,
    /// El cursor de un campo de texto (`Estilo::Celdas`): delante de qué letra y de qué color. Se pinta con la letra
    /// de DashOS, en su sitio (a 1x va en topaz, en la celda).
    pub cursor: Option<(usize, u32)>,
    /// Filas del hueco por debajo del texto, que no cuentan para el tamaño de la letra: la de debajo de un texto
    /// escrito en trozos (reqtools subraya ahí la letra de su tecla rápida, fuera del alto de topaz). Así se ve que la
    /// raya cambió y va bajo su letra, no donde la dejó topaz.
    pub abajo: u32,
}

impl TextoNitido {
    /// Si el hueco de `pix` (`ancho` x `alto`) sigue como quedó al pintarlo (o solo con un subrayado: `comparar`).
    pub fn vale(&self, pix: &[u32], ancho: u32, alto: u32) -> bool {
        self.comparar(pix, ancho, alto).is_some()
    }

    /// Cómo está el hueco en `pix`: como quedó (`Some(None)`), con algo encima que se sabe repetir con la letra nueva
    /// (`Some(Some(..))`, ver `Encima`), o cambiado (`None`).
    pub fn comparar(&self, pix: &[u32], ancho: u32, alto: u32) -> Option<Option<Encima>> {
        let r = self.r;
        if r.vacio() || r.x0 < 0 || r.y0 < 0 || r.x1 >= ancho as i32 || r.y1 >= alto as i32 {
            return None;
        }
        let (an, w, h) = (ancho as usize, r.ancho() as usize, r.alto() as usize);
        if self.despues.len() != w * h || pix.len() < an * alto as usize {
            return None;
        }
        // Lo cambiado: la tinta de la letra que cambia de color (toda al mismo) y lo demás (todo de otro color).
        let tinta = self.color | 0xFF00_0000;
        let (mut nuevo_color, mut color) = (None, None);
        let mut puntos: Vec<(u16, u16)> = Vec::new();
        for f in 0..h {
            let i = (r.y0 as usize + f) * an + r.x0 as usize;
            for (x, (a, b)) in pix[i..i + w].iter().zip(&self.despues[f * w..(f + 1) * w]).enumerate() {
                let (a, b) = (a | 0xFF00_0000, b | 0xFF00_0000);
                if a == b {
                    continue;
                }
                if self.estilo == Estilo::Celdas {
                    return None;
                }
                let grupo = if b == tinta { &mut nuevo_color } else { &mut color };
                match *grupo {
                    None => *grupo = Some(a),
                    Some(c) if c == a => {}
                    Some(_) => return None,
                }
                if b != tinta {
                    if puntos.len() * 2 >= w * h {
                        return None;
                    }
                    puntos.push((x as u16, f as u16));
                }
            }
        }
        let mut encima = Encima { color: nuevo_color, raya: None, trama: None };
        let Some(color) = color else {
            return Some(nuevo_color.map(|_| encima));
        };
        let y = puntos[0].1 as usize;
        if puntos.iter().all(|p| p.1 as usize == y) && y * 2 >= h {
            // Una raya: entera, con lo que ya era de su color a los lados (la letra de topaz que pisa).
            let fila = &pix[(r.y0 as usize + y) * an + r.x0 as usize..][..w];
            let (mut x0, mut x1) = (puntos[0].0 as usize, puntos[puntos.len() - 1].0 as usize);
            while x0 > 0 && fila[x0 - 1] | 0xFF00_0000 == color {
                x0 -= 1;
            }
            while x1 + 1 < w && fila[x1 + 1] | 0xFF00_0000 == color {
                x1 += 1;
            }
            encima.raya = Some(Raya { x0: x0 as i32, x1: x1 as i32, y: y as i32, color });
            return Some(Some(encima));
        }
        // Puntos sueltos (ninguno al lado de otro en su fila) en tres filas o más: una trama.
        let filas = puntos.windows(2).filter(|p| p[0].1 != p[1].1).count() + 1;
        if filas >= 3 && puntos.windows(2).all(|p| p[0].1 != p[1].1 || p[1].0 > p[0].0 + 1) {
            encima.trama = Some((color, puntos));
            return Some(Some(encima));
        }
        None
    }

    /// El texto en caracteres: Latin-1 tal cual; los de control, como espacios.
    pub fn caracteres(&self) -> String {
        self.texto.iter().map(|&b| if b < 32 || (127..160).contains(&b) { ' ' } else { b as char }).collect()
    }
}

/// Un subrayado en el hueco de un texto (columnas `x0..=x1` y fila `y`, desde su esquina), y su color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Raya {
    pub x0: i32,
    pub x1: i32,
    pub y: i32,
    pub color: u32,
}

/// Lo que un programa cambia de un texto tras pintarlo y la letra nueva repite (`TextoNitido::comparar`). Un botón
/// de MUI: el subrayado de su tecla rápida, y desactivado, la letra de otro color.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Encima {
    /// La letra, de otro color (el programa repintó su tinta).
    pub color: Option<u32>,
    /// Un subrayado: va bajo la letra que subrayaba en topaz (la raya mide lo que una letra suya), ahora en su sitio.
    pub raya: Option<Raya>,
    /// Una trama de puntos (de su color, desde la esquina del hueco): igual, sobre la letra.
    pub trama: Option<(u32, Vec<(u16, u16)>)>,
}

/// La letra de DashOS: la pone quien amplía (la caja, con el kit). En píxeles de la pantalla.
pub trait Letras {
    /// Lo que mide `texto` a lo ancho a `tam` píxeles.
    fn ancho(&mut self, estilo: Estilo, texto: &str, tam: u32) -> i32;
    /// La altura de las mayúsculas y lo que baja por debajo de la línea base a `tam` píxeles.
    fn alturas(&mut self, estilo: Estilo, tam: u32) -> (i32, i32);
    /// Escribe `texto` en `px` (`ancho` x `alto`, ARGB opaco) con la línea base en `base`, desde `x`, mezclando con lo
    /// que hay. Lo que cae fuera de `px` no se pinta.
    #[allow(clippy::too_many_arguments)]
    fn escribir(&mut self, estilo: Estilo, px: &mut [u32], ancho: i32, alto: i32, x: i32, base: i32, texto: &str, tam: u32, color: u32);
    /// Si la letra tiene `c` (si no, sale "?": así la caché de letras no crece sin fin con textos raros).
    fn tiene(&mut self, _estilo: Estilo, _c: char) -> bool {
        true
    }
}

/// Cómo queda un texto en su hueco ampliado (`ancho` x `alto`): tamaño, el texto (quizá recortado) y dónde.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub tam: u32,
    pub texto: String,
    pub x: i32,
    pub base: i32,
}

/// El tamaño de letra para un hueco de `alto` píxeles: 7/8 (14 a 2x, 21 a 3x).
pub fn tam_para(alto: i32) -> u32 {
    (alto.max(0) as u32 * 7 / 8).max(1)
}

/// Encaja `texto` en un hueco de `ancho` x `alto`: reduce la letra hasta 3/4 si no cabe y después recorta con "…".
/// `None` si no hay sitio ni para la elipsis (o el hueco es de 0).
pub fn plan(l: &mut dyn Letras, estilo: Estilo, texto: &str, alinea: Alinea, ancho: i32, alto: i32) -> Option<Plan> {
    if ancho <= 0 || alto <= 0 || texto.is_empty() {
        return None;
    }
    let tam0 = tam_para(alto);
    let minimo = (tam0 * 3 / 4).max(1);
    let mut texto: String = texto.chars().map(|c| if l.tiene(estilo, c) { c } else { '?' }).collect();
    let mut tam = tam0;
    let mut w = l.ancho(estilo, &texto, tam);
    if alinea == Alinea::Recorte {
        let (sube, baja) = l.alturas(estilo, tam);
        return Some(Plan { tam, texto, x: 0, base: (alto - (sube + baja)) / 2 + sube });
    }
    while w > ancho && tam > minimo {
        tam -= 1;
        w = l.ancho(estilo, &texto, tam);
    }
    if w > ancho {
        let punto = if l.tiene(estilo, '…') { "…" } else { "..." };
        loop {
            texto.pop();
            let t = alloc::format!("{}{}", texto.trim_end(), punto);
            w = l.ancho(estilo, &t, tam);
            if w <= ancho {
                texto = t;
                break;
            }
            if texto.is_empty() {
                return None;
            }
        }
    }
    let (sube, baja) = l.alturas(estilo, tam);
    let base = (alto - (sube + baja)) / 2 + sube;
    let x = match alinea {
        Alinea::Izquierda | Alinea::Recorte => 0,
        Alinea::Centro => (ancho - w) / 2,
        Alinea::Derecha => ancho - w,
    };
    Some(Plan { tam, texto, x, base })
}

/// Escribe el texto `t` en `px` (su hueco ampliado `f` veces, ya con el fondo).
pub fn escribir(l: &mut dyn Letras, t: &TextoNitido, f: u32, px: &mut [u32]) {
    escribir_con(l, t, f, px, None);
}

/// Como `escribir`, con lo que el programa pintó encima (`TextoNitido::comparar`).
pub fn escribir_con(l: &mut dyn Letras, t: &TextoNitido, f: u32, px: &mut [u32], encima: Option<Encima>) {
    let (an, al) = ((t.r.ancho() * f) as i32, (t.r.alto() * f) as i32);
    if px.len() < (an as usize) * (al as usize) {
        return;
    }
    let texto = t.caracteres();
    if t.estilo == Estilo::Celdas {
        // Los campos de texto: Roboto Mono seguida, cada letra con su avance (antes iba una en cada celda de topaz, y a
        // 2x salía espaciada: "h o l a"), y el cursor delante de su letra.
        let tam = tam_para(al);
        let (sube, baja) = l.alturas(Estilo::Celdas, tam);
        let base = (al - (sube + baja)) / 2 + sube;
        let mut x = 0i32;
        let mut cursor_x = None;
        for (i, c) in texto.chars().enumerate() {
            if t.cursor.is_some_and(|(k, _)| k == i) {
                cursor_x = Some(x);
            }
            if x >= an {
                break;
            }
            let c = if l.tiene(Estilo::Celdas, c) { c } else { '?' };
            let mut b = [0u8; 4];
            let s = c.encode_utf8(&mut b);
            let w = l.ancho(Estilo::Celdas, s, tam);
            l.escribir(Estilo::Celdas, px, an, al, x, base, s, tam, t.color);
            x = x.saturating_add(w.max(1));
        }
        if let Some((k, color)) = t.cursor {
            let cx = cursor_x.unwrap_or(if k >= texto.chars().count() { x } else { an });
            let grosor = (f as i32).max(1);
            let cx = cx.clamp(0, (an - grosor).max(0));
            for y in 0..al {
                for dx in 0..grosor {
                    if let Some(p) = px.get_mut((y * an + cx + dx) as usize) {
                        *p = color | 0xFF00_0000;
                    }
                }
            }
        }
        return;
    }
    let al_letra = ((t.r.alto().saturating_sub(t.abajo)).max(1) * f) as i32;
    if let Some(p) = plan(l, t.estilo, &texto, t.alinea, an, al_letra) {
        let e = encima.unwrap_or_default();
        l.escribir(t.estilo, px, an, al, p.x, p.base, &p.texto, p.tam, e.color.unwrap_or(t.color));
        if let Some(ry) = e.raya {
            // Cada letra de topaz mide lo mismo: la del medio de la raya es la subrayada (antes, el principio de la
            // raya entre lo que mide, que fallaba si la raya no medía una letra justa).
            let celda = (t.r.ancho() as i32 / t.texto.len().max(1) as i32).max(1);
            // Una raya en las filas de debajo (`abajo`) va en su fila y con su grosor, como las de los botones de al
            // lado que no se juntaron; una dentro del alto de topaz, justo bajo la letra.
            let fila = (ry.y as u32 >= t.r.alto().saturating_sub(t.abajo)).then_some(ry.y);
            subrayar(l, t.estilo, &p, ry, celda, fila, f, px, an, al);
        }
        if let Some((color, puntos)) = e.trama {
            let fi = f as i32;
            for (x, y) in puntos {
                for yy in y as i32 * fi..(y as i32 + 1) * fi {
                    for xx in x as i32 * fi..(x as i32 + 1) * fi {
                        if xx < an && yy < al {
                            px[(yy * an + xx) as usize] = color | 0xFF00_0000;
                        }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn subrayar(l: &mut dyn Letras, estilo: Estilo, p: &Plan, ry: Raya, celda: i32, fila: Option<i32>, f: u32, px: &mut [u32], an: i32, al: i32) {
    let letras: Vec<char> = p.texto.chars().collect();
    let k = ((ry.x0 + ry.x1) / 2 / celda) as usize;
    let Some(c) = letras.get(k) else { return };
    let antes: String = letras[..k].iter().collect();
    let mut b = [0u8; 4];
    let xa = p.x + l.ancho(estilo, &antes, p.tam);
    let mut xb = xa + l.ancho(estilo, c.encode_utf8(&mut b), p.tam);
    let mut xa = xa;
    // Una raya de debajo, al menos tan ancha como la de topaz (bajo una "l" o una "i" se quedaba en nada), centrada.
    if fila.is_some() {
        let ancho = (ry.x1 - ry.x0 + 1) * f as i32;
        if xb - xa < ancho {
            let centro = (xa + xb) / 2;
            (xa, xb) = (centro - ancho / 2, centro - ancho / 2 + ancho);
        }
    }
    let (grosor, ya) = match fila {
        Some(y) => (f as i32, y * f as i32),
        None => {
            let g = (f as i32 / 2).max(1);
            (g, (p.base + f as i32).min(al - g))
        }
    };
    for y in ya.max(0)..(ya + grosor).min(al) {
        for x in xa.max(0)..xb.min(an) {
            px[(y * an + x) as usize] = ry.color | 0xFF00_0000;
        }
    }
}

/// El daño `dano` (1x) agrandado con los huecos de los textos que lo tocan: esos se repintan enteros (y se escriben con
/// la letra nueva los que valen).
pub fn dano_con_textos(dano: Rect, textos: &[TextoNitido], _pix: &[u32], _ancho: u32, _alto: u32) -> Rect {
    // Todos los que tocan lo dañado, valgan o no: uno que deja de valer porque el programa pinta encima en parte se
    // repinta entero (si no, en la ventana del anfitrión se quedaría su letra nítida en lo que no se tocó). Hasta que
    // no crezca más (uno puede llevar a tocar otro).
    let mut d = dano;
    for _ in 0..8 {
        let antes = d;
        for t in textos {
            if !t.r.interseccion(&d).vacio() {
                d = d.union(&t.r);
            }
        }
        if d == antes {
            break;
        }
    }
    d
}

/// Tras ampliar lo dañado `dano` de `pix` en `dst` (`ancho·f` x `alto·f`, cada píxel pasado por `conv`): escribe con
/// la letra de DashOS los textos que valen y caen en `dano`. `dano` tiene que incluir sus huecos enteros
/// (`dano_con_textos`). Con `f` 1, nada.
#[allow(clippy::too_many_arguments)]
pub fn componer(
    l: &mut dyn Letras,
    textos: &[TextoNitido],
    pix: &[u32],
    ancho: u32,
    alto: u32,
    f: u32,
    dano: Rect,
    dst: &mut [u32],
    conv: impl Fn(u32) -> u32,
) {
    if f <= 1 {
        return;
    }
    let (fu, anf) = (f as usize, ancho as usize * f as usize);
    if dst.len() < anf * alto as usize * fu {
        return;
    }
    for t in textos {
        let r = t.r;
        if r.interseccion(&dano).vacio() || t.antes.len() != t.despues.len() {
            continue;
        }
        let Some(encima) = t.comparar(pix, ancho, alto) else { continue };
        let (w, h) = (r.ancho() as usize, r.alto() as usize);
        let (wf, hf) = (w * fu, h * fu);
        // El fondo sin las letras de topaz, ampliado.
        let mut px = alloc::vec![0u32; wf * hf];
        for y in 0..hf {
            for x in 0..wf {
                px[y * wf + x] = t.antes[(y / fu) * w + x / fu] | 0xFF00_0000;
            }
        }
        escribir_con(l, t, f, &mut px, encima);
        for y in 0..hf {
            let d = (r.y0 as usize * fu + y) * anf + r.x0 as usize * fu;
            for (k, p) in px[y * wf..(y + 1) * wf].iter().enumerate() {
                dst[d + k] = conv(*p | 0xFF00_0000);
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use alloc::vec;

    /// Una letra de mentira: cada carácter mide `tam / 2` de ancho; escribe un bloque de su color por carácter.
    pub(crate) struct Falsa;

    impl Letras for Falsa {
        fn ancho(&mut self, _e: Estilo, texto: &str, tam: u32) -> i32 {
            texto.chars().count() as i32 * (tam as i32 / 2)
        }
        fn alturas(&mut self, _e: Estilo, tam: u32) -> (i32, i32) {
            (tam as i32 * 7 / 10, tam as i32 / 5)
        }
        fn escribir(&mut self, e: Estilo, px: &mut [u32], an: i32, al: i32, x: i32, base: i32, texto: &str, tam: u32, color: u32) {
            let (sube, _) = self.alturas(e, tam);
            for (i, _) in texto.chars().enumerate() {
                let x0 = x + i as i32 * (tam as i32 / 2);
                for yy in base - sube..base {
                    for xx in x0..x0 + (tam as i32 / 2 - 1).max(1) {
                        if xx >= 0 && yy >= 0 && xx < an && yy < al {
                            px[(yy * an + xx) as usize] = color;
                        }
                    }
                }
            }
        }
        fn tiene(&mut self, _e: Estilo, c: char) -> bool {
            c != '\u{1F600}'
        }
    }

    #[test]
    fn plan_encaja_reduce_y_recorta() {
        let mut l = Falsa;
        // Cabe: a 14 (7/8 de 16), alineado.
        let p = plan(&mut l, Estilo::Normal, "Hola", Alinea::Derecha, 100, 16).unwrap();
        assert_eq!((p.tam, p.x, p.texto.as_str()), (14, 100 - 28, "Hola"));
        assert_eq!(plan(&mut l, Estilo::Normal, "Hola", Alinea::Centro, 100, 16).unwrap().x, (100 - 28) / 2);
        // No cabe a 14: baja hasta que cabe (4 letras de 6 = 24 a 13).
        let p = plan(&mut l, Estilo::Normal, "Hola", Alinea::Izquierda, 24, 16).unwrap();
        assert_eq!((p.tam, p.texto.as_str()), (13, "Hola"));
        // Ni a 3/4: recortado con elipsis (a 10, 5 por letra).
        let p = plan(&mut l, Estilo::Normal, "Hola mundo", Alinea::Izquierda, 22, 16).unwrap();
        assert!(p.texto.ends_with('…') && l.ancho(Estilo::Normal, &p.texto, p.tam) <= 22, "{p:?}");
        // Huecos de 0, negativos, texto vacío o sin sitio ni para la elipsis.
        assert!(plan(&mut l, Estilo::Normal, "Hola", Alinea::Izquierda, 0, 16).is_none());
        assert!(plan(&mut l, Estilo::Normal, "Hola", Alinea::Izquierda, 10, 0).is_none());
        assert!(plan(&mut l, Estilo::Normal, "Hola", Alinea::Izquierda, -5, -5).is_none());
        assert!(plan(&mut l, Estilo::Normal, "", Alinea::Izquierda, 50, 16).is_none());
        assert!(plan(&mut l, Estilo::Normal, "Hola", Alinea::Izquierda, 2, 16).is_none());
        // Con `Recorte`, ni se encoge ni lleva elipsis: se corta al escribir.
        let p = plan(&mut l, Estilo::Normal, "Hola mundo", Alinea::Recorte, 22, 16).unwrap();
        assert_eq!((p.tam, p.x, p.texto.as_str()), (14, 0, "Hola mundo"));
        // Lo que la letra no tiene sale como "?".
        assert_eq!(plan(&mut l, Estilo::Normal, "a\u{1F600}", Alinea::Izquierda, 100, 16).unwrap().texto, "a?");
        // Un texto enorme en un hueco pequeño: acaba, recortado.
        let largo: String = core::iter::repeat_n('M', 5000).collect();
        let p = plan(&mut l, Estilo::Normal, &largo, Alinea::Izquierda, 60, 16).unwrap();
        assert!(l.ancho(Estilo::Normal, &p.texto, p.tam) <= 60);
    }

    fn texto(r: Rect, s: &[u8], pix: &[u32], ancho: u32) -> TextoNitido {
        let (w, h) = (r.ancho() as usize, r.alto() as usize);
        let mut despues = vec![0; w * h];
        for y in 0..h {
            for x in 0..w {
                despues[y * w + x] = pix[(r.y0 as usize + y) * ancho as usize + r.x0 as usize + x];
            }
        }
        TextoNitido { r, texto: s.to_vec(), color: 0xff00_00ff, alinea: Alinea::Izquierda, estilo: Estilo::Normal, antes: vec![0xffff_ffff; w * h], despues, cursor: None, abajo: 0 }
    }

    #[test]
    fn un_subrayado_no_estropea_el_texto() {
        // Hueco de 8 x 8 en (2, 1), con "Ab": la raya de la segunda letra (columnas 4..7 del hueco) en su fila 7.
        let (an, al) = (20u32, 10u32);
        let mut pix = vec![0xff80_8080u32; (an * al) as usize];
        let t = texto(Rect::nuevo(2, 1, 9, 8), b"Ab", &pix, an);
        for x in 6..10 {
            pix[8 * 20 + x] = 0xff00_0000;
        }
        assert_eq!(t.comparar(&pix, an, al), Some(Some(Encima { raya: Some(Raya { x0: 4, x1: 7, y: 7, color: 0xff00_0000 }), ..Default::default() })));
        // A 2x, la raya va bajo la "b" (la letra de mentira mide tam / 2 = 7: de 7 a 14).
        let f = 2;
        let mut dst = vec![0u32; (an * f * al * f) as usize];
        crate::escala::ampliar(&pix, an, al, f, Rect::de_tamano(an, al), &mut dst, |p| p);
        componer(&mut Falsa, core::slice::from_ref(&t), &pix, an, al, f, Rect::de_tamano(an, al), &mut dst, |p| p);
        let anf = (an * f) as usize;
        let negras: Vec<usize> = (0..16).filter(|&x| (0..16).any(|y| dst[(2 + y) * anf + 4 + x] == 0xff00_0000)).collect();
        assert_eq!(negras, (7..14).collect::<Vec<_>>());
        // Una raya en la mitad de arriba, o de dos colores, ya no es un subrayado.
        let mut otro = pix.clone();
        for x in 3..6 {
            otro[2 * 20 + x] = 0xff00_0000;
        }
        assert_eq!(t.comparar(&otro, an, al), None);
        let mut otro = pix.clone();
        otro[8 * 20 + 9] = 0xffff_0000;
        assert_eq!(t.comparar(&otro, an, al), None);
    }

    #[test]
    fn la_trama_de_un_boton_desactivado_va_encima() {
        let (an, al) = (20u32, 10u32);
        let mut pix = vec![0xff80_8080u32; (an * al) as usize];
        let t = texto(Rect::nuevo(2, 1, 9, 8), b"Ab", &pix, an);
        // Un punto de cada cuatro, como la de MUI.
        for y in 1..9 {
            for x in (2 + (y % 2) * 2..10).step_by(4) {
                pix[y * 20 + x] = 0xff00_0000;
            }
        }
        let Some(Some(Encima { trama: Some((c, puntos)), .. })) = t.comparar(&pix, an, al) else { panic!() };
        assert_eq!((c, puntos.len()), (0xff00_0000, 16));
        let f = 2;
        let mut dst = vec![0u32; (an * f * al * f) as usize];
        crate::escala::ampliar(&pix, an, al, f, Rect::de_tamano(an, al), &mut dst, |p| p);
        componer(&mut Falsa, core::slice::from_ref(&t), &pix, an, al, f, Rect::de_tamano(an, al), &mut dst, |p| p);
        // El punto de (2, 2) → (4..6, 4..6), encima de lo que haya escrito la letra; el hueco de al lado, sin él.
        let anf = (an * f) as usize;
        assert_eq!((dst[4 * anf + 4], dst[5 * anf + 5]), (0xff00_0000, 0xff00_0000));
        assert_ne!(dst[4 * anf + 6], 0xff00_0000);
    }

    #[test]
    fn la_letra_repintada_de_otro_color() {
        // La tinta (del color del texto) pasa a gris y se añade el subrayado en gris: un botón de MUI desactivado.
        let (an, al) = (20u32, 10u32);
        let mut pix = vec![0xff80_8080u32; (an * al) as usize];
        for y in 2..6 {
            pix[y * 20 + 4] = 0xff00_00ff;
        }
        let t = texto(Rect::nuevo(2, 1, 9, 8), b"Ab", &pix, an);
        for y in 2..6 {
            pix[y * 20 + 4] = 0xff55_5555;
        }
        for x in 2..6 {
            pix[8 * 20 + x] = 0xff55_5555;
        }
        let e = t.comparar(&pix, an, al).unwrap().unwrap();
        assert_eq!((e.color, e.raya.map(|r| (r.x0, r.x1, r.y))), (Some(0xff55_5555), Some((0, 3, 7))));
        // La tinta de dos colores, no.
        pix[3 * 20 + 4] = 0xff11_1111;
        assert_eq!(t.comparar(&pix, an, al), None);
    }

    #[test]
    fn componer_solo_lo_que_vale() {
        // Un lienzo de 20 x 10 gris con "letras" (negro) en un hueco de 8 x 8 en (2, 1).
        let (an, al) = (20u32, 10u32);
        let mut pix = vec![0xff80_8080u32; (an * al) as usize];
        for y in 2..7 {
            pix[y * 20 + 4] = 0xff00_0000;
        }
        let t = texto(Rect::nuevo(2, 1, 9, 8), b"Ab", &pix, an);
        assert!(t.vale(&pix, an, al));
        let f = 2;
        let mut dst = vec![0u32; (an * f * al * f) as usize];
        crate::escala::ampliar(&pix, an, al, f, Rect::de_tamano(an, al), &mut dst, |p| p);
        componer(&mut Falsa, core::slice::from_ref(&t), &pix, an, al, f, Rect::de_tamano(an, al), &mut dst, |p| p);
        // Donde estaba la letra de topaz (4, 3) → (8..10, 6..8): ahora es fondo de `antes` (blanco) o la letra nueva
        // (azul), nunca el negro de topaz.
        let anf = (an * f) as usize;
        assert!(dst[6 * anf + 8] != 0xff00_0000);
        assert!(dst.contains(&0xff00_00ff));
        // Fuera del hueco, tal cual.
        assert_eq!(dst[0], 0xff80_8080);
        // El programa pinta encima: ya no vale y se queda la ampliación de siempre.
        pix[3 * 20 + 3] = 0xff12_3456;
        assert!(!t.vale(&pix, an, al));
        let mut dst2 = vec![0u32; dst.len()];
        crate::escala::ampliar(&pix, an, al, f, Rect::de_tamano(an, al), &mut dst2, |p| p);
        componer(&mut Falsa, core::slice::from_ref(&t), &pix, an, al, f, Rect::de_tamano(an, al), &mut dst2, |p| p);
        assert!(!dst2.contains(&0xff00_00ff));
        // A 1x, nada.
        let mut dst1 = vec![7u32; (an * al) as usize];
        componer(&mut Falsa, core::slice::from_ref(&t), &pix, an, al, 1, Rect::de_tamano(an, al), &mut dst1, |p| p);
        assert!(dst1.iter().all(|&p| p == 7));
    }

    #[test]
    fn componer_hostil() {
        let (an, al) = (16u32, 8u32);
        let pix = vec![0xff00_0000u32; (an * al) as usize];
        let mut dst = vec![0u32; (an * 2 * al * 2) as usize];
        let t = |r: Rect, antes: usize, despues: usize| TextoNitido {
            r,
            texto: b"x".to_vec(),
            color: 0xffff_ffff,
            alinea: Alinea::Centro,
            estilo: Estilo::Celdas,
            antes: vec![0; antes],
            despues: vec![0xff00_0000; despues],
            // Un cursor fuera de todo (más allá del texto y del hueco): no se sale.
            cursor: Some((usize::MAX, 0xffff_0000)),
            abajo: 0,
        };
        let malos = [
            // Fuera, a medias, negativo, vacío, con instantáneas que no cuadran.
            t(Rect::nuevo(10, 0, 30, 7), 21 * 8, 21 * 8),
            t(Rect::nuevo(-4, 0, 3, 7), 64, 64),
            t(Rect::nuevo(5, 5, 4, 4), 0, 0),
            t(Rect::nuevo(0, 0, 7, 7), 3, 64),
            t(Rect::nuevo(0, 0, 7, 7), 64, 3),
            t(Rect::nuevo(i32::MAX - 1, 0, i32::MAX, 0), 2, 2),
        ];
        for m in &malos {
            componer(&mut Falsa, core::slice::from_ref(m), &pix, an, al, 2, Rect::de_tamano(an, al), &mut dst, |p| p);
        }
        assert!(dst.iter().all(|&p| p == 0), "un texto que no vale ha pintado");
        // Un destino que no cuadra: nada.
        let bueno = t(Rect::nuevo(0, 0, 7, 7), 64, 64);
        let mut corto = vec![0u32; 10];
        componer(&mut Falsa, core::slice::from_ref(&bueno), &pix, an, al, 2, Rect::de_tamano(an, al), &mut corto, |p| p);
        assert!(corto.iter().all(|&p| p == 0));
        // Celdas: cada letra en su celda, también con más letras que celdas.
        let mut largo = bueno.clone();
        largo.texto = vec![b'W'; 300];
        componer(&mut Falsa, core::slice::from_ref(&largo), &pix, an, al, 2, Rect::de_tamano(an, al), &mut dst, |p| p);
        assert!(dst.contains(&0xffff_ffff));
        // Control y Latin-1 alto.
        largo.texto = vec![0, 9, 127, 0xE9, 0xFF];
        assert_eq!(largo.caracteres(), "   éÿ");
    }

    #[test]
    fn dano_crece_con_los_textos() {
        let (an, al) = (20u32, 10u32);
        let pix = vec![0xff80_8080u32; (an * al) as usize];
        let t = texto(Rect::nuevo(2, 1, 9, 8), b"Ab", &pix, an);
        assert_eq!(dano_con_textos(Rect::nuevo(5, 5, 5, 5), core::slice::from_ref(&t), &pix, an, al), Rect::nuevo(2, 1, 9, 8));
        assert_eq!(dano_con_textos(Rect::nuevo(15, 5, 16, 5), core::slice::from_ref(&t), &pix, an, al), Rect::nuevo(15, 5, 16, 5));
    }

    /// Un texto que ya no vale (el programa pintó encima de una parte) también hace crecer el daño a su hueco entero:
    /// si no, en la ventana se quedaría la letra nítida en lo que no se tocó.
    #[test]
    fn dano_crece_con_los_que_ya_no_valen() {
        let (an, al) = (20u32, 10u32);
        let mut pix = vec![0xff80_8080u32; (an * al) as usize];
        let t = texto(Rect::nuevo(2, 1, 9, 8), b"Ab", &pix, an);
        // Dos colores distintos encima: no es nada que se sepa repetir.
        for x in 3..9 {
            pix[(5 * an + x) as usize] = 0xff00_0000;
            pix[(6 * an + x) as usize] = 0xffff_0000;
        }
        assert!(!t.vale(&pix, an, al));
        assert_eq!(dano_con_textos(Rect::nuevo(5, 5, 5, 5), core::slice::from_ref(&t), &pix, an, al), Rect::nuevo(2, 1, 9, 8));
    }
}
