//! R5 (docs/RUST_STD_LOOP.md): sockets de Unix, solo para hablar con el compositor de DashOS.
//!
//! libwayland-client (y con ella winit y softbuffer) se conecta a `$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY` y manda bytes y
//! descriptores (`SCM_RIGHTS`). El compositor de DashOS habla Wayland por canales y llaves (W2, `wayland::canal`):
//! trozos de 256 bytes como mucho, con un byte de tipo delante, y hasta 8 llaves por trozo. Aquí el socket es el
//! puente: `connect` a un camino que acaba en `wayland-<algo>` crea un canal y manda su otro extremo al compositor
//! (`TROZO_CONECTAR`, por la llave "ventanas" del programa); lo que se escribe sale en trozos por "ventanas" y lo que
//! llega por el canal se lee como el flujo de bytes del socket.
//!
//! **Descriptores.** Un `memfd` que se manda viaja como una copia de su llave solo para leer (`memfd.rs`); otra cosa
//! no se puede mandar (`EINVAL`). Las llaves de un `sendmsg` van delante de sus bytes, en trozos sin bytes: el
//! compositor las guarda en cola y las toma al leer cada mensaje que las usa, así que llegar antes vale y llegar
//! después no. Lo que llega con llaves de memoria (el mapa del teclado) sale en `recvmsg` como descriptores `memfd`.
//!
//! **Esperar.** `poll` y `epoll` miran el canal sin bloquear (`listo`): un socket está listo para leer si hay bytes
//! guardados o llega algo.

use alloc::collections::VecDeque;
use alloc::vec::Vec;

const TROZO_DATOS: u8 = 1;
const TROZO_CONECTAR: u8 = 2;
const TROZO_ADIOS: u8 = 3;
const MAX_CANAL: usize = 256;
const MAX_LLAVES: usize = 8;
/// Lo más que se guarda de lo que llega sin leer: más es que el programa no lee.
const MAX_ENTRADA: usize = 4 << 20;
/// Cuánto se insiste en escribir con la cola del compositor llena (como `ventana_cliente`): 5 s.
const REINTENTOS: u32 = 5_000;

const ENOENT: isize = 2;
const EAGAIN: isize = 11;
const ECONNREFUSED: isize = 111;
const EPIPE: isize = 32;
const ENOBUFS: isize = 105;

/// ¿Es el camino del compositor? El último componente empieza por `wayland-` (`wayland-0`, el de serie).
pub(crate) fn es_del_compositor(camino: &[u8]) -> bool {
    let ultimo = camino.rsplit(|&c| c == b'/').next().unwrap_or(camino);
    ultimo.starts_with(b"wayland-")
}

/// La llave "ventanas" del programa (la que le dio quien lo lanzó), como `kit-c`.
pub(crate) fn llave_ventanas() -> Option<u32> {
    dashos::llaves::buscar("ventanas")
}

pub(crate) struct Wayland {
    /// Por donde se escribe al compositor: la llave "ventanas" (no es nuestra: no se cierra).
    compositor: u32,
    /// Nuestro extremo del canal por el que contesta el compositor.
    respuesta: u32,
    entrada: VecDeque<u8>,
    /// Llaves que llegaron y aún no salieron como descriptores.
    llaves: VecDeque<u32>,
    cerrada: bool,
}

impl Wayland {
    pub(crate) fn conectar() -> Result<Wayland, isize> {
        let compositor = llave_ventanas().ok_or(ENOENT)?;
        let (mio, suyo) = dashos::canal_crear();
        if (mio as i32) < 0 {
            return Err(ENOBUFS);
        }
        let mut intentos = 0;
        let r = loop {
            let e = dashos::canal_escribir(compositor, &[TROZO_CONECTAR], &[suyo]);
            if e == 0 || e == dashos::E_CERRADO || intentos >= REINTENTOS {
                break e;
            }
            intentos += 1;
            dashos::dormir_us(1_000);
        };
        if r != 0 {
            dashos::cerrar(mio);
            dashos::cerrar(suyo);
            return Err(ECONNREFUSED);
        }
        Ok(Wayland { compositor, respuesta: mio, entrada: VecDeque::new(), llaves: VecDeque::new(), cerrada: false })
    }

    /// Lee del canal lo que haya (como mucho `veces` trozos), esperando `plazo_us` el primero (0: sin esperar). Cierto
    /// si llegó algo.
    fn recoger(&mut self, plazo_us: u64, veces: usize) -> bool {
        let mut algo = false;
        for i in 0..veces {
            if self.cerrada || self.entrada.len() >= MAX_ENTRADA {
                break;
            }
            let mut buf = [0u8; MAX_CANAL];
            let mut ll = [0u32; MAX_LLAVES];
            let plazo = if i == 0 { plazo_us.max(1) } else { 1 };
            let (n, k, _) = dashos::canal_leer_plazo(self.respuesta, &mut buf, &mut ll, plazo);
            if n == dashos::E_PLAZO {
                break;
            }
            if n <= 0 {
                self.cerrada = true;
                break;
            }
            algo = true;
            match buf[0] {
                TROZO_DATOS => {
                    self.entrada.extend(&buf[1..n as usize]);
                    self.llaves.extend(&ll[..k]);
                }
                TROZO_ADIOS => {
                    self.cerrada = true;
                    ll[..k].iter().for_each(|&l| {
                        dashos::cerrar(l);
                    });
                }
                _ => ll[..k].iter().for_each(|&l| {
                    dashos::cerrar(l);
                }),
            }
        }
        algo
    }

    /// Lo que está listo, con los bits de `poll`.
    pub(crate) fn listo(&mut self) -> u32 {
        use crate::espera::*;
        self.recoger(0, 64);
        let mut r = if self.cerrada { POLLHUP } else { POLLOUT | POLLWRNORM };
        if !self.entrada.is_empty() || self.cerrada {
            r |= POLLIN | POLLRDNORM;
        }
        r
    }

    fn escribir_trozo(&mut self, bytes: &[u8], llaves: &[u32]) -> Result<(), isize> {
        for _ in 0..REINTENTOS {
            match dashos::canal_escribir(self.compositor, bytes, llaves) {
                0 => return Ok(()),
                dashos::E_CERRADO => break,
                _ => {
                    // La cola del compositor, llena: mientras, se recoge lo suyo (si no, él puede esperar a que
                    // leamos para seguir leyendo la nuestra).
                    if !self.recoger(1_000, 64) {
                        dashos::dormir_us(1_000);
                    }
                }
            }
        }
        self.cerrada = true;
        Err(EPIPE)
    }

    /// Manda `datos` con las llaves `llaves` (que pasan al compositor; si falla, se cierran).
    pub(crate) fn enviar(&mut self, datos: &[u8], llaves: &[u32]) -> Result<usize, isize> {
        if self.cerrada {
            llaves.iter().for_each(|&l| {
                dashos::cerrar(l);
            });
            return Err(EPIPE);
        }
        let mut hechas = 0;
        while hechas < llaves.len() {
            let n = (llaves.len() - hechas).min(MAX_LLAVES);
            if let Err(e) = self.escribir_trozo(&[TROZO_DATOS], &llaves[hechas..hechas + n]) {
                llaves[hechas..].iter().for_each(|&l| {
                    dashos::cerrar(l);
                });
                return Err(e);
            }
            hechas += n;
        }
        let mut trozo = [0u8; MAX_CANAL];
        trozo[0] = TROZO_DATOS;
        for parte in datos.chunks(MAX_CANAL - 1) {
            trozo[1..1 + parte.len()].copy_from_slice(parte);
            self.escribir_trozo(&trozo[..1 + parte.len()], &[])?;
        }
        Ok(datos.len())
    }

    /// Recibe bytes en `buf`, esperando si no hay (salvo `sin_esperar`). 0 si el compositor cerró.
    pub(crate) fn recibir(&mut self, buf: &mut [u8], sin_esperar: bool) -> Result<usize, isize> {
        if self.entrada.is_empty() {
            self.recoger(0, 64);
        }
        while self.entrada.is_empty() {
            if self.cerrada {
                return Ok(0);
            }
            if sin_esperar {
                return Err(EAGAIN);
            }
            self.recoger(10_000, 64);
        }
        let n = buf.len().min(self.entrada.len());
        for (b, x) in buf[..n].iter_mut().zip(self.entrada.drain(..n)) {
            *b = x;
        }
        Ok(n)
    }

    /// Las llaves que llegaron, como mucho `max`, para darlas como descriptores.
    pub(crate) fn tomar_llaves(&mut self, max: usize) -> Vec<u32> {
        let n = max.min(self.llaves.len());
        self.llaves.drain(..n).collect()
    }
}

impl Drop for Wayland {
    fn drop(&mut self) {
        if !self.cerrada {
            let _ = dashos::canal_escribir(self.compositor, &[TROZO_ADIOS], &[]);
        }
        dashos::cerrar(self.respuesta);
        self.llaves.iter().for_each(|&l| {
            dashos::cerrar(l);
        });
    }
}
