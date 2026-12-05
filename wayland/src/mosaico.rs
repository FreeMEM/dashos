//! S27 sección 10 (orden aprobado por el usuario el 2026-12-02): cada espacio de trabajo coloca sus ventanas a su
//! manera. Ideas de niri y de mango (solo su documentación: mango es GPL y de él no se toma código).
//!
//! - **Flotante** (la de serie, la del Workbench): cada ventana donde la deje el usuario.
//! - **Columnas** (como niri): una columna por ventana, de izquierda a derecha en el orden en que salieron, todas del
//!   alto que queda. Cada una con su ancho por pasos (1/3, 1/2, 2/3 y entera; Super+R). Lo que no cabe sigue a la
//!   derecha, fuera del monitor, y la tira se desplaza para que la del teclado se vea entera.
//! - **Maestro y pila** (como mango): la primera, grande a la izquierda; las demás, una sobre otra a la derecha.
//! - **Rejilla**: filas iguales; cada fila reparte su ancho entre las suyas.
//! - **Monóculo**: todas del tamaño entero, una encima de otra; se ve la que tiene el teclado.
//!
//! Entran en el reparto las ventanas de primer nivel del espacio que se ve, en pantalla, que no flotan: ni marcadas
//! (Super+F, o al arrastrarlas por su barra), ni maximizadas, ni de tamaño fijo (un diálogo), ni emergentes, ni de
//! la caja Amiga (sus ventanas no cambian de tamaño cuando se les pide). Cada
//! una, en la salida donde está. Tras cada tanda de mensajes (`revisar_mosaico`, como `revisar_espacios`) se
//! reparte otra vez y se dice su sitio y su tamaño solo a las que cambian.
//!
//! Teclas: Super+T la disposición siguiente del espacio, Super+F flota o vuelve al reparto, Super+Izquierda y
//! Super+Derecha pasan el teclado a la ventana de al lado (en el orden del reparto), Super+R el ancho siguiente de la
//! columna (en columnas).

use alloc::vec::Vec;

use super::{decoracion, Cliente, Entrada, Escena, Rect, MAX_ESPACIOS};
use crate::shm::Memorias;

/// Lo que queda libre entre las ventanas y alrededor.
pub const HUECO: i32 = 8;
/// Los anchos de una columna, en tercios del ancho que queda (Super+R pasa al siguiente): 1/3, 1/2, 2/3 y entera.
pub const ANCHOS: [(i32, i32); 4] = [(1, 3), (1, 2), (2, 3), (1, 1)];
/// El ancho con que nace una columna: la mitad.
pub const ANCHO_DE_SERIE: u8 = 1;
/// La parte del ancho para la ventana maestra, en centésimas.
pub const MAESTRA: i32 = 55;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Disposicion {
    #[default]
    Flotante,
    Columnas,
    MaestroPila,
    Rejilla,
    Monoculo,
}

impl Disposicion {
    pub const TODAS: [Disposicion; 5] = [Disposicion::Flotante, Disposicion::Columnas, Disposicion::MaestroPila, Disposicion::Rejilla, Disposicion::Monoculo];

    /// La que va detrás (Super+T), y tras la última, la primera.
    pub fn siguiente(self) -> Disposicion {
        let i = Self::TODAS.iter().position(|&d| d == self).unwrap_or(0);
        Self::TODAS[(i + 1) % Self::TODAS.len()]
    }

    pub fn nombre(self) -> &'static str {
        match self {
            Disposicion::Flotante => "flotante",
            Disposicion::Columnas => "columnas",
            Disposicion::MaestroPila => "maestro y pila",
            Disposicion::Rejilla => "rejilla",
            Disposicion::Monoculo => "monóculo",
        }
    }
}

/// Lo del reparto que es de la escena: la disposición y el desplazamiento de las columnas de cada espacio.
#[derive(Debug, Default)]
pub struct Mosaico {
    pub disposiciones: [Disposicion; MAX_ESPACIOS as usize],
    /// Columnas: cuánto se ha desplazado la tira hacia la izquierda, por espacio.
    desplazamientos: [i32; MAX_ESPACIOS as usize],
    /// El turno de la próxima ventana que sale: el orden del reparto.
    turnos: u64,
    /// Los cambios de disposición por decir (espacio y la nueva): quien atiende los apunta.
    pub cambios: Vec<(u32, Disposicion)>,
}

impl Mosaico {
    pub fn disposicion(&self, espacio: u32) -> Disposicion {
        self.disposiciones.get(espacio.wrapping_sub(1) as usize).copied().unwrap_or_default()
    }

    /// El turno de una ventana que sale ahora.
    pub fn turno(&mut self) -> u64 {
        self.turnos += 1;
        self.turnos
    }
}

/// Encoge `r` el hueco por cada lado.
fn dentro(r: Rect) -> Rect {
    Rect { x: r.x + HUECO, y: r.y + HUECO, w: (r.w - 2 * HUECO).max(1), h: (r.h - 2 * HUECO).max(1) }
}

/// Parte `largo` en `n` trozos con `HUECO` entre ellos: el principio y el largo de cada uno (el último se lleva el
/// resto de la división).
fn partir(desde: i32, largo: i32, n: i32) -> Vec<(i32, i32)> {
    let n = n.max(1);
    let util = (largo - HUECO * (n - 1)).max(n);
    let cada = util / n;
    (0..n).map(|k| (desde + k * (cada + HUECO), if k == n - 1 { util - cada * (n - 1) } else { cada })).collect()
}

/// El sitio de `n` ventanas en `area` (lo que dejan las barras de una salida), en el orden del reparto. `foco` es la
/// del teclado; `anchos`, el paso de ancho de cada una (columnas); `desplazamiento`, el de la tira (columnas: se
/// cambia para que la del teclado se vea entera). Flotante: nada.
pub fn repartir(d: Disposicion, n: usize, area: Rect, foco: Option<usize>, anchos: &[u8], desplazamiento: &mut i32) -> Vec<Rect> {
    if n == 0 || d == Disposicion::Flotante {
        return Vec::new();
    }
    let a = dentro(area);
    match d {
        Disposicion::Flotante => Vec::new(),
        Disposicion::Monoculo => alloc::vec![a; n],
        Disposicion::MaestroPila => {
            if n == 1 {
                return alloc::vec![a];
            }
            let wm = ((a.w - HUECO) * MAESTRA / 100).max(1);
            let mut v = alloc::vec![Rect { x: a.x, y: a.y, w: wm, h: a.h }];
            let xp = a.x + wm + HUECO;
            let wp = (a.x + a.w - xp).max(1);
            v.extend(partir(a.y, a.h, n as i32 - 1).into_iter().map(|(y, h)| Rect { x: xp, y, w: wp, h }));
            v
        }
        Disposicion::Rejilla => {
            let mut cols = 1;
            while cols * cols < n {
                cols += 1;
            }
            let filas = n.div_ceil(cols);
            let mut v = Vec::with_capacity(n);
            for (f, (y, h)) in partir(a.y, a.h, filas as i32).into_iter().enumerate() {
                let en_fila = (n - f * cols).min(cols);
                v.extend(partir(a.x, a.w, en_fila as i32).into_iter().map(|(x, w)| Rect { x, y, w, h }));
            }
            v
        }
        Disposicion::Columnas => {
            // Cada columna, de su ancho (sin contar el hueco que la sigue), una tras otra desde el borde izquierdo.
            let ancho = |k: usize| {
                let (p, q) = ANCHOS[anchos.get(k).copied().unwrap_or(ANCHO_DE_SERIE).min(ANCHOS.len() as u8 - 1) as usize];
                ((a.w + HUECO) * p / q - HUECO).max(1)
            };
            let mut xs = Vec::with_capacity(n);
            let mut x = 0;
            for k in 0..n {
                xs.push((x, ancho(k)));
                x += ancho(k) + HUECO;
            }
            let total = x - HUECO;
            // La del teclado, entera a la vista; y sin dejar hueco a la derecha si todo cabe.
            if let Some(f) = foco.filter(|&f| f < n) {
                let (fx, fw) = xs[f];
                if fx - *desplazamiento < 0 {
                    *desplazamiento = fx;
                } else if fx + fw - *desplazamiento > a.w {
                    *desplazamiento = fx + fw - a.w;
                }
            }
            *desplazamiento = (*desplazamiento).min(total - a.w).max(0);
            xs.into_iter().map(|(x, w)| Rect { x: a.x + x - *desplazamiento, y: a.y, w, h: a.h }).collect()
        }
    }
}

impl<M: Memorias> Escena<M> {
    /// Las ventanas que entran en el reparto del espacio que se ve, en la salida `i`, por turno: cada una con su
    /// superficie, su papel, su turno y su ancho.
    fn del_reparto(&self, i: usize) -> Vec<((Cliente, u32), u32, u64, u8)> {
        let mut v = Vec::new();
        for &(c, sup) in &self.orden {
            // Las ventanas de la caja Amiga no cambian de tamaño cuando se les pide: flotan siempre.
            if self.oculto(c) || self.de_caja_amiga.contains(&c) {
                continue;
            }
            let Some(cli) = self.clientes.get(&c) else { continue };
            let Some(s) = cli.superficies.get(&sup) else { continue };
            let (Some(rol), Some(_)) = (s.rol, s.sitio) else { continue };
            let Some(x) = cli.xdg.get(&rol) else { continue };
            let fijo = x.maximo.0 > 0 && x.maximo.1 > 0 && x.minimo == x.maximo;
            if x.toplevel.is_none() || x.emergente.is_some() || x.espacio != self.espacio || x.flotante || x.antes_de_maximizar.is_some() || fijo {
                continue;
            }
            // La salida: la de su sitio de reparto si lo tiene (no cambia al desplazar las columnas), si no la que más
            // tapa.
            let salida = match x.en_mosaico {
                Some(r) => self.salida_de(r),
                None => decoracion::ventana_de(cli, sup).map_or(0, |r| self.salida_de(r)),
            };
            if salida == i {
                v.push(((c, sup), rol, x.turno, x.ancho_columna));
            }
        }
        v.sort_by_key(|e| e.2);
        v
    }

    /// Reparte otra vez las ventanas del espacio que se ve y dice su sitio y su tamaño a las que cambian (a
    /// `pendientes`). Quien atiende lo llama tras cada tanda de mensajes.
    pub fn revisar_mosaico(&mut self) {
        let espacio = self.espacio;
        let d = self.mosaico.disposicion(espacio);
        if d == Disposicion::Flotante || self.bloqueo.is_some() {
            return;
        }
        for i in 0..self.salidas.len().max(1) {
            let lista = self.del_reparto(i);
            if lista.is_empty() {
                continue;
            }
            let foco = self.teclado.and_then(|t| lista.iter().position(|e| e.0 == t));
            let anchos: Vec<u8> = lista.iter().map(|e| e.3).collect();
            let k = (espacio - 1) as usize;
            let mut desp = self.mosaico.desplazamientos[k];
            let sitios = repartir(d, lista.len(), self.area_de(i), foco, &anchos, &mut desp);
            self.mosaico.desplazamientos[k] = desp;
            for (((c, sup), rol, _, _), r) in lista.into_iter().zip(sitios) {
                self.poner_en_mosaico((c, sup), rol, r);
            }
        }
    }

    /// Pone la ventana en `r` (con su barra de DashOS, si la lleva) y le pide ese tamaño, si no estaba ya.
    fn poner_en_mosaico(&mut self, (c, sup): (Cliente, u32), rol: u32, r: Rect) {
        let Some(cli) = self.clientes.get_mut(&c) else { return };
        let barra = if decoracion::con_barra(cli, sup) { decoracion::ALTO_BARRA } else { 0 };
        let antes = decoracion::ventana_de(cli, sup);
        let Some(x) = cli.xdg.get_mut(&rol) else { return };
        if x.en_mosaico == Some(r) {
            return;
        }
        x.en_mosaico = Some(r);
        let g = x.geometria.unwrap_or_default();
        let (ancho, alto) = x.limitar((r.w, (r.h - barra).max(1)));
        if let Some(s) = cli.superficies.get_mut(&sup) {
            s.sitio = Some((r.x - g.x, r.y + barra - g.y));
        }
        let despues = decoracion::ventana_de(cli, sup);
        self.danos.extend(antes.into_iter().chain(despues));
        self.danos.push(r);
        self.pendientes.push((c, Entrada::Configura { xdg: rol, ancho, alto, maximizada: false }));
    }

    /// Cambia la disposición del espacio `espacio`. Las ventanas se reparten otra vez desde cero (las que el usuario
    /// movió estando en flotante también).
    pub fn poner_disposicion(&mut self, espacio: u32, d: Disposicion) {
        if !(1..=MAX_ESPACIOS).contains(&espacio) {
            return;
        }
        let k = (espacio - 1) as usize;
        if self.mosaico.disposiciones[k] == d {
            return;
        }
        self.mosaico.disposiciones[k] = d;
        self.mosaico.desplazamientos[k] = 0;
        for cli in self.clientes.values_mut() {
            for x in cli.xdg.values_mut().filter(|x| x.espacio == espacio) {
                x.en_mosaico = None;
            }
        }
        self.mosaico.cambios.push((espacio, d));
    }

    /// Super+T: la disposición siguiente del espacio que se ve.
    pub fn siguiente_disposicion(&mut self) {
        let d = self.mosaico.disposicion(self.espacio).siguiente();
        self.poner_disposicion(self.espacio, d);
    }

    /// Super+F: la ventana con el teclado flota (se queda donde está, con su tamaño) o vuelve al reparto.
    pub fn alternar_flotante(&mut self) {
        if self.mosaico.disposicion(self.espacio) == Disposicion::Flotante {
            return;
        }
        let Some((c, sup)) = self.teclado else { return };
        let Some(x) = self.xdg_de_mut((c, sup)) else { return };
        x.flotante = !x.flotante;
        x.en_mosaico = None;
    }

    /// Al arrastrar una ventana repartida por su barra (o con Super), sale del reparto y se queda flotando donde se
    /// suelte (S10: "arrastrar saca una ventana del mosaico").
    pub fn sacar_del_mosaico(&mut self, v: (Cliente, u32)) {
        if self.mosaico.disposicion(self.espacio) == Disposicion::Flotante {
            return;
        }
        if let Some(x) = self.xdg_de_mut(v).filter(|x| x.en_mosaico.is_some()) {
            x.flotante = true;
            x.en_mosaico = None;
        }
    }

    /// Super+R: el ancho siguiente de la columna con el teclado (en columnas).
    pub fn ancho_siguiente(&mut self) {
        if self.mosaico.disposicion(self.espacio) != Disposicion::Columnas {
            return;
        }
        let Some(v) = self.teclado else { return };
        if let Some(x) = self.xdg_de_mut(v) {
            x.ancho_columna = (x.ancho_columna + 1) % ANCHOS.len() as u8;
        }
    }

    /// Super+Izquierda y Super+Derecha: el teclado a la ventana de al lado en el reparto de su salida. Si lo tiene una
    /// que flota (o ninguna), a la última (izquierda) o a la primera (derecha) del reparto de la salida del cursor. En
    /// flotante, o sin ninguna en el reparto, `false` (la tecla sigue a la ventana, como antes).
    pub fn foco_al_lado(&mut self, derecha: bool, out: &mut Vec<(Cliente, Entrada)>) -> bool {
        if self.mosaico.disposicion(self.espacio) == Disposicion::Flotante {
            return false;
        }
        let t = self.teclado;
        for i in 0..self.salidas.len().max(1) {
            let lista = self.del_reparto(i);
            let Some(p) = lista.iter().position(|e| Some(e.0) == t) else { continue };
            let otra = if derecha { p + 1 } else { p.wrapping_sub(1) };
            if let Some(&(v, _, _, _)) = lista.get(otra) {
                self.activar(v, out);
            }
            return true;
        }
        let i = self.salida_en(self.cursor.0, self.cursor.1).unwrap_or(0);
        let lista = self.del_reparto(i);
        let Some(&(v, _, _, _)) = (if derecha { lista.first() } else { lista.last() }) else { return false };
        self.activar(v, out);
        true
    }

    fn xdg_de_mut(&mut self, (c, sup): (Cliente, u32)) -> Option<&mut super::Xdg> {
        let cli = self.clientes.get_mut(&c)?;
        let rol = cli.superficies.get(&sup)?.rol?;
        cli.xdg.get_mut(&rol)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const AREA: Rect = Rect { x: 0, y: 40, w: 1000, h: 600 };

    fn rep(d: Disposicion, n: usize, foco: Option<usize>, anchos: &[u8]) -> (Vec<Rect>, i32) {
        let mut desp = 0;
        let v = repartir(d, n, AREA, foco, anchos, &mut desp);
        (v, desp)
    }

    /// Nada se sale del área (salvo las columnas que no caben) ni se pisa con otra.
    fn sin_pisarse(v: &[Rect]) {
        for (i, a) in v.iter().enumerate() {
            assert!(a.x >= AREA.x + HUECO && a.y >= AREA.y + HUECO, "{a:?}");
            assert!(a.x + a.w <= AREA.x + AREA.w - HUECO && a.y + a.h <= AREA.y + AREA.h - HUECO, "{a:?}");
            for b in &v[i + 1..] {
                assert!(a.cruce(*b).vacio(), "{a:?} pisa {b:?}");
            }
        }
    }

    #[test]
    fn flotante_no_coloca() {
        assert!(rep(Disposicion::Flotante, 3, None, &[]).0.is_empty());
    }

    #[test]
    fn una_sola_llena_el_area() {
        for d in [Disposicion::MaestroPila, Disposicion::Rejilla, Disposicion::Monoculo] {
            assert_eq!(rep(d, 1, None, &[]).0, alloc::vec![Rect { x: 8, y: 48, w: 984, h: 584 }], "{d:?}");
        }
        // En columnas, la mitad.
        assert_eq!(rep(Disposicion::Columnas, 1, Some(0), &[]).0[0].w, 488);
    }

    #[test]
    fn maestro_y_pila() {
        let (v, _) = rep(Disposicion::MaestroPila, 3, None, &[]);
        sin_pisarse(&v);
        assert_eq!(v[0], Rect { x: 8, y: 48, w: 536, h: 584 });
        assert_eq!(v[1], Rect { x: 552, y: 48, w: 440, h: 288 });
        assert_eq!(v[2], Rect { x: 552, y: 344, w: 440, h: 288 });
    }

    #[test]
    fn rejilla() {
        for n in 2..=10 {
            let (v, _) = rep(Disposicion::Rejilla, n, None, &[]);
            assert_eq!(v.len(), n);
            sin_pisarse(&v);
        }
        // Cinco: tres arriba y dos abajo, más anchas.
        let (v, _) = rep(Disposicion::Rejilla, 5, None, &[]);
        assert_eq!(v[0].y, v[2].y);
        assert!(v[3].y > v[0].y && v[3].w > v[0].w);
    }

    #[test]
    fn monoculo_todas_iguales() {
        let (v, _) = rep(Disposicion::Monoculo, 4, Some(2), &[]);
        assert!(v.iter().all(|r| *r == v[0]));
    }

    #[test]
    fn columnas_caben_y_se_desplazan() {
        // Dos a la mitad caben: sin desplazar, una tras otra.
        let (v, d) = rep(Disposicion::Columnas, 2, Some(1), &[]);
        sin_pisarse(&v);
        assert_eq!((d, v[1].x), (0, 8 + 488 + 8));
        // Cuatro: la del teclado (la última) se ve entera, pegada a la derecha.
        let (v, d) = rep(Disposicion::Columnas, 4, Some(3), &[]);
        assert!(d > 0);
        assert_eq!(v[3].x + v[3].w, AREA.w - HUECO);
        assert!(v[0].x + v[0].w <= AREA.x + HUECO, "la primera queda fuera por la izquierda");
        // Y al volver a la primera, la tira vuelve al principio.
        let mut desp = d;
        let v = repartir(Disposicion::Columnas, 4, AREA, Some(0), &[], &mut desp);
        assert_eq!((desp, v[0].x), (0, 8));
    }

    #[test]
    fn columnas_con_sus_anchos() {
        // Un tercio, entera: la entera ocupa todo lo que queda.
        let (v, _) = rep(Disposicion::Columnas, 2, Some(1), &[0, 3]);
        assert_eq!(v[1].w, 984);
        assert_eq!(v[1].x, 8);
        // Tres de un tercio llenan el ancho justo.
        let (v, d) = rep(Disposicion::Columnas, 3, Some(2), &[0, 0, 0]);
        assert_eq!(d, 0);
        sin_pisarse(&v);
        assert!(v[2].x + v[2].w >= AREA.w - HUECO - 2);
    }

    #[test]
    fn siguiente_da_la_vuelta() {
        let mut d = Disposicion::Flotante;
        for _ in 0..Disposicion::TODAS.len() {
            d = d.siguiente();
        }
        assert_eq!(d, Disposicion::Flotante);
    }
}
