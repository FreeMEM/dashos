//! Hangar en DashOS (S8, S48: "Hangar es el catálogo y `Paq` es el motor"; lo pidió el usuario, 2026-12-10): la cara
//! gráfica de `Paq`, en `SYS:Programs/Hangar` (sale en el lanzador y se puede fijar en el dock). Uno solo para todo
//! DashOS: no hay uno por caja.
//!
//! - **Buscar**: lo que hay en los repositorios de Paq (sus índices firmados, como `paq search`), con su versión y su
//!   origen ("DashOS", "Amiga"), y debajo lo de la caja Linux, "Arch" y "Flathub" (como `paq search`; pruebas de uso,
//!   2026-12-12: antes Hangar no buscaba en Linux y no se podía instalar GIMP desde él). Se filtra al teclear, por el
//!   nombre y la descripción (solo aquí: las otras dos vistas lo enseñan todo); en la caja se busca lo último tecleado,
//!   tras una pausa, en el hilo de Paq.
//! - **Instalado**: lo de `paq list` (para todos, para ti y lo de la caja Linux).
//! - **Actualizaciones**: lo que haría `paq upgrade`, con la imagen de `SYS:` nueva si la hay (y su aviso de reiniciar),
//!   y el botón de ponerlo todo al día.
//! - **La ficha** de lo elegido: descripción, origen, versiones disponible e instalada, tamaño, permisos que pide, y
//!   Instalar, Quitar y Actualizar.
//!
//! Hangar no instala por su cuenta: cada botón hace la orden `paq` misma (`ordenes::paq::ejecutar`): `paq install x`,
//! `paq install --home x`, `paq remove [--home|--linux] x`, `paq upgrade [--home] x` y `paq upgrade`. Lo de todos va,
//! como desde el Shell, en una tanda de `guardian` (la contraseña de un administrador, una vez); lo tuyo, sin ella. Lo
//! que dice la orden se ve en la ventana mientras trabaja, y al acabar se vuelve a leer todo.
//!
//! Dos hilos: la ventana, y el de Paq, que tiene el servicio de archivos, la red y la tanda (lo que tarda) y avisa por
//! la puerta de la conexión con el compositor. Los textos, del catálogo del Shell (como Exchange); el tema y el acento,
//! los del sistema (`dashos_tema_v1`).
//!
//! Llaves: 1 `sesiones`, 2 archivos, 3 el compositor (lo lanza la barra o el dock).

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../../../usuario/src/ventana_cliente.rs"]
#[allow(dead_code)]
mod ventana_cliente;
// Pruebas de uso (2026-12-12): copiar y pegar en el buscador (Ctrl+C, Ctrl+X, Ctrl+V), con los programas de Linux y
// los demás.
#[path = "../hangar_orden.rs"]
mod hangar_orden;
#[path = "../../../usuario/src/portapapeles_cliente.rs"]
mod portapapeles_cliente;
#[path = "../../../usuario/src/idiomas.rs"]
#[allow(dead_code)]
mod idiomas;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};
use dashos::println;
use kit::controles::{Boton, Campo, Ciclo, Hijo, Interfaz, Lista, Segmentado, Texto};
use kit::lienzo::{Lienzo, Rect};
use kit::objetos::{atr, Arbol, Cuando, Obj, Que, Valor};
use kit::tema::Tema;
use ordenes::paq::{self as pq, Disponible, Nueva, Puesto};
use ordenes::{tr, trf, Orden};
use ventana_cliente::{self as vc, Cliente, Lamina};
use wayland::tablas::{dashos_tema_v1, wl_buffer, wl_compositor, wl_display, wl_keyboard, wl_pointer, wl_registry, wl_seat, xdg_surface, xdg_toplevel, xdg_wm_base, zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1};
use wayland::Escritor;

dashos::programa!(principal);
dashos::monton!();

const COMPOSITOR: u32 = 3;
const TITULO: &str = "Hangar";
const ANCHO: i32 = 1080;
const ALTO: i32 = 700;
const MAX_ANCHO: i32 = 3840;
const MAX_ALTO: i32 = 2160;
/// Los objetos propios (los de `ventana_cliente` llegan al 14).
const POOL_2: u32 = 17;
const BUFER_2: u32 = 16;
const TEMA: u32 = 43;
/// La barra de la ventana la pone el compositor (`zxdg_decoration_manager_v1`, modo 2), como en el Shell y Ajustes:
/// título, moverla, cambiarle el tamaño, maximizarla y cerrarla. Sin ella, la ventana salía sin marco.
const DECORACIONES: u32 = 44;
const DECORACION: u32 = 45;
const VA_1: usize = 0x58_0000_0000;
const VA_2: usize = 0x5a_0000_0000;
const MARCA_PUERTA: u64 = 0x4841_4e47_0000_0001;
/// Las líneas de lo que dice Paq que se ven a la vez.
const LINEAS_A_LA_VISTA: usize = 6;
/// Las letras de la versión en una fila de la lista, como mucho (la columna es de ancho fijo).
const MAX_VERSION_FILA: usize = 10;
/// Las filas de la lista que se ven, como poco; con la ventana más alta, más (pruebas de uso, 2026-12-12: con 8 fijas,
/// media ventana se quedaba vacía, y más maximizada).
const FILAS: i64 = 8;
/// Lo que ocupa lo demás de la ventana en alto (título, buscador, lo de debajo y lo que dice Paq): el resto, para filas.
/// Con sitio para unas cinco líneas de Paq al instalar (pruebas de uso, 2026-12-12: con 180, "pide la clave..." se
/// salía por abajo).
const ALTO_SIN_LISTA: i32 = 300;
/// Buscar en la caja Linux: la pausa tras la última tecla (lo tecleado seguido es una sola búsqueda), lo más que se
/// espera (la primera vez, pacman y Flatpak bajan sus índices) y cuántos resultados se enseñan.
const PAUSA_BUSCAR_US: u64 = 500_000;
const PLAZO_BUSCAR_US: u64 = 180_000_000;
const MAX_HALLADOS: usize = 60;

// --- El hilo de Paq ---------------------------------------------------------------------------------------------------

enum Trabajo {
    /// Leer todo: los repositorios, lo instalado, lo de la caja Linux y las actualizaciones.
    Leer,
    /// `paq <args>`, y luego leer todo otra vez.
    Orden(String),
    /// Buscar en la caja Linux lo que haya en `PEDIDA_LINUX`.
    BuscarLinux,
}

/// Un paquete de Arch o un programa de Flathub hallado en la caja Linux.
#[derive(Clone)]
struct Hallado {
    id: String,
    nombre: String,
    version: String,
    descripcion: String,
    flathub: bool,
    instalado: bool,
}

/// Lo que se sabe de la imagen de `SYS:`.
#[derive(Clone, Default)]
struct DeSistema {
    /// Lo que se dice en la lista de actualizaciones (vacío: está al día o no hay de dónde bajarla).
    fila: String,
    /// Lo que se dice debajo (una nueva preparada, una vuelta atrás, un fallo al mirar).
    nota: String,
    /// Hay una nueva que `paq upgrade` prepararía.
    nueva: bool,
}

#[derive(Default)]
struct Datos {
    disponibles: Vec<Disponible>,
    avisos: Vec<String>,
    fallo: Option<String>,
    puestos: Vec<Puesto>,
    /// Lo de la caja Linux: nombre, versión y si es de Flathub (si no, de Arch).
    linux: Option<Vec<(String, String, bool)>>,
    nuevas: Vec<Nueva>,
    sistema: DeSistema,
}

enum Hecho {
    Datos(Box<Datos>),
    /// Una línea de lo que dice la orden (y si es de error).
    Linea(String, bool),
    /// La orden acabó, con su código.
    Fin(u64),
    /// Lo hallado en la caja Linux para la búsqueda número n (`None`: no hay caja; `Err`: no contestó).
    Linux(u32, Option<Result<Vec<Hallado>, String>>),
}

static TRABAJOS: dashos::hilos::Cola<Trabajo, 32> = dashos::hilos::Cola::nueva();
/// La búsqueda en la caja que se quiere ahora (su número y el texto): solo la última.
static PEDIDA_LINUX: dashos::hilos::Cola<(u32, String), 2> = dashos::hilos::Cola::nueva();
static BUSCA_LINUX: AtomicU32 = AtomicU32::new(0);
static HECHOS: dashos::hilos::Cola<Hecho, 256> = dashos::hilos::Cola::nueva();
static TIMBRE: AtomicU32 = AtomicU32::new(0);
static PUERTA: AtomicU32 = AtomicU32::new(0);

fn pedir(t: Trabajo) {
    TRABAJOS.con(|c| {
        let _ = c.meter(t);
    });
    TIMBRE.fetch_add(1, Ordering::Release);
    dashos::hilos::despertar(&TIMBRE, 1);
}

/// Deja `h` para la ventana y toca el timbre de su puerta.
fn avisar(h: Hecho) {
    let mut h = Some(h);
    for _ in 0..500 {
        match HECHOS.con(|c| c.meter(h.take().unwrap())) {
            Ok(()) => break,
            Err(x) => {
                h = Some(x);
                dashos::dormir_us(10_000);
            }
        }
    }
    let p = PUERTA.load(Ordering::Acquire);
    if p != 0 {
        dashos::canal_escribir(p, &[1], &[]);
    }
}

/// Lo que escribe la orden `paq`: a la ventana, línea a línea.
fn salida(donde: u32, texto: &str) {
    let error = donde == shell::protocolo::ERRORES;
    for l in texto.lines().filter(|l| !l.trim().is_empty()) {
        println!("  [hangar] paq: {}", l);
        avisar(Hecho::Linea(l.to_string(), error));
    }
}

fn hilo_paq(arg: u64) -> u64 {
    // SAFETY: `principal` dejó aquí la orden (un `Box` soltado) y no la vuelve a tocar: es solo de este hilo.
    let o: &mut Orden = unsafe { &mut *(arg as *mut Orden) };
    o.salida = Some(salida);
    loop {
        let visto = TIMBRE.load(Ordering::Acquire);
        let Some(t) = TRABAJOS.con(|c| c.sacar()) else {
            buscar_pendiente();
            dashos::hilos::esperar(&TIMBRE, visto, 10_000_000);
            continue;
        };
        match t {
            Trabajo::BuscarLinux => {
                buscar_pendiente();
                continue;
            }
            Trabajo::Leer => {}
            Trabajo::Orden(args) => {
                println!("  [hangar] paq {}", args);
                let rc = pq::ejecutar(o, &args);
                println!("  [hangar] paq {}: acaba con {}", args, rc);
                avisar(Hecho::Fin(rc));
            }
        }
        avisar(Hecho::Datos(Box::new(leer(o))));
    }
}

/// Busca en la caja Linux lo último pedido: tras la pausa, si no se tecleó más (si no, lo nuevo).
fn buscar_pendiente() {
    while let Some((n, t)) = PEDIDA_LINUX.con(|c| c.sacar()) {
        if BUSCA_LINUX.load(Ordering::Acquire) != n {
            continue;
        }
        dashos::dormir_us(PAUSA_BUSCAR_US);
        if BUSCA_LINUX.load(Ordering::Acquire) != n {
            continue;
        }
        let t0 = dashos::ahora_us();
        let r = buscar_linux(&t);
        println!(
            "  [hangar] linux \"{}\": {} en {} ms",
            t,
            match &r {
                None => String::from("sin caja"),
                Some(Ok(v)) => format!("{} hallados ({})", v.len(), v.iter().take(8).map(|h| h.id.as_str()).collect::<Vec<_>>().join(", ")),
                Some(Err(e)) => format!("no contesta ({})", e),
            },
            (dashos::ahora_us() - t0) / 1000
        );
        avisar(Hecho::Linux(n, r));
    }
}

fn buscar_linux(t: &str) -> Option<Result<Vec<Hallado>, String>> {
    pq::estado_linux()?;
    Some(match pq::pregunta_linux(dashos::protocolo::sesiones::PREGUNTA_BUSCAR, t, PLAZO_BUSCAR_US) {
        Ok(r) => Ok(r
            .lines()
            .filter_map(dashos::mundos_linux::resultado)
            .take(MAX_HALLADOS)
            .map(|x| Hallado {
                id: x.id.into(),
                nombre: x.nombre.into(),
                version: x.version.into(),
                descripcion: x.descripcion.into(),
                flathub: x.mundo == dashos::mundos_linux::Mundo::Flathub,
                instalado: x.instalado,
            })
            .collect()),
        Err(e) => Err(format!("{}", e)),
    })
}

fn leer(o: &mut Orden) -> Datos {
    let t0 = dashos::ahora_us();
    let mut d = Datos::default();
    match pq::disponibles(&mut o.s) {
        Ok((v, avisos)) => (d.disponibles, d.avisos) = (v, avisos),
        Err(f) => d.fallo = Some(format!("{}", f)),
    }
    d.puestos = pq::instalados(&mut o.s);
    d.linux = pq::paquetes_linux().map(|t| {
        t.lines().filter_map(dashos::mundos_linux::paquete).map(|p| (p.nombre.to_string(), p.version.to_string(), p.mundo == dashos::mundos_linux::Mundo::Flathub)).collect()
    });
    let (nuevas, malos) = pq::actualizables(&mut o.s);
    d.nuevas = nuevas;
    d.avisos.extend(malos);
    if let Some((estado, vuelta)) = pq::estado_sistema(&mut o.s) {
        use paq::sistema::Estado as E;
        if let Some((fallo, ahora)) = vuelta {
            d.sistema.nota = trf(2086, "The update to DashOS {} did not start well, so DashOS {} is back. paq upgrade tries it again.", &[&fallo, &ahora]);
        }
        match estado {
            Ok(E::AlDia { .. }) => {}
            Ok(E::Preparada { version }) => d.sistema.nota = trf(2083, "DashOS {} is ready: restart the computer to use it.", &[&version]),
            Ok(E::Nueva { de, a, ficheros, bytes, .. }) => {
                let de = de.unwrap_or_else(|| tr(2084, "the current one").into());
                d.sistema.fila = format!("DashOS ({})\t{}\t{}", tr(2089, "the system"), a, "DashOS");
                d.sistema.nota = trf(2085, "System update: DashOS {} to {} ({} files change, {} KB to download at most).", &[&de, &a, &ficheros, &bytes.div_ceil(1024)]);
                d.sistema.nueva = true;
            }
            Err(f) => d.sistema.nota = trf(2090, "The system update could not be checked: {}", &[&f]),
        }
    }
    println!(
        "  [hangar] leído en {} ms: {} paquetes en los repositorios, {} instalados, {} de la caja Linux, {} por actualizar{}",
        (dashos::ahora_us() - t0) / 1000,
        d.disponibles.len(),
        d.puestos.len(),
        d.linux.as_ref().map_or(0, Vec::len),
        d.nuevas.len(),
        if d.sistema.nueva { " y la imagen de SYS:" } else { "" }
    );
    d
}

// --- Lo que se enseña -------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Vista {
    Buscar,
    Instalado,
    Actualizaciones,
}

/// Una fila de la lista: un paquete, con lo que se sabe de él.
#[derive(Clone, Default)]
struct Fila {
    nombre: String,
    /// De la caja Linux (Arch, o Flathub si `flathub`).
    linux: bool,
    flathub: bool,
    /// La imagen de `SYS:`.
    sistema: bool,
    disponible: Option<Disponible>,
    para_todos: Option<Puesto>,
    para_ti: Option<Puesto>,
    version_linux: String,
    /// Hallado al buscar en la caja: su descripción, y si ya está instalado.
    corto_linux: String,
    /// El nombre de una aplicación de Flathub ("LibreOffice"), para titular su ficha (pruebas de uso, vuelta 15: se
    /// titulaba con su identificador, "org.libreoffice.LibreOffice"); vacío, el de la fila.
    titulo_linux: String,
    instalado_linux: bool,
    nueva_todos: Option<String>,
    nueva_ti: Option<String>,
}

impl Fila {
    fn corto(&self) -> String {
        if self.linux {
            return self.corto_linux.clone();
        }
        self.disponible.as_ref().map(|d| d.corto.clone()).or_else(|| self.para_todos.as_ref().or(self.para_ti.as_ref()).map(|p| p.corto.clone())).unwrap_or_default()
    }

    fn origen(&self) -> &'static str {
        match (self.linux, self.flathub) {
            (true, true) => "Flathub",
            (true, false) => "Arch",
            _ if self.amiga() => "Amiga",
            _ => "DashOS",
        }
    }

    /// S48, punto 7: un programa Amiga (de su índice, o instalado en `Packages:Amiga`).
    fn amiga(&self) -> bool {
        self.disponible.as_ref().is_some_and(|d| d.amiga) || self.para_todos.as_ref().is_some_and(|p| paq::motor::es_amiga(&p.cajon))
    }
}

fn tamano(b: u64) -> String {
    if b >= 1 << 20 {
        format!("{}.{} MB", b >> 20, (b % (1 << 20)) * 10 >> 20)
    } else if b >= 1024 {
        format!("{} KB", b.div_ceil(1024))
    } else {
        format!("{} bytes", b)
    }
}

/// Las filas de una vista, con el filtro `busca` (en minúsculas).
fn filas(d: &Datos, vista: Vista, busca: &str, hallados: &[Hallado]) -> Vec<Fila> {
    // Decisión del usuario (2026-12-11): el texto filtra solo en Buscar; Instalado y Actualizaciones lo enseñan todo.
    let busca = if vista == Vista::Buscar { busca } else { "" };
    let mut v: Vec<Fila> = Vec::new();
    let puesto = |nombre: &str, home: bool| d.puestos.iter().find(|p| p.nombre == nombre && p.home == home).cloned();
    let nueva = |nombre: &str, home: bool| d.nuevas.iter().find(|n| n.nombre == nombre && n.home == home).map(|n| n.a.clone());
    let con = |nombre: &str, disponible: Option<Disponible>| Fila {
        nombre: nombre.to_string(),
        disponible,
        para_todos: puesto(nombre, false),
        para_ti: puesto(nombre, true),
        nueva_todos: nueva(nombre, false),
        nueva_ti: nueva(nombre, true),
        ..Default::default()
    };
    // De cada nombre, la versión más alta de los repositorios (como la que instalaría Paq sin elegir).
    let mejor = |nombre: &str| {
        d.disponibles.iter().filter(|x| x.nombre == nombre).max_by(|a, b| {
            let va = paq::texto::leer_version(&a.version);
            let vb = paq::texto::leer_version(&b.version);
            match (va, vb) {
                (Some(a), Some(b)) => a.comparar(&b),
                _ => core::cmp::Ordering::Equal,
            }
        }).cloned()
    };
    match vista {
        Vista::Buscar => {
            for x in &d.disponibles {
                if v.iter().any(|f| f.nombre == x.nombre) || !pq::casa(busca, &x.nombre, &x.corto) {
                    continue;
                }
                v.push(con(&x.nombre, mejor(&x.nombre)));
            }
        }
        Vista::Instalado => {
            for p in d.puestos.iter().filter(|p| p.pedido && pq::casa(busca, &p.nombre, &p.corto)) {
                if !v.iter().any(|f| f.nombre == p.nombre && !f.linux) {
                    v.push(con(&p.nombre, mejor(&p.nombre)));
                }
            }
            for (n, ver, flathub) in d.linux.iter().flatten().filter(|(n, ..)| pq::casa(busca, n, "")) {
                v.push(Fila { nombre: n.clone(), linux: true, flathub: *flathub, version_linux: ver.clone(), instalado_linux: true, ..Default::default() });
            }
        }
        Vista::Actualizaciones => {
            if d.sistema.nueva && pq::casa(busca, "dashos", "") {
                v.push(Fila { nombre: String::from("DashOS"), sistema: true, ..Default::default() });
            }
            for n in d.nuevas.iter().filter(|n| pq::casa(busca, &n.nombre, "")) {
                if !v.iter().any(|f| f.nombre == n.nombre && !f.sistema) {
                    v.push(con(&n.nombre, mejor(&n.nombre)));
                }
            }
        }
    }
    // El sistema primero, luego lo de DashOS y luego lo de Linux; cada grupo por nombre.
    v.sort_by(|a, b| (!a.sistema, a.linux, a.nombre.clone()).cmp(&(!b.sistema, b.linux, b.nombre.clone())));
    // Lo hallado en la caja Linux, debajo y en su orden; primero lo que se llama justo así (el paquete "gimp", o el
    // programa "GIMP" de Flathub).
    if vista == Vista::Buscar {
        // Los paquetes de idioma (gimp-help-de, libreoffice-fresh-es, firefox-i18n-fr...), fuera, salvo si se buscan:
        // con "gimp" eran 40 de 48 (pruebas de uso, 2026-12-12).
        let de_idioma = |id: &str| ["-help-", "-i18n-", "-l10n-", "-langpack-", "-lang-"].iter().any(|t| id.contains(t)) || id.starts_with("libreoffice-fresh-") || id.starts_with("libreoffice-still-");
        let pide_idioma = de_idioma(&format!("{}-", busca)) || ["help", "i18n", "l10n", "lang"].iter().any(|t| busca.contains(t));
        let hallados: Vec<&Hallado> = hallados.iter().filter(|h| pide_idioma || !de_idioma(&h.id)).collect();
        let mut l: Vec<Fila> = hallados
            .iter()
            .map(|h| Fila {
                nombre: h.id.clone(),
                linux: true,
                flathub: h.flathub,
                version_linux: h.version.clone(),
                corto_linux: if h.flathub && !h.nombre.is_empty() { format!("{} - {}", h.nombre, h.descripcion) } else { h.descripcion.clone() },
                titulo_linux: if h.flathub { h.nombre.trim().to_string() } else { String::new() },
                instalado_linux: h.instalado,
                ..Default::default()
            })
            .collect();
        // Por lo que casa: lo que se llama así, lo que empieza así, lo que lo lleva dentro y lo que solo lo dice su
        // descripción (`hangar_orden.rs`).
        let busca = busca.trim().to_lowercase();
        let mut con_clave: Vec<((u8, usize), Fila)> = l.drain(..).zip(hallados).map(|(f, h)| (hangar_orden::clave(&busca, &h.id, &h.nombre), f)).collect();
        con_clave.sort_by_key(|(c, _)| *c);
        v.extend(con_clave.into_iter().map(|(_, f)| f));
    }
    v
}

/// El texto de una fila de la lista: nombre, su estado y su descripción; la versión y el origen, en columnas.
fn texto_fila(f: &Fila, d: &Datos, vista: Vista) -> String {
    if f.sistema {
        return d.sistema.fila.clone();
    }
    let version = if f.linux {
        f.version_linux.clone()
    } else if vista == Vista::Actualizaciones {
        f.nueva_todos.clone().or_else(|| f.nueva_ti.clone()).unwrap_or_default()
    } else if vista == Vista::Instalado {
        f.para_todos.as_ref().or(f.para_ti.as_ref()).map(|p| p.version.clone()).unwrap_or_default()
    } else {
        f.disponible.as_ref().map(|x| x.version.clone()).unwrap_or_default()
    };
    let marca = match (vista, f.para_todos.is_some() || f.para_ti.is_some() || f.instalado_linux) {
        (Vista::Buscar, true) => format!(" ({})", tr(2091, "installed")),
        _ if !f.linux && f.para_ti.is_some() && f.para_todos.is_none() => format!(" ({})", tr(2092, "yours")),
        _ => String::new(),
    };
    let corto = f.corto();
    let t = if corto.is_empty() { format!("{}{}", f.nombre, marca) } else { format!("{}{} · {}", f.nombre, marca, corto) };
    // Una versión larga ("0.4.5+gimp3rc1") pisaba el nombre: en la lista, recortada; entera, en la ficha.
    let version = if version.chars().count() > MAX_VERSION_FILA {
        format!("{}…", version.chars().take(MAX_VERSION_FILA - 1).collect::<String>())
    } else {
        version
    };
    format!("{}\t{}\t{}", t.replace(['|', '\t'], " "), version, f.origen())
}

/// La ficha: (título, descripción, los datos).
/// El título de la ficha de una fila de Linux: el nombre de la aplicación de Flathub, si lo hay; si no, el de la fila.
fn titulo(f: &Fila) -> String {
    if f.titulo_linux.is_empty() { f.nombre.clone() } else { f.titulo_linux.clone() }
}

/// La descripción de la ficha sin el nombre delante ("LibreOffice - The LibreOffice..." bajo el título "LibreOffice"
/// lo diría dos veces).
fn sin_titulo(f: &Fila, corto: String) -> String {
    match corto.strip_prefix(&format!("{} - ", f.titulo_linux)) {
        Some(resto) if !f.titulo_linux.is_empty() && !resto.is_empty() => resto.to_string(),
        _ => corto,
    }
}

fn ficha(f: Option<&Fila>, d: &Datos) -> (String, String, String) {
    let Some(f) = f else { return (String::new(), String::new(), String::new()) };
    if f.sistema {
        return (String::from("DashOS"), String::from(tr(2093, "The system image (SYS:). It is used from the next restart.")), d.sistema.nota.clone());
    }
    let mut datos: Vec<String> = Vec::new();
    if f.linux && !f.instalado_linux {
        datos.push(if f.flathub {
            trf(2177, "Origin: Flathub, in the Linux box (Flatpak). Available: {}.", &[&f.version_linux])
        } else {
            trf(2178, "Origin: Arch, in the Linux box (pacman). Available: {}.", &[&f.version_linux])
        });
        datos.push(String::from(tr(2102, "Installed: no.")));
        datos.push(String::from(tr(2179, "Linux programs are installed for everyone in the Linux box: it asks for an administrator password.")));
        let corto = if f.corto_linux.is_empty() { String::from(tr(2095, "A package of the Linux box.")) } else { f.corto_linux.clone() };
        return (titulo(f), sin_titulo(f, corto), datos.join("\n"));
    }
    if f.linux && f.flathub {
        datos.push(trf(2165, "Origin: Flathub, in the Linux box (Flatpak). Installed: {}.", &[&f.version_linux]));
        let corto = if f.corto_linux.is_empty() { String::from(tr(2166, "A Flathub program of the Linux box.")) } else { f.corto_linux.clone() };
        return (titulo(f), sin_titulo(f, corto), datos.join("\n"));
    }
    if f.linux {
        datos.push(trf(2094, "Origin: Arch, in the Linux box (pacman). Installed: {}.", &[&f.version_linux]));
        let corto = if f.corto_linux.is_empty() { String::from(tr(2095, "A package of the Linux box.")) } else { f.corto_linux.clone() };
        return (f.nombre.clone(), corto, datos.join("\n"));
    }
    match &f.disponible {
        Some(x) => {
            let autor = if x.autor.is_empty() { String::new() } else { format!(" · {}", x.autor) };
            if x.amiga {
                datos.push(trf(2173, "Origin: Amiga, repository {}{}. It opens in the Amiga box.", &[&x.repo, &autor]));
                datos.push(String::from(tr(2176, "Amiga programs go into the common AmigaOS, for everyone: installing one asks for an administrator password.")));
            } else {
                datos.push(trf(2096, "Origin: DashOS, repository {}{}.", &[&x.repo, &autor]));
            }
            let ocupa = if x.ocupa > 0 { trf(2097, ", {} installed", &[&tamano(x.ocupa)]) } else { String::new() };
            let seguridad = if x.seguridad { format!(" · {}", tr(2098, "security update")) } else { String::new() };
            datos.push(trf(2099, "Available: {} ({} to download{}){}.", &[&x.version, &tamano(x.bajada), &ocupa, &seguridad]));
        }
        None => datos.push(String::from(tr(2100, "Not in the repositories now."))),
    }
    let mut en = Vec::new();
    for (p, nueva, donde) in [(&f.para_todos, &f.nueva_todos, tr(87, "for everyone")), (&f.para_ti, &f.nueva_ti, tr(88, "for you"))] {
        if let Some(p) = p {
            let n = nueva.as_ref().map(|n| trf(2101, ", {} available", &[n])).unwrap_or_default();
            en.push(format!("{} {} ({}){}", p.version, donde, tamano(p.bytes), n));
        }
    }
    if en.is_empty() {
        datos.push(String::from(tr(2102, "Installed: no.")));
    } else {
        datos.push(trf(2103, "Installed: {}.", &[&en.join(tr(134, " and "))]));
    }
    let permisos = f.para_todos.as_ref().or(f.para_ti.as_ref()).map(|p| p.permisos.clone()).or_else(|| f.disponible.as_ref().map(|x| x.permisos.clone())).unwrap_or_default();
    datos.push(trf(140, "Permissions it asks for: {}", &[&if permisos.is_empty() { tr(141, "none").to_string() } else { permisos.join(", ") }]));
    (f.nombre.clone(), f.corto(), datos.join("\n"))
}

/// Qué botones valen para la fila `f` (instalar, quitar, actualizar) con el nivel elegido (`home`).
fn botones(f: Option<&Fila>, home: bool) -> (bool, bool, bool) {
    let Some(f) = f else { return (false, false, false) };
    if f.sistema {
        return (false, false, false);
    }
    if f.linux {
        return (!f.instalado_linux, f.instalado_linux, false);
    }
    let instalada = if home { f.para_ti.is_some() } else { f.para_todos.is_some() };
    let nueva = f.nueva_todos.is_some() || f.nueva_ti.is_some();
    (f.disponible.is_some() && !instalada, f.para_todos.is_some() || f.para_ti.is_some(), nueva)
}

// --- La ventana -------------------------------------------------------------------------------------------------------

struct Objetos {
    vistas: Obj,
    busca: Obj,
    leer: Obj,
    lista: Obj,
    nombre: Obj,
    corto: Obj,
    datos: Obj,
    donde: Obj,
    instalar: Obj,
    quitar: Obj,
    actualizar: Obj,
    todo: Obj,
    estado: Obj,
    registro: Obj,
    orden: Obj,
}

fn interfaz() -> (Interfaz, Objetos) {
    let mut a = Arbol::new();
    let titulo = a.crear(Texto, &[(atr::TEXTO, Valor::Texto(TITULO.into())), (atr::ESTILO, Valor::Int(1))]);
    let vistas = a.crear(Segmentado, &[(atr::OPCIONES, Valor::Texto(format!("{}|{}|{}", tr(2104, "Search"), tr(2105, "Installed"), tr(2106, "Updates")))), (atr::VALOR, Valor::Int(0))]);
    let busca = a.crear(Campo, &[(atr::TEXTO, Valor::Texto(String::new())), (atr::ETIQUETA, Valor::Texto(tr(2107, "Search packages").into()))]);
    let orden = a.crear(Texto, &[(atr::TEXTO, Valor::Texto(String::new()))]);
    let boton = |a: &mut Arbol, t: &str, estilo: i64, que: &str| {
        let b = a.crear(Boton, &[(atr::TEXTO, Valor::Texto(t.into())), (atr::ESTILO, Valor::Int(estilo))]);
        a.notificar(b, atr::CLIC, Cuando::Igual(Valor::Bool(true)), orden, atr::TEXTO, Que::Fijo(Valor::Texto(que.into())));
        b
    };
    let leer = boton(&mut a, tr(2108, "Refresh"), 2, "leer");
    let lista = a.crear(Lista, &[
        (atr::OPCIONES, Valor::Texto(String::new())),
        (atr::FILAS, Valor::Int(FILAS)),
        (atr::VALOR, Valor::Int(-1)),
        (atr::CRECE, Valor::Bool(true)),
        (atr::ELASTICO, Valor::Bool(true)),
        (atr::VACIA, Valor::Texto(tr(2109, "Reading the repositories…").into())),
    ]);
    let nombre = a.crear(Texto, &[(atr::TEXTO, Valor::Texto(String::new())), (atr::ESTILO, Valor::Int(1)), (atr::PARTIR, Valor::Bool(true))]);
    let corto = a.crear(Texto, &[(atr::TEXTO, Valor::Texto(String::new())), (atr::PARTIR, Valor::Bool(true))]);
    let datos = a.crear(Texto, &[(atr::TEXTO, Valor::Texto(String::new())), (atr::ESTILO, Valor::Int(2)), (atr::PARTIR, Valor::Bool(true))]);
    let donde = a.crear(Ciclo, &[
        (atr::OPCIONES, Valor::Texto(format!("{}|{}", tr(2110, "For everyone (asks for an administrator password)"), tr(2111, "Just for me (Home:Packages)")))),
        // Decisión del usuario (2026-12-11): de serie, solo para quien está delante (sin contraseña).
        (atr::VALOR, Valor::Int(1)),
        (atr::ETIQUETA, Valor::Texto(tr(2112, "Where").into())),
    ]);
    let instalar = boton(&mut a, tr(109, "Install"), 0, "instalar");
    let quitar = boton(&mut a, tr(110, "Remove"), 2, "quitar");
    let actualizar = boton(&mut a, tr(2113, "Upgrade"), 2, "actualizar");
    let todo = boton(&mut a, tr(2114, "Upgrade everything"), 0, "todo");
    let estado = a.crear(Texto, &[(atr::TEXTO, Valor::Texto(String::new())), (atr::PARTIR, Valor::Bool(true))]);
    let registro = a.crear(Texto, &[(atr::TEXTO, Valor::Texto(String::new())), (atr::ESTILO, Valor::Int(2)), (atr::PARTIR, Valor::Bool(true))]);
    let raiz = Hijo::Columna(alloc::vec![
        Hijo::Fila(alloc::vec![Hijo::Obj(titulo), Hijo::Obj(vistas)]),
        Hijo::Fila(alloc::vec![Hijo::Obj(busca), Hijo::Obj(leer)]),
        Hijo::Fila(alloc::vec![
            Hijo::Obj(lista),
            Hijo::Espacio(8),
            // La ficha, al menos tan ancha como su desplegable "Where" (que se oculta en lo de Linux y Amiga): la lista
            // no cambia de ancho al elegir otra cosa.
            Hijo::Minimo(donde, alloc::boxed::Box::new(Hijo::Columna(alloc::vec![
                Hijo::Obj(nombre),
                Hijo::Obj(corto),
                Hijo::Obj(datos),
                Hijo::Espacio(8),
                Hijo::Obj(donde),
                Hijo::Fila(alloc::vec![Hijo::Obj(instalar), Hijo::Obj(quitar), Hijo::Obj(actualizar)]),
                Hijo::Obj(todo),
            ]))),
        ]),
        Hijo::Obj(estado),
        Hijo::Obj(registro),
    ]);
    let mut i = Interfaz::new(a, raiz, Tema::CLARO);
    i.margen = 24;
    i.esquinas = kit::tema::RADIO_VENTANA;
    i.foco = Some(busca);
    (i, Objetos { vistas, busca, leer, lista, nombre, corto, datos, donde, instalar, quitar, actualizar, todo, estado, registro, orden })
}

/// Lo que se está haciendo: qué se dijo al empezar y desde cuándo.
struct EnMarcha {
    que: String,
    desde: u64,
}

struct Hangar {
    i: Interfaz,
    o: Objetos,
    datos: Datos,
    leido: bool,
    vista: Vista,
    busca: String,
    filas: Vec<Fila>,
    /// El nombre de la fila elegida (para no perderla al volver a leer).
    elegida: Option<(String, bool)>,
    /// La de Linux que estaba elegida mientras se vuelve a buscar en la caja (tras instalar o quitar, la lista se queda
    /// sin lo de Linux un momento): se vuelve a elegir cuando llega (pruebas de uso, vuelta 14: tras instalar
    /// libreoffice-fresh se elegía la primera fila, otro paquete sin instalar).
    recuperar: Option<(String, bool)>,
    en_marcha: Option<EnMarcha>,
    lineas: Vec<(String, bool)>,
    resultado: String,
    medida: (i32, i32),
    home_antes: bool,
    /// Lo último que se dijo de los sitios (para no repetirlo).
    sitios_dichos: String,
    /// La búsqueda en la caja Linux: su número, si aún se espera, lo hallado y si no contestó.
    linux_n: u32,
    linux_buscando: bool,
    hallados: Vec<Hallado>,
    linux_fallo: Option<String>,
}

impl Hangar {
    fn home(&self) -> bool {
        self.i.arbol.leer(self.o.donde, atr::VALOR).map_or(0, Valor::int) == 1
    }

    fn fila(&self) -> Option<&Fila> {
        let k = self.i.arbol.leer(self.o.lista, atr::VALOR).map_or(-1, Valor::int);
        usize::try_from(k).ok().and_then(|k| self.filas.get(k))
    }

    /// Rehace la lista (con lo leído, la vista y lo buscado), conservando la elegida si sigue.
    fn rehacer_lista(&mut self) {
        self.filas = filas(&self.datos, self.vista, &self.busca, if self.linux_buscando { &[] } else { &self.hallados });
        let opciones: Vec<String> = self.filas.iter().map(|f| texto_fila(f, &self.datos, self.vista)).collect();
        if self.linux_buscando && self.recuperar.is_none() && self.elegida.as_ref().is_some_and(|e| e.1) {
            self.recuperar = self.elegida.clone();
        }
        let sitio = |e: &Option<(String, bool)>| e.as_ref().and_then(|(n, l)| self.filas.iter().position(|f| &f.nombre == n && f.linux == *l));
        let k = sitio(&self.recuperar).or_else(|| sitio(&self.elegida)).map_or(if self.filas.is_empty() { -1 } else { 0 }, |k| k as i64);
        if !self.linux_buscando {
            self.recuperar = None;
        }
        let vacia = if !self.leido {
            tr(2109, "Reading the repositories…").to_string()
        } else if self.vista == Vista::Buscar && self.linux_buscando {
            tr(2162, "Searching in the Linux box (Arch and Flathub)...").to_string()
        } else if !self.busca.is_empty() {
            trf(135, "Nothing matches \"{}\".", &[&self.busca])
        } else {
            match self.vista {
                Vista::Buscar => tr(2115, "The repositories have no packages.").to_string(),
                Vista::Instalado => tr(2116, "Nothing installed with Paq.").to_string(),
                Vista::Actualizaciones => tr(2117, "Everything is up to date.").to_string(),
            }
        };
        let filas = self.filas_a_la_vista();
        let a = &mut self.i.arbol;
        a.poner(self.o.lista, atr::OPCIONES, Valor::Texto(opciones.join("|")));
        a.poner(self.o.lista, atr::VACIA, Valor::Texto(vacia));
        a.poner(self.o.lista, atr::PRIMERA, Valor::Int(0));
        a.poner(self.o.lista, atr::VALOR, Valor::Int(k));
        if k >= 0 {
            // Que se vea la elegida.
            a.poner(self.o.lista, atr::PRIMERA, Valor::Int((k - filas + 1).max(0)));
        }
        let nombres: Vec<&str> = self.filas.iter().map(|f| f.nombre.as_str()).collect();
        let vista = match self.vista {
            Vista::Buscar => "buscar",
            Vista::Instalado => "instalado",
            Vista::Actualizaciones => "actualizaciones",
        };
        println!("  [hangar] {} \"{}\": {} filas: {}", vista, self.busca, self.filas.len(), nombres.join(", "));
        self.rehacer_ficha();
    }

    /// La ficha, los botones y lo de abajo, para la fila elegida.
    fn rehacer_ficha(&mut self) {
        let f = self.fila().cloned();
        self.elegida = f.as_ref().map(|f| (f.nombre.clone(), f.linux));
        let (nombre, corto, datos) = ficha(f.as_ref(), &self.datos);
        let libre = self.en_marcha.is_none() && self.leido;
        let (ins, qui, act) = botones(f.as_ref(), self.home());
        let actualizables = self.datos.sistema.nueva || !self.datos.nuevas.is_empty();
        let mut estado = match &self.en_marcha {
            Some(m) => format!("{} ({} s)", m.que, (dashos::ahora_us() - m.desde) / 1_000_000),
            None if !self.resultado.is_empty() => self.resultado.clone(),
            None if !self.leido => tr(2109, "Reading the repositories…").to_string(),
            None => {
                let (repos, puestos, nuevas) = (
                    self.datos.disponibles.iter().map(|d| &d.nombre).collect::<alloc::collections::BTreeSet<_>>().len(),
                    self.datos.puestos.iter().filter(|p| p.pedido).count(),
                    self.datos.nuevas.len() + self.datos.sistema.nueva as usize,
                );
                // Pruebas de uso (2026-12-12): también lo de la caja Linux; contaba solo lo de DashOS ("Installed: 0"
                // con Inkscape y GIMP puestos).
                match self.datos.linux.as_ref().map_or(0, Vec::len) {
                    0 => trf(2126, "In the repositories: {}. Installed: {}. Upgrades: {}.", &[&repos, &puestos, &nuevas]),
                    n => trf(2180, "In the repositories: {}. Installed: {}, and {} in the Linux box. Upgrades: {}.", &[&repos, &puestos, &n, &nuevas]),
                }
            }
        };
        if self.en_marcha.is_none() && self.vista == Vista::Buscar {
            if self.linux_buscando && !self.filas.is_empty() {
                estado = format!("{}\n{}", estado, tr(2162, "Searching in the Linux box (Arch and Flathub)..."));
            } else if let Some(e) = &self.linux_fallo {
                estado = format!("{}\n{}", estado, trf(2164, "Warning: the Linux box did not answer ({}).", &[e]));
            }
        }
        if self.en_marcha.is_none() && self.vista == Vista::Actualizaciones && !self.datos.sistema.nota.is_empty() {
            estado = format!("{}\n{}", estado, self.datos.sistema.nota);
        }
        let registro = if self.lineas.is_empty() {
            let mut v: Vec<String> = self.datos.avisos.clone();
            if let Some(fallo) = &self.datos.fallo {
                v.insert(0, trf(2119, "The repositories could not be read: {}", &[fallo]));
            }
            v.join("\n")
        } else {
            let desde = self.lineas.len().saturating_sub(LINEAS_A_LA_VISTA);
            self.lineas[desde..].iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>().join("\n")
        };
        let a = &mut self.i.arbol;
        a.poner(self.o.nombre, atr::TEXTO, Valor::Texto(nombre));
        a.poner(self.o.corto, atr::TEXTO, Valor::Texto(corto));
        a.poner(self.o.datos, atr::TEXTO, Valor::Texto(datos));
        a.poner(self.o.instalar, atr::DESACTIVADO, Valor::Bool(!(libre && ins)));
        a.poner(self.o.quitar, atr::DESACTIVADO, Valor::Bool(!(libre && qui)));
        a.poner(self.o.actualizar, atr::DESACTIVADO, Valor::Bool(!(libre && act)));
        a.poner(self.o.todo, atr::DESACTIVADO, Valor::Bool(!(libre && actualizables)));
        a.poner(self.o.todo, atr::OCULTO, Valor::Bool(self.vista != Vista::Actualizaciones));
        // Los Amiga, siempre para todos (en el AmigaOS común, S47): Paq aún no los instala solo para una persona.
        a.poner(self.o.donde, atr::OCULTO, Valor::Bool(f.as_ref().is_some_and(|f| f.linux || f.sistema || f.amiga())));
        a.poner(self.o.leer, atr::DESACTIVADO, Valor::Bool(!libre));
        a.poner(self.o.estado, atr::TEXTO, Valor::Texto(estado));
        a.poner(self.o.registro, atr::TEXTO, Valor::Texto(registro));
        self.colocar();
    }

    /// Las filas de la lista que caben con la ventana de ahora.
    fn filas_a_la_vista(&self) -> i64 {
        (((self.medida.1 - ALTO_SIN_LISTA) / kit::tema::medidas().fila.max(1)) as i64).max(FILAS)
    }

    fn colocar(&mut self) {
        let filas = self.filas_a_la_vista();
        if self.i.arbol.leer(self.o.lista, atr::FILAS).map_or(0, Valor::int) != filas {
            self.i.arbol.poner(self.o.lista, atr::FILAS, Valor::Int(filas));
        }
        self.i.colocar(Rect::new(0, 0, self.medida.0, self.medida.1));
        let s = &self.i.sitios;
        let centro = |o: &Obj| s.get(o).map_or((0, 0), |r| (r.x + r.w / 2, r.y + r.h / 2));
        let (b, i, q, a, t, c) = (centro(&self.o.busca), centro(&self.o.instalar), centro(&self.o.quitar), centro(&self.o.actualizar), centro(&self.o.todo), centro(&self.o.donde));
        let lista = s.get(&self.o.lista).map_or((0, 0), |r| (r.x + 40, r.y + kit::tema::medidas().fila / 2));
        let v = s.get(&self.o.vistas).map_or((0, 0, 0), |r| (r.x, r.y + r.h / 2, r.w));
        // Para las pruebas: dónde está cada cosa en la ventana (cuando cambia).
        let t = format!(
            "buscar en ({}, {}); lista en ({}, {}); instalar en ({}, {}); quitar en ({}, {}); actualizar en ({}, {}); todo en ({}, {}); donde en ({}, {}); buscar-vista en ({}, {}); instalado-vista en ({}, {}); actualizaciones-vista en ({}, {})",
            b.0, b.1, lista.0, lista.1, i.0, i.1, q.0, q.1, a.0, a.1, t.0, t.1, c.0, c.1,
            v.0 + v.2 / 6, v.1, v.0 + v.2 / 2, v.1, v.0 + v.2 * 5 / 6, v.1
        );
        if t != self.sitios_dichos {
            println!("  [hangar] sitios: {}", t);
            self.sitios_dichos = t;
        }
    }

    /// Empieza `paq <args>`, diciendo `que`.
    fn hacer(&mut self, args: String, que: String) {
        println!("  [hangar] pide: paq {}", args);
        self.lineas.clear();
        self.resultado.clear();
        self.en_marcha = Some(EnMarcha { que, desde: dashos::ahora_us() });
        pedir(Trabajo::Orden(args));
        self.rehacer_ficha();
    }

    /// Lo que pidió un botón.
    fn boton(&mut self, que: &str) {
        if self.en_marcha.is_some() {
            return;
        }
        if que == "leer" {
            self.leido = false;
            self.resultado.clear();
            self.lineas.clear();
            pedir(Trabajo::Leer);
            self.rehacer_ficha();
            return;
        }
        if que == "todo" {
            self.hacer(String::from("upgrade"), tr(2120, "Upgrading everything…").into());
            return;
        }
        let Some(f) = self.fila().cloned() else { return };
        let home = self.home();
        let n = f.nombre.clone();
        match que {
            "instalar" if !f.linux && !f.sistema => {
                // Un Amiga, para todos aunque se eligiera "solo para mí" (de serie): antes Paq decía que no y no se
                // podía instalar nada de lo que enseña Hangar (pruebas de uso, 2026-12-11).
                let opcion = if home && !f.amiga() { "--home " } else { "" };
                self.hacer(format!("install {}{}", opcion, n), trf(2121, "Installing {}…", &[&n]));
            }
            "instalar" if f.linux && !f.instalado_linux => {
                let opcion = if f.flathub { "--flathub" } else { "--linux" };
                self.hacer(format!("install {} {}", opcion, n), trf(2121, "Installing {}…", &[&n]));
            }
            "quitar" if f.linux => {
                let opcion = if f.flathub { "--flathub" } else { "--linux" };
                self.hacer(format!("remove {} {}", opcion, n), trf(2122, "Removing {}…", &[&n]))
            }
            "quitar" if !f.sistema => {
                // Donde esté; si está en los dos sitios, en el elegido.
                let home = match (f.para_todos.is_some(), f.para_ti.is_some()) {
                    (true, true) => home,
                    (_, ti) => ti,
                };
                let opcion = if home { "--home " } else { "" };
                self.hacer(format!("remove {}{}", opcion, n), trf(2122, "Removing {}…", &[&n]));
            }
            "actualizar" if !f.linux && !f.sistema => {
                let home = match (f.nueva_todos.is_some(), f.nueva_ti.is_some()) {
                    (true, true) => home,
                    (_, ti) => ti,
                };
                let opcion = if home { "--home " } else { "" };
                self.hacer(format!("upgrade {}{}", opcion, n), trf(2123, "Upgrading {}…", &[&n]));
            }
            _ => {}
        }
    }

    /// Pide al hilo de Paq buscar `busca` en la caja Linux (lo último tecleado), o deja lo hallado si no vale.
    fn buscar_en_linux(&mut self, busca: &str) {
        self.linux_n = BUSCA_LINUX.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        self.hallados.clear();
        self.linux_fallo = None;
        self.linux_buscando = dashos::tanda::texto_de_busqueda_linux(busca) && busca.len() >= 2;
        if self.linux_buscando {
            let pedida = (self.linux_n, String::from(busca));
            PEDIDA_LINUX.con(|c| {
                while c.sacar().is_some() {}
                let _ = c.meter(pedida);
            });
            pedir(Trabajo::BuscarLinux);
        }
    }

    /// Lo que llega del hilo de Paq. Si cambió algo que se ve.
    fn hecho(&mut self, h: Hecho) -> bool {
        match h {
            Hecho::Datos(d) => {
                self.datos = *d;
                self.leido = true;
                self.rehacer_lista();
            }
            Hecho::Linea(l, error) => {
                self.lineas.push((l, error));
                if self.lineas.len() > 64 {
                    self.lineas.remove(0);
                }
                self.rehacer_ficha();
            }
            Hecho::Linux(n, r) => {
                if n != self.linux_n {
                    return false;
                }
                self.linux_buscando = false;
                (self.hallados, self.linux_fallo) = match r {
                    None => (Vec::new(), None),
                    Some(Ok(v)) => (v, None),
                    Some(Err(e)) => (Vec::new(), Some(e)),
                };
                self.rehacer_lista();
            }
            Hecho::Fin(rc) => {
                let que = self.en_marcha.take().map(|m| m.que).unwrap_or_default();
                self.resultado = if rc == shell::RC_BIEN as u64 {
                    format!("{} {}", que.trim_end_matches('…'), tr(2124, "— done."))
                } else {
                    format!("{} {}", que.trim_end_matches('…'), tr(2125, "— it could not be done (what Paq said is below)."))
                };
                println!("  [hangar] hecho: {} (código {})", self.resultado, rc);
                // Lo hallado en la caja dice si está instalado: se busca otra vez.
                if !self.hallados.is_empty() {
                    let busca = self.busca.clone();
                    self.buscar_en_linux(&busca);
                }
                self.rehacer_ficha();
            }
        }
        true
    }

    /// Mira lo que cambió en la interfaz (la vista, lo buscado, la elegida, un botón). Si hay que pintar.
    fn mirar(&mut self) -> bool {
        let mut cambio = false;
        let que = self.i.arbol.leer(self.o.orden, atr::TEXTO).map(Valor::texto).unwrap_or_default();
        if !que.is_empty() {
            self.i.arbol.poner(self.o.orden, atr::TEXTO, Valor::Texto(String::new()));
            self.boton(&que);
            cambio = true;
        }
        let vista = match self.i.arbol.leer(self.o.vistas, atr::VALOR).map_or(0, Valor::int) {
            1 => Vista::Instalado,
            2 => Vista::Actualizaciones,
            _ => Vista::Buscar,
        };
        let busca = self.i.arbol.leer(self.o.busca, atr::TEXTO).map(Valor::texto).unwrap_or_default().trim().to_lowercase();
        if vista != self.vista || busca != self.busca {
            if busca != self.busca {
                self.recuperar = None;
                self.buscar_en_linux(&busca);
            }
            self.vista = vista;
            self.busca = busca;
            self.rehacer_lista();
            cambio = true;
        }
        let ahora = self.fila().map(|f| (f.nombre.clone(), f.linux));
        if ahora != self.elegida {
            // Elegida a mano: lo que se iba a recuperar ya no vale.
            self.recuperar = None;
            if let Some((n, _)) = &ahora {
                println!("  [hangar] elegido {}", n);
            }
            self.rehacer_ficha();
            cambio = true;
        }
        let home = self.home();
        if home != self.home_antes {
            self.home_antes = home;
            self.rehacer_ficha();
            cambio = true;
        }
        cambio
    }
}

/// Un búfer de la ventana: su memoria, su número y su tamaño.
struct Bufer {
    lamina: Lamina,
    id: u32,
    medida: (i32, i32),
}

fn bufer(c: &mut Cliente, (w, h): (i32, i32), segundo: bool) -> Option<Bufer> {
    let (pool, id, va) = if segundo { (POOL_2, BUFER_2, VA_2) } else { (vc::POOL, vc::BUFER, VA_1) };
    let mut e = Escritor::new();
    let lamina = Lamina::nueva(&mut e, (w * h * 4) as usize, va, pool)?;
    e.empezar(pool, wayland::tablas::wl_shm_pool::req::CREATE_BUFFER).uint(id).int(0).int(w).int(h).int(w * 4).uint(wayland::shm::ARGB8888).fin();
    c.mandar(&e);
    Some(Bufer { lamina, id, medida: (w, h) })
}

fn principal() -> u64 {
    dashos::monton::con_nombre(&"hangar");
    let mut o = Orden::arrancar("Hangar");
    // Los textos del kit, en el idioma de la persona (los de Hangar son los del Shell, que ya puso `arrancar`).
    static KIT: idiomas::Puesto = idiomas::Puesto::nuevo();
    let _ = idiomas::arrancar(&mut o.s.fs, &o.s.tabla, &KIT, ("hangar", 1));
    vc::usar_llave(COMPOSITOR);
    let Some((mut c, puerta)) = Cliente::conectar_con_puerta(MARCA_PUERTA) else {
        println!("  [hangar] sin compositor");
        return 20;
    };
    PUERTA.store(puerta, Ordering::Release);
    let Some(globales) = c.globales() else { return 20 };
    let global = |n: &str| globales.iter().find(|g| g.1 == n).map(|g| (g.0, g.2));
    let (Some(gc), Some(gs), Some(gx), Some(ga)) = (global("wl_compositor"), global("wl_shm"), global("xdg_wm_base"), global("wl_seat")) else {
        return 20;
    };
    // El hilo de Paq, con la orden (el servicio de archivos, la red y la tanda son suyos desde aquí).
    let pila: &'static mut [u8] = alloc::vec![0u8; 512 << 10].leak();
    let orden = Box::into_raw(Box::new(o)) as u64;
    if dashos::hilos::crear(hilo_paq, orden, pila, 0) < 0 {
        println!("  [hangar] el hilo de Paq no arranca");
        return 20;
    }
    pedir(Trabajo::Leer);

    let (i, objetos) = interfaz();
    let mut h = Hangar {
        i,
        o: objetos,
        datos: Datos::default(),
        leido: false,
        vista: Vista::Buscar,
        busca: String::new(),
        filas: Vec::new(),
        elegida: None,
        recuperar: None,
        en_marcha: None,
        lineas: Vec::new(),
        resultado: String::new(),
        medida: (ANCHO, ALTO),
        home_antes: false,
        sitios_dichos: String::new(),
        linux_n: 0,
        linux_buscando: false,
        hallados: Vec::new(),
        linux_fallo: None,
    };
    h.rehacer_lista();

    let mut e = Escritor::new();
    for (g, n, v, id) in [(gc, "wl_compositor", 6, vc::COMPOSITOR), (gs, "wl_shm", 1, vc::SHM), (gx, "xdg_wm_base", 6, vc::XDG), (ga, "wl_seat", 7, vc::ASIENTO)] {
        e.empezar(vc::REGISTRO, wl_registry::req::BIND).uint(g.0).texto(Some(n)).uint(v).uint(id).fin();
    }
    e.empezar(vc::ASIENTO, wl_seat::req::GET_POINTER).uint(vc::PUNTERO).fin();
    e.empezar(vc::ASIENTO, wl_seat::req::GET_KEYBOARD).uint(vc::TECLADO).fin();
    let mut pp = portapapeles_cliente::Portapapeles::default();
    pp.enlazar(&mut e, &globales, vc::REGISTRO, vc::ASIENTO);
    // S10c: el tema del sistema (claro u oscuro y el acento); con la versión 2, los esquemas hechos por el centro.
    if let Some(gt) = global("dashos_tema_v1") {
        e.empezar(vc::REGISTRO, wl_registry::req::BIND).uint(gt.0).texto(Some("dashos_tema_v1")).uint(gt.1.min(2)).uint(TEMA).fin();
    }
    e.empezar(vc::COMPOSITOR, wl_compositor::req::CREATE_SURFACE).uint(vc::SUPERFICIE).fin();
    e.empezar(vc::XDG, xdg_wm_base::req::GET_XDG_SURFACE).uint(vc::XDG_SUPERFICIE).uint(vc::SUPERFICIE).fin();
    e.empezar(vc::XDG_SUPERFICIE, xdg_surface::req::GET_TOPLEVEL).uint(vc::VENTANA).fin();
    e.empezar(vc::VENTANA, xdg_toplevel::req::SET_TITLE).texto(Some(TITULO)).fin();
    // Se pide antes del primer búfer, como manda el protocolo.
    if let Some(gd) = global("zxdg_decoration_manager_v1") {
        e.empezar(vc::REGISTRO, wl_registry::req::BIND).uint(gd.0).texto(Some("zxdg_decoration_manager_v1")).uint(1).uint(DECORACIONES).fin();
        e.empezar(DECORACIONES, zxdg_decoration_manager_v1::req::GET_TOPLEVEL_DECORATION).uint(DECORACION).uint(vc::VENTANA).fin();
        e.empezar(DECORACION, zxdg_toplevel_decoration_v1::req::SET_MODE).uint(2).fin();
    }
    e.empezar(vc::VENTANA, xdg_toplevel::req::SET_APP_ID).texto(Some("hangar")).fin();
    e.empezar(vc::SUPERFICIE, wayland::tablas::wl_surface::req::COMMIT).fin();
    c.mandar(&e);
    let Some(mut b) = bufer(&mut c, (ANCHO, ALTO), false) else { return 20 };

    let presentar = |c: &mut Cliente, h: &mut Hangar, b: &mut Bufer, con_bufer: bool| {
        let (w, hh) = b.medida;
        let px = b.lamina.px((w * hh) as usize);
        let mut l = Lienzo::new(px, w, hh, w as usize);
        h.i.dibujar(&mut l);
        let mut e = Escritor::new();
        if con_bufer {
            e.empezar(vc::SUPERFICIE, wayland::tablas::wl_surface::req::ATTACH).uint(b.id).int(0).int(0).fin();
        }
        e.empezar(vc::SUPERFICIE, wayland::tablas::wl_surface::req::DAMAGE).int(0).int(0).int(w).int(hh).fin();
        e.empezar(vc::SUPERFICIE, wayland::tablas::wl_surface::req::COMMIT).fin();
        c.mandar(&e);
    };
    let (mut x, mut y, mut pulsado, mut configurada) = (0i32, 0i32, false, false);
    let mut pedida = (0i32, 0i32);
    let mut tema_actual = (0xff67_50a4u32, false);
    let mut segundo = dashos::ahora_us();
    loop {
        // Mientras llega lo pegado, se mira a menudo.
        let ev = match c.evento_plazo(if pp.ocupado() { 20_000 } else { 250_000 }) {
            Ok(x) => x,
            Err(()) => {
                println!("  [hangar] el compositor cortó");
                dashos::hilos::proceso_salir(20);
            }
        };
        let mut cambio = false;
        while let Some(x) = HECHOS.con(|c| c.sacar()) {
            cambio |= h.hecho(x);
        }
        c.timbres = 0;
        if h.en_marcha.is_some() && dashos::ahora_us() - segundo >= 1_000_000 {
            segundo = dashos::ahora_us();
            h.rehacer_ficha();
            cambio = true;
        }
        if let Some((ob, ord, cuerpo)) = ev {
            let palabra = |k: usize| cuerpo.get(4 * k..4 * k + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
            match (ob, ord) {
                (vc::XDG, xdg_wm_base::ev::PING) => {
                    let mut e = Escritor::new();
                    e.empezar(vc::XDG, xdg_wm_base::req::PONG).uint(palabra(0)).fin();
                    c.mandar(&e);
                }
                (vc::VENTANA, xdg_toplevel::ev::CONFIGURE) => pedida = (palabra(0) as i32, palabra(1) as i32),
                (vc::VENTANA, xdg_toplevel::ev::CLOSE) => {
                    println!("  [hangar] se cierra");
                    dashos::hilos::proceso_salir(0);
                }
                (TEMA, dashos_tema_v1::ev::ESQUEMA) => {
                    kit::tema::recordar_evento_esquema(&cuerpo);
                }
                (TEMA, dashos_tema_v1::ev::TEMA) => {
                    let t = (palabra(0) | 0xff00_0000, palabra(1) != 0);
                    if t != tema_actual {
                        tema_actual = t;
                        h.i.ctx.tema = Tema::del_sistema(t.0, t.1);
                        println!("  [hangar] tema del sistema: {}, color {:06x}", if t.1 { "oscuro" } else { "claro" }, t.0 & 0xff_ffff);
                        cambio = true;
                    }
                }
                (vc::XDG_SUPERFICIE, xdg_surface::ev::CONFIGURE) => {
                    let mut e = Escritor::new();
                    e.empezar(vc::XDG_SUPERFICIE, xdg_surface::req::ACK_CONFIGURE).uint(palabra(0)).fin();
                    c.mandar(&e);
                    let nueva = if pedida.0 > 0 && pedida.1 > 0 { (pedida.0.clamp(480, MAX_ANCHO), pedida.1.clamp(360, MAX_ALTO)) } else { (ANCHO, ALTO) };
                    if nueva != b.medida {
                        let segundo_bufer = b.id == vc::BUFER;
                        if let Some(nb) = bufer(&mut c, nueva, segundo_bufer) {
                            let vieja = core::mem::replace(&mut b, nb);
                            let mut e = Escritor::new();
                            e.empezar(vieja.id, wl_buffer::req::DESTROY).fin();
                            vieja.lamina.soltar(&mut e);
                            c.mandar(&e);
                            h.medida = nueva;
                            h.i.esquinas = if pedida.0 > 0 { 0 } else { kit::tema::RADIO_VENTANA };
                            h.colocar();
                            presentar(&mut c, &mut h, &mut b, true);
                            println!("  [hangar] ventana de {}x{}", nueva.0, nueva.1);
                        }
                    } else if !configurada {
                        h.colocar();
                        presentar(&mut c, &mut h, &mut b, true);
                        println!("  [hangar] ventana en pantalla ({}x{})", ANCHO, ALTO);
                    }
                    configurada = true;
                }
                (vc::PUNTERO, wl_pointer::ev::ENTER) => {
                    (x, y) = ((palabra(2) as i32) >> 8, (palabra(3) as i32) >> 8);
                    cambio |= h.i.raton(x, y, pulsado);
                }
                (vc::PUNTERO, wl_pointer::ev::MOTION) => {
                    (x, y) = ((palabra(1) as i32) >> 8, (palabra(2) as i32) >> 8);
                    cambio |= h.i.raton(x, y, pulsado);
                }
                (vc::PUNTERO, wl_pointer::ev::BUTTON) if palabra(2) == 0x110 => {
                    pulsado = palabra(3) == 1;
                    cambio |= h.i.raton(x, y, pulsado);
                }
                (vc::PUNTERO, wl_pointer::ev::AXIS) if palabra(1) == 0 => cambio |= h.i.rueda(x, y, kit::controles::pasos_rueda(palabra(2))),
                (vc::PUNTERO, wl_pointer::ev::LEAVE) => {
                    cambio |= h.i.raton(-1, -1, false);
                    pulsado = false;
                }
                (vc::TECLADO, wl_keyboard::ev::KEYMAP) => {
                    if let Some(l) = c.juntador.tomar_llave() {
                        dashos::cerrar(l);
                    }
                }
                (vc::TECLADO, wl_keyboard::ev::KEY) => {
                    // Su serie: la pide el compositor para poner lo copiado en el portapapeles.
                    let serie_tecla = palabra(0);
                    cambio |= h.i.tecla(palabra(2), palabra(3) == 1);
                    let mut e = Escritor::new();
                    if h.i.quiere_pegar() && pp.pegar(&mut e, false) {
                        println!("  [hangar] pide lo del portapapeles");
                    }
                    if let Some(t) = h.i.quiere_copiar() {
                        println!("  [hangar] al portapapeles: {} letras", t.chars().count());
                        pp.copiar(&mut e, false, t, serie_tecla);
                    }
                    if !e.bytes.is_empty() {
                        c.mandar(&e);
                    }
                }
                (1, wl_display::ev::ERROR) => {
                    println!("  [hangar] error de protocolo en el objeto {}", palabra(0));
                    dashos::hilos::proceso_salir(20);
                }
                (o, orden) => {
                    let mut e = Escritor::new();
                    if pp.evento(&mut e, o, orden, &cuerpo, &mut || c.juntador.tomar_llave()) && !e.bytes.is_empty() {
                        c.mandar(&e);
                    }
                }
            }
        }
        // Lo pegado, en el campo con el foco.
        if let Some(datos) = pp.mover() {
            let texto = String::from_utf8_lossy(&datos);
            println!("  [hangar] pegado: {} letras", texto.chars().count());
            cambio |= h.i.pegar(&texto);
        }
        cambio |= h.mirar();
        if cambio && configurada {
            presentar(&mut c, &mut h, &mut b, false);
        }
    }
}
