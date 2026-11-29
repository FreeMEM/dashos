//! La salida de ahi.device y audio.device nativos (`caja/sonido`) en la caja como programa de Linux: un flujo estéreo
//! de 16 bits a 48 kHz en el servidor de sonido del escritorio, por el protocolo nativo de PulseAudio (que también
//! habla PipeWire, con pipewire-pulse), a mano y sin libc. La de DashOS es `../sonido.rs`.
//!
//! - El zócalo: `$PULSE_SERVER` (`unix:camino`) o `$XDG_RUNTIME_DIR/pulse/native`. Sin él, callada, como DashOS sin la
//!   llave "sonido": lo que suena se tira al ritmo del reloj, y las peticiones de AHI acaban igual. La salida, la de serie del servidor o la que diga `$CAJA_AMIGA_SONIDO` (su nombre).
//! - El flujo se abre la primera vez que algo suena (la caja no ocupa el servidor si nadie suena): `AUTH` (con la galleta
//!   de `~/.config/pulse/cookie`, si está), `SET_CLIENT_NAME` y `CREATE_PLAYBACK_STREAM`. Se anuncia la versión 13 del
//!   protocolo, la más vieja que tiene todo lo que hace falta: menos campos que rellenar.
//! - Los datos van en paquetes al canal del flujo, nunca más de lo que el servidor ha pedido (lo que dice al crearlo y
//!   cada `REQUEST`). Lo que el zócalo no acepta ahora se guarda y sale después: la caja no espera nunca.
//!
//! Un paquete: cinco palabras big-endian (largo, canal, posición alta y baja, banderas) y lo suyo. Los de órdenes van
//! al canal $FFFFFFFF y son una lista de valores con su marca ("L" un u32, "t" una cadena, "a" el formato...).

use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::plataforma;
use crate::sys::{self, Camino};

const VERSION: u32 = 13;
const CANAL_ORDENES: u32 = 0xFFFF_FFFF;
const ERROR: u32 = 0;
const REPLY: u32 = 2;
const CREATE_PLAYBACK_STREAM: u32 = 3;
const AUTH: u32 = 8;
const SET_CLIENT_NAME: u32 = 9;
const REQUEST: u32 = 61;
const PLAYBACK_STREAM_KILLED: u32 = 64;
const S16LE: u8 = 3;
const VOLUMEN_NORMAL: u32 = 0x1_0000;
/// Lo que pide el flujo al servidor: 150 ms en su búfer, que suene en cuanto tenga algo y que pida de 10 en 10 ms.
/// Con algo que esperar antes de sonar (`prebuf`), PipeWire no empieza con los 40 ms que la mezcla lleva por delante,
/// aunque diga que sí (pide más de lo que contesta): sin esperar, empieza, y si se queda sin nada suena silencio.
const CUADRO: u32 = 4;
const OBJETIVO: u32 = 7200 * CUADRO;
const ADELANTO_US: u64 = 100_000;
const PARA_EMPEZAR: u32 = 0;
const PEDIDO_MINIMO: u32 = 480 * CUADRO;
/// Lo que se espera a cada respuesta del servidor al abrir.
const PLAZO_MS: u64 = 2000;
/// Lo más que se guarda sin salir por el zócalo.
const MAX_GUARDADO: usize = 256 * 1024;

enum Estado {
    /// Aún no se ha intentado.
    Cerrada,
    Abierta(Flujo),
    /// No hay servidor, o se cortó: callada desde entonces.
    Fallida,
}

struct Flujo {
    fd: i32,
    canal: u32,
    /// Bytes que el servidor ha pedido y aún no se le han dado.
    credito: usize,
    /// Lo escrito que el zócalo aún no aceptó.
    salida: Vec<u8>,
    /// Lo leído del zócalo que aún no forma un paquete entero.
    entrada: Vec<u8>,
}

pub(crate) struct SalidaCaja {
    zocalo: Option<String>,
    estado: RefCell<Estado>,
}

impl SalidaCaja {
    pub fn nueva() -> SalidaCaja {
        SalidaCaja { zocalo: camino_del_servidor(), estado: RefCell::new(Estado::Cerrada) }
    }

    pub fn hay_servicio(&self) -> bool {
        self.zocalo.is_some()
    }

    /// Cuánto tiene que mezclar la caja por delante de lo que suena: más que el de serie (40 ms), porque el servidor
    /// pide de unos 40 en 40 ms (su cuanto) y lo que llega tarde se pierde.
    pub fn adelanto_us(&self) -> Option<u64> {
        Some(ADELANTO_US)
    }

    /// Lee lo que haya mandado el servidor y saca lo guardado; si se cortó, queda callada.
    fn atender(&self) {
        let mut e = self.estado.borrow_mut();
        let Estado::Abierta(f) = &mut *e else { return };
        if !f.atender() {
            sys::close(f.fd);
            crate::di("sonido: el servidor de sonido cortó el flujo; callada");
            *e = Estado::Fallida;
        }
    }
}

impl caja_sonido::Salida for SalidaCaja {
    fn hueco(&self) -> usize {
        self.atender();
        match &*self.estado.borrow() {
            // Aún sin abrir: lo que cabrá cuando se abra (se abre al escribir). Callada (sin servidor, o cortado), lo
            // mismo: lo escrito se tira y la mezcla va al ritmo del reloj (`pendientes` da `None`). Con 0, AHI no
            // devolvía nunca las escrituras y el programa se quedaba esperando (AmigaAMP).
            Estado::Cerrada | Estado::Fallida => (OBJETIVO / CUADRO) as usize,
            Estado::Abierta(f) => f.credito / CUADRO as usize,
        }
    }

    fn escribir(&mut self, cuadros: &[[i16; 2]]) {
        if cuadros.is_empty() {
            return;
        }
        if self.zocalo.is_none() {
            return;
        }
        if matches!(*self.estado.borrow(), Estado::Cerrada) {
            let nuevo = match self.zocalo.as_deref().and_then(abrir) {
                Some(f) => {
                    crate::di("sonido: flujo abierto en el servidor de sonido (estéreo, 16 bits, 48 kHz)");
                    Estado::Abierta(f)
                }
                None => {
                    crate::di("sonido: no se pudo abrir el flujo en el servidor de sonido; callada");
                    Estado::Fallida
                }
            };
            *self.estado.borrow_mut() = nuevo;
        }
        let mut e = self.estado.borrow_mut();
        let Estado::Abierta(f) = &mut *e else { return };
        let n = cuadros.len().min(f.credito / CUADRO as usize);
        if n == 0 || f.salida.len() > MAX_GUARDADO {
            return;
        }
        let mut datos = Vec::with_capacity(n * CUADRO as usize);
        for c in &cuadros[..n] {
            datos.extend_from_slice(&c[0].to_le_bytes());
            datos.extend_from_slice(&c[1].to_le_bytes());
        }
        f.credito -= datos.len();
        let canal = f.canal;
        f.paquete(canal, &datos);
        drop(e);
        self.atender();
    }

    fn pendientes(&self) -> Option<usize> {
        // La mezcla pregunta esto antes que `hueco`: aquí también se leen los REQUEST del servidor.
        self.atender();
        match &*self.estado.borrow() {
            // Lo que el servidor tiene sin sonar: su objetivo menos lo que pide, y lo que aún no salió.
            Estado::Abierta(f) => Some(((OBJETIVO as usize).saturating_sub(f.credito) + f.salida.len()) / CUADRO as usize),
            _ => None,
        }
    }
}

impl Flujo {
    /// Pone un paquete en la salida.
    fn paquete(&mut self, canal: u32, datos: &[u8]) {
        for v in [datos.len() as u32, canal, 0, 0, 0] {
            self.salida.extend_from_slice(&v.to_be_bytes());
        }
        self.salida.extend_from_slice(datos);
    }

    /// Saca lo que se pueda de la salida y atiende lo que llegue (los `REQUEST`). Falso si el flujo ya no vale.
    fn atender(&mut self) -> bool {
        while !self.salida.is_empty() {
            match sys::mandar(self.fd, &self.salida, None) {
                Ok(n) => {
                    self.salida.drain(..n.min(self.salida.len()));
                }
                Err(e) if e == sys::EAGAIN || e == sys::EINTR => break,
                Err(_) => return false,
            }
        }
        let mut buf = [0u8; 4096];
        loop {
            match sys::tomar(self.fd, &mut buf, false) {
                Ok((0, _, _)) => return false,
                Ok((n, _, _)) => self.entrada.extend_from_slice(&buf[..n.min(buf.len())]),
                Err(e) if e == sys::EAGAIN || e == sys::EINTR => break,
                Err(_) => return false,
            }
        }
        while let Some((canal, cuerpo)) = sacar_paquete(&mut self.entrada) {
            if canal != CANAL_ORDENES {
                continue;
            }
            let mut l = Lector::nuevo(&cuerpo);
            match (l.u32(), l.u32()) {
                (Some(REQUEST), Some(_)) => {
                    if let (Some(c), Some(n)) = (l.u32(), l.u32())
                        && c == self.canal
                    {
                        self.credito = self.credito.saturating_add(n as usize).min(OBJETIVO as usize);
                    }
                }
                (Some(PLAYBACK_STREAM_KILLED), Some(_)) => {
                    if l.u32() == Some(self.canal) {
                        return false;
                    }
                }
                _ => {}
            }
        }
        true
    }
}

/// El camino del zócalo del servidor de sonido, si existe.
fn camino_del_servidor() -> Option<String> {
    let c = match sys::entorno(b"PULSE_SERVER\0") {
        Some(s) => {
            let s = core::str::from_utf8(s).ok()?;
            String::from(s.strip_prefix("unix:")?)
        }
        None => {
            let d = core::str::from_utf8(sys::entorno(b"XDG_RUNTIME_DIR\0")?).ok()?;
            alloc::format!("{}/pulse/native", d)
        }
    };
    let camino = Camino::de(&c)?;
    sys::statx(sys::AT_FDCWD, &camino, false).ok()?;
    Some(c)
}

/// La galleta de `~/.config/pulse/cookie` (256 bytes), o ceros (PipeWire no la mira).
fn galleta() -> [u8; 256] {
    let mut g = [0u8; 256];
    let casa = sys::entorno(b"HOME\0").and_then(|h| core::str::from_utf8(h).ok());
    if let Some(c) = casa.and_then(|h| Camino::de(&alloc::format!("{}/.config/pulse/cookie", h)))
        && let Ok(fd) = sys::openat(sys::AT_FDCWD, &c, sys::O_RDONLY, 0)
    {
        let _ = sys::pread(fd, &mut g, 0);
        sys::close(fd);
    }
    g
}

/// Una orden: su número, su etiqueta y lo que lleva.
struct Orden(Vec<u8>);

impl Orden {
    fn nueva(orden: u32, etiqueta: u32) -> Orden {
        let mut o = Orden(Vec::new());
        o.u32(orden).u32(etiqueta);
        o
    }
    fn u32(&mut self, v: u32) -> &mut Orden {
        self.0.push(b'L');
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn si_no(&mut self, v: bool) -> &mut Orden {
        self.0.push(if v { b'1' } else { b'0' });
        self
    }
    fn nula(&mut self) -> &mut Orden {
        self.0.push(b'N');
        self
    }
    fn bytes(&mut self, b: &[u8]) -> &mut Orden {
        self.0.push(b'x');
        self.0.extend_from_slice(&(b.len() as u32).to_be_bytes());
        self.0.extend_from_slice(b);
        self
    }
    /// Una lista de propiedades de texto ("P", y por cada una su nombre, su largo y su valor con el 0; "N" al final).
    fn propiedades(&mut self, p: &[(&str, &str)]) -> &mut Orden {
        self.0.push(b'P');
        for (k, v) in p {
            self.0.push(b't');
            self.0.extend_from_slice(k.as_bytes());
            self.0.push(0);
            let mut valor = Vec::from(v.as_bytes());
            valor.push(0);
            self.u32(valor.len() as u32).bytes(&valor);
        }
        self.nula()
    }
}

/// Lee una orden del servidor.
struct Lector<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Lector<'a> {
    fn nuevo(b: &'a [u8]) -> Lector<'a> {
        Lector { b, i: 0 }
    }
    fn u32(&mut self) -> Option<u32> {
        if *self.b.get(self.i)? != b'L' {
            return None;
        }
        let v = self.b.get(self.i + 1..self.i + 5)?;
        self.i += 5;
        Some(u32::from_be_bytes([v[0], v[1], v[2], v[3]]))
    }
}

/// Saca de `entrada` el primer paquete entero, si lo hay: su canal y lo que lleva.
fn sacar_paquete(entrada: &mut Vec<u8>) -> Option<(u32, Vec<u8>)> {
    if entrada.len() < 20 {
        return None;
    }
    let largo = u32::from_be_bytes([entrada[0], entrada[1], entrada[2], entrada[3]]) as usize;
    let canal = u32::from_be_bytes([entrada[4], entrada[5], entrada[6], entrada[7]]);
    if entrada.len() < 20 + largo {
        return None;
    }
    let cuerpo = entrada[20..20 + largo].to_vec();
    entrada.drain(..20 + largo);
    Some((canal, cuerpo))
}

/// Manda una orden y espera su respuesta: lo que lleva tras el número y la etiqueta. `None` si da error o no llega.
fn preguntar(f: &mut Flujo, orden: &Orden, etiqueta: u32) -> Option<Vec<u8>> {
    f.paquete(CANAL_ORDENES, &orden.0);
    let hasta = plataforma::ahora_us() + PLAZO_MS * 1000;
    loop {
        if !f.atender_abriendo() {
            return None;
        }
        while let Some((canal, cuerpo)) = sacar_paquete(&mut f.entrada) {
            if canal != CANAL_ORDENES {
                continue;
            }
            let mut l = Lector::nuevo(&cuerpo);
            match (l.u32(), l.u32()) {
                (Some(REPLY), Some(t)) if t == etiqueta => return Some(cuerpo[l.i..].to_vec()),
                (Some(ERROR), Some(t)) if t == etiqueta => return None,
                // Un REQUEST que llegue al crear el flujo, antes de su respuesta: es crédito.
                (Some(REQUEST), Some(_)) => {
                    if let (Some(_), Some(n)) = (l.u32(), l.u32()) {
                        f.credito = f.credito.saturating_add(n as usize);
                    }
                }
                _ => {}
            }
        }
        let ahora = plataforma::ahora_us();
        if ahora >= hasta {
            return None;
        }
        let _ = sys::esperar_lectura(f.fd, ((hasta - ahora) / 1000).clamp(1, 50));
    }
}

impl Flujo {
    /// Como `atender`, pero sin mirar las órdenes (lo hace `preguntar`).
    fn atender_abriendo(&mut self) -> bool {
        while !self.salida.is_empty() {
            match sys::mandar(self.fd, &self.salida, None) {
                Ok(n) => {
                    self.salida.drain(..n.min(self.salida.len()));
                }
                Err(e) if e == sys::EAGAIN || e == sys::EINTR => plataforma::dormir_us(1000),
                Err(_) => return false,
            }
        }
        let mut buf = [0u8; 4096];
        loop {
            match sys::tomar(self.fd, &mut buf, false) {
                Ok((0, _, _)) => return false,
                Ok((n, _, _)) => self.entrada.extend_from_slice(&buf[..n.min(buf.len())]),
                Err(e) if e == sys::EAGAIN || e == sys::EINTR => return true,
                Err(_) => return false,
            }
        }
    }
}

/// Conecta con el servidor y crea el flujo de reproducción.
fn abrir(camino: &str) -> Option<Flujo> {
    let fd = sys::conectar_unix(camino.as_bytes()).ok()?;
    let mut f = Flujo { fd, canal: 0, credito: 0, salida: Vec::new(), entrada: Vec::new() };
    let r = abrir_en(&mut f);
    if r.is_none() {
        sys::close(fd);
    }
    r.map(|_| f)
}

fn abrir_en(f: &mut Flujo) -> Option<()> {
    let mut o = Orden::nueva(AUTH, 1);
    o.u32(VERSION).bytes(&galleta());
    preguntar(f, &o, 1)?;
    let mut o = Orden::nueva(SET_CLIENT_NAME, 2);
    o.propiedades(&[("application.name", "caja-amiga"), ("application.icon_name", "audio-x-generic")]);
    preguntar(f, &o, 2)?;
    let mut o = Orden::nueva(CREATE_PLAYBACK_STREAM, 3);
    // El formato ("a": formato, canales, frecuencia), los canales ("m": izquierdo y derecho), la salida de serie, el
    // búfer y que no empiece parado.
    o.0.extend_from_slice(&[b'a', S16LE, 2]);
    o.0.extend_from_slice(&caja_sonido::FRECUENCIA.to_be_bytes());
    o.0.extend_from_slice(&[b'm', 2, 1, 2]);
    o.u32(0xFFFF_FFFF);
    match sys::entorno(b"CAJA_AMIGA_SONIDO\0").filter(|n| !n.is_empty()) {
        Some(n) => {
            o.0.push(b't');
            o.0.extend_from_slice(n);
            o.0.push(0);
        }
        None => {
            o.nula();
        }
    }
    o.u32(0xFFFF_FFFF).si_no(false);
    o.u32(OBJETIVO).u32(PARA_EMPEZAR).u32(PEDIDO_MINIMO).u32(0);
    // El volumen ("v": dos canales al normal).
    o.0.extend_from_slice(&[b'v', 2]);
    o.0.extend_from_slice(&VOLUMEN_NORMAL.to_be_bytes());
    o.0.extend_from_slice(&VOLUMEN_NORMAL.to_be_bytes());
    // Versión 12: sin remapear, sin remezclar, sin fijar formato, frecuencia ni canales, sin mover, sin frecuencia
    // variable. Versión 13: sin silenciar, sin ajustar la latencia, y sus propiedades.
    for _ in 0..7 {
        o.si_no(false);
    }
    o.si_no(false).si_no(false);
    o.propiedades(&[("media.name", "Amiga"), ("media.role", "game")]);
    let resp = preguntar(f, &o, 3)?;
    let mut l = Lector::nuevo(&resp);
    let canal = l.u32()?;
    let _entrada = l.u32()?;
    let pedido = l.u32()?;
    f.canal = canal;
    f.credito = f.credito.saturating_add(pedido as usize);
    Some(())
}
