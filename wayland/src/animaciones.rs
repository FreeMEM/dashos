//! S58 (`docs/diseño/S58-animaciones-del-mosaico.md`): lo que se anima en el compositor, con las curvas de `curvas` y
//! los efectos de `efectos`:
//!
//! - **Mover** (`tiling.scroll` y `windows.move`): una ventana de la tira que cambia de sitio (porque la vista se
//!   desplaza o porque la tira se recoloca) no salta: su sitio va por la curva del efecto, cuadro a cuadro. Con un
//!   muelle poco amortiguado se pasa y vuelve. Solo cambia dónde se copia: casi gratis. El sitio de la superficie es el
//!   que se ve (el ratón la encuentra donde está); si otro lo cambia por el camino (arrastrar, maximizar), la animación
//!   se olvida.
//! - **Aparecer y desaparecer** (`windows.open` y `windows.close`, `grow` o `fade`): la ventana se pinta como una copia
//!   escalada desde su centro (vecino más cercano) y con opacidad; cuando acaba, la de verdad, nítida. Para la que se
//!   cierra, una foto de sus píxeles justo antes de irse (`guardar_foto`).
//! - **Cambiar de escritorio** (`workspaces.switch`): durante el cambio se pintan las ventanas de los dos espacios: lo
//!   que sale resbala y se funde, lo que entra hace lo contrario (en vertical: los espacios van uno debajo de otro, como
//!   en niri).
//! - **El borde que gira** (`borders.active = spin`): alrededor de la ventana con el teclado, a pocos cuadros por
//!   segundo (`efectos::PASO_GIRO_MS`), solo la tira.
//!
//! Si un cuadro no llega a tiempo no pasa nada: cada cuadro mira la hora, así que la animación se salta pasos y acaba
//! cuando toca.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use super::efectos::{self, Momento, Objetivo, Tipo};
use super::{arbol, decoracion, rect_de, Cliente, Escena, Rect};
use crate::curvas::Avance;
use crate::shm::{Memorias, ARGB8888};

type Ventana = (Cliente, u32);

/// Una ventana que va de un sitio a otro.
#[derive(Clone, Debug)]
pub struct Movimiento {
    desde: (i32, i32),
    hasta: (i32, i32),
    /// Cuándo empezó (el primer cuadro que la ve).
    inicio: Option<u32>,
    avance: Avance,
    /// El sitio que le puso el último cuadro: si la superficie tiene otro, alguien la movió y la animación se olvida.
    puesto: (i32, i32),
}

/// Una ventana que aparece (la de verdad, escalada) o que se va (su foto).
#[derive(Clone, Debug)]
pub struct Aparicion {
    /// La que aparece; `None` si se va.
    ventana: Option<Ventana>,
    /// Lo que ocupa entera (la que se va: donde estaba).
    rect: Rect,
    inicio: Option<u32>,
    efecto: efectos::Efecto,
    avance: Avance,
    /// La foto de la que se va: sus píxeles (ARGB premultiplicado, `rect.w` por fila).
    foto: Option<Vec<u8>>,
    /// Lo que se pintó en el último cuadro (para dañarlo en el siguiente).
    pintado: Option<Rect>,
    /// Demasiado grande para copiarla (`efectos::cabe_animada`): se funde con sus capas, sin escalar.
    ligera: bool,
}

/// Un cambio de escritorio en marcha.
#[derive(Clone, Debug)]
pub struct Cambio {
    de: u32,
    a: u32,
    inicio: Option<u32>,
    efecto: efectos::Efecto,
    avance: Avance,
}

/// Lo que se anima ahora.
#[derive(Default)]
pub struct Estado {
    pub movimientos: BTreeMap<Ventana, Movimiento>,
    pub apariciones: Vec<Aparicion>,
    /// Las fotos de las ventanas que se acaban de ir, hasta el siguiente cuadro.
    fotos: Vec<(Ventana, Rect, Vec<u8>)>,
    pub cambio: Option<Cambio>,
    /// El espacio del último cuadro: lo que aparece o se va por cambiar de espacio no crece ni encoge.
    pub(super) espacio_antes: u32,
    /// El borde que gira del último cuadro: dónde y en qué paso.
    pub giro: Option<(Rect, u32)>,
    /// Lo que pasó, para la consola del compositor (los efectos que llegan).
    pub registro: Vec<alloc::string::String>,
}

/// Cómo se pinta una ventana en este cuadro: desplazada y con una opacidad (el cambio de escritorio).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transformada {
    pub dx: i32,
    pub dy: i32,
    pub opacidad: u8,
}

/// Lo que dice una aparición en un cuadro: dónde se pinta, sus píxeles y su opacidad.
pub struct CuadroAparicion {
    pub ventana: Option<Ventana>,
    pub rect: Rect,
    pub px: Vec<u8>,
    pub opacidad: u8,
    /// Sin imagen: la ventana se pinta con sus capas, con esta opacidad (`Aparicion::ligera`).
    pub ligera: bool,
}

/// El tamaño (en milésimas) y la opacidad de una aparición de efecto `e` con avance `p` (milésimas; puede pasar de
/// 1000). Al abrir, de `cuanto` % a entera y de transparente a opaca (opaca del todo a dos tercios); al cerrar, al revés.
pub fn escala_y_opacidad(e: &efectos::Efecto, p: i32, cerrar: bool) -> (i32, u8) {
    let desde = if e.tipo == Tipo::Crecer { e.cuanto as i32 * 10 } else { 1000 };
    if cerrar {
        let escala = 1000 - (1000 - desde) * p / 1000;
        (escala, (255 * (1000 - p) / 1000).clamp(0, 255) as u8)
    } else {
        let escala = desde + (1000 - desde) * p / 1000;
        (escala, (255 * p / 667).clamp(0, 255) as u8)
    }
}

/// El desplazamiento y la opacidad de lo que sale (`entra` falso) o entra en un cambio de escritorio de efecto `e` con
/// avance `p`, en una salida de alto `alto`, hacia abajo (`abajo`: al espacio de número mayor) o hacia arriba.
pub fn desliz(e: &efectos::Efecto, p: i32, alto: i32, abajo: bool, entra: bool) -> Transformada {
    let p = p.clamp(-200, 1200);
    let dist = match e.tipo {
        Tipo::Deslizar => alto,
        Tipo::DeslizarFundido => alto * e.cuanto as i32 / 100,
        _ => 0,
    };
    let signo = if abajo { -1 } else { 1 };
    let funde = matches!(e.tipo, Tipo::DeslizarFundido | Tipo::Desvanecer);
    if entra {
        let dy = -signo * dist * (1000 - p) / 1000;
        Transformada { dx: 0, dy, opacidad: if funde { (255 * p / 1000).clamp(0, 255) as u8 } else { 255 } }
    } else {
        let dy = signo * dist * p / 1000;
        Transformada { dx: 0, dy, opacidad: if funde { (255 * (1000 - p) / 1000).clamp(0, 255) as u8 } else { 255 } }
    }
}

impl<M: Memorias> Escena<M> {
    /// Si algo se mueve o crece (se compone más a menudo: `efectos::PASO_MOVIMIENTO_MS`).
    pub fn moviendo(&self) -> bool {
        !self.an.movimientos.is_empty() || !self.an.apariciones.is_empty() || self.an.cambio.is_some()
    }

    /// Cada cuánto quiere componer quien atiende mientras algo se anima (`animando`).
    pub fn paso_ms(&self) -> u32 {
        if self.moviendo() {
            efectos::PASO_MOVIMIENTO_MS
        } else if self.destellos.is_empty() && !self.neon_a_la_vista && !self.cursor_animado {
            // Solo el borde que gira: a su paso.
            efectos::PASO_GIRO_MS
        } else {
            efectos::PASO_MS
        }
    }

    /// Adónde va `v`: su sitio de destino si se está moviendo, o el que tiene.
    pub fn destino(&self, v: Ventana) -> Option<(i32, i32)> {
        if let Some(m) = self.an.movimientos.get(&v) {
            return Some(m.hasta);
        }
        self.clientes.get(&v.0)?.superficies.get(&v.1)?.sitio
    }

    /// Pone `v` en `sitio`: con el efecto de `desplazar` (la vista del mosaico) o de mover, por su curva; si no hay
    /// efecto, si no se ve o si no tenía sitio, de golpe. Daña lo que haga falta.
    pub(super) fn llevar_animada(&mut self, v: Ventana, sitio: (i32, i32), desplazar: bool) {
        let efecto = if desplazar { self.efectos.de(Objetivo::Mosaico, Momento::Desplazar) } else { self.efectos.de(Objetivo::Ventanas, Momento::Mover) };
        let Some(cli) = self.clientes.get(&v.0) else { return };
        let Some(ahora) = cli.superficies.get(&v.1).and_then(|s| s.sitio) else {
            self.llevar_ya(v, sitio);
            return;
        };
        if self.destino(v) == Some(sitio) {
            return;
        }
        let anima = efecto.tipo == Tipo::Deslizar && !self.fuera(v) && self.bloqueo.is_none() && !self.cx.oscuro && ahora != sitio;
        if !anima {
            self.an.movimientos.remove(&v);
            self.llevar_ya(v, sitio);
            return;
        }
        // Desde donde se ve ahora (si ya iba a otro sitio, sigue desde ahí).
        self.an.movimientos.insert(v, Movimiento { desde: ahora, hasta: sitio, inicio: None, avance: efecto.avance(), puesto: ahora });
    }

    /// Pone `v` en `sitio` ya, dañando donde estaba y donde está.
    pub(super) fn llevar_ya(&mut self, v: Ventana, sitio: (i32, i32)) {
        let Some(cli) = self.clientes.get_mut(&v.0) else { return };
        let antes = decoracion::ventana_de(cli, v.1);
        let Some(s) = cli.superficies.get_mut(&v.1) else { return };
        if s.sitio != Some(sitio) {
            s.sitio = Some(sitio);
            self.danos.extend(antes);
            self.danos.extend(decoracion::ventana_de(&self.clientes[&v.0], v.1));
        }
    }

    /// Antes de cada cuadro (a la hora `ms`): cada ventana que se mueve, a su sitio de ahora.
    pub(super) fn avanzar_movimientos(&mut self, ms: u32) {
        let claves: Vec<Ventana> = self.an.movimientos.keys().copied().collect();
        for v in claves {
            let sitio = self.clientes.get(&v.0).and_then(|c| c.superficies.get(&v.1)).and_then(|s| s.sitio);
            let m = self.an.movimientos.get_mut(&v).unwrap();
            // Se fue, o alguien la movió por el camino: se olvida.
            if sitio != Some(m.puesto) {
                self.an.movimientos.remove(&v);
                continue;
            }
            let inicio = *m.inicio.get_or_insert(ms);
            let t = ms.wrapping_sub(inicio);
            let (pos, acabado) = if m.avance.acabado(t) {
                (m.hasta, true)
            } else {
                ((m.avance.entre(m.desde.0, m.hasta.0, t), m.avance.entre(m.desde.1, m.hasta.1, t)), false)
            };
            m.puesto = pos;
            self.llevar_ya(v, pos);
            if acabado {
                self.an.movimientos.remove(&v);
            }
        }
    }

    /// Los píxeles de la ventana `v` como se ven (la barra de DashOS, su superficie y sus subsuperficies), en un
    /// rectángulo de ARGB premultiplicado; y lo que ocupa.
    pub(super) fn imagen_ventana(&self, v: Ventana) -> Option<(Rect, Vec<u8>)> {
        let cli = self.clientes.get(&v.0)?;
        let cuerpo = rect_de(cli, v.1)?;
        let barra = decoracion::barra_de(cli, v.1);
        let r = match barra {
            Some(b) => decoracion::ventana_de(cli, v.1).unwrap_or_else(|| super::cubrir(cuerpo, b)),
            None => cuerpo,
        };
        if !efectos::cabe_animada(r) {
            return None;
        }
        let mut out = efectos::reservar((r.w * r.h * 4) as usize)?;
        let fila = (r.w * 4) as usize;
        if let (Some(b), Some(m)) = (barra, self.marcos.get(&v))
            && m.rect == b
            && m.px.len() >= (b.w * b.h * 4) as usize
        {
            // La barra y, con S50, el pie y los dos lados.
            let barra = (b.w * b.h * 4) as usize;
            for (b, px) in [(b, &m.px[..barra]), (m.resto[0], &m.px[barra..]), (m.resto[1], &m.px_lado[..]), (m.resto[2], &m.px_lado[..])] {
                if b.vacio() || px.len() < (b.w * b.h * 4) as usize || b.cruce(r) != b {
                    continue;
                }
                for y in 0..b.h {
                    let d = ((b.y - r.y + y) as usize) * fila + ((b.x - r.x) as usize) * 4;
                    let o = (y * b.w * 4) as usize;
                    out[d..d + (b.w * 4) as usize].copy_from_slice(&px[o..o + (b.w * 4) as usize]);
                }
            }
        }
        let (x, y) = cli.superficies.get(&v.1)?.sitio?;
        let mut capas = Vec::new();
        arbol(cli, v.1, x, y, &mut capas);
        for (sup, sx, sy) in capas {
            let Some(b) = cli.superficies.get(&sup).and_then(|s| s.bufer) else { continue };
            let Some((px, bufer)) = cli.shm.pixeles(b) else { continue };
            let sr = Rect { x: sx, y: sy, w: bufer.ancho as i32, h: bufer.alto as i32 }.cruce(r);
            let opaca = bufer.formato != ARGB8888;
            for fy in sr.y..sr.y + sr.h {
                for fx in sr.x..sr.x + sr.w {
                    let o = (fy - sy) as usize * bufer.linea + (fx - sx) as usize * 4;
                    let mut p = u32::from_le_bytes([px[o], px[o + 1], px[o + 2], px[o + 3]]);
                    if opaca {
                        p |= 0xff00_0000;
                    }
                    let d = (fy - r.y) as usize * fila + (fx - r.x) as usize * 4;
                    let abajo = u32::from_le_bytes([out[d], out[d + 1], out[d + 2], out[d + 3]]);
                    let a = p >> 24;
                    let c = if a == 255 || abajo == 0 {
                        p
                    } else {
                        // Premultiplicados: p + abajo · (1 - a).
                        let canal = |s: u32| (((p >> s) & 0xff) + ((abajo >> s) & 0xff) * (255 - a) / 255).min(255) << s;
                        canal(24) | canal(16) | canal(8) | canal(0)
                    };
                    out[d..d + 4].copy_from_slice(&c.to_le_bytes());
                }
            }
        }
        Some((r, out))
    }

    /// Justo antes de que `v` deje de verse (se cierra, se va su programa, pierde su búfer): su foto, si al cerrar
    /// se encoge o se desvanece y se veía en el último cuadro.
    pub(super) fn guardar_foto(&mut self, v: Ventana) {
        let e = self.efectos.de(Objetivo::Ventanas, Momento::Cerrar);
        if !matches!(e.tipo, Tipo::Crecer | Tipo::Desvanecer) || self.an.fotos.iter().any(|f| f.0 == v) || !self.ventanas_antes.iter().any(|a| a.0 == v) {
            return;
        }
        if let Some((r, px)) = self.imagen_ventana(v) {
            self.an.fotos.push((v, r, px));
        }
    }

    /// Lo mismo para todas las ventanas de `c` que se veían (se va el programa).
    pub(super) fn guardar_fotos_de(&mut self, c: Cliente) {
        let suyas: Vec<Ventana> = self.ventanas_antes.iter().map(|a| a.0).filter(|v| v.0 == c).collect();
        for v in suyas {
            self.guardar_foto(v);
        }
    }

    /// Con las ventanas que aparecen (`nuevas`) y las que se van (`idas`) de este cuadro: sus apariciones, si su efecto
    /// es crecer o desvanecer (si `vale`: pocas a la vez y sin cambiar de espacio). Las fotos que no se usan se tiran.
    pub(super) fn revisar_apariciones(&mut self, nuevas: &[(Ventana, Rect)], idas: &[(Ventana, Rect)], vale: bool) {
        let (abrir, cerrar) = (self.efectos.de(Objetivo::Ventanas, Momento::Abrir), self.efectos.de(Objetivo::Ventanas, Momento::Cerrar));
        let fotos = core::mem::take(&mut self.an.fotos);
        if !vale {
            return;
        }
        if matches!(abrir.tipo, Tipo::Crecer | Tipo::Desvanecer) {
            for &(v, r) in nuevas {
                let ligera = !efectos::cabe_animada(r);
                self.an.apariciones.push(Aparicion { ventana: Some(v), rect: r, inicio: None, efecto: abrir, avance: abrir.avance(), foto: None, pintado: None, ligera });
            }
        }
        if matches!(cerrar.tipo, Tipo::Crecer | Tipo::Desvanecer) {
            for (v, r, px) in fotos {
                if idas.iter().any(|i| i.0 == v) {
                    self.an.apariciones.push(Aparicion { ventana: None, rect: r, inicio: None, efecto: cerrar, avance: cerrar.avance(), foto: Some(px), pintado: None, ligera: false });
                }
            }
        }
        // Que no se acumulen (una ráfaga): las ocho más nuevas.
        while self.an.apariciones.len() > 8 {
            let a = self.an.apariciones.remove(0);
            self.danos.extend(a.pintado);
            self.danos.push(a.rect);
        }
    }

    /// Si `v` está apareciendo (se pinta escalada, no ella; la ligera se pinta ella, fundiéndose).
    pub fn apareciendo(&self, v: Ventana) -> bool {
        self.an.apariciones.iter().any(|a| a.ventana == Some(v) && !a.ligera)
    }

    /// Las apariciones a la hora `ms`: lo que se pinta de cada una (y se daña donde estaba y donde está). Las acabadas
    /// se quitan (y se daña su sitio, para que se vea la de verdad).
    pub(super) fn cuadros_apariciones(&mut self, ms: u32) -> Vec<CuadroAparicion> {
        let mut out = Vec::new();
        let mut ligeras = Vec::new();
        let mut k = 0;
        while k < self.an.apariciones.len() {
            // La que aparece: lo que ocupa ahora (puede moverse mientras crece).
            let ahora = match self.an.apariciones[k].ventana {
                Some(v) => self.clientes.get(&v.0).and_then(|c| decoracion::ventana_de(c, v.1)),
                None => Some(self.an.apariciones[k].rect),
            };
            let a = &mut self.an.apariciones[k];
            let inicio = *a.inicio.get_or_insert(ms);
            let t = ms.wrapping_sub(inicio);
            let (Some(r), false) = (ahora, a.avance.acabado(t)) else {
                let a = self.an.apariciones.remove(k);
                self.danos.extend(a.pintado);
                self.danos.push(a.rect);
                self.danos.extend(ahora);
                continue;
            };
            a.rect = r;
            let (escala, opacidad) = escala_y_opacidad(&a.efecto, a.avance.en(t), a.ventana.is_none());
            if a.ligera {
                // Sin copias: con sus capas, sin escalar, fundiéndose.
                let opacidad = escala_y_opacidad(&efectos::Efecto { tipo: Tipo::Desvanecer, ..a.efecto }, a.avance.en(t), false).1;
                ligeras.push(CuadroAparicion { ventana: a.ventana, rect: r, px: Vec::new(), opacidad, ligera: true });
                self.danos.push(r);
            } else {
                // Lo que se pase del tope de memoria (una curva que rebota mucho), a su tamaño.
                let d = efectos::rect_crecer(r, escala);
                out.push((k, if d.w as i64 * d.h as i64 > efectos::MAX_PX_ANIMACION { r } else { d }, opacidad));
            }
            k += 1;
        }
        let mut cuadros = ligeras;
        for (k, destino, opacidad) in out {
            let a = &self.an.apariciones[k];
            // Si no hay memoria para la copia, este cuadro sin ella (la que aparece, con sus capas; la que se va, nada).
            let cuadro = match (&a.foto, a.ventana) {
                (Some(px), _) => escalar(px, a.rect, destino).map(|px| CuadroAparicion { ventana: None, rect: destino, px, opacidad, ligera: false }),
                (None, Some(v)) => self.imagen_ventana(v).and_then(|(r, img)| {
                    let d = destino_de(r, a.rect, destino);
                    let px = if (r.w, r.h) == (d.w, d.h) { Some(img) } else { escalar(&img, r, d) };
                    px.map(|px| CuadroAparicion { ventana: Some(v), rect: d, px, opacidad, ligera: false })
                }),
                _ => None,
            };
            let pintado = cuadro.as_ref().map(|c| c.rect);
            let a = &mut self.an.apariciones[k];
            self.danos.extend(a.pintado);
            self.danos.extend(pintado);
            a.pintado = pintado;
            cuadros.extend(cuadro);
        }
        cuadros
    }

    /// El cambio de escritorio en marcha a la hora `ms`: el espacio de antes, el de ahora y cómo va cada uno. `None` si
    /// no hay (o acaba ahora: se daña todo).
    pub(super) fn avanzar_cambio(&mut self, ms: u32) -> Option<(u32, Transformada, Transformada)> {
        let c = self.an.cambio.as_mut()?;
        let inicio = *c.inicio.get_or_insert(ms);
        let t = ms.wrapping_sub(inicio);
        if c.avance.acabado(t) || c.a != self.espacio || self.bloqueo.is_some() {
            self.an.cambio = None;
            self.danos.push(Rect { x: 0, y: 0, w: i32::MAX / 2, h: i32::MAX / 2 });
            return None;
        }
        let p = c.avance.en(t);
        let alto = self.salidas.first().map_or(600, |s| s.rect.h);
        let abajo = c.a > c.de;
        let (sale, entra) = (desliz(&c.efecto, p, alto, abajo, false), desliz(&c.efecto, p, alto, abajo, true));
        let de = c.de;
        self.danos.push(Rect { x: 0, y: 0, w: i32::MAX / 2, h: i32::MAX / 2 });
        Some((de, sale, entra))
    }

    /// Al cambiar del espacio `de` al de ahora: su animación, si la hay.
    pub(super) fn empezar_cambio(&mut self, de: u32) {
        let e = self.efectos.de(Objetivo::Escritorios, Momento::Cambiar);
        if e.tipo == Tipo::Ninguno || de == 0 || self.cx.oscuro {
            self.an.cambio = None;
            return;
        }
        // Lo que se movía en el espacio que se va, a su sitio ya.
        let quietas: Vec<(Ventana, (i32, i32))> = self.an.movimientos.iter().map(|(v, m)| (*v, m.hasta)).collect();
        for (v, s) in quietas {
            self.an.movimientos.remove(&v);
            self.llevar_ya(v, s);
        }
        self.an.cambio = Some(Cambio { de, a: self.espacio, inicio: None, efecto: e, avance: e.avance() });
    }

    /// Las raíces que se pintan en este cuadro, cada una con su transformación (las del cambio de escritorio). Las del
    /// espacio que se va, debajo de las ventanas del nuevo.
    pub(super) fn raices_del_cuadro(&mut self, ms: u32) -> Vec<(Ventana, Option<Transformada>)> {
        let mut raices: Vec<(Ventana, Option<Transformada>)> = self.raices().into_iter().map(|r| (r, None)).collect();
        let Some((de, sale, entra)) = self.avanzar_cambio(ms) else { return raices };
        let ahora = self.espacio;
        self.espacio = de;
        let viejas: Vec<Ventana> = self.raices().into_iter().filter(|&r| self.espacio_de(r) == de).collect();
        self.espacio = ahora;
        for r in raices.iter_mut() {
            if self.espacio_de(r.0) == ahora {
                r.1 = Some(entra);
            }
        }
        let sitio = raices.iter().position(|r| self.orden.contains(&r.0)).unwrap_or(raices.len());
        raices.splice(sitio..sitio, viejas.into_iter().map(|v| (v, Some(sale))));
        raices
    }

    /// Lo que se ve de la ventana `v` (para el borde que gira): con la barra de DashOS, ella y su barra; si no, su
    /// geometría (GTK pinta su sombra alrededor, dentro del búfer).
    pub(super) fn marco_visible(&self, v: Ventana) -> Option<Rect> {
        let cli = self.clientes.get(&v.0)?;
        if decoracion::con_barra(cli, v.1) {
            return decoracion::ventana_de(cli, v.1);
        }
        let s = cli.superficies.get(&v.1)?;
        let g = s.rol.and_then(|r| cli.xdg.get(&r)).and_then(|x| x.geometria).filter(|g| g.w > 0 && g.h > 0)?;
        let (x, y) = s.sitio?;
        Some(Rect { x: x + g.x, y: y + g.y, w: g.w, h: g.h })
    }

    /// Los colores del tema para el borde que gira: el primario, el contenedor terciario y el secundario del esquema
    /// (los del modo de ahora); sin esquema, el color del tema y dos giros de sus canales.
    pub(super) fn colores_tema(&self) -> [u32; 3] {
        let (color, oscuro) = self.tema;
        match &self.esquema {
            Some((base, cs)) if *base | 0xff00_0000 == color | 0xff00_0000 => {
                let o = if oscuro { 13 } else { 0 };
                [cs[o], cs[o + 11], cs[o + 10]]
            }
            _ => {
                let c = color | 0xff00_0000;
                let giro = |c: u32| 0xff00_0000 | ((c & 0xffff) << 8) | ((c >> 16) & 0xff);
                [c, giro(c), giro(giro(c))]
            }
        }
    }
}

/// Dónde se pinta la que aparece: `destino` es lo que ocupa su ventana (`ventana`) a esa escala; la imagen (`img`) puede
/// ser algo mayor que la ventana (sombras propias): se escala igual.
fn destino_de(img: Rect, ventana: Rect, destino: Rect) -> Rect {
    if img == ventana || ventana.w <= 0 || ventana.h <= 0 {
        return destino;
    }
    let ex = |v: i32| (v as i64 * destino.w as i64 / ventana.w as i64) as i32;
    let ey = |v: i32| (v as i64 * destino.h as i64 / ventana.h as i64) as i32;
    Rect { x: destino.x + ex(img.x - ventana.x), y: destino.y + ey(img.y - ventana.y), w: ex(img.w).max(1), h: ey(img.h).max(1) }
}

/// La imagen `px` (lo que ocupa `r`) escalada a `destino`.
fn escalar(px: &[u8], r: Rect, destino: Rect) -> Option<Vec<u8>> {
    if r.w == destino.w && r.h == destino.h {
        let mut v = efectos::reservar(0)?;
        v.try_reserve_exact(px.len()).ok()?;
        v.extend_from_slice(px);
        return Some(v);
    }
    efectos::escalar_vecino(px, r.w, r.h, (r.w * 4) as usize, destino.w, destino.h)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::curvas::Curva;

    #[test]
    fn crecer_y_encoger() {
        let e = efectos::Efecto { cuanto: 80, ..efectos::Efecto::de(Tipo::Crecer) };
        assert_eq!(escala_y_opacidad(&e, 0, false), (800, 0));
        assert_eq!(escala_y_opacidad(&e, 1000, false), (1000, 255));
        let (escala, op) = escala_y_opacidad(&e, 500, false);
        assert!(escala == 900 && op > 150, "{} {}", escala, op);
        // Pasándose (una bézier que pasa de 1): algo mayor, opaca.
        assert_eq!(escala_y_opacidad(&e, 1050, false), (1010, 255));
        // Al cerrar, al revés.
        assert_eq!(escala_y_opacidad(&e, 0, true), (1000, 255));
        assert_eq!(escala_y_opacidad(&e, 1000, true), (800, 0));
        // Desvanecer: sin cambiar de tamaño.
        let f = efectos::Efecto::de(Tipo::Desvanecer);
        assert_eq!(escala_y_opacidad(&f, 500, false).0, 1000);
    }

    #[test]
    fn deslizar_con_fundido() {
        let e = efectos::Efecto { cuanto: 20, curva: Curva::Lineal, ..efectos::Efecto::de(Tipo::DeslizarFundido) };
        // Hacia el espacio de abajo: lo que sale sube y se funde; lo que entra viene de abajo.
        assert_eq!(desliz(&e, 0, 1000, true, false), Transformada { dx: 0, dy: 0, opacidad: 255 });
        assert_eq!(desliz(&e, 1000, 1000, true, false), Transformada { dx: 0, dy: -200, opacidad: 0 });
        assert_eq!(desliz(&e, 0, 1000, true, true), Transformada { dx: 0, dy: 200, opacidad: 0 });
        assert_eq!(desliz(&e, 1000, 1000, true, true), Transformada { dx: 0, dy: 0, opacidad: 255 });
        assert_eq!(desliz(&e, 500, 1000, false, true).dy, -100);
        // Deslizar, la pantalla entera y sin fundir; desvanecer, sin moverse.
        let d = efectos::Efecto::de(Tipo::Deslizar);
        assert_eq!(desliz(&d, 500, 1000, true, false), Transformada { dx: 0, dy: -500, opacidad: 255 });
        let f = efectos::Efecto::de(Tipo::Desvanecer);
        assert_eq!(desliz(&f, 500, 1000, true, false).dy, 0);
    }

    #[test]
    fn el_destino_de_una_imagen_mayor() {
        let v = Rect { x: 100, y: 100, w: 200, h: 100 };
        assert_eq!(destino_de(v, v, Rect { x: 120, y: 110, w: 160, h: 80 }), Rect { x: 120, y: 110, w: 160, h: 80 });
        let img = Rect { x: 90, y: 90, w: 220, h: 120 };
        assert_eq!(destino_de(img, v, Rect { x: 150, y: 125, w: 100, h: 50 }), Rect { x: 145, y: 120, w: 110, h: 60 });
    }
}
