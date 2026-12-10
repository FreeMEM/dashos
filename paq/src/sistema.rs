//! La imagen de `SYS:` (S8, "Dos niveles, como Silverblue"; S14; S5). El sistema base no son paquetes sueltos: es una
//! imagen firmada entera, que se prepara con `paq upgrade` y entra al reiniciar, con vuelta atrás si el arranque nuevo
//! no llega a estar sano. La clave que la firma no es de las de Paq (S6, S8): va en `SYS:System/Keys`, dentro de la
//! imagen misma, y un administrador no la cambia con `paq keys`.
//!
//! **Lo que se publica** (un repositorio estático, como el de paquetes):
//!
//! ```text
//! <url>/<arquitectura>/system              el manifiesto (texto)
//! <url>/<arquitectura>/system.sig          su firma: Ed25519 sobre la etiqueta DASHOS-SYSTEM-1, un 0 y el manifiesto
//! <url>/<arquitectura>/objects/<sha256>.gz el contenido de cada fichero, con gzip, por la SHA-256 de lo de dentro
//! ```
//!
//! El manifiesto dice la versión, una serie que solo crece (contra volver a una imagen vieja firmada), los cajones de la
//! raíz que son de la imagen (`Covers`) y, tras una línea en blanco, cada cajón y cada fichero, separados por
//! tabuladores (un nombre no puede llevar uno):
//!
//! ```text
//! DASHOS-SYSTEM 1
//! Version: 1.1
//! Architecture: x86_64-dashos
//! Serial: 2
//! Date: 2026-12-10
//! Covers: C Libs Locale System
//!
//! D	C	755
//! F	C/Dir	755	1234	<sha256 en hexadecimal>
//! ```
//!
//! El contenido va aparte, por su suma (como OSTree; S8, "por trozos, como casync"): al preparar una imagen nueva solo
//! se baja lo que cambió, y lo demás se copia de lo que ya hay en `SYS:`, comprobando su suma.
//!
//! **En la máquina:**
//!
//! ```text
//! SYS:System/Manifest(.sig)     la imagen en uso, tal como se publicó (los pone Paq: no van en la lista)
//! SYS:System/Keys/<nombre>      las claves que firman la imagen ("Key: <64 cifras>")
//! SYS:State/Paq/System          de dónde se baja ("Url: ..."): lo cambia un administrador
//! SYS:State/System/Next.part/   la imagen que se está preparando (lo que quede de un corte se tira)
//! SYS:State/System/Next/        la preparada, entera y comprobada: entra en el siguiente arranque
//! ```
//!
//! Prepararla lo hace el servicio `paq` (el único que escribe en `State/System`), tras la contraseña de un
//! administrador; el cambio, el servicio de archivos al montar el disco, antes de atender a nadie (ver
//! `docs/referencia/servicios.md`, "La imagen de SYS:").

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::disco::{self, Disco, borrar_todo, unir};
use crate::texto::{campo, campos};
use crate::textos::{tr, trf};
use crate::{ARQUITECTURA, Fallo, firma, gz, http, huella, tar};

/// La primera línea del manifiesto.
pub const FORMATO: &str = "DASHOS-SYSTEM 1";
/// La etiqueta de su firma: la firma de una imagen no vale para nada más.
pub const ETIQUETA: &str = "DASHOS-SYSTEM-1";
/// El manifiesto de la imagen en uso, y su firma.
pub const EN_USO: &str = "SYS:System/Manifest";
/// Las claves que firman la imagen: un fichero cada una.
pub const CLAVES: &str = "SYS:System/Keys";
/// De dónde se baja la imagen (`Url: http://...` o una ruta de un disco), de un administrador.
pub const ORIGEN: &str = "SYS:State/Paq/System";
/// El cajón de las imágenes, tal como lo ve quien solo lee (la orden `Paq`); el servicio lo tiene en otra raíz.
pub const CAJON: &str = "SYS:State/System";
/// Dentro de `CAJON`: la imagen preparada y la que se está preparando.
pub const PREPARADA: &str = "Next";
pub const A_MEDIAS: &str = "Next.part";
/// Dentro de la imagen: dónde van el manifiesto y su firma.
pub const MANIFIESTO: &str = "System/Manifest";
pub const MANIFIESTO_SIG: &str = "System/Manifest.sig";

/// Topes: el manifiesto, cada fichero, cuántas entradas y lo que mide un fichero de claves o de origen.
pub const MAX_MANIFIESTO: usize = 16 << 20;
pub const MAX_FICHERO: usize = 64 << 20;
pub const MAX_ENTRADAS: usize = 100_000;
pub const MAX_CUBRE: usize = 64;
const MAX_PEQUENO: usize = 4096;
/// Lo que se deja libre en el disco además de la imagen.
pub const MARGEN: u64 = 16 << 20;

/// Los cajones de la raíz que nunca son de la imagen: los datos de la máquina, de los paquetes y de la gente, y el
/// AmigaOS que pone cada uno (S8, S49: "los datos no vuelven atrás").
pub const FUERA: &[&str] = &["State", "Estado", "Packages", "Paquetes", "Prefs", "Work", "Amiga", "Users", "Usuarios", "Home", "Perdidos"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entrada {
    Cajon { ruta: String, modo: u16 },
    Fichero { ruta: String, modo: u16, tamano: u64, sha256: [u8; 32] },
}

impl Entrada {
    pub fn ruta(&self) -> &str {
        match self {
            Entrada::Cajon { ruta, .. } | Entrada::Fichero { ruta, .. } => ruta,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imagen {
    pub version: String,
    pub serie: u64,
    pub fecha: String,
    /// Los cajones de la raíz de `SYS:` que son de la imagen.
    pub cubre: Vec<String>,
    pub entradas: Vec<Entrada>,
}

impl Imagen {
    /// Lo que suman sus ficheros.
    pub fn bytes(&self) -> u64 {
        self.entradas.iter().map(|e| if let Entrada::Fichero { tamano, .. } = e { *tamano } else { 0 }).sum()
    }
}

fn nombre_de_cajon_valido(c: &str) -> bool {
    !c.is_empty() && c.len() <= 32 && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn version_valida(v: &str) -> bool {
    !v.is_empty() && v.len() <= 32 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b".+~_-".contains(&b))
}

fn modo(t: &str) -> Option<u16> {
    u16::from_str_radix(t, 8).ok().filter(|m| *m <= 0o777)
}

/// Lee un manifiesto. Lo que no vale, entero fuera, con su porqué: una imagen a medias no se aplica.
pub fn leer(t: &str) -> Result<Imagen, String> {
    let (cabecera, cuerpo) = t.split_once("\n\n").ok_or(tr(2059, "it has no list of files"))?;
    let (primera, resto) = cabecera.split_once('\n').unwrap_or((cabecera, ""));
    if primera.trim_end_matches('\r') != FORMATO {
        return Err(tr(2060, "it is not a DashOS system image").into());
    }
    let cs = campos(resto);
    let version = campo(&cs, "version").filter(|v| version_valida(v)).ok_or(tr(2061, "its version is not valid"))?;
    let arquitectura = campo(&cs, "architecture").unwrap_or("");
    if arquitectura != ARQUITECTURA {
        return Err(trf(2062, "it is for {} and this computer is {}", &[&arquitectura, &ARQUITECTURA]));
    }
    let serie = campo(&cs, "serial").and_then(|s| s.parse::<u64>().ok()).filter(|s| *s > 0).ok_or(tr(2063, "its series is not valid"))?;
    let fecha = campo(&cs, "date").unwrap_or("").to_string();
    let mut cubre: Vec<String> = Vec::new();
    for c in campo(&cs, "covers").unwrap_or("").split_whitespace() {
        let vale = nombre_de_cajon_valido(c) && !FUERA.iter().any(|f| f.eq_ignore_ascii_case(c)) && !cubre.iter().any(|x| x.eq_ignore_ascii_case(c));
        if !vale || cubre.len() >= MAX_CUBRE {
            return Err(trf(2064, "it cannot cover the directory {}", &[&c]));
        }
        cubre.push(c.to_string());
    }
    if !cubre.iter().any(|c| c.eq_ignore_ascii_case("System")) {
        return Err(tr(2065, "it does not cover System").into());
    }
    let mut cajones: BTreeSet<String> = BTreeSet::new();
    let mut vistas: BTreeSet<String> = BTreeSet::new();
    let mut entradas = Vec::new();
    for (n, l) in cuerpo.lines().map(|l| l.trim_end_matches('\r')).enumerate().filter(|(_, l)| !l.is_empty()) {
        let mal = || trf(2066, "line {} of its list is not valid", &[&(n + 3 + cabecera.lines().count())]);
        if entradas.len() >= MAX_ENTRADAS {
            return Err(tr(2067, "it has too many files").into());
        }
        let p: Vec<&str> = l.split('\t').collect();
        let ruta = *p.get(1).ok_or_else(mal)?;
        let baja = ruta.to_lowercase();
        // La ruta: dentro de un cajón que cubre, sin salirse, una vez, con su cajón padre ya dicho; y nunca el
        // manifiesto (lo pone Paq).
        let (padre, _) = baja.rsplit_once('/').unwrap_or(("", &baja));
        let primero = baja.split('/').next().unwrap_or("");
        let en_lo_suyo = cubre.iter().any(|c| c.to_lowercase() == primero);
        if !tar::ruta_valida(ruta) || !en_lo_suyo || !vistas.insert(baja.clone()) || baja == MANIFIESTO.to_lowercase() || baja == MANIFIESTO_SIG.to_lowercase() {
            return Err(mal());
        }
        if !padre.is_empty() && !cajones.contains(padre) {
            return Err(mal());
        }
        match (p[0], p.len()) {
            ("D", 3) => {
                let m = modo(p[2]).ok_or_else(mal)?;
                cajones.insert(baja);
                entradas.push(Entrada::Cajon { ruta: ruta.to_string(), modo: m });
            }
            ("F", 5) if !padre.is_empty() => {
                let m = modo(p[2]).ok_or_else(mal)?;
                let tamano = p[3].parse::<u64>().ok().filter(|t| *t <= MAX_FICHERO as u64).ok_or_else(mal)?;
                let sha256 = huella::de_hex::<32>(p[4]).ok_or_else(mal)?;
                entradas.push(Entrada::Fichero { ruta: ruta.to_string(), modo: m, tamano, sha256 });
            }
            _ => return Err(mal()),
        }
    }
    if let Some(c) = cubre.iter().find(|c| !cajones.contains(&c.to_lowercase())) {
        return Err(trf(2068, "it does not list the directory {}", &[c]));
    }
    Ok(Imagen { version: version.to_string(), serie, fecha, cubre, entradas })
}

/// Las claves que firman la imagen: las de `SYS:System/Keys` (una por fichero, `Key: <64 cifras>`). Un fichero que no
/// se entiende no cuenta.
pub fn claves(d: &mut dyn Disco) -> Vec<[u8; 32]> {
    let nombres: Vec<String> = d.listar(CLAVES).unwrap_or_default().into_iter().filter(|(_, c)| !c).map(|(n, _)| n).collect();
    let mut v = Vec::new();
    for n in nombres {
        let Ok(b) = d.leer(&unir(CLAVES, &n), MAX_PEQUENO) else { continue };
        if let Some(k) = core::str::from_utf8(&b).ok().and_then(|t| campo(&campos(t), "key").and_then(huella::de_hex::<32>)) {
            v.push(k);
        }
    }
    v
}

/// De dónde se baja la imagen (el `Url:` de `SYS:State/Paq/System`), si se ha dicho.
pub fn origen(d: &mut dyn Disco) -> Option<String> {
    let b = d.leer(ORIGEN, MAX_PEQUENO).ok()?;
    let t = core::str::from_utf8(&b).ok()?;
    campo(&campos(t), "url").filter(|u| !u.is_empty()).map(String::from)
}

/// El manifiesto de la imagen en uso (lo que dice `SYS:System/Manifest`). Sin él, la de antes de que hubiera imágenes.
pub fn en_uso(d: &mut dyn Disco) -> Option<Imagen> {
    leer_de(d, EN_USO)
}

/// La imagen preparada para el siguiente arranque, si la hay (`cajon`: `SYS:State/System`, o como lo vea quien mira).
pub fn preparada(d: &mut dyn Disco, cajon: &str) -> Option<Imagen> {
    leer_de(d, &unir(&unir(cajon, PREPARADA), MANIFIESTO))
}

/// Lo último que pasó al arrancar con una imagen (`Result`, lo escribe el servicio de archivos): si la última que se
/// probó no llegó a arrancar bien y se volvió a la de antes, (la que falló, la de ahora).
pub fn vuelta_atras(d: &mut dyn Disco, cajon: &str) -> Option<(String, String)> {
    let b = d.leer(&unir(cajon, "Result"), MAX_PEQUENO).ok()?;
    let t = core::str::from_utf8(&b).ok()?;
    let mut p = t.split_whitespace();
    (p.next()? == "rolled-back").then_some(())?;
    Some((p.next()?.to_string(), p.next()?.to_string()))
}

fn leer_de(d: &mut dyn Disco, ruta: &str) -> Option<Imagen> {
    let b = d.leer(ruta, MAX_MANIFIESTO).ok()?;
    leer(core::str::from_utf8(&b).ok()?).ok()
}

/// Lee o baja `rel` del repositorio de imágenes `url` (de su cajón de la arquitectura), sin pasar de `tope` bytes.
fn traer(d: &mut dyn Disco, url: &str, rel: &str, tope: usize) -> Result<Vec<u8>, String> {
    let base = format!("{}/{}", url.trim_end_matches('/'), ARQUITECTURA);
    let ruta = format!("{base}/{rel}");
    if http::es_de(url, "http") {
        return d.bajar(&ruta, tope).map_err(|e| e.to_string());
    }
    if http::es_de(url, "https") {
        return Err(http::Error::Https(url.to_string()).to_string());
    }
    if url.contains("://") {
        return Err(trf(2069, "{}: Paq only reads the system image from a disk or over http://", &[&url]));
    }
    d.leer(&unir(&base, rel), tope).map_err(|e| if e == disco::LLENO { trf(2070, "{} is too big", &[&ruta]) } else { trf(2071, "{} cannot be read ({})", &[&ruta, &e]) })
}

/// La imagen publicada en `url`, comprobada: su firma con las claves de `SYS:System/Keys`, su forma y su arquitectura.
pub struct Publicada {
    pub imagen: Imagen,
    pub texto: Vec<u8>,
    pub firma: Vec<u8>,
}

pub fn publicada(d: &mut dyn Disco, url: &str) -> Result<Publicada, Fallo> {
    let texto = traer(d, url, "system", MAX_MANIFIESTO).map_err(|e| Fallo::Indice(trf(2072, "the system image cannot be downloaded ({})", &[&e])))?;
    let sig = traer(d, url, "system.sig", firma::MAX_SIG).map_err(|e| Fallo::Indice(trf(2073, "the signature of the system image cannot be downloaded ({})", &[&e])))?;
    let claves = claves(d);
    if claves.is_empty() {
        return Err(Fallo::Firma(trf(2074, "the system image (there are no keys in {})", &[&CLAVES])));
    }
    firma::comprobar(ETIQUETA, &texto, &sig, &claves).map_err(|_| Fallo::Firma(tr(2075, "the system image").into()))?;
    let t = core::str::from_utf8(&texto).map_err(|_| Fallo::Indice(tr(2076, "the system image is not text").into()))?;
    let imagen = leer(t).map_err(|e| Fallo::Indice(trf(2077, "the system image is not valid: {}", &[&e])))?;
    Ok(Publicada { imagen, texto, firma: sig })
}

/// Lo que cambiaría de la imagen en uso a `nueva`: cuántos ficheros son otros o nuevos y lo que suman (lo que se baja
/// como mucho: lo que ya está igual en `SYS:` se copia de ahí).
pub fn cambian(en_uso: Option<&Imagen>, nueva: &Imagen) -> (usize, u64) {
    let antes: BTreeSet<(String, [u8; 32])> = en_uso
        .map(|i| i.entradas.iter().filter_map(|e| if let Entrada::Fichero { ruta, sha256, .. } = e { Some((ruta.to_lowercase(), *sha256)) } else { None }).collect())
        .unwrap_or_default();
    let mut n = 0;
    let mut bytes = 0;
    for e in &nueva.entradas {
        if let Entrada::Fichero { ruta, tamano, sha256, .. } = e
            && !antes.contains(&(ruta.to_lowercase(), *sha256))
        {
            n += 1;
            bytes += tamano;
        }
    }
    (n, bytes)
}

/// Cómo está el sistema respecto a lo publicado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Estado {
    /// Lo publicado no es más nuevo que lo que hay.
    AlDia { version: String },
    /// La imagen publicada ya está preparada: falta reiniciar.
    Preparada { version: String },
    /// Hay una nueva: de qué versión (si se sabe) a cuál, su serie, y cuántos ficheros cambian y lo que suman.
    Nueva { de: Option<String>, a: String, serie: u64, ficheros: usize, bytes: u64 },
}

/// Mira lo publicado en `url` contra lo que hay en uso y lo preparado (en `cajon`).
pub fn mirar(d: &mut dyn Disco, url: &str, cajon: &str) -> Result<Estado, Fallo> {
    let p = publicada(d, url)?;
    let uso = en_uso(d);
    if let Some(u) = &uso
        && p.imagen.serie <= u.serie
    {
        return Ok(Estado::AlDia { version: u.version.clone() });
    }
    if preparada(d, cajon).is_some_and(|x| x.serie == p.imagen.serie) {
        return Ok(Estado::Preparada { version: p.imagen.version });
    }
    let (ficheros, bytes) = cambian(uso.as_ref(), &p.imagen);
    Ok(Estado::Nueva { de: uso.map(|u| u.version), a: p.imagen.version, serie: p.imagen.serie, ficheros, bytes })
}

/// Cómo fue preparar una imagen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preparado {
    pub version: String,
    /// Ficheros copiados de `SYS:` (iguales) y bajados; lo que se bajó (comprimido).
    pub copiados: usize,
    pub bajados: usize,
    pub bytes_bajados: u64,
}

/// Prepara en `cajon` (el de las imágenes, como lo ve quien escribe en él) la imagen publicada en `url`, la de la serie
/// `serie` (la que se confirmó; si ya es otra, no se hace nada: "pídelo otra vez"). Se escribe en `Next.part`, sin
/// tocar nada de lo que se usa; cada fichero, copiado de `SYS:` si está igual (su suma) o bajado y comprobado; al final
/// el manifiesto y su firma, y el cambio de nombre a `Next` (atómico). Lo que quede de un corte en `Next.part` se tira
/// la vez siguiente. Una imagen preparada antes (otra serie) se cambia por esta.
pub fn preparar(d: &mut dyn Disco, cajon: &str, url: &str, serie: u64) -> Result<Preparado, Fallo> {
    let p = publicada(d, url)?;
    let im = &p.imagen;
    if im.serie != serie {
        return Err(Fallo::PlanViejo(tr(2075, "the system image").into()));
    }
    if let Some(u) = en_uso(d)
        && im.serie <= u.serie
    {
        return Err(Fallo::Indice(trf(2078, "the system image {} is not newer than the one in use ({})", &[&im.version, &u.version])));
    }
    let disco_mal = |e: i32, r: &str| Fallo::Disco(e, r.to_string());
    let parte = unir(cajon, A_MEDIAS);
    borrar_todo(d, &parte).map_err(|e| disco_mal(e, &parte))?;
    let necesita = im.bytes() + MARGEN;
    if let Some(libre) = d.libre(cajon)
        && libre < necesita
    {
        return Err(Fallo::Lleno(trf(2079, "the system image needs {} MB and there are {} MB free", &[&(necesita >> 20), &(libre >> 20)])));
    }
    d.hacer_cajon(&parte).map_err(|e| disco_mal(e, &parte))?;
    let mut hecho = Preparado { version: im.version.clone(), ..Default::default() };
    for e in &im.entradas {
        let destino = unir(&parte, e.ruta());
        match e {
            Entrada::Cajon { .. } => d.hacer_cajon(&destino).map_err(|x| disco_mal(x, &destino))?,
            Entrada::Fichero { ruta, modo, tamano, sha256 } => {
                let es = |b: &Vec<u8>| b.len() as u64 == *tamano && huella::sha256(b) == *sha256;
                let datos = match d.leer(&format!("SYS:{ruta}"), *tamano as usize).ok().filter(es) {
                    Some(b) => {
                        hecho.copiados += 1;
                        b
                    }
                    None => {
                        // Comprimido puede medir algo más que lo de dentro (lo que no se comprime): un margen.
                        let tope = (*tamano as usize).saturating_add(*tamano as usize / 64 + 1024);
                        let rel = format!("objects/{}.gz", huella::hex(sha256));
                        let gzd = traer(d, url, &rel, tope).map_err(|x| Fallo::Paquete(tr(2075, "the system image").into(), x))?;
                        let b = gz::descomprimir(&gzd, *tamano as usize).map_err(|_| Fallo::Huella(ruta.clone()))?;
                        if !es(&b) {
                            return Err(Fallo::Huella(ruta.clone()));
                        }
                        hecho.bajados += 1;
                        hecho.bytes_bajados += gzd.len() as u64;
                        b
                    }
                };
                d.escribir(&destino, &datos, *modo).map_err(|x| disco_mal(x, &destino))?;
            }
        }
    }
    for (rel, datos) in [(MANIFIESTO, &p.texto), (MANIFIESTO_SIG, &p.firma)] {
        let r = unir(&parte, rel);
        d.guardar(&r, datos).map_err(|x| disco_mal(x, &r))?;
    }
    let lista = unir(cajon, PREPARADA);
    borrar_todo(d, &lista).map_err(|e| disco_mal(e, &lista))?;
    d.renombrar(&parte, &lista).map_err(|e| disco_mal(e, &lista))?;
    d.vaciar();
    Ok(hecho)
}

/// Tira lo que quedó de una preparación cortada (`Next.part`). Devuelve si había algo.
pub fn barrer(d: &mut dyn Disco, cajon: &str) -> bool {
    let parte = unir(cajon, A_MEDIAS);
    matches!(d.mirar(&parte), Ok(Some(_))) && borrar_todo(d, &parte).is_ok()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::disco::memoria::Memoria;
    use alloc::vec;
    use ed25519_dalek::{Signer, SigningKey};

    const SEMILLA: [u8; 32] = [7; 32];

    fn sig(datos: &[u8], k: &SigningKey) -> Vec<u8> {
        let mut m = Vec::from(ETIQUETA.as_bytes());
        m.push(0);
        m.extend_from_slice(datos);
        format!("ed25519 {} {}\n", firma::id_de(&k.verifying_key().to_bytes()), huella::hex(&k.sign(&m).to_bytes())).into_bytes()
    }

    fn manifiesto(version: &str, serie: u64, ficheros: &[(&str, &[u8])]) -> String {
        let mut t = format!("{FORMATO}\nVersion: {version}\nArchitecture: {ARQUITECTURA}\nSerial: {serie}\nDate: 2026-12-10\nCovers: C System\n\nD\tC\t755\nD\tSystem\t755\n");
        for (r, b) in ficheros {
            t += &format!("F\t{r}\t644\t{}\t{}\n", b.len(), huella::hex(&huella::sha256(b)));
        }
        t
    }

    /// Un disco con `SYS:` (la imagen 1 en uso, con su clave) y un repositorio en `SYS:Work/Sistema` con la imagen `t`.
    fn disco(t: &str, k: &SigningKey, objetos: &[&[u8]]) -> Memoria {
        let mut m = Memoria::nueva(&["SYS:", "Estado:"]);
        m.poner("SYS:C/Dir", Some(b"dir 1"));
        m.poner("SYS:C/Igual", Some(b"igual"));
        m.poner(EN_USO, Some(manifiesto("1", 1, &[("C/Dir", b"dir 1"), ("C/Igual", b"igual")]).as_bytes()));
        m.poner(&format!("{CLAVES}/dashos"), Some(format!("# La de pruebas\nKey: {}\n", huella::hex(&k.verifying_key().to_bytes())).as_bytes()));
        let base = format!("SYS:Work/Sistema/{ARQUITECTURA}");
        m.poner(&format!("{base}/system"), Some(t.as_bytes()));
        m.poner(&format!("{base}/system.sig"), Some(&sig(t.as_bytes(), k)));
        for o in objetos {
            m.poner(&format!("{base}/objects/{}.gz", huella::hex(&huella::sha256(o))), Some(&gz::sin_comprimir(o)));
        }
        m.poner("Estado:System", None);
        m
    }

    #[test]
    fn leer_y_rechazar() {
        let t = manifiesto("2", 2, &[("C/Dir", b"x")]);
        let i = leer(&t).unwrap();
        assert_eq!((i.version.as_str(), i.serie, i.cubre.len(), i.entradas.len()), ("2", 2, 2, 3));
        let malos = [
            t.replace(FORMATO, "PKG-INDEX 2"),
            t.replace("Serial: 2", "Serial: 0"),
            t.replace(ARQUITECTURA, "m68k-amigaos"),
            t.replace("Covers: C System", "Covers: C System State"),
            t.replace("Covers: C System", "Covers: C"),
            t.replace("C/Dir", "C/../State/x"),
            t.replace("C/Dir", "Prefs/x"),
            t.replace("C/Dir", "D/x"),
            t.replace("C/Dir", "System/Manifest"),
            t.replace("D\tC\t755\n", ""),
            t.replace("F\tC/Dir\t644", "F\tC/Dir\t1777"),
            t + "D\tC\t755\n",
            manifiesto("2", 2, &[("C", b"x")]),
        ];
        for m in &malos {
            assert!(leer(m).is_err(), "{m}");
        }
    }

    #[test]
    fn preparar_copia_lo_igual_y_baja_lo_nuevo() {
        let k = SigningKey::from_bytes(&SEMILLA);
        let t = manifiesto("2", 2, &[("C/Dir", b"dir 2"), ("C/Igual", b"igual"), ("System/Nuevo", b"nuevo")]);
        let mut m = disco(&t, &k, &[b"dir 2", b"nuevo"]);
        let url = "SYS:Work/Sistema";
        assert_eq!(mirar(&mut m, url, "Estado:System"), Ok(Estado::Nueva { de: Some("1".into()), a: "2".into(), serie: 2, ficheros: 2, bytes: 10 }));
        // Otra serie que la confirmada: nada.
        assert!(matches!(preparar(&mut m, "Estado:System", url, 3), Err(Fallo::PlanViejo(_))));
        // Un corte de antes: se tira.
        m.poner("Estado:System/Next.part/basura", Some(b"x"));
        let p = preparar(&mut m, "Estado:System", url, 2).unwrap();
        assert_eq!((p.copiados, p.bajados), (1, 2));
        assert_eq!(m.leer("Estado:System/Next/C/Dir", 100).unwrap(), b"dir 2");
        assert_eq!(m.leer("Estado:System/Next/System/Manifest", 1 << 20).unwrap(), t.as_bytes());
        assert!(m.mirar("Estado:System/Next.part").unwrap().is_none());
        assert_eq!(mirar(&mut m, url, "Estado:System"), Ok(Estado::Preparada { version: "2".into() }));
        assert_eq!(preparada(&mut m, "Estado:System").map(|i| i.serie), Some(2));
        // Lo de `SYS:` no se toca.
        assert_eq!(m.leer("SYS:C/Dir", 100).unwrap(), b"dir 1");
    }

    #[test]
    fn hostil() {
        let k = SigningKey::from_bytes(&SEMILLA);
        let url = "SYS:Work/Sistema";
        let t = manifiesto("2", 2, &[("C/Dir", b"dir 2")]);
        // Firmada con otra clave.
        let otra = SigningKey::from_bytes(&[9; 32]);
        let mut m = disco(&t, &otra, &[b"dir 2"]);
        m.poner(&format!("{CLAVES}/dashos"), Some(format!("Key: {}\n", huella::hex(&k.verifying_key().to_bytes())).as_bytes()));
        assert!(matches!(preparar(&mut m, "Estado:System", url, 2), Err(Fallo::Firma(_))));
        // Sin claves de imagen (las de Paq no valen).
        let mut m = disco(&t, &k, &[b"dir 2"]);
        m.nodos.retain(|c, _| !c.starts_with("sys:system/keys"));
        assert!(matches!(preparar(&mut m, "Estado:System", url, 2), Err(Fallo::Firma(_))));
        // El manifiesto cambiado tras firmar.
        let mut m = disco(&t, &k, &[b"dir 2"]);
        m.poner(&format!("SYS:Work/Sistema/{ARQUITECTURA}/system"), Some(t.replace("Version: 2", "Version: 9").as_bytes()));
        assert!(matches!(preparar(&mut m, "Estado:System", url, 2), Err(Fallo::Firma(_))));
        // Un fichero que no es el que dice (otra suma): nada preparado.
        let mut m = disco(&t, &k, &[]);
        m.poner(&format!("SYS:Work/Sistema/{ARQUITECTURA}/objects/{}.gz", huella::hex(&huella::sha256(b"dir 2"))), Some(&gz::sin_comprimir(b"dir X")));
        assert!(matches!(preparar(&mut m, "Estado:System", url, 2), Err(Fallo::Huella(_))));
        assert!(m.mirar("Estado:System/Next").unwrap().is_none());
        // Una imagen vieja (serie que no crece), firmada y todo.
        let vieja = manifiesto("0.9", 1, &[("C/Dir", b"dir 2")]);
        let mut m = disco(&vieja, &k, &[b"dir 2"]);
        assert_eq!(mirar(&mut m, url, "Estado:System"), Ok(Estado::AlDia { version: "1".into() }));
        assert!(preparar(&mut m, "Estado:System", url, 1).is_err());
        // Sin sitio.
        let mut m = disco(&t, &k, &[b"dir 2"]);
        m.libre = 1 << 20;
        assert!(matches!(preparar(&mut m, "Estado:System", url, 2), Err(Fallo::Lleno(_))));
        let _ = vec![0u8];
    }
}
