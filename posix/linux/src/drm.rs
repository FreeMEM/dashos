//! `/dev/dri/renderD128`: la GPU, por el servicio "drm" (G4 de docs/GPU_NATIVA_LOOP.md). El protocolo es el de
//! `drm/protocolo_drm.h`; lo que ve un programa, en docs/referencia/servicios.md.
//!
//! Un `open` es una **conexión**, con una o más **vías** (un canal y una ventana de 64 KB cada una): por una vía va una
//! llamada a la vez, y se abre otra cuando dos hilos llaman a la vez (hasta `VIAS`). Mientras el servicio atiende un
//! `ioctl`, pide por la vía las copias de la memoria del programa que hagan falta (los punteros que lleva el argumento
//! los conoce el controlador, no esta capa).
//!
//! No sabe nada de ningún controlador: los números de los `ioctl` son los de Linux, y las estructuras, las de sus
//! cabeceras `uapi`. Solo mira dentro de los pocos del núcleo de DRM que llevan un descriptor de fichero (`descriptores`):
//! el servicio los numera a su manera, y aquí cada uno es un descriptor del programa (`Objeto`).

use crate::{EFAULT, EINVAL, EIO, ENODEV, ENOENT, ENOMEM, ENOTTY};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU32, Ordering};

const VENTANA: usize = 65536;
const COPIAS: usize = 16384;
const COPIA_MAX: usize = VENTANA - COPIAS;
const LLAVES_MAX: usize = 8;

const ABRIR: u32 = 1;
const VIA: u32 = 2;
const IOCTL: u32 = 3;
const MMAP: u32 = 4;
const COPIADO: u32 = 5;
const IOCTL_DE: u32 = 6;
const CERRAR: u32 = 7;
const HECHO: u32 = 16;
const COPIA_DENTRO: u32 = 17;
const COPIA_FUERA: u32 = 18;
const TROZOS: u32 = 19;

/// Vías de una conexión, como mucho: los hilos que pueden estar a la vez dentro de un `ioctl` del mismo descriptor.
const VIAS: usize = 8;
/// Lo que el servicio tarda como mucho en contestar a un `open`.
const PLAZO_ABRIR_US: u64 = 5_000_000;

pub(crate) const NODO: &str = "/dev/dri/renderD128";
pub(crate) const CAJON: &str = "/dev/dri";
/// El número del aparato en Linux: 226 (DRM) y 128 (el primero de render), como los pone `makedev`.
pub(crate) const NUMERO: u64 = 226 << 8 | 128;

/// Lo que Linux cuenta de la GPU en `/sys`, lo justo para libdrm: por ahí sabe de qué bus es, y Mesa la elige. Hoy todas
/// van en el bus "platform" (la de la Pi); con una de PCI, lo tendrá que decir el servicio.
pub(crate) const UEVENT: (&str, &[u8]) = ("/sys/dev/char/226:128/device/uevent", b"DRIVER=drm\nMODALIAS=platform:gpu\n");
/// Con esta carpeta, libdrm da el aparato por uno de DRM.
pub(crate) const SYS_DRM: &str = "/sys/dev/char/226:128/device/drm";
/// El enlace que dice su bus, y adónde lleva.
pub(crate) const SUBSISTEMA: (&str, &str) = ("/sys/dev/char/226:128/device/subsystem", "/sys/bus/platform");

const EMFILE: isize = 24;

/// Una vía: su canal y dónde está su ventana. Se cierra al soltarla.
struct Via {
    canal: u32,
    ventana: usize,
}

impl Drop for Via {
    fn drop(&mut self) {
        dashos::cerrar(self.canal);
        crate::memoria::munmap(self.ventana, VENTANA);
    }
}

struct Mensaje {
    orden: u32,
    a: u32,
    b: u64,
}

fn mandar(canal: u32, orden: u32, a: u32, b: u64, c: u64, llaves: &[u32]) -> Result<(), isize> {
    let mut m = [0u8; 24];
    m[0..4].copy_from_slice(&orden.to_le_bytes());
    m[4..8].copy_from_slice(&a.to_le_bytes());
    m[8..16].copy_from_slice(&b.to_le_bytes());
    m[16..24].copy_from_slice(&c.to_le_bytes());
    // La cola del servicio (16 mensajes) puede estar llena si muchos programas abren a la vez: se espera sitio.
    match dashos::canal_pedir(canal, &m, llaves) {
        0 => Ok(()),
        _ => Err(EIO),
    }
}

impl Via {
    /// Pide una vía al servicio: de la conexión `secreto`, o de una nueva con 0. Con su secreto.
    fn pedir(servicio: u32, secreto: u64) -> Result<(Via, u64), isize> {
        let llave = dashos::memoria_crear(VENTANA);
        if llave as i32 <= 0 {
            return Err(ENOMEM);
        }
        let ventana = match crate::memoria::poner_llaves(0, VENTANA, true, false, &[llave]) {
            Ok(va) => va,
            Err(e) => {
                dashos::cerrar(llave);
                return Err(e);
            }
        };
        let (canal, suyo) = dashos::canal_crear();
        let via = Via { canal, ventana };
        if let Err(e) = mandar(servicio, if secreto == 0 { ABRIR } else { VIA }, 0, secreto, 0, &[suyo, llave]) {
            dashos::cerrar(suyo);
            dashos::cerrar(llave);
            return Err(e);
        }
        let mut r = [0u8; 24];
        let (n, _, _) = dashos::canal_leer_plazo(canal, &mut r, &mut [], PLAZO_ABRIR_US);
        let m = leer_mensaje(&r);
        match (n, m.orden, m.a as i32) {
            (24, HECHO, 0) => Ok((via, m.b)),
            (24, HECHO, e) if e < 0 => Err(-(e as isize)),
            _ => Err(EIO),
        }
    }

    /// Lo que sigue a una llamada: las copias que pida el servicio y las llaves que mande, hasta su resultado. `Err` es
    /// que la vía ya no vale (el servicio se fue o no habla el protocolo).
    fn atender(&self, trozos: &mut Vec<u32>) -> Result<i32, ()> {
        let copias = self.ventana + COPIAS;
        loop {
            let (mut r, mut ll) = ([0u8; 24], [0u32; LLAVES_MAX]);
            let (n, k) = dashos::canal_leer(self.canal, &mut r, &mut ll);
            trozos.extend_from_slice(&ll[..k.min(LLAVES_MAX)]);
            if n != 24 {
                return Err(());
            }
            let m = leer_mensaje(&r);
            let largo = m.a as usize;
            match m.orden {
                HECHO => return Ok(m.a as i32),
                TROZOS => {}
                COPIA_DENTRO | COPIA_FUERA => {
                    // Un puntero nulo (o casi) es un error, como en Linux; uno malo de otra clase falla aquí, en el
                    // programa que lo dio, como en cualquier función suya.
                    let vale = largo <= COPIA_MAX && m.b >= 4096 && m.b.checked_add(largo as u64).is_some();
                    if vale {
                        let (de, a) = if m.orden == COPIA_DENTRO { (m.b as usize, copias) } else { (copias, m.b as usize) };
                        // SAFETY: la ventana es nuestra y cabe (`COPIA_MAX`); lo otro es memoria del programa, de un
                        // puntero que él puso en el argumento del `ioctl`.
                        unsafe { core::ptr::copy(de as *const u8, a as *mut u8, largo) };
                    }
                    mandar(self.canal, COPIADO, if vale { 0 } else { EFAULT as u32 }, 0, 0, &[]).map_err(|_| ())?;
                }
                _ => return Err(()),
            }
        }
    }
}

fn leer_mensaje(r: &[u8; 24]) -> Mensaje {
    let u = |i: usize| u32::from_le_bytes([r[i], r[i + 1], r[i + 2], r[i + 3]]);
    Mensaje { orden: u(0), a: u(4), b: u(8) as u64 | (u(12) as u64) << 32 }
}

struct Vias {
    libres: Vec<Via>,
    /// Las abiertas, libres o no.
    total: usize,
    /// El servicio no da más: se espera a que quede libre una de las que hay.
    llena: bool,
}

/// Una conexión con el servicio: lo que hay detrás de un descriptor de `/dev/dri/renderD128`. La retienen el descriptor
/// y cada llamada en marcha; al soltarse la última, se cierran sus vías y el servicio suelta sus objetos.
pub(crate) struct Aparato {
    servicio: u32,
    secreto: u64,
    cerrojo: dashos::hilos::Cerrojo,
    vias: UnsafeCell<Vias>,
    /// Sube cada vez que una vía queda libre: ahí duermen los que no encuentran ninguna.
    cambios: AtomicU32,
}

// SAFETY: `vias` solo se toca con el cerrojo tomado (`con_vias`); lo demás no cambia o es atómico.
unsafe impl Sync for Aparato {}
// SAFETY: no tiene nada propio de un hilo: llaves y direcciones, que son del proceso.
unsafe impl Send for Aparato {}

/// La llave del servicio: la de nacimiento o, si no la tiene, la que dé `sesiones`.
fn servicio() -> Result<u32, isize> {
    static LLAVE: AtomicU32 = AtomicU32::new(0);
    match dashos::llaves::Tabla::leer().buscar("drm") {
        Some(l) => Ok(l),
        None => crate::zocalos::servicio("drm", &LLAVE).map_err(|_| ENOENT),
    }
}

/// Si el programa tiene la GPU a mano, sin pedirla: para enseñar `/dev/dri` en una lista o en un `stat`.
pub(crate) fn hay() -> bool {
    dashos::llaves::Tabla::leer().buscar("drm").is_some()
}

impl Aparato {
    pub(crate) fn abrir() -> Result<Arc<Aparato>, isize> {
        let servicio = servicio()?;
        let (via, secreto) = Via::pedir(servicio, 0)?;
        Ok(Arc::new(Aparato {
            servicio,
            secreto,
            cerrojo: dashos::hilos::Cerrojo::nuevo(),
            vias: UnsafeCell::new(Vias { libres: alloc::vec![via], total: 1, llena: false }),
            cambios: AtomicU32::new(0),
        }))
    }

    fn con_vias<R>(&self, f: impl FnOnce(&mut Vias) -> R) -> R {
        self.cerrojo.tomar();
        // SAFETY: el cerrojo está tomado.
        let r = f(unsafe { &mut *self.vias.get() });
        self.cerrojo.soltar();
        r
    }

    /// Avisa a quien espere una vía.
    fn cambio(&self) {
        self.cambios.fetch_add(1, Ordering::Release);
        dashos::hilos::despertar(&self.cambios, 1);
    }

    fn tomar(&self) -> Result<Via, isize> {
        enum Paso {
            Lista(Via),
            Abrir,
            Esperar,
            Muerta,
        }
        loop {
            let visto = self.cambios.load(Ordering::Acquire);
            let paso = self.con_vias(|v| match v.libres.pop() {
                Some(via) => Paso::Lista(via),
                None if v.total < VIAS && !v.llena => {
                    v.total += 1;
                    Paso::Abrir
                }
                None if v.total == 0 => Paso::Muerta,
                None => Paso::Esperar,
            });
            match paso {
                Paso::Lista(via) => return Ok(via),
                Paso::Muerta => return Err(ENODEV),
                Paso::Esperar => {
                    dashos::hilos::esperar(&self.cambios, visto, 0);
                }
                Paso::Abrir => match Via::pedir(self.servicio, self.secreto) {
                    Ok((via, _)) => return Ok(via),
                    Err(e) => {
                        self.con_vias(|v| {
                            v.total -= 1;
                            v.llena = true;
                        });
                        self.cambio();
                        if e != EMFILE {
                            return Err(e);
                        }
                    }
                },
            }
        }
    }

    /// Devuelve la vía tras una llamada o, si se rompió, la cierra.
    fn dejar(&self, via: Via, vale: bool) {
        let rota = self.con_vias(|v| {
            if vale {
                v.libres.push(via);
                None
            } else {
                v.total -= 1;
                Some(via)
            }
        });
        drop(rota);
        self.cambio();
    }

    /// Una llamada entera por una vía: `antes` deja el argumento en la ventana y `despues` recoge lo que vuelve.
    fn llamada(
        &self,
        (orden, a, b, c): (u32, u32, u64, u64),
        trozos: &mut Vec<u32>,
        antes: impl FnOnce(usize),
        despues: impl FnOnce(usize),
    ) -> Result<i32, isize> {
        let via = self.tomar()?;
        antes(via.ventana);
        let r = mandar(via.canal, orden, a, b, c, &[]).map_err(|_| ()).and_then(|()| via.atender(trozos));
        if r.is_ok() {
            despues(via.ventana);
        }
        self.dejar(via, r.is_ok());
        match r {
            Ok(x) if x < 0 => Err(-(x as isize)),
            Ok(x) => Ok(x),
            Err(()) => Err(EIO),
        }
    }

    /// `ioctl`, con la petición de Linux: 2 bits de sentido (1, el programa da datos; 2, los recibe) y 14 de largo. Sobre
    /// la conexión o, con `objeto`, sobre uno de sus descriptores (un `sync_file`).
    pub(crate) fn ioctl(self: &Arc<Self>, objeto: Option<&Objeto>, peticion: usize, arg: usize) -> Result<usize, isize> {
        let peticion = peticion as u32;
        let (sentido, largo) = (peticion >> 30, (peticion >> 16 & 0x3fff) as usize);
        if peticion >> 8 & 0xff != if objeto.is_some() { b'>' } else { b'd' } as u32 {
            return Err(ENOTTY);
        }
        if largo > 0 && arg < 4096 {
            return Err(EFAULT);
        }
        let (entra, sale) = descriptores(objeto.is_some(), peticion as u8);
        if entra.into_iter().chain(sale).any(|en| en + 4 > largo) {
            return Err(EINVAL);
        }
        // El que toma: el programa da un descriptor suyo, y al servicio va su número allí. Se retiene hasta el final.
        let dado = match entra {
            Some(en) => {
                // SAFETY: cabe en el argumento, que es del programa.
                let fd = unsafe { ((arg + en) as *const i32).read_unaligned() };
                let suyo = crate::ficheros::drm_objeto(fd as usize)?;
                // Uno de otra conexión no lo conoce el servicio en esta.
                if !Arc::ptr_eq(&suyo.gpu, self) {
                    return Err(EINVAL);
                }
                Some((en, fd, suyo))
            }
            None => None,
        };
        let mut nuevo = 0u32;
        let mut trozos = Vec::new();
        let r = self.llamada(
            (if objeto.is_some() { IOCTL_DE } else { IOCTL }, peticion, objeto.map_or(0, |o| o.numero as u64), 0),
            &mut trozos,
            |ventana| {
                // SAFETY: el argumento es del programa y mide lo que dice la petición; la ventana es de esta vía, que no
                // tiene nadie más, y `largo` (14 bits) cabe antes de `COPIAS`.
                unsafe {
                    if sentido & 1 != 0 {
                        core::ptr::copy_nonoverlapping(arg as *const u8, ventana as *mut u8, largo);
                    } else {
                        core::ptr::write_bytes(ventana as *mut u8, 0, largo);
                    }
                    if let Some((en, _, suyo)) = &dado {
                        ((ventana + en) as *mut u32).write_unaligned(suyo.numero);
                    }
                }
            },
            |ventana| {
                // SAFETY: como antes, al revés; `en` cabe en el argumento, comprobado arriba.
                unsafe {
                    if sentido & 2 != 0 {
                        core::ptr::copy_nonoverlapping(ventana as *const u8, arg as *mut u8, largo);
                        if let Some((en, fd, _)) = &dado {
                            ((arg + en) as *mut i32).write_unaligned(*fd);
                        }
                    }
                    if let Some(en) = sale {
                        nuevo = ((ventana + en) as *const u32).read_unaligned();
                    }
                }
            },
        );
        for l in trozos {
            dashos::cerrar(l);
        }
        let r = r? as usize;
        if let Some(en) = sale {
            // El que da: lo que dio el servicio pasa a ser un descriptor del programa. Si no le caben más, se cierra allí.
            let fd = crate::ficheros::nuevo_drm(Arc::new(Objeto { gpu: self.clone(), numero: nuevo }))?;
            // SAFETY: cabe en el argumento, que es del programa.
            unsafe { ((arg + en) as *mut i32).write_unaligned(fd as i32) };
        }
        Ok(r)
    }

    /// `mmap` de un objeto de la GPU: el servicio da las llaves de sus trozos y se proyectan seguidos. La memoria sigue
    /// viva mientras esté proyectada, aunque el programa cierre el objeto o el descriptor.
    pub(crate) fn mmap(&self, dir: usize, largo: usize, escribir: bool, fija: bool, desde: usize) -> Result<usize, isize> {
        let mut trozos = Vec::new();
        let r = self.llamada((MMAP, 0, desde as u64, largo as u64), &mut trozos, |_| {}, |_| {});
        let r = match r {
            Ok(_) if trozos.is_empty() => Err(EINVAL),
            Ok(_) => crate::memoria::poner_llaves(dir, largo, escribir, fija, &trozos),
            Err(e) => Err(e),
        };
        for l in trozos {
            dashos::cerrar(l);
        }
        r
    }
}

/// Lo que da un `ioctl` como descriptor de fichero: un `sync_file` (una señal de la GPU) o un syncobj. Vive en la tabla de
/// su conexión en el servicio, con ese número, y la retiene; al soltarse el último descriptor del programa, se cierra.
pub(crate) struct Objeto {
    pub(crate) gpu: Arc<Aparato>,
    numero: u32,
}

impl Drop for Objeto {
    fn drop(&mut self) {
        // Si la conexión se rompió, el servicio ya lo soltó.
        let _ = self.gpu.llamada((CERRAR, 0, self.numero as u64, 0), &mut Vec::new(), |_| {}, |_| {});
    }
}

/// Dónde llevan un descriptor los `ioctl` del núcleo de DRM (`drm.h`) y los de un `sync_file` (`sync_file.h`), en bytes
/// desde el principio del argumento: el que toman del programa y el que le dan.
fn descriptores(de_objeto: bool, numero: u8) -> (Option<usize>, Option<usize>) {
    match (de_objeto, numero) {
        (false, 0xc1) => (None, Some(8)),    // SYNCOBJ_HANDLE_TO_FD: drm_syncobj_handle.fd
        (false, 0xc2) => (Some(8), None),    // SYNCOBJ_FD_TO_HANDLE
        (true, 3) => (Some(32), Some(36)),   // SYNC_IOC_MERGE: sync_merge_data.fd2 y .fence
        _ => (None, None),
    }
}
