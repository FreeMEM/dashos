//! S32: aplicar un plan. Lo mismo en DashOS (el servicio `instalador`) y en el PC (`pc.rs`, para probar contra discos de
//! verdad): lo que depende de dónde se corre (el sistema que se copia, crecer el DashFS, las variables del firmware,
//! encoger un NTFS) lo pone quien llama (`Entorno`).
//!
//! El orden, pensado para un corte de luz en cualquier punto (S32, "Deshacer"; la prueba de cortes lo recorre entero):
//! 1. Se vuelve a leer el disco y se comprueba el plan (que el disco no cambió y que no pisa nada).
//! 2. Copia de las tablas (las dos puntas del disco y, si se encoge, el principio de esa partición), en memoria; va a la
//!    ESP y al registro.
//! 3. Encoger (si toca): lo hace el `Entorno` (ntfsresize en un dominio). Hasta aquí ninguna tabla ha cambiado.
//! 4. La partición de DashOS, aún sin entrada en la tabla: el sistema copiado al hueco y crecido hasta su final. Si se
//!    corta, el hueco sigue libre para la tabla: se puede repetir.
//! 5. La ESP: el cargador en `EFI/DashOS/` (FAT, en el orden de `fat.rs`: nunca a medias para nadie). Con disco entero
//!    o sin ESP, una nueva, formateada antes de que la tabla la nombre.
//! 6. La tabla (`gpt::escribir_gpt`, en su orden). Cortado aquí, se reconoce la instalación a medias y se puede repetir.
//! 7. La entrada del menú de arranque (NVRAM). Si falla, DashOS está instalado pero no sale en el menú: se dice.
//!
//! S32 (Pi 5, 2026-11-27), en un disco MBR como el de Raspberry Pi OS (`Plan::pi`). Los pasos 1 a 4 son los mismos (en
//! el 3, un ext2/3/4 lo encoge `Entorno::encoger_ext4` y luego se relee su superbloque: tiene que caber en su partición
//! nueva y estar limpio, o se para antes de tocar ninguna tabla). Después:
//! 5. La partición de arranque de DashOS, en el hueco y aún sin entrada en la tabla: FAT32 nueva con los ficheros de
//!    `Entorno::arranque_pi` (`config.txt`, el kernel, los árboles), la copia de las tablas y un LEEME.
//! 6. El MBR, de una vez (un sector): la partición encogida y las dos nuevas. El código de arranque y la firma del disco
//!    (Linux la usa en `PARTUUID=`) no cambian.
//! 7. `autoboot.txt` en la FAT de la partición 1 (`plan::autoboot_txt`), en el orden de `fat.rs`: o no está, o está
//!    entero. Sin él el firmware arranca la partición 1, como antes.
//! Cortado en cualquier sector, Linux arranca: antes del 6 su partición es la de antes y su ext4 cabe en ella; tras el 6
//! sin el 7, el firmware sigue en la partición 1. Y se repite: antes del 6, con el mismo pedido; después, reinstalando.

use super::disco::{Disco, guid_texto, leer_bytes};
use super::fat;
use super::gpt::{self, Nueva, NuevaMbr, tipos, tipos_mbr};
use super::nvram;
use super::plan::{self, DiscoVisto, Esp, Modo, Pi, Plan};
use super::reconocer::{self, Contenido};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Lo que pone quien aplica el plan.
pub trait Entorno {
    /// El sistema que se instala: un DashFS entero (el de `SYS:` y lo demás, como el del pendrive).
    fn sistema(&mut self) -> &[u8];
    /// El cargador de UEFI (`DASHOS.EFI`).
    fn cargador(&mut self) -> &[u8];
    /// Crece el DashFS que empieza en el sector `desde` del disco hasta el sector `hasta` (exclusivo).
    fn crecer(&mut self, d: &mut dyn Disco, desde: u64, hasta: u64) -> Result<(), String>;
    /// Encoge el NTFS de [desde, hasta) para que acabe en `nuevo_hasta`, sin mover el principio.
    fn encoger(&mut self, d: &mut dyn Disco, desde: u64, hasta: u64, nuevo_hasta: u64) -> Result<(), String>;
    /// Pone la entrada de arranque: (número de la ESP, [desde, hasta), GUID de la ESP). Devuelve el número `Boot####`.
    fn nvram(&mut self, numero: u32, desde: u64, hasta: u64, guid: &[u8; 16]) -> Result<u16, String>;
    /// Una línea del registro de lo hecho (y del avance, para la ventana).
    fn apuntar(&mut self, linea: &str);
    /// Cuánto va de un paso largo (la copia del sistema): `hecho` de `total` bytes. Por omisión, nada.
    fn avance(&mut self, _hecho: u64, _total: u64) {}
    /// Una GUID nueva al azar (para el modo disco entero, si el plan no la trae).
    fn azar(&mut self) -> u64;
    /// S32 (Pi 5 y PC con Linux): encoge el ext2/3/4 de [desde, hasta) para que acabe en `nuevo_hasta` (exclusivo), sin
    /// mover su principio. El tamaño nuevo en bytes es `(nuevo_hasta - desde) * tam_sector`, múltiplo de su bloque. Lo
    /// hace el servicio en el dominio Linux (`e2fsck -f` y `resize2fs`, con solo esa partición prestada). Se llama
    /// antes de tocar ninguna tabla, y solo si el sistema de archivos no cabe ya; después `aplicar` relee el superbloque
    /// y comprueba que cabe y que quedó limpio. Por omisión no se sabe hacer, y no se toca nada.
    fn encoger_ext4(&mut self, d: &mut dyn Disco, desde: u64, hasta: u64, nuevo_hasta: u64) -> Result<(), String> {
        let _ = (d, desde, hasta, nuevo_hasta);
        Err(String::from("este instalador aún no sabe encoger Linux (ext4): falta el dominio Linux con resize2fs"))
    }
    /// S32 (Pi 5): los ficheros de la partición de arranque de DashOS, (nombre, bytes), en su cajón raíz: `config.txt`
    /// (obligatorio: sin él el firmware de la Pi 5 no arranca esa partición), el kernel que nombra y los árboles de
    /// dispositivos. Por omisión, ninguno: en la Pi no se instala.
    fn arranque_pi(&mut self) -> Vec<(String, Vec<u8>)> {
        Vec::new()
    }
}

/// Lee lo que ve el instalador de un disco.
pub fn ver(d: &mut dyn Disco, nombre: &str, modelo: &str, de_arranque: &[u8; 16]) -> Result<DiscoVisto, String> {
    let tabla = gpt::leer(d).map_err(|e| format!("no se lee el disco: {:?}", e))?;
    let contenidos = tabla.particiones.iter().map(|p| reconocer::reconocer(d, p.desde, p.hasta)).collect();
    let es_arranque = es_de_arranque(d, &tabla, de_arranque);
    Ok(DiscoVisto { nombre: String::from(nombre), modelo: String::from(modelo), sectores: d.sectores(), sector: d.tam_sector(), tabla, contenidos, de_arranque: es_arranque })
}

/// Cómo se nombra un pendrive con MBR (la Pi 5, `tools/pendrive_pi5.py`) en el GUID de arranque de la zona en vivo
/// (byte 64 de su cabecera): un MBR no tiene GUID de partición, así que va "DashMBR\0", la firma del disco (bytes 440
/// a 443 del sector 0, tal cual) y cuatro ceros.
pub const MARCA_MBR: &[u8; 8] = b"DashMBR\0";

/// El GUID de arranque de un pendrive con MBR de firma `firma` (ver `MARCA_MBR`).
pub fn arranque_mbr(firma: u32) -> [u8; 16] {
    let mut g = [0u8; 16];
    g[..8].copy_from_slice(MARCA_MBR);
    g[8..12].copy_from_slice(&firma.to_le_bytes());
    g
}

/// Si `d` es el disco del que arrancó DashOS: con GPT, una partición con ese GUID; con MBR, la misma firma de disco
/// (`MARCA_MBR`). Ceros: no se sabe (nada lo es).
fn es_de_arranque(d: &mut dyn Disco, tabla: &gpt::Tabla, de_arranque: &[u8; 16]) -> bool {
    if *de_arranque == [0; 16] {
        return false;
    }
    if de_arranque[..8] == *MARCA_MBR && de_arranque[12..] == [0; 4] {
        return tabla.clase == gpt::Clase::Mbr && leer_bytes(d, 0, 512).is_some_and(|s0| s0[440..444] == de_arranque[8..12]);
    }
    tabla.particiones.iter().any(|p| p.guid == *de_arranque)
}

/// La copia de las tablas: las dos puntas del disco (34 y 33 sectores de 512) y, si se encoge, el primer MiB de esa
/// partición. Formato: "DashOS-tablas 1\n", y por cada trozo una línea "trozo <byte> <largo>\n" seguida de sus bytes.
pub fn copia_tablas(d: &mut dyn Disco, extra: Option<u64>) -> Result<Vec<u8>, String> {
    let ts = d.tam_sector() as u64;
    let total = d.sectores() * ts;
    let mut trozos = alloc::vec![(0u64, 34 * 512u64), (total - 33 * 512, 33 * 512)];
    if let Some(s) = extra {
        trozos.push((s * ts, 1 << 20));
    }
    let mut v = Vec::from(&b"DashOS-tablas 1\n"[..]);
    for (desde, largo) in trozos {
        let b = leer_bytes(d, desde, largo as usize).ok_or("no se leen las tablas para la copia")?;
        v.extend_from_slice(format!("trozo {} {}\n", desde, largo).as_bytes());
        v.extend_from_slice(&b);
    }
    Ok(v)
}

fn guid_de(e: &mut dyn Entorno) -> [u8; 16] {
    let (a, b) = (e.azar(), e.azar());
    let mut g = [0u8; 16];
    g[..8].copy_from_slice(&a.to_le_bytes());
    g[8..].copy_from_slice(&b.to_le_bytes());
    g[7] = (g[7] & 0x0F) | 0x40;
    g[8] = (g[8] & 0x3F) | 0x80;
    g
}

/// Aplica el plan al disco. `de_arranque` es el GUID de la partición desde la que arrancó DashOS (el pendrive).
pub fn aplicar(d: &mut dyn Disco, p: &Plan, nombre: &str, modelo: &str, de_arranque: &[u8; 16], e: &mut dyn Entorno) -> Result<(), String> {
    let ts = d.tam_sector() as u64;
    // 1.
    let v = ver(d, nombre, modelo, de_arranque)?;
    plan::comprobar(p, &v)?;
    e.apuntar(&format!("plan comprobado: disco {}, modo {:?}", p.disco, p.modo));
    // En la Pi, lo que va en su partición de arranque, antes de tocar nada.
    let ficheros_pi = match p.pi {
        Some(_) => {
            let f = e.arranque_pi();
            if !f.iter().any(|(n, _)| n.eq_ignore_ascii_case("config.txt")) {
                return Err(String::from("este instalador no trae el arranque de DashOS para la Raspberry Pi (config.txt y el kernel): no se ha tocado nada"));
            }
            f
        }
        None => Vec::new(),
    };
    // 2.
    let extra = p.encoger.and_then(|(n, _)| v.tabla.particiones.iter().find(|q| q.numero == n)).map(|q| q.desde);
    let copia = copia_tablas(d, extra)?;
    e.apuntar(&format!("copia de las tablas hecha ({} bytes)", copia.len()));
    // 3.
    if let Some((n, nuevo)) = p.encoger {
        let k = v.tabla.particiones.iter().position(|q| q.numero == n).ok_or("la partición que se encoge no está")?;
        let q = v.tabla.particiones[k].clone();
        e.apuntar(&format!("encoger la partición {}: de {} a {} sectores", n, q.hasta - q.desde, nuevo - q.desde));
        match &v.contenidos[k] {
            Contenido::Ext(x) => {
                let cabe = (nuevo - q.desde) * ts;
                if x.tamano() <= cabe {
                    e.apuntar("el ext4 ya cabe en su partición encogida (una instalación de antes lo encogió)");
                } else {
                    e.encoger_ext4(d, q.desde, q.hasta, nuevo)?;
                }
                // Que de verdad quepa y esté limpio antes de tocar la tabla.
                match reconocer::reconocer(d, q.desde, q.hasta) {
                    Contenido::Ext(y) if y.tamano() <= cabe && y.limpio && !y.recuperar && !y.errores && y.impide.is_none() => {}
                    _ => return Err(String::from("tras encogerlo, el ext4 no cabe en su partición encogida o no quedó limpio: no se ha tocado la tabla")),
                }
            }
            _ => e.encoger(d, q.desde, q.hasta, nuevo)?,
        }
        e.apuntar("encogida");
    }
    // La tabla de partida: la del disco, o una nueva (disco entero).
    let tabla = if p.modo == Modo::DiscoEntero { gpt::tabla_vacia(p.sectores, ts as usize, p.disco_guid.unwrap()) } else { v.tabla.clone() };
    // 4.
    let (a, b, guid_dashos) = p.dashos;
    copiar_sistema(d, a, b, e)?;
    if let Some(pi) = p.pi {
        return aplicar_pi(d, p, &v, pi, &copia, &ficheros_pi, e);
    }
    // 5.
    let (esp_num, esp_desde, esp_hasta, esp_guid, nueva_esp) = match p.esp {
        Esp::Existente(n) => {
            let q = tabla.particiones.iter().find(|q| q.numero == n).ok_or("la ESP no está")?;
            (n, q.desde, q.hasta, q.guid, None)
        }
        Esp::Nueva(x, y, g) => {
            e.apuntar("formateando la partición de arranque EFI nueva (FAT32)");
            fat::formatear_fat32(d, x, y, "DASHOS-EFI", e.azar() as u32).map_err(String::from)?;
            // Su número: el de la primera entrada libre de la lista (la que va a tomar en el paso 6).
            let te = tabla.cabecera.unwrap().tam_e as usize;
            let libre = (0..tabla.cabecera.unwrap().n as usize).find(|k| tabla.lista[k * te..k * te + 16].iter().all(|&c| c == 0)).ok_or("no hay entrada libre en la tabla")?;
            (libre as u32 + 1, x, y, g, Some(Nueva { tipo: tipos::ESP, guid: g, desde: x, hasta: y, nombre: "EFI system partition" }))
        }
    };
    let mut f = fat::Fat::abrir(d, esp_desde, esp_hasta).map_err(|m| format!("la partición de arranque EFI: {}", m))?;
    let cargador = e.cargador().to_vec();
    let falta = (cargador.len() + copia.len() + 64 * 1024) as u64;
    if (f.libres() as u64) * f.bytes_cluster() < falta {
        return Err(format!("no hay sitio en la partición de arranque EFI: hacen falta {} KB", falta / 1024));
    }
    let efi = f.cajon(d, 0, "EFI").map_err(String::from)?;
    let suyo = f.cajon(d, efi, "DashOS").map_err(String::from)?;
    f.poner_fichero(d, suyo, "TABLAS.BIN", &copia).map_err(String::from)?;
    f.poner_fichero(d, suyo, "DASHOS.EFI", &cargador).map_err(String::from)?;
    let mut g = String::new();
    guid_texto(&guid_dashos, &mut g);
    let leeme = format!(
        "DashOS\r\n\r\nEl cargador de DashOS (DASHOS.EFI) y la copia de las tablas de particiones de antes de instalarlo\r\n(TABLAS.BIN). DashOS esta en la particion {}.\r\nNada de esta carpeta es de otro sistema; lo de las demas carpetas no se ha tocado.\r\n",
        g
    );
    f.poner_fichero(d, suyo, "LEEME.TXT", leeme.as_bytes()).map_err(String::from)?;
    e.apuntar("cargador puesto en EFI\\DashOS de la partición de arranque EFI");
    // 6.
    if p.modo != Modo::Reinstalar {
        let mut nuevas = Vec::new();
        if let Some(n) = nueva_esp {
            nuevas.push(n);
        }
        nuevas.push(Nueva { tipo: tipos::DASHOS, guid: guid_dashos, desde: a, hasta: b, nombre: "DashOS" });
        // Una instalación cortada a medias deja una entrada de DashOS en una copia: se quita y se pone la buena.
        let quitar = tabla.copias == gpt::Copias::SoloDashOS;
        // Encoger: la partición encogida, en la misma escritura que la de DashOS.
        let tabla = match p.encoger {
            Some((n, f)) => gpt::con_encogida(&tabla, n, f).map_err(|f| format!("la tabla con la partición encogida: {:?}", f))?,
            None => tabla,
        };
        let lista = gpt::lista_nueva(&tabla, &nuevas, quitar).map_err(|f| format!("la tabla nueva: {:?}", f))?;
        if p.modo == Modo::DiscoEntero {
            // El MBR protector, primero: sin él nadie mira la GPT; con él y sin GPT buena, nadie usa el disco.
            d.escribir(0, &gpt::mbr_protector(p.sectores, ts as usize)).map_err(|_| "no se pudo escribir el MBR")?;
        }
        gpt::escribir_gpt(d, &tabla, &lista).map_err(|f| format!("escribiendo la tabla: {:?}", f))?;
        e.apuntar("tabla de particiones escrita (las dos copias)");
        let otra = gpt::leer(d).map_err(|_| "no se relee la tabla")?;
        if otra.copias != gpt::Copias::Iguales || !otra.particiones.iter().any(|q| q.guid == guid_dashos && q.tipo == tipos::DASHOS) {
            return Err(String::from("la tabla escrita no se lee bien"));
        }
    }
    // 7.
    if p.nvram {
        match e.nvram(esp_num, esp_desde, esp_hasta, &esp_guid) {
            Ok(n) => e.apuntar(&format!("entrada {} \"DashOS\" en el menú de arranque del firmware ({}), y es la del próximo arranque", nvram::nombre_boot(n), nvram::CAMINO)),
            Err(m) => {
                e.apuntar(&format!("AVISO: DashOS está instalado, pero no se pudo añadir al menú de arranque: {}", m));
                return Err(format!("instalado, pero sin entrada en el menú de arranque: {}", m));
            }
        }
    }
    e.apuntar("instalación terminada");
    Ok(())
}

/// Prepara lo de NVRAM para `Entorno::nvram`: con las entradas que hay y el `BootOrder`, lo que hay que escribir. Ver
/// `nvram::decidir`.
pub fn entrada_nvram(numero: u32, desde: u64, hasta: u64, guid: &[u8; 16]) -> Vec<u8> {
    nvram::opcion(nvram::DESCRIPCION, numero, desde, hasta, guid, nvram::CAMINO)
}

/// Paso 4: el sistema copiado al principio de [a, b) y crecido hasta `b`.
fn copiar_sistema(d: &mut dyn Disco, a: u64, b: u64, e: &mut dyn Entorno) -> Result<(), String> {
    let ts = d.tam_sector() as u64;
    let sistema = e.sistema().to_vec();
    if sistema.len() as u64 > (b - a) * ts {
        return Err(String::from("el sistema no cabe en la partición"));
    }
    if sistema.len() < 8 || (&sistema[..8] != b"DashFS\0\0" && &sistema[..8] != b"RedoxFS\0") {
        return Err(String::from("el sistema que se instala no es un DashFS"));
    }
    e.apuntar(&format!("copiando el sistema ({} KB) a los sectores {}..{}", sistema.len() / 1024, a, b));
    let trozo = (1usize << 20).next_multiple_of(ts as usize);
    for (k, t) in sistema.chunks(trozo).enumerate() {
        let mut t = t.to_vec();
        t.resize((t.len() as u64).div_ceil(ts) as usize * ts as usize, 0);
        d.escribir(a + (k * trozo) as u64 / ts, &t).map_err(|_| "no se pudo escribir el sistema")?;
        e.avance(((k + 1) * trozo).min(sistema.len()) as u64, sistema.len() as u64);
    }
    d.vaciar().map_err(|_| "no se pudo escribir el sistema")?;
    e.crecer(d, a, b)?;
    e.apuntar("sistema copiado y crecido hasta el final de su partición");
    Ok(())
}

/// S32 (Pi 5): los pasos 5 a 7 en un disco MBR (ver la cabecera del módulo).
fn aplicar_pi(d: &mut dyn Disco, p: &Plan, v: &DiscoVisto, pi: Pi, copia: &[u8], ficheros: &[(String, Vec<u8>)], e: &mut dyn Entorno) -> Result<(), String> {
    let (a, b, _) = p.dashos;
    // 5.
    let (fd, fh) = match p.esp {
        Esp::Nueva(x, y, g) => {
            e.apuntar("formateando la partición de arranque de DashOS (FAT32)");
            fat::formatear_fat32(d, x, y, plan::ETIQUETA_ARRANQUE_PI, u32::from_le_bytes([g[0], g[1], g[2], g[3]])).map_err(String::from)?;
            (x, y)
        }
        Esp::Existente(n) => {
            let q = v.tabla.particiones.iter().find(|q| q.numero == n).ok_or("la partición de arranque de DashOS no está")?;
            (q.desde, q.hasta)
        }
    };
    let mut f = fat::Fat::abrir(d, fd, fh).map_err(|m| format!("la partición de arranque de DashOS: {}", m))?;
    let falta = ficheros.iter().map(|(_, x)| x.len() as u64).sum::<u64>() + copia.len() as u64 + 64 * 1024;
    if (f.libres() as u64) * f.bytes_cluster() < falta {
        return Err(format!("no hay sitio en la partición de arranque de DashOS: hacen falta {} KB", falta / 1024));
    }
    for (nombre, datos) in ficheros {
        f.poner_fichero(d, 0, nombre, datos).map_err(|m| format!("{}: {}", nombre, m))?;
    }
    f.poner_fichero(d, 0, "TABLAS.BIN", copia).map_err(String::from)?;
    let leeme = format!(
        "DashOS\r\n\r\nLa particion de arranque de DashOS en la Raspberry Pi 5 (config.txt y el kernel) y la copia de las tablas\r\nde particiones de antes de instalarlo (TABLAS.BIN). DashOS esta en la particion {}. Lo elige autoboot.txt,\r\nen la particion {}: para arrancar DashOS una vez desde Linux, sudo reboot \"0 tryboot\".\r\n",
        pi.dashos, pi.fat_linux
    );
    f.poner_fichero(d, 0, "LEEME.TXT", leeme.as_bytes()).map_err(String::from)?;
    e.apuntar(&format!("partición de arranque de DashOS lista ({} ficheros)", ficheros.len()));
    // 6.
    if p.modo != Modo::Reinstalar {
        let ts = d.tam_sector();
        let mut s0 = alloc::vec![0u8; ts];
        d.leer(0, &mut s0).map_err(|_| "no se lee el MBR")?;
        let nuevas = [
            NuevaMbr { numero: pi.fat_dashos, tipo: tipos_mbr::FAT32_LBA, desde: fd, hasta: fh },
            NuevaMbr { numero: pi.dashos, tipo: tipos_mbr::DASHOS, desde: a, hasta: b },
        ];
        let nuevo = gpt::mbr_nuevo(&v.tabla, &s0, p.encoger, &nuevas).map_err(|f| format!("el MBR nuevo: {:?}", f))?;
        gpt::escribir_mbr(d, &nuevo).map_err(|f| format!("escribiendo el MBR: {:?}", f))?;
        e.apuntar("tabla MBR escrita");
        let t = gpt::leer(d).map_err(|_| "no se relee la tabla")?;
        let esta = |n: u32, desde: u64, hasta: u64| t.particiones.iter().any(|q| q.numero == n && q.desde == desde && q.hasta == hasta);
        if t.clase != gpt::Clase::Mbr || !esta(pi.fat_dashos, fd, fh) || !esta(pi.dashos, a, b) {
            return Err(String::from("la tabla escrita no se lee bien"));
        }
    }
    // 7.
    let q1 = v.tabla.particiones.iter().find(|q| q.numero == pi.fat_linux).ok_or("la partición de arranque de Linux no está")?;
    let mut f1 = fat::Fat::abrir(d, q1.desde, q1.hasta).map_err(|m| format!("la partición de arranque de Linux: {}", m))?;
    let txt = plan::autoboot_txt(&pi);
    let antes = match f1.buscar(d, 0, "autoboot.txt").ok_or("no se lee la partición de arranque de Linux")? {
        None => None,
        Some(x) => Some(f1.leer(d, &x).ok_or("no se lee autoboot.txt")?),
    };
    match antes {
        Some(b) if b == txt.as_bytes() => {}
        Some(b) if !plan::autoboot_nuestro(&b, &pi) => {
            return Err(String::from("ya hay un autoboot.txt que no es de DashOS: no se pisa (DashOS está instalado, pero el firmware no lo elegirá)"));
        }
        _ => f1.poner_fichero(d, 0, "autoboot.txt", txt.as_bytes()).map_err(|m| format!("autoboot.txt: {}", m))?,
    }
    e.apuntar(&format!(
        "autoboot.txt en la partición {}: arranca {} por omisión; la otra, una vez, con reboot \"0 tryboot\"",
        pi.fat_linux,
        if pi.defecto == plan::Defecto::DashOS { "DashOS" } else { "Linux" }
    ));
    e.apuntar("instalación terminada");
    Ok(())
}
