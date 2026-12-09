//! El servidor FUSE de las carpetas compartidas de la caja Linux (todo es una caja, tarea 4; S7: como en ChromeOS, el
//! invitado solo ve las carpetas que el usuario comparte). Lo que hace con cada petición sale de
//! `docs/spec/virtio-fs.md` (sala limpia: escrita por un analista; aquí no se ha leído Linux).
//!
//! El servidor recibe una petición entera (cabecera de 40 bytes y argumentos) y devuelve la respuesta entera (cabecera
//! de 16 bytes y lo que siga), o nada en las que no llevan respuesta (FORGET). No sabe de colas: eso es de
//! `ficheros.rs`. Lo de DashOS va detrás del trait [`Ficheros`], por caminos desde la raíz del montaje: cada camino es
//! una lista de nombres sueltos, sin '/' ni ':', que el lado de DashOS no interpreta.
//!
//! Lo que guarda el servidor:
//! - Los nodos que el invitado conoce (nodeid → padre y nombre), con su cuenta de búsquedas. Un nodeid no se reutiliza
//!   nunca (contador de 64 bits) y la generación es siempre 0. El ino que ve el invitado es el nodeid.
//! - Los abiertos (fh → nodo y asa de DashOS; en un cajón, la foto del listado que usa READDIR).
//!
//! Un mismo objeto por dos nombres ("Foo" y "foo" en una carpeta que no distingue mayúsculas) es un solo nodo: los hijos
//! de cada cajón se guardan por su clave ([`Ficheros::clave`]). Las ausencias no se recuerdan (ENOENT, nunca nodeid 0).
//!
//! Hostil (spec §5): toda longitud se comprueba antes de leer; los nombres tienen que acabar en 0 dentro de la
//! petición, ser UTF-8 y no llevar '/' ni ':'; "." y ".." no se aceptan; nodeid y fh se buscan en tablas (ESTALE,
//! EBADF); hay topes de nodos, abiertos y fotos; ninguna lectura reserva más de `MAX_LEER`.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

/// errno de Linux (spec §6.5), en positivo. En la respuesta van en negativo.
pub mod errno {
    pub const EPERM: i32 = 1;
    pub const ENOENT: i32 = 2;
    pub const EIO: i32 = 5;
    pub const EBADF: i32 = 9;
    pub const ENOMEM: i32 = 12;
    pub const EACCES: i32 = 13;
    pub const EBUSY: i32 = 16;
    pub const EEXIST: i32 = 17;
    pub const EXDEV: i32 = 18;
    pub const ENOTDIR: i32 = 20;
    pub const EISDIR: i32 = 21;
    pub const EINVAL: i32 = 22;
    pub const ENFILE: i32 = 23;
    pub const ENOTTY: i32 = 25;
    pub const EFBIG: i32 = 27;
    pub const ENOSPC: i32 = 28;
    pub const EROFS: i32 = 30;
    pub const ENAMETOOLONG: i32 = 36;
    pub const ENOSYS: i32 = 38;
    pub const ENOTEMPTY: i32 = 39;
    pub const EPROTO: i32 = 71;
    pub const EOVERFLOW: i32 = 75;
    pub const ESTALE: i32 = 116;
}
use errno::*;

/// Códigos de operación (spec §6.1).
pub mod op {
    pub const LOOKUP: u32 = 1;
    pub const FORGET: u32 = 2;
    pub const GETATTR: u32 = 3;
    pub const SETATTR: u32 = 4;
    pub const READLINK: u32 = 5;
    pub const SYMLINK: u32 = 6;
    pub const MKNOD: u32 = 8;
    pub const MKDIR: u32 = 9;
    pub const UNLINK: u32 = 10;
    pub const RMDIR: u32 = 11;
    pub const RENAME: u32 = 12;
    pub const LINK: u32 = 13;
    pub const OPEN: u32 = 14;
    pub const READ: u32 = 15;
    pub const WRITE: u32 = 16;
    pub const STATFS: u32 = 17;
    pub const RELEASE: u32 = 18;
    pub const FSYNC: u32 = 20;
    pub const FLUSH: u32 = 25;
    pub const INIT: u32 = 26;
    pub const OPENDIR: u32 = 27;
    pub const READDIR: u32 = 28;
    pub const RELEASEDIR: u32 = 29;
    pub const FSYNCDIR: u32 = 30;
    pub const ACCESS: u32 = 34;
    pub const CREATE: u32 = 35;
    pub const INTERRUPT: u32 = 36;
    pub const DESTROY: u32 = 38;
    pub const IOCTL: u32 = 39;
    pub const BATCH_FORGET: u32 = 42;
    pub const READDIRPLUS: u32 = 44;
    pub const RENAME2: u32 = 45;
    pub const SYNCFS: u32 = 50;
    /// El `opcode` de una INIT de un invitado big-endian, leído en little-endian.
    pub const INIT_BSWAP: u32 = 436_207_616;
}

pub const CAB_ENTRADA: usize = 40;
pub const CAB_SALIDA: usize = 16;
/// Lo más que trae un WRITE y lo más que devuelve un READ o un READDIR (32 páginas, spec §3.1).
pub const MAX_WRITE: usize = 131_072;
pub const MAX_PAGINAS: u16 = 32;
pub const MAX_LEER: usize = MAX_PAGINAS as usize * 4096;
/// Lo más que mide una petición que se atiende: un WRITE entero con sus cabeceras, y holgura.
pub const MAX_PETICION: usize = MAX_WRITE + 4096;
/// Banderas de INIT que se aceptan (si el invitado las ofrece): ASYNC_READ, BIG_WRITES, AUTO_INVAL_DATA y MAX_PAGES.
pub const BANDERAS_INIT: u32 = 0x0040_1021;
/// Cuánto puede recordar el invitado nombres y atributos (spec §3.18): lo que tarda, como mucho, en ver un cambio
/// hecho desde DashOS.
pub const VALIDEZ_S: u64 = 1;
/// Topes contra un invitado que busca sin olvidar o abre sin cerrar (spec §5.4).
pub const MAX_NODOS: usize = 1 << 20;
pub const MAX_ABIERTOS: usize = 65_536;
pub const MAX_FOTO: usize = 65_536;

const S_IFDIR: u32 = 0o040_000;
const S_IFREG: u32 = 0o100_000;
const S_IFMT: u32 = 0o170_000;
const DT_DIR: u32 = 4;
const DT_REG: u32 = 8;
const O_EXCL: u32 = 0o200;
const O_TRUNC: u32 = 0o1000;
const FATTR_MODE: u32 = 1 << 0;
const FATTR_UID: u32 = 1 << 1;
const FATTR_GID: u32 = 1 << 2;
const FATTR_SIZE: u32 = 1 << 3;
const FATTR_MTIME: u32 = 1 << 5;
const FATTR_MTIME_NOW: u32 = 1 << 8;
const RENAME_NOREPLACE: u32 = 1;
const FUSE_ROOT_ID: u64 = 1;
const TAM_MAXIMO: u64 = i64::MAX as u64;

/// Lo que el servidor necesita saber de un objeto de DashOS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Atributos {
    pub cajon: bool,
    pub tam: u64,
    /// Última modificación, en segundos desde 1970 y nanosegundos.
    pub mtime: u64,
    pub mtime_ns: u32,
    /// Permisos (0o777; lo demás se ignora).
    pub modo: u32,
}

/// Una entrada de un cajón.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entrada {
    pub nombre: String,
    pub cajon: bool,
}

/// El lado de DashOS: las carpetas compartidas. Los caminos son desde la raíz del montaje (vacío: la raíz). Los
/// errores, errno de Linux en positivo.
pub trait Ficheros {
    fn atributos(&mut self, camino: &[&str]) -> Result<Atributos, i32>;
    fn listar(&mut self, camino: &[&str]) -> Result<Vec<Entrada>, i32>;
    /// Abre un fichero; devuelve su asa.
    fn abrir(&mut self, camino: &[&str], escribir: bool) -> Result<u64, i32>;
    fn leer(&mut self, asa: u64, desde: u64, buf: &mut [u8]) -> Result<usize, i32>;
    fn escribir(&mut self, asa: u64, desde: u64, datos: &[u8]) -> Result<usize, i32>;
    fn cerrar(&mut self, asa: u64);
    /// Que todo lo escrito esté en el disco.
    fn vaciar(&mut self) -> Result<(), i32>;
    /// Crea `nombre` (fichero o cajón) en el cajón `dir`, con esos permisos. Si ya existe, EEXIST.
    fn crear(&mut self, dir: &[&str], nombre: &str, cajon: bool, modo: u32) -> Result<Atributos, i32>;
    /// Borra un fichero o un cajón vacío (ENOTEMPTY si no lo está).
    fn borrar(&mut self, dir: &[&str], nombre: &str) -> Result<(), i32>;
    /// Mueve `viejo` del cajón `dir` a `nuevo` en `dir2`. No pisa: si `nuevo` existe, EEXIST.
    fn renombrar(&mut self, dir: &[&str], viejo: &str, dir2: &[&str], nuevo: &str) -> Result<(), i32>;
    fn recortar(&mut self, camino: &[&str], tam: u64) -> Result<(), i32>;
    /// Cambia la fecha de modificación; `None`, la hora de ahora.
    fn fechar(&mut self, camino: &[&str], cuando: Option<(u64, u32)>) -> Result<(), i32>;
    fn proteger(&mut self, camino: &[&str], modo: u32) -> Result<(), i32>;
    /// Tamaño total, libre y tamaño de bloque, en bytes.
    fn info(&mut self) -> Result<(u64, u64, u32), i32>;
    /// La clave con que se comparan nombres en un mismo cajón (sin distinguir mayúsculas, de serie).
    fn clave(&self, nombre: &str) -> String {
        nombre.to_lowercase()
    }
    /// El nombre más largo que se puede guardar, en bytes.
    fn nombre_max(&self) -> usize {
        255
    }
    /// El dueño (usuario y grupo) de todo lo que se ve en el invitado, si ya se sabe: puede cambiar mientras el invitado
    /// corre (la caja Linux sabe de quién es cuando entra su persona). `None`: el que se dio al crear el servidor.
    fn dueno(&self) -> Option<(u32, u32)> {
        None
    }
}

struct Nodo {
    /// 0: ya no está en ningún cajón (se borró, o lo pisó otro): solo vale por sus abiertos.
    padre: u64,
    nombre: String,
    clave: String,
    cajon: bool,
    cuenta: u64,
    abiertos: u32,
    hijos: u32,
}

struct Abierto {
    nodo: u64,
    asa: Option<u64>,
    escribir: bool,
    /// En un cajón: (nombre, ino, tipo) de cada entrada, "." y ".." las primeras.
    foto: Vec<(String, u64, u32)>,
}

type Respuesta = Result<Vec<u8>, i32>;

pub struct Servidor {
    fs: Box<dyn Ficheros>,
    uid: u32,
    gid: u32,
    iniciado: bool,
    nodos: BTreeMap<u64, Nodo>,
    hijos: BTreeMap<(u64, String), u64>,
    siguiente_nodo: u64,
    abiertos: BTreeMap<u64, Abierto>,
    siguiente_fh: u64,
}

fn u32_en(d: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?))
}
fn u64_en(d: &[u8], i: usize) -> Option<u64> {
    Some(u64::from_le_bytes(d.get(i..i + 8)?.try_into().ok()?))
}

/// Los argumentos fijos de una operación: los `n` primeros bytes, o EINVAL si no llegan.
fn fijo(args: &[u8], n: usize) -> Result<&[u8], i32> {
    args.get(..n).ok_or(EINVAL)
}

/// Un nombre terminado en 0 desde `desde`; devuelve el nombre y dónde sigue lo siguiente.
fn nombre_en(args: &[u8], desde: usize) -> Result<(&str, usize), i32> {
    let resto = args.get(desde..).ok_or(EINVAL)?;
    let fin = resto.iter().position(|&b| b == 0).ok_or(EINVAL)?;
    let s = core::str::from_utf8(&resto[..fin]).map_err(|_| EINVAL)?;
    Ok((s, desde + fin + 1))
}

/// Un hash para el ino de las entradas de un listado que el invitado aún no conoce (en lo alto, lejos de los nodeid).
fn ino_falso(dir: u64, clave: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ dir;
    for b in clave.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h | 1 << 62
}

impl Servidor {
    /// `uid` y `gid`: el usuario de la caja en el invitado, dueño de todo lo que se ve.
    pub fn nuevo(fs: Box<dyn Ficheros>, uid: u32, gid: u32) -> Self {
        let mut s = Self {
            fs,
            uid,
            gid,
            iniciado: false,
            nodos: BTreeMap::new(),
            hijos: BTreeMap::new(),
            siguiente_nodo: 2,
            abiertos: BTreeMap::new(),
            siguiente_fh: 1,
        };
        s.poner_raiz();
        s
    }

    fn poner_raiz(&mut self) {
        let raiz = Nodo { padre: 0, nombre: String::new(), clave: String::new(), cajon: true, cuenta: 1, abiertos: 0, hijos: 0 };
        self.nodos.insert(FUSE_ROOT_ID, raiz);
    }

    /// Cuántos nodos y abiertos guarda (para las pruebas de los topes y de olvidar).
    pub fn vivos(&self) -> (usize, usize) {
        (self.nodos.len(), self.abiertos.len())
    }

    /// Fin de la sesión (DESTROY, INIT de nuevo o reinicio del aparato): cierra lo abierto y olvida todo.
    pub fn reiniciar(&mut self) {
        for a in core::mem::take(&mut self.abiertos).into_values() {
            if let Some(asa) = a.asa {
                self.fs.cerrar(asa);
            }
        }
        self.nodos.clear();
        self.hijos.clear();
        self.poner_raiz();
        self.iniciado = false;
    }

    /// Atiende una petición. `cabe`: los bytes que se pueden escribir en la respuesta. `None`: sin respuesta (FORGET,
    /// INTERRUPT, o una petición a la que no se puede contestar).
    pub fn atender(&mut self, pet: &[u8], cabe: usize) -> Option<Vec<u8>> {
        let unique = u64_en(pet, 8).unwrap_or(0);
        let error = |e: i32| (cabe >= CAB_SALIDA).then(|| Self::respuesta(unique, Err(e)));
        if pet.len() < CAB_ENTRADA {
            return error(EINVAL);
        }
        let len = u32_en(pet, 0)? as usize;
        let opcode = u32_en(pet, 4)?;
        let nodeid = u64_en(pet, 16)?;
        let extlen = u16::from_le_bytes([pet[36], pet[37]]);
        if !(CAB_ENTRADA..=pet.len()).contains(&len) {
            return error(EINVAL);
        }
        let args = &pet[CAB_ENTRADA..len];
        match opcode {
            op::FORGET => {
                if let Some(n) = u64_en(args, 0) {
                    self.olvidar(nodeid, n);
                }
                return None;
            }
            op::BATCH_FORGET => {
                let cuantos = u32_en(args, 0).unwrap_or(0) as usize;
                for i in 0..cuantos.min(args.len().saturating_sub(8) / 16) {
                    if let (Some(id), Some(n)) = (u64_en(args, 8 + 16 * i), u64_en(args, 16 + 16 * i)) {
                        self.olvidar(id, n);
                    }
                }
                return None;
            }
            op::INTERRUPT | op::INIT_BSWAP => return None,
            _ => {}
        }
        if cabe < CAB_SALIDA {
            return None;
        }
        if extlen != 0 {
            return error(EINVAL);
        }
        if !self.iniciado && opcode != op::INIT {
            return error(EIO);
        }
        let hueco = cabe - CAB_SALIDA;
        let r = self.operacion(opcode, nodeid, args, hueco);
        // Las de tamaño fijo que no caben: EINVAL (las de tamaño variable ya se recortan a `hueco`).
        let r = match r {
            Ok(cuerpo) if cuerpo.len() > hueco => Err(EINVAL),
            otro => otro,
        };
        Some(Self::respuesta(unique, r))
    }

    fn respuesta(unique: u64, r: Respuesta) -> Vec<u8> {
        let (error, cuerpo) = match r {
            Ok(c) => (0i32, c),
            Err(e) => (-e.clamp(1, 511), Vec::new()),
        };
        let mut v = Vec::with_capacity(CAB_SALIDA + cuerpo.len());
        v.extend_from_slice(&((CAB_SALIDA + cuerpo.len()) as u32).to_le_bytes());
        v.extend_from_slice(&error.to_le_bytes());
        v.extend_from_slice(&unique.to_le_bytes());
        v.extend_from_slice(&cuerpo);
        v
    }

    fn operacion(&mut self, opcode: u32, nodeid: u64, args: &[u8], hueco: usize) -> Respuesta {
        match opcode {
            op::INIT => self.init(args, hueco),
            op::DESTROY => {
                self.reiniciar();
                Ok(Vec::new())
            }
            op::LOOKUP => self.lookup(nodeid, args),
            op::GETATTR => self.getattr(nodeid),
            op::SETATTR => self.setattr(nodeid, args),
            op::OPEN => self.open(nodeid, args),
            op::OPENDIR => self.opendir(nodeid),
            op::READ => self.read(nodeid, args, hueco),
            op::WRITE => self.write(nodeid, args),
            op::READDIR => self.readdir(nodeid, args, hueco),
            op::RELEASE | op::RELEASEDIR => self.release(nodeid, args, opcode == op::RELEASEDIR),
            op::FLUSH => {
                let fh = u64_en(fijo(args, 24)?, 0).ok_or(EINVAL)?;
                self.abierto(fh, nodeid, false)?;
                Ok(Vec::new())
            }
            op::FSYNC | op::FSYNCDIR => {
                fijo(args, 16)?;
                self.fs.vaciar().map(|_| Vec::new())
            }
            op::SYNCFS => self.fs.vaciar().map(|_| Vec::new()),
            op::STATFS => self.statfs(),
            op::CREATE => self.create(nodeid, args),
            op::MKNOD => self.mknod(nodeid, args),
            op::MKDIR => self.mkdir(nodeid, args),
            op::UNLINK | op::RMDIR => self.unlink(nodeid, args, opcode == op::RMDIR),
            op::RENAME => {
                let newdir = u64_en(fijo(args, 8)?, 0).ok_or(EINVAL)?;
                self.rename(nodeid, newdir, 0, args, 8)
            }
            op::RENAME2 => {
                let f = fijo(args, 16)?;
                let (newdir, banderas) = (u64_en(f, 0).ok_or(EINVAL)?, u32_en(f, 8).ok_or(EINVAL)?);
                self.rename(nodeid, newdir, banderas, args, 16)
            }
            op::READLINK => Err(EINVAL),
            op::SYMLINK | op::LINK => Err(EPERM),
            op::IOCTL => Err(ENOTTY),
            // ACCESS: el invitado comprueba los permisos él (`default_permissions`); con ENOSYS deja de preguntar.
            // READDIRPLUS no llega sin FUSE_DO_READDIRPLUS.
            _ => Err(ENOSYS),
        }
    }

    // --- Nodos ---

    fn nodo(&self, id: u64) -> Result<&Nodo, i32> {
        if id == 0 {
            return Err(EINVAL);
        }
        self.nodos.get(&id).ok_or(ESTALE)
    }

    /// El camino de un nodo desde la raíz. ESTALE si no se conoce o ya no está en ningún cajón.
    fn camino(&self, id: u64) -> Result<Vec<String>, i32> {
        let mut partes = Vec::new();
        let mut i = id;
        while i != FUSE_ROOT_ID {
            let n = self.nodo(i)?;
            if n.padre == 0 || partes.len() > 4096 {
                return Err(ESTALE);
            }
            partes.push(n.nombre.clone());
            i = n.padre;
        }
        partes.reverse();
        Ok(partes)
    }

    fn cajon(&self, id: u64) -> Result<Vec<String>, i32> {
        if !self.nodo(id)?.cajon {
            return Err(ENOTDIR);
        }
        self.camino(id)
    }

    /// El nodo de `nombre` en el cajón `dir` (uno más en su cuenta): el que ya hubiera con su clave, o uno nuevo.
    fn entrar(&mut self, dir: u64, nombre: &str, cajon: bool) -> Result<u64, i32> {
        let clave = self.fs.clave(nombre);
        if let Some(&id) = self.hijos.get(&(dir, clave.clone())) {
            let n = self.nodos.get_mut(&id).ok_or(EIO)?;
            if n.cajon == cajon {
                n.cuenta += 1;
                n.nombre = nombre.to_string();
                return Ok(id);
            }
            // Cambió de tipo en DashOS: un nodo nuevo (spec §3.0).
            self.desenlazar(id);
        }
        if self.nodos.len() >= MAX_NODOS {
            return Err(ENFILE);
        }
        let id = self.siguiente_nodo;
        self.siguiente_nodo += 1;
        self.nodos.insert(id, Nodo { padre: dir, nombre: nombre.to_string(), clave: clave.clone(), cajon, cuenta: 1, abiertos: 0, hijos: 0 });
        self.hijos.insert((dir, clave), id);
        if let Some(p) = self.nodos.get_mut(&dir) {
            p.hijos += 1;
        }
        Ok(id)
    }

    /// Saca un nodo de su cajón (se borró o lo pisó otro). Sigue vivo mientras el invitado lo conozca o lo tenga
    /// abierto, pero ya no tiene camino.
    fn desenlazar(&mut self, id: u64) {
        let Some(n) = self.nodos.get_mut(&id) else { return };
        let (padre, clave) = (n.padre, core::mem::take(&mut n.clave));
        n.padre = 0;
        if padre != 0 {
            self.hijos.remove(&(padre, clave));
            if let Some(p) = self.nodos.get_mut(&padre) {
                p.hijos -= 1;
            }
            self.recoger(padre);
        }
        self.recoger(id);
    }

    /// Suelta los nodos que ya nadie usa, de `id` hacia arriba.
    fn recoger(&mut self, mut id: u64) {
        while id != FUSE_ROOT_ID {
            let Some(n) = self.nodos.get(&id) else { return };
            if n.cuenta != 0 || n.abiertos != 0 || n.hijos != 0 {
                return;
            }
            let n = self.nodos.remove(&id).unwrap();
            if n.padre == 0 {
                return;
            }
            self.hijos.remove(&(n.padre, n.clave));
            match self.nodos.get_mut(&n.padre) {
                Some(p) => p.hijos -= 1,
                None => return,
            }
            id = n.padre;
        }
    }

    fn olvidar(&mut self, id: u64, n: u64) {
        if id == FUSE_ROOT_ID {
            return;
        }
        if let Some(nodo) = self.nodos.get_mut(&id) {
            nodo.cuenta = nodo.cuenta.saturating_sub(n);
            self.recoger(id);
        }
    }

    /// El dueño de todo lo que se ve: el que diga `Ficheros::dueno`, o el del principio.
    fn dueno(&self) -> (u32, u32) {
        self.fs.dueno().unwrap_or((self.uid, self.gid))
    }

    // --- Respuestas ---

    fn attr(&self, id: u64, a: &Atributos) -> [u8; 88] {
        let mut d = [0u8; 88];
        let tipo = if a.cajon { S_IFDIR } else { S_IFREG };
        let tam = a.tam.min(TAM_MAXIMO);
        d[0..8].copy_from_slice(&id.to_le_bytes());
        d[8..16].copy_from_slice(&tam.to_le_bytes());
        d[16..24].copy_from_slice(&tam.div_ceil(512).to_le_bytes());
        for t in [24, 32, 40] {
            d[t..t + 8].copy_from_slice(&a.mtime.to_le_bytes());
        }
        let ns = a.mtime_ns.min(999_999_999);
        for t in [48, 52, 56] {
            d[t..t + 4].copy_from_slice(&ns.to_le_bytes());
        }
        d[60..64].copy_from_slice(&(tipo | (a.modo & 0o777)).to_le_bytes());
        d[64..68].copy_from_slice(&(if a.cajon { 2u32 } else { 1 }).to_le_bytes());
        let (uid, gid) = self.dueno();
        d[68..72].copy_from_slice(&uid.to_le_bytes());
        d[72..76].copy_from_slice(&gid.to_le_bytes());
        d[80..84].copy_from_slice(&4096u32.to_le_bytes());
        d
    }

    fn attr_out(&self, id: u64, a: &Atributos) -> Vec<u8> {
        let mut v = vec![0u8; 16];
        v[0..8].copy_from_slice(&VALIDEZ_S.to_le_bytes());
        v.extend_from_slice(&self.attr(id, a));
        v
    }

    fn entry_out(&self, id: u64, a: &Atributos) -> Vec<u8> {
        let mut v = vec![0u8; 40];
        v[0..8].copy_from_slice(&id.to_le_bytes());
        v[16..24].copy_from_slice(&VALIDEZ_S.to_le_bytes());
        v[24..32].copy_from_slice(&VALIDEZ_S.to_le_bytes());
        v.extend_from_slice(&self.attr(id, a));
        v
    }

    fn open_out(fh: u64) -> [u8; 16] {
        let mut v = [0u8; 16];
        v[0..8].copy_from_slice(&fh.to_le_bytes());
        v
    }

    // --- Nombres ---

    /// Un nombre para crear, borrar o renombrar (spec §5.2).
    fn valido(&self, n: &str) -> Result<(), i32> {
        if n.is_empty() || n == "." || n == ".." || n.contains(['/', ':']) {
            return Err(EINVAL);
        }
        if n.len() > self.fs.nombre_max() {
            return Err(ENAMETOOLONG);
        }
        Ok(())
    }

    fn con<'a>(camino: &'a [String], mas: &'a str) -> Vec<&'a str> {
        let mut v: Vec<&str> = camino.iter().map(String::as_str).collect();
        v.push(mas);
        v
    }

    fn refs(camino: &[String]) -> Vec<&str> {
        camino.iter().map(String::as_str).collect()
    }

    // --- Operaciones ---

    fn init(&mut self, args: &[u8], hueco: usize) -> Respuesta {
        let f = fijo(args, 16)?;
        let (major, minor, readahead, banderas) = (u32_en(f, 0).unwrap(), u32_en(f, 4).unwrap(), u32_en(f, 8).unwrap(), u32_en(f, 12).unwrap());
        if major != 7 || minor < 23 {
            return Err(EPROTO);
        }
        if self.iniciado {
            self.reiniciar();
        }
        self.iniciado = true;
        let mut v = vec![0u8; 64];
        v[0..4].copy_from_slice(&7u32.to_le_bytes());
        v[4..8].copy_from_slice(&minor.min(36).to_le_bytes());
        v[8..12].copy_from_slice(&readahead.min(131_072).to_le_bytes());
        v[12..16].copy_from_slice(&(banderas & BANDERAS_INIT).to_le_bytes());
        v[20..24].copy_from_slice(&(MAX_WRITE as u32).to_le_bytes());
        v[24..28].copy_from_slice(&1u32.to_le_bytes());
        v[28..30].copy_from_slice(&MAX_PAGINAS.to_le_bytes());
        v.truncate(hueco.min(64));
        Ok(v)
    }

    fn lookup(&mut self, dir: u64, args: &[u8]) -> Respuesta {
        let camino = self.cajon(dir)?;
        let (nombre, _) = nombre_en(args, 0)?;
        if nombre.is_empty() || nombre == "." || nombre == ".." || nombre.contains(['/', ':']) {
            return Err(ENOENT);
        }
        if nombre.len() > self.fs.nombre_max() {
            return Err(ENAMETOOLONG);
        }
        let a = self.fs.atributos(&Self::con(&camino, nombre))?;
        let id = self.entrar(dir, nombre, a.cajon)?;
        Ok(self.entry_out(id, &a))
    }

    fn getattr(&mut self, id: u64) -> Respuesta {
        let camino = self.camino(id)?;
        let a = self.fs.atributos(&Self::refs(&camino))?;
        if a.cajon != self.nodo(id)?.cajon {
            self.desenlazar(id);
            return Err(ESTALE);
        }
        Ok(self.attr_out(id, &a))
    }

    fn setattr(&mut self, id: u64, args: &[u8]) -> Respuesta {
        let f = fijo(args, 88)?;
        let valid = u32_en(f, 0).unwrap();
        let camino = self.camino(id)?;
        let c = Self::refs(&camino);
        let cajon = self.nodo(id)?.cajon;
        let (uid, gid) = self.dueno();
        if valid & FATTR_UID != 0 && u32_en(f, 76).unwrap() != uid {
            return Err(EPERM);
        }
        if valid & FATTR_GID != 0 && u32_en(f, 80).unwrap() != gid {
            return Err(EPERM);
        }
        if valid & FATTR_MODE != 0 {
            self.fs.proteger(&c, u32_en(f, 68).unwrap() & 0o777)?;
        }
        if valid & FATTR_SIZE != 0 {
            let tam = u64_en(f, 16).unwrap();
            if cajon {
                return Err(EISDIR);
            }
            if tam > TAM_MAXIMO {
                return Err(EFBIG);
            }
            self.fs.recortar(&c, tam)?;
        }
        if valid & FATTR_MTIME != 0 {
            let cuando = if valid & FATTR_MTIME_NOW != 0 { None } else { Some((u64_en(f, 40).unwrap(), u32_en(f, 60).unwrap().min(999_999_999))) };
            self.fs.fechar(&c, cuando)?;
        }
        // atime y ctime: DashOS no los guarda (se presentan como mtime).
        let a = self.fs.atributos(&c)?;
        Ok(self.attr_out(id, &a))
    }

    /// Un abierto de ese nodo (si `nodo` no es 0) y del tipo pedido.
    fn abierto(&self, fh: u64, nodo: u64, cajon: bool) -> Result<&Abierto, i32> {
        let a = self.abiertos.get(&fh).ok_or(EBADF)?;
        if (nodo != 0 && a.nodo != nodo) || a.asa.is_some() == cajon {
            return Err(EBADF);
        }
        Ok(a)
    }

    fn nuevo_abierto(&mut self, nodo: u64, asa: Option<u64>, escribir: bool, foto: Vec<(String, u64, u32)>) -> u64 {
        let fh = self.siguiente_fh;
        self.siguiente_fh += 1;
        self.abiertos.insert(fh, Abierto { nodo, asa, escribir, foto });
        if let Some(n) = self.nodos.get_mut(&nodo) {
            n.abiertos += 1;
        }
        fh
    }

    fn abrir_fichero(&mut self, id: u64, camino: &[String], flags: u32) -> Result<u64, i32> {
        if self.abiertos.len() >= MAX_ABIERTOS {
            return Err(ENFILE);
        }
        let escribir = flags & 3 != 0;
        let asa = self.fs.abrir(&Self::refs(camino), escribir)?;
        Ok(self.nuevo_abierto(id, Some(asa), escribir, Vec::new()))
    }

    fn open(&mut self, id: u64, args: &[u8]) -> Respuesta {
        let flags = u32_en(fijo(args, 8)?, 0).unwrap();
        if self.nodo(id)?.cajon {
            return Err(EISDIR);
        }
        let camino = self.camino(id)?;
        let fh = self.abrir_fichero(id, &camino, flags)?;
        Ok(Self::open_out(fh).to_vec())
    }

    fn opendir(&mut self, id: u64) -> Respuesta {
        let camino = self.cajon(id)?;
        if self.abiertos.len() >= MAX_ABIERTOS {
            return Err(ENFILE);
        }
        let lista = self.fs.listar(&Self::refs(&camino))?;
        let padre = match self.nodo(id)?.padre {
            0 => FUSE_ROOT_ID,
            p => p,
        };
        let mut foto = vec![(".".to_string(), id, DT_DIR), ("..".to_string(), padre, DT_DIR)];
        let max = self.fs.nombre_max().min(255);
        for e in lista {
            if foto.len() >= MAX_FOTO {
                break;
            }
            // Lo que el invitado no puede representar se salta (spec §3.10).
            if e.nombre.is_empty() || e.nombre == "." || e.nombre == ".." || e.nombre.contains('/') || e.nombre.len() > max {
                continue;
            }
            let clave = self.fs.clave(&e.nombre);
            let ino = self.hijos.get(&(id, clave.clone())).copied().unwrap_or_else(|| ino_falso(id, &clave));
            foto.push((e.nombre, ino, if e.cajon { DT_DIR } else { DT_REG }));
        }
        let fh = self.nuevo_abierto(id, None, false, foto);
        Ok(Self::open_out(fh).to_vec())
    }

    fn readdir(&mut self, id: u64, args: &[u8], hueco: usize) -> Respuesta {
        let f = fijo(args, 40)?;
        let (fh, desde, cuanto) = (u64_en(f, 0).unwrap(), u64_en(f, 8).unwrap(), u32_en(f, 16).unwrap() as usize);
        let a = self.abierto(fh, id, true)?;
        let limite = cuanto.min(MAX_LEER).min(hueco);
        let mut v = Vec::new();
        let inicio = usize::try_from(desde).unwrap_or(usize::MAX);
        for (k, (nombre, ino, tipo)) in a.foto.iter().enumerate().skip(inicio) {
            let largo = (24 + nombre.len()).next_multiple_of(8);
            if v.len() + largo > limite {
                if v.is_empty() {
                    return Err(EINVAL);
                }
                break;
            }
            v.extend_from_slice(&ino.to_le_bytes());
            v.extend_from_slice(&(k as u64 + 1).to_le_bytes());
            v.extend_from_slice(&(nombre.len() as u32).to_le_bytes());
            v.extend_from_slice(&tipo.to_le_bytes());
            v.extend_from_slice(nombre.as_bytes());
            v.resize(v.len().next_multiple_of(8), 0);
        }
        Ok(v)
    }

    fn read(&mut self, id: u64, args: &[u8], hueco: usize) -> Respuesta {
        let f = fijo(args, 40)?;
        let (fh, desde, cuanto) = (u64_en(f, 0).unwrap(), u64_en(f, 8).unwrap(), u32_en(f, 16).unwrap() as usize);
        let asa = self.abierto(fh, id, false)?.asa.unwrap();
        let cuanto = cuanto.min(MAX_LEER).min(hueco);
        if desde.checked_add(cuanto as u64).is_none_or(|fin| fin > TAM_MAXIMO) {
            return Err(EINVAL);
        }
        let mut v = vec![0u8; cuanto];
        let mut hecho = 0;
        // Una lectura corta es el fin del fichero (spec §3.8): se lee hasta llenar o hasta que no haya más.
        while hecho < cuanto {
            let n = self.fs.leer(asa, desde + hecho as u64, &mut v[hecho..])?;
            if n == 0 {
                break;
            }
            hecho += n.min(cuanto - hecho);
        }
        v.truncate(hecho);
        Ok(v)
    }

    fn write(&mut self, id: u64, args: &[u8]) -> Respuesta {
        let f = fijo(args, 40)?;
        let (fh, desde, cuanto) = (u64_en(f, 0).unwrap(), u64_en(f, 8).unwrap(), u32_en(f, 16).unwrap() as usize);
        let datos = &args[40..];
        if cuanto != datos.len() || cuanto > MAX_WRITE {
            return Err(EINVAL);
        }
        let a = self.abierto(fh, id, false)?;
        if !a.escribir {
            return Err(EBADF);
        }
        let asa = a.asa.unwrap();
        if desde.checked_add(cuanto as u64).is_none_or(|fin| fin > TAM_MAXIMO) {
            return Err(EFBIG);
        }
        let mut hecho = 0;
        while hecho < cuanto {
            let n = self.fs.escribir(asa, desde + hecho as u64, &datos[hecho..])?;
            if n == 0 {
                break;
            }
            hecho += n.min(cuanto - hecho);
        }
        if hecho == 0 && cuanto != 0 {
            return Err(ENOSPC);
        }
        let mut v = vec![0u8; 8];
        v[0..4].copy_from_slice(&(hecho as u32).to_le_bytes());
        Ok(v)
    }

    fn release(&mut self, id: u64, args: &[u8], cajon: bool) -> Respuesta {
        let fh = u64_en(fijo(args, 24)?, 0).unwrap();
        self.abierto(fh, id, cajon)?;
        let a = self.abiertos.remove(&fh).unwrap();
        if let Some(asa) = a.asa {
            self.fs.cerrar(asa);
        }
        if let Some(n) = self.nodos.get_mut(&a.nodo) {
            n.abiertos -= 1;
        }
        self.recoger(a.nodo);
        Ok(Vec::new())
    }

    fn statfs(&mut self) -> Respuesta {
        let (total, libre, _) = self.fs.info()?;
        let mut v = vec![0u8; 80];
        v[0..8].copy_from_slice(&(total / 4096).to_le_bytes());
        v[8..16].copy_from_slice(&(libre / 4096).to_le_bytes());
        v[16..24].copy_from_slice(&(libre / 4096).to_le_bytes());
        v[40..44].copy_from_slice(&4096u32.to_le_bytes());
        v[44..48].copy_from_slice(&(self.fs.nombre_max().min(255) as u32).to_le_bytes());
        v[48..52].copy_from_slice(&4096u32.to_le_bytes());
        Ok(v)
    }

    /// Lo que hay en `nombre` del cajón (`None` si no existe).
    fn mirar(&mut self, camino: &[String], nombre: &str) -> Result<Option<Atributos>, i32> {
        match self.fs.atributos(&Self::con(camino, nombre)) {
            Ok(a) => Ok(Some(a)),
            Err(ENOENT) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn create(&mut self, dir: u64, args: &[u8]) -> Respuesta {
        let f = fijo(args, 16)?;
        let (flags, modo) = (u32_en(f, 0).unwrap(), u32_en(f, 4).unwrap());
        let (nombre, _) = nombre_en(args, 16)?;
        let camino = self.cajon(dir)?;
        self.valido(nombre)?;
        let a = match self.mirar(&camino, nombre)? {
            Some(_) if flags & O_EXCL != 0 => return Err(EEXIST),
            Some(a) if a.cajon => return Err(EISDIR),
            Some(a) => {
                if flags & O_TRUNC != 0 && a.tam != 0 {
                    self.fs.recortar(&Self::con(&camino, nombre), 0)?;
                    Atributos { tam: 0, ..a }
                } else {
                    a
                }
            }
            None => self.fs.crear(&Self::refs(&camino), nombre, false, modo & 0o777)?,
        };
        let id = self.entrar(dir, nombre, false)?;
        let mut cam = camino.clone();
        cam.push(nombre.to_string());
        match self.abrir_fichero(id, &cam, flags) {
            Ok(fh) => {
                let mut v = self.entry_out(id, &a);
                v.extend_from_slice(&Self::open_out(fh));
                Ok(v)
            }
            Err(e) => {
                self.olvidar(id, 1);
                Err(e)
            }
        }
    }

    fn mknod(&mut self, dir: u64, args: &[u8]) -> Respuesta {
        let modo = u32_en(fijo(args, 16)?, 0).unwrap();
        let (nombre, _) = nombre_en(args, 16)?;
        if modo & S_IFMT != S_IFREG {
            return Err(EPERM);
        }
        self.nuevo_en(dir, nombre, false, modo)
    }

    fn mkdir(&mut self, dir: u64, args: &[u8]) -> Respuesta {
        let modo = u32_en(fijo(args, 8)?, 0).unwrap();
        let (nombre, _) = nombre_en(args, 8)?;
        self.nuevo_en(dir, nombre, true, modo)
    }

    fn nuevo_en(&mut self, dir: u64, nombre: &str, cajon: bool, modo: u32) -> Respuesta {
        let camino = self.cajon(dir)?;
        self.valido(nombre)?;
        if self.mirar(&camino, nombre)?.is_some() {
            return Err(EEXIST);
        }
        let a = self.fs.crear(&Self::refs(&camino), nombre, cajon, modo & 0o777)?;
        let id = self.entrar(dir, nombre, cajon)?;
        Ok(self.entry_out(id, &a))
    }

    fn unlink(&mut self, dir: u64, args: &[u8], cajon: bool) -> Respuesta {
        let (nombre, _) = nombre_en(args, 0)?;
        let camino = self.cajon(dir)?;
        self.valido(nombre)?;
        let a = self.mirar(&camino, nombre)?.ok_or(ENOENT)?;
        match (cajon, a.cajon) {
            (false, true) => return Err(EISDIR),
            (true, false) => return Err(ENOTDIR),
            _ => {}
        }
        self.fs.borrar(&Self::refs(&camino), nombre)?;
        if let Some(&id) = self.hijos.get(&(dir, self.fs.clave(nombre))) {
            self.desenlazar(id);
        }
        Ok(Vec::new())
    }

    fn rename(&mut self, dir: u64, dir2: u64, banderas: u32, args: &[u8], desde: usize) -> Respuesta {
        let (viejo, sigue) = nombre_en(args, desde)?;
        let (nuevo, _) = nombre_en(args, sigue)?;
        if banderas & !RENAME_NOREPLACE != 0 {
            return Err(EINVAL);
        }
        let origen = self.cajon(dir)?;
        let destino = self.cajon(dir2)?;
        self.valido(viejo)?;
        self.valido(nuevo)?;
        let a = self.mirar(&origen, viejo)?.ok_or(ENOENT)?;
        let (clave_vieja, clave_nueva) = (self.fs.clave(viejo), self.fs.clave(nuevo));
        let movido = self.hijos.get(&(dir, clave_vieja.clone())).copied();
        if dir == dir2 && clave_vieja == clave_nueva {
            if viejo == nuevo {
                return Ok(Vec::new());
            }
            // Solo cambian las mayúsculas: por un nombre de paso, porque DashOS no pisa y lo ve como el mismo.
            let paso = alloc::format!(".dashos-renombrar-{}", self.siguiente_nodo);
            let o = Self::refs(&origen);
            self.fs.renombrar(&o, viejo, &o, &paso)?;
            if let Err(e) = self.fs.renombrar(&o, &paso, &o, nuevo) {
                let _ = self.fs.renombrar(&o, &paso, &o, viejo);
                return Err(e);
            }
            if let Some(id) = movido
                && let Some(n) = self.nodos.get_mut(&id)
            {
                n.nombre = nuevo.to_string();
            }
            return Ok(Vec::new());
        }
        // Un cajón no entra en sí mismo ni en lo que tiene dentro.
        if let Some(m) = movido
            && a.cajon
        {
            let mut i = dir2;
            while i != 0 {
                if i == m {
                    return Err(EINVAL);
                }
                i = self.nodos.get(&i).map_or(0, |n| n.padre);
            }
        }
        if let Some(d) = self.mirar(&destino, nuevo)? {
            if banderas & RENAME_NOREPLACE != 0 {
                return Err(EEXIST);
            }
            match (a.cajon, d.cajon) {
                (true, false) => return Err(ENOTDIR),
                (false, true) => return Err(EISDIR),
                _ => {}
            }
            // DashOS no pisa al renombrar: se borra lo de destino y después se renombra. No es de golpe (spec §7,
            // duda 3): entre los dos pasos el destino no existe.
            self.fs.borrar(&Self::refs(&destino), nuevo)?;
            if let Some(&id) = self.hijos.get(&(dir2, clave_nueva.clone())) {
                self.desenlazar(id);
            }
        }
        self.fs.renombrar(&Self::refs(&origen), viejo, &Self::refs(&destino), nuevo)?;
        if let Some(id) = movido {
            self.hijos.remove(&(dir, clave_vieja));
            if let Some(p) = self.nodos.get_mut(&dir) {
                p.hijos -= 1;
            }
            self.hijos.insert((dir2, clave_nueva.clone()), id);
            if let Some(p) = self.nodos.get_mut(&dir2) {
                p.hijos += 1;
            }
            if let Some(n) = self.nodos.get_mut(&id) {
                n.padre = dir2;
                n.nombre = nuevo.to_string();
                n.clave = clave_nueva;
            }
            self.recoger(dir);
        }
        Ok(Vec::new())
    }
}

/// Unas carpetas en memoria, sin distinguir mayúsculas, para las pruebas (y como ejemplo de [`Ficheros`]).
#[derive(Default)]
pub struct EnMemoria {
    /// Camino en minúsculas ("a/b") → (nombre como se guardó, atributos, datos).
    pub cosas: BTreeMap<String, (String, Atributos, Vec<u8>)>,
    pub abiertos: BTreeMap<u64, (String, bool)>,
    siguiente: u64,
    pub vaciados: u32,
    /// La hora que da "ahora".
    pub ahora: u64,
}

impl EnMemoria {
    fn clave_de(camino: &[&str]) -> String {
        let mut s = String::new();
        for (i, p) in camino.iter().enumerate() {
            if i > 0 {
                s.push('/');
            }
            s.push_str(&p.to_lowercase());
        }
        s
    }

    fn padre_de(c: &str) -> &str {
        c.rfind('/').map_or("", |i| &c[..i])
    }

    /// Un fichero con esos datos (y los cajones que falten), para preparar las pruebas.
    pub fn poner(&mut self, camino: &str, datos: &[u8]) {
        let partes: Vec<&str> = camino.split('/').collect();
        for i in 1..partes.len() {
            let c = Self::clave_de(&partes[..i]);
            self.cosas.entry(c).or_insert((partes[i - 1].to_string(), Atributos { cajon: true, modo: 0o755, ..Default::default() }, Vec::new()));
        }
        let a = Atributos { cajon: false, tam: datos.len() as u64, modo: 0o644, ..Default::default() };
        self.cosas.insert(Self::clave_de(&partes), (partes[partes.len() - 1].to_string(), a, datos.to_vec()));
    }

    pub fn datos(&self, camino: &str) -> Option<&[u8]> {
        self.cosas.get(&camino.to_lowercase()).map(|c| c.2.as_slice())
    }

    pub fn nombre(&self, camino: &str) -> Option<&str> {
        self.cosas.get(&camino.to_lowercase()).map(|c| c.0.as_str())
    }

    fn existe_cajon(&self, c: &str) -> bool {
        c.is_empty() || self.cosas.get(c).is_some_and(|x| x.1.cajon)
    }
}

impl Ficheros for EnMemoria {
    fn atributos(&mut self, camino: &[&str]) -> Result<Atributos, i32> {
        if camino.is_empty() {
            return Ok(Atributos { cajon: true, modo: 0o755, ..Default::default() });
        }
        self.cosas.get(&Self::clave_de(camino)).map(|c| c.1).ok_or(ENOENT)
    }
    fn listar(&mut self, camino: &[&str]) -> Result<Vec<Entrada>, i32> {
        let c = Self::clave_de(camino);
        if !self.existe_cajon(&c) {
            return Err(ENOTDIR);
        }
        Ok(self
            .cosas
            .iter()
            .filter(|(k, _)| !k.is_empty() && Self::padre_de(k) == c && (c.is_empty() || k.len() > c.len()))
            .map(|(_, v)| Entrada { nombre: v.0.clone(), cajon: v.1.cajon })
            .collect())
    }
    fn abrir(&mut self, camino: &[&str], escribir: bool) -> Result<u64, i32> {
        let c = Self::clave_de(camino);
        match self.cosas.get(&c) {
            Some(x) if x.1.cajon => Err(EISDIR),
            Some(_) => {
                self.siguiente += 1;
                self.abiertos.insert(self.siguiente, (c, escribir));
                Ok(self.siguiente)
            }
            None => Err(ENOENT),
        }
    }
    fn leer(&mut self, asa: u64, desde: u64, buf: &mut [u8]) -> Result<usize, i32> {
        let (c, _) = self.abiertos.get(&asa).ok_or(EBADF)?;
        let d = &self.cosas.get(c).ok_or(EIO)?.2;
        let desde = (desde as usize).min(d.len());
        // De 1000 en 1000, para probar que el servidor sigue leyendo hasta llenar.
        let n = buf.len().min(d.len() - desde).min(1000);
        buf[..n].copy_from_slice(&d[desde..desde + n]);
        Ok(n)
    }
    fn escribir(&mut self, asa: u64, desde: u64, datos: &[u8]) -> Result<usize, i32> {
        let (c, esc) = self.abiertos.get(&asa).ok_or(EBADF)?;
        if !esc {
            return Err(EBADF);
        }
        let x = self.cosas.get_mut(c).ok_or(EIO)?;
        let fin = desde as usize + datos.len();
        if x.2.len() < fin {
            x.2.resize(fin, 0);
        }
        x.2[desde as usize..fin].copy_from_slice(datos);
        x.1.tam = x.2.len() as u64;
        Ok(datos.len())
    }
    fn cerrar(&mut self, asa: u64) {
        self.abiertos.remove(&asa);
    }
    fn vaciar(&mut self) -> Result<(), i32> {
        self.vaciados += 1;
        Ok(())
    }
    fn crear(&mut self, dir: &[&str], nombre: &str, cajon: bool, modo: u32) -> Result<Atributos, i32> {
        let d = Self::clave_de(dir);
        if !self.existe_cajon(&d) {
            return Err(ENOENT);
        }
        let c = if d.is_empty() { nombre.to_lowercase() } else { alloc::format!("{d}/{}", nombre.to_lowercase()) };
        if self.cosas.contains_key(&c) {
            return Err(EEXIST);
        }
        let a = Atributos { cajon, modo, mtime: self.ahora, ..Default::default() };
        self.cosas.insert(c, (nombre.to_string(), a, Vec::new()));
        Ok(a)
    }
    fn borrar(&mut self, dir: &[&str], nombre: &str) -> Result<(), i32> {
        let mut cam = dir.to_vec();
        cam.push(nombre);
        let c = Self::clave_de(&cam);
        let x = self.cosas.get(&c).ok_or(ENOENT)?;
        if x.1.cajon && self.cosas.keys().any(|k| Self::padre_de(k) == c && k != &c) {
            return Err(ENOTEMPTY);
        }
        self.cosas.remove(&c);
        Ok(())
    }
    fn renombrar(&mut self, dir: &[&str], viejo: &str, dir2: &[&str], nuevo: &str) -> Result<(), i32> {
        let mut o = dir.to_vec();
        o.push(viejo);
        let mut d = dir2.to_vec();
        d.push(nuevo);
        let (co, cd) = (Self::clave_de(&o), Self::clave_de(&d));
        if !self.cosas.contains_key(&co) {
            return Err(ENOENT);
        }
        if self.cosas.contains_key(&cd) {
            return Err(EEXIST);
        }
        if !self.existe_cajon(&Self::clave_de(dir2)) {
            return Err(ENOENT);
        }
        // Lo de dentro se mueve con su cajón.
        let viejos: Vec<String> = self.cosas.keys().filter(|k| *k == &co || k.starts_with(&alloc::format!("{co}/"))).cloned().collect();
        for k in viejos {
            let mut v = self.cosas.remove(&k).unwrap();
            if k == co {
                v.0 = nuevo.to_string();
            }
            self.cosas.insert(alloc::format!("{cd}{}", &k[co.len()..]), v);
        }
        Ok(())
    }
    fn recortar(&mut self, camino: &[&str], tam: u64) -> Result<(), i32> {
        let x = self.cosas.get_mut(&Self::clave_de(camino)).ok_or(ENOENT)?;
        x.2.resize(tam as usize, 0);
        x.1.tam = tam;
        Ok(())
    }
    fn fechar(&mut self, camino: &[&str], cuando: Option<(u64, u32)>) -> Result<(), i32> {
        let ahora = self.ahora;
        let x = self.cosas.get_mut(&Self::clave_de(camino)).ok_or(ENOENT)?;
        let (s, ns) = cuando.unwrap_or((ahora, 0));
        x.1.mtime = s;
        x.1.mtime_ns = ns;
        Ok(())
    }
    fn proteger(&mut self, camino: &[&str], modo: u32) -> Result<(), i32> {
        self.cosas.get_mut(&Self::clave_de(camino)).ok_or(ENOENT)?.1.modo = modo;
        Ok(())
    }
    fn info(&mut self) -> Result<(u64, u64, u32), i32> {
        Ok((1 << 30, 1 << 29, 4096))
    }
}

/// Unas carpetas compartidas con quien las mira desde fuera (las pruebas miran lo que quedó en [`EnMemoria`]).
impl<F: Ficheros> Ficheros for alloc::rc::Rc<core::cell::RefCell<F>> {
    fn atributos(&mut self, c: &[&str]) -> Result<Atributos, i32> {
        self.borrow_mut().atributos(c)
    }
    fn listar(&mut self, c: &[&str]) -> Result<Vec<Entrada>, i32> {
        self.borrow_mut().listar(c)
    }
    fn abrir(&mut self, c: &[&str], escribir: bool) -> Result<u64, i32> {
        self.borrow_mut().abrir(c, escribir)
    }
    fn leer(&mut self, asa: u64, desde: u64, buf: &mut [u8]) -> Result<usize, i32> {
        self.borrow_mut().leer(asa, desde, buf)
    }
    fn escribir(&mut self, asa: u64, desde: u64, datos: &[u8]) -> Result<usize, i32> {
        self.borrow_mut().escribir(asa, desde, datos)
    }
    fn cerrar(&mut self, asa: u64) {
        self.borrow_mut().cerrar(asa)
    }
    fn vaciar(&mut self) -> Result<(), i32> {
        self.borrow_mut().vaciar()
    }
    fn crear(&mut self, d: &[&str], n: &str, cajon: bool, modo: u32) -> Result<Atributos, i32> {
        self.borrow_mut().crear(d, n, cajon, modo)
    }
    fn borrar(&mut self, d: &[&str], n: &str) -> Result<(), i32> {
        self.borrow_mut().borrar(d, n)
    }
    fn renombrar(&mut self, d: &[&str], v: &str, d2: &[&str], n: &str) -> Result<(), i32> {
        self.borrow_mut().renombrar(d, v, d2, n)
    }
    fn recortar(&mut self, c: &[&str], tam: u64) -> Result<(), i32> {
        self.borrow_mut().recortar(c, tam)
    }
    fn fechar(&mut self, c: &[&str], cuando: Option<(u64, u32)>) -> Result<(), i32> {
        self.borrow_mut().fechar(c, cuando)
    }
    fn proteger(&mut self, c: &[&str], modo: u32) -> Result<(), i32> {
        self.borrow_mut().proteger(c, modo)
    }
    fn info(&mut self) -> Result<(u64, u64, u32), i32> {
        self.borrow_mut().info()
    }
    fn clave(&self, n: &str) -> String {
        self.borrow().clave(n)
    }
    fn nombre_max(&self) -> usize {
        self.borrow().nombre_max()
    }
}
