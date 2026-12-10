//! Las pruebas del instalador en el PC: `rustc --edition 2024 --test usuario/src/instalador/pruebas.rs`. Discos en
//! memoria (dispersos: un disco de 64 GB solo guarda lo escrito), tablas rotas a propósito, cortes de luz en cada
//! escritura, FAT con nombres largos y planes escritos a mano que intentan pisar algo.
//!
//! Con `DASHOS_DISCO=<imagen cruda>` (por ejemplo una capa de qcow2 exportada con qemu-storage-daemon), la prueba
//! `disco_de_verdad` lee ese disco y escribe en la salida lo que ve (no escribe nada).

extern crate alloc;

#[path = "ajustes.rs"]
#[allow(dead_code)]
mod ajustes;
#[path = "aplicar.rs"]
#[allow(dead_code)]
mod aplicar;
#[path = "../cuentas.rs"]
#[allow(dead_code)]
mod cuentas;
#[path = "disco.rs"]
#[allow(dead_code)]
mod disco;
#[path = "fat.rs"]
#[allow(dead_code)]
mod fat;
#[path = "gpt.rs"]
#[allow(dead_code)]
mod gpt;
#[path = "nvram.rs"]
#[allow(dead_code)]
mod nvram;
#[path = "plan.rs"]
#[allow(dead_code)]
mod plan;
#[path = "reconocer.rs"]
#[allow(dead_code)]
mod reconocer;

use disco::Disco;
use gpt::{Copias, Nueva, tipos};
use plan::{DiscoVisto, Esp, Modo, Pedido};
use std::collections::BTreeMap;

/// Un disco disperso en memoria.
struct Disperso {
    sectores: u64,
    sector: usize,
    datos: BTreeMap<u64, Vec<u8>>,
    corte: Option<usize>,
    escrituras: usize,
}

impl Disperso {
    fn nuevo(bytes: u64) -> Self {
        Disperso { sectores: bytes / 512, sector: 512, datos: BTreeMap::new(), corte: None, escrituras: 0 }
    }
}

impl Disco for Disperso {
    fn tam_sector(&self) -> usize {
        self.sector
    }
    fn sectores(&self) -> u64 {
        self.sectores
    }
    fn leer(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), ()> {
        let n = (buf.len() / self.sector) as u64;
        if buf.len() % self.sector != 0 || lba + n > self.sectores {
            return Err(());
        }
        for i in 0..n {
            let b = &mut buf[i as usize * self.sector..][..self.sector];
            match self.datos.get(&(lba + i)) {
                Some(s) => b.copy_from_slice(s),
                None => b.fill(0),
            }
        }
        Ok(())
    }
    fn escribir(&mut self, lba: u64, buf: &[u8]) -> Result<(), ()> {
        let n = (buf.len() / self.sector) as u64;
        if buf.len() % self.sector != 0 || lba + n > self.sectores {
            return Err(());
        }
        // El corte cuenta sectores: así cae también en mitad de una escritura de varios.
        for i in 0..n {
            if let Some(c) = self.corte.as_mut() {
                if *c == 0 {
                    return Err(());
                }
                *c -= 1;
            }
            self.escrituras += 1;
            self.datos.insert(lba + i, buf[i as usize * self.sector..][..self.sector].to_vec());
        }
        Ok(())
    }
    fn vaciar(&mut self) -> Result<(), ()> {
        Ok(())
    }
}

const GB: u64 = 1 << 30;
const MIB: u64 = 2048;

fn guid(n: u8) -> [u8; 16] {
    let mut g = [n; 16];
    g[7] = 0x40 | (n & 0xF);
    g
}

/// Un disco con GPT y las particiones dadas (tipo, desde, hasta en sectores).
fn disco_con(bytes: u64, ps: &[([u8; 16], u64, u64)]) -> Disperso {
    let mut d = Disperso::nuevo(bytes);
    let t = gpt::tabla_vacia(d.sectores, 512, guid(0xD1));
    let nuevas: Vec<Nueva> = ps.iter().enumerate().map(|(k, p)| Nueva { tipo: p.0, guid: guid(k as u8 + 1), desde: p.1, hasta: p.2, nombre: "prueba" }).collect();
    let lista = gpt::lista_nueva(&t, &nuevas, false).unwrap();
    d.escribir(0, &gpt::mbr_protector(d.sectores, 512)).unwrap();
    gpt::escribir_gpt(&mut d, &t, &lista).unwrap();
    d
}

/// Lo que ve el instalador de un disco.
fn ver(d: &mut Disperso, nombre: &str) -> DiscoVisto {
    let tabla = gpt::leer(d).unwrap();
    let contenidos = tabla.particiones.iter().map(|p| reconocer::reconocer(d, p.desde, p.hasta)).collect();
    DiscoVisto { nombre: nombre.into(), modelo: "de prueba".into(), sectores: d.sectores, sector: 512, tabla, contenidos, de_arranque: false }
}

fn guids() -> impl FnMut() -> [u8; 16] {
    let mut n = 0x80u8;
    move || {
        n += 1;
        guid(n)
    }
}

#[test]
fn gpt_vacia_y_huecos() {
    let mut d = disco_con(64 * GB, &[(tipos::ESP, MIB, 201 * MIB), (tipos::MS_DATOS, 217 * MIB, 40 * 1024 * MIB)]);
    let t = gpt::leer(&mut d).unwrap();
    assert_eq!(t.copias, Copias::Iguales);
    assert!(t.escribible());
    assert_eq!(t.particiones.len(), 2);
    let h = t.huecos(MIB);
    assert_eq!(h[0], (201 * MIB, 217 * MIB));
    assert_eq!(h[1].0, 40 * 1024 * MIB);
    assert!(h[1].1 > 63 * 1024 * MIB);
}

#[test]
fn respaldo_roto_o_distinto_no_se_escribe() {
    let mut d = disco_con(64 * GB, &[(tipos::MS_DATOS, MIB, 1000 * MIB)]);
    let ultimo = d.sectores - 1;
    // Un byte de la cabecera del final.
    let mut s = vec![0u8; 512];
    d.leer(ultimo, &mut s).unwrap();
    s[100] ^= 1;
    s[60] ^= 1;
    d.escribir(ultimo, &s).unwrap();
    let t = gpt::leer(&mut d).unwrap();
    assert_eq!(t.copias, Copias::RespaldoRoto);
    assert!(!t.escribible());
    let v = ver(&mut d, "sata0");
    assert!(plan::calcular(&v, Pedido::Hueco(None), &mut guids()).is_err());
    // Las dos buenas pero distintas (otra partición de Windows en la del final).
    let mut d = disco_con(64 * GB, &[(tipos::MS_DATOS, MIB, 1000 * MIB)]);
    let mut t = gpt::leer(&mut d).unwrap();
    let lista = gpt::lista_nueva(&t, &[Nueva { tipo: tipos::LINUX, guid: guid(9), desde: 2000 * MIB, hasta: 3000 * MIB, nombre: "x" }], false).unwrap();
    // Solo la copia del final: se corta tras ella.
    d.corte = Some(33);
    assert!(gpt::escribir_gpt(&mut d, &t, &lista).is_err());
    d.corte = None;
    t = gpt::leer(&mut d).unwrap();
    assert_eq!(t.copias, Copias::Distintas);
    assert!(!t.escribible());
    // La del principio rota: vale la del final, pero tampoco se escribe.
    let mut d = disco_con(64 * GB, &[(tipos::MS_DATOS, MIB, 1000 * MIB)]);
    d.escribir(1, &[0u8; 512]).unwrap();
    let t = gpt::leer(&mut d).unwrap();
    assert_eq!(t.copias, Copias::PrincipalRota);
    assert_eq!(t.particiones.len(), 1);
    assert!(!t.escribible());
}

#[test]
fn particiones_que_se_pisan_o_se_salen() {
    let mut d = disco_con(64 * GB, &[(tipos::MS_DATOS, MIB, 1000 * MIB)]);
    let t = gpt::leer(&mut d).unwrap();
    // A mano: una entrada que pisa a la otra (la lista_nueva no lo deja, así que se escribe cruda).
    let mut lista = t.lista.clone();
    lista[128..144].copy_from_slice(&tipos::LINUX);
    lista[144..160].copy_from_slice(&guid(7));
    lista[160..168].copy_from_slice(&(500 * MIB).to_le_bytes());
    lista[168..176].copy_from_slice(&(1500 * MIB).to_le_bytes());
    gpt::escribir_gpt(&mut d, &t, &lista).unwrap();
    let t = gpt::leer(&mut d).unwrap();
    assert!(!t.escribible());
    assert!(t.avisos.iter().any(|a| a.contains("pisan")));
}

#[test]
fn mbr_hibrido_y_sin_tabla() {
    let mut d = disco_con(64 * GB, &[(tipos::MS_DATOS, MIB, 1000 * MIB)]);
    let mut s0 = vec![0u8; 512];
    d.leer(0, &mut s0).unwrap();
    s0[446 + 16 + 4] = 0x07;
    s0[446 + 16 + 8..446 + 16 + 12].copy_from_slice(&(MIB as u32).to_le_bytes());
    s0[446 + 16 + 12..446 + 16 + 16].copy_from_slice(&(999 * MIB as u32).to_le_bytes());
    d.escribir(0, &s0).unwrap();
    let v = ver(&mut d, "sata0");
    assert_eq!(v.tabla.clase, gpt::Clase::GptHibrida);
    assert!(plan::calcular(&v, Pedido::Hueco(None), &mut guids()).unwrap_err().contains("híbrido"));
    let mut d = Disperso::nuevo(64 * GB);
    let v = ver(&mut d, "sata0");
    assert_eq!(v.tabla.clase, gpt::Clase::Ninguna);
    assert!(plan::calcular(&v, Pedido::Hueco(None), &mut guids()).is_err());
    let p = plan::calcular(&v, Pedido::DiscoEntero, &mut guids()).unwrap();
    assert_eq!(p.modo, Modo::DiscoEntero);
}

/// La escritura de la GPT, cortada en cada sector: la tabla queda como antes, o como después, o reconocida como una
/// instalación cortada (que se puede repetir); nunca rota sin más, y las particiones de antes siempre están.
#[test]
fn gpt_cortada_en_cada_sector() {
    let base = disco_con(64 * GB, &[(tipos::ESP, MIB, 201 * MIB), (tipos::MS_DATOS, 217 * MIB, 40 * 1024 * MIB)]);
    let antes = {
        let mut d = Disperso { datos: base.datos.clone(), ..Disperso::nuevo(64 * GB) };
        gpt::leer(&mut d).unwrap()
    };
    let lista = gpt::lista_nueva(&antes, &[Nueva { tipo: tipos::DASHOS, guid: guid(0x55), desde: 40 * 1024 * MIB, hasta: 60 * 1024 * MIB, nombre: "DashOS" }], false).unwrap();
    let mut total = 0;
    for corte in 0..200 {
        let mut d = Disperso { datos: base.datos.clone(), ..Disperso::nuevo(64 * GB) };
        d.corte = Some(corte);
        let r = gpt::escribir_gpt(&mut d, &antes, &lista);
        d.corte = None;
        let t = gpt::leer(&mut d).unwrap();
        assert!(t.escribible(), "corte {}: {:?} {:?}", corte, t.copias, t.avisos);
        assert!(t.particiones.iter().any(|p| p.tipo == tipos::MS_DATOS && p.desde == 217 * MIB), "corte {}", corte);
        assert!(t.particiones.iter().any(|p| p.tipo == tipos::ESP), "corte {}", corte);
        if r.is_ok() {
            total = corte;
            assert_eq!(t.copias, Copias::Iguales);
            break;
        }
        // Se puede repetir: el plan de hueco sale, sin la partición a medias.
        let v = DiscoVisto { nombre: "sata0".into(), modelo: String::new(), sectores: d.sectores, sector: 512, contenidos: vec![reconocer::Contenido::Vacia; t.particiones.len()], tabla: t, de_arranque: false };
        let v = DiscoVisto { contenidos: v.tabla.particiones.iter().map(|p| if p.tipo == tipos::ESP { reconocer::Contenido::Fat { bits: 32, etiqueta: String::new(), autoboot: Some(None) } } else { reconocer::Contenido::Vacia }).collect(), ..v };
        let p = plan::calcular(&v, Pedido::Hueco(None), &mut guids()).unwrap_or_else(|e| panic!("corte {}: {}", corte, e));
        assert_eq!(p.dashos.0, 40 * 1024 * MIB);
    }
    assert!(total > 60, "la escritura entera son {} sectores", total);
}

#[test]
fn plan_hueco_esp_existente_y_texto() {
    let mut d = disco_con(64 * GB, &[(tipos::ESP, MIB, 201 * MIB), (tipos::MS_DATOS, 217 * MIB, 40 * 1024 * MIB)]);
    fat::formatear_fat32(&mut d, MIB, 201 * MIB, "SYSTEM", 0x1234).unwrap();
    let v = ver(&mut d, "sata0");
    assert!(matches!(v.contenidos[0], reconocer::Contenido::Fat { bits: 32, .. }));
    let p = plan::calcular(&v, Pedido::Hueco(None), &mut guids()).unwrap();
    assert_eq!(p.esp, Esp::Existente(1));
    assert_eq!(p.dashos.0, 40 * 1024 * MIB);
    let t = plan::texto(&p, &v);
    assert!(t.contains("Antes:") && t.contains("Después:"), "{}", t);
    let leido = plan::leer(&t).unwrap();
    assert_eq!(leido, p);
    plan::comprobar(&leido, &v).unwrap();
    // El pendrive del que arrancó: ni se ofrece.
    let mut v2 = v.clone();
    v2.de_arranque = true;
    assert!(plan::calcular(&v2, Pedido::Hueco(None), &mut guids()).unwrap_err().contains("pendrive"));
    assert!(plan::calcular(&v2, Pedido::DiscoEntero, &mut guids()).is_err());
    assert!(plan::comprobar(&leido, &v2).is_err());
    // El disco cambió desde el plan.
    let mut d3 = disco_con(64 * GB, &[(tipos::ESP, MIB, 201 * MIB), (tipos::MS_DATOS, 217 * MIB, 41 * 1024 * MIB)]);
    fat::formatear_fat32(&mut d3, MIB, 201 * MIB, "SYSTEM", 0x1234).unwrap();
    let v3 = ver(&mut d3, "sata0");
    assert!(plan::comprobar(&leido, &v3).is_err());
}

#[test]
fn planes_hostiles() {
    let mut d = disco_con(64 * GB, &[(tipos::ESP, MIB, 201 * MIB), (tipos::MS_DATOS, 217 * MIB, 40 * 1024 * MIB)]);
    fat::formatear_fat32(&mut d, MIB, 201 * MIB, "SYSTEM", 0x1234).unwrap();
    let v = ver(&mut d, "sata0");
    let p = plan::calcular(&v, Pedido::Hueco(None), &mut guids()).unwrap();
    let t = plan::texto(&p, &v);
    // Que DashOS empiece dentro de Windows.
    let malo = t.replace(&format!("dashos {} ", p.dashos.0), &format!("dashos {} ", 30 * 1024 * MIB));
    let pm = plan::leer(&malo).unwrap();
    assert!(plan::comprobar(&pm, &v).is_err());
    // Que pase a disco entero sin decirlo bien.
    assert!(plan::leer(&t.replace("modo hueco", "modo disco-entero")).is_err());
    // Repetido, sobrante, versión, basura.
    assert!(plan::leer(&format!("{}nvram si\n", t)).is_err());
    assert!(plan::leer(&t.replace("nvram si", "nvram si ya")).is_err());
    assert!(plan::leer(&t.replace("dashos-plan 1", "dashos-plan 2")).is_err());
    assert!(plan::leer("").is_err());
    assert!(plan::leer(&"x".repeat(100_000)).is_err());
    for i in 0..t.len() {
        if t.is_char_boundary(i) {
            let _ = plan::leer(&t[..i]);
        }
    }
    // Hueco demasiado pequeño.
    let mut d = disco_con(8 * GB, &[(tipos::ESP, MIB, 201 * MIB), (tipos::MS_DATOS, 217 * MIB, 6 * 1024 * MIB)]);
    fat::formatear_fat32(&mut d, MIB, 201 * MIB, "SYSTEM", 0x1234).unwrap();
    let v = ver(&mut d, "sata0");
    let e = plan::calcular(&v, Pedido::Hueco(None), &mut guids()).unwrap_err();
    assert!(e.contains("no hay sitio"), "{}", e);
}

#[test]
fn fat_poner_cargador_y_sustituir() {
    let mut d = disco_con(4 * GB, &[(tipos::ESP, MIB, 201 * MIB)]);
    fat::formatear_fat32(&mut d, MIB, 201 * MIB, "ESP", 7).unwrap();
    let mut f = fat::Fat::abrir(&mut d, MIB, 201 * MIB).unwrap();
    assert_eq!(f.bits, 32);
    let libres = f.libres();
    let efi = f.cajon(&mut d, 0, "EFI").unwrap();
    let ms = f.cajon(&mut d, efi, "Microsoft").unwrap();
    let ms_boot = f.cajon(&mut d, ms, "Boot").unwrap();
    f.poner_fichero(&mut d, ms_boot, "BOOTMGFW.EFI", b"de windows").unwrap();
    let dashos = f.cajon(&mut d, efi, "DashOS").unwrap();
    let grande: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7) as u8).collect();
    f.poner_fichero(&mut d, dashos, "DASHOS.EFI", &grande).unwrap();
    // Se vuelve a abrir de cero y se lee.
    let f2 = fat::Fat::abrir(&mut d, MIB, 201 * MIB).unwrap();
    let efi2 = f2.buscar(&mut d, 0, "efi").unwrap().unwrap();
    let ds = f2.buscar(&mut d, efi2.cluster, "dashos").unwrap().unwrap();
    assert_eq!(ds.nombre, "DashOS");
    let e = f2.buscar(&mut d, ds.cluster, "DASHOS.EFI").unwrap().unwrap();
    assert_eq!(f2.leer(&mut d, &e).unwrap(), grande);
    // Sustituir: lo de antes se libera, lo de Windows sigue.
    let mut f3 = f2;
    let antes = f3.libres();
    f3.poner_fichero(&mut d, ds.cluster, "DASHOS.EFI", b"corto").unwrap();
    assert!(f3.libres() > antes);
    let e = f3.buscar(&mut d, ds.cluster, "DASHOS.EFI").unwrap().unwrap();
    assert_eq!(f3.leer(&mut d, &e).unwrap(), b"corto");
    let w = f3.buscar(&mut d, ms_boot, "bootmgfw.efi").unwrap().unwrap();
    assert_eq!(f3.leer(&mut d, &w).unwrap(), b"de windows");
    assert!(f3.libres() < libres);
    // Muchos ficheros: el cajón crece.
    for i in 0..300 {
        f3.poner_fichero(&mut d, ds.cluster, &format!("F{}.TXT", i), format!("{}", i).as_bytes()).unwrap();
    }
    let f4 = fat::Fat::abrir(&mut d, MIB, 201 * MIB).unwrap();
    assert_eq!(f4.listar(&mut d, ds.cluster).unwrap().len(), 301);
}

/// Poner el cargador cortado en cada sector: lo de Windows sigue entero y la FAT se abre.
#[test]
fn fat_cortada_en_cada_sector() {
    let mut base = disco_con(4 * GB, &[(tipos::ESP, MIB, 201 * MIB)]);
    fat::formatear_fat32(&mut base, MIB, 201 * MIB, "ESP", 7).unwrap();
    let mut f = fat::Fat::abrir(&mut base, MIB, 201 * MIB).unwrap();
    let efi = f.cajon(&mut base, 0, "EFI").unwrap();
    let w = f.cajon(&mut base, efi, "BOOT").unwrap();
    f.poner_fichero(&mut base, w, "BOOTX64.EFI", &[0xAB; 70_000]).unwrap();
    let datos = vec![0x5Au8; 50_000];
    for corte in 0..400 {
        let mut d = Disperso { datos: base.datos.clone(), ..Disperso::nuevo(4 * GB) };
        d.corte = Some(corte);
        let mut f = fat::Fat::abrir(&mut d, MIB, 201 * MIB).unwrap();
        let r = f.cajon(&mut d, efi, "DashOS").and_then(|c| f.poner_fichero(&mut d, c, "DASHOS.EFI", &datos));
        d.corte = None;
        let f = fat::Fat::abrir(&mut d, MIB, 201 * MIB).unwrap();
        let b = f.buscar(&mut d, w, "BOOTX64.EFI").unwrap().unwrap();
        assert_eq!(f.leer(&mut d, &b).unwrap(), vec![0xAB; 70_000], "corte {}", corte);
        if let Some(ds) = f.buscar(&mut d, efi, "DashOS").unwrap() {
            if let Some(e) = f.buscar(&mut d, ds.cluster, "DASHOS.EFI").unwrap() {
                assert_eq!(f.leer(&mut d, &e).unwrap(), datos, "corte {}", corte);
            }
        }
        if r.is_ok() {
            return;
        }
    }
    panic!("no acabó en 400 sectores");
}

#[test]
fn nvram_opcion_y_orden() {
    let g = guid(3);
    let o = nvram::opcion(nvram::DESCRIPCION, 1, 2048, 206848, &g, nvram::CAMINO);
    let l = nvram::leer_opcion(&o).unwrap();
    assert_eq!(l.descripcion, "DashOS");
    assert_eq!(l.particion, Some(g));
    assert_eq!(l.camino.as_deref(), Some(nvram::CAMINO));
    let win = nvram::opcion("Windows Boot Manager", 1, 2048, 206848, &g, "\\EFI\\Microsoft\\Boot\\bootmgfw.efi");
    let (n, escribir, orden) = nvram::decidir(&[(0, win.clone()), (1, vec![1, 2, 3])], &[0, 1], &g, &o);
    assert_eq!((n, escribir), (2, true));
    assert_eq!(orden, vec![0, 1, 2]);
    // Ya estaba: no se escribe otra.
    let (n, escribir, orden) = nvram::decidir(&[(0, win), (5, o.clone())], &[5, 0], &g, &o);
    assert_eq!((n, escribir), (5, false));
    assert_eq!(orden, vec![5, 0]);
    // Basura.
    for i in 0..o.len() {
        let _ = nvram::leer_opcion(&o[..i]);
    }
}

#[test]
fn guid_texto_ida_y_vuelta() {
    let mut s = String::new();
    disco::guid_texto(&tipos::ESP, &mut s);
    assert_eq!(s, "C12A7328-F81F-11D2-BA4B-00A0C93EC93B");
    assert_eq!(disco::guid_de_texto(&s), Some(tipos::ESP));
    assert_eq!(disco::guid_de_texto("C12A7328-F81F-11D2-BA4B-00A0C93EC93"), None);
}

/// Un disco de verdad (solo lectura), si se da.
#[test]
fn disco_de_verdad() {
    let Ok(ruta) = std::env::var("DASHOS_DISCO") else { return };
    struct Fichero(std::fs::File, u64);
    impl Disco for Fichero {
        fn tam_sector(&self) -> usize {
            512
        }
        fn sectores(&self) -> u64 {
            self.1
        }
        fn leer(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), ()> {
            use std::os::unix::fs::FileExt;
            self.0.read_exact_at(buf, lba * 512).map_err(|_| ())
        }
        fn escribir(&mut self, _: u64, _: &[u8]) -> Result<(), ()> {
            Err(())
        }
        fn vaciar(&mut self) -> Result<(), ()> {
            Ok(())
        }
    }
    let f = std::fs::File::open(&ruta).unwrap();
    let n = f.metadata().unwrap().len() / 512;
    let mut d = Fichero(f, n);
    let tabla = gpt::leer(&mut d).unwrap();
    let contenidos: Vec<_> = tabla.particiones.iter().map(|p| reconocer::reconocer(&mut d, p.desde, p.hasta)).collect();
    let v = DiscoVisto { nombre: "sata0".into(), modelo: "de verdad".into(), sectores: n, sector: 512, tabla, contenidos, de_arranque: false };
    println!("copias {:?}, avisos {:?}", v.tabla.copias, v.tabla.avisos);
    for (p, c) in v.tabla.particiones.iter().zip(&v.contenidos) {
        println!("{} [{}, {}) {:?}", plan::nombre_particion(p, Some(c)), p.desde, p.hasta, c);
    }
    for pedido in [Pedido::Hueco(None), Pedido::Encoger(3, 0), Pedido::Encoger(2, 0), Pedido::Encoger(1, 0)] {
        match plan::calcular(&v, pedido, &mut guids()) {
            Ok(p) => println!("{:?}:\n{}", pedido, plan::texto(&p, &v)),
            Err(e) => println!("{:?}: {}", pedido, e),
        }
    }
}

/// Un entorno de prueba: un "sistema" con la firma de DashFS, un cargador, y lo que se pide, apuntado.
struct Falso {
    sistema: Vec<u8>,
    cargador: Vec<u8>,
    nvram: Vec<(u32, u64, u64)>,
    registro: Vec<String>,
    azar: u64,
    encoger_falla: bool,
    /// Si sabe encoger ext4 (reescribe su superbloque más pequeño, como si lo hiciera resize2fs).
    ext4: bool,
    /// Los ficheros de la partición de arranque de DashOS en la Pi.
    pi: Vec<(String, Vec<u8>)>,
}

impl Falso {
    fn nuevo() -> Self {
        let mut sistema = vec![0x33u8; 3 << 20];
        sistema[..8].copy_from_slice(b"DashFS\0\0");
        Falso { sistema, cargador: vec![0xEF; 1_500_000], nvram: Vec::new(), registro: Vec::new(), azar: 7, encoger_falla: true, ext4: false, pi: Vec::new() }
    }
}

impl aplicar::Entorno for Falso {
    fn sistema(&mut self) -> &[u8] {
        &self.sistema
    }
    fn cargador(&mut self) -> &[u8] {
        &self.cargador
    }
    fn crecer(&mut self, d: &mut dyn Disco, desde: u64, _: u64) -> Result<(), String> {
        let mut s = vec![0u8; 512];
        d.leer(desde, &mut s).map_err(|_| String::from("no se lee"))?;
        if &s[..8] != b"DashFS\0\0" { Err("no está el sistema".into()) } else { Ok(()) }
    }
    fn encoger(&mut self, _: &mut dyn Disco, _: u64, _: u64, _: u64) -> Result<(), String> {
        if self.encoger_falla { Err("falta el dominio de x86".into()) } else { Ok(()) }
    }
    fn nvram(&mut self, n: u32, a: u64, b: u64, _: &[u8; 16]) -> Result<u16, String> {
        self.nvram.push((n, a, b));
        Ok(3)
    }
    fn apuntar(&mut self, l: &str) {
        self.registro.push(l.into());
    }
    fn azar(&mut self) -> u64 {
        self.azar = self.azar.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.azar
    }
    fn encoger_ext4(&mut self, d: &mut dyn Disco, desde: u64, hasta: u64, nuevo: u64) -> Result<(), String> {
        if !self.ext4 {
            return Err("falta el dominio Linux".into());
        }
        // Solo comprueba lo que le piden y deja el superbloque como lo dejaría resize2fs: menos bloques, lo usado igual.
        let mut sb = disco::leer_bytes(d, desde * 512 + 1024, 1024).ok_or("no se lee")?;
        let e = match reconocer::reconocer(d, desde, hasta) {
            reconocer::Contenido::Ext(e) => e,
            _ => return Err("no es ext4".into()),
        };
        assert!(e.limpio && !e.recuperar && e.impide.is_none(), "se pidió encoger un ext4 que no se deja");
        let bytes = (nuevo - desde) * 512;
        assert_eq!(bytes % e.bloque as u64, 0, "el tamaño nuevo no es múltiplo del bloque");
        assert!(bytes >= e.usados(), "se pidió encoger por debajo de lo usado");
        let bloques = bytes / e.bloque as u64;
        poner_bloques(&mut sb, bloques, bloques - (e.bloques - e.libres));
        disco::escribir_bytes(d, desde * 512 + 1024, &sb).map_err(|_| String::from("no se escribe"))
    }
    fn arranque_pi(&mut self) -> Vec<(String, Vec<u8>)> {
        self.pi.clone()
    }
}

/// Un "Windows": ESP con su cargador, MSR, C: (con bytes reconocibles) y recuperación al final, con hueco en medio.
fn windows(bytes: u64, fin_c: u64) -> Disperso {
    let fin = bytes / 512 - 2048;
    let rec = fin - 1024 * MIB / 2048 * 2048 / 2048 * 2048;
    let mut d = disco_con(bytes, &[(tipos::ESP, MIB, 101 * MIB), (tipos::MS_RESERVADA, 101 * MIB, 117 * MIB), (tipos::MS_DATOS, 117 * MIB, fin_c), (tipos::MS_RECUPERACION, rec, fin)]);
    fat::formatear_fat32(&mut d, MIB, 101 * MIB, "SYSTEM", 0x1234).unwrap();
    let mut f = fat::Fat::abrir(&mut d, MIB, 101 * MIB).unwrap();
    let efi = f.cajon(&mut d, 0, "EFI").unwrap();
    let ms = f.cajon(&mut d, efi, "Microsoft").unwrap();
    let boot = f.cajon(&mut d, ms, "Boot").unwrap();
    f.poner_fichero(&mut d, boot, "bootmgfw.efi", &vec![0x4D; 200_000]).unwrap();
    for s in [117 * MIB, 117 * MIB + 1, fin_c - 1, rec, fin - 1] {
        d.escribir(s, &[0xC0 + (s % 7) as u8; 512]).unwrap();
    }
    d
}

/// Lo de Windows (todas sus particiones y su cargador) sigue igual.
fn windows_intacto(d: &mut Disperso, antes: &Disperso, fin_c: u64) {
    let t = gpt::leer(d).unwrap();
    for q in gpt::leer(&mut Disperso { datos: antes.datos.clone(), ..Disperso::nuevo(antes.sectores * 512) }).unwrap().particiones {
        assert!(t.particiones.contains(&q), "falta {:?}", q);
        if q.tipo != tipos::ESP {
            for (s, v) in antes.datos.range(q.desde..q.hasta) {
                assert_eq!(d.datos.get(s), Some(v), "cambió el sector {} de {:?}", s, q.nombre);
            }
        }
    }
    let f = fat::Fat::abrir(d, MIB, 101 * MIB).unwrap();
    let efi = f.buscar(d, 0, "EFI").unwrap().unwrap();
    let ms = f.buscar(d, efi.cluster, "Microsoft").unwrap().unwrap();
    let boot = f.buscar(d, ms.cluster, "Boot").unwrap().unwrap();
    let b = f.buscar(d, boot.cluster, "bootmgfw.efi").unwrap().unwrap();
    assert_eq!(f.leer(d, &b).unwrap(), vec![0x4D; 200_000]);
    let _ = fin_c;
}

#[test]
fn aplicar_hueco_junto_a_windows() {
    let fin_c = 30 * 1024 * MIB;
    let base = windows(64 * GB, fin_c);
    let mut d = Disperso { datos: base.datos.clone(), ..Disperso::nuevo(64 * GB) };
    let v = aplicar::ver(&mut d, "sata0", "prueba", &[0; 16]).unwrap();
    let p = plan::calcular(&v, Pedido::Hueco(None), &mut guids()).unwrap();
    let mut e = Falso::nuevo();
    aplicar::aplicar(&mut d, &p, "sata0", "prueba", &[0; 16], &mut e).unwrap();
    windows_intacto(&mut d, &base, fin_c);
    let t = gpt::leer(&mut d).unwrap();
    assert_eq!(t.copias, Copias::Iguales);
    let ds = t.particiones.iter().find(|q| q.tipo == tipos::DASHOS).unwrap();
    assert_eq!((ds.desde, ds.hasta), (p.dashos.0, p.dashos.1));
    assert_eq!(e.nvram, vec![(1, MIB, 101 * MIB)]);
    let f = fat::Fat::abrir(&mut d, MIB, 101 * MIB).unwrap();
    let efi = f.buscar(&mut d, 0, "EFI").unwrap().unwrap();
    let ds = f.buscar(&mut d, efi.cluster, "DashOS").unwrap().unwrap();
    let c = f.buscar(&mut d, ds.cluster, "DASHOS.EFI").unwrap().unwrap();
    assert_eq!(f.leer(&mut d, &c).unwrap(), e.cargador);
    let tb = f.buscar(&mut d, ds.cluster, "TABLAS.BIN").unwrap().unwrap();
    assert!(f.leer(&mut d, &tb).unwrap().starts_with(b"DashOS-tablas 1\n"));
    // Repetir el mismo plan: el disco cambió (ya está), y no se hace.
    assert!(aplicar::aplicar(&mut d, &p, "sata0", "prueba", &[0; 16], &mut Falso::nuevo()).is_err());
    // Reinstalar sí.
    let v = aplicar::ver(&mut d, "sata0", "prueba", &[0; 16]).unwrap();
    let p2 = plan::calcular(&v, Pedido::Reinstalar, &mut guids()).unwrap();
    aplicar::aplicar(&mut d, &p2, "sata0", "prueba", &[0; 16], &mut Falso::nuevo()).unwrap();
    windows_intacto(&mut d, &base, fin_c);
}

/// El corte de luz en cada sector de la instalación: Windows sigue entero, y la instalación se puede repetir (en hueco
/// o reinstalando) y acaba bien.
#[test]
fn aplicar_cortado_en_cada_sector() {
    let fin_c = 30 * 1024 * MIB;
    let base = windows(64 * GB, fin_c);
    let mut d0 = Disperso { datos: base.datos.clone(), ..Disperso::nuevo(64 * GB) };
    let v = aplicar::ver(&mut d0, "sata0", "prueba", &[0; 16]).unwrap();
    let p = plan::calcular(&v, Pedido::Hueco(None), &mut guids()).unwrap();
    let mut e = Falso::nuevo();
    // Un sistema y cargador pequeños, para que el recorrido no sea eterno.
    e.sistema.truncate(64 * 1024);
    e.cargador.truncate(20_000);
    aplicar::aplicar(&mut d0, &p, "sata0", "prueba", &[0; 16], &mut e).unwrap();
    let total = d0.escrituras;
    assert!(total > 100);
    for corte in (0..total).step_by(1) {
        let mut d = Disperso { datos: base.datos.clone(), ..Disperso::nuevo(64 * GB) };
        d.corte = Some(corte);
        let mut e = Falso::nuevo();
        e.sistema.truncate(64 * 1024);
        e.cargador.truncate(20_000);
        assert!(aplicar::aplicar(&mut d, &p, "sata0", "prueba", &[0; 16], &mut e).is_err(), "corte {}", corte);
        d.corte = None;
        windows_intacto(&mut d, &base, fin_c);
        // Repetir: lo que toque según quedó.
        let v = aplicar::ver(&mut d, "sata0", "prueba", &[0; 16]).unwrap();
        let pedido = if v.tabla.particiones.iter().any(|q| q.tipo == tipos::DASHOS) && v.tabla.copias == Copias::Iguales { Pedido::Reinstalar } else { Pedido::Hueco(None) };
        let p2 = plan::calcular(&v, pedido, &mut guids()).unwrap_or_else(|m| panic!("corte {}: {} ({:?})", corte, m, v.tabla.copias));
        aplicar::aplicar(&mut d, &p2, "sata0", "prueba", &[0; 16], &mut e).unwrap_or_else(|m| panic!("corte {}: {}", corte, m));
        windows_intacto(&mut d, &base, fin_c);
        let t = gpt::leer(&mut d).unwrap();
        assert_eq!(t.copias, Copias::Iguales, "corte {}", corte);
        assert_eq!(t.particiones.iter().filter(|q| q.tipo == tipos::DASHOS).count(), 1, "corte {}", corte);
    }
}

#[test]
fn aplicar_disco_entero_y_encoger_sin_dominio() {
    let mut d = Disperso::nuevo(64 * GB);
    let v = aplicar::ver(&mut d, "nvme0", "vacío", &[0; 16]).unwrap();
    let p = plan::calcular(&v, Pedido::DiscoEntero, &mut guids()).unwrap();
    let mut e = Falso::nuevo();
    aplicar::aplicar(&mut d, &p, "nvme0", "vacío", &[0; 16], &mut e).unwrap();
    let t = gpt::leer(&mut d).unwrap();
    assert_eq!(t.copias, Copias::Iguales);
    assert_eq!(t.particiones.len(), 2);
    assert_eq!(e.nvram.len(), 1);
    // El pendrive del que arrancó: no.
    let g = t.particiones[0].guid;
    assert!(aplicar::aplicar(&mut d, &p, "nvme0", "vacío", &g, &mut Falso::nuevo()).is_err());
    // Encoger, sin el dominio: se para antes de tocar ninguna tabla.
    let base = windows(64 * GB, 63 * 1024 * MIB - 2048);
    let mut d = Disperso { datos: base.datos.clone(), ..Disperso::nuevo(64 * GB) };
    let mut v = aplicar::ver(&mut d, "sata0", "prueba", &[0; 16]).unwrap();
    // El reconocedor no ve NTFS en estos sectores falsos: se le dice que lo es, limpio y medio vacío.
    let k = v.tabla.particiones.iter().position(|q| q.tipo == tipos::MS_DATOS).unwrap();
    let ntfs = reconocer::Ntfs { cluster: 4096, clusters: 15_000_000, usados: Some(2_000_000), ultimo_usado: Some(15_000_000), sucio: Some(false), hibernado: Some(false), etiqueta: "Windows".into() };
    v.contenidos[k] = reconocer::Contenido::Ntfs(ntfs.clone());
    let p = plan::calcular(&v, Pedido::Encoger(3, 0), &mut guids()).unwrap();
    assert_eq!(p.modo, Modo::Encoger);
    let antes = d.escrituras;
    // `aplicar` relee el disco y no ve NTFS: el plan no casa, no se escribe nada.
    assert!(aplicar::aplicar(&mut d, &p, "sata0", "prueba", &[0; 16], &mut Falso::nuevo()).is_err());
    assert_eq!(d.escrituras, antes);
    // Las paradas de antes de encoger.
    for (cambio, dice) in [
        (reconocer::Ntfs { hibernado: Some(true), ..ntfs.clone() }, "hibernado"),
        (reconocer::Ntfs { sucio: Some(true), ..ntfs.clone() }, "comprobación"),
        (reconocer::Ntfs { usados: Some(14_000_000), ..ntfs.clone() }, "casi lleno"),
        (reconocer::Ntfs { hibernado: None, ..ntfs.clone() }, "hibernado"),
    ] {
        v.contenidos[k] = reconocer::Contenido::Ntfs(cambio);
        let m = plan::calcular(&v, Pedido::Encoger(3, 0), &mut guids()).unwrap_err();
        assert!(m.contains(dice), "{}", m);
    }
    v.contenidos[k] = reconocer::Contenido::BitLocker;
    assert!(plan::calcular(&v, Pedido::Encoger(3, 0), &mut guids()).unwrap_err().contains("BitLocker"));
}

/// Encoger: la entrada de Windows más corta y la de DashOS, en la misma escritura de la GPT, cortada en cada sector:
/// siempre se lee una tabla que se puede escribir (la de antes, la nueva, o una instalación cortada que se reconoce),
/// con Windows empezando donde empezaba.
#[test]
fn gpt_encoger_cortada_en_cada_sector() {
    let base = disco_con(64 * GB, &[(tipos::ESP, MIB, 201 * MIB), (tipos::MS_DATOS, 217 * MIB, 60 * 1024 * MIB)]);
    let antes = gpt::leer(&mut Disperso { datos: base.datos.clone(), ..Disperso::nuevo(64 * GB) }).unwrap();
    let encogida = gpt::con_encogida(&antes, 2, 30 * 1024 * MIB).unwrap();
    assert!(gpt::con_encogida(&antes, 2, 61 * 1024 * MIB).is_err(), "no crece");
    assert!(gpt::con_encogida(&antes, 2, 217 * MIB).is_err(), "ni se queda en nada");
    assert!(gpt::con_encogida(&antes, 9, 30 * 1024 * MIB).is_err());
    let nueva = Nueva { tipo: tipos::DASHOS, guid: guid(0x66), desde: 30 * 1024 * MIB, hasta: 60 * 1024 * MIB, nombre: "DashOS" };
    assert!(gpt::lista_nueva(&antes, &[nueva], false).is_err(), "sin encoger, pisa a Windows");
    let lista = gpt::lista_nueva(&encogida, &[nueva], false).unwrap();
    for corte in 0..100 {
        let mut d = Disperso { datos: base.datos.clone(), ..Disperso::nuevo(64 * GB) };
        d.corte = Some(corte);
        let r = gpt::escribir_gpt(&mut d, &encogida, &lista);
        d.corte = None;
        let t = gpt::leer(&mut d).unwrap();
        assert!(t.escribible(), "corte {}: {:?}", corte, t.copias);
        let w = t.particiones.iter().find(|p| p.tipo == tipos::MS_DATOS).unwrap();
        assert_eq!(w.desde, 217 * MIB);
        if r.is_ok() {
            assert_eq!(t.copias, Copias::Iguales);
            assert_eq!(w.hasta, 30 * 1024 * MIB);
            return;
        }
    }
    panic!("no acabó");
}

// --- S32, Pi 5 (2026-11-27): MBR de Raspberry Pi OS, ext4 encogida, autoboot.txt ---

const FIRMA_DISCO: u32 = 0x1234_5678;
const P1: (u64, u64) = (8192, 8192 + 512 * MIB);

/// Los bloques y los libres de un superbloque de ext4 (con 64bit: las partes altas).
fn poner_bloques(sb: &mut [u8], bloques: u64, libres: u64) {
    disco::poner_u32(sb, 0x04, bloques as u32);
    disco::poner_u32(sb, 0x150, (bloques >> 32) as u32);
    disco::poner_u32(sb, 0x0C, libres as u32);
    disco::poner_u32(sb, 0x158, (libres >> 32) as u32);
}

/// Un superbloque de ext4 como el de Raspberry Pi OS (bloques de 4 KiB, 64bit, extents, flex_bg, diario,
/// metadata_csum), limpio.
fn superbloque_ext4(bloques: u64, libres: u64) -> Vec<u8> {
    let mut s = vec![0u8; 1024];
    disco::poner_u32(&mut s, 0x00, 1_000_000);
    disco::poner_u32(&mut s, 0x10, 900_000);
    disco::poner_u32(&mut s, 0x14, 0);
    disco::poner_u32(&mut s, 0x18, 2);
    disco::poner_u32(&mut s, 0x20, 32768);
    disco::poner_u32(&mut s, 0x28, 8192);
    disco::poner_u16(&mut s, 0x38, 0xEF53);
    disco::poner_u16(&mut s, 0x3A, 1);
    disco::poner_u32(&mut s, 0x4C, 1);
    disco::poner_u16(&mut s, 0x58, 256);
    disco::poner_u32(&mut s, 0x5C, 0x4 | 0x8 | 0x10 | 0x20 | 0x1000);
    disco::poner_u32(&mut s, 0x60, 0x2 | 0x40 | 0x80 | 0x200);
    disco::poner_u32(&mut s, 0x64, 0x1 | 0x2 | 0x8 | 0x20 | 0x40 | 0x400);
    s[0x78..0x7E].copy_from_slice(b"rootfs");
    disco::poner_u32(&mut s, 0xE0, 8);
    poner_bloques(&mut s, bloques, libres);
    s
}

/// Cambia el superbloque de la ext4 que empieza en `desde`.
fn cambiar_ext(d: &mut Disperso, desde: u64, f: impl FnOnce(&mut Vec<u8>)) {
    let mut sb = disco::leer_bytes(d, desde * 512 + 1024, 1024).unwrap();
    f(&mut sb);
    disco::escribir_bytes(d, desde * 512 + 1024, &sb).unwrap();
}

fn mbr(d: &mut Disperso, ps: &[(u8, u64, u64)]) {
    let mut s0 = vec![0u8; 512];
    for (i, b) in s0[..440].iter_mut().enumerate() {
        *b = (i * 7) as u8;
    }
    disco::poner_u32(&mut s0, 440, FIRMA_DISCO);
    for (k, &(tipo, a, b)) in ps.iter().enumerate() {
        let o = 446 + 16 * k;
        s0[o + 4] = tipo;
        disco::poner_u32(&mut s0, o + 8, a as u32);
        disco::poner_u32(&mut s0, o + 12, (b - a) as u32);
    }
    s0[510] = 0x55;
    s0[511] = 0xAA;
    d.escribir(0, &s0).unwrap();
}

/// Los ficheros de la FAT de arranque de Linux.
fn ficheros_linux() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("config.txt", b"[all]\ndtparam=audio=on\n".to_vec()),
        ("cmdline.txt", format!("console=tty1 root=PARTUUID={:08x}-02 rootfstype=ext4 rootwait\n", FIRMA_DISCO).into_bytes()),
        ("kernel_2712.img", vec![0x4C; 300_000]),
        ("bcm2712-rpi-5-b.dtb", vec![0xD7; 70_000]),
    ]
}

/// Sectores de la ext4 con datos reconocibles (todos por debajo de lo que se queda Linux).
fn marcas_ext(p2: u64) -> Vec<u64> {
    vec![p2 + 8, p2 + 100 * MIB, p2 + 5 * 1024 * MIB, p2 + 9 * 1024 * MIB]
}

/// Un disco de Raspberry Pi OS: MBR, p1 FAT32 de arranque (512 MiB desde el sector 8192), p2 ext4 hasta el final con
/// `usados` bytes en uso.
fn raspberry(bytes: u64, usados: u64) -> Disperso {
    let mut d = Disperso::nuevo(bytes);
    let fin = d.sectores;
    mbr(&mut d, &[(0x0C, P1.0, P1.1), (0x83, P1.1, fin)]);
    fat::formatear_fat32(&mut d, P1.0, P1.1, "bootfs", 0x1111).unwrap();
    let mut f = fat::Fat::abrir(&mut d, P1.0, P1.1).unwrap();
    for (n, x) in ficheros_linux() {
        f.poner_fichero(&mut d, 0, n, &x).unwrap();
    }
    let bloques = (fin - P1.1) * 512 / 4096;
    disco::escribir_bytes(&mut d, P1.1 * 512 + 1024, &superbloque_ext4(bloques, bloques - usados / 4096)).unwrap();
    for s in marcas_ext(P1.1) {
        d.escribir(s, &[0xE4 ^ (s % 251) as u8; 512]).unwrap();
    }
    d
}

fn copia(d: &Disperso) -> Disperso {
    Disperso { datos: d.datos.clone(), ..Disperso::nuevo(d.sectores * 512) }
}

fn falso_pi() -> Falso {
    let mut e = Falso::nuevo();
    e.ext4 = true;
    e.sistema.truncate(64 * 1024);
    e.pi = vec![
        ("config.txt".into(), b"[pi5]\nkernel=kernel_2712.img\narm_64bit=1\nkernel_address=0x80000\nos_check=0\n[all]\n".to_vec()),
        ("kernel_2712.img".into(), vec![0xDA; 40_000]),
        ("bcm2712-rpi-5-b.dtb".into(), vec![0xD7; 3000]),
    ];
    e
}

const PI5: plan::Opciones = plan::Opciones { maquina: plan::Maquina::Pi5, defecto: plan::Defecto::Otro };

/// Linux sigue arrancable: el principio del MBR (código y firma del disco) igual, p1 entera igual con sus ficheros, p2
/// empieza donde empezaba, su ext4 cabe en ella y está limpia, sus datos iguales; y si hay autoboot.txt, es el nuestro
/// y nombra particiones que están.
fn linux_intacto(d: &mut Disperso, base: &Disperso, corte: usize) {
    let (mut a, mut b) = (vec![0u8; 512], vec![0u8; 512]);
    d.leer(0, &mut a).unwrap();
    copia(base).leer(0, &mut b).unwrap();
    assert_eq!(a[..446], b[..446], "corte {}: el código o la firma del MBR", corte);
    let t = gpt::leer(d).unwrap();
    assert_eq!(t.clase, gpt::Clase::Mbr, "corte {}", corte);
    let p1 = t.particiones.iter().find(|q| q.numero == 1).unwrap();
    assert_eq!((p1.desde, p1.hasta, p1.tipo[0]), (P1.0, P1.1, 0x0C), "corte {}", corte);
    let p2 = t.particiones.iter().find(|q| q.numero == 2).unwrap();
    assert_eq!((p2.desde, p2.tipo[0]), (P1.1, 0x83), "corte {}", corte);
    match reconocer::reconocer(d, p2.desde, p2.hasta) {
        reconocer::Contenido::Ext(e) => {
            assert!(e.limpio && !e.recuperar && e.impide.is_none(), "corte {}: {:?}", corte, e);
            assert!(e.tamano() <= (p2.hasta - p2.desde) * 512, "corte {}: la ext4 no cabe en su partición", corte);
        }
        c => panic!("corte {}: p2 es {:?}", corte, c),
    }
    for s in marcas_ext(P1.1) {
        assert_eq!(d.datos.get(&s), base.datos.get(&s), "corte {}: el sector {} de Linux", corte, s);
    }
    let f = fat::Fat::abrir(d, P1.0, P1.1).unwrap();
    for (n, x) in ficheros_linux() {
        let e = f.buscar(d, 0, n).unwrap().unwrap_or_else(|| panic!("corte {}: falta {}", corte, n));
        assert_eq!(f.leer(d, &e).unwrap(), x, "corte {}: {}", corte, n);
    }
    if let Some(e) = f.buscar(d, 0, "autoboot.txt").unwrap() {
        let txt = f.leer(d, &e).unwrap();
        let pi = plan::Pi { fat_linux: 1, fat_dashos: 3, dashos: 4, defecto: plan::Defecto::Otro };
        assert_eq!(txt, plan::autoboot_txt(&pi).as_bytes(), "corte {}", corte);
        let p3 = t.particiones.iter().find(|q| q.numero == 3).expect("autoboot.txt nombra la 3 y no está");
        let f3 = fat::Fat::abrir(d, p3.desde, p3.hasta).unwrap();
        assert!(f3.buscar(d, 0, "config.txt").unwrap().is_some(), "corte {}", corte);
    }
}

#[test]
fn ext_superbloque() {
    let mut d = raspberry(64 * GB, 10 * GB);
    let fin = d.sectores;
    let ver_ext = |d: &mut Disperso| match reconocer::reconocer(d, P1.1, fin) {
        reconocer::Contenido::Ext(e) => e,
        c => panic!("{:?}", c),
    };
    let e = ver_ext(&mut d);
    assert_eq!((e.version, e.bloque, e.etiqueta.as_str()), (4, 4096, "rootfs"));
    assert_eq!(e.bloques, (fin - P1.1) / 8);
    assert_eq!(e.usados(), 10 * GB);
    assert!(e.limpio && e.diario && !e.recuperar && !e.errores && e.impide.is_none(), "{:?}", e);
    assert_eq!((e.inodos, e.inodos_libres), (1_000_000, 900_000));
    // 64bit: la parte alta cuenta.
    let mut d2 = copia(&d);
    cambiar_ext(&mut d2, P1.1, |s| poner_bloques(s, 1 << 33, 1 << 32));
    assert_eq!(ver_ext(&mut d2).impide, Some("un tamaño mayor que su partición"));
    // Lo que hay que recuperar, los errores y las funciones que impiden.
    for (que, f) in [
        ("recuperar", Box::new(|s: &mut Vec<u8>| o_u32(s, 0x60, 0x4)) as Box<dyn Fn(&mut Vec<u8>)>),
        ("montado", Box::new(|s: &mut Vec<u8>| disco::poner_u16(s, 0x3A, 0))),
        ("errores", Box::new(|s: &mut Vec<u8>| disco::poner_u16(s, 0x3A, 3))),
        ("cuenta de errores", Box::new(|s: &mut Vec<u8>| disco::poner_u32(s, 0x194, 2))),
        ("huérfanos", Box::new(|s: &mut Vec<u8>| o_u32(s, 0x64, 0x10000))),
        ("mmp", Box::new(|s: &mut Vec<u8>| o_u32(s, 0x60, 0x100))),
        ("bigalloc", Box::new(|s: &mut Vec<u8>| o_u32(s, 0x64, 0x200))),
        ("desconocida", Box::new(|s: &mut Vec<u8>| o_u32(s, 0x60, 0x100_0000))),
        ("diario fuera", Box::new(|s: &mut Vec<u8>| disco::poner_u32(s, 0xE0, 0))),
        ("libres de más", Box::new(|s: &mut Vec<u8>| poner_bloques(s, 1000, 2000))),
        ("bloque enorme", Box::new(|s: &mut Vec<u8>| disco::poner_u32(s, 0x18, 40))),
    ] {
        let mut d2 = copia(&d);
        cambiar_ext(&mut d2, P1.1, |s| f(s));
        let e = ver_ext(&mut d2);
        assert!(e.recuperar || e.errores || !e.limpio || e.impide.is_some(), "{}: {:?}", que, e);
        let v = aplicar::ver(&mut d2, "nvme0", "", &[0; 16]).unwrap();
        assert!(plan::calcular_con(&v, Pedido::Encoger(2, 0), PI5, &mut guids()).is_err(), "{}", que);
    }
    // Basura en el superbloque: no se cae.
    for i in 0..1024 {
        let mut d2 = copia(&d);
        cambiar_ext(&mut d2, P1.1, |s| s[i] ^= 0xFF);
        let _ = reconocer::reconocer(&mut d2, P1.1, fin);
    }
}

#[test]
fn plan_pi_encoger_y_texto() {
    let mut d = raspberry(64 * GB, 10 * GB);
    let v = aplicar::ver(&mut d, "nvme0", "SSD", &[0; 16]).unwrap();
    assert_eq!(v.tabla.clase, gpt::Clase::Mbr);
    assert!(matches!(&v.contenidos[0], reconocer::Contenido::Fat { bits: 32, autoboot: Some(None), .. }));
    // En un PC, un MBR sigue siendo solo para borrarlo entero.
    assert!(plan::calcular(&v, Pedido::Encoger(2, 0), &mut guids()).unwrap_err().contains("MBR"));
    let p = plan::calcular_con(&v, Pedido::Encoger(2, 0), PI5, &mut guids()).unwrap();
    assert_eq!(p.modo, Modo::Encoger);
    assert!(!p.nvram);
    assert_eq!(p.pi, Some(plan::Pi { fat_linux: 1, fat_dashos: 3, dashos: 4, defecto: plan::Defecto::Otro }));
    let (n, fin_ext) = p.encoger.unwrap();
    assert_eq!(n, 2);
    // Linux se queda con lo usado más su margen, en bloques enteros.
    assert_eq!((fin_ext - P1.1) * 512, 10 * GB + plan::MARGEN_LINUX);
    let Esp::Nueva(a, b, _) = p.esp else { panic!() };
    assert_eq!((a, b - a), (fin_ext, plan::TAMANO_ARRANQUE_PI / 512));
    assert_eq!(p.dashos.0, b);
    assert_eq!(p.dashos.1, d.sectores);
    let t = plan::texto(&p, &v);
    assert!(t.contains("pi 1 3 4 linux") && t.contains("autoboot.txt") && t.contains("reboot \"0 tryboot\"") && t.contains("de Linux"), "{}", t);
    assert!(t.contains("Antes:") && t.contains("Después:"), "{}", t);
    let leido = plan::leer(&t).unwrap();
    assert_eq!(leido, p);
    plan::comprobar(&leido, &v).unwrap();
    // Por omisión DashOS: el aviso y su línea.
    let op = plan::Opciones { defecto: plan::Defecto::DashOS, ..PI5 };
    let pd = plan::calcular_con(&v, Pedido::Encoger(2, 0), op, &mut guids()).unwrap();
    let td = plan::texto(&pd, &v);
    assert!(td.contains("pi 1 3 4 dashos") && td.contains("AVISO"), "{}", td);
    plan::comprobar(&plan::leer(&td).unwrap(), &v).unwrap();
    // Dejando a DashOS un tamaño: Linux se queda con el resto.
    let pq = plan::calcular_con(&v, Pedido::Encoger(2, 20 * GB), PI5, &mut guids()).unwrap();
    assert_eq!((pq.dashos.1 - pq.dashos.0) * 512, 20 * GB);
    assert!(pq.encoger.unwrap().1 > fin_ext);
    plan::comprobar(&pq, &v).unwrap();
    // El autoboot.txt.
    let pi = p.pi.unwrap();
    assert_eq!(plan::autoboot_txt(&pi), "[all]\ntryboot_a_b=1\nboot_partition=1\n[tryboot]\nboot_partition=3\n");
    assert_eq!(plan::autoboot_txt(&pd.pi.unwrap()), "[all]\ntryboot_a_b=1\nboot_partition=3\n[tryboot]\nboot_partition=1\n");
    assert!(plan::autoboot_nuestro(plan::autoboot_txt(&pd.pi.unwrap()).as_bytes(), &pi));
    assert!(!plan::autoboot_nuestro(b"[all]\nboot_partition=2\n", &pi));
    // Hueco: con sitio libre al final (una imagen sin expandir), sin encoger.
    let mut dh = Disperso::nuevo(64 * GB);
    mbr(&mut dh, &[(0x0C, P1.0, P1.1), (0x83, P1.1, 8 * 1024 * MIB)]);
    fat::formatear_fat32(&mut dh, P1.0, P1.1, "bootfs", 1).unwrap();
    let vh = aplicar::ver(&mut dh, "nvme0", "", &[0; 16]).unwrap();
    let ph = plan::calcular_con(&vh, Pedido::Hueco(None), PI5, &mut guids()).unwrap();
    assert_eq!(ph.esp, Esp::Nueva(8 * 1024 * MIB, 8 * 1024 * MIB + plan::TAMANO_ARRANQUE_PI / 512, ph.esp_guid()));
    plan::comprobar(&plan::leer(&plan::texto(&ph, &vh)).unwrap(), &vh).unwrap();
}

trait EspGuid {
    fn esp_guid(&self) -> [u8; 16];
}
impl EspGuid for plan::Plan {
    fn esp_guid(&self) -> [u8; 16] {
        match self.esp {
            Esp::Nueva(_, _, g) => g,
            _ => [0; 16],
        }
    }
}

/// El pendrive de la Pi 5 (MBR, sin GUID de partición) se reconoce por su firma de disco y no se ofrece.
#[test]
fn pendrive_mbr_de_arranque() {
    let mut d = raspberry(16 * GB, 2 * GB);
    let v = aplicar::ver(&mut d, "usb0", "", &aplicar::arranque_mbr(FIRMA_DISCO)).unwrap();
    assert!(v.de_arranque);
    for pedido in [Pedido::Encoger(2, 0), Pedido::Hueco(None), Pedido::DiscoEntero] {
        assert!(plan::calcular_con(&v, pedido, PI5, &mut guids()).unwrap_err().contains("pendrive"));
    }
    // Otra firma, ceros o la marca con algo detrás: no es él.
    assert!(!aplicar::ver(&mut d, "usb0", "", &aplicar::arranque_mbr(FIRMA_DISCO ^ 1)).unwrap().de_arranque);
    assert!(!aplicar::ver(&mut d, "usb0", "", &[0; 16]).unwrap().de_arranque);
    let mut raro = aplicar::arranque_mbr(FIRMA_DISCO);
    raro[15] = 1;
    assert!(!aplicar::ver(&mut d, "usb0", "", &raro).unwrap().de_arranque);
    // Con GPT, la marca no es el GUID de ninguna partición.
    let mut g = disco_con(8 * GB, &[(guid(9), 2048, 4096)]);
    assert!(!aplicar::ver(&mut g, "nvme0", "", &aplicar::arranque_mbr(FIRMA_DISCO)).unwrap().de_arranque);
}

#[test]
fn plan_pi_paradas() {
    let base = raspberry(64 * GB, 10 * GB);
    let fin = base.sectores;
    let pide = |d: &mut Disperso| {
        let v = aplicar::ver(d, "nvme0", "", &[0; 16]).unwrap();
        plan::calcular_con(&v, Pedido::Encoger(2, 0), PI5, &mut guids())
    };
    // Ya hay un autoboot.txt que no es nuestro.
    let mut d = copia(&base);
    let mut f = fat::Fat::abrir(&mut d, P1.0, P1.1).unwrap();
    f.poner_fichero(&mut d, 0, "AUTOBOOT.TXT", b"[all]\nboot_partition=2\n").unwrap();
    assert!(pide(&mut d).unwrap_err().contains("autoboot.txt"));
    // Cuatro primarias, tres, una extendida.
    for ps in [
        vec![(0x0C, P1.0, P1.1), (0x83, P1.1, fin - 4096), (0x82, fin - 4096, fin - 2048), (0x83, fin - 2048, fin)],
        vec![(0x0C, P1.0, P1.1), (0x83, P1.1, fin - 4096), (0x82, fin - 4096, fin)],
    ] {
        let mut d = copia(&base);
        mbr(&mut d, &ps);
        let m = pide(&mut d).unwrap_err();
        assert!(m.contains("cuatro"), "{}", m);
    }
    let mut d = copia(&base);
    mbr(&mut d, &[(0x0C, P1.0, P1.1), (0x83, P1.1, fin - 4096), (0x05, fin - 4096, fin)]);
    assert!(pide(&mut d).unwrap_err().contains("extendida"));
    // La partición 1 no es FAT.
    let mut d = copia(&base);
    mbr(&mut d, &[(0x83, P1.1, fin), (0x0C, P1.0, P1.1)]);
    assert!(pide(&mut d).unwrap_err().contains("partición 1"));
    // Linux casi lleno, sucio, montado.
    let mut d = raspberry(64 * GB, 60 * GB);
    assert!(pide(&mut d).unwrap_err().contains("casi lleno"));
    // Cabe Linux, pero no queda sitio para DashOS.
    let mut d = raspberry(64 * GB, 57 * GB);
    assert!(pide(&mut d).unwrap_err().contains("no hay sitio"));
    let mut d = copia(&base);
    cambiar_ext(&mut d, P1.1, |s| disco::poner_u16(s, 0x3A, 0));
    assert!(pide(&mut d).unwrap_err().contains("fsck"));
    let mut d = copia(&base);
    cambiar_ext(&mut d, P1.1, |s| o_u32(s, 0x60, 0x4));
    assert!(pide(&mut d).unwrap_err().contains("apágalo"));
    // La 1 no se encoge; disco entero en la Pi, aún no; una GPT en la Pi, aún no.
    let mut d = copia(&base);
    let v = aplicar::ver(&mut d, "nvme0", "", &[0; 16]).unwrap();
    assert!(plan::calcular_con(&v, Pedido::Encoger(1, 0), PI5, &mut guids()).is_err());
    assert!(plan::calcular_con(&v, Pedido::DiscoEntero, PI5, &mut guids()).is_err());
    let mut g = disco_con(64 * GB, &[(tipos::LINUX, MIB, 30 * 1024 * MIB)]);
    let vg = aplicar::ver(&mut g, "nvme0", "", &[0; 16]).unwrap();
    assert!(plan::calcular_con(&vg, Pedido::Hueco(None), PI5, &mut guids()).unwrap_err().contains("MBR"));
    // Planes escritos a mano.
    let p = plan::calcular_con(&v, Pedido::Encoger(2, 0), PI5, &mut guids()).unwrap();
    let t = plan::texto(&p, &v);
    assert!(plan::leer(&t.replace("nvram no", "nvram si")).is_err());
    assert!(plan::leer(&t.replace("pi 1 3 4 linux", "pi 1 3 3 linux")).is_err());
    assert!(plan::leer(&t.replace("pi 1 3 4 linux", "pi 1 3 9 linux")).is_err());
    assert!(plan::leer(&t.replace("pi 1 3 4 linux", "pi 1 3 4 windows")).is_err());
    let otro = plan::leer(&t.replace("pi 1 3 4 linux", "pi 1 4 3 linux")).unwrap();
    assert!(plan::comprobar(&otro, &v).is_err());
    // Sin la línea pi, el plan es de un PC: no casa con un MBR.
    let sin: String = t.lines().filter(|l| !l.starts_with("pi ")).map(|l| format!("{}\n", l)).collect();
    assert!(plan::comprobar(&plan::leer(&sin).unwrap(), &v).is_err());
    // La FAT de arranque nueva dentro de lo que se queda Linux.
    let Esp::Nueva(a, b, _) = p.esp else { panic!() };
    let malo = t.replace(&format!("esp nueva {} {} ", a, b), &format!("esp nueva {} {} ", a - 2048, b - 2048));
    assert!(plan::comprobar(&plan::leer(&malo).unwrap(), &v).is_err());
    // Encoger por debajo de lo que dejaría el cálculo.
    let (_, f) = p.encoger.unwrap();
    let malo = t.replace(&format!("encoger 2 {}", f), &format!("encoger 2 {}", f - 2048));
    assert!(plan::comprobar(&plan::leer(&malo).unwrap(), &v).is_err());
}

#[test]
fn aplicar_pi_encoger_y_reinstalar() {
    let base = raspberry(64 * GB, 10 * GB);
    let mut d = copia(&base);
    let v = aplicar::ver(&mut d, "nvme0", "SSD", &[0; 16]).unwrap();
    let p = plan::calcular_con(&v, Pedido::Encoger(2, 0), PI5, &mut guids()).unwrap();
    // Sin el arranque de la Pi o sin saber encoger ext4: se para sin escribir nada.
    for e in [Falso { pi: Vec::new(), ..falso_pi() }, Falso { ext4: false, ..falso_pi() }] {
        let mut e = e;
        let mut d2 = copia(&base);
        let antes = d2.escrituras;
        assert!(aplicar::aplicar(&mut d2, &p, "nvme0", "SSD", &[0; 16], &mut e).is_err());
        assert_eq!(d2.escrituras, antes);
    }
    let mut e = falso_pi();
    aplicar::aplicar(&mut d, &p, "nvme0", "SSD", &[0; 16], &mut e).unwrap_or_else(|m| panic!("{}: {:?}", m, e.registro));
    linux_intacto(&mut d, &base, usize::MAX);
    assert!(e.nvram.is_empty());
    let t = gpt::leer(&mut d).unwrap();
    let q = |n: u32| t.particiones.iter().find(|q| q.numero == n).unwrap().clone();
    assert_eq!(q(2).hasta, p.encoger.unwrap().1);
    assert_eq!((q(3).tipo[0], q(3).desde), (0x0C, p.encoger.unwrap().1));
    assert_eq!((q(4).tipo[0], q(4).desde, q(4).hasta), (0x7F, p.dashos.0, p.dashos.1));
    let f3 = fat::Fat::abrir(&mut d, q(3).desde, q(3).hasta).unwrap();
    for (n, x) in &e.pi {
        let en = f3.buscar(&mut d, 0, n).unwrap().unwrap();
        assert_eq!(&f3.leer(&mut d, &en).unwrap(), x);
    }
    assert!(f3.buscar(&mut d, 0, "TABLAS.BIN").unwrap().is_some());
    let f1 = fat::Fat::abrir(&mut d, P1.0, P1.1).unwrap();
    let ab = f1.buscar(&mut d, 0, "autoboot.txt").unwrap().unwrap();
    assert_eq!(f1.leer(&mut d, &ab).unwrap(), plan::autoboot_txt(&p.pi.unwrap()).as_bytes());
    // El sistema, al principio de la partición de DashOS.
    assert_eq!(&d.datos[&p.dashos.0][..8], b"DashFS\0\0");
    // Repetir el mismo plan: no (el disco cambió). Reinstalar, sí; y con DashOS por omisión, el autoboot cambia.
    assert!(aplicar::aplicar(&mut d, &p, "nvme0", "SSD", &[0; 16], &mut falso_pi()).is_err());
    let v = aplicar::ver(&mut d, "nvme0", "SSD", &[0; 16]).unwrap();
    assert!(plan::calcular_con(&v, Pedido::Encoger(2, 0), PI5, &mut guids()).unwrap_err().contains("reinstalar"));
    let op = plan::Opciones { defecto: plan::Defecto::DashOS, ..PI5 };
    let p2 = plan::calcular_con(&v, Pedido::Reinstalar, op, &mut guids()).unwrap();
    assert_eq!(p2.esp, Esp::Existente(3));
    let t2 = plan::texto(&p2, &v);
    aplicar::aplicar(&mut d, &plan::leer(&t2).unwrap(), "nvme0", "SSD", &[0; 16], &mut falso_pi()).unwrap();
    let f1 = fat::Fat::abrir(&mut d, P1.0, P1.1).unwrap();
    let ab = f1.buscar(&mut d, 0, "autoboot.txt").unwrap().unwrap();
    assert_eq!(f1.leer(&mut d, &ab).unwrap(), b"[all]\ntryboot_a_b=1\nboot_partition=3\n[tryboot]\nboot_partition=1\n");
}

/// El corte de luz en cada sector de la instalación en la Pi: Linux arranca siempre, y la instalación se repite
/// (encogiendo o reinstalando, según quedó) y acaba bien.
#[test]
fn aplicar_pi_cortado_en_cada_sector() {
    let base = raspberry(64 * GB, 10 * GB);
    let mut d0 = copia(&base);
    let v = aplicar::ver(&mut d0, "nvme0", "SSD", &[0; 16]).unwrap();
    let p = plan::calcular_con(&v, Pedido::Encoger(2, 0), PI5, &mut guids()).unwrap();
    let antes = d0.escrituras;
    aplicar::aplicar(&mut d0, &p, "nvme0", "SSD", &[0; 16], &mut falso_pi()).unwrap();
    let total = d0.escrituras - antes;
    assert!(total > 100);
    // Cuántos cortes quedaron con la ext4 ya encogida y el MBR de antes, con el MBR nuevo sin autoboot.txt, y antes.
    let (mut encogida, mut sin_autoboot, mut nada) = (0, 0, 0);
    for corte in 0..total {
        let mut d = copia(&base);
        d.corte = Some(corte);
        assert!(aplicar::aplicar(&mut d, &p, "nvme0", "SSD", &[0; 16], &mut falso_pi()).is_err(), "corte {}", corte);
        d.corte = None;
        linux_intacto(&mut d, &base, corte);
        let v = aplicar::ver(&mut d, "nvme0", "SSD", &[0; 16]).unwrap();
        let ya = v.tabla.particiones.iter().any(plan::es_dashos);
        match (&v.contenidos[1], ya) {
            (_, true) => sin_autoboot += 1,
            (reconocer::Contenido::Ext(x), false) if x.tamano() < (v.tabla.particiones[1].hasta - P1.1) * 512 => encogida += 1,
            _ => nada += 1,
        }
        let pedido = if ya { Pedido::Reinstalar } else { Pedido::Encoger(2, 0) };
        let p2 = plan::calcular_con(&v, pedido, PI5, &mut guids()).unwrap_or_else(|m| panic!("corte {}: {}", corte, m));
        aplicar::aplicar(&mut d, &p2, "nvme0", "SSD", &[0; 16], &mut falso_pi()).unwrap_or_else(|m| panic!("corte {}: {}", corte, m));
        linux_intacto(&mut d, &base, corte);
        let t = gpt::leer(&mut d).unwrap();
        assert_eq!(t.particiones.len(), 4, "corte {}", corte);
        let f1 = fat::Fat::abrir(&mut d, P1.0, P1.1).unwrap();
        assert!(f1.buscar(&mut d, 0, "autoboot.txt").unwrap().is_some(), "corte {}", corte);
    }
    assert!(nada > 0 && encogida > 100 && sin_autoboot > 0, "{} {} {} de {}", nada, encogida, sin_autoboot, total);
    println!("cortes: {} sin tocar, {} con la ext4 encogida, {} con el MBR nuevo y sin autoboot.txt", nada, encogida, sin_autoboot);
}

/// Un PC con Linux (GPT, ESP y ext4): se encoge la ext4 y DashOS va detrás, con su entrada en la ESP de Linux.
#[test]
fn aplicar_gpt_encoger_ext4() {
    let fin_l = 60 * 1024 * MIB;
    let mut d = disco_con(64 * GB, &[(tipos::ESP, MIB, 513 * MIB), (tipos::LINUX_RAIZ_X86_64, 513 * MIB, fin_l)]);
    fat::formatear_fat32(&mut d, MIB, 513 * MIB, "ESP", 9).unwrap();
    let bloques = (fin_l - 513 * MIB) / 8;
    disco::escribir_bytes(&mut d, 513 * MIB * 512 + 1024, &superbloque_ext4(bloques, bloques - (20 * GB) / 4096)).unwrap();
    let base = copia(&d);
    let v = aplicar::ver(&mut d, "nvme0", "", &[0; 16]).unwrap();
    let p = plan::calcular(&v, Pedido::Encoger(2, 0), &mut guids()).unwrap();
    assert_eq!(p.esp, Esp::Existente(1));
    assert_eq!((p.encoger.unwrap().1 - 513 * MIB) * 512, 24 * GB);
    assert!(plan::texto(&p, &v).contains("de Linux"));
    // Sin saber encoger ext4: nada escrito.
    let antes = d.escrituras;
    assert!(aplicar::aplicar(&mut d, &p, "nvme0", "", &[0; 16], &mut Falso::nuevo()).is_err());
    assert_eq!(d.escrituras, antes);
    let mut e = Falso::nuevo();
    e.ext4 = true;
    aplicar::aplicar(&mut d, &p, "nvme0", "", &[0; 16], &mut e).unwrap();
    let t = gpt::leer(&mut d).unwrap();
    assert_eq!(t.copias, Copias::Iguales);
    let l = t.particiones.iter().find(|q| q.numero == 2).unwrap();
    assert_eq!(l.hasta, p.encoger.unwrap().1);
    match reconocer::reconocer(&mut d, l.desde, l.hasta) {
        reconocer::Contenido::Ext(x) => assert_eq!(x.tamano(), (l.hasta - l.desde) * 512),
        c => panic!("{:?}", c),
    }
    assert!(t.particiones.iter().any(|q| q.tipo == tipos::DASHOS && q.desde == p.dashos.0));
    assert_eq!(e.nvram.len(), 1);
    let _ = base;
}

/// Pone bits en un u32 del superbloque.
fn o_u32(s: &mut [u8], o: usize, bits: u32) {
    let v = disco::u32_en(s, o) | bits;
    disco::poner_u32(s, o, v);
}

// S56, paso 1a: lo del primer arranque (idioma, teclado, zona, la primera cuenta y el nombre del equipo).

const ZONAS_PRUEBA: &[&str] = &["UTC", "Europe/Madrid", "Europe/London", "Atlantic/Canary", "America/Argentina/Buenos_Aires"];

fn ajustes_ana() -> ajustes::Ajustes {
    let mut a = ajustes::Ajustes::para("español", 12345);
    a.completo = String::from("Ana García");
    a.usuario = String::from("ana");
    a
}

#[test]
fn primer_arranque_lo_de_serie() {
    let a = ajustes::Ajustes::para("español", 7);
    assert_eq!((a.teclado.as_str(), a.zona.as_str()), ("es", "Europe/Madrid"));
    let e = ajustes::Ajustes::para("english", 7);
    assert_eq!((e.teclado.as_str(), e.zona.as_str()), ("us", "Europe/London"));
    assert_eq!(ajustes::zona_por_idioma("klingon"), "UTC");
    // La lista de idiomas: el de serie primero, los de los catálogos detrás, sin repetir ni nombres que no valen.
    assert_eq!(ajustes::idiomas(&["español", "english", "español", "../x", ""]), vec!["english", "español"]);
    assert_eq!(ajustes::nombre_idioma("español"), "Español");
    assert!(ajustes::TECLADOS.iter().map(|t| t.0).eq(["es", "us", "gb", "de", "fr"]));
}

#[test]
fn primer_arranque_nombre_del_equipo() {
    let p = ajustes::equipo_propuesto(0xdead_beef);
    assert!(p.starts_with("dashos-") && p.len() == 11 && ajustes::equipo_valido(&p), "{}", p);
    assert_ne!(ajustes::equipo_propuesto(1), ajustes::equipo_propuesto(2));
    for bueno in ["dashos-k3f9", "a", "pc-de-ana", &"x".repeat(63)] {
        assert!(ajustes::equipo_valido(bueno), "{}", bueno);
    }
    for malo in ["", "-pc", "pc-", "pc de ana", "pc_ana", "pc.local", "señal", &"x".repeat(64)] {
        assert!(!ajustes::equipo_valido(malo), "{}", malo);
    }
    assert_eq!(ajustes::equipo_normal("  PC-Ana "), "pc-ana");
}

#[test]
fn primer_arranque_cuenta_y_claves() {
    use ajustes::Mal;
    let vacia = cuentas::Cuentas::vacia();
    assert_eq!(ajustes::comprobar_cuenta(&vacia, "", "Ana"), Err(Mal::UsuarioVacio));
    assert_eq!(ajustes::comprobar_cuenta(&vacia, "  ", "Ana"), Err(Mal::UsuarioVacio));
    assert_eq!(ajustes::comprobar_cuenta(&vacia, "ana", "Ana García"), Ok(()));
    assert_eq!(ajustes::comprobar_cuenta(&vacia, "1ana", ""), Err(Mal::Cuenta(cuentas::Fallo::NombreMalo)));
    assert_eq!(ajustes::comprobar_cuenta(&vacia, "ana garcía", ""), Err(Mal::Cuenta(cuentas::Fallo::NombreMalo)));
    assert_eq!(ajustes::comprobar_cuenta(&vacia, "root", ""), Err(Mal::Cuenta(cuentas::Fallo::Reservado)));
    assert_eq!(ajustes::comprobar_cuenta(&vacia, "ana", "a:b"), Err(Mal::Cuenta(cuentas::Fallo::CompletoMalo)));
    // Repetido: contra las que ya hay (en la Bienvenida puede haberlas), sin distinguir mayúsculas.
    let (ya, _, _) = cuentas::Cuentas::leer(b"Ana:1000:1000:Ana:Ana:activa\n", b"admin:10:Ana\n");
    assert_eq!(ajustes::comprobar_cuenta(&ya, "ANA", ""), Err(Mal::Cuenta(cuentas::Fallo::YaExiste)));
    assert_eq!(ajustes::comprobar_claves(b"corta", b"corta"), Err(Mal::ClaveCorta));
    assert_eq!(ajustes::comprobar_claves(b"una larga", b"otra larga"), Err(Mal::ClavesDistintas));
    assert_eq!(ajustes::comprobar_claves(b"clave de ana", b"clave de ana"), Ok(()));
    // El nombre de usuario que se propone.
    assert_eq!(ajustes::usuario_propuesto("Ana García"), "ana");
    assert_eq!(ajustes::usuario_propuesto("Íñigo"), "inigo");
    assert_eq!(ajustes::usuario_propuesto("  Ñu "), "nu");
    assert_eq!(ajustes::usuario_propuesto("123"), "");
    assert_eq!(ajustes::usuario_propuesto("Root"), "");
}

#[test]
fn primer_arranque_comprobar_todo() {
    use ajustes::Mal;
    let a = ajustes_ana();
    assert_eq!(a.comprobar(ZONAS_PRUEBA), Ok(()));
    let mut b = a.clone();
    b.teclado = String::from("dvorak");
    assert_eq!(b.comprobar(ZONAS_PRUEBA), Err(Mal::Teclado));
    let mut b = a.clone();
    b.zona = String::from("Mars/Olympus");
    assert_eq!(b.comprobar(ZONAS_PRUEBA), Err(Mal::Zona));
    let mut b = a.clone();
    b.equipo = String::from("pc de ana");
    assert_eq!(b.comprobar(ZONAS_PRUEBA), Err(Mal::Equipo));
    let mut b = a.clone();
    b.idioma = String::from("../x");
    assert_eq!(b.comprobar(ZONAS_PRUEBA), Err(Mal::Idioma));
    let mut b = a.clone();
    b.usuario = String::new();
    assert_eq!(b.comprobar(ZONAS_PRUEBA), Err(Mal::UsuarioVacio));
    // La búsqueda de zonas.
    assert_eq!(ajustes::buscar_zonas(ZONAS_PRUEBA, "mad"), vec!["Europe/Madrid"]);
    assert_eq!(ajustes::buscar_zonas(ZONAS_PRUEBA, "EUROPE"), vec!["Europe/Madrid", "Europe/London"]);
    assert_eq!(ajustes::buscar_zonas(ZONAS_PRUEBA, "buenos aires"), vec!["America/Argentina/Buenos_Aires"]);
    assert_eq!(ajustes::buscar_zonas(ZONAS_PRUEBA, "").len(), ZONAS_PRUEBA.len());
    assert!(ajustes::buscar_zonas(ZONAS_PRUEBA, "xyz").is_empty());
    assert_eq!(ajustes::nombre_zona("America/Argentina/Buenos_Aires"), "Buenos Aires (America/Argentina)");
    assert_eq!(ajustes::nombre_zona("UTC"), "UTC");
}

#[test]
fn primer_arranque_texto_ida_y_vuelta() {
    let a = ajustes_ana();
    let t = a.texto(Some(b"clave: de\nAna \xff"));
    assert!(!t.contains("clave: de"), "la contraseña va en hexadecimal: {}", t);
    let (b, clave) = ajustes::Ajustes::leer(&t).unwrap();
    assert_eq!(b, a);
    assert_eq!(clave, b"clave: de\nAna \xff");
    // Sin contraseña (el resumen, el registro): no la lleva.
    let (_, sin) = ajustes::Ajustes::leer(&a.texto(None)).unwrap();
    assert!(sin.is_empty());
    // Falta un ajuste, sobra uno, se repite o la contraseña no es hexadecimal: no vale.
    assert!(ajustes::Ajustes::leer("idioma english\n").is_none());
    assert!(ajustes::Ajustes::leer(&(a.texto(None) + "otro x\n")).is_none());
    assert!(ajustes::Ajustes::leer(&(a.texto(None) + "zona UTC\n")).is_none());
    assert!(ajustes::Ajustes::leer(&(a.texto(None) + "clave zz\n")).is_none());
    assert!(ajustes::Ajustes::leer(&(a.texto(None) + "clave abc\n")).is_none());
}

#[test]
fn primer_arranque_lo_que_se_escribe() {
    let a = ajustes_ana();
    let f: std::collections::BTreeMap<&str, String> = a.ficheros_sistema().into_iter().map(|(c, d)| (c, String::from_utf8(d).unwrap())).collect();
    assert_eq!(f["Prefs/timezone"], "Europe/Madrid\n");
    assert_eq!(f["Prefs/Env-Archive/Sys/teclado"], "es\n");
    assert!(f["Prefs/Network/hostname"].starts_with("dashos-"));
    let locale = &f["Prefs/Env-Archive/Sys/locale"];
    assert!(locale.contains("languages = español\n") && locale.contains("country = españa\n"), "{}", locale);
    assert_eq!(ajustes::idioma_de_locale(locale.as_bytes()), "español");
    assert_eq!(ajustes::idioma_de_locale(b"# nada\n"), "english");
    assert_eq!(ajustes::idioma_de_locale(b"languages = , english\n"), "english");
    assert_eq!(ajustes::teclado_de(b"gb\n"), Some("gb"));
    assert_eq!(ajustes::teclado_de(b"xx\n"), None);
    // La cuenta, en su volumen: su idioma.
    assert_eq!(a.ficheros_cuenta(), vec![("Prefs/Env-Archive/Sys/locale", locale.clone().into_bytes())]);
    // Las cuentas: solo la nueva, administradora, con su volumen de su nombre; nada de la contraseña.
    let (u, g, uid) = a.cuentas().unwrap();
    let (u, g) = (String::from_utf8(u).unwrap(), String::from_utf8(g).unwrap());
    assert_eq!(uid, 1000);
    assert!(u.ends_with("\nana:1000:1000:Ana García:ana:activa\n"), "{}", u);
    assert!(g.ends_with("\nadmin:10:ana\n"), "{}", g);
    assert!(!u.contains("Ana:") && !u.contains("Carla"));
    let (c, informe, _) = cuentas::Cuentas::leer(u.as_bytes(), g.as_bytes());
    assert_eq!((c.todas().count(), informe.malas, c.es_admin(1000)), (1, 0, true));
    // Lo que hay en la imagen (Ana y Carla, y las líneas rotas del disco de pruebas): sus volúmenes, para borrarlos.
    let imagen = b"# cabecera\nAna:1000:1000:Ana:Ana:activa\nCarla:1001:1001:Carla:Carla:activa\nesto no es una cuenta\n";
    assert_eq!(ajustes::volumenes_de(imagen), vec!["Ana", "Carla"]);
    assert!(ajustes::volumenes_de(b"").is_empty());
}
