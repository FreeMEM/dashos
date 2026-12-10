//! Bajar por HTTP/1.1 (sin TLS): el índice, su firma y los paquetes de un repositorio `Url: http://...`.
//!
//! La integridad no la da el transporte: el índice va firmado (Ed25519) y cada paquete trae en él su tamaño y su
//! SHA-256. Por eso basta `http://`; `https://` se rechaza con un mensaje claro (aún no hay TLS en DashOS).
//!
//! Lo de la red de verdad (resolver el nombre, abrir la conexión, los plazos) va detrás del rasgo `Transporte`: en
//! DashOS lo pone `ordenes::paq` con el servicio de red; en las pruebas, un servidor de mentira.
//!
//! Lo que se sabe: `GET` con `Host`, `Connection: close` y sin compresión (`Accept-Encoding: identity`); respuestas con
//! `Content-Length`, por trozos (`Transfer-Encoding: chunked`) o hasta que se cierra; redirecciones (301, 302, 303, 307
//! y 308) a otra dirección `http://`, hasta `MAX_REDIRECCIONES`. Nunca se guarda más de `tope` bytes.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;
use crate::textos::{tr, trf};

/// Lo más que mide la cabecera de una respuesta, y una línea de un trozo.
pub const MAX_CABECERA: usize = 16 * 1024;
pub const MAX_REDIRECCIONES: usize = 5;
/// Lo que se lee del transporte de una vez.
const BLOQUE: usize = 16 * 1024;

/// Por qué no se pudo bajar algo, en llano.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// No hay red, o no hay permiso para usarla: por qué.
    SinRed(String),
    /// La dirección no vale.
    Url(String),
    /// Es `https://`: aún no.
    Https(String),
    /// No se pudo abrir la conexión con `servidor:puerto`: por qué.
    Conectar(String, String),
    /// `servidor:puerto` tardó demasiado.
    Tarde(String),
    /// La conexión se cortó antes de acabar la respuesta.
    Cortada,
    /// Otro estado que 200 (tras las redirecciones).
    Estado(u16),
    /// Pasa del tope de bytes.
    Grande(usize),
    /// Lo que contestó no es HTTP que se entienda.
    Mala(&'static str),
    Redirecciones,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::SinRed(por) => write!(f, "{por}"),
            Error::Url(u) => f.write_str(&trf(551, "the address {} is not valid", &[u])),
            Error::Https(_) => f.write_str(tr(552, "it is https, and Paq only downloads over http for now (signatures and checksums give the integrity)")),
            Error::Conectar(s, por) => f.write_str(&trf(553, "could not connect to {}: {}", &[s, por])),
            Error::Tarde(s) => f.write_str(&trf(554, "{} took too long to answer", &[s])),
            Error::Cortada => f.write_str(tr(555, "the answer arrived cut")),
            Error::Estado(c) => {
                let que = match c {
                    400 => tr(556, " (bad request)"),
                    401 | 403 => tr(557, " (not allowed)"),
                    404 | 410 => tr(558, " (not there)"),
                    429 => tr(559, " (too many requests)"),
                    500..=599 => tr(560, " (server error)"),
                    _ => "",
                };
                f.write_str(&trf(561, "the server answered {}{}", &[c, &que]))
            }
            Error::Grande(t) => f.write_str(&trf(562, "it goes over the limit of {} bytes", &[t])),
            Error::Mala(por) => f.write_str(&trf(563, "the server answered something that is not valid HTTP ({})", &[por])),
            Error::Redirecciones => f.write_str(tr(564, "too many redirects")),
        }
    }
}

/// Una conexión TCP con un servidor. Los plazos son suyos: `recibir` espera lo que haga falta y da `Tarde` si pasa.
pub trait Transporte {
    /// Abre la conexión con `servidor:puerto` (un nombre o una dirección IPv4).
    fn conectar(&mut self, servidor: &str, puerto: u16) -> Result<(), Error>;
    /// Manda todo `datos`.
    fn enviar(&mut self, datos: &[u8]) -> Result<(), Error>;
    /// Lo que llegue, en `buf` (espera hasta que llegue algo). `Ok(0)`: el otro lado cerró.
    fn recibir(&mut self, buf: &mut [u8]) -> Result<usize, Error>;
    /// Cierra la conexión, si hay.
    fn cerrar(&mut self);
}

/// Una dirección `http://servidor[:puerto]/ruta`, partida.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub servidor: String,
    pub puerto: u16,
    /// Desde la primera `/` (con los parámetros); `/` si no hay.
    pub ruta: String,
}

/// Si `u` empieza por `esquema://` (sin distinguir mayúsculas).
pub fn es_de(u: &str, esquema: &str) -> bool {
    let (u, e) = (u.as_bytes(), esquema.as_bytes());
    u.len() > e.len() + 3 && u[..e.len()].eq_ignore_ascii_case(e) && u[e.len()..].starts_with(b"://")
}

/// Parte una dirección `http://`. Sin usuario ni contraseña (`@`), sin IPv6 escrita, sin espacios ni bytes de control
/// (irían a la petición tal cual).
pub fn partir(u: &str) -> Result<Url, Error> {
    if es_de(u, "https") {
        return Err(Error::Https(u.to_string()));
    }
    let mala = || Error::Url(u.to_string());
    if !es_de(u, "http") {
        return Err(mala());
    }
    if u.bytes().any(|c| c <= b' ' || c == 0x7f) {
        return Err(mala());
    }
    let resto = &u[7..];
    let fin = resto.find(['/', '?', '#']).unwrap_or(resto.len());
    let (autoridad, ruta) = resto.split_at(fin);
    let (servidor, puerto) = match autoridad.rsplit_once(':') {
        Some((s, p)) => (s, p.parse::<u16>().ok().filter(|&p| p > 0).ok_or_else(mala)?),
        None => (autoridad, 80),
    };
    if servidor.is_empty() || servidor.len() > 253 || !servidor.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-') {
        return Err(mala());
    }
    let ruta = ruta.split('#').next().unwrap_or("");
    let ruta = if ruta.is_empty() { "/".to_string() } else if ruta.starts_with('?') { format!("/{ruta}") } else { ruta.to_string() };
    Ok(Url { servidor: servidor.to_ascii_lowercase(), puerto, ruta })
}

/// La petición `GET` de `url`.
pub fn peticion(url: &Url) -> String {
    let host = if url.puerto == 80 { url.servidor.clone() } else { format!("{}:{}", url.servidor, url.puerto) };
    format!(
        "GET {} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Paq/1 (DashOS)\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n",
        url.ruta
    )
}

/// Lo que llega del transporte, con lo que sobra de la última lectura.
struct Lector<'a> {
    t: &'a mut dyn Transporte,
    pend: Vec<u8>,
    ini: usize,
    acabado: bool,
}

impl Lector<'_> {
    fn hay(&self) -> usize {
        self.pend.len() - self.ini
    }

    /// Lee algo más. `false` si el otro lado cerró.
    fn llenar(&mut self) -> Result<bool, Error> {
        if self.acabado {
            return Ok(false);
        }
        if self.ini > 0 && self.ini == self.pend.len() {
            self.pend.clear();
            self.ini = 0;
        }
        let antes = self.pend.len();
        self.pend.resize(antes + BLOQUE, 0);
        let n = self.t.recibir(&mut self.pend[antes..]);
        let n = match n {
            Ok(n) => n.min(BLOQUE),
            Err(e) => {
                self.pend.truncate(antes);
                return Err(e);
            }
        };
        self.pend.truncate(antes + n);
        if n == 0 {
            self.acabado = true;
        }
        Ok(n > 0)
    }

    /// Una línea hasta `\r\n` (o `\n`), sin el final. Si el otro cierra antes, `Cortada`; si pasa de `max`, `Mala`.
    fn linea(&mut self, max: usize) -> Result<Vec<u8>, Error> {
        loop {
            if let Some(i) = self.pend[self.ini..].iter().position(|&c| c == b'\n') {
                let mut l = self.pend[self.ini..self.ini + i].to_vec();
                self.ini += i + 1;
                if l.last() == Some(&b'\r') {
                    l.pop();
                }
                return Ok(l);
            }
            if self.hay() > max {
                return Err(Error::Mala(tr(565, "a line too long")));
            }
            if !self.llenar()? {
                return Err(Error::Cortada);
            }
        }
    }

    /// Exactamente `n` bytes, a `out`.
    fn copiar(&mut self, mut n: usize, out: &mut Vec<u8>) -> Result<(), Error> {
        while n > 0 {
            if self.hay() == 0 && !self.llenar()? {
                return Err(Error::Cortada);
            }
            let k = n.min(self.hay());
            out.extend_from_slice(&self.pend[self.ini..self.ini + k]);
            self.ini += k;
            n -= k;
        }
        Ok(())
    }

    /// Todo hasta que el otro cierre, a `out`, sin pasar de `tope`.
    fn hasta_el_fin(&mut self, out: &mut Vec<u8>, tope: usize) -> Result<(), Error> {
        loop {
            if out.len() + self.hay() > tope {
                return Err(Error::Grande(tope));
            }
            out.extend_from_slice(&self.pend[self.ini..]);
            self.ini = self.pend.len();
            if !self.llenar()? {
                return Ok(());
            }
        }
    }
}

/// La cabecera de una respuesta.
struct Cabecera {
    estado: u16,
    largo: Option<usize>,
    trozos: bool,
    sitio: Option<String>,
}

fn leer_cabecera(l: &mut Lector) -> Result<Cabecera, Error> {
    let primera = l.linea(MAX_CABECERA)?;
    let primera = core::str::from_utf8(&primera).map_err(|_| Error::Mala(tr(566, "the status line is not text")))?;
    let mut p = primera.splitn(3, ' ');
    let (version, codigo) = (p.next().unwrap_or(""), p.next().unwrap_or(""));
    if !matches!(version, "HTTP/1.1" | "HTTP/1.0") || codigo.len() != 3 {
        return Err(Error::Mala(tr(567, "the status line is not HTTP/1.x")));
    }
    let estado = codigo.parse::<u16>().map_err(|_| Error::Mala(tr(568, "the status is not a number")))?;
    let mut c = Cabecera { estado, largo: None, trozos: false, sitio: None };
    let mut medida = primera.len();
    loop {
        let linea = l.linea(MAX_CABECERA)?;
        medida += linea.len() + 2;
        if medida > MAX_CABECERA {
            return Err(Error::Mala(tr(569, "the header is too long")));
        }
        if linea.is_empty() {
            break;
        }
        let linea = core::str::from_utf8(&linea).map_err(|_| Error::Mala(tr(570, "a header line is not text")))?;
        let Some((nombre, valor)) = linea.split_once(':') else { return Err(Error::Mala(tr(571, "a header line without ':'"))) };
        let valor = valor.trim();
        match nombre.trim().to_ascii_lowercase().as_str() {
            "content-length" => {
                let n = valor.parse::<usize>().map_err(|_| Error::Mala(tr(572, "Content-Length is not a number")))?;
                if c.largo.is_some_and(|x| x != n) {
                    return Err(Error::Mala(tr(573, "two different Content-Length")));
                }
                c.largo = Some(n);
            }
            "transfer-encoding" => {
                if !valor.split(',').all(|x| x.trim().eq_ignore_ascii_case("chunked")) {
                    return Err(Error::Mala(tr(574, "a Transfer-Encoding that is not chunked")));
                }
                c.trozos = true;
            }
            "content-encoding" if !valor.eq_ignore_ascii_case("identity") => return Err(Error::Mala(tr(575, "it comes compressed (Content-Encoding)"))),
            "location" => c.sitio = Some(valor.to_string()),
            _ => {}
        }
    }
    Ok(c)
}

fn leer_cuerpo(l: &mut Lector, c: &Cabecera, tope: usize) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    if c.trozos {
        loop {
            let linea = l.linea(1024)?;
            let tam = core::str::from_utf8(&linea).ok().and_then(|t| t.split(';').next()).map(str::trim).ok_or(Error::Mala(tr(576, "a chunk without a size")))?;
            let n = usize::from_str_radix(tam, 16).map_err(|_| Error::Mala(tr(577, "the size of a chunk is not hexadecimal")))?;
            if n == 0 {
                // Lo de detrás (las cabeceras finales) se lee y se tira, hasta la línea en blanco.
                while !l.linea(MAX_CABECERA)?.is_empty() {}
                return Ok(out);
            }
            if out.len().saturating_add(n) > tope {
                return Err(Error::Grande(tope));
            }
            l.copiar(n, &mut out)?;
            if !l.linea(2)?.is_empty() {
                return Err(Error::Mala(tr(578, "a chunk does not end where it says")));
            }
        }
    }
    match c.largo {
        Some(n) if n > tope => Err(Error::Grande(tope)),
        Some(n) => {
            out.reserve_exact(n);
            l.copiar(n, &mut out)?;
            Ok(out)
        }
        None => {
            l.hasta_el_fin(&mut out, tope)?;
            Ok(out)
        }
    }
}

/// Una petición: (estado, a dónde redirige, el cuerpo si es 200).
fn una(t: &mut dyn Transporte, url: &Url, tope: usize) -> Result<(u16, Option<String>, Vec<u8>), Error> {
    t.conectar(&url.servidor, url.puerto)?;
    t.enviar(peticion(url).as_bytes())?;
    let mut l = Lector { t, pend: Vec::new(), ini: 0, acabado: false };
    let c = leer_cabecera(&mut l)?;
    if c.estado == 200 {
        let cuerpo = leer_cuerpo(&mut l, &c, tope)?;
        return Ok((200, None, cuerpo));
    }
    Ok((c.estado, c.sitio, Vec::new()))
}

/// Baja `url` entera, sin pasar de `tope` bytes, siguiendo las redirecciones a otra dirección `http://`.
pub fn bajar(t: &mut dyn Transporte, url: &str, tope: usize) -> Result<Vec<u8>, Error> {
    let mut u = partir(url)?;
    for _ in 0..=MAX_REDIRECCIONES {
        let r = una(t, &u, tope);
        t.cerrar();
        let (estado, sitio, cuerpo) = r?;
        match estado {
            200 => return Ok(cuerpo),
            301 | 302 | 303 | 307 | 308 => {
                let s = sitio.ok_or(Error::Mala(tr(579, "a redirect without Location")))?;
                u = if s.starts_with('/') && !s.starts_with("//") {
                    partir(&format!("http://{}:{}{s}", u.servidor, u.puerto))?
                } else {
                    partir(&s)?
                };
            }
            e => return Err(Error::Estado(e)),
        }
    }
    Err(Error::Redirecciones)
}

#[cfg(test)]
pub mod mentira {
    //! Un servidor de mentira para las pruebas: a cada `servidor:puerto/ruta`, una respuesta entera (los bytes tal
    //! cual), que se da en trozos pequeños para que se lea a pedazos. Sin respuesta para esa dirección, no conecta.
    use super::*;
    use alloc::collections::BTreeMap;

    /// Lo que contesta a una dirección.
    #[derive(Clone, Debug)]
    pub enum Contesta {
        /// Estos bytes y cierra.
        Bytes(Vec<u8>),
        /// Estos bytes y después se queda callado (el transporte da `Tarde`).
        Calla(Vec<u8>),
    }

    #[derive(Clone, Default)]
    pub struct Mentira {
        pub web: BTreeMap<String, Contesta>,
        /// Lo pedido: `servidor:puerto/ruta`, en orden.
        pub pedidas: Vec<String>,
        /// Si está abierta y cuántas veces se abrió sin cerrar la anterior.
        abierta: Option<String>,
        pub sin_cerrar: usize,
        que: Option<(Vec<u8>, bool)>,
        pos: usize,
        trozo: usize,
    }

    impl Mentira {
        pub fn poner(&mut self, url: &str, c: Contesta) {
            let u = partir(url).unwrap();
            self.web.insert(format!("{}:{}{}", u.servidor, u.puerto, u.ruta), c);
        }
        /// Una respuesta 200 con `Content-Length`.
        pub fn ok(&mut self, url: &str, cuerpo: &[u8]) {
            let mut r = format!("HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n", cuerpo.len()).into_bytes();
            r.extend_from_slice(cuerpo);
            self.poner(url, Contesta::Bytes(r));
        }
    }

    impl Transporte for Mentira {
        fn conectar(&mut self, servidor: &str, puerto: u16) -> Result<(), Error> {
            if self.abierta.is_some() {
                self.sin_cerrar += 1;
            }
            let hp = format!("{servidor}:{puerto}");
            if !self.web.keys().any(|k| k.starts_with(&format!("{hp}/"))) {
                return Err(Error::Conectar(hp, "no contesta".into()));
            }
            self.abierta = Some(hp);
            self.que = None;
            self.pos = 0;
            self.trozo = 7;
            Ok(())
        }
        fn enviar(&mut self, datos: &[u8]) -> Result<(), Error> {
            let t = core::str::from_utf8(datos).unwrap();
            let ruta = t.strip_prefix("GET ").and_then(|r| r.split(' ').next()).unwrap();
            assert!(t.contains("\r\nConnection: close\r\n") && t.ends_with("\r\n\r\n"));
            let k = format!("{}{ruta}", self.abierta.as_ref().unwrap());
            self.pedidas.push(k.clone());
            self.que = Some(match self.web.get(&k) {
                Some(Contesta::Bytes(b)) => (b.clone(), false),
                Some(Contesta::Calla(b)) => (b.clone(), true),
                None => (b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\n\r\nNot Found".to_vec(), false),
            });
            Ok(())
        }
        fn recibir(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
            let (b, calla) = self.que.as_ref().ok_or(Error::Cortada)?;
            if self.pos >= b.len() {
                return if *calla { Err(Error::Tarde(self.abierta.clone().unwrap())) } else { Ok(0) };
            }
            // Trozos de tamaños distintos: 7, 1500, 7, 1500...
            let n = self.trozo.min(buf.len()).min(b.len() - self.pos);
            self.trozo = if self.trozo == 7 { 1500 } else { 7 };
            buf[..n].copy_from_slice(&b[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
        fn cerrar(&mut self) {
            self.abierta = None;
            self.que = None;
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::mentira::{Contesta, Mentira};
    use super::*;
    use alloc::vec;

    #[test]
    fn direcciones() {
        let u = partir("http://Hangar.FreeMEM.space/repo/main/x86_64-dashos/index.gz").unwrap();
        assert_eq!((u.servidor.as_str(), u.puerto, u.ruta.as_str()), ("hangar.freemem.space", 80, "/repo/main/x86_64-dashos/index.gz"));
        let u = partir("HTTP://10.0.2.2:8123").unwrap();
        assert_eq!((u.servidor.as_str(), u.puerto, u.ruta.as_str()), ("10.0.2.2", 8123, "/"));
        assert_eq!(partir("http://x.org?a=1#b").unwrap().ruta, "/?a=1");
        assert!(matches!(partir("https://x.org/a"), Err(Error::Https(_))));
        for mala in ["ftp://x.org/a", "http://", "http://usuario@x.org/", "http://x.org:0/", "http://x.org:99999/", "http://[::1]/", "http://x.org/a b", "http://x.org/a\r\nX: y", "SYS:Repos"] {
            assert!(matches!(partir(mala), Err(Error::Url(_))), "{mala}");
        }
        assert_eq!(
            peticion(&partir("http://x.org:8080/a/b?c").unwrap()),
            "GET /a/b?c HTTP/1.1\r\nHost: x.org:8080\r\nUser-Agent: Paq/1 (DashOS)\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n"
        );
    }

    #[test]
    fn respuestas() {
        let mut m = Mentira::default();
        let grande: Vec<u8> = (0..100_000u32).map(|i| (i * 7 % 251) as u8).collect();
        m.ok("http://x.org/bien", &grande);
        m.ok("http://x.org/vacio", b"");
        // Por trozos, con una extensión y cabeceras finales.
        let mut t = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
        for c in grande.chunks(3000) {
            t.extend_from_slice(format!("{:x};x=1\r\n", c.len()).as_bytes());
            t.extend_from_slice(c);
            t.extend_from_slice(b"\r\n");
        }
        t.extend_from_slice(b"0\r\nX-Final: 1\r\n\r\n");
        m.poner("http://x.org/trozos", Contesta::Bytes(t.clone()));
        // Sin largo: hasta que cierra (HTTP/1.0).
        let mut c = b"HTTP/1.0 200 OK\r\n\r\n".to_vec();
        c.extend_from_slice(&grande);
        m.poner("http://x.org/hasta-cerrar", Contesta::Bytes(c));
        assert_eq!(bajar(&mut m, "http://x.org/bien", 100_000).unwrap(), grande);
        assert_eq!(bajar(&mut m, "http://x.org/vacio", 10).unwrap(), b"");
        assert_eq!(bajar(&mut m, "http://x.org/trozos", 100_000).unwrap(), grande);
        assert_eq!(bajar(&mut m, "http://x.org/hasta-cerrar", 100_000).unwrap(), grande);
        // Demasiado grande: con largo (no se baja), por trozos y hasta cerrar.
        for u in ["bien", "trozos", "hasta-cerrar"] {
            assert_eq!(bajar(&mut m, &format!("http://x.org/{u}"), 99_999), Err(Error::Grande(99_999)), "{u}");
        }
        // 404, 500, no conecta.
        assert_eq!(bajar(&mut m, "http://x.org/no-esta", 10), Err(Error::Estado(404)));
        assert_eq!(Error::Estado(404).to_string(), "the server answered 404 (not there)");
        m.poner("http://x.org/roto", Contesta::Bytes(b"HTTP/1.1 500 Internal Server Error\r\n\r\n".to_vec()));
        assert_eq!(bajar(&mut m, "http://x.org/roto", 10), Err(Error::Estado(500)));
        assert!(matches!(bajar(&mut m, "http://otro.org/a", 10), Err(Error::Conectar(ref s, _)) if s == "otro.org:80"));
        // Cortada: en el cuerpo, en un trozo, en la cabecera.
        let mut corta = b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n12345".to_vec();
        m.poner("http://x.org/corta", Contesta::Bytes(corta.clone()));
        assert_eq!(bajar(&mut m, "http://x.org/corta", 100), Err(Error::Cortada));
        m.poner("http://x.org/trozo-corto", Contesta::Bytes(t[..t.len() - 40].to_vec()));
        assert_eq!(bajar(&mut m, "http://x.org/trozo-corto", 100_000), Err(Error::Cortada));
        corta.truncate(20);
        m.poner("http://x.org/cabecera-corta", Contesta::Bytes(corta));
        assert_eq!(bajar(&mut m, "http://x.org/cabecera-corta", 100), Err(Error::Cortada));
        // Se queda callado.
        m.poner("http://x.org/calla", Contesta::Calla(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n123".to_vec()));
        assert_eq!(bajar(&mut m, "http://x.org/calla", 100), Err(Error::Tarde("x.org:80".into())));
        // Lo que no es HTTP, o no se entiende.
        for (n, r) in [
            ("basura", &b"hola\r\n\r\n"[..]),
            ("http2", b"HTTP/2 200\r\n\r\n"),
            ("dos-largos", b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab"),
            ("gzip", b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 1\r\n\r\na"),
            ("otra-te", b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip, chunked\r\n\r\n0\r\n\r\n"),
            ("trozo-malo", b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n"),
            ("sin-dos-puntos", b"HTTP/1.1 200 OK\r\nfoo\r\n\r\n"),
        ] {
            m.poner(&format!("http://x.org/{n}"), Contesta::Bytes(r.to_vec()));
            assert!(matches!(bajar(&mut m, &format!("http://x.org/{n}"), 100), Err(Error::Mala(_))), "{n}");
        }
        let mut enorme = b"HTTP/1.1 200 OK\r\n".to_vec();
        enorme.extend(vec![b'a'; MAX_CABECERA + 10]);
        m.poner("http://x.org/enorme", Contesta::Bytes(enorme));
        assert!(matches!(bajar(&mut m, "http://x.org/enorme", 100), Err(Error::Mala(_))));
        // Siempre se cierra.
        assert_eq!(m.sin_cerrar, 0);
    }

    #[test]
    fn redirecciones() {
        let mut m = Mentira::default();
        m.poner("http://a.org/uno", Contesta::Bytes(b"HTTP/1.1 301 Moved\r\nLocation: http://b.org:81/dos\r\nContent-Length: 0\r\n\r\n".to_vec()));
        m.poner("http://b.org:81/dos", Contesta::Bytes(b"HTTP/1.1 302 Found\r\nLocation: /tres\r\n\r\n".to_vec()));
        m.ok("http://b.org:81/tres", b"llegue");
        assert_eq!(bajar(&mut m, "http://a.org/uno", 100).unwrap(), b"llegue");
        assert_eq!(m.pedidas, ["a.org:80/uno", "b.org:81/dos", "b.org:81/tres"]);
        m.poner("http://a.org/seguro", Contesta::Bytes(b"HTTP/1.1 301 Moved\r\nLocation: https://a.org/seguro\r\n\r\n".to_vec()));
        assert!(matches!(bajar(&mut m, "http://a.org/seguro", 100), Err(Error::Https(_))));
        m.poner("http://a.org/sin", Contesta::Bytes(b"HTTP/1.1 307 Temporary\r\n\r\n".to_vec()));
        assert!(matches!(bajar(&mut m, "http://a.org/sin", 100), Err(Error::Mala(_))));
        m.poner("http://a.org/bucle", Contesta::Bytes(b"HTTP/1.1 308 Permanent\r\nLocation: /bucle\r\n\r\n".to_vec()));
        assert_eq!(bajar(&mut m, "http://a.org/bucle", 100), Err(Error::Redirecciones));
        assert_eq!(m.sin_cerrar, 0);
    }
}

/// Con la red de verdad del PC (a mano): `PAQ_HTTP=http://... cargo test -- --ignored red_del_pc --nocapture`.
#[cfg(test)]
mod red_del_pc {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    struct Pc(Option<TcpStream>);

    impl Transporte for Pc {
        fn conectar(&mut self, servidor: &str, puerto: u16) -> Result<(), Error> {
            let s = TcpStream::connect((servidor, puerto)).map_err(|e| Error::Conectar(format!("{servidor}:{puerto}"), e.to_string()))?;
            s.set_read_timeout(Some(std::time::Duration::from_secs(30))).unwrap();
            self.0 = Some(s);
            Ok(())
        }
        fn enviar(&mut self, datos: &[u8]) -> Result<(), Error> {
            self.0.as_mut().unwrap().write_all(datos).map_err(|_| Error::Cortada)
        }
        fn recibir(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
            self.0.as_mut().unwrap().read(buf).map_err(|_| Error::Cortada)
        }
        fn cerrar(&mut self) {
            self.0 = None;
        }
    }

    #[test]
    #[ignore]
    fn red_del_pc() {
        let url = std::env::var("PAQ_HTTP").unwrap();
        let b = bajar(&mut Pc(None), &url, 64 << 20).unwrap();
        std::println!("{url}: {} bytes, sha256 {}", b.len(), crate::huella::hex(&crate::huella::sha256(&b)));
    }
}
