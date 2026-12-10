//! G3: las pruebas del pintor (`pintor`, `pintor_remoto`).
//!
//! - Sin servidor: el pintor remoto con un transporte de prueba (lo que manda, la caída y la vuelta, las subidas).
//! - Con el servidor de composición (`caja-linux/invitado/componer_gl.c`, `tools/gpu_componer.py protocolo`):
//!   - `DASHOS_PINTOR_REMOTO=unix:RUTA` (o `tcp:IP:PUERTO`) en todas las pruebas de la biblioteca: cada cuadro que
//!     compone cualquier prueba se pinta además en el servidor y se compara, píxel a píxel (`Comparador`).
//!   - `DASHOS_SERVIDOR_GL=BINARIO`: las pruebas `#[ignore]` de aquí arrancan el servidor ellas mismas (memoria
//!     compartida por memfd, la caída y la vuelta, la medida).

extern crate std;

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::time::Duration;

use crate::escena::{Cliente, Escena, Rect};
use crate::pintor::{Capa, Cuadro, Fuente, Pintado, Pintor, PintorCpu};
use crate::pintor_remoto::*;
use crate::shm::{Bufer, Memorias, ARGB8888, XRGB8888};

// ---------------------------------------------------------------------------------------------------------------
// La memoria compartida de las pruebas: un memfd por llave, sellado para que no encoja (el servidor lo exige).

pub(crate) struct Trozo {
    llave: u32,
    base: *mut u8,
    tam: usize,
    fd: i32,
    id: u32,
    mandado: bool,
}

#[derive(Default)]
pub(crate) struct Registro {
    trozos: Vec<Trozo>,
    siguiente: u32,
    olvidar: Vec<u32>,
}

/// Las memorias de los clientes, en memfd: el servidor las proyecta y lee de ellas sin copias por el canal.
#[derive(Clone, Default)]
pub(crate) struct Memfds(pub Rc<RefCell<Registro>>);

impl Memfds {
    /// Lo que hay en la memoria de `llave` (el "cliente" pinta ahí).
    pub(crate) fn bytes(&self, llave: u32) -> &mut [u8] {
        let r = self.0.borrow();
        let t = r.trozos.iter().find(|t| t.llave == llave).expect("sin memoria");
        unsafe { core::slice::from_raw_parts_mut(t.base, t.tam) }
    }
}

impl Memorias for Memfds {
    fn proyectar(&mut self, llave: u32, tamano: usize) -> Option<*const u8> {
        let mut r = self.0.borrow_mut();
        if let Some(t) = r.trozos.iter().find(|t| t.llave == llave) {
            return (tamano <= t.tam).then_some(t.base as *const u8);
        }
        let tam = tamano.max(1 << 16).next_multiple_of(4096);
        unsafe {
            let fd = libc::memfd_create(c"pool".as_ptr(), libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING);
            assert!(fd >= 0);
            assert_eq!(libc::ftruncate(fd, tam as i64), 0);
            assert_eq!(libc::fcntl(fd, libc::F_ADD_SEALS, libc::F_SEAL_SHRINK), 0);
            let base = libc::mmap(core::ptr::null_mut(), tam, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd, 0);
            assert_ne!(base, libc::MAP_FAILED);
            r.siguiente += 1;
            let id = r.siguiente;
            r.trozos.push(Trozo { llave, base: base as *mut u8, tam, fd, id, mandado: false });
            Some(base as *const u8)
        }
    }
    fn soltar(&mut self, llave: u32, _base: *const u8, _tamano: usize) {
        let mut r = self.0.borrow_mut();
        if let Some(i) = r.trozos.iter().position(|t| t.llave == llave) {
            let t = r.trozos.remove(i);
            if t.mandado {
                r.olvidar.push(t.id);
            }
            unsafe {
                libc::munmap(t.base as *mut _, t.tam);
                libc::close(t.fd);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// El transporte de las pruebas: un socket de Unix (con memfd) o de TCP (todo en línea).

enum Socket {
    Unix(std::os::unix::net::UnixStream),
    Tcp(std::net::TcpStream),
}

impl Socket {
    fn leer(&mut self, b: &mut [u8]) -> std::io::Result<()> {
        match self {
            Socket::Unix(s) => s.read_exact(b),
            Socket::Tcp(s) => s.read_exact(b),
        }
    }
    fn escribir(&mut self, b: &[u8]) -> std::io::Result<()> {
        match self {
            Socket::Unix(s) => s.write_all(b),
            Socket::Tcp(s) => s.write_all(b),
        }
    }
    fn plazo(&self, d: Option<Duration>) {
        let _ = match self {
            Socket::Unix(s) => s.set_read_timeout(d),
            Socket::Tcp(s) => s.set_read_timeout(d),
        };
    }
    fn mirar(&self, b: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Socket::Unix(s) => {
                s.set_nonblocking(true)?;
                let n = unsafe { libc::recv(s.as_raw_fd(), b.as_mut_ptr() as *mut _, b.len(), libc::MSG_PEEK) };
                let e = std::io::Error::last_os_error();
                s.set_nonblocking(false)?;
                if n < 0 { Err(e) } else { Ok(n as usize) }
            }
            Socket::Tcp(s) => {
                s.set_nonblocking(true)?;
                let n = s.peek(b);
                s.set_nonblocking(false)?;
                n
            }
        }
    }
}

pub(crate) struct TransporteSocket {
    pub(crate) dir: String,
    s: Option<Socket>,
    pub(crate) memorias: Option<Memfds>,
}

impl TransporteSocket {
    pub(crate) fn new(dir: &str) -> Self {
        TransporteSocket { dir: dir.into(), s: None, memorias: None }
    }

    /// Manda un mensaje con un descriptor (SCM_RIGHTS).
    fn enviar_fd(&mut self, m: &[u8], fd: i32) -> bool {
        let Some(Socket::Unix(s)) = &self.s else { return false };
        unsafe {
            let mut iov = libc::iovec { iov_base: m.as_ptr() as *mut _, iov_len: m.len() };
            let espacio = libc::CMSG_SPACE(4) as usize;
            let mut control = vec![0u8; espacio];
            let mut h: libc::msghdr = core::mem::zeroed();
            h.msg_iov = &mut iov;
            h.msg_iovlen = 1;
            h.msg_control = control.as_mut_ptr() as *mut _;
            h.msg_controllen = espacio as _;
            let c = libc::CMSG_FIRSTHDR(&h);
            (*c).cmsg_level = libc::SOL_SOCKET;
            (*c).cmsg_type = libc::SCM_RIGHTS;
            (*c).cmsg_len = libc::CMSG_LEN(4) as _;
            core::ptr::write_unaligned(libc::CMSG_DATA(c) as *mut i32, fd);
            libc::sendmsg(s.as_raw_fd(), &h, libc::MSG_NOSIGNAL) == m.len() as isize
        }
    }
}

impl Transporte for TransporteSocket {
    fn conectar(&mut self) -> bool {
        self.s = None;
        if let Some(m) = &self.memorias {
            for t in m.0.borrow_mut().trozos.iter_mut() {
                t.mandado = false;
            }
            m.0.borrow_mut().olvidar.clear();
        }
        self.s = if let Some(r) = self.dir.strip_prefix("unix:") {
            std::os::unix::net::UnixStream::connect(r).ok().map(Socket::Unix)
        } else if let Some(r) = self.dir.strip_prefix("tcp:") {
            std::net::TcpStream::connect(r).ok().map(|s| {
                let _ = s.set_nodelay(true);
                Socket::Tcp(s)
            })
        } else {
            None
        };
        self.s.is_some()
    }

    fn enviar(&mut self, bytes: &[u8]) -> bool {
        // Primero, las memorias que ya no están.
        let olvidar: Vec<u32> = self.memorias.as_ref().map(|m| core::mem::take(&mut m.0.borrow_mut().olvidar)).unwrap_or_default();
        let Some(s) = &mut self.s else { return false };
        for id in olvidar {
            if s.escribir(&mensaje(OLVIDAR_MEMORIA, &[id])).is_err() {
                return false;
            }
        }
        s.escribir(bytes).is_ok()
    }

    fn recibir(&mut self, plazo_ms: u32, m: &mut Vec<u8>) -> Recibido {
        let Some(s) = &mut self.s else { return Recibido::Roto };
        let mut cab = [0u8; 8];
        if plazo_ms == 0 {
            match s.mirar(&mut cab) {
                Ok(0) => return Recibido::Roto,
                Ok(n) if n < 8 => return Recibido::Nada,
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Recibido::Nada,
                Err(_) => return Recibido::Roto,
            }
            s.plazo(Some(Duration::from_secs(10)));
        } else {
            s.plazo(Some(Duration::from_millis(plazo_ms as u64)));
        }
        match s.leer(&mut cab) {
            Ok(()) => {}
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Recibido::Nada,
            Err(_) => return Recibido::Roto,
        }
        let largo = u32::from_le_bytes([cab[4], cab[5], cab[6], cab[7]]) as usize;
        if !(8..=MAX_MENSAJE).contains(&largo) {
            return Recibido::Roto;
        }
        m.clear();
        m.extend_from_slice(&cab);
        m.resize(largo, 0);
        s.plazo(Some(Duration::from_secs(10)));
        if s.leer(&mut m[8..]).is_err() {
            return Recibido::Roto;
        }
        Recibido::Mensaje
    }

    fn memoria_de(&mut self, px: &[u8]) -> Option<(u32, u64)> {
        let m = self.memorias.clone()?;
        let p = px.as_ptr() as usize;
        let (id, desp, fd, tam, mandar) = {
            let mut r = m.0.borrow_mut();
            let t = r.trozos.iter_mut().find(|t| p >= t.base as usize && p + px.len() <= t.base as usize + t.tam)?;
            let mandar = !t.mandado;
            t.mandado = true;
            (t.id, (p - t.base as usize) as u64, t.fd, t.tam as u64, mandar)
        };
        if mandar && !self.enviar_fd(&mensaje(MEMORIA, &[id, tam as u32, (tam >> 32) as u32]), fd) {
            return None;
        }
        Some((id, desp))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// La comparación: el mismo cuadro por los dos pintores.

/// El servidor con el que se compara cada cuadro de las pruebas de la biblioteca (`DASHOS_PINTOR_REMOTO`).
pub(crate) struct Comparador {
    pub(crate) remoto: PintorRemoto<TransporteSocket>,
    pub(crate) cuadros: u64,
    pub(crate) pixeles: u64,
}

impl Comparador {
    pub(crate) fn de_entorno() -> Option<Self> {
        let dir = std::env::var("DASHOS_PINTOR_REMOTO").ok()?;
        Some(Comparador::new(TransporteSocket::new(&dir)))
    }

    pub(crate) fn new(t: TransporteSocket) -> Self {
        let mut remoto = PintorRemoto::new(t);
        remoto.plazo_ms = 20_000;
        Comparador { remoto, cuadros: 0, pixeles: 0 }
    }

    pub(crate) fn doble<'a>(&'a mut self, pantalla: &'a mut [u32], linea: usize) -> Doble<'a> {
        Doble { cpu: PintorCpu { pantalla, linea }, c: self }
    }
}

/// Pinta con los dos y compara lo pintado (los daños del cuadro).
pub(crate) struct Doble<'a> {
    cpu: PintorCpu<'a>,
    c: &'a mut Comparador,
}

impl Pintor for Doble<'_> {
    fn pintar(&mut self, cuadro: &Cuadro) -> Pintado {
        let p = self.cpu.pintar(cuadro);
        let r = &mut self.c.remoto;
        assert_ne!(r.pintar(cuadro), Pintado::Fallo, "el pintor remoto falló: {:?}", r.error);
        assert!(r.esperar(), "el servidor no acabó: {:?}", r.error);
        for d in cuadro.danos {
            let leido = r.leer(*d).unwrap_or_else(|| panic!("no se pudo leer el cuadro del servidor: {:?}", r.error));
            comparar(self.cpu.pantalla, self.cpu.linea, *d, &leido);
            self.c.pixeles += (d.w * d.h) as u64;
        }
        self.c.cuadros += 1;
        p
    }
}

fn comparar(pantalla: &[u32], linea: usize, d: Rect, leido: &[u32]) {
    let mut malos = 0;
    let mut primero = None;
    for y in 0..d.h {
        for x in 0..d.w {
            let cpu = pantalla[(d.y + y) as usize * linea + (d.x + x) as usize];
            let gpu = leido[(y * d.w + x) as usize];
            if cpu != gpu {
                malos += 1;
                primero.get_or_insert((d.x + x, d.y + y, cpu, gpu));
            }
        }
    }
    if let Some((x, y, cpu, gpu)) = primero {
        panic!("los pintores no coinciden en {malos} píxeles de {d:?}; el primero, ({x}, {y}): CPU {cpu:08x}, servidor {gpu:08x}");
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Sin servidor: un transporte de prueba que contesta como el servidor (sin pintar) y que se puede romper.

#[derive(Default)]
struct DePrueba {
    conexiones: u32,
    roto: bool,
    sin_servidor: bool,
    mudo: bool,
    mandados: Vec<Vec<u8>>,
    respuestas: alloc::collections::VecDeque<Vec<u8>>,
}

impl Transporte for DePrueba {
    fn conectar(&mut self) -> bool {
        if self.sin_servidor {
            return false;
        }
        self.conexiones += 1;
        self.roto = false;
        self.respuestas.clear();
        true
    }
    fn enviar(&mut self, bytes: &[u8]) -> bool {
        if self.roto {
            return false;
        }
        self.mandados.push(bytes.to_vec());
        // Contesta como el servidor: LISTO al saludo, HECHO a cada cuadro.
        let mut i = 0;
        while i + 8 <= bytes.len() {
            let tipo = u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
            let largo = u32::from_le_bytes(bytes[i + 4..i + 8].try_into().unwrap()) as usize;
            if !self.mudo {
                match tipo {
                    HOLA => self.respuestas.push_back(mensaje(LISTO, &[VERSION, 16384, 0])),
                    CUADRO => {
                        let n = u32::from_le_bytes(bytes[i + 8..i + 12].try_into().unwrap());
                        self.respuestas.push_back(mensaje(HECHO, &[n, 0, 0]))
                    }
                    _ => {}
                }
            }
            i += largo;
        }
        true
    }
    fn recibir(&mut self, _plazo_ms: u32, m: &mut Vec<u8>) -> Recibido {
        if self.roto {
            return Recibido::Roto;
        }
        match self.respuestas.pop_front() {
            Some(r) => {
                *m = r;
                Recibido::Mensaje
            }
            None => Recibido::Nada,
        }
    }
}

/// Las palabras de un mensaje.
fn palabras(m: &[u8]) -> Vec<u32> {
    m.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect()
}

/// Un cuadro de prueba con una superficie de 4 × 4 en (2, 2) y su sombra.
fn con_cuadro<R>(danos_sup: &[Rect], danos: &[Rect], f: impl FnOnce(&Cuadro) -> R) -> R {
    let px = [0x80u8; 64];
    let b = Bufer { pool: 0, desplazamiento: 0, ancho: 4, alto: 4, linea: 16, formato: ARGB8888 };
    let v = Rect { x: 2, y: 2, w: 4, h: 4 };
    let capas = [
        Capa { rect: crate::pintor::sombra_fuera(v), origen: (0, 0), fuente: Fuente::Sombra { ventana: v, radio: 2 }, esquinas: None, opacidad: 255 },
        Capa {
            rect: v,
            origen: (2, 2),
            fuente: Fuente::Pixeles { px: &px, bufer: b, superficie: Some(crate::pintor::DeSuperficie { clave: (1, 7), danos: danos_sup }) },
            esquinas: None,
            opacidad: 255,
        },
    ];
    let zonas = [Rect { x: 0, y: 0, w: 32, h: 32 }];
    let flecha = crate::cursores::dibujar(crate::cursores::Propia::Flecha, 0, 2, &crate::cursores::AMIGA);
    let c = Cuadro { medidas: (32, 32), fondo: 0xFF00_0000, danos, zonas: &zonas, capas: &capas, oscuro: false, cursor: Some(((20, 20), &flecha)) };
    f(&c)
}

/// Lo que se manda: el saludo, el primer cuadro con la superficie entera y la pantalla entera; luego solo lo dañado,
/// sin cuadro si no hay nada; y la textura que sobra, olvidada.
#[test]
fn remoto_manda_lo_justo() {
    let mut p = PintorRemoto::new(DePrueba::default());
    let poco = [Rect { x: 3, y: 3, w: 1, h: 1 }];
    assert_eq!(con_cuadro(&[], &poco, |c| p.pintar(c)), Pintado::Danos);
    assert_eq!(p.transporte.mandados.len(), 2);
    assert_eq!(palabras(&p.transporte.mandados[0])[..3], [HOLA, 20, VERSION]);
    let m = palabras(&p.transporte.mandados[1]);
    // CUADRO, largo, número 1, 32 × 32, fondo, sin oscuro, un daño (la pantalla entera: es el primero), tres capas.
    assert_eq!(m[..9], [CUADRO, (m.len() * 4) as u32, 1, 32, 32, 0xFF00_0000, 0, 1, 3]);
    assert_eq!(m[9..13], [0, 0, 32, 32]);
    // La sombra.
    assert_eq!(m[13], CAPA_SOMBRA);
    let sup = 13 + 14 + 5;
    assert_eq!(m[sup], CAPA_SUPERFICIE);
    // id 1, 4 × 4, ARGB, en línea, paso 16, una subida: entera.
    assert_eq!(m[sup + 14..sup + 24], [1, 4, 4, ARGB8888, FUENTE_EN_LINEA, 0, 0, 0, 16, 1]);
    assert_eq!(m[sup + 24..sup + 28], [0, 0, 4, 4]);
    // El cursor, tras los 16 píxeles de la superficie: una imagen de su cuadro (la punta, 1 dentro), cortada en 32 × 32.
    let cur = sup + 28 + 16;
    assert_eq!(m[cur..cur + 5], [CAPA_IMAGEN, 19, 19, 13, 13]);

    // Sin daños, nada.
    let n = p.transporte.mandados.len();
    assert_eq!(con_cuadro(&[], &[], |c| p.pintar(c)), Pintado::Danos);
    assert_eq!(p.transporte.mandados.len(), n);
    // Un píxel cambiado: solo él sube, y el cursor no va (no cae en el daño).
    con_cuadro(&[Rect { x: 1, y: 1, w: 1, h: 1 }], &poco, |c| p.pintar(c));
    let m = palabras(p.transporte.mandados.last().unwrap());
    assert_eq!(m[8], 2, "la sombra y la superficie");
    assert_eq!(m[9..13], [3, 3, 1, 1]);
    assert_eq!(m[sup + 24..sup + 28], [1, 1, 1, 1]);
    assert_eq!(m.len(), sup + 28 + 1);
    // Una superficie que cambia fuera de la pantalla: se manda igual (su textura tiene que estar al día).
    con_cuadro(&[Rect { x: 0, y: 0, w: 1, h: 1 }], &[], |c| p.pintar(c));
    assert_eq!(palabras(p.transporte.mandados.last().unwrap())[7], 0, "sin daños en la pantalla");
    // Sin la superficie: su textura se olvida.
    let zonas = [Rect { x: 0, y: 0, w: 32, h: 32 }];
    let c = Cuadro { medidas: (32, 32), fondo: 0, danos: &poco, zonas: &zonas, capas: &[], oscuro: false, cursor: None };
    p.pintar(&c);
    let m = palabras(p.transporte.mandados.last().unwrap());
    assert_eq!(m[m.len() - 3..], [OLVIDAR, 12, 1]);
}

/// Con la reserva: el remoto cae, la CPU pinta todo; tras `reintento` cuadros vuelve el remoto, con todo entero.
#[test]
fn reserva_cae_y_vuelve() {
    let mut r = Reserva::new(PintorRemoto::new(DePrueba::default()));
    r.reintento = 3;
    let mut pantalla = vec![0u32; 32 * 32];
    let poco = [Rect { x: 3, y: 3, w: 1, h: 1 }];
    assert_eq!(con_cuadro(&[], &poco, |c| r.con(&mut pantalla, 32).pintar(c)), Pintado::Danos);
    assert!(r.activo);
    assert_eq!(pantalla[0], 0, "la CPU no pinta mientras pinta el remoto");
    // Se rompe: la CPU pinta la pantalla entera.
    r.remoto.transporte.roto = true;
    assert_eq!(con_cuadro(&[], &poco, |c| r.con(&mut pantalla, 32).pintar(c)), Pintado::Todo);
    assert!(!r.activo);
    assert_eq!((r.caidas, pantalla[0]), (1, 0xFF00_0000));
    // Sin servidor, la CPU sigue (solo los daños) y se reintenta cada 3 cuadros.
    r.remoto.transporte.sin_servidor = true;
    for _ in 0..5 {
        assert_eq!(con_cuadro(&[], &poco, |c| r.con(&mut pantalla, 32).pintar(c)), Pintado::Danos);
        assert!(!r.activo);
    }
    let conexiones = r.remoto.transporte.conexiones;
    r.remoto.transporte.sin_servidor = false;
    let mut vueltas = 0;
    while !r.activo {
        con_cuadro(&[], &poco, |c| r.con(&mut pantalla, 32).pintar(c));
        vueltas += 1;
    }
    assert!(vueltas <= 3);
    assert_eq!(r.remoto.transporte.conexiones, conexiones + 1);
    // Al volver, todo entero: la pantalla y la superficie.
    let m = palabras(r.remoto.transporte.mandados.last().unwrap());
    assert_eq!(m[9..13], [0, 0, 32, 32]);
    // Un servidor que no contesta: se da por caído (sin colgarse) y la CPU pinta todo.
    r.remoto.transporte.mudo = true;
    let mut p = Pintado::Danos;
    for _ in 0..4 {
        p = con_cuadro(&[], &poco, |c| r.con(&mut pantalla, 32).pintar(c));
        if p != Pintado::Danos {
            break;
        }
    }
    assert_eq!(p, Pintado::Todo);
    assert_eq!(r.caidas, 2);
    assert!(r.remoto.error.as_deref().unwrap_or("").contains("no contesta"));
}

/// Un servidor que se queja: el pintor da el canal por roto y guarda lo que dijo.
#[test]
fn remoto_error_del_servidor() {
    let mut p = PintorRemoto::new(DePrueba::default());
    let poco = [Rect { x: 3, y: 3, w: 1, h: 1 }];
    con_cuadro(&[], &poco, |c| p.pintar(c));
    let mut e = mensaje(ERROR, &[7, 4]);
    e.extend_from_slice(b"malo");
    let l = e.len() as u32;
    e[4..8].copy_from_slice(&l.to_le_bytes());
    p.transporte.mudo = true;
    p.transporte.respuestas.push_back(e);
    assert_eq!(con_cuadro(&[], &poco, |c| p.pintar(c)), Pintado::Fallo);
    assert!(!p.conectado());
    assert_eq!(p.error.as_deref(), Some("el servidor dice (7): malo"));
}

/// El pintor de CPU con opacidad y esquinas: lo mismo que mezclar a mano.
#[test]
fn cpu_opacidad() {
    let px = [0xFFu8, 0, 0, 0xFF].repeat(4);
    let b = Bufer { pool: 0, desplazamiento: 0, ancho: 4, alto: 1, linea: 16, formato: ARGB8888 };
    let capas = [Capa { opacidad: 128, ..Capa::propia(Rect { x: 0, y: 0, w: 4, h: 1 }, (0, 0), &px, b) }];
    let zonas = [Rect { x: 0, y: 0, w: 4, h: 1 }];
    let c = Cuadro { medidas: (4, 1), fondo: 0xFF00_FF00, danos: &zonas, zonas: &zonas, capas: &capas, oscuro: false, cursor: None };
    let mut pantalla = vec![0u32; 4];
    PintorCpu { pantalla: &mut pantalla, linea: 4 }.pintar(&c);
    // Azul a 128/255 sobre verde: azul 128, verde 255 · 127/255 = 127.
    assert_eq!(pantalla, [0xFF00_7F80; 4]);
    assert_eq!(crate::pintor::con_opacidad(0xFFFF_FFFF, 255), 0xFFFF_FFFF);
    assert_eq!(crate::pintor::con_opacidad(0xFFFF_FFFF, 0), 0);
}

// ---------------------------------------------------------------------------------------------------------------
// Con el servidor de verdad (`DASHOS_SERVIDOR_GL`): lo arrancan las pruebas.

struct Servidor {
    hijo: std::process::Child,
    dir: String,
}

impl Servidor {
    fn arrancar(nombre: &str) -> Option<Servidor> {
        let bin = std::env::var("DASHOS_SERVIDOR_GL").ok()?;
        let ruta = std::env::temp_dir().join(std::format!("dashos-componer-{}-{nombre}.sock", std::process::id()));
        let _ = std::fs::remove_file(&ruta);
        let mut cmd = std::process::Command::new(bin);
        cmd.args(["--servir", &std::format!("unix:{}", ruta.display()), "--permitir-leer"]);
        if let Ok(d) = std::env::var("DASHOS_SERVIDOR_GL_ARGS") {
            cmd.args(d.split_whitespace());
        }
        let hijo = cmd.spawn().expect("no arranca el servidor");
        for _ in 0..500 {
            if ruta.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Some(Servidor { hijo, dir: std::format!("unix:{}", ruta.display()) })
    }
}

impl Drop for Servidor {
    fn drop(&mut self) {
        // Por su PID.
        let _ = self.hijo.kill();
        let _ = self.hijo.wait();
    }
}

mod con_servidor {
    use super::*;
    use crate::servidor::{Conexion, Global};
    use crate::tablas::{self, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface};
    use crate::Escritor;

    fn globales() -> [Global; 2] {
        [
            Global { nombre: 1, interfaz: &tablas::WL_COMPOSITOR, version: 6 },
            Global { nombre: 2, interfaz: &tablas::WL_SHM, version: 1 },
        ]
    }

    /// Un cliente con un búfer de `w`×`h` pintado por `pintar(x, y)`, en la memoria `llave`.
    pub(super) fn cliente<M: Memorias>(escena: &mut Escena<M>, mem: &dyn Fn(u32, usize) -> &'static mut [u8], c: Cliente, llave: u32, (w, h): (i32, i32), formato: u32, pintar: &dyn Fn(i32, i32) -> u32) -> Conexion {
        let mut con = Conexion::new();
        let mut e = Escritor::new();
        e.empezar(1, crate::tablas::wl_display::req::GET_REGISTRY).uint(2).fin();
        e.empezar(2, wl_registry::req::BIND).uint(1).texto(Some("wl_compositor")).uint(6).uint(3).fin();
        e.empezar(2, wl_registry::req::BIND).uint(2).texto(Some("wl_shm")).uint(1).uint(4).fin();
        e.empezar(4, wl_shm::req::CREATE_POOL).uint(5).llave(llave).int(w * h * 4 * 2).fin();
        con.juntador.meter(&e.bytes, &e.llaves).unwrap();
        con.atender(&globales(), &mut escena.de(c));
        let v = mem(llave, (w * h * 4 * 2) as usize);
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                v[i..i + 4].copy_from_slice(&pintar(x, y).to_le_bytes());
            }
        }
        let mut e = Escritor::new();
        e.empezar(5, wl_shm_pool::req::CREATE_BUFFER).uint(6).int(0).int(w).int(h).int(w * 4).uint(formato).fin();
        e.empezar(3, wl_compositor::req::CREATE_SURFACE).uint(7).fin();
        e.empezar(7, wl_surface::req::ATTACH).uint(6).int(0).int(0).fin();
        e.empezar(7, wl_surface::req::DAMAGE).int(0).int(0).int(w).int(h).fin();
        e.empezar(7, wl_surface::req::COMMIT).fin();
        con.juntador.meter(&e.bytes, &e.llaves).unwrap();
        con.atender(&globales(), &mut escena.de(c));
        assert!(con.roto.is_none(), "{:?}", con.roto);
        con
    }

    /// Manda al cliente unas órdenes de `wl_surface` (7) o de su pool (5).
    pub(super) fn ordenes<M: Memorias>(escena: &mut Escena<M>, con: &mut Conexion, c: Cliente, f: impl FnOnce(&mut Escritor)) {
        let mut e = Escritor::new();
        f(&mut e);
        con.juntador.meter(&e.bytes, &e.llaves).unwrap();
        con.atender(&globales(), &mut escena.de(c));
        assert!(con.roto.is_none(), "{:?}", con.roto);
    }

    /// Lo que se ve en la escena de medir (S38): fondo, cuatro ventanas, esquinas, a medias, sombras; y además un
    /// cliente que no premultiplica, el cursor, la pantalla apagada. La memoria, compartida (memfd): el servidor lee
    /// de ella y solo sube lo dañado. Cada cuadro, comparado entero (no solo los daños).
    #[test]
    #[ignore]
    fn pintores_iguales_con_memoria_compartida() {
        let Some(serv) = Servidor::arrancar("memoria") else {
            std::println!("sin DASHOS_SERVIDOR_GL: no se prueba");
            return;
        };
        let (w, h) = (1280i32, 720i32);
        let mem = Memfds::default();
        let mut escena = Escena::new(mem.clone(), 0xFF20_4060);
        escena.comparador = None;
        escena.sombras = true;
        escena.con_cursor = true;
        escena.cursor = (640, 360);
        let m2 = mem.clone();
        let acceso = move |llave: u32, _t: usize| -> &'static mut [u8] { unsafe { core::mem::transmute::<&mut [u8], &'static mut [u8]>(m2.bytes(llave)) } };
        let mut a = cliente(&mut escena, &acceso, 1, 70, (w, h), XRGB8888, &|x, y| 0xFF00_0000 | ((x * 255 / 1280) as u32) << 16 | ((y * 255 / 720) as u32) << 8 | 0x40);
        let _b = cliente(&mut escena, &acceso, 2, 71, (400, 300), XRGB8888, &|x, _| if x % 16 < 2 { 0xFFFF_FFFF } else { 0xFFFF_0000 });
        let r = 16;
        let esquinas = move |x: i32, y: i32, (vw, vh): (i32, i32)| {
            let cx = if x < r { r - x } else if x >= vw - r { x - (vw - r) + 1 } else { 0 };
            let cy = if y < r { r - y } else if y >= vh - r { y - (vh - r) + 1 } else { 0 };
            cx * cx + cy * cy > r * r
        };
        let _c = cliente(&mut escena, &acceso, 3, 72, (500, 350), ARGB8888, &move |x, y| if esquinas(x, y, (500, 350)) { 0 } else { 0xFF33_6699 });
        // A medias, con un degradado de alfa (premultiplicado).
        let _d = cliente(&mut escena, &acceso, 4, 73, (300, 200), ARGB8888, &|x, _| {
            let a = (x * 255 / 300) as u32;
            a << 24 | (a / 2) << 16 | (a / 3)
        });
        // Uno que no premultiplica (el color pasa de su alfa: el canal se satura).
        let _e = cliente(&mut escena, &acceso, 5, 74, (120, 90), ARGB8888, &|_, _| 0x40FF_8020);
        escena.colocar(1, 7, 0, 0);
        escena.colocar(2, 7, 100, 80);
        escena.colocar(3, 7, 400, 250);
        escena.colocar(4, 7, 800, 400);
        escena.colocar(5, 7, 380, 230);
        let mut comp = Comparador::new(TransporteSocket { memorias: Some(mem.clone()), ..TransporteSocket::new(&serv.dir) });
        let mut pantalla = vec![0u32; (w * h) as usize];
        let todo = Rect { x: 0, y: 0, w, h };
        let cuadro = |escena: &mut Escena<Memfds>, comp: &mut Comparador, pantalla: &mut Vec<u32>| {
            let d = escena.componer_con(&mut comp.doble(pantalla, w as usize), w, h, 0, &mut |_, _, _| {});
            let leido = comp.remoto.leer(todo).expect("leer");
            comparar(pantalla, w as usize, todo, &leido);
            d
        };
        let d = cuadro(&mut escena, &mut comp, &mut pantalla);
        assert!(!d.is_empty());
        assert!(comp.remoto.banderas & LISTO_MEMORIA != 0, "el servidor no acepta memoria compartida");
        let subido0 = comp.remoto.mandado;
        // Arrastrar la roja: se recompone, pero no se sube nada (la textura ya está).
        for i in 1..6 {
            escena.danos.push(Rect { x: 100 + 8 * (i - 1) - 14, y: 80 - 14, w: 400 + 28, h: 300 + 32 });
            escena.colocar(2, 7, 100 + 8 * i, 80);
            escena.danos.push(Rect { x: 100 + 8 * i - 14, y: 80 - 14, w: 400 + 28, h: 300 + 32 });
            cuadro(&mut escena, &mut comp, &mut pantalla);
        }
        assert!(comp.remoto.mandado - subido0 < 64 * 1024, "arrastrar no debería subir píxeles: {} bytes", comp.remoto.mandado - subido0);
        // El fondo cambia una zona (el cliente pinta en su memoria y daña): solo esa sube, y se ve igual.
        {
            let v = mem.bytes(70);
            for y in 500..540 {
                for x in 900..980 {
                    let i = ((y * w + x) * 4) as usize;
                    v[i..i + 4].copy_from_slice(&0xFF12_3456u32.to_le_bytes());
                }
            }
        }
        ordenes(&mut escena, &mut a, 1, |e| {
            e.empezar(7, wl_surface::req::DAMAGE).int(900).int(500).int(80).int(40).fin();
            e.empezar(7, wl_surface::req::COMMIT).fin();
        });
        cuadro(&mut escena, &mut comp, &mut pantalla);
        // Otro búfer para el fondo (un cliente con dos búferes): mismo pool, más allá.
        {
            let v = mem.bytes(70);
            let base = (w * h * 4) as usize;
            for (k, p) in v[base..base + (w * h * 4) as usize].chunks_mut(4).enumerate() {
                p.copy_from_slice(&(0xFF00_0000u32 | (k as u32 * 7)).to_le_bytes());
            }
        }
        ordenes(&mut escena, &mut a, 1, |e| {
            e.empezar(5, wl_shm_pool::req::CREATE_BUFFER).uint(9).int(w * h * 4).int(w).int(h).int(w * 4).uint(XRGB8888).fin();
            e.empezar(7, wl_surface::req::ATTACH).uint(9).int(0).int(0).fin();
            e.empezar(7, wl_surface::req::DAMAGE).int(0).int(0).int(w).int(h).fin();
            e.empezar(7, wl_surface::req::COMMIT).fin();
        });
        cuadro(&mut escena, &mut comp, &mut pantalla);
        // El cursor se mueve (sus daños los pone la escena al componer); la pantalla se apaga y vuelve.
        escena.cursor = (300, 200);
        cuadro(&mut escena, &mut comp, &mut pantalla);
        escena.cx.oscuro = true;
        escena.danos.push(todo);
        cuadro(&mut escena, &mut comp, &mut pantalla);
        escena.cx.oscuro = false;
        escena.danos.push(todo);
        cuadro(&mut escena, &mut comp, &mut pantalla);
        // Uno se va: su textura y su memoria se olvidan.
        escena.adios(3);
        cuadro(&mut escena, &mut comp, &mut pantalla);
        std::println!("G3 comparados {} cuadros, {} píxeles, iguales", comp.cuadros, comp.pixeles);
    }

    /// Las capas que la escena aún no da (opacidad) y las de paso 0 (tiras), por los dos pintores.
    #[test]
    #[ignore]
    fn pintores_iguales_capas_a_mano() {
        let Some(serv) = Servidor::arrancar("a-mano") else { return };
        let mut comp = Comparador::new(TransporteSocket::new(&serv.dir));
        let px: Vec<u8> = (0..64 * 64).flat_map(|i: u32| (((i * 37) & 0xFF) << 24 | ((i * 37) & 0x7F) << 16 | (i & 0x3F) << 8 | (i * 3 & 0x1F)).to_le_bytes()).collect();
        let b = Bufer { pool: 0, desplazamiento: 0, ancho: 64, alto: 64, linea: 256, formato: ARGB8888 };
        let fila = 0xFFC0_4000u32.to_le_bytes().repeat(100);
        let tira = Bufer { pool: 0, desplazamiento: 0, ancho: 100, alto: 6, linea: 0, formato: XRGB8888 };
        let mut pantalla = vec![0u32; 200 * 150];
        for op in [255u8, 200, 128, 1, 0] {
            let v = Rect { x: 30, y: 20, w: 64, h: 64 };
            let capas = [
                Capa { rect: crate::pintor::sombra_fuera(v), origen: (0, 0), fuente: Fuente::Sombra { ventana: v, radio: 8 }, esquinas: None, opacidad: 255 },
                Capa { opacidad: op, esquinas: Some(v), ..Capa::propia(v, (30, 20), &px, b) },
                Capa { opacidad: op, ..Capa::propia(Rect { x: 60, y: 70, w: 64, h: 40 }, (60, 70), &px, Bufer { formato: XRGB8888, ..b }) },
                Capa::propia(Rect { x: 10, y: 120, w: 100, h: 6 }, (10, 120), &fila, tira),
            ];
            let zonas = [Rect { x: 0, y: 0, w: 200, h: 150 }];
            let danos = [Rect { x: 0, y: 0, w: 200, h: 150 }];
            let flecha = crate::cursores::dibujar(crate::cursores::Propia::Flecha, 0, 2, &crate::cursores::AMIGA);
            let c = Cuadro { medidas: (200, 150), fondo: 0xFF80_8080, danos: &danos, zonas: &zonas, capas: &capas, oscuro: false, cursor: Some(((100, 100), &flecha)) };
            comp.doble(&mut pantalla, 200).pintar(&c);
        }
        std::println!("G3 capas a mano: {} cuadros iguales", comp.cuadros);
    }

    /// El servidor cae a mitad (se le mata): el compositor pinta por CPU sin perder la pantalla; vuelve el servidor y
    /// el remoto también, con todo subido de nuevo e igual.
    #[test]
    #[ignore]
    fn pintores_caida_y_vuelta() {
        let Some(serv) = Servidor::arrancar("caida") else { return };
        let (w, h) = (640i32, 480i32);
        let mem = Memfds::default();
        let mut escena = Escena::new(mem.clone(), 0xFF20_4060);
        escena.comparador = None;
        escena.sombras = true;
        let m2 = mem.clone();
        let acceso = move |llave: u32, _t: usize| -> &'static mut [u8] { unsafe { core::mem::transmute::<&mut [u8], &'static mut [u8]>(m2.bytes(llave)) } };
        let _a = cliente(&mut escena, &acceso, 1, 70, (300, 200), ARGB8888, &|x, y| 0xFF00_0000 | (x as u32) << 8 | y as u32);
        escena.colocar(1, 7, 50, 40);
        let mut t = TransporteSocket::new(&serv.dir);
        t.memorias = Some(mem.clone());
        let mut r = Reserva::new(PintorRemoto::new(t));
        r.reintento = 3;
        r.remoto.plazo_ms = 5_000;
        let mut pantalla = vec![0u32; (w * h) as usize];
        let todo = Rect { x: 0, y: 0, w, h };
        let mut referencia = vec![0u32; (w * h) as usize];
        // Un cuadro con el remoto.
        assert_eq!(escena.componer_con(&mut r.con(&mut pantalla, w as usize), w, h, 0, &mut |_, _, _| {}).len(), 1);
        assert!(r.activo);
        let leido = r.remoto.leer(todo).unwrap();
        // Lo de referencia: la misma escena por CPU, entera.
        escena.danos.push(todo);
        escena.componer(&mut referencia, w, h, w as usize, 0, &mut |_, _, _| {});
        comparar(&referencia, w as usize, todo, &leido);
        // Cae (por su PID).
        let dir = serv.dir.clone();
        drop(serv);
        escena.colocar(1, 7, 60, 50);
        escena.danos.push(Rect { x: 0, y: 0, w: 400, h: 300 });
        let danos = escena.componer_con(&mut r.con(&mut pantalla, w as usize), w, h, 0, &mut |_, _, _| {});
        assert!(!r.activo);
        assert_eq!((r.caidas, danos), (1, vec![todo]), "tras caer, todo por CPU");
        escena.danos.push(todo);
        escena.componer(&mut referencia, w, h, w as usize, 0, &mut |_, _, _| {});
        comparar(&referencia, w as usize, todo, &pantalla);
        std::println!("G3 cayó: {:?}", r.remoto.error);
        // Vuelve en el mismo sitio.
        let serv = Servidor::arrancar("caida").unwrap();
        assert_eq!(serv.dir, dir);
        for _ in 0..4 {
            escena.danos.push(Rect { x: 0, y: 0, w: 10, h: 10 });
            escena.componer_con(&mut r.con(&mut pantalla, w as usize), w, h, 0, &mut |_, _, _| {});
        }
        assert!(r.activo, "el remoto no volvió: {:?}", r.remoto.error);
        assert!(r.remoto.esperar());
        let leido = r.remoto.leer(todo).unwrap();
        comparar(&referencia, w as usize, todo, &leido);
    }
}

/// Un transporte que no manda nada (lo que cuesta solo describir y escribir el cuadro) y que dice que todo está en
/// memoria compartida (como sería con G6).
/// Un servidor que no pinta: contesta `LISTO` al empezar y un `HECHO` por cada `CUADRO` que le llega (con su número),
/// y luego nada. Sin ese "nada", `ponerse_al_dia` no acabaría nunca.
struct Nulo {
    listo: bool,
    hecho: Option<u32>,
}
impl Nulo {
    fn new() -> Nulo {
        Nulo { listo: true, hecho: None }
    }
}
impl Transporte for Nulo {
    fn conectar(&mut self) -> bool {
        true
    }
    fn enviar(&mut self, b: &[u8]) -> bool {
        core::hint::black_box(b);
        let palabra = |i: usize| b.get(4 * i..4 * i + 4).map(|p| u32::from_le_bytes(p.try_into().unwrap()));
        if palabra(0) == Some(CUADRO) {
            self.hecho = palabra(2);
        }
        true
    }
    fn recibir(&mut self, _: u32, m: &mut Vec<u8>) -> Recibido {
        if self.listo {
            self.listo = false;
            *m = mensaje(LISTO, &[VERSION, 16384, 0]);
            return Recibido::Mensaje;
        }
        match self.hecho.take() {
            Some(n) => {
                *m = mensaje(HECHO, &[n, 0, 0]);
                Recibido::Mensaje
            }
            None => Recibido::Nada,
        }
    }
    fn memoria_de(&mut self, px: &[u8]) -> Option<(u32, u64)> {
        Some((1, px.as_ptr() as u64 & 0xFFFF))
    }
}

/// La CPU del hilo, en µs.
fn cpu_us() -> u64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    t.tv_sec as u64 * 1_000_000 + t.tv_nsec as u64 / 1000
}

/// G3: lo que cuesta al compositor cada pintor, con la escena de `medir_componer_1080` (S38): fondo a pantalla entera
/// y cuatro ventanas con sombras, a 1920 × 1080. Por CPU; describiendo y escribiendo el cuadro sin mandarlo; y con el
/// servidor de verdad (memoria compartida por memfd; y todo en línea, como por TCP), con lo que gasta el servidor.
/// `DASHOS_SERVIDOR_GL=... cargo test --release -- --ignored medir_pintores_1080 --nocapture`.
#[test]
#[ignore]
fn medir_pintores_1080() {
    use con_servidor::cliente;
    let (w, h) = (1920i32, 1080i32);
    let servidor = Servidor::arrancar("medir");
    // Cada variante, con su escena (la memoria de cada una, en sus memfd).
    for variante in ["cpu", "describir", "servidor, memoria compartida", "servidor, en línea"] {
        if variante.starts_with("servidor") && servidor.is_none() {
            continue;
        }
        let mem = Memfds::default();
        let mut escena = Escena::new(mem.clone(), 0xFF20_4060);
        escena.comparador = None;
        escena.sombras = true;
        let m2 = mem.clone();
        let acceso = move |llave: u32, _t: usize| -> &'static mut [u8] { unsafe { core::mem::transmute::<&mut [u8], &'static mut [u8]>(m2.bytes(llave)) } };
        let r = 16;
        let _c: Vec<_> = vec![
            cliente(&mut escena, &acceso, 1, 70, (w, h), XRGB8888, &|_, _| 0xFF30_5070),
            cliente(&mut escena, &acceso, 2, 71, (800, 600), XRGB8888, &|_, _| 0xFFFF_0000),
            cliente(&mut escena, &acceso, 3, 72, (700, 500), XRGB8888, &|_, _| 0xFF00_8040),
            cliente(&mut escena, &acceso, 4, 73, (900, 650), ARGB8888, &move |x, y| {
                let cx = if x < r { r - x } else if x >= 900 - r { x - (900 - r) + 1 } else { 0 };
                let cy = if y < r { r - y } else if y >= 650 - r { y - (650 - r) + 1 } else { 0 };
                if cx * cx + cy * cy > r * r { 0 } else { 0xFF33_6699 }
            }),
            cliente(&mut escena, &acceso, 5, 74, (500, 350), ARGB8888, &|_, _| 0x8000_0080),
        ];
        for (c, x, y) in [(1, 0, 0), (2, 100, 80), (3, 1100, 120), (4, 500, 350), (5, 1300, 650)] {
            escena.colocar(c, 7, x, y);
        }
        let mut pantalla = vec![0u32; (w * h) as usize];
        let mut nulo = PintorRemoto::new(Nulo::new());
        let mut remoto = servidor.as_ref().map(|s| {
            let mut t = TransporteSocket::new(&s.dir);
            if variante.ends_with("compartida") {
                t.memorias = Some(mem.clone());
            }
            PintorRemoto::new(t)
        });
        let todo = Rect { x: 0, y: 0, w, h };
        let casos: [(&str, u32, &dyn Fn(&mut Escena<Memfds>, u32)); 4] = [
            ("pantalla entera", 60, &|e, _| e.danos.push(todo)),
            ("arrastrar una ventana de 800x600", 60, &|e, i| {
                let x = 100 + 8 * (i as i32 % 50);
                e.danos.push(Rect { x: x - 8 - 14, y: 66, w: 828, h: 632 });
                e.colocar(2, 7, x, 80);
                e.danos.push(Rect { x: x - 14, y: 66, w: 828, h: 632 });
            }),
            ("una letra (10x20) que cambia en una ventana", 300, &|e, _| e.danos.push(Rect { x: 700, y: 500, w: 10, h: 20 })),
            ("el fondo cambia entero (un cliente que repinta)", 60, &|e, _| {
                // El cliente del fondo daña su superficie entera (sus píxeles, los mismos).
                if let Some(s) = e.clientes.get_mut(&1).and_then(|c| c.superficies.get_mut(&7)) {
                    s.danos.push(Rect { x: 0, y: 0, w: 1920, h: 1080 });
                }
            }),
        ];
        for (nombre, vueltas, danar) in casos {
            let mut t: Vec<u64> = Vec::new();
            let (b0, s0) = (remoto.as_ref().map_or(0, |r| r.mandado), remoto.as_ref().map_or((0, 0, 0), |r| r.servidor));
            for i in 0..=vueltas {
                danar(&mut escena, i);
                let t0 = cpu_us();
                match variante {
                    "cpu" => {
                        escena.componer(&mut pantalla, w, h, w as usize, 0, &mut |_, _, _| {});
                    }
                    "describir" => {
                        escena.componer_con(&mut nulo, w, h, 0, &mut |_, _, _| {});
                    }
                    _ => {
                        let r = remoto.as_mut().unwrap();
                        assert_ne!(escena.componer_con(r, w, h, 0, &mut |_, _, _| {}).len(), usize::MAX);
                        assert!(r.conectado(), "{:?}", r.error);
                    }
                }
                if i > 0 {
                    t.push(cpu_us() - t0);
                }
            }
            if let Some(r) = remoto.as_mut() {
                r.esperar();
            }
            t.sort_unstable();
            let mut linea = std::format!("G3 {variante:30} {nombre:48}: CPU del compositor, mediana {} µs, peor {} µs", t[t.len() / 2], t[t.len() - 1]);
            if let Some(r) = remoto.as_ref().filter(|_| variante.starts_with("servidor")) {
                let n = (r.servidor.2 - s0.2).max(1);
                linea += &std::format!(
                    "; {} KB por cuadro; el servidor, {} µs de CPU y {} µs de pared por cuadro",
                    (r.mandado - b0) / vueltas as u64 / 1024,
                    (r.servidor.0 - s0.0) / n,
                    (r.servidor.1 - s0.1) / n
                );
            }
            std::println!("{linea}");
        }
    }
}
