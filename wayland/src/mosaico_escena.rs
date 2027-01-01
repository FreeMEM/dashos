//! S52, parte 2 (`docs/diseño/S52-mosaico.md`): la tira de columnas de cada espacio de trabajo y salida, en el
//! compositor. El modelo (sin Wayland) es `crate::mosaico`; aquí se decide qué ventanas entran, se colocan (su sitio y
//! su tamaño, por `configure`) y se atienden las teclas, las del niri del usuario.
//!
//! - **Entrar**: Super+Mayús+T, o al salir en pantalla si su espacio tiene las nuevas en mosaico (Super+Alt+T lo
//!   cambia). No entran los emergentes, las de tamaño fijo (mínimo igual al máximo) ni las de pantalla completa.
//! - **Salir**: Super+Mayús+T otra vez, o arrastrarla (S52, parte 3). Vuelve a su sitio y a su tamaño de antes.
//! - **Arrastrar** (S52, parte 3): mientras se arrastra una ventana, una guía translúcida en el color del tema dice
//!   dónde caería al soltar (`guia_en`): un borde del área, una esquina, arriba (maximizar) o una columna de la tira.
//! - **Revisar**: tras cada tanda de mensajes (`revisar_mosaico`), las que ya no están, o cambiaron de espacio, salen;
//!   las nuevas entran si toca; la que tiene el teclado se enfoca en su tira, y se recoloca lo que cambió.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use super::{decoracion, Cliente, Entrada, Escena, Rect, MAX_ESPACIOS};
use crate::mosaico::{Donde, Medidas, Tira};
use crate::shm::Memorias;

type Ventana = (Cliente, u32);
/// (espacio de trabajo, salida).
type Llave = (u32, usize);

// Las teclas (evdev).
const KEY_Q: u32 = 16;
const KEY_R: u32 = 19;
const KEY_T: u32 = 20;
const KEY_U: u32 = 22;
const KEY_I: u32 = 23;
const KEY_REPAG: u32 = 104;
const KEY_AVPAG: u32 = 109;
const KEY_F: u32 = 33;
const KEY_H: u32 = 35;
const KEY_J: u32 = 36;
const KEY_K: u32 = 37;
const KEY_L: u32 = 38;
const KEY_C: u32 = 46;
const KEY_V: u32 = 47;
const KEY_MENOS: u32 = 12;
const KEY_IGUAL: u32 = 13;
const KEY_INICIO: u32 = 102;
const KEY_ARRIBA: u32 = 103;
const KEY_IZQUIERDA: u32 = 105;
const KEY_DERECHA: u32 = 106;
const KEY_FIN: u32 = 107;
const KEY_ABAJO: u32 = 108;
// Los modificadores, como en `Escena::mods`.
const MAYUS: u8 = 1;
const CTRL: u8 = 4;
const ALT: u8 = 8;

/// Lo que hace soltar una ventana que se arrastra en una guía.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guia {
    /// A la tira `Llave`, donde dice `Donde`.
    Tira(Llave, Donde),
    /// Maximizada, flotando (el borde de arriba).
    Maximizar,
}

/// Entre dos cambios de espacio con Super y la rueda, como mínimo (como niri), en milisegundos.
pub const PAUSA_RUEDA_MS: u32 = 150;

/// Lo ancho de la franja de cada borde del área que lleva a una guía, en píxeles.
pub const BORDE_GUIA: i32 = 32;
/// La opacidad del relleno de la guía (de 255); su borde, de `BORDE_ANCHO` píxeles, es opaco.
pub const ALFA_GUIA: u32 = 0x70;
pub const BORDE_ANCHO: i32 = 3;

#[derive(Default)]
pub struct Estado {
    pub tiras: BTreeMap<Llave, Tira<Ventana>>,
    pub medidas: Medidas,
    /// Bit n-1: en el espacio n, las ventanas nuevas entran en la tira.
    pub nuevas_en_mosaico: u32,
    /// Lo que tenía cada una al entrar: su sitio y el tamaño de su geometría, para volver al salir.
    antes: BTreeMap<Ventana, ((i32, i32), (i32, i32))>,
    /// El último tamaño que se pidió a cada una (para no repetir el `configure`).
    pedido: BTreeMap<Ventana, (i32, i32)>,
    /// Las que acaban de salir en pantalla (las pone quien las coloca).
    pub nuevas: Vec<Ventana>,
    /// Lo que pasó, para la consola (como el dock).
    pub registro: Vec<String>,
    /// La guía que se ve mientras se arrastra una ventana, y lo que ocupa en la pantalla.
    pub guia: Option<(Guia, Rect)>,
    /// Cuándo cambió de espacio la rueda por última vez (`reloj_ms`).
    rueda_ms: Option<u32>,
    /// Ajustes > Ventanas: arrastrar no enseña guías (ni suelta en ellas).
    pub sin_guias: bool,
}

/// Lo más largo que se acepta del texto de Ajustes > Ventanas.
pub const MAX_AJUSTE: usize = 512;

/// Lo que dice el texto de Ajustes > Ventanas (`dashos_tema_v1.ventanas`, el de `ENV:windows`): lo que no sale, `None`.
/// Las claves (S53, en inglés): `tiling` (los espacios con las nuevas en la tira), `gap`, `widths` (en milésimas) y
/// `guides` (`yes` o `no`; también `1` o `0`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AjusteVentanas {
    pub mosaico: Option<u32>,
    pub hueco: Option<i32>,
    /// De menor a mayor.
    pub anchos: Option<Vec<u16>>,
    pub guias: Option<bool>,
}

impl AjusteVentanas {
    /// Lee el texto; `Err` con el motivo si algo no vale (una clave que no se conoce se deja, para versiones nuevas).
    pub fn entender(texto: &str) -> Result<Self, &'static str> {
        if texto.len() > MAX_AJUSTE {
            return Err("ajuste demasiado largo");
        }
        let mut a = AjusteVentanas::default();
        for linea in texto.lines() {
            let linea = linea.trim();
            if linea.is_empty() || linea.starts_with('#') {
                continue;
            }
            let Some((clave, valor)) = linea.split_once('=') else { return Err("línea sin =") };
            let valor = valor.trim();
            let lista = || valor.split(',').map(str::trim).filter(|x| !x.is_empty());
            match clave.trim() {
                "tiling" => {
                    let mut bits = 0u32;
                    for n in lista() {
                        let n: u32 = n.parse().map_err(|_| "espacio que no es un número")?;
                        if !(1..=MAX_ESPACIOS).contains(&n) {
                            return Err("espacio fuera de 1 a 9");
                        }
                        bits |= 1 << (n - 1);
                    }
                    a.mosaico = Some(bits);
                }
                "gap" => {
                    let h: i32 = valor.parse().map_err(|_| "hueco que no es un número")?;
                    if !(0..=64).contains(&h) {
                        return Err("hueco fuera de 0 a 64");
                    }
                    a.hueco = Some(h);
                }
                "widths" => {
                    let mut v = Vec::new();
                    for x in lista() {
                        let x: u16 = x.parse().map_err(|_| "ancho que no es un número")?;
                        if !(100..=1000).contains(&x) {
                            return Err("ancho fuera de 100 a 1000");
                        }
                        v.push(x);
                    }
                    if v.is_empty() || v.len() > 5 {
                        return Err("de uno a cinco anchos");
                    }
                    v.sort_unstable();
                    v.dedup();
                    a.anchos = Some(v);
                }
                "guides" => a.guias = Some(matches!(valor, "1" | "yes" | "sí" | "si")),
                _ => {}
            }
        }
        Ok(a)
    }
}

impl<M: Memorias> Escena<M> {
    /// La tira en la que está `v`.
    fn llave_de(&self, v: Ventana) -> Option<Llave> {
        self.tr.tiras.iter().find(|(_, t)| t.esta(v).is_some()).map(|(k, _)| *k)
    }

    /// Si `v` puede entrar: una ventana en pantalla, ni emergente, ni de tamaño fijo, ni a pantalla completa. Su llave.
    fn llave_para(&self, (c, sup): Ventana) -> Option<Llave> {
        let cli = self.clientes.get(&c)?;
        let s = cli.superficies.get(&sup)?;
        let x = cli.xdg.get(&s.rol?)?;
        let fija = x.maximo.0 > 0 && x.maximo == x.minimo;
        if x.toplevel.is_none() || x.emergente.is_some() || x.espacio == 0 || s.sitio.is_none() || fija || x.antes_de_pantalla.is_some() {
            return None;
        }
        let salida = super::rect_de(cli, sup).map_or(0, |r| self.salida_de(r));
        Some((x.espacio, salida))
    }

    /// Mete `v` en la tira de su espacio y su salida. `false` si no puede entrar.
    pub fn meter_en_tira(&mut self, v: Ventana, donde: Donde) -> bool {
        match self.llave_para(v) {
            Some(llave) => self.meter_en(v, llave, donde),
            None => false,
        }
    }

    /// Mete `v` en la tira `llave` (la de la salida donde se suelta, al arrastrar).
    fn meter_en(&mut self, v: Ventana, llave: Llave, donde: Donde) -> bool {
        if self.llave_de(v).is_some() {
            return true;
        }
        if self.llave_para(v).is_none() {
            return false;
        }
        // Maximizada, primero se devuelve (su sitio de antes es el que se recuerda).
        let cli = self.clientes.get_mut(&v.0).unwrap();
        let s = cli.superficies.get(&v.1).unwrap();
        let (rol, mut sitio) = (s.rol.unwrap(), s.sitio.unwrap());
        let x = cli.xdg.get_mut(&rol).unwrap();
        if let Some(a) = x.antes_de_maximizar.take() {
            sitio = a;
        }
        let g = x.geometria.map(|g| (g.w, g.h));
        // Sin geometría dicha, lo que mide su búfer.
        let g = g.or_else(|| super::rect_de(&self.clientes[&v.0], v.1).map(|r| (r.w, r.h))).unwrap_or((0, 0));
        if !self.tr.tiras.entry(llave).or_default().meter(v, donde) {
            return false;
        }
        self.tr.antes.insert(v, (sitio, g));
        self.tr.registro.push(alloc::format!("a la tira del espacio {} (salida {}): {}", llave.0, llave.1, self.tr.tiras[&llave].columnas.len()));
        self.recolocar(llave);
        true
    }

    /// Saca `v` de su tira: vuelve a su sitio y a su tamaño de antes (encima de todo, con el teclado). Las demás
    /// cierran el hueco.
    pub fn sacar_de_tira(&mut self, v: Ventana) {
        let Some(llave) = self.llave_de(v) else { return };
        if let Some(t) = self.tr.tiras.get_mut(&llave) {
            t.quitar(v);
        }
        self.tr.pedido.remove(&v);
        if let Some((sitio, (w, h))) = self.tr.antes.remove(&v)
            && let Some(cli) = self.clientes.get_mut(&v.0)
            && let Some(rol) = cli.superficies.get(&v.1).and_then(|s| s.rol)
        {
            let antes = decoracion::ventana_de(cli, v.1);
            if let Some(s) = cli.superficies.get_mut(&v.1) {
                s.sitio = Some(sitio);
            }
            self.danos.extend(antes);
            self.danos.extend(decoracion::ventana_de(&self.clientes[&v.0], v.1));
            // 0 x 0: que elija ella (la que no dijo su geometría).
            self.pendientes.push((v.0, Entrada::Configura { xdg: rol, ancho: w, alto: h, maximizada: false }));
        }
        self.tr.registro.push(alloc::format!("fuera de la tira del espacio {}", llave.0));
        self.recolocar(llave);
    }

    /// Al empezar a arrastrar una ventana de la tira: sale de ella donde está (sigue al cursor) y vuelve a su tamaño de
    /// antes. Las demás cierran el hueco.
    pub fn al_arrastrar(&mut self, v: Ventana) {
        let Some(llave) = self.llave_de(v) else { return };
        if let Some(t) = self.tr.tiras.get_mut(&llave) {
            t.quitar(v);
        }
        self.tr.pedido.remove(&v);
        if let Some((_, (w, h))) = self.tr.antes.remove(&v)
            && let Some(rol) = self.clientes.get(&v.0).and_then(|cli| cli.superficies.get(&v.1)).and_then(|s| s.rol)
        {
            self.pendientes.push((v.0, Entrada::Configura { xdg: rol, ancho: w, alto: h, maximizada: false }));
        }
        self.tr.registro.push(alloc::format!("fuera de la tira del espacio {}, arrastrándola", llave.0));
        self.recolocar(llave);
    }

    /// La guía de soltar `v` con el cursor en (`x`, `y`), y lo que ocuparía. Ninguna si `v` no puede entrar en una tira
    /// (emergente, de tamaño fijo) o el cursor no cae en ninguna.
    pub fn guia_en(&self, v: Ventana, x: i32, y: i32) -> Option<(Guia, Rect)> {
        self.llave_para(v)?;
        let salida = self.salida_en(x, y)?;
        let a = self.area_de(salida);
        if !a.tiene(x, y) {
            return None;
        }
        let llave = (self.espacio, salida);
        let h = self.tr.medidas.hueco;
        let tira = self.tr.tiras.get(&llave).filter(|t| t.esta(v).is_none() || t.columnas.len() > 1);
        let n = tira.map_or(0, |t| t.columnas.len());
        let (izq, der) = (x < a.x + BORDE_GUIA, x >= a.x + a.w - BORDE_GUIA);
        let (arr, abj) = (y < a.y + BORDE_GUIA, y >= a.y + a.h - BORDE_GUIA);
        let ancho = ((a.w - 3 * h) / 2).max(1);
        let col_izq = Rect { x: a.x + h, y: a.y + h, w: ancho, h: (a.h - 2 * h).max(1) };
        let col_der = Rect { x: a.x + a.w - h - ancho, ..col_izq };
        let mitad = |r: Rect, arriba: bool| {
            let m = (r.h - h) / 2;
            if arriba { Rect { h: m, ..r } } else { Rect { y: r.y + r.h - m, h: m, ..r } }
        };
        let g = |d| Guia::Tira(llave, d);
        Some(match (izq, der, arr, abj) {
            (true, _, true, _) if n > 0 => (g(Donde::En(0, true)), mitad(col_izq, true)),
            (true, _, _, true) if n > 0 => (g(Donde::En(0, false)), mitad(col_izq, false)),
            (_, true, true, _) if n > 0 => (g(Donde::En(n - 1, true)), mitad(col_der, true)),
            (_, true, _, true) if n > 0 => (g(Donde::En(n - 1, false)), mitad(col_der, false)),
            (true, ..) => (g(Donde::Principio), col_izq),
            (_, true, ..) => (g(Donde::Final), col_der),
            (_, _, true, _) => (Guia::Maximizar, Rect { x: a.x + h, y: a.y + h, w: a.w - 2 * h, h: a.h - 2 * h }),
            _ => {
                // Sobre una columna de la tira (otra ventana): antes, después o debajo de ella.
                let mut t = tira?.clone();
                let sitios = t.disponer(a, &self.tr.medidas);
                let (w, _) = sitios.iter().find(|(w, r)| *w != v && r.tiene(x, y))?;
                let (ci, _) = t.esta(*w)?;
                let suyas: Vec<Rect> = sitios.iter().filter(|(w, _)| *w != v && t.esta(*w).map(|e| e.0) == Some(ci)).map(|e| e.1).collect();
                let arriba = suyas.iter().map(|r| r.y).min()?;
                let abajo = suyas.iter().map(|r| r.y + r.h).max()?;
                let col = Rect { x: suyas[0].x, y: arriba, w: suyas[0].w, h: abajo - arriba };
                // La columna sin la que se arrastra (si estaba en ella, ya salió al empezar).
                let ci = if t.esta(v).is_some_and(|e| e.0 < ci) { ci - 1 } else { ci };
                if y >= col.y + col.h * 3 / 4 {
                    (g(Donde::En(ci, false)), mitad(col, false))
                } else if x < col.x + col.w / 2 {
                    (g(Donde::Antes(ci)), Rect { w: col.w / 2, ..col })
                } else {
                    (g(Donde::Despues(ci)), Rect { x: col.x + col.w - col.w / 2, w: col.w / 2, ..col })
                }
            }
        })
    }

    /// Ajustes > Ventanas, del centro de control: lo que diga, y las tiras otra vez en su sitio.
    pub fn poner_ajuste_ventanas(&mut self, a: &AjusteVentanas) {
        if let Some(b) = a.mosaico {
            self.tr.nuevas_en_mosaico = b;
        }
        if let Some(h) = a.hueco {
            self.tr.medidas.hueco = h;
        }
        if let Some(v) = &a.anchos {
            let mut anchos = [0u16; 5];
            for (d, o) in anchos.iter_mut().zip(v) {
                *d = *o;
            }
            self.tr.medidas.anchos = anchos;
            self.tr.medidas.n = v.len().min(5) as u8;
        }
        if let Some(g) = a.guias {
            self.tr.sin_guias = !g;
        }
        self.tr.registro.push(alloc::format!(
            "ajustes: mosaico {:#b}, hueco {}, anchos {:?}, guías {}",
            self.tr.nuevas_en_mosaico,
            self.tr.medidas.hueco,
            self.tr.medidas.lista(),
            if self.tr.sin_guias { "no" } else { "sí" }
        ));
        let llaves: Vec<Llave> = self.tr.tiras.keys().copied().collect();
        for k in llaves {
            self.recolocar(k);
        }
    }

    /// Mientras se arrastra `v`: la guía bajo el cursor (se daña donde estaba y donde está).
    pub fn seguir_guia(&mut self, v: Ventana) {
        let nueva = if self.tr.sin_guias { None } else { self.guia_en(v, self.cursor.0, self.cursor.1) };
        if nueva != self.tr.guia {
            if let Some((_, r)) = self.tr.guia {
                self.danos.push(r);
            }
            if let Some((_, r)) = nueva {
                self.danos.push(r);
            }
            self.tr.guia = nueva;
        }
    }

    /// Se suelta `v`: si había guía, a donde dice.
    pub fn soltar_en_guia(&mut self, v: Ventana, out: &mut Vec<(Cliente, Entrada)>) {
        let Some((g, r)) = self.tr.guia.take() else { return };
        self.danos.push(r);
        match g {
            Guia::Maximizar => {
                self.maximizar_esta(v, true, out);
                self.tr.registro.push(String::from("soltada arriba: maximizada"));
            }
            Guia::Tira(llave, donde) => {
                if self.meter_en(v, llave, donde) {
                    if let Some(t) = self.tr.tiras.get_mut(&llave) {
                        t.enfocar(v);
                    }
                    self.recolocar(llave);
                    self.tr.registro.push(alloc::format!("soltada en la tira del espacio {}: {:?}", llave.0, donde));
                }
            }
        }
    }

    /// La guía, si ya no se arrastra nada (el arrastre se cortó: la ventana se fue, la sesión se bloqueó).
    fn quitar_guia_suelta(&mut self) {
        if self.arrastre.is_none()
            && let Some((_, r)) = self.tr.guia.take()
        {
            self.danos.push(r);
        }
    }

    /// Los píxeles de una fila de la guía (ARGB premultiplicado, con el color del tema), de `ancho` píxeles, con
    /// opacidad `alfa`.
    pub fn fila_guia(&self, ancho: i32, alfa: u32) -> Vec<u8> {
        let c = self.tema.0;
        let canal = |s: u32| ((c >> s) & 0xFF) * alfa / 255;
        let p = (alfa << 24) | (canal(16) << 16) | (canal(8) << 8) | canal(0);
        p.to_le_bytes().repeat(ancho.max(0) as usize)
    }

    /// Lo que pinta la guía: el relleno y las cuatro tiras del borde, cada una con su fila de color (que repite).
    pub fn capas_guia(&self) -> Vec<(Rect, Vec<u8>)> {
        // S59: o la del tamaño nuevo de un panel del escritorio que se redimensiona con Super.
        let Some(r) = self.tr.guia.map(|g| g.1).or(self.pn.guia) else { return Vec::new() };
        let b = BORDE_ANCHO.min(r.w / 2).min(r.h / 2).max(0);
        let dentro = Rect { x: r.x + b, y: r.y + b, w: r.w - 2 * b, h: r.h - 2 * b };
        let mut out = alloc::vec![(dentro, self.fila_guia(dentro.w, ALFA_GUIA))];
        let opaca = self.fila_guia(r.w, 255);
        for t in [
            Rect { h: b, ..r },
            Rect { y: r.y + r.h - b, h: b, ..r },
            Rect { y: r.y + b, w: b, h: r.h - 2 * b, ..r },
            Rect { x: r.x + r.w - b, y: r.y + b, w: b, h: r.h - 2 * b },
        ] {
            out.push((t, opaca.clone()));
        }
        out.retain(|(t, _)| t.w > 0 && t.h > 0);
        out
    }

    /// Pone cada ventana de la tira `llave` donde le toca.
    fn recolocar(&mut self, llave: Llave) {
        let area = self.area_de(llave.1);
        let m = self.tr.medidas;
        let Some(t) = self.tr.tiras.get_mut(&llave) else { return };
        if t.vacia() {
            self.tr.tiras.remove(&llave);
            return;
        }
        let vista = t.vista;
        let sitios = t.disponer(area, &m);
        // S58: si la vista se desplazó, las ventanas van con el efecto de desplazar el mosaico; si no, con el de mover.
        let desplazar = t.vista != vista;
        for (v, r) in sitios {
            let Some(cli) = self.clientes.get_mut(&v.0) else { continue };
            let marco = decoracion::grosor(decoracion::con_barra(cli, v.1));
            let Some(rol) = cli.superficies.get(&v.1).and_then(|s| s.rol) else { continue };
            let Some(x) = cli.xdg.get(&rol) else { continue };
            let g = x.geometria.unwrap_or_default();
            let tam = x.limitar((r.w - marco.ancho, r.h - marco.alto));
            let sitio = (r.x + marco.lado - g.x, r.y + marco.arriba - g.y);
            // S58: la que ya estaba en la tira va a su sitio por su curva (con rebote); la que acaba de entrar, de golpe.
            if self.tr.pedido.contains_key(&v) {
                self.llevar_animada(v, sitio, desplazar);
            } else {
                self.an.movimientos.remove(&v);
                self.llevar_ya(v, sitio);
            }
            if self.tr.pedido.get(&v) != Some(&tam) {
                self.tr.pedido.insert(v, tam);
                self.pendientes.push((v.0, Entrada::Configura { xdg: rol, ancho: tam.0, alto: tam.1, maximizada: false }));
            }
        }
    }

    /// Tras cada tanda de mensajes: fuera las que ya no pueden estar (o cambiaron de espacio, que van a la tira del
    /// nuevo si allí las nuevas van en mosaico), dentro las nuevas que toque, y la que tiene el teclado con el foco de
    /// su tira.
    pub fn revisar_mosaico(&mut self) {
        self.quitar_guia_suelta();
        let mut cambiadas: Vec<Llave> = Vec::new();
        let llaves: Vec<Llave> = self.tr.tiras.keys().copied().collect();
        for llave in llaves {
            let ventanas: Vec<Ventana> = self.tr.tiras[&llave].columnas.iter().flat_map(|c| c.ventanas.iter().copied()).collect();
            for v in ventanas {
                match self.llave_para(v) {
                    Some(k) if k.0 == llave.0 => {}
                    otra => {
                        self.tr.tiras.get_mut(&llave).unwrap().quitar(v);
                        self.tr.pedido.remove(&v);
                        let antes = self.tr.antes.remove(&v);
                        cambiadas.push(llave);
                        // A otro espacio: a su tira, si allí van en mosaico; si no, como estaba.
                        if let (Some(k), Some(a)) = (otra, antes) {
                            if self.tr.nuevas_en_mosaico & (1 << (k.0 - 1)) != 0 {
                                self.tr.antes.insert(v, a);
                                self.tr.tiras.entry(k).or_default().meter(v, Donde::Final);
                                cambiadas.push(k);
                            } else {
                                self.tr.antes.insert(v, a);
                                self.sacar_suelta(v);
                            }
                        }
                    }
                }
            }
        }
        for v in core::mem::take(&mut self.tr.nuevas) {
            if let Some(k) = self.llave_para(v)
                && self.tr.nuevas_en_mosaico & (1 << (k.0.clamp(1, MAX_ESPACIOS) - 1)) != 0
            {
                self.meter_en_tira(v, Donde::TrasFoco);
            }
        }
        if let Some(v) = self.teclado
            && let Some(k) = self.llave_de(v)
        {
            let t = self.tr.tiras.get_mut(&k).unwrap();
            if t.enfocada() != Some(v) {
                t.enfocar(v);
                cambiadas.push(k);
            }
        }
        cambiadas.sort();
        cambiadas.dedup();
        for k in cambiadas {
            self.recolocar(k);
        }
    }

    /// Una que ya no está en ninguna tira, a su sitio y tamaño de antes (si se recuerdan).
    fn sacar_suelta(&mut self, v: Ventana) {
        let Some((sitio, (w, h))) = self.tr.antes.remove(&v) else { return };
        let Some(cli) = self.clientes.get_mut(&v.0) else { return };
        let Some(rol) = cli.superficies.get(&v.1).and_then(|s| s.rol) else { return };
        if let Some(s) = cli.superficies.get_mut(&v.1) {
            s.sitio = Some(sitio);
        }
        self.pendientes.push((v.0, Entrada::Configura { xdg: rol, ancho: w, alto: h, maximizada: false }));
    }

    /// La tira del espacio que se ve en la salida del cursor.
    fn llave_aqui(&self) -> Llave {
        (self.espacio, self.salida_en(self.cursor.0, self.cursor.1).unwrap_or(0))
    }

    /// Da el teclado a `v` (encima de todo) y recoloca su tira.
    fn ir_a(&mut self, v: Option<Ventana>, llave: Llave, out: &mut Vec<(Cliente, Entrada)>) {
        self.recolocar(llave);
        if let Some(v) = v {
            self.activar(v, out);
        }
    }

    /// Pone `v` en el espacio `n` (una ventana ya en pantalla).
    fn poner_espacio(&mut self, (c, sup): Ventana, n: u32) {
        if let Some(cli) = self.clientes.get_mut(&c)
            && let Some(x) = cli.superficies.get(&sup).and_then(|s| s.rol).and_then(|r| cli.xdg.get_mut(&r))
            && x.espacio != 0
        {
            x.espacio = n;
        }
    }

    /// Super+Ctrl+U/I: la ventana con el teclado (en la tira, su columna entera, con su ancho) al espacio `n`, a su tira
    /// tras el foco, y se va con ella.
    pub fn llevar_a_espacio(&mut self, n: u32, out: &mut Vec<(Cliente, Entrada)>) {
        if self.bloqueo.is_some() || n == self.espacio || !(1..=MAX_ESPACIOS).contains(&n) {
            return;
        }
        let Some(v) = self.teclado else { return };
        if self.espacio_de(v) == 0 {
            return;
        }
        if let Some(k) = self.llave_de(v) {
            let t = self.tr.tiras.get_mut(&k).unwrap();
            let (ci, _) = t.esta(v).unwrap();
            let col = t.columnas[ci].clone();
            for &w in &col.ventanas {
                t.quitar(w);
            }
            let nueva = (n, k.1);
            let destino = self.tr.tiras.entry(nueva).or_default();
            for (i, &w) in col.ventanas.iter().enumerate() {
                let donde = if i == 0 { Donde::TrasFoco } else { Donde::En(destino.esta(col.ventanas[0]).map_or(0, |e| e.0), false) };
                destino.meter(w, donde);
            }
            if let Some((cj, _)) = destino.esta(v) {
                destino.columnas[cj].ancho = col.ancho;
                destino.columnas[cj].entera = col.entera;
            }
            destino.enfocar(v);
            for &w in &col.ventanas {
                self.poner_espacio(w, n);
            }
            self.tr.registro.push(alloc::format!("columna del espacio {} al {}", k.0, n));
            self.recolocar(k);
            self.cambiar_espacio(n);
            self.recolocar(nueva);
        } else {
            self.poner_espacio(v, n);
            self.cambiar_espacio(n);
        }
        self.activar(v, out);
    }

    /// Super+Mayús+U/I: el espacio que se ve cambia su número por el `n` (el de al lado), con sus ventanas, sus tiras y
    /// si las nuevas van en mosaico; se sigue viendo.
    pub fn mover_espacio(&mut self, n: u32) {
        let e = self.espacio;
        if self.bloqueo.is_some() || n == e || !(1..=MAX_ESPACIOS).contains(&n) {
            return;
        }
        for cli in self.clientes.values_mut() {
            for x in cli.xdg.values_mut() {
                if x.espacio == e {
                    x.espacio = n;
                } else if x.espacio == n {
                    x.espacio = e;
                }
            }
        }
        let (be, bn) = (1u32 << (e - 1), 1u32 << (n - 1));
        let m = self.tr.nuevas_en_mosaico;
        self.tr.nuevas_en_mosaico = (m & !(be | bn)) | if m & be != 0 { bn } else { 0 } | if m & bn != 0 { be } else { 0 };
        let tiras = core::mem::take(&mut self.tr.tiras);
        self.tr.tiras = tiras.into_iter().map(|((esp, sal), t)| (if esp == e { (n, sal) } else if esp == n { (e, sal) } else { (esp, sal) }, t)).collect();
        self.tr.registro.push(alloc::format!("el espacio {} pasa a ser el {}", e, n));
        // Sigue viéndose: ahora es el `n`.
        self.espacio = n;
        self.tras_cambio_de_sesion();
    }

    /// Super y la rueda: el espacio de arriba (`hid` positivo, la rueda hacia delante) o el de abajo; con Ctrl, se
    /// lleva la columna. Como mucho uno cada `PAUSA_RUEDA_MS`.
    pub fn rueda_espacios(&mut self, hid: i32, out: &mut Vec<(Cliente, Entrada)>) {
        if self.tr.rueda_ms.is_some_and(|t| self.reloj_ms.wrapping_sub(t) < PAUSA_RUEDA_MS) {
            return;
        }
        let n = self.espacio as i32 - hid.signum();
        if !(1..=MAX_ESPACIOS as i32).contains(&n) {
            return;
        }
        self.tr.rueda_ms = Some(self.reloj_ms);
        if self.mods & 4 != 0 {
            self.llevar_a_espacio(n as u32, out);
        } else {
            self.cambiar_espacio(n as u32);
        }
    }

    /// Las teclas de la tira con Super (`mods`, sin Super). Devuelve si era suya; si no, sigue lo de antes (Super+Arriba
    /// y Abajo maximizan una flotante, Super+Mayús+1..9...).
    pub fn tecla_mosaico(&mut self, codigo: u32, mods: u8, out: &mut Vec<(Cliente, Entrada)>) -> bool {
        let v = self.teclado;
        let llave = v.and_then(|v| self.llave_de(v));
        let mayus = mods & MAYUS != 0;
        let ctrl = mods & CTRL != 0;
        let alt = mods & ALT != 0;
        if alt {
            // Super+Alt+T: las nuevas de este espacio, en mosaico o flotando.
            if codigo == KEY_T && !mayus && !ctrl {
                let bit = 1 << (self.espacio.clamp(1, MAX_ESPACIOS) - 1);
                self.tr.nuevas_en_mosaico ^= bit;
                let si = self.tr.nuevas_en_mosaico & bit != 0;
                self.tr.registro.push(alloc::format!("espacio {}: las nuevas, {}", self.espacio, if si { "en mosaico" } else { "flotando" }));
                return true;
            }
            return false;
        }
        // S52, parte 5: los espacios como niri. Super+U/I (o Av Pág/Re Pág) el de abajo o el de arriba; con Ctrl (o
        // Super+Ctrl+Abajo/Arriba), la columna va a ese espacio y se va con ella; con Mayús, el espacio entero cambia
        // de número.
        let paso = match codigo {
            KEY_U | KEY_AVPAG => Some(1),
            KEY_I | KEY_REPAG => Some(-1),
            KEY_ABAJO if ctrl && !mayus => Some(1),
            KEY_ARRIBA if ctrl && !mayus => Some(-1),
            _ => None,
        };
        if let Some(d) = paso
            && !(ctrl && mayus)
        {
            let n = self.espacio as i32 + d;
            if (1..=MAX_ESPACIOS as i32).contains(&n) {
                let n = n as u32;
                if ctrl {
                    self.llevar_a_espacio(n, out);
                } else if mayus {
                    self.mover_espacio(n);
                } else {
                    self.cambiar_espacio(n);
                }
            }
            return true;
        }
        let lado = match codigo {
            KEY_IZQUIERDA | KEY_H => Some(-1),
            KEY_DERECHA | KEY_L => Some(1),
            _ => None,
        };
        let vertical = match codigo {
            KEY_ARRIBA | KEY_K => Some(-1),
            KEY_ABAJO | KEY_J => Some(1),
            _ => None,
        };
        let m = self.tr.medidas;
        match (llave, codigo) {
            // Con Ctrl y Mayúsculas, las flechas de los lados son de los monitores (las coge quien llama).
            (_, _) if ctrl && mayus => false,
            // Super+Mayús+T: entrar o salir.
            (Some(_), KEY_T) if mayus => {
                self.sacar_de_tira(v.unwrap());
                if let Some(v) = v {
                    self.activar(v, out);
                }
                true
            }
            (None, KEY_T) if mayus => {
                if let Some(v) = v {
                    self.meter_en_tira(v, Donde::TrasFoco);
                }
                true
            }
            // Super+Mayús+V: el foco entre las flotantes y la tira.
            (_, KEY_V) if mayus => {
                let aqui = llave.unwrap_or(self.llave_aqui());
                let destino = if llave.is_some() {
                    self.orden.iter().rev().copied().find(|w| self.espacio_de(*w) == self.espacio && self.llave_de(*w).is_none() && self.llave_para(*w).is_some())
                } else {
                    self.tr.tiras.get(&aqui).and_then(|t| t.enfocada())
                };
                if let Some(w) = destino {
                    self.activar(w, out);
                }
                true
            }
            // Super+Q: cerrarla.
            (_, KEY_Q) if !mayus && !ctrl => {
                if let Some((c, sup)) = v
                    && let Some(rol) = self.clientes.get(&c).and_then(|cli| cli.superficies.get(&sup)).and_then(|s| s.rol)
                {
                    out.push((c, Entrada::Cerrar { xdg: rol }));
                }
                true
            }
            // Super+Mayús+F: pantalla completa (la de la tira sale de ella antes).
            (_, KEY_F) if mayus => {
                if let Some(v) = v {
                    let completa = self.clientes.get(&v.0).and_then(|cli| cli.superficies.get(&v.1).and_then(|s| s.rol).and_then(|r| cli.xdg.get(&r))).is_some_and(|x| x.antes_de_pantalla.is_some());
                    if !completa {
                        self.sacar_de_tira(v);
                    }
                    self.pantalla_completa_esta(v, !completa, out);
                }
                true
            }
            // Super+F: la columna a todo el ancho; una flotante, maximizada (y vuelta).
            (Some(k), KEY_F) => {
                self.tr.tiras.get_mut(&k).unwrap().alternar_entera();
                self.recolocar(k);
                true
            }
            (None, KEY_F) => {
                if let Some(v) = v {
                    let max = self.clientes.get(&v.0).and_then(|cli| cli.superficies.get(&v.1).and_then(|s| s.rol).and_then(|r| cli.xdg.get(&r))).is_some_and(|x| x.antes_de_maximizar.is_some());
                    self.maximizar_esta(v, !max, out);
                }
                true
            }
            (Some(k), KEY_R) => {
                self.tr.tiras.get_mut(&k).unwrap().ciclar_ancho(&m);
                self.recolocar(k);
                true
            }
            (Some(k), KEY_MENOS | KEY_IGUAL) => {
                let area = self.area_de(k.1);
                self.tr.tiras.get_mut(&k).unwrap().cambiar_ancho(if codigo == KEY_MENOS { -100 } else { 100 }, area, &m);
                self.recolocar(k);
                true
            }
            (Some(k), KEY_C) => {
                self.tr.tiras.get_mut(&k).unwrap().centrar();
                self.recolocar(k);
                true
            }
            (Some(k), KEY_INICIO | KEY_FIN) => {
                let t = self.tr.tiras.get_mut(&k).unwrap();
                let w = if ctrl {
                    t.mover_columna_extremo(codigo == KEY_FIN);
                    v
                } else {
                    t.foco_extremo(codigo == KEY_FIN)
                };
                self.ir_a(w, k, out);
                true
            }
            (Some(k), _) if lado.is_some() => {
                let t = self.tr.tiras.get_mut(&k).unwrap();
                let w = if mayus {
                    t.mover_columna(lado.unwrap());
                    v
                } else {
                    t.foco_lado(lado.unwrap())
                };
                self.ir_a(w, k, out);
                true
            }
            (Some(k), _) if vertical.is_some() => {
                let t = self.tr.tiras.get_mut(&k).unwrap();
                let w = if mayus {
                    t.mover_ventana(vertical.unwrap());
                    v
                } else {
                    t.foco_vertical(vertical.unwrap())
                };
                self.ir_a(w, k, out);
                true
            }
            // Desde una flotante (o sin ninguna), Super+Izquierda/Derecha van a la tira de aquí, como en niri.
            (None, _) if lado.is_some() && !mayus => {
                let aqui = self.llave_aqui();
                let w = self.tr.tiras.get(&aqui).and_then(|t| t.enfocada());
                if w.is_some() {
                    self.ir_a(w, aqui, out);
                }
                true
            }
            _ => false,
        }
    }
}
