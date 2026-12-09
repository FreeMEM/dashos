//! S52, parte 1 (`docs/diseño/S52-mosaico.md`): la tira de columnas de un espacio de trabajo, como la de niri, sin nada
//! de Wayland. Las columnas van de izquierda a derecha y pueden pasar del ancho de la pantalla: se ve el trozo que sigue
//! a la columna con el foco. Cada columna apila una o más ventanas, que se reparten el alto.
//!
//! El compositor guarda una `Tira` por espacio y salida, le da órdenes (las teclas, soltar una ventana arrastrada) y le
//! pide dónde va cada ventana (`disponer`).

use crate::escena::Rect;
use alloc::vec::Vec;

/// El ancho de una columna: una parte del área (en milésimas) o unos píxeles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ancho {
    Parte(u16),
    Px(i32),
}

/// Lo que se puede ajustar (Ajustes > Ventanas): el hueco entre ventanas y con los bordes, y los anchos por los que
/// pasa Super+R (en milésimas).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Medidas {
    pub hueco: i32,
    /// Los anchos de Super+R, en milésimas: los `n` primeros.
    pub anchos: [u16; 5],
    pub n: u8,
}

impl Medidas {
    /// Los anchos de Super+R que valen.
    pub fn lista(&self) -> &[u16] {
        &self.anchos[..(self.n as usize).clamp(1, 5)]
    }
}

impl Default for Medidas {
    fn default() -> Medidas {
        Medidas { hueco: 16, anchos: [333, 500, 667, 0, 0], n: 3 }
    }
}

/// Lo más estrecha que se deja una columna (en píxeles) y lo más ancha (en milésimas del área).
pub const MIN_ANCHO: i32 = 160;
pub const MAX_PARTE: u16 = 1000;
/// Lo más que caben, por si acaso: columnas en una tira y ventanas en una columna.
pub const MAX_COLUMNAS: usize = 64;
pub const MAX_APILADAS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Columna<T> {
    pub ventanas: Vec<T>,
    pub ancho: Ancho,
    /// La ventana de la columna con el foco (o la última que lo tuvo).
    pub foco: usize,
    /// Super+F: a todo el ancho, sin perder el ancho que tenía.
    pub entera: bool,
}

/// Dónde entra una ventana en la tira.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Donde {
    /// Una columna nueva tras la del foco (como niri al abrir una ventana).
    TrasFoco,
    Principio,
    Final,
    /// Una columna nueva antes o después de la columna `n`.
    Antes(usize),
    Despues(usize),
    /// Apilada al final de la columna `n` (en la mitad de arriba si `arriba`).
    En(usize, bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tira<T> {
    pub columnas: Vec<Columna<T>>,
    /// La columna con el foco.
    pub foco: usize,
    /// Cuánto se ha desplazado la vista (la x de la tira que queda en el borde izquierdo del área).
    pub vista: i32,
    centrar: bool,
    /// Tras centrar: la columna centrada y cuántas había. Mientras sigan, la vista no se recorta a los extremos.
    centrada: Option<(usize, usize)>,
}

impl<T> Default for Tira<T> {
    fn default() -> Tira<T> {
        Tira { columnas: Vec::new(), foco: 0, vista: 0, centrar: false, centrada: None }
    }
}

impl<T: Copy + PartialEq> Tira<T> {
    pub fn vacia(&self) -> bool {
        self.columnas.is_empty()
    }

    /// La columna y el sitio en ella de `v`, si está.
    pub fn esta(&self, v: T) -> Option<(usize, usize)> {
        self.columnas.iter().enumerate().find_map(|(c, col)| col.ventanas.iter().position(|&x| x == v).map(|k| (c, k)))
    }

    /// La ventana con el foco.
    pub fn enfocada(&self) -> Option<T> {
        let col = self.columnas.get(self.foco)?;
        col.ventanas.get(col.foco).copied()
    }

    /// Mete `v` (si no está ya) con el ancho de medio área, y le da el foco. `false` si no cabe.
    pub fn meter(&mut self, v: T, donde: Donde) -> bool {
        if self.esta(v).is_some() {
            return true;
        }
        let nueva = |v| Columna { ventanas: alloc::vec![v], ancho: Ancho::Parte(500), foco: 0, entera: false };
        let n = self.columnas.len();
        let sitio = match donde {
            Donde::En(c, arriba) if c < n => {
                let col = &mut self.columnas[c];
                if col.ventanas.len() >= MAX_APILADAS {
                    return false;
                }
                let k = if arriba { 0 } else { col.ventanas.len() };
                col.ventanas.insert(k, v);
                col.foco = k;
                self.foco = c;
                return true;
            }
            _ if n >= MAX_COLUMNAS => return false,
            Donde::Principio => 0,
            Donde::Final | Donde::En(..) => n,
            Donde::TrasFoco => if n == 0 { 0 } else { self.foco.min(n - 1) + 1 },
            Donde::Antes(c) => c.min(n),
            Donde::Despues(c) => (c + 1).min(n),
        };
        self.columnas.insert(sitio, nueva(v));
        self.foco = sitio;
        true
    }

    /// Saca `v`. El foco pasa a la de al lado (en la columna, la de arriba; si la columna se queda vacía, la columna de
    /// la izquierda). Devuelve si estaba.
    pub fn quitar(&mut self, v: T) -> bool {
        let Some((c, k)) = self.esta(v) else { return false };
        let col = &mut self.columnas[c];
        col.ventanas.remove(k);
        if col.ventanas.is_empty() {
            self.columnas.remove(c);
            if self.foco > c || (self.foco == c && self.foco > 0) {
                self.foco -= 1;
            }
        } else if col.foco >= k && col.foco > 0 {
            col.foco -= 1;
        }
        self.foco = self.foco.min(self.columnas.len().saturating_sub(1));
        true
    }

    /// Da el foco a `v`, si está.
    pub fn enfocar(&mut self, v: T) -> bool {
        let Some((c, k)) = self.esta(v) else { return false };
        self.foco = c;
        self.columnas[c].foco = k;
        true
    }

    /// El foco a la columna de al lado (`d` negativo, a la izquierda). La ventana que queda con él.
    pub fn foco_lado(&mut self, d: i32) -> Option<T> {
        if self.columnas.is_empty() {
            return None;
        }
        self.foco = (self.foco as i32 + d).clamp(0, self.columnas.len() as i32 - 1) as usize;
        self.enfocada()
    }

    /// El foco a la primera o a la última columna.
    pub fn foco_extremo(&mut self, ultima: bool) -> Option<T> {
        self.foco = if ultima { self.columnas.len().saturating_sub(1) } else { 0 };
        self.enfocada()
    }

    /// El foco a la ventana de arriba o de abajo de la columna.
    pub fn foco_vertical(&mut self, d: i32) -> Option<T> {
        let col = self.columnas.get_mut(self.foco)?;
        col.foco = (col.foco as i32 + d).clamp(0, col.ventanas.len() as i32 - 1) as usize;
        self.enfocada()
    }

    /// Mueve la columna con el foco `d` sitios (o al principio o al final).
    pub fn mover_columna(&mut self, d: i32) {
        if self.columnas.is_empty() {
            return;
        }
        let a = (self.foco as i32 + d).clamp(0, self.columnas.len() as i32 - 1) as usize;
        let col = self.columnas.remove(self.foco);
        self.columnas.insert(a, col);
        self.foco = a;
    }

    pub fn mover_columna_extremo(&mut self, ultima: bool) {
        let d = if ultima { self.columnas.len() as i32 } else { -(self.columnas.len() as i32) };
        self.mover_columna(d);
    }

    /// Mueve la ventana con el foco dentro de su columna (`d` negativo, hacia arriba).
    pub fn mover_ventana(&mut self, d: i32) {
        let Some(col) = self.columnas.get_mut(self.foco) else { return };
        let a = (col.foco as i32 + d).clamp(0, col.ventanas.len() as i32 - 1) as usize;
        let v = col.ventanas.remove(col.foco);
        col.ventanas.insert(a, v);
        col.foco = a;
    }

    /// Super+R: el ancho de la columna con el foco pasa al siguiente de `m.anchos` (tras el último, el primero).
    pub fn ciclar_ancho(&mut self, m: &Medidas) {
        let Some(col) = self.columnas.get_mut(self.foco) else { return };
        let ahora = match col.ancho {
            Ancho::Parte(p) => p,
            Ancho::Px(_) => 0,
        };
        let siguiente = m.lista().iter().copied().find(|&a| a > ahora + 5).unwrap_or(m.lista()[0]);
        col.ancho = Ancho::Parte(siguiente);
        col.entera = false;
    }

    /// Super+Menos y Super+Igual: el ancho, `delta` milésimas más (o menos).
    pub fn cambiar_ancho(&mut self, delta: i32, area: Rect, m: &Medidas) {
        let Some(col) = self.columnas.get_mut(self.foco) else { return };
        let ahora = match col.ancho {
            Ancho::Parte(p) => p as i32,
            Ancho::Px(px) => ((px + m.hueco) * 1000 / (area.w - m.hueco).max(1)).clamp(0, 1000),
        };
        let min = ((MIN_ANCHO + m.hueco) * 1000 / (area.w - m.hueco).max(1)).clamp(1, 1000);
        col.ancho = Ancho::Parte((ahora + delta).clamp(min, MAX_PARTE as i32) as u16);
        col.entera = false;
    }

    /// Super+F: la columna a todo el ancho, o como estaba.
    pub fn alternar_entera(&mut self) {
        if let Some(col) = self.columnas.get_mut(self.foco) {
            col.entera = !col.entera;
        }
    }

    /// Super+C: en la próxima `disponer`, la columna con el foco en el centro.
    pub fn centrar(&mut self) {
        self.centrar = true;
    }

    /// Lo que mide de ancho la columna `col` en un área de `ancho`.
    pub fn ancho_px(col: &Columna<T>, ancho: i32, m: &Medidas) -> i32 {
        let libre = ancho - 2 * m.hueco;
        let w = if col.entera {
            libre
        } else {
            match col.ancho {
                Ancho::Parte(p) => (ancho - m.hueco) * p as i32 / 1000 - m.hueco,
                Ancho::Px(px) => px,
            }
        };
        w.clamp(MIN_ANCHO.min(libre), libre.max(1))
    }

    /// Dónde va cada ventana en el área `area`: la columna con el foco siempre se ve entera (la vista se desplaza lo
    /// justo, o la centra tras `centrar`). Las que caen fuera del área van igual, fuera de ella.
    pub fn disponer(&mut self, area: Rect, m: &Medidas) -> Vec<(T, Rect)> {
        let mut xs = Vec::with_capacity(self.columnas.len());
        let mut x = m.hueco;
        for col in &self.columnas {
            let w = Self::ancho_px(col, area.w, m);
            xs.push((x, w));
            x += w + m.hueco;
        }
        let total = x;
        if self.centrada != Some((self.foco, self.columnas.len())) {
            self.centrada = None;
        }
        if let Some(&(fx, fw)) = xs.get(self.foco) {
            if core::mem::take(&mut self.centrar) {
                self.vista = fx + fw / 2 - area.w / 2;
                self.centrada = Some((self.foco, self.columnas.len()));
            } else if fx - m.hueco < self.vista {
                self.vista = fx - m.hueco;
            } else if fx + fw + m.hueco > self.vista + area.w {
                self.vista = fx + fw + m.hueco - area.w;
            }
        }
        // Sin dejar hueco en los extremos (salvo con una columna centrada): si la tira cabe entera, desde el principio.
        if self.centrada.is_none() {
            self.vista = if total <= area.w { 0 } else { self.vista.clamp(0, total - area.w) };
        }
        let mut out = Vec::new();
        for (col, &(cx, w)) in self.columnas.iter().zip(&xs) {
            let n = col.ventanas.len() as i32;
            let alto = ((area.h - m.hueco * (n + 1)) / n.max(1)).max(1);
            for (k, &v) in col.ventanas.iter().enumerate() {
                let y = area.y + m.hueco + k as i32 * (alto + m.hueco);
                out.push((v, Rect { x: area.x + cx - self.vista, y, w, h: alto }));
            }
        }
        out
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const AREA: Rect = Rect { x: 0, y: 40, w: 1000, h: 600 };

    fn de(v: &[(u32, Rect)], id: u32) -> Rect {
        v.iter().find(|x| x.0 == id).unwrap().1
    }

    #[test]
    fn meter_y_disponer() {
        let m = Medidas::default();
        let mut t: Tira<u32> = Tira::default();
        assert!(t.meter(1, Donde::TrasFoco));
        assert!(t.meter(2, Donde::TrasFoco));
        let v = t.disponer(AREA, &m);
        // Dos columnas de medio ancho: (1000 - 16) / 2 - 16 = 476, con 16 de hueco.
        assert_eq!(de(&v, 1), Rect { x: 16, y: 56, w: 476, h: 568 });
        assert_eq!(de(&v, 2), Rect { x: 508, y: 56, w: 476, h: 568 });
        assert_eq!(t.enfocada(), Some(2));
        // Una tercera: la vista se desplaza para que se vea entera.
        t.meter(3, Donde::TrasFoco);
        let v = t.disponer(AREA, &m);
        assert_eq!(t.vista, 492);
        assert_eq!(de(&v, 3).x + de(&v, 3).w + 16, 1000);
        // Volver a la primera: la vista vuelve.
        t.foco_extremo(false);
        t.disponer(AREA, &m);
        assert_eq!(t.vista, 0);
    }

    #[test]
    fn apilar_mover_y_quitar() {
        let m = Medidas::default();
        let mut t: Tira<u32> = Tira::default();
        t.meter(1, Donde::Final);
        t.meter(2, Donde::En(0, false));
        let v = t.disponer(AREA, &m);
        assert_eq!(de(&v, 1).h, (600 - 48) / 2);
        assert_eq!(de(&v, 2).y, 40 + 16 + 276 + 16);
        assert_eq!(t.foco_vertical(-1), Some(1));
        t.mover_ventana(1);
        assert_eq!(t.columnas[0].ventanas, [2, 1]);
        t.meter(3, Donde::Principio);
        assert_eq!(t.esta(3), Some((0, 0)));
        t.mover_columna(1);
        assert_eq!(t.esta(3), Some((1, 0)));
        t.mover_columna_extremo(false);
        assert_eq!(t.esta(3), Some((0, 0)));
        // Quitar la que tiene el foco: pasa a la de la izquierda (aquí no hay: la de la derecha).
        assert!(t.quitar(3));
        assert_eq!(t.columnas.len(), 1);
        assert_eq!(t.enfocada(), Some(1));
        assert!(t.quitar(1));
        assert!(t.quitar(2));
        assert!(t.vacia() && t.enfocada().is_none());
        assert!(!t.quitar(9));
    }

    #[test]
    fn anchos() {
        let m = Medidas::default();
        let mut t: Tira<u32> = Tira::default();
        t.meter(1, Donde::Final);
        t.ciclar_ancho(&m);
        assert_eq!(t.columnas[0].ancho, Ancho::Parte(667));
        t.ciclar_ancho(&m);
        assert_eq!(t.columnas[0].ancho, Ancho::Parte(333));
        t.cambiar_ancho(100, AREA, &m);
        assert_eq!(t.columnas[0].ancho, Ancho::Parte(433));
        t.cambiar_ancho(-1000, AREA, &m);
        assert_eq!(t.columnas[0].ancho, Ancho::Parte(178));
        t.alternar_entera();
        assert_eq!(de(&t.disponer(AREA, &m), 1).w, 1000 - 32);
        t.alternar_entera();
        assert_eq!(de(&t.disponer(AREA, &m), 1).w, MIN_ANCHO);
        // Centrar.
        t.meter(2, Donde::Final);
        t.meter(3, Donde::Final);
        t.foco = 1;
        t.centrar();
        let v = t.disponer(AREA, &m);
        let r = de(&v, 2);
        assert!((r.x + r.w / 2 - 500).abs() <= 1, "{:?}", r);
    }
}
