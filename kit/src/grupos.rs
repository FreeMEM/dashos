//! Grupos que se colocan solos (K4), como los de MUI: cada objeto dice su mínimo, su máximo y su peso; un grupo
//! horizontal o vertical los pone en fila, con un espacio entre ellos y un margen alrededor, y reparte lo que sobra
//! según los pesos sin pasar del máximo de nadie. A lo ancho de la fila (lo alto en uno horizontal), cada uno ocupa
//! lo que haya hasta su máximo, centrado si no llega.

use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::lienzo::Rect;

/// Sin máximo.
pub const SIN_MAX: i32 = i32::MAX / 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Medida {
    pub min: (i32, i32),
    pub max: (i32, i32),
    /// El peso al repartir lo que sobra (100 por defecto, como en MUI).
    pub peso: u32,
    /// S50: cuánto de su alto, por arriba, es su etiqueta (un campo con piel): en una fila se alinea lo de debajo, no la
    /// etiqueta, y los de al lado bajan con él.
    pub arriba: i32,
}

impl Medida {
    pub const fn fija(w: i32, h: i32) -> Self {
        Self { min: (w, h), max: (w, h), peso: 100, arriba: 0 }
    }

    /// Al menos `w` × `h`, y crece todo lo que haga falta.
    pub const fn elastica(w: i32, h: i32) -> Self {
        Self { min: (w, h), max: (SIN_MAX, SIN_MAX), peso: 100, arriba: 0 }
    }
}

pub enum Nodo {
    Hoja(Medida),
    Grupo { horizontal: bool, espacio: i32, margen: i32, hijos: Vec<Nodo> },
    /// S55: un grupo que se desplaza (el `Scrollgroup` de MUI, el `ScrolledWindow` de GTK): enseña una parte de su hijo,
    /// que mide lo que pida (al menos lo que haya a la vista). `ejes`: 1 a lo alto, 2 a lo ancho, 3 los dos. En los ejes
    /// que se desplaza pide poco (`minimo`, o menos si el hijo no llega); en los otros, lo del hijo y el sitio de la
    /// barra. Al colocar, su propia hoja (la vista entera, donde van las barras) va antes que las del hijo.
    /// `minimo`: lo que pide en los ejes en que se desplaza (si el hijo pide más).
    Desplazar { ejes: u8, desplazado: (i32, i32), minimo: i32, hijo: Box<Nodo> },
    /// S55: un grupo con marco (el `Group` con `Frame` y título de MUI, la tarjeta de Material 3): el hijo con `relleno`
    /// alrededor y `arriba` más por arriba (el título), y al menos `ancho` de ancho (lo que pide el título). Su hoja (el
    /// marco entero) va antes que las del hijo.
    Marco { relleno: i32, arriba: i32, ancho: i32, hijo: Box<Nodo> },
    /// S55: una fila que baja a la línea siguiente lo que no cabe (el `FlowBox` de GTK). Cada hijo, a su ancho mínimo;
    /// con `al_final`, cada línea pegada a la derecha (una barra de botones). Lo alto depende de lo ancho: se mide como
    /// si tuviera `ancho` (lo que tuvo la última vez; 0, en una sola línea).
    Flujo { espacio: i32, al_final: bool, ancho: i32, hijos: Vec<Nodo> },
}

/// S55: lo que pide como mucho, en el eje en que se desplaza, un grupo con desplazamiento (de serie).
pub const MIN_VISTA: i32 = 96;

/// S55: el sitio de la barra de un grupo que se desplaza (por dentro de la vista, a la derecha o abajo).
pub const BARRA: i32 = 12;

/// S55: dónde quedó una hoja: su sitio, lo que se ve de él (si está dentro de un grupo que se desplaza) y, si es la de
/// un grupo que se desplaza, lo que mide lo de dentro y cuánto se ha desplazado de verdad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colocado {
    pub rect: Rect,
    pub recorte: Option<Rect>,
    pub vista: Option<Vista>,
}

/// S55: lo de un grupo que se desplaza, una vez colocado: lo que se ve (sin las barras), lo que mide su contenido y
/// cuánto está desplazado (ya dentro de lo que se puede).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vista {
    pub vista: Rect,
    pub contenido: (i32, i32),
    pub desplazado: (i32, i32),
}

/// S55: todo lo colocado: las hojas en orden y el ancho que tuvo cada `Flujo`, en el orden en que aparecen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Colocacion {
    pub hojas: Vec<Colocado>,
    pub flujos: Vec<i32>,
}

/// Las líneas de un flujo de hijos con estos mínimos en `ancho` (0 o menos: todo en una): dónde empieza cada una.
fn lineas_flujo(mins: &[(i32, i32)], espacio: i32, ancho: i32) -> Vec<usize> {
    let mut lineas = Vec::new();
    let mut usado = 0;
    for (k, m) in mins.iter().enumerate() {
        if k == 0 || (ancho > 0 && usado + espacio + m.0 > ancho) {
            lineas.push(k);
            usado = m.0;
        } else {
            usado += espacio + m.0;
        }
    }
    lineas
}

/// Lo alto de cada línea de un flujo y lo ancho que ocupa.
fn medidas_lineas(mins: &[(i32, i32)], espacio: i32, lineas: &[usize]) -> Vec<(i32, i32)> {
    (0..lineas.len())
        .map(|l| {
            let fin = lineas.get(l + 1).copied().unwrap_or(mins.len());
            let tramo = &mins[lineas[l]..fin];
            let w = tramo.iter().map(|m| m.0).sum::<i32>() + espacio * (tramo.len() as i32 - 1).max(0);
            (w, tramo.iter().map(|m| m.1).max().unwrap_or(0))
        })
        .collect()
}

/// Lo que mide un nodo: el de un grupo sale de sus hijos.
pub fn medir(n: &Nodo) -> Medida {
    match n {
        Nodo::Hoja(m) => *m,
        Nodo::Grupo { horizontal, espacio, margen, hijos } => {
            let ms: Vec<Medida> = hijos.iter().map(medir).collect();
            let huecos = espacio * (ms.len() as i32 - 1).max(0) + 2 * margen;
            // A lo largo: la suma; a lo ancho: el mayor de los mínimos y el menor máximo que no baje de él.
            let largo = |m: &Medida, de_min: bool| -> (i32, i32) {
                let (a, b) = if de_min { m.min } else { m.max };
                if *horizontal { (a, b) } else { (b, a) }
            };
            let suma = |de_min: bool| -> i32 {
                ms.iter().map(|m| largo(m, de_min).0).fold(0i32, |s, v| s.saturating_add(v)).saturating_add(huecos)
            };
            // Las etiquetas de arriba, en una fila: la más alta, y debajo lo demás.
            let arriba = if *horizontal { ms.iter().map(|m| m.arriba).max().unwrap_or(0) } else { 0 };
            let sin = |m: &Medida| if *horizontal { m.arriba } else { 0 };
            let ancho_min = ms.iter().map(|m| largo(m, true).1 - sin(m)).max().unwrap_or(0) + arriba + 2 * margen;
            // (como MUI: una fila no pasa del alto que admite el más bajo de sus hijos; sin hijos, sin límite. Una
            // columna sí crece con el más ancho: en MUI los botones y textos se ensanchan y en el kit tienen su ancho,
            // y con el menor la columna se quedaba estrecha, centrada; lo vio la sesión de DashOS en el centro)
            let cruzados = ms.iter().map(|m| largo(m, false).1 - sin(m) + arriba);
            let ancho_max = if *horizontal { cruzados.min().unwrap_or(SIN_MAX) } else { cruzados.max().unwrap_or(0) }
                .saturating_add(2 * margen)
                .max(ancho_min);
            let (min_l, max_l) = (suma(true), suma(false).min(SIN_MAX));
            let peso = ms.iter().map(|m| m.peso).max().unwrap_or(100);
            if *horizontal {
                Medida { min: (min_l, ancho_min), max: (max_l, ancho_max.min(SIN_MAX)), peso, arriba }
            } else {
                Medida { min: (ancho_min, min_l), max: (ancho_max.min(SIN_MAX), max_l), peso, arriba: 0 }
            }
        }
        Nodo::Desplazar { ejes, minimo, hijo, .. } => {
            let m = medir(hijo);
            let (v, h) = (ejes & 1 != 0, ejes & 2 != 0);
            let mas = |a: i32, b: i32| a.saturating_add(b).min(SIN_MAX);
            // En un eje que se desplaza, poco; en el otro, lo del hijo y la barra del otro eje (por si sale).
            let min_w = if h { m.min.0.min(*minimo) } else { mas(m.min.0, if v { BARRA } else { 0 }) };
            let min_h = if v { m.min.1.min(*minimo) } else { mas(m.min.1, if h { BARRA } else { 0 }) };
            let max_w = if h { m.max.0 } else { mas(m.max.0, if v { BARRA } else { 0 }) };
            let max_h = if v { m.max.1 } else { mas(m.max.1, if h { BARRA } else { 0 }) };
            Medida { min: (min_w, min_h), max: (max_w.max(min_w), max_h.max(min_h)), peso: m.peso, arriba: 0 }
        }
        Nodo::Marco { relleno, arriba, ancho, hijo } => {
            let m = medir(hijo);
            let (dx, dy) = (2 * relleno, 2 * relleno + arriba);
            let mas = |a: i32, b: i32| a.saturating_add(b).min(SIN_MAX);
            let min = (mas(m.min.0, dx).max(*ancho), mas(m.min.1, dy));
            Medida { min, max: (mas(m.max.0, dx).max(min.0), mas(m.max.1, dy).max(min.1)), peso: m.peso, arriba: 0 }
        }
        Nodo::Flujo { espacio, ancho, hijos, .. } => {
            let mins: Vec<(i32, i32)> = hijos.iter().map(|h| medir(h).min).collect();
            let lineas = lineas_flujo(&mins, *espacio, *ancho);
            let ls = medidas_lineas(&mins, *espacio, &lineas);
            let alto = ls.iter().map(|l| l.1).sum::<i32>() + espacio * (ls.len() as i32 - 1).max(0);
            let min_w = mins.iter().map(|m| m.0).max().unwrap_or(0);
            Medida { min: (min_w, alto), max: (SIN_MAX, alto), peso: 100, arriba: 0 }
        }
    }
}

/// Reparte `total` entre unos mínimos, máximos y pesos: cada uno empieza en su mínimo y lo que sobra va por pesos,
/// sin pasar de su máximo. Lo que no quepa en nadie queda sin repartir.
pub fn repartir(total: i32, mins: &[i32], maxs: &[i32], pesos: &[u32]) -> Vec<i32> {
    let mut v: Vec<i32> = mins.to_vec();
    let mut sobra = total - mins.iter().sum::<i32>();
    while sobra > 0 {
        let libres: Vec<usize> = (0..v.len()).filter(|&i| v[i] < maxs[i] && pesos[i] > 0).collect();
        let peso_total: u64 = libres.iter().map(|&i| pesos[i] as u64).sum();
        if libres.is_empty() || peso_total == 0 {
            break;
        }
        let mut dado = 0;
        for &i in &libres {
            let parte = (sobra as u64 * pesos[i] as u64 / peso_total) as i32;
            let parte = parte.min(maxs[i] - v[i]);
            v[i] += parte;
            dado += parte;
        }
        // Lo que queda por redondeo, de uno en uno a los que aún caben, por orden.
        if dado == 0 {
            for &i in &libres {
                if sobra - dado == 0 {
                    break;
                }
                if v[i] < maxs[i] {
                    v[i] += 1;
                    dado += 1;
                }
            }
        }
        sobra -= dado;
    }
    v
}

/// Lo más alto que se centra en una fila: un control de una línea (Material 3: 56 una fila de lista, 40 un botón).
const ALTO_DE_LINEA: i32 = 64;

/// Coloca un nodo en `r`; deja en `out` el rectángulo de cada hoja, en orden.
pub fn colocar(n: &Nodo, r: Rect, out: &mut Vec<Rect>) {
    let mut c = Colocacion::default();
    colocar_en(n, r, None, &mut c);
    out.extend(c.hojas.iter().map(|h| h.rect));
}

/// S55: como `colocar`, con lo que se ve de cada hoja, lo de los grupos que se desplazan y lo ancho de cada flujo.
pub fn colocar_todo(n: &Nodo, r: Rect) -> Colocacion {
    let mut c = Colocacion::default();
    colocar_en(n, r, None, &mut c);
    c
}

fn colocar_en(n: &Nodo, r: Rect, recorte: Option<Rect>, out: &mut Colocacion) {
    match n {
        Nodo::Hoja(_) => out.hojas.push(Colocado { rect: r, recorte, vista: None }),
        Nodo::Grupo { horizontal, espacio, margen, hijos } => {
            let dentro = r.dentro(*margen);
            let ms: Vec<Medida> = hijos.iter().map(medir).collect();
            let (largo, ancho) = if *horizontal { (dentro.w, dentro.h) } else { (dentro.h, dentro.w) };
            let huecos = espacio * (ms.len() as i32 - 1).max(0);
            let eje = |p: (i32, i32)| if *horizontal { p.0 } else { p.1 };
            let cruz = |p: (i32, i32)| if *horizontal { p.1 } else { p.0 };
            let mins: Vec<i32> = ms.iter().map(|m| eje(m.min)).collect();
            let maxs: Vec<i32> = ms.iter().map(|m| eje(m.max)).collect();
            let pesos: Vec<u32> = ms.iter().map(|m| m.peso).collect();
            let tams = repartir(largo - huecos, &mins, &maxs, &pesos);
            let arriba = if *horizontal { ms.iter().map(|m| m.arriba).max().unwrap_or(0) } else { 0 };
            let mut pos = 0;
            for ((hijo, m), t) in hijos.iter().zip(&ms).zip(&tams) {
                // A lo ancho: todo lo que haya hasta su máximo, centrado; salvo en una fila lo alto (más de una línea:
                // una lista, una columna), que va arriba (si no, al maximizar, bajaba al medio y dejaba un hueco
                // encima).
                // Con etiquetas (`arriba`), se centra lo de debajo de ellas.
                let suyo = if *horizontal { m.arriba } else { 0 };
                let a = (ancho - arriba + suyo).min(cruz(m.max)).max(cruz(m.min));
                let off = if *horizontal && a - suyo > ALTO_DE_LINEA { 0 } else { arriba - suyo + (ancho - arriba - (a - suyo)) / 2 };
                let rh = if *horizontal {
                    Rect::new(dentro.x + pos, dentro.y + off, *t, a)
                } else {
                    Rect::new(dentro.x + off, dentro.y + pos, a, *t)
                };
                colocar_en(hijo, rh, recorte, out);
                pos += t + espacio;
            }
        }
        Nodo::Desplazar { ejes, desplazado, hijo, .. } => {
            let m = medir(hijo);
            let (v, h) = (ejes & 1 != 0, ejes & 2 != 0);
            // Las barras salen si lo de dentro no cabe (y la de un eje quita sitio al otro).
            let mut barra_v = v && m.min.1 > r.h;
            let barra_h = h && m.min.0 > r.w - if barra_v { BARRA } else { 0 };
            barra_v = v && m.min.1 > r.h - if barra_h { BARRA } else { 0 };
            let vista = Rect::new(r.x, r.y, r.w - if barra_v { BARRA } else { 0 }, r.h - if barra_h { BARRA } else { 0 });
            let contenido = (if h { vista.w.max(m.min.0) } else { vista.w }, if v { vista.h.max(m.min.1) } else { vista.h });
            let d = (
                desplazado.0.clamp(0, (contenido.0 - vista.w).max(0)),
                desplazado.1.clamp(0, (contenido.1 - vista.h).max(0)),
            );
            out.hojas.push(Colocado { rect: r, recorte, vista: Some(Vista { vista, contenido, desplazado: d }) });
            let dentro = match recorte {
                Some(c) => c.cruce(vista),
                None => vista,
            };
            colocar_en(hijo, Rect::new(vista.x - d.0, vista.y - d.1, contenido.0, contenido.1), Some(dentro), out);
        }
        Nodo::Marco { relleno, arriba, hijo, .. } => {
            out.hojas.push(Colocado { rect: r, recorte, vista: None });
            let dentro = Rect::new(r.x + relleno, r.y + relleno + arriba, r.w - 2 * relleno, r.h - 2 * relleno - arriba);
            colocar_en(hijo, dentro, recorte, out);
        }
        Nodo::Flujo { espacio, al_final, hijos, .. } => {
            out.flujos.push(r.w);
            let ms: Vec<Medida> = hijos.iter().map(medir).collect();
            let mins: Vec<(i32, i32)> = ms.iter().map(|m| m.min).collect();
            let lineas = lineas_flujo(&mins, *espacio, r.w);
            let ls = medidas_lineas(&mins, *espacio, &lineas);
            let mut y = r.y;
            for (l, &(w, alto)) in ls.iter().enumerate() {
                let fin = lineas.get(l + 1).copied().unwrap_or(hijos.len());
                let mut x = if *al_final { r.x + (r.w - w).max(0) } else { r.x };
                // Sin `al_final`, lo que sobra en la línea se reparte entre los que crecen (por pesos, hasta su máximo);
                // con él, cada uno a su mínimo.
                let tramo = lineas[l]..fin;
                let anchos = if *al_final {
                    mins[tramo.clone()].iter().map(|m| m.0).collect()
                } else {
                    let total = r.w - espacio * (fin - lineas[l]) as i32 + espacio;
                    let mn: Vec<i32> = mins[tramo.clone()].iter().map(|m| m.0).collect();
                    let mx: Vec<i32> = ms[tramo.clone()].iter().map(|m| m.max.0).collect();
                    let ps: Vec<u32> = ms[tramo.clone()].iter().map(|m| m.peso).collect();
                    repartir(total, &mn, &mx, &ps)
                };
                let sube = tramo.clone().map(|k| ms[k].arriba).max().unwrap_or(0);
                for (j, k) in tramo.enumerate() {
                    let a = alto.min(ms[k].max.1).max(ms[k].min.1);
                    colocar_en(&hijos[k], Rect::new(x, if ms[k].arriba > 0 { y } else { y + sube + (alto - sube - a) / 2 }, anchos[j], a), recorte, out);
                    x += anchos[j] + espacio;
                }
                y += alto + espacio;
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use alloc::vec;

    fn fila(hijos: Vec<Nodo>) -> Nodo {
        Nodo::Grupo { horizontal: true, espacio: 8, margen: 16, hijos }
    }

    fn columna(hijos: Vec<Nodo>) -> Nodo {
        Nodo::Grupo { horizontal: false, espacio: 8, margen: 16, hijos }
    }

    fn colocados(n: &Nodo, r: Rect) -> Vec<Rect> {
        let mut out = Vec::new();
        colocar(n, r, &mut out);
        out
    }

    #[test]
    fn una_etiqueta_encima_no_descoloca_la_fila() {
        // Un campo de 50 con 16 de etiqueta y un botón de 32: el botón se centra con los 34 de la caja.
        let campo = Medida { min: (100, 50), max: (SIN_MAX, 50), peso: 100, arriba: 16 };
        let n = Nodo::Grupo { horizontal: true, espacio: 0, margen: 0, hijos: vec![Nodo::Hoja(campo), Nodo::Hoja(Medida::fija(40, 32))] };
        assert_eq!((medir(&n).min, medir(&n).max.1, medir(&n).arriba), ((140, 50), 50, 16));
        let c = colocados(&n, Rect::new(0, 0, 200, 50));
        assert_eq!((c[0], c[1]), (Rect::new(0, 0, 160, 50), Rect::new(160, 17, 40, 32)));
    }

    #[test]
    fn dos_botones_iguales() {
        // Dos botones elásticos de 80 × 40 mínimo en 400 × 100: 16 de margen y 8 entre ellos.
        let n = fila(vec![Nodo::Hoja(Medida::elastica(80, 40)), Nodo::Hoja(Medida::elastica(80, 40))]);
        assert_eq!(medir(&n).min, (16 + 80 + 8 + 80 + 16, 16 + 40 + 16));
        let r = colocados(&n, Rect::new(0, 0, 400, 100));
        assert_eq!(r, [Rect::new(16, 16, 180, 68), Rect::new(204, 16, 180, 68)]);
    }

    #[test]
    fn pesos_y_maximos() {
        // Pesos 100 y 300 reparten 200 de sobra en 50 y 150; un fijo no crece y cede lo suyo.
        let mut a = Medida::elastica(0, 10);
        a.peso = 100;
        let mut b = Medida::elastica(0, 10);
        b.peso = 300;
        assert_eq!(repartir(200, &[0, 0], &[SIN_MAX, SIN_MAX], &[100, 300]), [50, 150]);
        let n = Nodo::Grupo { horizontal: true, espacio: 0, margen: 0, hijos: vec![Nodo::Hoja(a), Nodo::Hoja(Medida::fija(40, 10)), Nodo::Hoja(b)] };
        let r = colocados(&n, Rect::new(0, 0, 240, 10));
        assert_eq!(r.iter().map(|r| r.w).collect::<Vec<_>>(), [50, 40, 150]);
        // Un máximo corta su parte y lo demás va a los otros.
        assert_eq!(repartir(100, &[0, 0], &[10, SIN_MAX], &[100, 100]), [10, 90]);
        // Un reparto que no es exacto no pierde píxeles.
        assert_eq!(repartir(10, &[0, 0, 0], &[SIN_MAX; 3], &[100; 3]).iter().sum::<i32>(), 10);
    }

    #[test]
    fn a_lo_ancho_centrado() {
        // Un botón de altura fija en una fila más alta: centrado.
        let n = Nodo::Grupo { horizontal: true, espacio: 0, margen: 0, hijos: vec![Nodo::Hoja(Medida { min: (50, 20), max: (SIN_MAX, 20), peso: 100, arriba: 0 })] };
        assert_eq!(colocados(&n, Rect::new(0, 0, 100, 60)), [Rect::new(0, 20, 100, 20)]);
    }

    #[test]
    fn lo_alto_de_una_fila_arriba() {
        // Una lista de 200 de alto en una fila de 500: arriba, sin hueco encima.
        let n = Nodo::Grupo { horizontal: true, espacio: 0, margen: 0, hijos: vec![Nodo::Hoja(Medida { min: (50, 200), max: (SIN_MAX, 200), peso: 100, arriba: 0 })] };
        assert_eq!(colocados(&n, Rect::new(0, 0, 100, 500)), [Rect::new(0, 0, 100, 200)]);
    }

    #[test]
    fn grupos_dentro_de_grupos() {
        // Una ventana: un texto arriba, y abajo una fila con dos botones.
        let n = columna(vec![
            Nodo::Hoja(Medida { min: (100, 20), max: (SIN_MAX, 20), peso: 100, arriba: 0 }),
            fila(vec![Nodo::Hoja(Medida::fija(80, 40)), Nodo::Hoja(Medida::fija(80, 40))]),
        ]);
        let m = medir(&n);
        // Lo ancho: la fila (16 + 80 + 8 + 80 + 16 = 200) más el margen de la columna; lo alto: 20 + 8 + 72 + 32.
        assert_eq!(m.min, (232, 132));
        let r = colocados(&n, Rect::new(0, 0, 300, 200));
        assert_eq!(r[0], Rect::new(16, 16, 268, 20));
        // La fila de botones fijos no crece: 200 de ancho, centrada en los 268 de dentro.
        assert_eq!(r[1].w, 80);
        assert_eq!(r[1].x, 16 + (268 - 200) / 2 + 16);
        assert_eq!(r[2].x, r[1].x + 80 + 8);
    }

    #[test]
    fn sin_sitio() {
        // Menos sitio que el mínimo: cada uno se queda en su mínimo (se sale; no se aplasta).
        let n = fila(vec![Nodo::Hoja(Medida::fija(80, 40)), Nodo::Hoja(Medida::fija(80, 40))]);
        let r = colocados(&n, Rect::new(0, 0, 100, 100));
        assert_eq!((r[0].w, r[1].w), (80, 80));
    }
}

#[cfg(test)]
mod pruebas_s55 {
    use super::*;

    fn hoja(w: i32, h: i32) -> Nodo {
        Nodo::Hoja(Medida::fija(w, h))
    }

    fn columna(hijos: Vec<Nodo>) -> Nodo {
        Nodo::Grupo { horizontal: false, espacio: 10, margen: 0, hijos }
    }

    #[test]
    fn un_grupo_que_se_desplaza() {
        // Diez filas de 100 × 40 (490 de alto) en una vista de 200 × 100.
        let n = Nodo::Desplazar { ejes: 1, desplazado: (0, 0), minimo: MIN_VISTA, hijo: Box::new(columna((0..10).map(|_| hoja(100, 40)).collect())) };
        let m = medir(&n);
        // Pide poco a lo alto y, a lo ancho, lo suyo y la barra.
        assert_eq!(m.min, (100 + BARRA, MIN_VISTA));
        let c = colocar_todo(&n, Rect::new(0, 0, 200, 100));
        let v = c.hojas[0].vista.unwrap();
        assert_eq!(v.vista, Rect::new(0, 0, 200 - BARRA, 100));
        assert_eq!(v.contenido, (200 - BARRA, 490));
        // Las hojas, recortadas a la vista; la tercera empieza en 100: no se ve.
        assert_eq!(c.hojas[1].recorte, Some(v.vista));
        assert_eq!(c.hojas[3].rect.y, 100);
        // Desplazado 150 (y uno de más: se queda en lo que se puede, 390).
        let n = Nodo::Desplazar { ejes: 1, desplazado: (0, 150), minimo: MIN_VISTA, hijo: Box::new(columna((0..10).map(|_| hoja(100, 40)).collect())) };
        let c = colocar_todo(&n, Rect::new(0, 0, 200, 100));
        assert_eq!(c.hojas[1].rect.y, -150);
        assert_eq!(c.hojas[4].rect.y, 0);
        let n = Nodo::Desplazar { ejes: 1, desplazado: (0, 9999), minimo: MIN_VISTA, hijo: Box::new(columna((0..10).map(|_| hoja(100, 40)).collect())) };
        assert_eq!(colocar_todo(&n, Rect::new(0, 0, 200, 100)).hojas[0].vista.unwrap().desplazado, (0, 390));
        // Si cabe, sin barra: todo el ancho y nada desplazado.
        let c = colocar_todo(&n, Rect::new(0, 0, 200, 600));
        let v = c.hojas[0].vista.unwrap();
        assert_eq!((v.vista.w, v.desplazado), (200, (0, 0)));
    }

    #[test]
    fn un_marco_con_titulo() {
        let n = Nodo::Marco { relleno: 12, arriba: 20, ancho: 150, hijo: Box::new(hoja(100, 40)) };
        // Lo de dentro y el relleno, o lo que pide el título si es más.
        assert_eq!(medir(&n).min, (150, 40 + 24 + 20));
        let c = colocar_todo(&n, Rect::new(0, 0, 300, 200));
        assert_eq!(c.hojas[0].rect, Rect::new(0, 0, 300, 200));
        assert_eq!(c.hojas[1].rect.x, 12);
        assert_eq!(c.hojas[1].rect.y, 32);
    }

    #[test]
    fn un_flujo_baja_de_linea() {
        let botones = || (0..4).map(|_| hoja(80, 30)).collect::<Vec<_>>();
        // Sin ancho sabido, una línea; pide de ancho el botón más ancho.
        let n = Nodo::Flujo { espacio: 10, al_final: true, ancho: 0, hijos: botones() };
        assert_eq!(medir(&n).min, (80, 30));
        // En 400 cabe en una línea (350), pegada a la derecha.
        let c = colocar_todo(&n, Rect::new(0, 0, 400, 30));
        assert_eq!(c.flujos, [400]);
        assert_eq!(c.hojas[0].rect, Rect::new(50, 0, 80, 30));
        // En 200, de dos en dos (170 cada línea), y con ese ancho mide dos líneas.
        let c = colocar_todo(&n, Rect::new(0, 0, 200, 70));
        assert_eq!(c.hojas[2].rect, Rect::new(30, 40, 80, 30));
        let n = Nodo::Flujo { espacio: 10, al_final: true, ancho: 200, hijos: botones() };
        assert_eq!(medir(&n).min, (80, 70));
        // Sin `al_final`, los que crecen llenan la línea.
        let n = Nodo::Flujo { espacio: 10, al_final: false, ancho: 0, hijos: alloc::vec![Nodo::Hoja(Medida::elastica(80, 30)), hoja(80, 30)] };
        let c = colocar_todo(&n, Rect::new(0, 0, 300, 30));
        assert_eq!((c.hojas[0].rect.w, c.hojas[1].rect.x), (210, 220));
        // Nunca uno encima de otro.
        for w in [60, 100, 170, 260, 400] {
            let n = Nodo::Flujo { espacio: 10, al_final: false, ancho: w, hijos: botones() };
            let alto = medir(&n).min.1;
            let r = colocar_todo(&n, Rect::new(0, 0, w, alto)).hojas;
            for a in 0..r.len() {
                for b in a + 1..r.len() {
                    assert!(r[a].rect.cruce(r[b].rect).vacio(), "se montan con {w}");
                }
            }
        }
    }
}
