//! S32: el plan de instalación. Se calcula entero antes de escribir un byte, se enseña con un dibujo del disco antes y
//! después, y es un fichero de texto: se puede guardar, revisar y pasar al instalador para instalar sin manos (la
//! ventana y la orden del Shell hacen lo mismo). Lleva la huella de la tabla que se leyó: aplicado a un disco que
//! cambió desde entonces, no se hace.
//!
//! Formato (una cosa por línea, `clave valor`; lo que empieza por `#` es comentario y el dibujo va así):
//!
//! ```text
//! dashos-plan 1
//! disco sata0
//! sectores 104857600
//! sector 512
//! huella 1a2b3c4d
//! modo hueco | disco-entero | reinstalar | encoger
//! encoger 3 61865983            (solo en modo encoger: la partición y su nuevo final, exclusivo)
//! esp existente 1               (o: esp nueva <desde> <hasta> <guid>)
//! dashos <desde> <hasta> <guid>
//! disco-guid <guid>             (solo en disco entero)
//! nvram si
//! pi 1 3 4 linux                (solo en la Raspberry Pi 5, disco MBR; ver abajo)
//! ```
//!
//! S32 (Pi 5, 2026-11-27): en un disco MBR (el de Raspberry Pi OS) la línea `pi <fat_linux> <fat_dashos> <dashos>
//! <linux|dashos>` dice las casillas del MBR (la FAT de arranque de Linux, la de arranque de DashOS y la de DashOS) y
//! qué arranca por omisión. Ahí `esp` es la partición de arranque de DashOS (FAT32 con `config.txt` y su kernel, tipo
//! 0x0C), no una ESP; `dashos` es la partición de DashOS (tipo 0x7F; su GUID no se usa) y `nvram` es siempre `no`.
//! `encoger` vale para NTFS y para ext2/3/4 (lo que es se ve en el disco, no en el plan). Los planes de GPT de antes
//! se leen igual.

use super::disco::{guid_de_texto, guid_texto};
use super::gpt::{Clase, MBR_MAX, Particion, Tabla, tipos, tipos_mbr};
use super::reconocer::Contenido;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

/// Lo mínimo para DashOS (pendiente del usuario: el tamaño recomendado).
pub const MINIMO_DASHOS: u64 = 4 << 30;
/// La ESP nueva, cuando hay que hacerla (disco entero, o un disco sin ESP).
pub const TAMANO_ESP: u64 = 260 << 20;
/// Lo que se deja libre en un NTFS al encogerlo, además de lo usado (el margen para Windows; pendiente del usuario).
pub const MARGEN_WINDOWS: u64 = 10 << 30;

/// Lo que se deja libre en un ext2/3/4 al encogerlo, además de lo usado (el margen para Linux; pendiente del usuario).
pub const MARGEN_LINUX: u64 = 4 << 30;
/// La partición de arranque de DashOS en la Pi (FAT32 con `config.txt`, el kernel y los árboles de dispositivos).
pub const TAMANO_ARRANQUE_PI: u64 = 256 << 20;
/// La etiqueta de esa FAT: así se reconoce al reinstalar.
pub const ETIQUETA_ARRANQUE_PI: &str = "DASHOS-ARR";

/// La máquina en la que se instala: cambia cómo se arranca.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Maquina {
    /// UEFI, GPT, ESP y NVRAM.
    #[default]
    Pc,
    /// Raspberry Pi 5: MBR, una FAT de arranque propia y `autoboot.txt` en la partición 1.
    Pi5,
}

/// Qué arranca por omisión (en la Pi: `boot_partition` de `[all]` en `autoboot.txt`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Defecto {
    /// El sistema que ya había (Linux): DashOS, una vez, con `sudo reboot "0 tryboot"` desde Linux.
    #[default]
    Otro,
    DashOS,
}

/// Las opciones del plan que no salen del disco.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Opciones {
    pub maquina: Maquina,
    pub defecto: Defecto,
}

/// S32 (Pi 5): el arranque compartido. Casillas del MBR (1 a 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pi {
    /// La FAT de arranque del otro sistema (donde va `autoboot.txt`): la 1.
    pub fat_linux: u32,
    /// La FAT de arranque de DashOS.
    pub fat_dashos: u32,
    /// La partición de DashOS (DashFS).
    pub dashos: u32,
    pub defecto: Defecto,
}

/// El `autoboot.txt` de la partición 1 (documentación de Raspberry Pi, config.txt, "autoboot.txt"; ver
/// `docs/bitacoras/pi5-instalador.md`): `boot_partition` en `[all]` es lo que arranca siempre, y en `[tryboot]` lo que
/// arranca una vez tras `sudo reboot "0 tryboot"`. `tryboot_a_b=1`: en modo tryboot, la partición elegida carga su
/// `config.txt` de siempre (sin él buscaría `tryboot.txt`). Sin comentarios: la documentación no dice que los admita.
pub fn autoboot_txt(pi: &Pi) -> String {
    let (siempre, una_vez) = match pi.defecto {
        Defecto::Otro => (pi.fat_linux, pi.fat_dashos),
        Defecto::DashOS => (pi.fat_dashos, pi.fat_linux),
    };
    format!("[all]\ntryboot_a_b=1\nboot_partition={}\n[tryboot]\nboot_partition={}\n", siempre, una_vez)
}

/// Si `b` es un `autoboot.txt` puesto por DashOS para estas particiones (con cualquiera de los dos por omisión).
pub fn autoboot_nuestro(b: &[u8], pi: &Pi) -> bool {
    [Defecto::Otro, Defecto::DashOS].iter().any(|&defecto| autoboot_txt(&Pi { defecto, ..*pi }).as_bytes() == b)
}

/// Un disco tal como lo ve el instalador.
#[derive(Clone, Debug)]
pub struct DiscoVisto {
    /// Su nombre corto (`nvme0`, `sata1`).
    pub nombre: String,
    /// El modelo, en llano.
    pub modelo: String,
    pub sectores: u64,
    pub sector: usize,
    pub tabla: Tabla,
    /// Lo que hay en cada partición de `tabla.particiones`, en el mismo orden.
    pub contenidos: Vec<Contenido>,
    /// Si es el disco del que arrancó DashOS (el pendrive): no se ofrece.
    pub de_arranque: bool,
}

/// Lo que se pide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pedido {
    /// El hueco libre más grande (o el que empieza en ese sector).
    Hueco(Option<u64>),
    /// Borrar el disco entero.
    DiscoEntero,
    /// Encoger esa partición (NTFS o ext2/3/4) para hacer sitio, dejando a DashOS esos bytes (0: lo que se pueda).
    Encoger(u32, u64),
    /// Sobre la partición de DashOS que ya hay.
    Reinstalar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo {
    Hueco,
    DiscoEntero,
    Reinstalar,
    Encoger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Esp {
    /// La que hay, por su número en la tabla.
    Existente(u32),
    /// Una nueva: [desde, hasta) y su GUID.
    Nueva(u64, u64, [u8; 16]),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub disco: String,
    pub sectores: u64,
    pub sector: usize,
    pub huella: u32,
    pub modo: Modo,
    /// (número de partición, nuevo final exclusivo en sectores).
    pub encoger: Option<(u32, u64)>,
    pub esp: Esp,
    /// [desde, hasta) y el GUID de la partición de DashOS.
    pub dashos: (u64, u64, [u8; 16]),
    pub disco_guid: Option<[u8; 16]>,
    pub nvram: bool,
    /// S32 (Pi 5): el arranque compartido con `autoboot.txt`, en un disco MBR. `None`: un PC.
    pub pi: Option<Pi>,
}

/// Por qué no hay plan, en llano.
pub type Motivo = String;

fn mib(s: u64, ts: usize) -> u64 {
    s * ts as u64 >> 20
}

/// Un tamaño en llano (GB con un decimal, o MB).
pub fn tamano(bytes: u64) -> String {
    if bytes >= 1 << 30 {
        let d = bytes * 10 / (1 << 30);
        format!("{},{} GB", d / 10, d % 10)
    } else {
        format!("{} MB", bytes >> 20)
    }
}

/// Lo que impide tocar algo de este disco, aunque sea solo para añadir: se mira antes que nada.
fn impedimentos(d: &DiscoVisto) -> Option<Motivo> {
    if d.de_arranque {
        return Some(String::from("es el disco desde el que ha arrancado DashOS (el pendrive)"));
    }
    match d.tabla.clase {
        Clase::GptHibrida => return Some(String::from("tiene un MBR híbrido: no se toca")),
        Clase::Mbr => return Some(String::from("tiene una tabla MBR (antigua): solo se puede instalar borrándolo entero")),
        _ => {}
    }
    None
}

/// Calcula el plan para un PC (UEFI, GPT). `guid()` da GUID nuevos al azar (de la versión 4). Es
/// `calcular_con(d, pedido, Opciones::default(), guid)`.
pub fn calcular(d: &DiscoVisto, pedido: Pedido, guid: &mut dyn FnMut() -> [u8; 16]) -> Result<Plan, Motivo> {
    calcular_con(d, pedido, Opciones::default(), guid)
}

/// Lo que se queda el sistema de archivos que se encoge (en bytes, ya con su margen, redondeado al MiB) y la unidad en
/// la que tiene que acabar (bytes: su bloque, o el sector). Para aquí todo lo que impide encogerlo, en llano.
fn lo_que_queda(c: Option<&Contenido>, tam: u64, ts: usize) -> Result<(u64, u64), Motivo> {
    match c {
        Some(Contenido::Ntfs(ntfs)) => {
            if ntfs.hibernado != Some(false) {
                return Err(String::from(
                    "Windows no se apagó del todo (está hibernado o con el inicio rápido): arranca Windows, apaga el inicio rápido y apágalo del todo, y vuelve",
                ));
            }
            if ntfs.sucio != Some(false) {
                return Err(String::from("Windows tiene una comprobación de disco pendiente: arranca Windows, deja que la haga y vuelve"));
            }
            let Some(usados) = ntfs.usados else { return Err(String::from("no se pudo saber cuánto ocupa Windows")) };
            let ocupado = usados * ntfs.cluster as u64;
            // Lo que se queda Windows: lo que usa más su margen, redondeado al MiB.
            let queda = (ocupado + MARGEN_WINDOWS).div_ceil(1 << 20) << 20;
            if queda >= tam {
                return Err(format!("Windows está casi lleno: usa {} de {} y se le deja un margen de {}", tamano(ocupado), tamano(tam), tamano(MARGEN_WINDOWS)));
            }
            Ok((queda, ts as u64))
        }
        Some(Contenido::BitLocker) => Err(String::from(
            "la partición está cifrada con BitLocker: no se puede encoger desde aquí. Desactiva BitLocker en Windows, o encógela desde Windows (Administración de discos)",
        )),
        Some(Contenido::Ext(e)) => {
            if let Some(f) = e.impide {
                return Err(format!("el sistema de archivos de Linux no se encoge desde aquí: tiene {}", f));
            }
            if e.recuperar {
                return Err(String::from(
                    "Linux no se apagó del todo (su diario tiene cambios sin aplicar: está montado o se cortó): arranca Linux, apágalo del todo y vuelve",
                ));
            }
            if e.errores || !e.limpio {
                return Err(String::from(
                    "el sistema de archivos de Linux tiene errores o no se desmontó bien: arranca Linux, deja que lo compruebe (fsck) y vuelve",
                ));
            }
            let ocupado = e.usados();
            let queda = (ocupado + MARGEN_LINUX).div_ceil(1 << 20) << 20;
            if queda >= tam {
                return Err(format!("Linux está casi lleno: usa {} de {} y se le deja un margen de {}", tamano(ocupado), tamano(tam), tamano(MARGEN_LINUX)));
            }
            Ok((queda, (e.bloque as u64).max(ts as u64)))
        }
        _ => Err(String::from("solo se encogen particiones de Windows (NTFS) o de Linux (ext2, ext3, ext4)")),
    }
}

/// Encoger: dónde acaba el sistema encogido, dónde empieza DashOS y dónde acaba su hueco. `nueva`: los sectores de la
/// partición de arranque nueva que va entre los dos (0 si no hay).
#[allow(clippy::too_many_arguments)]
fn sitio_al_encoger(d: &DiscoVisto, k: usize, fin_tabla: u64, nueva: u64, quiere: u64, alin: u64, minimo: u64) -> Result<(u64, u64, u64), Motivo> {
    let ts = d.sector;
    let p = &d.tabla.particiones[k];
    let tam = (p.hasta - p.desde) * ts as u64;
    let c = d.contenidos.get(k);
    let quien = if matches!(c, Some(Contenido::Ext(_))) { "Linux" } else { "Windows" };
    let (queda, unidad) = lo_que_queda(c, tam, ts)?;
    let nuevo_fin = (p.desde + queda / ts as u64).div_ceil(alin) * alin;
    // El hueco que queda tras lo encogido, hasta la siguiente partición.
    let siguiente = d.tabla.particiones.iter().filter(|q| q.desde >= p.hasta).map(|q| q.desde).min().unwrap_or(fin_tabla);
    let fin_hueco = siguiente / alin * alin;
    let mut desde_dashos = nuevo_fin + nueva;
    if quiere > 0 {
        let q = quiere.div_ceil(ts as u64).div_ceil(alin) * alin;
        if fin_hueco < q + nueva {
            return Err(String::from("no cabe lo pedido"));
        }
        desde_dashos = desde_dashos.max(fin_hueco - q);
    }
    if fin_hueco <= desde_dashos || fin_hueco - desde_dashos < minimo {
        return Err(format!("no hay sitio: encogiendo {} quedarían {}, y DashOS necesita {}", quien, tamano(fin_hueco.saturating_sub(nuevo_fin + nueva) * ts as u64), tamano(MINIMO_DASHOS)));
    }
    // El sistema encogido acaba justo antes de lo nuevo, en un múltiplo de su unidad (el bloque de ext4).
    let inicio = desde_dashos - nueva;
    let fin_fs = p.desde + (inicio - p.desde) * ts as u64 / unidad * unidad / ts as u64;
    Ok((fin_fs, desde_dashos, fin_hueco))
}

/// Calcula el plan con las opciones de la máquina (PC o Raspberry Pi 5) y qué arranca por omisión.
pub fn calcular_con(d: &DiscoVisto, pedido: Pedido, op: Opciones, guid: &mut dyn FnMut() -> [u8; 16]) -> Result<Plan, Motivo> {
    let ts = d.sector;
    let alin = ((1u64 << 20) / ts as u64).max(1);
    let minimo = MINIMO_DASHOS / ts as u64;
    if d.de_arranque {
        return Err(String::from("es el disco desde el que ha arrancado DashOS (el pendrive): no se instala en él"));
    }
    let base = Plan {
        disco: d.nombre.clone(),
        sectores: d.sectores,
        sector: ts,
        huella: d.tabla.huella,
        modo: Modo::Hueco,
        encoger: None,
        esp: Esp::Existente(0),
        dashos: (0, 0, [0; 16]),
        disco_guid: None,
        nvram: true,
        pi: None,
    };
    if op.maquina == Maquina::Pi5 {
        return calcular_pi(d, pedido, op, guid, base);
    }
    if pedido == Pedido::DiscoEntero {
        let t = super::gpt::tabla_vacia(d.sectores, ts, [0; 16]);
        let c = t.cabecera.unwrap();
        let esp = (c.primer_util, c.primer_util + TAMANO_ESP / ts as u64);
        let fin = (c.ultimo_util + 1) / alin * alin;
        if fin < esp.1 + minimo {
            return Err(format!("el disco es demasiado pequeño: hacen falta {} y tiene {}", tamano(MINIMO_DASHOS + TAMANO_ESP), tamano(d.sectores * ts as u64)));
        }
        return Ok(Plan { modo: Modo::DiscoEntero, esp: Esp::Nueva(esp.0, esp.1, guid()), dashos: (esp.1, fin, guid()), disco_guid: Some(guid()), ..base });
    }
    if let Some(m) = impedimentos(d) {
        return Err(m);
    }
    if d.tabla.clase == Clase::Ninguna {
        return Err(String::from("el disco no tiene tabla de particiones: solo se puede instalar borrándolo entero"));
    }
    if !d.tabla.escribible() {
        let mut m = String::from("no se escribe en este disco");
        if let Some(a) = d.tabla.avisos.first() {
            m = format!("{}: {}", m, a.trim_end_matches('.'));
        }
        return Err(m);
    }
    // La ESP de este disco, si tiene (una sola, FAT de verdad).
    let esps: Vec<&Particion> = d.tabla.particiones.iter().filter(|p| p.tipo == tipos::ESP).collect();
    let esp_existente = match esps.as_slice() {
        [] => None,
        [p] => {
            let k = d.tabla.particiones.iter().position(|q| q.numero == p.numero).unwrap();
            if !matches!(d.contenidos.get(k), Some(Contenido::Fat { bits: 16 | 32, .. })) {
                return Err(String::from("la partición de arranque EFI no es FAT16 ni FAT32: no se toca"));
            }
            Some(p.numero)
        }
        _ => return Err(String::from("tiene más de una partición de arranque EFI: no se elige cuál")),
    };
    let dashos: Vec<&Particion> = d.tabla.particiones.iter().filter(|p| p.tipo == tipos::DASHOS).collect();
    match pedido {
        Pedido::Reinstalar => {
            let [p] = dashos.as_slice() else { return Err(String::from("no hay una (y solo una) partición de DashOS")) };
            let Some(e) = esp_existente else { return Err(String::from("el disco no tiene partición de arranque EFI")) };
            Ok(Plan { modo: Modo::Reinstalar, esp: Esp::Existente(e), dashos: (p.desde, p.hasta, p.guid), ..base })
        }
        Pedido::Hueco(desde) => {
            if !dashos.is_empty() && d.tabla.copias != super::gpt::Copias::SoloDashOS {
                return Err(String::from("ya hay una partición de DashOS en este disco: elige reinstalar"));
            }
            // Con una instalación cortada (SoloDashOS), la entrada a medias se quita: el hueco se mira sin ella.
            let mut t = d.tabla.clone();
            t.particiones.retain(|p| p.tipo != tipos::DASHOS);
            let nueva_esp = if esp_existente.is_none() { TAMANO_ESP / ts as u64 } else { 0 };
            let (a, b) = elegir_hueco(&t, desde, alin, minimo + nueva_esp, ts)?;
            let esp = match esp_existente {
                Some(n) => Esp::Existente(n),
                None => Esp::Nueva(a, a + nueva_esp, guid()),
            };
            Ok(Plan { modo: Modo::Hueco, esp, dashos: (a + nueva_esp, b, guid()), ..base })
        }
        Pedido::Encoger(numero, quiere) => {
            if !dashos.is_empty() {
                return Err(String::from("ya hay una partición de DashOS en este disco: elige reinstalar"));
            }
            let Some(k) = d.tabla.particiones.iter().position(|p| p.numero == numero) else { return Err(String::from("esa partición no existe")) };
            let nueva_esp = if esp_existente.is_none() { TAMANO_ESP / ts as u64 } else { 0 };
            let (fin_fs, desde_dashos, fin_hueco) = sitio_al_encoger(d, k, d.tabla.cabecera.unwrap().ultimo_util + 1, nueva_esp, quiere, alin, minimo)?;
            let esp = match esp_existente {
                Some(n) => Esp::Existente(n),
                None => Esp::Nueva(desde_dashos - nueva_esp, desde_dashos, guid()),
            };
            Ok(Plan { modo: Modo::Encoger, encoger: Some((numero, fin_fs)), esp, dashos: (desde_dashos, fin_hueco, guid()), ..base })
        }
        Pedido::DiscoEntero => unreachable!(),
    }
}

/// El hueco libre más grande (o el que empieza en `desde`), con sitio para `necesita` sectores.
fn elegir_hueco(t: &Tabla, desde: Option<u64>, alin: u64, necesita: u64, ts: usize) -> Result<(u64, u64), Motivo> {
    let huecos = t.huecos(alin);
    let hueco = match desde {
        Some(s) => huecos.iter().copied().find(|h| h.0 == s),
        None => huecos.iter().copied().max_by_key(|h| h.1 - h.0),
    };
    let Some((a, b)) = hueco else { return Err(String::from("no hay hueco libre en el disco")) };
    if b - a < necesita {
        return Err(format!("no hay sitio: el hueco libre más grande es de {} y DashOS necesita {}", tamano((b - a) * ts as u64), tamano(necesita * ts as u64)));
    }
    Ok((a, b))
}

/// S32 (Pi 5): el plan en un disco MBR como el de Raspberry Pi OS (p1 FAT de arranque, p2 ext4). DashOS pone dos
/// primarias: su partición de arranque (FAT32, con `config.txt` y su kernel) y la suya (DashFS, tipo 0x7F); y en la
/// FAT de la partición 1 un `autoboot.txt` que elige qué arranca (ver `autoboot_txt`).
fn calcular_pi(d: &DiscoVisto, pedido: Pedido, op: Opciones, guid: &mut dyn FnMut() -> [u8; 16], base: Plan) -> Result<Plan, Motivo> {
    let ts = d.sector;
    let alin = ((1u64 << 20) / ts as u64).max(1);
    let minimo = MINIMO_DASHOS / ts as u64;
    let base = Plan { nvram: false, ..base };
    match d.tabla.clase {
        Clase::Mbr => {}
        Clase::Ninguna => return Err(String::from("el disco no tiene tabla de particiones: en la Raspberry Pi, instalar borrándolo entero aún no está hecho")),
        _ => return Err(String::from("en la Raspberry Pi, por ahora solo se instala junto a otro sistema en discos con tabla MBR (como el de Raspberry Pi OS)")),
    }
    if pedido == Pedido::DiscoEntero {
        return Err(String::from("en la Raspberry Pi, instalar borrándolo entero aún no está hecho"));
    }
    d.tabla.escribible_mbr().map_err(String::from)?;
    // La partición 1: la FAT donde el firmware busca autoboot.txt.
    let Some(k1) = d.tabla.particiones.iter().position(|p| p.numero == 1) else {
        return Err(String::from("no hay partición 1: es donde el firmware de la Pi busca autoboot.txt"));
    };
    let Some(Contenido::Fat { bits: 16 | 32, autoboot, .. }) = d.contenidos.get(k1) else {
        return Err(String::from("la partición 1 no es FAT16 ni FAT32: es donde el firmware de la Pi busca autoboot.txt, y no se toca"));
    };
    let Some(autoboot) = autoboot else { return Err(String::from("no se pudo leer la partición 1 (FAT), donde va autoboot.txt")) };
    let dashos: Vec<&Particion> = d.tabla.particiones.iter().filter(|p| p.mbr && p.tipo[0] == tipos_mbr::DASHOS).collect();
    let ya_hay = || String::from("ya hay un autoboot.txt en la partición 1 (alguien eligió ya qué arranca): no se pisa. Si sabes qué hace, quítalo desde Linux y vuelve");
    if let Pedido::Reinstalar = pedido {
        let [p] = dashos.as_slice() else { return Err(String::from("no hay una (y solo una) partición de DashOS")) };
        let arr: Vec<&Particion> = d
            .tabla
            .particiones
            .iter()
            .enumerate()
            .filter(|(k, q)| q.numero != 1 && matches!(d.contenidos.get(*k), Some(Contenido::Fat { etiqueta, .. }) if etiqueta == ETIQUETA_ARRANQUE_PI))
            .map(|(_, q)| q)
            .collect();
        let [a] = arr.as_slice() else { return Err(String::from("no hay una (y solo una) partición de arranque de DashOS")) };
        let pi = Pi { fat_linux: 1, fat_dashos: a.numero, dashos: p.numero, defecto: op.defecto };
        if let Some(b) = autoboot {
            if !autoboot_nuestro(b, &pi) {
                return Err(ya_hay());
            }
        }
        return Ok(Plan { modo: Modo::Reinstalar, esp: Esp::Existente(a.numero), dashos: (p.desde, p.hasta, [0; 16]), pi: Some(pi), ..base });
    }
    if !dashos.is_empty() {
        return Err(String::from("ya hay una partición de DashOS en este disco: elige reinstalar"));
    }
    if autoboot.is_some() {
        return Err(ya_hay());
    }
    let libres = d.tabla.casillas_libres();
    let [fat_num, ds_num, ..] = libres.as_slice() else {
        return Err(format!(
            "el MBR ya tiene {} particiones y solo admite cuatro: no caben las dos de DashOS (su arranque y su sistema)",
            4 - libres.len()
        ));
    };
    let pi = Pi { fat_linux: 1, fat_dashos: *fat_num, dashos: *ds_num, defecto: op.defecto };
    let nueva = TAMANO_ARRANQUE_PI / ts as u64;
    let fin_tabla = d.sectores.min(MBR_MAX);
    match pedido {
        Pedido::Hueco(desde) => {
            let (a, b) = elegir_hueco(&d.tabla, desde, alin, minimo + nueva, ts)?;
            Ok(Plan { modo: Modo::Hueco, esp: Esp::Nueva(a, a + nueva, guid()), dashos: (a + nueva, b, guid()), pi: Some(pi), ..base })
        }
        Pedido::Encoger(numero, quiere) => {
            let Some(k) = d.tabla.particiones.iter().position(|p| p.numero == numero) else { return Err(String::from("esa partición no existe")) };
            if numero == 1 {
                return Err(String::from("la partición 1 es la de arranque de la Pi: no se encoge"));
            }
            let (fin_fs, desde_dashos, fin_hueco) = sitio_al_encoger(d, k, fin_tabla, nueva, quiere, alin, minimo)?;
            Ok(Plan {
                modo: Modo::Encoger,
                encoger: Some((numero, fin_fs)),
                esp: Esp::Nueva(desde_dashos - nueva, desde_dashos, guid()),
                dashos: (desde_dashos, fin_hueco, guid()),
                pi: Some(pi),
                ..base
            })
        }
        Pedido::Reinstalar | Pedido::DiscoEntero => unreachable!(),
    }
}

/// Un tramo del dibujo: [desde, hasta), su nombre y si es de DashOS.
pub struct Tramo {
    pub desde: u64,
    pub hasta: u64,
    pub nombre: String,
}

/// El dibujo de una fila (64 columnas) y su leyenda.
fn dibujar(out: &mut String, titulo: &str, tramos: &[Tramo], sectores: u64, ts: usize) {
    const ANCHO: u64 = 64;
    let mut fila = [b'.'; ANCHO as usize];
    let letras = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    // Cada tramo, al menos una columna, y sin tapar al de antes (los pequeños, como la ESP, se ven).
    let mut ocupada = 0usize;
    for (i, t) in tramos.iter().enumerate() {
        let a = ((t.desde as u128 * ANCHO as u128 / sectores as u128) as usize).max(ocupada).min(ANCHO as usize - 1);
        let b = (((t.hasta as u128 * ANCHO as u128).div_ceil(sectores as u128)) as usize).max(a + 1).min(ANCHO as usize);
        ocupada = b;
        for c in &mut fila[a..b] {
            *c = letras[i % 26];
        }
    }
    let _ = writeln!(out, "# {}:", titulo);
    let _ = writeln!(out, "#   [{}]", core::str::from_utf8(&fila).unwrap_or(""));
    for (i, t) in tramos.iter().enumerate() {
        let _ = writeln!(out, "#   {} {} ({})", letras[i % 26] as char, t.nombre, tamano((t.hasta - t.desde) * ts as u64));
    }
    let _ = writeln!(out, "#   . libre");
}

/// Lo mismo que los dibujos, para quien lo pinte (la ventana `instalar`): comentarios que empiezan por "#=", con los
/// campos separados por tabuladores. "#= disco <nombre> <sectores> <bytes por sector>" y, por cada tramo, "#= <clase>
/// <desde> <hasta> <tamaño> <nombre>" (sectores; `hasta`, exclusivo). El Shell no los enseña.
pub fn tramos_exactos(out: &mut String, disco: &str, sectores: u64, clases: &[(&str, &[Tramo])], ts: usize) {
    let _ = writeln!(out, "#= disco\t{}\t{}\t{}", disco, sectores, ts);
    for (clase, tramos) in clases {
        for t in tramos.iter() {
            let _ = writeln!(out, "#= {}\t{}\t{}\t{}\t{}", clase, t.desde, t.hasta, tamano((t.hasta - t.desde) * ts as u64), t.nombre);
        }
    }
}

/// El nombre en llano de una partición con lo que tiene dentro.
pub fn nombre_particion(p: &Particion, c: Option<&Contenido>) -> String {
    let tipo = if p.mbr { tipos_mbr::nombre(p.tipo[0]) } else { tipos::nombre(&p.tipo) };
    let mut s = format!("{}: {}", p.numero, tipo);
    if let Some(c) = c {
        let _ = write!(s, ", {}", c.nombre());
        match c {
            Contenido::Ntfs(n) if !n.etiqueta.is_empty() => {
                let _ = write!(s, " \"{}\"", n.etiqueta);
            }
            Contenido::Fat { etiqueta, .. } if !etiqueta.is_empty() && etiqueta != "NO NAME" => {
                let _ = write!(s, " \"{}\"", etiqueta);
            }
            Contenido::Ext(e) if !e.etiqueta.is_empty() => {
                let _ = write!(s, " \"{}\"", e.etiqueta);
            }
            _ => {}
        }
    }
    if !p.nombre.is_empty() {
        let _ = write!(s, " ({})", p.nombre);
    }
    s
}

/// Si es una partición de DashOS (GPT o MBR).
pub fn es_dashos(q: &Particion) -> bool {
    if q.mbr { q.tipo[0] == tipos_mbr::DASHOS } else { q.tipo == tipos::DASHOS }
}

/// El plan en texto, con su dibujo antes y después y lo que se pierde.
pub fn texto(p: &Plan, d: &DiscoVisto) -> String {
    let ts = p.sector;
    let mut s = String::new();
    let _ = writeln!(s, "# Plan de instalación de DashOS (S32). Revísalo: hasta que lo confirmes no se escribe nada.");
    let _ = writeln!(s, "# Disco {} ({}), {}.", d.nombre, d.modelo, tamano(d.sectores * ts as u64));
    let mut antes: Vec<Tramo> = Vec::new();
    for (k, q) in d.tabla.particiones.iter().enumerate() {
        antes.push(Tramo { desde: q.desde, hasta: q.hasta, nombre: nombre_particion(q, d.contenidos.get(k)) });
    }
    antes.sort_by_key(|t| t.desde);
    let mut despues: Vec<Tramo> = Vec::new();
    match p.modo {
        Modo::DiscoEntero => {}
        _ => {
            for (k, q) in d.tabla.particiones.iter().enumerate() {
                if es_dashos(q) {
                    continue;
                }
                let mut hasta = q.hasta;
                let mut nombre = nombre_particion(q, d.contenidos.get(k));
                if let Some((n, f)) = p.encoger {
                    if n == q.numero {
                        hasta = f;
                        nombre = format!("{}, encogida", nombre);
                    }
                }
                despues.push(Tramo { desde: q.desde, hasta, nombre });
            }
        }
    }
    if let Esp::Nueva(a, b, _) = p.esp {
        let nombre = match p.pi {
            Some(pi) => format!("{}: nueva: arranque de DashOS, FAT32", pi.fat_dashos),
            None => String::from("nueva: partición de arranque EFI, FAT32"),
        };
        despues.push(Tramo { desde: a, hasta: b, nombre });
    }
    let nombre = match p.pi {
        Some(pi) => format!("{}: nueva: DashOS, DashFS", pi.dashos),
        None => String::from("nueva: DashOS, DashFS"),
    };
    despues.push(Tramo { desde: p.dashos.0, hasta: p.dashos.1, nombre });
    despues.sort_by_key(|t| t.desde);
    dibujar(&mut s, "Antes", &antes, d.sectores, ts);
    dibujar(&mut s, "Después", &despues, d.sectores, ts);
    tramos_exactos(&mut s, &d.nombre, d.sectores, &[("antes", &antes), ("despues", &despues)], ts);
    // Lo menos que puede tener DashOS (para el deslizador de la ventana al encoger).
    let _ = writeln!(s, "#= dashos-minimo\t{}", MINIMO_DASHOS);
    let _ = writeln!(s, "# Lo que se hace:");
    match p.modo {
        Modo::DiscoEntero => {
            let _ = writeln!(s, "#   - SE BORRA EL DISCO ENTERO: todo lo que tiene se pierde y no se puede recuperar.");
        }
        Modo::Reinstalar => {
            let _ = writeln!(s, "#   - Se borra la partición de DashOS que hay y se instala de nuevo: lo que tenía se pierde.");
        }
        Modo::Encoger => {
            let (n, f) = p.encoger.unwrap();
            let k = d.tabla.particiones.iter().position(|q| q.numero == n).unwrap();
            let q = &d.tabla.particiones[k];
            let quien = match d.contenidos.get(k) {
                Some(Contenido::Ext(_)) => "de Linux",
                _ => "de Windows",
            };
            let _ = writeln!(s, "#   - Se encoge la partición {} {} de {} a {} (sus ficheros no se tocan).", n, quien, tamano((q.hasta - q.desde) * ts as u64), tamano((f - q.desde) * ts as u64));
        }
        Modo::Hueco => {
            let _ = writeln!(s, "#   - Se usa el espacio libre: ninguna partición de antes cambia.");
        }
    }
    match (p.esp, p.pi) {
        (Esp::Existente(n), None) => {
            let _ = writeln!(s, "#   - En la partición de arranque EFI ({}) se añade la carpeta EFI\\DashOS; lo demás no se toca.", n);
        }
        (Esp::Nueva(..), None) => {
            let _ = writeln!(s, "#   - Se crea una partición de arranque EFI con el cargador de DashOS.");
        }
        (Esp::Existente(n), Some(_)) => {
            let _ = writeln!(s, "#   - En la partición de arranque de DashOS ({}) se ponen de nuevo config.txt y el kernel.", n);
        }
        (Esp::Nueva(a, b, _), Some(pi)) => {
            let _ = writeln!(s, "#   - Se crea la partición de arranque de DashOS ({}, FAT32 de {}) con config.txt y el kernel.", pi.fat_dashos, tamano((b - a) * ts as u64));
        }
    }
    let _ = writeln!(s, "#   - Se crea la partición de DashOS de {} y se copia el sistema.", tamano((p.dashos.1 - p.dashos.0) * ts as u64));
    if p.nvram {
        let _ = writeln!(s, "#   - Se añade \"DashOS\" al menú de arranque del ordenador (al final: el que arranca ahora sigue igual), y el");
        let _ = writeln!(s, "#     próximo arranque será DashOS, una vez.");
    }
    if let Some(pi) = p.pi {
        let _ = writeln!(s, "#   - En la partición {} (la de arranque de Linux) se añade autoboot.txt, y nada más:", pi.fat_linux);
        match pi.defecto {
            Defecto::Otro => {
                let _ = writeln!(s, "#     arranca Linux, como ahora. Para entrar en DashOS una vez, desde Linux: sudo reboot \"0 tryboot\"");
            }
            Defecto::DashOS => {
                let _ = writeln!(s, "#     arranca DashOS. AVISO: DashOS aún no sabe pedir el arranque de Linux; para volver a Linux hay que");
                let _ = writeln!(s, "#     cambiar autoboot.txt desde otro ordenador (boot_partition={} en [all]).", pi.fat_linux);
            }
        }
        let _ = writeln!(s, "#   - La tabla MBR se escribe de una vez (un sector); su firma, que Linux usa para encontrar su raíz, no cambia.");
    }
    let _ = writeln!(s, "#   - Antes de escribir se guarda una copia de las tablas de particiones.");
    for a in &d.tabla.avisos {
        let _ = writeln!(s, "# Aviso: {}", a);
    }
    for (k, c) in d.contenidos.iter().enumerate() {
        if let Contenido::Ntfs(n) = c {
            if n.hibernado == Some(true) {
                let _ = writeln!(s, "# Aviso: el Windows de la partición {} está hibernado (o con el inicio rápido): no se toca.", d.tabla.particiones[k].numero);
            }
        }
        if let Contenido::BitLocker = c {
            let _ = writeln!(s, "# Aviso: la partición {} está cifrada con BitLocker: no se toca.", d.tabla.particiones[k].numero);
        }
    }
    let _ = writeln!(s, "dashos-plan 1");
    let _ = writeln!(s, "disco {}", p.disco);
    let _ = writeln!(s, "sectores {}", p.sectores);
    let _ = writeln!(s, "sector {}", p.sector);
    let _ = writeln!(s, "huella {:08x}", p.huella);
    let modo = match p.modo {
        Modo::Hueco => "hueco",
        Modo::DiscoEntero => "disco-entero",
        Modo::Reinstalar => "reinstalar",
        Modo::Encoger => "encoger",
    };
    let _ = writeln!(s, "modo {}", modo);
    if let Some((n, f)) = p.encoger {
        let _ = writeln!(s, "encoger {} {}", n, f);
    }
    let mut g = String::new();
    match p.esp {
        Esp::Existente(n) => {
            let _ = writeln!(s, "esp existente {}", n);
        }
        Esp::Nueva(a, b, guid) => {
            guid_texto(&guid, &mut g);
            let _ = writeln!(s, "esp nueva {} {} {}", a, b, g);
        }
    }
    g.clear();
    guid_texto(&p.dashos.2, &mut g);
    let _ = writeln!(s, "dashos {} {} {}", p.dashos.0, p.dashos.1, g);
    if let Some(dg) = p.disco_guid {
        g.clear();
        guid_texto(&dg, &mut g);
        let _ = writeln!(s, "disco-guid {}", g);
    }
    let _ = writeln!(s, "nvram {}", if p.nvram { "si" } else { "no" });
    if let Some(pi) = p.pi {
        let _ = writeln!(s, "pi {} {} {} {}", pi.fat_linux, pi.fat_dashos, pi.dashos, if pi.defecto == Defecto::DashOS { "dashos" } else { "linux" });
    }
    let _ = mib;
    s
}

/// Lee un plan en texto. Desconfía: cualquier línea que no se entienda, o que falte algo, y no hay plan.
pub fn leer(t: &str) -> Result<Plan, Motivo> {
    let mut p = Plan {
        disco: String::new(),
        sectores: 0,
        sector: 0,
        huella: 0,
        modo: Modo::Hueco,
        encoger: None,
        esp: Esp::Existente(0),
        dashos: (0, 0, [0; 16]),
        disco_guid: None,
        nvram: true,
        pi: None,
    };
    let mut visto = 0u32;
    let num = |s: Option<&str>| s.and_then(|x| x.parse::<u64>().ok()).ok_or_else(|| String::from("número que no vale"));
    let guid = |s: Option<&str>| s.and_then(guid_de_texto).ok_or_else(|| String::from("GUID que no vale"));
    if t.len() > 64 * 1024 {
        return Err(String::from("el plan es demasiado largo"));
    }
    for linea in t.lines() {
        let l = linea.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut c = l.split_ascii_whitespace();
        let clave = c.next().unwrap();
        let bit = match clave {
            "dashos-plan" => {
                if c.next() != Some("1") {
                    return Err(String::from("versión de plan desconocida"));
                }
                1
            }
            "disco" => {
                let n = c.next().ok_or("falta el disco")?;
                if n.len() > 16 || !n.bytes().all(|b| b.is_ascii_alphanumeric()) {
                    return Err(String::from("nombre de disco que no vale"));
                }
                p.disco = String::from(n);
                2
            }
            "sectores" => {
                p.sectores = num(c.next())?;
                4
            }
            "sector" => {
                p.sector = num(c.next())? as usize;
                8
            }
            "huella" => {
                p.huella = c.next().and_then(|x| u32::from_str_radix(x, 16).ok()).ok_or("huella que no vale")?;
                16
            }
            "modo" => {
                p.modo = match c.next() {
                    Some("hueco") => Modo::Hueco,
                    Some("disco-entero") => Modo::DiscoEntero,
                    Some("reinstalar") => Modo::Reinstalar,
                    Some("encoger") => Modo::Encoger,
                    _ => return Err(String::from("modo desconocido")),
                };
                32
            }
            "encoger" => {
                p.encoger = Some((num(c.next())? as u32, num(c.next())?));
                64
            }
            "esp" => {
                p.esp = match c.next() {
                    Some("existente") => Esp::Existente(num(c.next())? as u32),
                    Some("nueva") => Esp::Nueva(num(c.next())?, num(c.next())?, guid(c.next())?),
                    _ => return Err(String::from("esp que no vale")),
                };
                128
            }
            "dashos" => {
                p.dashos = (num(c.next())?, num(c.next())?, guid(c.next())?);
                256
            }
            "disco-guid" => {
                p.disco_guid = Some(guid(c.next())?);
                512
            }
            "nvram" => {
                p.nvram = match c.next() {
                    Some("si") => true,
                    Some("no") => false,
                    _ => return Err(String::from("nvram: si o no")),
                };
                1024
            }
            "pi" => {
                let mut casilla = || num(c.next()).and_then(|n| if (1..=4).contains(&n) { Ok(n as u32) } else { Err(String::from("casilla del MBR que no vale")) });
                let (fat_linux, fat_dashos, dashos) = (casilla()?, casilla()?, casilla()?);
                let defecto = match c.next() {
                    Some("linux") => Defecto::Otro,
                    Some("dashos") => Defecto::DashOS,
                    _ => return Err(String::from("pi: qué arranca por omisión, linux o dashos")),
                };
                p.pi = Some(Pi { fat_linux, fat_dashos, dashos, defecto });
                2048
            }
            _ => return Err(format!("línea que no se entiende: {}", clave)),
        };
        if c.next().is_some() {
            return Err(format!("sobra algo en la línea de {}", clave));
        }
        if visto & bit != 0 {
            return Err(format!("{} repetido", clave));
        }
        visto |= bit;
    }
    let obligatorio = 1 | 2 | 4 | 8 | 16 | 32 | 128 | 256 | 1024;
    if visto & obligatorio != obligatorio {
        return Err(String::from("al plan le falta algo"));
    }
    if (p.modo == Modo::Encoger) != p.encoger.is_some() || (p.modo == Modo::DiscoEntero) != p.disco_guid.is_some() {
        return Err(String::from("el plan no es coherente"));
    }
    if !(512..=4096).contains(&p.sector) || !p.sector.is_power_of_two() || p.dashos.0 >= p.dashos.1 || p.dashos.1 > p.sectores {
        return Err(String::from("el plan no es coherente"));
    }
    if let Esp::Nueva(a, b, _) = p.esp {
        if a >= b || b > p.sectores || (a < p.dashos.1 && p.dashos.0 < b) {
            return Err(String::from("el plan no es coherente"));
        }
    }
    if let Some(pi) = p.pi {
        if p.nvram || p.modo == Modo::DiscoEntero || pi.fat_linux == pi.fat_dashos || pi.fat_linux == pi.dashos || pi.fat_dashos == pi.dashos {
            return Err(String::from("el plan no es coherente"));
        }
    }
    Ok(p)
}

/// Comprueba que el plan casa con el disco tal como está ahora (que no cambió desde que se calculó) y que es lo que
/// saldría de calcularlo otra vez (no se fía de un plan escrito a mano que pise algo).
pub fn comprobar(p: &Plan, d: &DiscoVisto) -> Result<(), Motivo> {
    if p.disco != d.nombre || p.sectores != d.sectores || p.sector != d.sector {
        return Err(String::from("el plan es de otro disco"));
    }
    if p.huella != d.tabla.huella {
        return Err(String::from("el disco ha cambiado desde que se hizo el plan: hazlo de nuevo"));
    }
    if d.de_arranque {
        return Err(String::from("es el disco desde el que ha arrancado DashOS"));
    }
    // Se recalcula con lo mismo y se compara lo que importa (los GUID nuevos son los del plan).
    let pedido = match p.modo {
        Modo::Hueco => Pedido::Hueco(Some(match p.esp {
            Esp::Nueva(a, _, _) => a,
            Esp::Existente(_) => p.dashos.0,
        })),
        Modo::DiscoEntero => Pedido::DiscoEntero,
        Modo::Reinstalar => Pedido::Reinstalar,
        Modo::Encoger => Pedido::Encoger(p.encoger.unwrap().0, 0),
    };
    let mut guids = [p.dashos.2, p.dashos.2, p.dashos.2].into_iter();
    let op = match p.pi {
        Some(pi) => Opciones { maquina: Maquina::Pi5, defecto: pi.defecto },
        None => Opciones::default(),
    };
    let otro = calcular_con(d, pedido, op, &mut || guids.next().unwrap_or([0; 16]))?;
    let ok = match p.modo {
        // En hueco y encoger el plan puede dejar a DashOS menos sitio que todo (empieza más tarde), nunca más.
        Modo::Hueco | Modo::Encoger => p.dashos.1 == otro.dashos.1 && p.dashos.0 >= otro.dashos.0 && p.dashos.1 - p.dashos.0 >= MINIMO_DASHOS / p.sector as u64,
        _ => p.dashos.0 == otro.dashos.0 && p.dashos.1 == otro.dashos.1,
    };
    let esp_ok = match (p.esp, otro.esp) {
        (Esp::Existente(a), Esp::Existente(b)) => a == b,
        // Encoger: la partición de arranque nueva, del mismo tamaño, entre lo encogido y DashOS.
        (Esp::Nueva(a, b, _), Esp::Nueva(c, e, _)) if p.modo == Modo::Encoger => b - a == e - c && p.encoger.is_some_and(|(_, f)| a >= f) && b <= p.dashos.0,
        (Esp::Nueva(a, b, _), Esp::Nueva(c, e, _)) => a == c && b == e,
        _ => false,
    };
    let enc_ok = match (p.encoger, otro.encoger) {
        (None, None) => true,
        // Encoger: nunca por debajo de lo que dejaría el cálculo (lo usado más el margen).
        (Some((n, f)), Some((m, g))) => n == m && f >= g && f <= p.dashos.0,
        _ => false,
    };
    if !ok || !esp_ok || !enc_ok || p.pi != otro.pi {
        return Err(String::from("el plan no casa con el disco: pisa algo o no deja sitio"));
    }
    Ok(())
}
