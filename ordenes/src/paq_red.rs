//! La red de Paq: el transporte de `paq::http` sobre el servicio de red de DashOS (`dashos::red_cliente`, S13).
//!
//! **El permiso.** La llave del canal "red". El servicio `paq` nace con ella (`inicio`); la orden `Paq` la pide a
//! `sesiones` la primera vez que la necesita (solo con un repositorio `http://`), que pregunta a la persona si no la
//! tiene concedida, como a cualquier programa del Shell.
//!
//! **Los plazos.** El nombre, 10 s (el resolvedor del servicio reintenta solo: hasta 7 s); abrir la conexión, 15 s; sin
//! que llegue ni salga nada, 30 s; una bajada entera, 15 minutos.

use alloc::format;
use alloc::string::{String, ToString};
use core::sync::atomic::{AtomicU32, Ordering};

use dashos::protocolo::red as p;
use dashos::red_cliente::{self as rc, Conexion};
use paq::http::{Error, Transporte};
use crate::{tr, trf};

/// Donde se ve la memoria de la conexión (una a la vez).
const VA_RED: usize = 0x4C_0000_0000;
const ANILLO: usize = 64 * 1024;
const PLAZO_NOMBRE_US: u64 = 10_000_000;
const PLAZO_CONECTAR_US: u64 = 15_000_000;
const PLAZO_QUIETO_US: u64 = 30_000_000;
const PLAZO_TOTAL_US: u64 = 15 * 60 * 1_000_000;
/// Lo que se espera a `sesiones` (puede preguntar a la persona: su ventana espera 30 s).
const PLAZO_PERMISO_US: u64 = 35_000_000;

/// La llave de "red": 0 si aún no se tiene (se pide a `sesiones`); `NINGUNA` si no hay y no se pide.
static RED: AtomicU32 = AtomicU32::new(0);
const NINGUNA: u32 = u32::MAX;

/// Para el servicio `paq`: su llave de "red", si `inicio` se la dio. Sin ella no pide nada a nadie.
pub fn poner_llave(llave: Option<u32>) {
    RED.store(llave.unwrap_or(NINGUNA), Ordering::Relaxed);
}

/// La llave de "red", pedida a `sesiones` la primera vez.
fn llave() -> Result<u32, Error> {
    let sin_permiso = || Error::SinRed(tr(692, "without permission to use the network (Paq asks for it when reading an http:// repository)").into());
    match RED.load(Ordering::Relaxed) {
        NINGUNA => return Err(Error::SinRed(tr(693, "the package service does not have the network").into())),
        0 => {}
        l => return Ok(l),
    }
    let sesiones = dashos::llaves::buscar("sesiones").unwrap_or(crate::SESIONES);
    let nombre = b"red";
    let mut m = [0u8; 16];
    m[0..4].copy_from_slice(&dashos::protocolo::sesiones::SERVICIO.to_le_bytes());
    m[4..8].copy_from_slice(&(nombre.len() as u32).to_le_bytes());
    m[12..12 + nombre.len()].copy_from_slice(nombre);
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 4];
    let mut ll = [0u32; 1];
    let (n, k, _) = if dashos::canal_escribir(sesiones, &m[..12 + nombre.len()], &[suyo]) == 0 {
        dashos::canal_leer_plazo(lectura, &mut r, &mut ll, PLAZO_PERMISO_US)
    } else {
        dashos::cerrar(suyo);
        (-1, 0, 0)
    };
    dashos::cerrar(lectura);
    if n != 4 || i32::from_le_bytes(r) != 0 || k != 1 {
        return Err(sin_permiso());
    }
    RED.store(ll[0], Ordering::Relaxed);
    Ok(ll[0])
}

/// Una dirección IPv4 escrita (`10.0.2.2`).
fn ipv4(s: &str) -> Option<[u8; 4]> {
    let mut ip = [0u8; 4];
    let mut partes = s.split('.');
    for b in ip.iter_mut() {
        let x = partes.next()?;
        if x.is_empty() || x.len() > 3 || !x.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *b = x.parse().ok()?;
    }
    partes.next().is_none().then_some(ip)
}

fn sin_red(e: i32) -> Option<&'static str> {
    match e {
        p::SIN_DIRECCION => Some(tr(694, "no network (no address)")),
        p::LIMITE => Some(tr(695, "too many open connections")),
        p::SIN_PERMISO => Some(tr(696, "no permission")),
        _ => None,
    }
}

/// Una conexión TCP con el servicio de red.
pub struct Tcp {
    c: Option<Conexion>,
    quien: String,
    fin: u64,
}

impl Tcp {
    pub const fn nueva() -> Tcp {
        Tcp { c: None, quien: String::new(), fin: 0 }
    }

    /// Hasta cuándo se espera ahora: lo que quede de la bajada o del plazo sin movimiento.
    fn plazo(&self, quieto: u64) -> Result<u64, Error> {
        let ahora = dashos::ahora_us();
        let hasta = quieto.min(self.fin);
        if ahora >= hasta { Err(Error::Tarde(self.quien.clone())) } else { Ok(hasta - ahora) }
    }
}

impl Transporte for Tcp {
    fn conectar(&mut self, servidor: &str, puerto: u16) -> Result<(), Error> {
        self.cerrar();
        let s = llave()?;
        let quien = format!("{servidor}:{puerto}");
        let ip = match ipv4(servidor) {
            Some(ip) => ip,
            None => match rc::resolver(s, servidor.as_bytes(), p::IPV4, ([0; 4], 0), PLAZO_NOMBRE_US) {
                Ok(d) => d.v4(),
                Err(e) => {
                    let por = match e {
                        p::SIN_NOMBRE => trf(697, "the name {} does not exist", &[&servidor]),
                        p::SIN_RESPUESTA => tr(698, "the name server does not answer").to_string(),
                        p::FALLO_SERVIDOR => tr(699, "the name server fails").to_string(),
                        e => sin_red(e).map_or_else(|| trf(700, "{} cannot be found (error {})", &[&servidor, &e]), str::to_string),
                    };
                    return Err(Error::Conectar(quien, por));
                }
            },
        };
        match Conexion::conectar(s, ip, puerto, VA_RED, ANILLO, PLAZO_CONECTAR_US) {
            Ok(c) => {
                self.c = Some(c);
                self.quien = quien;
                self.fin = dashos::ahora_us() + PLAZO_TOTAL_US;
                Ok(())
            }
            Err(e) => {
                let por = match e {
                    p::RECHAZADA => tr(701, "it does not answer or does not allow connecting").to_string(),
                    p::CORTADA => tr(702, "it cut the connection").to_string(),
                    e => sin_red(e).map_or_else(|| format!("error {e}"), str::to_string),
                };
                Err(Error::Conectar(quien, por))
            }
        }
    }

    fn enviar(&mut self, datos: &[u8]) -> Result<(), Error> {
        let mut hecho = 0;
        let mut quieto = dashos::ahora_us() + PLAZO_QUIETO_US;
        while hecho < datos.len() {
            let c = self.c.as_ref().ok_or(Error::Cortada)?;
            if !matches!(c.fase(), p::ABIERTA | p::CONECTANDO) {
                return Err(Error::Cortada);
            }
            let n = c.enviar(&datos[hecho..]);
            if n > 0 {
                hecho += n;
                quieto = dashos::ahora_us() + PLAZO_QUIETO_US;
                continue;
            }
            let espera = self.plazo(quieto)?;
            self.c.as_ref().ok_or(Error::Cortada)?.esperar(false, true, espera);
        }
        Ok(())
    }

    fn recibir(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        let quieto = dashos::ahora_us() + PLAZO_QUIETO_US;
        loop {
            let c = self.c.as_ref().ok_or(Error::Cortada)?;
            let n = c.recibir(buf);
            if n > 0 {
                return Ok(n);
            }
            let fase = c.fase();
            if !matches!(fase, p::ABIERTA | p::CONECTANDO) {
                // Lo que llegó justo antes de cerrarse.
                let n = c.recibir(buf);
                return if n > 0 {
                    Ok(n)
                } else if fase == p::FIN {
                    Ok(0)
                } else {
                    Err(Error::Cortada)
                };
            }
            let espera = self.plazo(quieto)?;
            self.c.as_ref().ok_or(Error::Cortada)?.esperar(true, false, espera);
        }
    }

    fn cerrar(&mut self) {
        if let Some(c) = self.c.take() {
            c.cerrar();
        }
    }
}

/// Baja `url` (`paq::http::bajar`) por el servicio de red.
pub fn bajar(url: &str, tope: usize) -> Result<alloc::vec::Vec<u8>, Error> {
    let mut t = Tcp::nueva();
    let r = paq::http::bajar(&mut t, url, tope);
    t.cerrar();
    r
}
