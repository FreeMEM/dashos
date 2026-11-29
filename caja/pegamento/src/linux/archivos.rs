//! La caja Amiga en Linux (docs/CAJA_LINUX_LOOP.md, L4): `dos.library` sobre los ficheros de Linux.
//!
//! Cada asa es un descriptor de Linux: las raíces (0 a 15) las abre `abrir`; lo que se busca o se crea, desde la 16.
//! Todo va con `openat` y compañía desde el descriptor de su asa, así que dos nunca arma caminos absolutos. Lee y
//! escribe con `pread` y `pwrite` (sin posición compartida). Los comentarios y la protección del Amiga van en atributos
//! extendidos del fichero (`user.amiga.comentario`, en UTF-8, y `user.amiga.bits`, ver `con_guardado`); de Linux solo
//! se toman (y se cambian) la lectura y la escritura del dueño. Sin atributos (un fichero de Linux sin tocar, o donde
//! no los hay), la protección es la de un fichero nuevo del Amiga y comentar no se puede (`NoSoportado`).
//!
//! La "e" del dueño sale puesta (como un fichero nuevo del Amiga, `----rwed`) salvo que se quitase con
//! `SetProtection` (una marca en `user.amiga.bits`): la "x" de Linux no dice nada de un ejecutable de 68k (Linux no lo
//! ejecuta), y los ficheros de AmigaOS copiados a Linux suelen venir sin ella (`Which`, el Shell, que no ejecuta lo que
//! no tiene la "e"). `SetProtection` cambia lo demás y deja la "x" de Linux como estaba.
//!
//! Los nombres, como en un disco del Amiga, sin distinguir mayúsculas de minúsculas: lo que no está tal cual se busca
//! componente a componente con otras (`con_su_caja`; AmiSSL busca `AmiSSL:certs/` y la carpeta es `Certs`). Solo si
//! no está tal cual: lo de siempre no cuesta nada más.
//!
//! No es una jaula: un enlace simbólico lleva adonde apunte, como en cualquier programa de Linux del usuario.

use alloc::string::String;
use alloc::vec::Vec;

use caja_dos::fs::{Asa, Datos, Entrada, ErrorFs, InfoVolumen, Pagina, SistemaArchivos, Tipo};

use crate::sys::{self, Camino};

pub type Fs = FsLinux;

/// Las raíces: 0, el cajón de la caja (`Caja:`); 1, la raíz de Linux (`Linux:`); 2, el cajón otra vez, como `SYS:`.
pub const RAIZ_CAJA: Asa = 0;
pub const RAIZ_LINUX: Asa = 1;
pub const RAIZ_SYS: Asa = 2;
/// `Ram Disk:` (`RAM:`): en `$XDG_RUNTIME_DIR/caja-amiga-ram`, que es memoria (tmpfs) y se borra al cerrar la sesión,
/// como el disco de RAM del Amiga al apagarlo. Compartido por las cajas de esa sesión.
pub const RAIZ_RAM: Asa = 3;
const RAICES: usize = 16;
/// Entradas por página de `listar`.
const POR_PAGINA: usize = 32;

pub struct FsLinux {
    raices: [Option<i32>; RAICES],
    /// Lo abierto desde la asa 16: su descriptor.
    abiertas: Vec<Option<i32>>,
}

fn error(e: isize) -> ErrorFs {
    match e {
        sys::ENOENT => ErrorFs::NoExiste,
        sys::ENOTDIR | sys::ELOOP => ErrorFs::NoEsCajon,
        sys::EISDIR => ErrorFs::EsCajon,
        sys::EBADF => ErrorFs::AsaMala,
        sys::ENOSPC => ErrorFs::Lleno,
        sys::EROFS => ErrorFs::SoloLectura,
        sys::EEXIST => ErrorFs::YaExiste,
        sys::ENOTEMPTY => ErrorFs::NoVacio,
        sys::EACCES | sys::EPERM => ErrorFs::Protegido,
        sys::EBUSY | sys::ETXTBSY => ErrorFs::EnUso,
        sys::ENOMEM => ErrorFs::SinMemoria,
        sys::ENAMETOOLONG | sys::EINVAL => ErrorFs::MalFormado,
        sys::EXDEV => ErrorFs::NoSoportado,
        _ => ErrorFs::ErrorDelDisco,
    }
}

fn camino(s: &str) -> Result<Camino, ErrorFs> {
    Camino::de(s).ok_or(ErrorFs::MalFormado)
}

unsafe extern "C" {
    /// plataforma_linux.c: lo que hay que sumar a UTC (segundos) para la hora local en el instante `t`.
    fn plat_desfase_utc(t: i64) -> isize;
}

/// La hora local de un instante UTC (segundos desde 1970): el Amiga no sabe de zonas, todo va en hora local.
fn local(t: i64) -> i64 {
    // SEGURIDAD: un número.
    t + unsafe { plat_desfase_utc(t) } as i64
}

/// La "x" del dueño en Unix, que dos lee como la "e" del Amiga.
const MODO_E: u16 = 0o100;
const ATRIBUTO_COMENTARIO: &[u8] = b"user.amiga.comentario\0";
const ATRIBUTO_BITS: &[u8] = b"user.amiga.bits\0";
/// Lo más largo de un comentario en UTF-8 (79 caracteres de Latin-1, de hasta dos bytes).
const MAX_COMENTARIO: usize = 160;

/// `user.amiga.bits` es lo que deja `SetProtection` de lo que no es la lectura y la escritura del dueño (esas son las
/// de Linux): los de `fs::bits` (abajo), la lectura, la escritura y la ejecución de grupo y otros (`modo & 0o77`, desde
/// el bit 8), si está, y si se quitó la "e".
const GRUPO_Y_OTROS: u32 = 8;
const PRESENTE: u16 = 0x4000;
const SIN_E: u16 = 0x8000;
/// Sin el atributo: como un fichero nuevo del Amiga (`----rwed`, nada de grupo ni otros).
const DE_SERIE: u16 = PRESENTE | caja_dos::fs::bits::NO_BORRAR_GRUPO | caja_dos::fs::bits::NO_BORRAR_OTROS;

/// Lo guardado en `user.amiga.bits` (`leer`: el atributo en `buf`, o un error); sin él, `DE_SERIE`.
fn bits_de(leido: Result<usize, isize>, buf: &[u8]) -> u16 {
    let n = match leido {
        Ok(n) => core::str::from_utf8(&buf[..n.min(buf.len())]).ok().and_then(|t| t.trim().parse::<u16>().ok()),
        Err(_) => None,
    };
    n.filter(|g| g & PRESENTE != 0).unwrap_or(DE_SERIE)
}

fn texto_de(leido: Result<usize, isize>, buf: &[u8]) -> String {
    match leido {
        Ok(n) => String::from(core::str::from_utf8(&buf[..n.min(buf.len())]).unwrap_or("")),
        Err(_) => String::new(),
    }
}

/// El nombre de lo que hay en el cajón `fd` que es `nombre` sin mirar mayúsculas ni minúsculas (el primero que se
/// encuentre), o `None`.
fn parecido(fd: i32, nombre: &str) -> Option<String> {
    sys::lseek0(fd).ok()?;
    let buscado = nombre.to_lowercase();
    let mut buf = [0u8; 4096];
    loop {
        let n = sys::getdents64(fd, &mut buf).ok()?;
        if n == 0 {
            return None;
        }
        let mut i = 0;
        while i + 19 <= n {
            let largo = u16::from_ne_bytes([buf[i + 16], buf[i + 17]]) as usize;
            if largo == 0 || i + largo > n {
                break;
            }
            let crudo = &buf[i + 19..i + largo];
            let crudo = &crudo[..crudo.iter().position(|&b| b == 0).unwrap_or(crudo.len())];
            i += largo;
            if let Ok(s) = core::str::from_utf8(crudo)
                && s != "."
                && s != ".."
                && s.to_lowercase() == buscado
            {
                return Some(String::from(s));
            }
        }
    }
}

/// `c` (relativo a `dir`) con las mayúsculas y minúsculas que tiene en el disco: cada componente que no está tal cual,
/// con el que es igual sin mirarlas. `None` si alguno no está de ninguna forma (o el camino trae `.`, `..` o partes
/// vacías: eso no lo arregla).
fn con_su_caja(dir: i32, c: &str) -> Option<String> {
    let mut hecho = String::new();
    for parte in c.split('/') {
        if parte.is_empty() || parte == "." || parte == ".." {
            return None;
        }
        let tal_cual = if hecho.is_empty() { String::from(parte) } else { alloc::format!("{}/{}", hecho, parte) };
        if sys::statx(dir, &camino(&tal_cual).ok()?, true).is_ok() {
            hecho = tal_cual;
            continue;
        }
        let fd = if hecho.is_empty() { sys::dup(dir).ok()? } else { sys::openat(dir, &camino(&hecho).ok()?, sys::O_RDONLY | sys::O_DIRECTORY, 0).ok()? };
        let encontrado = parecido(fd, parte);
        sys::close(fd);
        let encontrado = encontrado?;
        hecho = if hecho.is_empty() { encontrado } else { alloc::format!("{}/{}", hecho, encontrado) };
    }
    Some(hecho)
}

/// `/proc/self/fd/<dir>/<nombre>`: un camino para lo que hay en un cajón abierto, para leer sus atributos.
fn camino_en(dir: i32, nombre: &str) -> Option<Camino> {
    Camino::de(&alloc::format!("/proc/self/fd/{}/{}", dir, nombre))
}

/// `d` (de `datos_de`) con lo guardado en `user.amiga.bits`: de Linux, la lectura y la escritura del dueño; lo demás,
/// de lo guardado.
fn con_guardado(d: Datos, g: u16) -> Datos {
    let mut modo = (d.modo & 0o7600) | ((g >> GRUPO_Y_OTROS) & 0o77);
    if g & SIN_E == 0 {
        modo |= MODO_E;
    }
    Datos { modo, amiga: g & 0x7F, ..d }
}

/// `d` con lo guardado en el atributo de `fd`.
fn con_bits(d: Datos, fd: i32) -> Datos {
    let mut b = [0u8; 8];
    con_guardado(d, bits_de(sys::leer_atributo(fd, ATRIBUTO_BITS, &mut b), &b))
}

fn datos_de(e: &sys::Estado) -> Datos {
    let tipo = match e.modo & 0o170000 {
        0o040000 => Tipo::Cajon,
        0o120000 => Tipo::Enlace,
        _ => Tipo::Fichero,
    };
    Datos { tamano: e.tamano, fecha: local(e.mtime).max(0) as u64, modo: e.modo & 0o7777, tipo, amiga: 0 }
}

impl FsLinux {
    pub fn sin_servicio() -> FsLinux {
        FsLinux { raices: [None; RAICES], abiertas: Vec::new() }
    }

    /// Las raíces: el cajón de la caja (`caja`, que se crea si no está) y la raíz de Linux. `None` si no se puede abrir
    /// ninguna.
    pub fn abrir_en(caja: &str) -> Option<FsLinux> {
        let mut fs = FsLinux::sin_servicio();
        let dir = |c: &str| Camino::de(c).and_then(|c| sys::openat(sys::AT_FDCWD, &c, sys::O_RDONLY | sys::O_DIRECTORY, 0).ok());
        if let Some(c) = Camino::de(caja)
            && sys::mkdirat(sys::AT_FDCWD, &c, 0o755).is_ok()
        {
            SYS_NUEVO.store(true, core::sync::atomic::Ordering::Relaxed);
        }
        fs.raices[RAIZ_CAJA as usize] = dir(caja);
        fs.raices[RAIZ_LINUX as usize] = dir("/");
        fs.raices[RAIZ_SYS as usize] = dir(caja);
        if let Some(ram) = cajon_ram() {
            if let Some(c) = Camino::de(&ram) {
                let _ = sys::mkdirat(sys::AT_FDCWD, &c, 0o700);
            }
            fs.raices[RAIZ_RAM as usize] = dir(&ram);
        }
        if fs.raices.iter().all(|r| r.is_none()) { None } else { Some(fs) }
    }

    fn fd(&self, asa: Asa) -> Result<i32, ErrorFs> {
        let r = if (asa as usize) < RAICES {
            self.raices[asa as usize]
        } else {
            self.abiertas.get(asa as usize - RAICES).copied().flatten()
        };
        r.ok_or(ErrorFs::AsaMala)
    }

    fn nueva_asa(&mut self, fd: i32) -> Asa {
        if let Some(i) = self.abiertas.iter().position(|a| a.is_none()) {
            self.abiertas[i] = Some(fd);
            return (i + RAICES) as Asa;
        }
        self.abiertas.push(Some(fd));
        (self.abiertas.len() - 1 + RAICES) as Asa
    }

    /// Abre `c` desde `dir`: para leer y escribir si se puede; si no (un cajón, o sin permiso de escribir), para leer.
    fn abrir_camino(dir: i32, c: &Camino, vacio: bool) -> Result<i32, isize> {
        if vacio {
            return sys::dup(dir);
        }
        match sys::openat(dir, c, sys::O_RDWR, 0) {
            Ok(f) => Ok(f),
            Err(sys::EISDIR) | Err(sys::EACCES) | Err(sys::EROFS) | Err(sys::ETXTBSY) | Err(sys::EPERM) => {
                sys::openat(dir, c, sys::O_RDONLY, 0)
            }
            Err(e) => Err(e),
        }
    }
}

impl SistemaArchivos for FsLinux {
    fn buscar(&mut self, asa: Asa, camino_: &str) -> Result<(Asa, Datos), ErrorFs> {
        let dir = self.fd(asa)?;
        let c = camino(camino_)?;
        let fd = match Self::abrir_camino(dir, &c, camino_.is_empty()) {
            // Con otras mayúsculas o minúsculas, como en el Amiga.
            Err(sys::ENOENT) => match con_su_caja(dir, camino_) {
                Some(otro) => Self::abrir_camino(dir, &camino(&otro)?, false).map_err(error)?,
                None => return Err(error(sys::ENOENT)),
            },
            r => r.map_err(error)?,
        };
        let d = match sys::statx(fd, &camino("")?, false) {
            Ok(e) => con_bits(datos_de(&e), fd),
            Err(e) => {
                sys::close(fd);
                return Err(error(e));
            }
        };
        Ok((self.nueva_asa(fd), d))
    }

    fn mirar(&mut self, asa: Asa, camino_: &str) -> Result<Datos, ErrorFs> {
        let dir = self.fd(asa)?;
        let (d, camino_) = match sys::statx(dir, &camino(camino_)?, false) {
            Ok(e) => (datos_de(&e), String::from(camino_)),
            // Con otras mayúsculas o minúsculas, como en el Amiga.
            Err(sys::ENOENT) => {
                let otro = con_su_caja(dir, camino_).ok_or(error(sys::ENOENT))?;
                (sys::statx(dir, &camino(&otro)?, false).map(|e| datos_de(&e)).map_err(error)?, otro)
            }
            Err(e) => return Err(error(e)),
        };
        let camino_ = camino_.as_str();
        let mut b = [0u8; 8];
        let guardado = match camino_en(dir, camino_) {
            Some(c) => bits_de(sys::leer_atributo_de(&c, ATRIBUTO_BITS, &mut b), &b),
            None => DE_SERIE,
        };
        Ok(con_guardado(d, guardado))
    }

    fn leer(&mut self, asa: Asa, desde: u64, buf: &mut [u8]) -> Result<usize, ErrorFs> {
        sys::pread(self.fd(asa)?, buf, desde).map_err(error)
    }

    fn escribir(&mut self, asa: Asa, desde: u64, datos: &[u8]) -> Result<usize, ErrorFs> {
        sys::pwrite(self.fd(asa)?, datos, desde).map_err(|e| if e == sys::EBADF { ErrorFs::Protegido } else { error(e) })
    }

    fn listar(&mut self, asa: Asa, desde: u64) -> Result<Pagina, ErrorFs> {
        let fd = self.fd(asa)?;
        sys::lseek0(fd).map_err(error)?;
        let mut pagina = Pagina::default();
        let mut buf = [0u8; 4096];
        let mut n_entrada = 0u64;
        loop {
            let n = sys::getdents64(fd, &mut buf).map_err(error)?;
            if n == 0 {
                return Ok(pagina);
            }
            let mut i = 0;
            while i + 19 <= n {
                // struct linux_dirent64: d_ino (8), d_off (8), d_reclen (2), d_type (1), d_name (terminado en 0).
                let largo = u16::from_ne_bytes([buf[i + 16], buf[i + 17]]) as usize;
                if largo == 0 || i + largo > n {
                    break;
                }
                let nombre = &buf[i + 19..i + largo];
                let nombre = &nombre[..nombre.iter().position(|&b| b == 0).unwrap_or(nombre.len())];
                i += largo;
                if nombre == b"." || nombre == b".." {
                    continue;
                }
                let Ok(nombre) = core::str::from_utf8(nombre) else { continue };
                if n_entrada < desde {
                    n_entrada += 1;
                    continue;
                }
                if pagina.entradas.len() == POR_PAGINA {
                    pagina.siguiente = Some(n_entrada);
                    return Ok(pagina);
                }
                n_entrada += 1;
                let Ok(c) = camino(nombre) else { continue };
                let Ok(e) = sys::statx(fd, &c, true) else { continue };
                let (mut comentario, mut guardado) = (String::new(), DE_SERIE);
                if let Some(c) = camino_en(fd, nombre) {
                    let mut b = [0u8; MAX_COMENTARIO];
                    comentario = texto_de(sys::leer_atributo_de(&c, ATRIBUTO_COMENTARIO, &mut b), &b);
                    guardado = bits_de(sys::leer_atributo_de(&c, ATRIBUTO_BITS, &mut b), &b);
                }
                let datos = con_guardado(datos_de(&e), guardado);
                pagina.entradas.push(Entrada { nombre: String::from(nombre), comentario, datos });
            }
        }
    }

    fn datos(&mut self, asa: Asa) -> Result<Datos, ErrorFs> {
        let fd = self.fd(asa)?;
        sys::statx(fd, &camino("")?, false).map(|e| con_bits(datos_de(&e), fd)).map_err(error)
    }

    fn cerrar(&mut self, asa: Asa) -> Result<(), ErrorFs> {
        if (asa as usize) < RAICES {
            return Err(ErrorFs::AsaMala);
        }
        let a = self.abiertas.get_mut(asa as usize - RAICES).ok_or(ErrorFs::AsaMala)?;
        let fd = a.take().ok_or(ErrorFs::AsaMala)?;
        sys::close(fd);
        Ok(())
    }

    fn crear(&mut self, asa: Asa, nombre: &str, cajon: bool) -> Result<(Asa, Datos), ErrorFs> {
        let dir = self.fd(asa)?;
        let c = camino(nombre)?;
        let fd = if cajon {
            sys::mkdirat(dir, &c, 0o755).map_err(error)?;
            sys::openat(dir, &c, sys::O_RDONLY | sys::O_DIRECTORY, 0).map_err(error)?
        } else {
            sys::openat(dir, &c, sys::O_RDWR | sys::O_CREAT | sys::O_EXCL, 0o644).map_err(error)?
        };
        let d = sys::statx(fd, &camino("")?, false).map(|e| con_guardado(datos_de(&e), DE_SERIE)).map_err(error)?;
        Ok((self.nueva_asa(fd), d))
    }

    fn borrar(&mut self, asa: Asa, nombre: &str) -> Result<(), ErrorFs> {
        let dir = self.fd(asa)?;
        let c = camino(nombre)?;
        match sys::unlinkat(dir, &c, 0) {
            Ok(_) => Ok(()),
            Err(sys::EISDIR) => sys::unlinkat(dir, &c, sys::AT_REMOVEDIR).map(|_| ()).map_err(error),
            Err(e) => Err(error(e)),
        }
    }

    fn renombrar(&mut self, asa: Asa, viejo: &str, asa_nueva: Asa, nuevo: &str) -> Result<(), ErrorFs> {
        let (d1, d2) = (self.fd(asa)?, self.fd(asa_nueva)?);
        sys::renameat2(d1, &camino(viejo)?, d2, &camino(nuevo)?, sys::RENAME_NOREPLACE).map(|_| ()).map_err(error)
    }

    fn cambiar_tamano(&mut self, asa: Asa, tamano: u64) -> Result<u64, ErrorFs> {
        sys::ftruncate(self.fd(asa)?, tamano).map(|_| tamano).map_err(error)
    }

    fn vaciar(&mut self) -> Result<(), ErrorFs> {
        Ok(())
    }

    fn info(&mut self, asa: Asa) -> Result<InfoVolumen, ErrorFs> {
        let (bloque, total, libres) = sys::fstatfs(self.fd(asa)?).map_err(error)?;
        Ok(InfoVolumen { tamano: total.saturating_mul(bloque), libre: libres.saturating_mul(bloque), bloque: bloque as u32 })
    }

    fn enlazar(&mut self, obj: Asa, padre: Asa, nombre: &str) -> Result<(), ErrorFs> {
        let (fo, fp) = (self.fd(obj)?, self.fd(padre)?);
        sys::enlazar(fo, fp, &camino(nombre)?).map(|_| ()).map_err(error)
    }

    fn comentario(&mut self, asa: Asa) -> Result<String, ErrorFs> {
        let fd = self.fd(asa)?;
        let mut b = [0u8; MAX_COMENTARIO];
        Ok(texto_de(sys::leer_atributo(fd, ATRIBUTO_COMENTARIO, &mut b), &b))
    }

    fn comentar(&mut self, asa: Asa, comentario: &str) -> Result<(), ErrorFs> {
        let fd = self.fd(asa)?;
        match sys::poner_atributo(fd, ATRIBUTO_COMENTARIO, comentario.as_bytes()) {
            Ok(_) => Ok(()),
            Err(sys::EOPNOTSUPP) => Err(ErrorFs::NoSoportado),
            Err(e) => Err(error(e)),
        }
    }

    fn proteger(&mut self, asa: Asa, amiga: u16, modo: u16) -> Result<(), ErrorFs> {
        let fd = self.fd(asa)?;
        // En Linux, solo la lectura y la escritura del dueño; lo demás, en el atributo (si no se puede, se pierde).
        let antes = sys::statx(fd, &camino("")?, false).map_err(error)?.modo & 0o7777;
        sys::fchmod(fd, ((antes & !0o600) | (modo & 0o600)) as u32).map_err(error)?;
        let g = PRESENTE | (amiga & 0x7F) | ((modo & 0o77) << GRUPO_Y_OTROS) | if modo & MODO_E == 0 { SIN_E } else { 0 };
        let _ = sys::poner_atributo(fd, ATRIBUTO_BITS, alloc::format!("{}", g).as_bytes());
        Ok(())
    }

    fn fechar(&mut self, asa: Asa, fecha: u64) -> Result<(), ErrorFs> {
        // De la hora local a UTC: el desfase del instante (en el cambio de hora puede errar en una hora).
        let t = fecha as i64;
        let utc = t - (local(t) - t);
        sys::fechar(self.fd(asa)?, utc.max(0) as u64).map(|_| ()).map_err(error)
    }
}

/// El directorio actual de Linux, como camino de dos en `Linux:` ("Linux:home/yo/cosas"; la raíz, "Linux:").
pub fn cajon_actual() -> Option<String> {
    let mut b = [0u8; 512];
    let n = sys::getcwd(&mut b).ok()?;
    let s = core::str::from_utf8(&b[..n.saturating_sub(1)]).ok()?;
    let s = s.strip_prefix('/')?;
    let mut r = String::from("Linux:");
    r.push_str(s);
    Some(r)
}

/// El cajón de Linux de `Ram Disk:`, si hay `$XDG_RUNTIME_DIR`.
pub fn cajon_ram() -> Option<String> {
    let r = entorno(b"XDG_RUNTIME_DIR\0").filter(|r| r.starts_with('/'))?;
    let mut s = String::from(r.trim_end_matches('/'));
    s.push_str("/caja-amiga-ram");
    Some(s)
}

fn entorno(nombre: &[u8]) -> Option<&'static str> {
    sys::entorno(nombre).and_then(|b| core::str::from_utf8(b).ok())
}

/// El cajón de la caja: `$CAJA_AMIGA_SYS`, o `~/.local/share/caja-amiga` (con lo que falte del camino, creado).
pub fn cajon_de_la_caja() -> String {
    if let Some(c) = entorno(b"CAJA_AMIGA_SYS\0").filter(|c| !c.is_empty()) {
        return String::from(c);
    }
    let casa = entorno(b"HOME\0").filter(|c| c.starts_with('/')).unwrap_or("/tmp");
    let mut r = String::from(casa);
    for parte in ["/.local", "/share", "/caja-amiga"] {
        r.push_str(parte);
        if let Some(c) = Camino::de(&r)
            && sys::mkdirat(sys::AT_FDCWD, &c, 0o755).is_ok()
            && parte == "/caja-amiga"
        {
            SYS_NUEVO.store(true, core::sync::atomic::Ordering::Relaxed);
        }
    }
    r
}

/// El cajón de la caja (su `SYS:`) se ha creado ahora, en esta vez.
static SYS_NUEVO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// El arranque de serie (`S:Caja-Startup`, como la Startup-Sequence; lo pasa la caja por Execute antes de cada
/// programa): se escribe al crear el cajón de la caja por primera vez, con `AddDatatypes` si el AmigaOS del usuario
/// (`$CAJA_AMIGAOS`) lo tiene (la datatypes.library de 3.9 no abre sin él). Lo que se escribió, para decirlo.
pub fn arranque_de_serie(caja: &str) -> Option<&'static str> {
    if !SYS_NUEVO.load(core::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let aos = entorno(b"CAJA_AMIGAOS\0")?.trim_end_matches('/');
    let add = Camino::de(&alloc::format!("{}/C/AddDatatypes", aos))?;
    sys::statx(sys::AT_FDCWD, &add, false).ok()?;
    let s = alloc::format!("{}/S", caja);
    let _ = sys::mkdirat(sys::AT_FDCWD, &Camino::de(&s)?, 0o755);
    let f = Camino::de(&alloc::format!("{}/Caja-Startup", s))?;
    let fd = sys::openat(sys::AT_FDCWD, &f, sys::O_RDWR | sys::O_CREAT | sys::O_EXCL, 0o644).ok()?;
    let texto = b"; Arranque de la caja Amiga en Linux, como la Startup-Sequence: la caja lo pasa por Execute antes de cada\n\
; programa (CAJA_AMIGA_SIN_ARRANQUE=1 se lo salta). Se pueden poner las ordenes que se quiera, una por linea (Assign...);\n\
; lo que va tras un punto y coma es comentario.\n\
;\n\
; Los tipos de ficheros del AmigaOS (la datatypes.library de 3.9 no abre sin ellos):\n\
AmigaOS:C/AddDatatypes REFRESH QUIET\n";
    let r = sys::pwrite(fd, texto, 0);
    sys::close(fd);
    r.ok().map(|_| "S:Caja-Startup de serie, con AddDatatypes")
}

/// `$CAJA_AMIGAOS`, una carpeta absoluta de Linux con un AmigaOS, como camino de dos ("Linux:...").
pub fn amigaos_de_linux() -> Option<String> {
    let c = entorno(b"CAJA_AMIGAOS\0")?.trim_end_matches('/');
    let resto = c.strip_prefix('/')?;
    let mut r = String::from("Linux:");
    r.push_str(resto);
    Some(r)
}
