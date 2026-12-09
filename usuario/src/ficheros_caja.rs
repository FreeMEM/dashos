//! El Home de la persona visto desde la caja Linux, el lado de DashOS de virtio-fs (S47, los ficheros vistos desde la
//! persona; lo decidió el usuario el 2026-12-05). El aparato y su servidor FUSE están en `caja_vmm::virtio::fuse`; aquí
//! se cumple su trait `Ficheros` con el servicio de archivos.
//!
//! La caja recibe de `sesiones`, cuando entra su persona, el `Home:` de verdad (`RAIZ_HOME`, como el explorador), pero
//! el invitado solo ve lo que le toca: siempre `Home:Linux` y `Home:Downloads` (`FIJAS`, que se crean si faltan), y las
//! carpetas que la persona comparte, las de `Home:Prefs/Linux/compartidas`, un camino de `Home:` por línea
//! ("Documentos", "Proyectos/web"). La raíz del montaje (en el invitado, `/mnt/Home`, que es `~/Home`) es un cajón que no
//! existe en el disco: un cajón por carpeta, con el nombre de su último trozo. La lista se vuelve a leer, como mucho,
//! cada segundo: compartir o dejar de compartir (en el explorador o en Ajustes) se ve en la caja sin reiniciarla.
//!
//! Lo que pide el invitado se traduce a un camino de `Home:` desde la carpeta, siempre por `BUSCAR` desde la raíz de
//! `Home:` con los trozos separados por '/'. Los trozos ya vienen comprobados del servidor (sin '/', ':', ni "." o
//! ".."), así que no hay forma de salir de la carpeta. Los enlaces no se siguen: se presentan como si no existieran.
//!
//! Lo que falta (S47, tarea 4): que `sesiones` ceda a la caja solo sus carpetas, y no `Home:` entero. Hoy quien encierra
//! al invitado en ellas es este código (de DashOS, no del invitado).

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use caja_vmm::virtio::fuse::{errno::*, Atributos, Entrada, Ficheros};
use crate::compartidas_linux::{leer as leer_lista, LISTA};
use dashos::protocolo::archivos as a;

/// El `Home:` de la persona, que pone `sesiones` al entrar (`RAIZ_HOME`).
const RAIZ_HOME: u32 = 2;
/// S47: lo que Linux ve siempre de `Home:`, además de lo compartido: su carpeta y Downloads (lo que baja Firefox; hasta
/// S53, `Descargas`, que pasa `sesiones` al entrar).
const FIJAS: [&str; 2] = ["Linux", "Downloads"];
/// Cuánto vale la lista leída, en microsegundos.
const VALE_US: u64 = 1_000_000;
/// Lo más que mide un nombre: dos tienen que caber en un renombrar (224 bytes).
const NOMBRE_MAX: usize = 107;
const TIPO_CAJON: u64 = 2;
const TIPO_FICHERO: u64 = 1;

pub struct CarpetasCaja {
    canal: u32,
    lectura: u32,
    va: usize,
    tam: usize,
    /// (nombre en la raíz del montaje, camino en `Home:`).
    compartidas: Vec<(String, String)>,
    /// Si ya se comprobó que existen las carpetas de `FIJAS`.
    fijas_hechas: bool,
    leida_us: u64,
}

struct Resp {
    e: i32,
    asa: u32,
    a: u64,
    b: u64,
    c: u64,
}

/// Un estado del servicio de archivos como errno de Linux.
fn errno_de(e: i32) -> i32 {
    match e {
        -1 => EINVAL,
        -2 => ENOENT,
        -3 => ENOTDIR,
        -4 => EISDIR,
        -5 => ESTALE,
        -6 => ENFILE,
        -8 => EROFS,
        -9 => EEXIST,
        -10 => ENOTEMPTY,
        -11 => ENOSPC,
        -12 => EACCES,
        -13 => EBUSY,
        -15 => ENOMEM,
        _ => EIO,
    }
}

impl CarpetasCaja {
    /// Abre una sesión con el servicio de archivos por `canal`, con la ventana en `va`.
    pub fn abrir(canal: u32, va: usize) -> Option<Self> {
        let (lectura, suyo) = dashos::canal_crear();
        let mut p = [0u8; a::CABECERA];
        p[0..4].copy_from_slice(&a::SESION.to_le_bytes());
        p[8..16].copy_from_slice(&(a::VENTANA as u64).to_le_bytes());
        if dashos::canal_escribir(canal, &p, &[suyo]) != 0 {
            return None;
        }
        let mut r = [0u8; 32];
        let mut ll = [0u32; 1];
        let (n, k, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 3_000_000);
        if n != 32 || k != 1 || i32::from_le_bytes(r[0..4].try_into().unwrap()) != a::BIEN || dashos::memoria_proyectar(ll[0], va, true) != 0 {
            return None;
        }
        let tam = (u64::from_le_bytes(r[8..16].try_into().unwrap()) as usize).min(a::VENTANA);
        Some(Self { canal, lectura, va, tam, compartidas: Vec::new(), fijas_hechas: false, leida_us: 0 })
    }

    /// L8: guarda `datos` entero en el fichero `nombre` del cajón de la caja (su raíz 0, no el `Home:`): lo que la caja
    /// recuerda para cuando está apagada. Se escribe en `<nombre>.nuevo` y se cambia de nombre al acabar, así que a
    /// medias no se queda nunca el de verdad.
    pub fn guardar_propio(&mut self, nombre: &str, datos: &[u8]) -> bool {
        let nuevo = alloc::format!("{nombre}.nuevo");
        let _ = self.pedir(a::BORRAR, 0, 0, 0, nuevo.as_bytes());
        let c = self.pedir(a::CREAR, 0, 1, 0, nuevo.as_bytes());
        if c.e != a::BIEN {
            return false;
        }
        let mut hecho = 0;
        while hecho < datos.len() {
            let n = (datos.len() - hecho).min(self.tam);
            self.ventana()[..n].copy_from_slice(&datos[hecho..hecho + n]);
            let r = self.pedir(a::ESCRIBIR, c.asa, hecho as u64, n as u64, b"");
            if r.e != a::BIEN || r.a as usize != n {
                break;
            }
            hecho += n;
        }
        self.cerrar_asa(c.asa);
        if hecho != datos.len() {
            let _ = self.pedir(a::BORRAR, 0, 0, 0, nuevo.as_bytes());
            return false;
        }
        let _ = self.pedir(a::BORRAR, 0, 0, 0, nombre.as_bytes());
        let mut dos = alloc::vec::Vec::with_capacity(nuevo.len() + 1 + nombre.len());
        dos.extend_from_slice(nuevo.as_bytes());
        dos.push(0);
        dos.extend_from_slice(nombre.as_bytes());
        self.pedir(a::RENOMBRAR, 0, 0, 0, &dos).e == a::BIEN
    }

    /// L8: lo que hay en el fichero `nombre` del cajón de la caja, si está y no pasa de `max` bytes.
    pub fn leer_propio(&mut self, nombre: &str, max: usize) -> Option<alloc::vec::Vec<u8>> {
        let r = self.pedir(a::BUSCAR, 0, 0, 0, nombre.as_bytes());
        if r.e != a::BIEN {
            return None;
        }
        let tam = r.a as usize;
        let mut v = alloc::vec::Vec::new();
        let bien = tam <= max && loop {
            if v.len() >= tam {
                break true;
            }
            let cuanto = (tam - v.len()).min(self.tam);
            let l = self.pedir(a::LEER, r.asa, v.len() as u64, cuanto as u64, b"");
            let n = (l.a as usize).min(cuanto);
            if l.e != a::BIEN || n == 0 {
                break false;
            }
            v.extend_from_slice(&self.ventana()[..n]);
        };
        self.cerrar_asa(r.asa);
        bien.then_some(v)
    }

    fn ventana(&mut self) -> &mut [u8] {
        // SAFETY: proyectada en `abrir`, para leer y escribir, `tam` bytes; solo la usa esta sesión.
        unsafe { core::slice::from_raw_parts_mut(self.va as *mut u8, self.tam) }
    }

    fn pedir(&self, orden: u32, asa: u32, x: u64, y: u64, nombre: &[u8]) -> Resp {
        let mut p = [0u8; 256];
        if nombre.len() > 224 {
            return Resp { e: -1, asa: 0, a: 0, b: 0, c: 0 };
        }
        p[0..4].copy_from_slice(&orden.to_le_bytes());
        p[4..8].copy_from_slice(&asa.to_le_bytes());
        p[8..16].copy_from_slice(&x.to_le_bytes());
        p[16..24].copy_from_slice(&y.to_le_bytes());
        p[24..28].copy_from_slice(&(nombre.len() as u32).to_le_bytes());
        p[32..32 + nombre.len()].copy_from_slice(nombre);
        let mut r = [0u8; 32];
        if dashos::canal_escribir(self.canal, &p[..32 + nombre.len()], &[]) != 0
            || dashos::canal_leer_plazo(self.lectura, &mut r, &mut [], 30_000_000).0 != 32
        {
            return Resp { e: -7, asa: 0, a: 0, b: 0, c: 0 };
        }
        let u = |i: usize| u64::from_le_bytes(r[i..i + 8].try_into().unwrap());
        Resp { e: i32::from_le_bytes(r[0..4].try_into().unwrap()), asa: u32::from_le_bytes(r[4..8].try_into().unwrap()), a: u(8), b: u(16), c: u(24) }
    }

    fn bien(r: Resp) -> Result<Resp, i32> {
        if r.e == a::BIEN { Ok(r) } else { Err(errno_de(r.e)) }
    }

    /// La lista de las carpetas compartidas, leída otra vez si es vieja. Sin `Home:` (nadie ha entrado), vacía.
    fn compartidas(&mut self) -> &[(String, String)] {
        let ahora = dashos::ahora_us();
        if self.leida_us == 0 || ahora.saturating_sub(self.leida_us) > VALE_US {
            self.leida_us = ahora.max(1);
            let r = self.pedir(a::LEER_NOMBRE, RAIZ_HOME, 0, 16 * 1024, LISTA.as_bytes());
            // S47: las carpetas de Linux van siempre delante de las compartidas (sin lista, solo ellas). Sin `Home:`
            // (nadie ha entrado), nada.
            let lista = match r.e {
                a::BIEN => {
                    let n = (r.a as usize).min(self.tam);
                    String::from_utf8_lossy(&self.ventana()[..n]).to_string()
                }
                a::NO_EXISTE => String::new(),
                _ => {
                    self.compartidas = Vec::new();
                    return &self.compartidas;
                }
            };
            if !self.fijas_hechas {
                self.fijas_hechas = FIJAS.iter().all(|f| self.cajon_en_home(f));
            }
            let mut texto = FIJAS.join("\n");
            texto.push('\n');
            texto.push_str(&lista);
            self.compartidas = leer_lista(&texto);
        }
        &self.compartidas
    }

    /// Que exista el cajón `nombre` en la raíz de `Home:` (lo crea si falta). Si no se pudo, falso.
    fn cajon_en_home(&mut self, nombre: &str) -> bool {
        let r = self.pedir(a::BUSCAR, RAIZ_HOME, 0, 0, nombre.as_bytes());
        if r.e == a::BIEN {
            self.cerrar_asa(r.asa);
            return true;
        }
        let raiz = self.pedir(a::BUSCAR, RAIZ_HOME, 0, 0, b"");
        if raiz.e != a::BIEN {
            return false;
        }
        let c = self.pedir(a::CREAR, raiz.asa, 2, 0, nombre.as_bytes());
        if c.e == a::BIEN {
            self.cerrar_asa(c.asa);
        }
        self.cerrar_asa(raiz.asa);
        c.e == a::BIEN || c.e == a::YA_EXISTE
    }

    /// El camino de `Home:` de lo que el invitado llama `camino` (el primer trozo es la carpeta compartida).
    fn en_home(&mut self, camino: &[&str]) -> Result<String, i32> {
        let (primero, resto) = camino.split_first().ok_or(EACCES)?;
        let clave = primero.to_lowercase();
        let base = self.compartidas().iter().find(|(n, _)| n.to_lowercase() == clave).map(|(_, c)| c.clone()).ok_or(ENOENT)?;
        let mut s = base;
        for t in resto {
            s.push('/');
            s.push_str(t);
        }
        if s.len() > 224 {
            return Err(ENAMETOOLONG);
        }
        Ok(s)
    }

    /// Abre lo que hay en `camino` (fichero o cajón): su asa y sus datos.
    fn abrir_asa(&mut self, camino: &[&str]) -> Result<Resp, i32> {
        let c = self.en_home(camino)?;
        let r = Self::bien(self.pedir(a::BUSCAR, RAIZ_HOME, 0, 0, c.as_bytes()))?;
        if r.c >> 16 & 0xffff != TIPO_CAJON && r.c >> 16 & 0xffff != TIPO_FICHERO {
            self.cerrar_asa(r.asa);
            return Err(ENOENT);
        }
        Ok(r)
    }

    fn cerrar_asa(&self, asa: u32) {
        self.pedir(a::CERRAR, asa, 0, 0, b"");
    }

    /// Con la asa de `camino` abierta, hace `f` y la cierra.
    fn con_asa<T>(&mut self, camino: &[&str], f: impl FnOnce(&mut Self, &Resp) -> Result<T, i32>) -> Result<T, i32> {
        let r = self.abrir_asa(camino)?;
        let x = f(self, &r);
        self.cerrar_asa(r.asa);
        x
    }

    fn atributos_de(r: &Resp) -> Atributos {
        Atributos { cajon: r.c >> 16 & 0xffff == TIPO_CAJON, tam: r.a, mtime: r.b, mtime_ns: 0, modo: (r.c & 0o777) as u32 }
    }
}

impl Ficheros for CarpetasCaja {
    fn atributos(&mut self, camino: &[&str]) -> Result<Atributos, i32> {
        // La raíz, solo para su dueño (la persona de quien es la caja): los demás usuarios del invitado no entran.
        if camino.is_empty() {
            return Ok(Atributos { cajon: true, modo: 0o700, ..Default::default() });
        }
        let c = self.en_home(camino)?;
        let r = Self::bien(self.pedir(a::BUSCAR, RAIZ_HOME, 1, 0, c.as_bytes()))?;
        let tipo = r.c >> 16 & 0xffff;
        if tipo != TIPO_CAJON && tipo != TIPO_FICHERO {
            return Err(ENOENT);
        }
        // Una carpeta compartida que ya no es un cajón no se enseña.
        if camino.len() == 1 && tipo != TIPO_CAJON {
            return Err(ENOENT);
        }
        Ok(Self::atributos_de(&r))
    }

    fn listar(&mut self, camino: &[&str]) -> Result<Vec<Entrada>, i32> {
        if camino.is_empty() {
            return Ok(self.compartidas().iter().map(|(n, _)| Entrada { nombre: n.clone(), cajon: true }).collect());
        }
        self.con_asa(camino, |s, r| {
            if r.c >> 16 & 0xffff != TIPO_CAJON {
                return Err(ENOTDIR);
            }
            let mut v = Vec::new();
            let mut desde = 0u64;
            loop {
                let l = Self::bien(s.pedir(a::LISTAR, r.asa, desde, 0, b""))?;
                let usados = (l.c as usize).min(s.tam);
                let ventana = &s.ventana()[..usados];
                let mut i = 0;
                for _ in 0..l.a {
                    let Some(e) = ventana.get(i..i + 24) else { break };
                    let tipo = e[18];
                    let largo = e[19] as usize;
                    let largo_com = e[22] as usize;
                    let Some(nombre) = ventana.get(i + 24..i + 24 + largo) else { break };
                    if let Ok(n) = core::str::from_utf8(nombre)
                        && (tipo as u64 == TIPO_CAJON || tipo as u64 == TIPO_FICHERO)
                        && v.len() < 65_536
                    {
                        v.push(Entrada { nombre: n.to_string(), cajon: tipo as u64 == TIPO_CAJON });
                    }
                    i = (i + 24 + largo + largo_com).next_multiple_of(8);
                }
                if l.b == u64::MAX || l.a == 0 || l.b <= desde {
                    break;
                }
                desde = l.b;
            }
            Ok(v)
        })
    }

    fn abrir(&mut self, camino: &[&str], _escribir: bool) -> Result<u64, i32> {
        let r = self.abrir_asa(camino)?;
        if r.c >> 16 & 0xffff == TIPO_CAJON {
            self.cerrar_asa(r.asa);
            return Err(EISDIR);
        }
        Ok(r.asa as u64)
    }

    fn leer(&mut self, asa: u64, desde: u64, buf: &mut [u8]) -> Result<usize, i32> {
        let cuanto = buf.len().min(self.tam);
        let r = Self::bien(self.pedir(a::LEER, asa as u32, desde, cuanto as u64, b""))?;
        let n = (r.a as usize).min(cuanto);
        buf[..n].copy_from_slice(&self.ventana()[..n]);
        Ok(n)
    }

    fn escribir(&mut self, asa: u64, desde: u64, datos: &[u8]) -> Result<usize, i32> {
        let n = datos.len().min(self.tam);
        self.ventana()[..n].copy_from_slice(&datos[..n]);
        let r = Self::bien(self.pedir(a::ESCRIBIR, asa as u32, desde, n as u64, b""))?;
        Ok((r.a as usize).min(n))
    }

    fn cerrar(&mut self, asa: u64) {
        self.cerrar_asa(asa as u32);
    }

    fn vaciar(&mut self) -> Result<(), i32> {
        Self::bien(self.pedir(a::VACIAR, 0, 0, 0, b"")).map(|_| ())
    }

    fn crear(&mut self, dir: &[&str], nombre: &str, cajon: bool, modo: u32) -> Result<Atributos, i32> {
        if dir.is_empty() {
            return Err(EACCES);
        }
        self.con_asa(dir, |s, d| {
            let r = Self::bien(s.pedir(a::CREAR, d.asa, if cajon { 2 } else { 1 }, 0, nombre.as_bytes()))?;
            let bits = r.c >> 32 & 0xffff;
            let _ = s.pedir(a::PROTEGER, r.asa, bits, (modo & 0o777) as u64, b"");
            let x = Self::bien(s.pedir(a::DATOS, r.asa, 0, 0, b""));
            s.cerrar_asa(r.asa);
            Ok(Self::atributos_de(&x.unwrap_or(r)))
        })
    }

    fn borrar(&mut self, dir: &[&str], nombre: &str) -> Result<(), i32> {
        if dir.is_empty() {
            return Err(EACCES);
        }
        self.con_asa(dir, |s, d| Self::bien(s.pedir(a::BORRAR, d.asa, 0, 0, nombre.as_bytes())).map(|_| ()))
    }

    fn renombrar(&mut self, dir: &[&str], viejo: &str, dir2: &[&str], nuevo: &str) -> Result<(), i32> {
        if dir.is_empty() || dir2.is_empty() {
            return Err(EACCES);
        }
        let mut nombres = Vec::with_capacity(viejo.len() + nuevo.len() + 1);
        nombres.extend_from_slice(viejo.as_bytes());
        nombres.push(0);
        nombres.extend_from_slice(nuevo.as_bytes());
        let d2 = self.abrir_asa(dir2)?;
        let x = self.con_asa(dir, |s, d| Self::bien(s.pedir(a::RENOMBRAR, d.asa, 0, d2.asa as u64, &nombres)).map(|_| ()));
        self.cerrar_asa(d2.asa);
        // Entre dos carpetas compartidas de volúmenes distintos no se puede mover de una vez.
        x
    }

    fn recortar(&mut self, camino: &[&str], tam: u64) -> Result<(), i32> {
        self.con_asa(camino, |s, r| Self::bien(s.pedir(a::TAMANO, r.asa, tam, 0, b"")).map(|_| ()))
    }

    fn fechar(&mut self, camino: &[&str], cuando: Option<(u64, u32)>) -> Result<(), i32> {
        let (seg, ns) = cuando.unwrap_or_else(|| {
            let t = dashos::hora_ns();
            (t / 1_000_000_000, (t % 1_000_000_000) as u32)
        });
        self.con_asa(camino, |s, r| Self::bien(s.pedir(a::FECHAR, r.asa, seg, ns as u64, b"")).map(|_| ()))
    }

    fn proteger(&mut self, camino: &[&str], modo: u32) -> Result<(), i32> {
        self.con_asa(camino, |s, r| {
            let bits = r.c >> 32 & 0xffff;
            Self::bien(s.pedir(a::PROTEGER, r.asa, bits, (modo & 0o777) as u64, b"")).map(|_| ())
        })
    }

    fn info(&mut self) -> Result<(u64, u64, u32), i32> {
        let r = Self::bien(self.pedir(a::INFO, RAIZ_HOME, 0, 0, b""))?;
        Ok((r.a, r.b, r.c as u32))
    }

    fn nombre_max(&self) -> usize {
        NOMBRE_MAX
    }
}
