//! La red de la bsdsocket.library nativa (`caja/bsdsocket`) en la caja como programa de Linux: zócalos IPv4 de Linux,
//! sin esperar nunca (docs/CAJA_LINUX_LOOP.md). La de DashOS es `../red.rs`, por su servicio de red.
//!
//! - TCP: un zócalo que no espera por conexión; `fase` mira con `poll` (y `SO_ERROR`) cómo va.
//! - Escuchar: un zócalo que escucha por puerto, compartido por los oídos de ese puerto (la biblioteca pide varios
//!   y gasta uno por entrada); se cierra cuando se suelta el último.
//! - UDP: un zócalo por cada uno, atado al puerto pedido (o a uno libre) y con difusión permitida.
//! - Nombres: `/etc/hosts` y, si no está, una pregunta de tipo A al primer `nameserver` IPv4 de `/etc/resolv.conf`,
//!   por UDP, repetida cada segundo hasta tres veces.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use caja_bsdsocket::{ErrorRed, Extremos, Fase, Id, Red};

use crate::plataforma;
use crate::sys::{self, Camino};

/// Lo más que se lee de `/etc/hosts` o de `/etc/resolv.conf`.
const MAX_FICHERO: usize = 64 * 1024;
/// Lo que se espera a cada pregunta de nombres antes de repetirla, y cuántas veces se pregunta.
const REPETIR_US: u64 = 1_000_000;
const PREGUNTAS: u32 = 3;

enum Cosa {
    Tcp { fd: i32, conectando: bool, roto: Option<ErrorRed> },
    Udp { fd: i32 },
    Oido { puerto: u16 },
    Consulta(Consulta),
}

enum Consulta {
    /// Ya se sabe (de `/etc/hosts`, o sin servidor de nombres).
    Hecha(Result<Vec<[u8; 4]>, ErrorRed>),
    /// Preguntando al servidor por el zócalo `fd`.
    Dns { fd: i32, id: u16, pregunta: Vec<u8>, enviada: u64, veces: u32 },
}

/// Un zócalo que escucha en un puerto y cuántos oídos lo comparten.
struct Escucha {
    fd: i32,
    oidos: u32,
}

pub(crate) struct RedCaja {
    cosas: BTreeMap<Id, Cosa>,
    escuchas: BTreeMap<u16, Escucha>,
    siguiente: Id,
    local: Option<[u8; 4]>,
}

impl RedCaja {
    pub fn nueva() -> RedCaja {
        RedCaja { cosas: BTreeMap::new(), escuchas: BTreeMap::new(), siguiente: 1, local: None }
    }

    pub fn hay_servicio(&self) -> bool {
        true
    }

    fn nueva_cosa(&mut self, c: Cosa) -> Id {
        let id = self.siguiente;
        self.siguiente = self.siguiente.wrapping_add(1).max(1);
        self.cosas.insert(id, c);
        id
    }

    /// Suelta un oído del puerto: con el último, se cierra el zócalo que escucha.
    fn soltar_oido(&mut self, puerto: u16) {
        if let Some(e) = self.escuchas.get_mut(&puerto) {
            e.oidos = e.oidos.saturating_sub(1);
            if e.oidos == 0 {
                sys::close(e.fd);
                self.escuchas.remove(&puerto);
            }
        }
    }
}

/// El error de la red que toca a un `errno` de Linux.
fn error_de(e: isize, conectando: bool) -> ErrorRed {
    match e {
        sys::ECONNREFUSED | sys::EHOSTUNREACH => ErrorRed::Rechazada,
        sys::ETIMEDOUT => ErrorRed::Plazo,
        sys::ENETUNREACH => ErrorRed::SinDireccion,
        sys::ECONNRESET | sys::EPIPE if conectando => ErrorRed::Rechazada,
        sys::ECONNRESET | sys::EPIPE => ErrorRed::Cortada,
        sys::EADDRINUSE => ErrorRed::Ocupado,
        sys::EACCES | sys::EPERM => ErrorRed::SinPermiso,
        sys::ENOMEM | sys::ENOSPC => ErrorRed::Limite,
        e => ErrorRed::Otro(-(e as i32)),
    }
}

/// `true` si el error de un envío o una recepción es que no hay nada (o no cabe) ahora.
fn es_esperar(e: isize) -> bool {
    e == sys::EAGAIN || e == sys::EINTR
}

impl Red for RedCaja {
    fn conectar(&mut self, ip: [u8; 4], puerto: u16) -> Result<Id, ErrorRed> {
        let fd = sys::zocalo_inet(false).map_err(|e| error_de(e, true))?;
        match sys::conectar_inet(fd, ip, puerto) {
            Ok(_) | Err(sys::EINPROGRESS) | Err(sys::EINTR) => {}
            Err(e) => {
                sys::close(fd);
                return Err(error_de(e, true));
            }
        }
        Ok(self.nueva_cosa(Cosa::Tcp { fd, conectando: true, roto: None }))
    }

    fn fase(&mut self, id: Id) -> Fase {
        match self.cosas.get_mut(&id) {
            Some(Cosa::Tcp { fd, conectando, roto }) => {
                if let Some(e) = roto {
                    return Fase::Error(*e);
                }
                let ev = sys::sondear(*fd, sys::POLLIN_ | sys::POLLOUT | sys::POLLRDHUP);
                if ev & (sys::POLLERR | sys::POLLHUP) != 0 || (*conectando && ev & sys::POLLOUT != 0) {
                    match sys::leer_opcion(*fd, sys::SO_ERROR) {
                        Ok(0) | Err(_) => {}
                        Ok(e) => {
                            let e = error_de(e as isize, *conectando);
                            *roto = Some(e);
                            return Fase::Error(e);
                        }
                    }
                }
                if *conectando {
                    if ev & (sys::POLLOUT | sys::POLLHUP) == 0 {
                        return Fase::Conectando;
                    }
                    *conectando = false;
                }
                if ev & (sys::POLLRDHUP | sys::POLLHUP) != 0 { Fase::Fin } else { Fase::Abierta }
            }
            Some(Cosa::Udp { .. }) => Fase::Abierta,
            _ => Fase::Error(ErrorRed::NoExiste),
        }
    }

    fn enviar(&mut self, id: Id, datos: &[u8]) -> usize {
        let Some(Cosa::Tcp { fd, roto, .. }) = self.cosas.get_mut(&id) else { return 0 };
        if datos.is_empty() || roto.is_some() {
            return 0;
        }
        match sys::mandar(*fd, datos, None) {
            Ok(n) => n,
            Err(e) if es_esperar(e) => 0,
            Err(e) => {
                *roto = Some(error_de(e, false));
                0
            }
        }
    }

    fn recibir(&mut self, id: Id, buf: &mut [u8]) -> usize {
        let Some(Cosa::Tcp { fd, roto, .. }) = self.cosas.get_mut(&id) else { return 0 };
        if buf.is_empty() || roto.is_some() {
            return 0;
        }
        match sys::tomar(*fd, buf, false) {
            Ok((n, _, _)) => n,
            Err(e) if es_esperar(e) => 0,
            Err(e) => {
                *roto = Some(error_de(e, false));
                0
            }
        }
    }

    fn pendiente(&mut self, id: Id) -> (usize, usize) {
        match self.cosas.get(&id) {
            Some(Cosa::Tcp { fd, conectando: false, roto: None }) => {
                let ev = sys::sondear(*fd, sys::POLLIN_ | sys::POLLOUT);
                let rec = if ev & sys::POLLIN_ != 0 { sys::por_leer(*fd).unwrap_or(0) } else { 0 };
                let sitio = if ev & sys::POLLOUT != 0 { 64 * 1024 } else { 0 };
                (rec, sitio)
            }
            Some(Cosa::Udp { fd }) => {
                // La biblioteca cuenta los datagramas como en el anillo de DashOS: cada uno con 24 bytes de cabecera.
                let ev = sys::sondear(*fd, sys::POLLIN_ | sys::POLLOUT);
                let rec = if ev & sys::POLLIN_ != 0 { sys::por_leer(*fd).unwrap_or(0) + 24 } else { 0 };
                let sitio = if ev & sys::POLLOUT != 0 { 64 * 1024 } else { 0 };
                (rec, sitio)
            }
            _ => (0, 0),
        }
    }

    fn extremos(&mut self, id: Id) -> Option<Extremos> {
        match self.cosas.get(&id)? {
            Cosa::Tcp { fd, .. } => {
                let (_, local_puerto) = sys::extremo(*fd, false).ok()?;
                let (remoto, remoto_puerto) = sys::extremo(*fd, true).unwrap_or(([0; 4], 0));
                Some(Extremos { local_puerto, remoto, remoto_puerto })
            }
            Cosa::Udp { fd } => {
                let (_, local_puerto) = sys::extremo(*fd, false).ok()?;
                Some(Extremos { local_puerto, ..Default::default() })
            }
            Cosa::Oido { puerto } => Some(Extremos { local_puerto: *puerto, ..Default::default() }),
            Cosa::Consulta(_) => None,
        }
    }

    fn escuchar(&mut self, puerto: u16) -> Result<Id, ErrorRed> {
        if puerto == 0 {
            return Err(ErrorRed::NoSoportada);
        }
        if let Some(e) = self.escuchas.get_mut(&puerto) {
            e.oidos += 1;
        } else {
            let fd = sys::zocalo_inet(false).map_err(|e| error_de(e, false))?;
            let _ = sys::opcion(fd, sys::SO_REUSEADDR, 1);
            if let Err(e) = sys::atar_inet(fd, [0; 4], puerto).and_then(|_| sys::listen(fd, 16)) {
                sys::close(fd);
                return Err(error_de(e, false));
            }
            self.escuchas.insert(puerto, Escucha { fd, oidos: 1 });
        }
        Ok(self.nueva_cosa(Cosa::Oido { puerto }))
    }

    fn aceptar(&mut self, oido: Id) -> Result<Option<Id>, ErrorRed> {
        let Some(&Cosa::Oido { puerto }) = self.cosas.get(&oido) else { return Err(ErrorRed::NoExiste) };
        let Some(e) = self.escuchas.get(&puerto) else { return Err(ErrorRed::NoExiste) };
        match sys::accept(e.fd) {
            Ok(fd) => {
                // Ese oído se gasta (la biblioteca pide otro); el zócalo que escucha sigue para los demás y para el
                // que venga, aunque este fuese el último oído.
                self.cosas.remove(&oido);
                if let Some(e) = self.escuchas.get_mut(&puerto) {
                    e.oidos = e.oidos.saturating_sub(1);
                }
                Ok(Some(self.nueva_cosa(Cosa::Tcp { fd, conectando: false, roto: None })))
            }
            Err(e) if es_esperar(e) => Ok(None),
            // Una entrada que se cortó antes de aceptarla: como si no hubiera llegado.
            Err(sys::ECONNRESET) | Err(sys::ECONNABORTED) => Ok(None),
            Err(e) => Err(error_de(e, false)),
        }
    }

    fn udp_abrir(&mut self, puerto: u16) -> Result<Id, ErrorRed> {
        let fd = sys::zocalo_inet(true).map_err(|e| error_de(e, false))?;
        let _ = sys::opcion(fd, sys::SO_BROADCAST, 1);
        if let Err(e) = sys::atar_inet(fd, [0; 4], puerto) {
            sys::close(fd);
            return Err(error_de(e, false));
        }
        Ok(self.nueva_cosa(Cosa::Udp { fd }))
    }

    fn udp_enviar(&mut self, id: Id, datos: &[u8], ip: [u8; 4], puerto: u16) -> bool {
        let Some(Cosa::Udp { fd }) = self.cosas.get(&id) else { return true };
        // Lo que no sea "no cabe ahora" se pierde, como un datagrama que se pierde por la red.
        !matches!(sys::mandar(*fd, datos, Some((ip, puerto))), Err(e) if es_esperar(e))
    }

    fn udp_recibir(&mut self, id: Id, buf: &mut [u8]) -> Option<(usize, [u8; 4], u16)> {
        let Some(Cosa::Udp { fd }) = self.cosas.get(&id) else { return None };
        // Un error que deja el ICMP de un envío anterior (puerto cerrado) se salta: se mira lo siguiente.
        for _ in 0..4 {
            match sys::tomar(*fd, buf, true) {
                Ok(r) => return Some(r),
                Err(e) if es_esperar(e) => return None,
                Err(_) => {}
            }
        }
        None
    }

    fn resolver(&mut self, nombre: &[u8]) -> Result<Id, ErrorRed> {
        let nombre = nombre.strip_suffix(b".").unwrap_or(nombre);
        if let Some(ips) = en_hosts(nombre) {
            return Ok(self.nueva_cosa(Cosa::Consulta(Consulta::Hecha(Ok(ips)))));
        }
        let Some(servidor) = servidor_de_nombres() else {
            return Ok(self.nueva_cosa(Cosa::Consulta(Consulta::Hecha(Err(ErrorRed::SinRespuesta)))));
        };
        let id = (plataforma::ahora_us() ^ (plataforma::ahora_us() >> 16)) as u16;
        let Some(pregunta) = pregunta_dns(id, nombre) else {
            return Ok(self.nueva_cosa(Cosa::Consulta(Consulta::Hecha(Err(ErrorRed::SinNombre)))));
        };
        let fd = sys::zocalo_inet(true).map_err(|e| error_de(e, false))?;
        if let Err(e) = sys::conectar_inet(fd, servidor, 53) {
            sys::close(fd);
            return Ok(self.nueva_cosa(Cosa::Consulta(Consulta::Hecha(Err(error_de(e, false))))));
        }
        let _ = sys::mandar(fd, &pregunta, None);
        let c = Consulta::Dns { fd, id, pregunta, enviada: plataforma::ahora_us(), veces: 1 };
        Ok(self.nueva_cosa(Cosa::Consulta(c)))
    }

    fn resuelto(&mut self, consulta: Id) -> Option<Result<Vec<[u8; 4]>, ErrorRed>> {
        let r = match self.cosas.get_mut(&consulta) {
            Some(Cosa::Consulta(Consulta::Hecha(r))) => r.clone(),
            Some(Cosa::Consulta(Consulta::Dns { fd, id, pregunta, enviada, veces })) => {
                let mut buf = [0u8; 1500];
                let mut hallado = None;
                while let Ok((n, _, _)) = sys::tomar(*fd, &mut buf, true) {
                    if let Some(r) = respuesta_dns(*id, &buf[..n.min(buf.len())]) {
                        hallado = Some(r);
                        break;
                    }
                }
                match hallado {
                    Some(r) => r,
                    None => {
                        let ahora = plataforma::ahora_us();
                        if ahora.saturating_sub(*enviada) < REPETIR_US {
                            return None;
                        }
                        if *veces >= PREGUNTAS {
                            Err(ErrorRed::SinRespuesta)
                        } else {
                            let _ = sys::mandar(*fd, pregunta, None);
                            *enviada = ahora;
                            *veces += 1;
                            return None;
                        }
                    }
                }
            }
            _ => Err(ErrorRed::NoExiste),
        };
        self.cerrar(consulta);
        Some(r)
    }

    fn cerrar(&mut self, id: Id) {
        match self.cosas.remove(&id) {
            Some(Cosa::Tcp { fd, .. }) | Some(Cosa::Udp { fd }) => sys::close(fd),
            Some(Cosa::Consulta(Consulta::Dns { fd, .. })) => sys::close(fd),
            Some(Cosa::Oido { puerto }) => self.soltar_oido(puerto),
            _ => {}
        }
    }

    /// La dirección por la que saldría hacia fuera (un UDP "conectado" no manda nada); sin ruta, 127.0.0.1.
    fn direccion_local(&mut self) -> [u8; 4] {
        if let Some(ip) = self.local {
            return ip;
        }
        let destino = servidor_de_nombres().filter(|ip| ip[0] != 127).unwrap_or([192, 0, 2, 1]);
        let mut ip = [127, 0, 0, 1];
        if let Ok(fd) = sys::zocalo_inet(true) {
            if sys::conectar_inet(fd, destino, 53).is_ok()
                && let Ok((l, _)) = sys::extremo(fd, false)
                && l != [0; 4]
            {
                ip = l;
            }
            sys::close(fd);
        }
        self.local = Some(ip);
        ip
    }

    fn nombre_maquina(&mut self) -> Vec<u8> {
        let mut b = [0u8; 65];
        let n = sys::nombre_nodo(&mut b);
        if n == 0 { Vec::from(&b"amiga"[..]) } else { b[..n].to_vec() }
    }
}

/// Lee un fichero de Linux entero (hasta `MAX_FICHERO`).
fn leer_fichero(camino: &str) -> Option<Vec<u8>> {
    let fd = sys::openat(sys::AT_FDCWD, &Camino::de(camino)?, sys::O_RDONLY, 0).ok()?;
    let mut v = Vec::new();
    let mut buf = [0u8; 4096];
    while v.len() < MAX_FICHERO {
        match sys::pread(fd, &mut buf, v.len() as u64) {
            Ok(0) | Err(_) => break,
            Ok(n) => v.extend_from_slice(&buf[..n]),
        }
    }
    sys::close(fd);
    Some(v)
}

/// `a.b.c.d` (solo eso).
fn ipv4(s: &[u8]) -> Option<[u8; 4]> {
    let mut ip = [0u8; 4];
    let mut partes = s.split(|&b| b == b'.');
    for o in &mut ip {
        let p = partes.next()?;
        if p.is_empty() || p.len() > 3 || !p.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let v = p.iter().fold(0u32, |a, &d| a * 10 + (d - b'0') as u32);
        *o = u8::try_from(v).ok()?;
    }
    if partes.next().is_some() { None } else { Some(ip) }
}

/// Las líneas de un fichero de configuración, sin comentarios, partidas en palabras.
fn palabras(texto: &[u8]) -> impl Iterator<Item = Vec<&[u8]>> {
    texto.split(|&b| b == b'\n').map(|l| {
        let l = l.split(|&b| b == b'#').next().unwrap_or(&[]);
        l.split(|b| b.is_ascii_whitespace()).filter(|p| !p.is_empty()).collect()
    })
}

/// Las direcciones IPv4 de `nombre` en `/etc/hosts`.
fn en_hosts(nombre: &[u8]) -> Option<Vec<[u8; 4]>> {
    let texto = leer_fichero("/etc/hosts")?;
    let mut ips = Vec::new();
    for l in palabras(&texto) {
        if let Some((ip, nombres)) = l.split_first()
            && let Some(ip) = ipv4(ip)
            && nombres.iter().any(|n| n.eq_ignore_ascii_case(nombre))
            && !ips.contains(&ip)
        {
            ips.push(ip);
        }
    }
    if ips.is_empty() { None } else { Some(ips) }
}

/// El primer `nameserver` IPv4 de `/etc/resolv.conf`.
fn servidor_de_nombres() -> Option<[u8; 4]> {
    let texto = leer_fichero("/etc/resolv.conf")?;
    palabras(&texto).find_map(|l| match l.as_slice() {
        [n, ip, ..] if *n == b"nameserver" => ipv4(ip),
        _ => None,
    })
}

/// Una pregunta de DNS (RFC 1035) de tipo A, clase IN, con recursión, por `nombre`. `None` si el nombre no vale.
fn pregunta_dns(id: u16, nombre: &[u8]) -> Option<Vec<u8>> {
    let mut p = Vec::with_capacity(nombre.len() + 18);
    p.extend_from_slice(&id.to_be_bytes());
    p.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]);
    for etiqueta in nombre.split(|&b| b == b'.') {
        if etiqueta.is_empty() || etiqueta.len() > 63 {
            return None;
        }
        p.push(etiqueta.len() as u8);
        p.extend_from_slice(etiqueta);
    }
    p.extend_from_slice(&[0, 0, 1, 0, 1]);
    Some(p)
}

/// Salta un nombre de una respuesta de DNS (etiquetas o un puntero); dónde sigue.
fn saltar_nombre(r: &[u8], mut i: usize) -> Option<usize> {
    loop {
        let l = *r.get(i)?;
        match l {
            0 => return Some(i + 1),
            l if l & 0xC0 == 0xC0 => return Some(i + 2),
            l if l & 0xC0 == 0 => i += 1 + l as usize,
            _ => return None,
        }
    }
}

/// Lo que dice la respuesta a la pregunta `id`: sus direcciones A, o el error. `None` si no es la respuesta.
fn respuesta_dns(id: u16, r: &[u8]) -> Option<Result<Vec<[u8; 4]>, ErrorRed>> {
    if r.len() < 12 || u16::from_be_bytes([r[0], r[1]]) != id || r[2] & 0x80 == 0 {
        return None;
    }
    match r[3] & 0x0F {
        0 => {}
        3 => return Some(Err(ErrorRed::SinNombre)),
        _ => return Some(Err(ErrorRed::FalloServidor)),
    }
    let preguntas = u16::from_be_bytes([r[4], r[5]]);
    let respuestas = u16::from_be_bytes([r[6], r[7]]);
    let mut i = 12;
    for _ in 0..preguntas {
        i = saltar_nombre(r, i)? + 4;
    }
    let mut ips = Vec::new();
    for _ in 0..respuestas {
        i = saltar_nombre(r, i)?;
        let cab = r.get(i..i + 10)?;
        let tipo = u16::from_be_bytes([cab[0], cab[1]]);
        let clase = u16::from_be_bytes([cab[2], cab[3]]);
        let largo = u16::from_be_bytes([cab[8], cab[9]]) as usize;
        let datos = r.get(i + 10..i + 10 + largo)?;
        if tipo == 1 && clase == 1 && largo == 4 {
            ips.push([datos[0], datos[1], datos[2], datos[3]]);
        }
        i += 10 + largo;
    }
    if !ips.is_empty() {
        Some(Ok(ips))
    } else if r[2] & 0x02 != 0 {
        // Truncada y sin direcciones: no se pregunta por TCP.
        Some(Err(ErrorRed::FalloServidor))
    } else {
        Some(Err(ErrorRed::SinNombre))
    }
}
