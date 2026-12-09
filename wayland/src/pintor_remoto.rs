//! El pintor remoto y el protocolo de escena (G3 de S38): el cuadro descrito (`pintor::Cuadro`), por un canal, al
//! servidor de composición del dominio de gráficos (`caja-linux/invitado/componer_gl.c`), que lo pinta con la GPU.
//!
//! **El protocolo** (versión 1). Mensajes con cabecera de dos palabras: tipo y largo en bytes (cabecera incluida,
//! múltiplo de 4, como mucho `MAX_MENSAJE`). Todo en palabras de 32 bits, little-endian; los números con signo, en
//! complemento a dos. Lo que manda el compositor:
//!
//! - `HOLA` [versión, ancho, alto]: lo primero. El servidor contesta `LISTO` [versión, lado máximo, banderas] (bandera
//!   1: deja leer el cuadro; 2: acepta memoria compartida).
//! - `MEMORIA` [id, tamaño (dos palabras)]: un objeto de memoria compartida que el servidor proyecta solo para leer.
//!   El objeto no va en los bytes: en el PC, un descriptor (SCM_RIGHTS) con el mensaje; en DashOS, la llave que el
//!   monitor del dominio pone en la ventana compartida (G6). `OLVIDAR_MEMORIA` [id] la suelta.
//! - `CUADRO` [número, ancho, alto, fondo, banderas (1: oscuro), daños, capas], los daños (x, y, ancho, alto) y las
//!   capas. Cada capa: tipo, rect (4), origen (2), opacidad, transformación (hoy solo 0), banderas (1: con las
//!   esquinas de abajo redondeadas; 2: lo transparente del todo no se toca, el cursor), rect de las esquinas (4); y
//!   según el tipo:
//!   - `SUPERFICIE`: id, ancho, alto, formato, fuente (0 en línea, 1 memoria), memoria, desplazamiento (2), paso,
//!     subidas, y cada subida (x, y, ancho, alto en el búfer) con sus píxeles detrás si van en línea. El servidor
//!     guarda una textura por superficie y solo sube lo que se le dice: lo nuevo, entero; luego, lo dañado.
//!   - `IMAGEN`: formato y los píxeles del rect (lo del compositor: barras, pestañas, tiras, cursor), solo lo que cae
//!     en los daños.
//!   - `SOMBRA`: la ventana (4) y el radio.
//! - `OLVIDAR` [superficie]: la textura ya no hace falta.
//! - `LEER` [x, y, ancho, alto]: devuelve esos píxeles del cuadro (`PIXELES`), si el servidor lo deja (pruebas).
//!
//! El servidor contesta cada cuadro con `HECHO` [número, µs de CPU, µs de pared] y, si algo no le cuadra, con `ERROR`
//! [código, largo, texto] y cierra: el pintor da el canal por roto. El servidor pinta solo los daños, encima de su
//! cuadro anterior, como el pintor de CPU: el resultado es el mismo, píxel a píxel.
//!
//! **Si el servidor cae** (el canal se rompe, un error, o no contesta en `plazo_ms`), `pintar` da `Pintado::Fallo`.
//! `Reserva` pinta entonces por CPU la pantalla entera y lo vuelve a intentar cada `reintento` cuadros; al volver, el
//! servidor empieza sin nada y todo se sube entero.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use crate::escena::{Cliente, Rect};
use crate::pintor::{cursor_pixel, cursor_rect, Capa, Cuadro, Fuente, Pintado, Pintor, PintorCpu};
use crate::shm::{Bufer, ARGB8888};

pub const VERSION: u32 = 1;

pub const HOLA: u32 = 1;
pub const MEMORIA: u32 = 2;
pub const OLVIDAR_MEMORIA: u32 = 3;
pub const OLVIDAR: u32 = 4;
pub const CUADRO: u32 = 5;
pub const LEER: u32 = 6;

pub const LISTO: u32 = 101;
pub const HECHO: u32 = 102;
pub const PIXELES: u32 = 103;
pub const ERROR: u32 = 104;

pub const CAPA_SUPERFICIE: u32 = 1;
pub const CAPA_IMAGEN: u32 = 2;
pub const CAPA_SOMBRA: u32 = 3;

pub const FUENTE_EN_LINEA: u32 = 0;
pub const FUENTE_MEMORIA: u32 = 1;

pub const CAPA_ESQUINAS: u32 = 1;
pub const CAPA_SALTAR_TRANSPARENTE: u32 = 2;

pub const LISTO_LEER: u32 = 1;
pub const LISTO_MEMORIA: u32 = 2;

/// Topes del protocolo (el servidor rechaza lo que se pase).
pub const MAX_MENSAJE: usize = 64 << 20;
pub const MAX_CAPAS: usize = 1024;
pub const MAX_DANOS: usize = 256;
pub const MAX_SUBIDAS: usize = 64;
pub const MAX_LADO: i32 = 16384;

/// Lo que recibe un transporte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recibido {
    /// Un mensaje entero.
    Mensaje,
    /// Nada en el plazo.
    Nada,
    /// El canal se rompió.
    Roto,
}

/// El canal con el servidor. En el PC, un socket de Unix (con la memoria como descriptores) o de TCP (sin memoria
/// compartida: todo en línea); en DashOS, el canal del dominio de gráficos (S38, G5 y G6).
pub trait Transporte {
    /// Abre el canal (o lo vuelve a abrir tras una caída). `false`: no hay servidor.
    fn conectar(&mut self) -> bool;
    /// Manda bytes (uno o varios mensajes enteros). `false`: el canal se rompió.
    fn enviar(&mut self, bytes: &[u8]) -> bool;
    /// Un mensaje del servidor, esperando hasta `plazo_ms` (0: sin esperar).
    fn recibir(&mut self, plazo_ms: u32, mensaje: &mut Vec<u8>) -> Recibido;
    /// La memoria compartida con el servidor donde empiezan `px`: su id de `MEMORIA` y dónde empiezan dentro. Si hace
    /// falta, la manda antes (`MEMORIA`). `None`: no está en memoria compartida y va en línea.
    fn memoria_de(&mut self, _px: &[u8]) -> Option<(u32, u64)> {
        None
    }
}

/// Lo que el pintor sabe de la textura de una superficie en el servidor.
struct Textura {
    id: u32,
    ancho: u32,
    alto: u32,
    formato: u32,
    cuadro: u32,
}

/// El pintor que manda el cuadro al servidor de composición.
pub struct PintorRemoto<T: Transporte> {
    pub transporte: T,
    conectado: bool,
    /// Lo que mide el cuadro del servidor (el del último cuadro mandado en esta conexión).
    medidas: Option<(i32, i32)>,
    texturas: BTreeMap<(Cliente, u32), Textura>,
    siguiente: u32,
    numero: u32,
    hecho: u32,
    /// Cuánto se espera una respuesta del servidor antes de darlo por caído.
    pub plazo_ms: u32,
    /// Cuántos cuadros sin `HECHO` se dejan en vuelo antes de esperar.
    pub max_en_vuelo: u32,
    /// Lo que contestó el servidor al saludo.
    pub max_lado: u32,
    pub banderas: u32,
    /// Lo que dijo el servidor en su último `ERROR` (o por qué se dio por caído).
    pub error: Option<String>,
    /// µs de CPU y de pared del servidor, sumados, y cuántos cuadros.
    pub servidor: (u64, u64, u64),
    /// Bytes mandados, sumados.
    pub mandado: u64,
    m: Vec<u8>,
    r: Vec<u8>,
    cursor: Vec<u8>,
}

/// Escribe palabras de 32 bits.
fn w(m: &mut Vec<u8>, v: u32) {
    m.extend_from_slice(&v.to_le_bytes());
}

fn wr(m: &mut Vec<u8>, r: Rect) {
    for v in [r.x, r.y, r.w, r.h] {
        w(m, v as u32);
    }
}

fn palabra(m: &[u8], i: usize) -> Option<u32> {
    m.get(4 * i..4 * i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Lo que abarcan unos rectángulos.
fn caja(rs: &[Rect]) -> Rect {
    let mut it = rs.iter().filter(|r| !r.vacio());
    let Some(&p) = it.next() else { return Rect::default() };
    let (mut x0, mut y0, mut x1, mut y1) = (p.x as i64, p.y as i64, p.x as i64 + p.w as i64, p.y as i64 + p.h as i64);
    for r in it {
        x0 = x0.min(r.x as i64);
        y0 = y0.min(r.y as i64);
        x1 = x1.max(r.x as i64 + r.w as i64);
        y1 = y1.max(r.y as i64 + r.h as i64);
    }
    Rect { x: x0 as i32, y: y0 as i32, w: (x1 - x0) as i32, h: (y1 - y0) as i32 }
}

/// Copia al mensaje los píxeles de `r` (coordenadas de la fuente) de unos píxeles con paso `linea` (0: cada fila
/// repite la primera).
fn copiar(m: &mut Vec<u8>, px: &[u8], linea: usize, r: Rect) {
    for fila in r.y..r.y + r.h {
        let i = fila as usize * linea + r.x as usize * 4;
        m.extend_from_slice(&px[i..i + r.w as usize * 4]);
    }
}

/// Un mensaje sin cuerpo variable.
pub fn mensaje(tipo: u32, palabras: &[u32]) -> Vec<u8> {
    let mut m = Vec::with_capacity(8 + 4 * palabras.len());
    w(&mut m, tipo);
    w(&mut m, (8 + 4 * palabras.len()) as u32);
    for &p in palabras {
        w(&mut m, p);
    }
    m
}

impl<T: Transporte> PintorRemoto<T> {
    pub fn new(transporte: T) -> Self {
        // Lo de fuera solo sabe de opaco o transparente: lo medio transparente (el suavizado del borde, la sombra) se
        // queda o se va según su alfa, mezclado con negro.
        let lado = crate::pintor::CURSOR_LADO;
        let mut cursor = Vec::with_capacity((lado * lado * 4) as usize);
        for y in 0..lado {
            for x in 0..lado {
                let c = cursor_pixel(x, y).filter(|c| c >> 24 >= 0xa0).map_or(0, |c| crate::pintor::sobre(c, 0xff00_0000));
                cursor.extend_from_slice(&c.to_le_bytes());
            }
        }
        PintorRemoto {
            transporte,
            conectado: false,
            medidas: None,
            texturas: BTreeMap::new(),
            siguiente: 1,
            numero: 0,
            hecho: 0,
            plazo_ms: 1000,
            max_en_vuelo: 2,
            max_lado: 0,
            banderas: 0,
            error: None,
            servidor: (0, 0, 0),
            mandado: 0,
            m: Vec::new(),
            r: Vec::new(),
            cursor,
        }
    }

    pub fn conectado(&self) -> bool {
        self.conectado
    }

    /// Abre el canal y saluda. El servidor empieza sin nada: todo se manda entero.
    pub fn conectar(&mut self) -> bool {
        self.desconectar(None);
        if !self.transporte.conectar() || !self.enviar_mensaje(&mensaje(HOLA, &[VERSION, 0, 0])) {
            return false;
        }
        loop {
            match self.transporte.recibir(self.plazo_ms, &mut self.r) {
                Recibido::Mensaje => {}
                _ => {
                    self.error = Some("el servidor no saluda".into());
                    return false;
                }
            }
            match palabra(&self.r, 0) {
                Some(LISTO) if palabra(&self.r, 2) == Some(VERSION) => {
                    self.max_lado = palabra(&self.r, 3).unwrap_or(0);
                    self.banderas = palabra(&self.r, 4).unwrap_or(0);
                    self.conectado = true;
                    return true;
                }
                Some(ERROR) | Some(LISTO) => {
                    self.error = Some(texto_error(&self.r));
                    return false;
                }
                _ => {}
            }
        }
    }

    fn desconectar(&mut self, por: Option<&str>) {
        if let Some(p) = por {
            self.error = Some(p.into());
        }
        self.conectado = false;
        self.medidas = None;
        self.texturas.clear();
        self.numero = 0;
        self.hecho = 0;
    }

    fn enviar_mensaje(&mut self, m: &[u8]) -> bool {
        self.mandado += m.len() as u64;
        self.transporte.enviar(m)
    }

    /// Atiende una respuesta. `false`: el servidor se queja (o dice algo que no se entiende).
    fn atender(&mut self) -> bool {
        match palabra(&self.r, 0) {
            Some(HECHO) => {
                self.hecho = palabra(&self.r, 2).unwrap_or(self.hecho);
                self.servidor.0 += palabra(&self.r, 3).unwrap_or(0) as u64;
                self.servidor.1 += palabra(&self.r, 4).unwrap_or(0) as u64;
                self.servidor.2 += 1;
                true
            }
            Some(PIXELES) => true,
            _ => {
                self.desconectar(Some(&texto_error(&self.r)));
                false
            }
        }
    }

    /// Lo que haya llegado, sin esperar; y si hay demasiados cuadros en vuelo, espera.
    fn ponerse_al_dia(&mut self) -> bool {
        loop {
            let espera = if self.numero.wrapping_sub(self.hecho) > self.max_en_vuelo { self.plazo_ms } else { 0 };
            match self.transporte.recibir(espera, &mut self.r) {
                Recibido::Mensaje => {
                    if !self.atender() {
                        return false;
                    }
                }
                Recibido::Nada if espera == 0 => return true,
                Recibido::Nada => {
                    self.desconectar(Some("el servidor no contesta a tiempo"));
                    return false;
                }
                Recibido::Roto => {
                    self.desconectar(Some("el canal con el servidor se rompió"));
                    return false;
                }
            }
        }
    }

    /// Espera a que el servidor acabe todo lo mandado.
    pub fn esperar(&mut self) -> bool {
        while self.conectado && self.hecho != self.numero {
            match self.transporte.recibir(self.plazo_ms, &mut self.r) {
                Recibido::Mensaje if self.atender() => {}
                _ => {
                    self.desconectar(Some("el servidor no acaba"));
                    return false;
                }
            }
        }
        self.conectado
    }

    /// Lo que el servidor tiene en `r` de su cuadro (si lo deja: pruebas), ARGB como el pintor de CPU.
    pub fn leer(&mut self, r: Rect) -> Option<Vec<u32>> {
        if !self.conectado || !self.enviar_mensaje(&mensaje(LEER, &[r.x as u32, r.y as u32, r.w as u32, r.h as u32])) {
            return None;
        }
        loop {
            if self.transporte.recibir(self.plazo_ms * 4, &mut self.r) != Recibido::Mensaje || !self.atender() {
                self.desconectar(Some("el servidor no devuelve el cuadro"));
                return None;
            }
            if palabra(&self.r, 0) == Some(PIXELES) {
                let n = (r.w * r.h) as usize;
                let px = self.r.get(24..24 + 4 * n)?;
                return Some(px.chunks_exact(4).map(|o| u32::from_le_bytes([o[0], o[1], o[2], o[3]])).collect());
            }
        }
    }

    /// Escribe el cuadro en `self.m`. `None` si no cabe en el protocolo.
    fn escribir(&mut self, c: &Cuadro, danos: &[Rect]) -> Option<()> {
        let mut m = core::mem::take(&mut self.m);
        m.clear();
        w(&mut m, CUADRO);
        w(&mut m, 0);
        w(&mut m, self.numero);
        w(&mut m, c.medidas.0 as u32);
        w(&mut m, c.medidas.1 as u32);
        w(&mut m, c.fondo);
        w(&mut m, c.oscuro as u32);
        w(&mut m, danos.len() as u32);
        let n_capas = m.len();
        w(&mut m, 0);
        for d in danos {
            wr(&mut m, *d);
        }
        let bbox = caja(danos);
        let mut capas = 0usize;
        let mut bien = true;
        for capa in c.capas {
            if self.escribir_capa(&mut m, capa, bbox) {
                capas += 1;
            }
            if capas > MAX_CAPAS {
                bien = false;
                break;
            }
        }
        // El cursor, encima de todo, como una imagen más (opaco donde se ve, transparente donde no).
        if let Some(cur) = c.cursor.filter(|_| !c.oscuro) {
            let r = cursor_rect(cur);
            let lado = crate::pintor::CURSOR_LADO as u32;
            let b = Bufer { pool: 0, desplazamiento: 0, ancho: lado, alto: lado, linea: lado as usize * 4, formato: ARGB8888 };
            let cursor = core::mem::take(&mut self.cursor);
            if self.escribir_capa_con(&mut m, &Capa::propia(r, (r.x, r.y), &cursor, b), bbox, CAPA_SALTAR_TRANSPARENTE) {
                capas += 1;
            }
            self.cursor = cursor;
        }
        m[n_capas..n_capas + 4].copy_from_slice(&(capas as u32).to_le_bytes());
        let largo = m.len() as u32;
        m[4..8].copy_from_slice(&largo.to_le_bytes());
        bien &= m.len() <= MAX_MENSAJE && capas <= MAX_CAPAS;
        self.m = m;
        bien.then_some(())
    }

    /// Una capa; `false` si no se manda (no cae en los daños: solo las imágenes).
    fn escribir_capa(&mut self, m: &mut Vec<u8>, capa: &Capa, bbox: Rect) -> bool {
        self.escribir_capa_con(m, capa, bbox, 0)
    }

    fn escribir_capa_con(&mut self, m: &mut Vec<u8>, capa: &Capa, bbox: Rect, banderas: u32) -> bool {
        let comun = |m: &mut Vec<u8>, tipo: u32, rect: Rect, origen: (i32, i32)| {
            w(m, tipo);
            wr(m, rect);
            w(m, origen.0 as u32);
            w(m, origen.1 as u32);
            w(m, capa.opacidad as u32);
            w(m, 0);
            w(m, banderas | if capa.esquinas.is_some() { CAPA_ESQUINAS } else { 0 });
            wr(m, capa.esquinas.unwrap_or_default());
        };
        match capa.fuente {
            Fuente::Sombra { ventana, radio } => {
                comun(m, CAPA_SOMBRA, capa.rect, capa.origen);
                wr(m, ventana);
                w(m, radio as u32);
            }
            Fuente::Pixeles { px, bufer, superficie: None } => {
                // Lo del compositor: solo lo que cae en los daños, en línea.
                let r = capa.rect.cruce(bbox);
                if r.vacio() {
                    return false;
                }
                comun(m, CAPA_IMAGEN, r, (r.x, r.y));
                w(m, bufer.formato);
                copiar(m, px, bufer.linea, Rect { x: r.x - capa.origen.0, y: r.y - capa.origen.1, w: r.w, h: r.h });
            }
            Fuente::Pixeles { px, bufer, superficie: Some(s) } => {
                comun(m, CAPA_SUPERFICIE, capa.rect, capa.origen);
                let numero = self.numero;
                let (ancho, alto) = (bufer.ancho, bufer.alto);
                let siguiente = &mut self.siguiente;
                let t = self.texturas.entry(s.clave).or_insert_with(|| {
                    let id = *siguiente;
                    *siguiente = siguiente.wrapping_add(1).max(1);
                    Textura { id, ancho: 0, alto: 0, formato: u32::MAX, cuadro: numero }
                });
                let nueva = (t.ancho, t.alto, t.formato) != (ancho, alto, bufer.formato);
                (t.ancho, t.alto, t.formato, t.cuadro) = (ancho, alto, bufer.formato, numero);
                let id = t.id;
                let todo = Rect { x: 0, y: 0, w: ancho as i32, h: alto as i32 };
                let mut subidas: Vec<Rect> = if nueva {
                    alloc::vec![todo]
                } else {
                    s.danos.iter().map(|d| d.cruce(todo)).filter(|d| !d.vacio()).collect()
                };
                if subidas.len() > MAX_SUBIDAS {
                    subidas = alloc::vec![caja(&subidas)];
                }
                w(m, id);
                w(m, ancho);
                w(m, alto);
                w(m, bufer.formato);
                match self.transporte.memoria_de(px) {
                    Some((mem, desp)) => {
                        for v in [FUENTE_MEMORIA, mem, desp as u32, (desp >> 32) as u32, bufer.linea as u32, subidas.len() as u32] {
                            w(m, v);
                        }
                        for d in &subidas {
                            wr(m, *d);
                        }
                    }
                    None => {
                        for v in [FUENTE_EN_LINEA, 0, 0, 0, bufer.linea as u32, subidas.len() as u32] {
                            w(m, v);
                        }
                        for d in &subidas {
                            wr(m, *d);
                            copiar(m, px, bufer.linea, *d);
                        }
                    }
                }
            }
        }
        true
    }
}

impl<T: Transporte> Pintor for PintorRemoto<T> {
    fn pintar(&mut self, c: &Cuadro) -> Pintado {
        if !self.conectado && !self.conectar() {
            return Pintado::Fallo;
        }
        // Sin daños en la pantalla, solo se manda algo si una superficie cambió (fuera de la pantalla: su textura tiene
        // que estar al día para cuando se vea).
        let cambiadas = c.capas.iter().any(|k| matches!(k.fuente, Fuente::Pixeles { superficie: Some(s), .. } if !s.danos.is_empty()));
        if c.danos.is_empty() && !cambiadas && self.medidas == Some(c.medidas) {
            return Pintado::Danos;
        }
        // El primer cuadro de una conexión, o con otras medidas: el servidor no tiene nada; se pinta todo.
        let danos = if self.medidas != Some(c.medidas) || c.danos.len() > MAX_DANOS { c.zonas } else { c.danos };
        self.numero = self.numero.wrapping_add(1);
        if self.escribir(c, danos).is_none() {
            self.desconectar(Some("el cuadro no cabe en el protocolo"));
            return Pintado::Fallo;
        }
        // Las superficies que ya no están: fuera su textura.
        let numero = self.numero;
        let viejas: Vec<(Cliente, u32)> = self.texturas.iter().filter(|(_, t)| t.cuadro != numero).map(|(k, _)| *k).collect();
        for k in viejas {
            let id = self.texturas.remove(&k).map(|t| t.id).unwrap_or(0);
            let mut o = mensaje(OLVIDAR, &[id]);
            self.m.append(&mut o);
        }
        let m = core::mem::take(&mut self.m);
        let bien = self.enviar_mensaje(&m);
        self.m = m;
        if !bien {
            self.desconectar(Some("el canal con el servidor se rompió"));
            return Pintado::Fallo;
        }
        self.medidas = Some(c.medidas);
        if !self.ponerse_al_dia() {
            return Pintado::Fallo;
        }
        Pintado::Danos
    }
}

/// El texto de un `ERROR` del servidor.
pub fn texto_error(m: &[u8]) -> String {
    match palabra(m, 0) {
        Some(ERROR) => {
            let largo = palabra(m, 3).unwrap_or(0) as usize;
            let t = m.get(16..16 + largo).unwrap_or(&[]);
            alloc::format!("el servidor dice ({}): {}", palabra(m, 2).unwrap_or(0), String::from_utf8_lossy(t))
        }
        Some(t) => alloc::format!("el servidor manda un mensaje inesperado ({t})"),
        None => "el servidor manda un mensaje vacío".into(),
    }
}

/// El pintor remoto con el de CPU de reserva: si el remoto cae, pinta por CPU la pantalla entera (`Pintado::Todo`) y
/// vuelve a intentar el remoto cada `reintento` cuadros. Vive con el compositor; cada cuadro se le da la pantalla
/// (`con`).
pub struct Reserva<T: Transporte> {
    pub remoto: PintorRemoto<T>,
    /// Si el último cuadro lo pintó el remoto (entonces la pantalla de la CPU no está al día).
    pub activo: bool,
    pub reintento: u32,
    espera: u32,
    /// Cuántas veces cayó.
    pub caidas: u32,
}

impl<T: Transporte> Reserva<T> {
    pub fn new(remoto: PintorRemoto<T>) -> Self {
        Reserva { remoto, activo: false, reintento: 300, espera: u32::MAX, caidas: 0 }
    }

    pub fn con<'a>(&'a mut self, pantalla: &'a mut [u32], linea: usize) -> ConReserva<'a, T> {
        ConReserva { r: self, cpu: PintorCpu { pantalla, linea } }
    }
}

pub struct ConReserva<'a, T: Transporte> {
    r: &'a mut Reserva<T>,
    cpu: PintorCpu<'a>,
}

impl<T: Transporte> Pintor for ConReserva<'_, T> {
    fn pintar(&mut self, c: &Cuadro) -> Pintado {
        let r = &mut *self.r;
        let probar = r.activo || {
            r.espera = r.espera.saturating_add(1);
            r.espera >= r.reintento
        };
        if probar {
            let antes = r.activo;
            r.espera = 0;
            match r.remoto.pintar(c) {
                Pintado::Fallo => {
                    r.activo = false;
                    if antes {
                        r.caidas += 1;
                    }
                }
                p => {
                    r.activo = true;
                    return p;
                }
            }
            // Si el remoto pintaba, la pantalla de la CPU está vieja: entera.
            if antes {
                self.cpu.pintar(&Cuadro { danos: c.zonas, ..*c });
                return Pintado::Todo;
            }
        }
        self.cpu.pintar(c)
    }
}
