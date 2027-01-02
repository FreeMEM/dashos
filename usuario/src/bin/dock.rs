//! S27: el dock y los avisos en pantalla (OSD), como los de DankMaterialShell (`docs/diseño/S27-escritorio-dms.md`,
//! `docs/bitacoras/dms-dock.md`). Es un cliente del compositor, como la barra y el panel: si se cae, las ventanas siguen.
//!
//! Portado de DankMaterialShell v2.1.2 (`Modules/Dock/*`, `Modules/OSD/*`, `Widgets/DOSD.qml`), con su lógica en
//! `dock_modelo.rs`, `osd_modelo.rs`, `dock_ajustes.rs` y `muelle.rs`. Copyright (c) 2025 Avenge Media LLC, licencia MIT
//! (`docs/licencias/DankMaterialShell-MIT.txt`). Pasado a Rust y al kit de DashOS; los colores, por papeles del tema.
//!
//! - **El dock**: una capa en el borde que digan los ajustes (de serie, abajo, como en shiva), en cada monitor que toque,
//!   con el lanzador, los programas fijados y las ventanas abiertas (`dashos_dock_v1`, que solo el dock ve), agrupadas o
//!   no. Al arrancar se ve 5 s; luego se esconde solo (autoocultar): una raya de 6 píxeles en el borde lo saca al pasar el ratón, y se va 250 ms después
//!   de salir. Un clic trae la ventana (aunque esté en otro espacio), abre el programa fijado o el lanzador de la barra;
//!   con varias ventanas agrupadas, pasa a la siguiente. El botón del centro cierra la ventana; el derecho abre el menú
//!   (sus ventanas, fijar o quitar, cerrar). La burbuja con el nombre sale a los 250 ms.
//! - **Los OSD**: el volumen (las teclas del volumen, que el compositor da al panel y avisa aquí), Bloq Mayús, el espacio
//!   de trabajo (si se pone en los ajustes; de serie no, como DMS) y el brillo (cuando haya quien lo lleve). Uno a la vez,
//!   donde digan los ajustes (de serie, arriba en el centro, como en shiva), con la entrada de DMS: escala de 0,92 a 1 y
//!   opacidad.
//! - **Los ajustes**: `ENV:Desktop/dock` y `ENV:Desktop/osd` (S36, regla 1: el texto manda), vigilados: un cambio
//!   (de Ajustes > Dock, de la orden `Ajuste`, de un editor) se aplica en marcha. Sin ellos, lo de serie. Fijar y quitar
//!   desde el menú escribe `ENV:Desktop/dock` y lo guarda en `ENVARC:` (por `sesiones`, `GUARDAR_ENV`).
//!
//! Llaves: 1 el canal "ventanas" (con capas y el dock, por su nombre), 2 "sesiones" (lanzar como quien está delante,
//! solo de `Programs/`; la tabla de nombres) y 3 "archivos" (leer y vigilar `ENV:`).

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../sonido_estado.rs"]
#[allow(dead_code)]
mod sonido_estado;
#[path = "../ventana_cliente.rs"]
#[allow(dead_code)]
mod ventana_cliente;
#[path = "../lanzables.rs"]
#[allow(dead_code)]
mod lanzables;
// Las barras (`ENV:Desktop/bar`): lo que apartan en cada borde. El dock va en lo que dejan (como lo coloca el
// compositor), y ahí calcula su esquina.
#[path = "../barra_config.rs"]
#[allow(dead_code)]
mod barra_config;
#[path = "../dock_ajustes.rs"]
#[allow(dead_code)]
mod ajustes;
#[path = "../muelle.rs"]
#[allow(dead_code)]
mod muelle;
#[path = "../dock_modelo.rs"]
#[allow(dead_code)]
mod dock_modelo;
#[path = "../osd_modelo.rs"]
#[allow(dead_code)]
mod osd_modelo;
#[path = "../icono_programa.rs"]
mod icono_programa;
#[path = "../dock_vivo.rs"]
#[allow(dead_code)]
mod dock_vivo;
#[path = "../cpu_propia.rs"]
mod cpu_propia;

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use dashos::println;
use dashos::protocolo::archivos as a;
use dashos::protocolo::sesiones as s;
use dock_modelo::{Caja, Disposicion, Elemento, Opcion, Tipo, Ventana, Vista};
use kit::lienzo::{Color, Lienzo, Rect};
use kit::tema::{con_opacidad, Tema};
use kit::texto::Fuente;
use osd_modelo::{Glifo, Papel, Pieza, Que};
use ventana_cliente::*;
use wayland::tablas::{
    self, dashos_dock_v1, dashos_tema_v1, wl_buffer, wl_compositor, wl_display, wl_keyboard, wl_output, wl_pointer, wl_region, wl_registry, wl_seat, wl_shm_pool, wl_surface,
    zwlr_layer_shell_v1, zwlr_layer_surface_v1,
};
use wayland::{leer_args, Escritor, Valor};

dashos::programa!(principal);

// S53, fase 3: los textos, en inglés y, por catálogo, en el idioma de quien está delante (se lo da `sesiones`).
#[path = "../catalogo_delante.rs"]
#[allow(dead_code)]
mod catalogo_delante;

/// El nombre de su catálogo y su versión (`tools/catalogo.py` lo lee de aquí). Lo comparten `dock_modelo` y `osd_modelo`.
const CATALOGO: (&str, u32) = ("dock", 1);
static TEXTOS: kit::idioma::Puesto = kit::idioma::Puesto::nuevo();
/// Un texto, en el idioma de quien está delante. El número lo pone `tools/catalogo.py numerar` (se escribe 0).
pub fn tr(numero: u32, de_siempre: &'static str) -> &'static str {
    TEXTOS.texto(numero, de_siempre)
}
/// Un texto con huecos (`{}`), en el idioma de quien está delante.
pub fn trf(numero: u32, de_siempre: &'static str, valores: &[&dyn core::fmt::Display]) -> String {
    TEXTOS.con(numero, de_siempre, valores)
}
/// Dónde se proyecta un momento el catálogo que da `sesiones`.
const VA_CATALOGO: usize = VA + (12 << 32);
/// Cada cuánto se mira si cambió el idioma de quien está delante.
const CADA_IDIOMA_US: u64 = 5_000_000;
dashos::monton!();

/// Las llaves de "sesiones" y "archivos", por su nombre en la tabla de llaves (el número depende del orden en que
/// `inicio` hizo los canales). Se ponen al arrancar.
static LLAVE_SESIONES: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(2);
static LLAVE_ARCHIVOS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(3);
#[allow(non_snake_case)]
fn SESIONES() -> u32 {
    LLAVE_SESIONES.load(core::sync::atomic::Ordering::Relaxed)
}
#[allow(non_snake_case)]
fn ARCHIVOS() -> u32 {
    LLAVE_ARCHIVOS.load(core::sync::atomic::Ordering::Relaxed)
}
/// La marca de la puerta: los timbres de la vigilancia de `ENV:` y del temporizador de reintentar.
const MARCA_TIMBRE: u64 = 0x444f_434b_0000_0001;

const CAPAS: u32 = 20;
const TEMA: u32 = 21;
const DOCK: u32 = 22;
/// Los `wl_output`, desde aquí (como mucho `MAX_SALIDAS`).
const SALIDAS: u32 = 30;
const MAX_SALIDAS: usize = 4;
/// Los objetos de cada dock: desde 40, de 10 en 10 (superficie, capa, pool, búfer).
const BASE_DOCK: u32 = 40;
const SUP_OSD: u32 = 90;
const CAPA_OSD: u32 = 91;
const POOL_OSD: u32 = 92;
const BUFER_OSD: u32 = 93;
const SUP_MENU: u32 = 94;
const CAPA_MENU: u32 = 95;
const POOL_MENU: u32 = 96;
const BUFER_MENU: u32 = 97;
const SUP_BURBUJA: u32 = 98;
const CAPA_BURBUJA: u32 = 99;
const POOL_BURBUJA: u32 = 100;
const BUFER_BURBUJA: u32 = 101;
/// Las regiones de entrada: una nueva cada vez, desde aquí.
const PRIMERA_REGION: u32 = 1000;

const VA_ARCHIVOS: usize = 0x50_0000_0000;
const VA_OSD: usize = VA + (5 << 32);
const VA_MENU: usize = VA + (6 << 32);
const VA_BURBUJA: usize = VA + (7 << 32);

const BOTON_IZQUIERDO: u32 = 0x110;
const BOTON_DERECHO: u32 = 0x111;
const BOTON_CENTRAL: u32 = 0x112;
const KEY_ESC: u32 = 1;
/// Un cuadro de animación.
const CUADRO_US: u64 = 16_667;
const CADA_VIGILAR_US: u64 = 2_000_000;
const PLAZO_LANZAR_US: u64 = 5_000_000;

/// Un monitor (`wl_output`): su objeto, su nombre y su tamaño.
#[derive(Clone, Debug, Default)]
struct Salida {
    objeto: u32,
    nombre: String,
    ancho: i32,
    alto: i32,
    lista: bool,
}

/// El dock de un monitor.
struct Muelle {
    salida: usize,
    base: u32,
    va: usize,
    hoja: Option<Lamina>,
    /// El tamaño del búfer que hay (0 sin búfer).
    bufer: (i32, i32),
    configurado: bool,
    items: Vec<Elemento>,
    disp: Disposicion,
    vista: Vista,
    /// Lo que se vio la última vez (para decirlo una vez y cambiar la región de entrada).
    visto: bool,
    /// El elemento bajo el ratón.
    encima: Option<usize>,
    desplegado: bool,
    /// Rama dock-discos: la lupa, los rebotes de lo que se abre, arrastrar un fijado, los indicadores, el largo del cuerpo
    /// (con su muelle) y desde cuándo se ve (la burbuja espera 250 ms solo al aparecer, como DMS).
    lupa: dock_vivo::Lupa,
    rebotes: Vec<dock_vivo::Rebote>,
    /// Lo que se está abriendo con el latido (de serie): su punto late hasta que sale la ventana.
    latidos: Vec<dock_vivo::Latido>,
    arrastre: Option<dock_vivo::Arrastre>,
    indicadores: dock_vivo::Indicadores,
    cuerpo: muelle::Muelle,
    visto_desde: u64,
}

impl Muelle {
    fn sup(&self) -> u32 {
        self.base
    }
    fn capa(&self) -> u32 {
        self.base + 1
    }
    fn pool(&self) -> u32 {
        self.base + 2
    }
    fn bufer_id(&self) -> u32 {
        self.base + 3
    }
}

/// El menú del botón derecho abierto: de qué dock y elemento, sus opciones, sus filas y la que está bajo el ratón.
struct Menu {
    muelle: usize,
    programa: String,
    elemento: Elemento,
    opciones: Vec<Opcion>,
    filas: Vec<Caja>,
    tam: (i32, i32),
    encima: Option<usize>,
    hoja: Option<Lamina>,
    listo: bool,
    /// La entrada: 75 ms con OutQuart, de 0 a 255 de opacidad (`DockContextMenuBase`).
    aparece: muelle::Tramo,
}

/// La burbuja con el nombre.
struct Burbuja {
    texto: String,
    caja: Caja,
    hoja: Option<Lamina>,
    listo: bool,
}

/// Todo lo del programa.
struct Estado {
    tema: Tema,
    aj: ajustes::Dock,
    osd_aj: ajustes::Osd,
    /// Las barras, de `ENV:Desktop/bar` (o las de serie).
    barras: barra_config::Config,
    ventanas: Vec<Ventana>,
    /// Las ventanas tal como van llegando en una tanda, hasta `hecho`.
    tanda: Option<Vec<Ventana>>,
    espacio: u32,
    /// El volumen que se sabe, y si ya se supo alguno.
    volumen: Option<(u32, bool)>,
    salidas: Vec<Salida>,
    muelles: Vec<Muelle>,
    /// En qué capa están los muelles hechos (`capa_encima`): si cambia, se rehacen todos.
    capa_hecha: bool,
    menu: Option<Menu>,
    /// Lo que se está abriendo desde el dock: otro clic no lo lanza otra vez (`dock_vivo::Abriendo`).
    abriendo: dock_vivo::Abriendo,
    burbuja: Option<Burbuja>,
    /// La burbuja por salir: de qué dock y elemento, y cuándo.
    burbuja_en: Option<(usize, usize, u64)>,
    osd: osd_modelo::Estado,
    osd_hoja: Option<Lamina>,
    osd_tam: (i32, i32),
    osd_listo: bool,
    osd_existe: bool,
    region: u32,
    ultimo_cuadro: u64,
    fuente: Fuente,
    medio: Fuente,
    /// La letra de los iconos sin imagen y de la insignia (se pinta con el estado prestado).
    letra: core::cell::RefCell<Fuente>,
    /// S50: la de los nombres de debajo de los iconos (un tema de relieves).
    letra_rotulo: core::cell::RefCell<Fuente>,
    /// S50: la colección de iconos, para los de ese tema.
    iconos: core::cell::RefCell<kit::iconos::coleccion::Iconos>,
    /// El botón izquierdo pulsado sobre un elemento (dock, elemento): se abre al soltar, o se arrastra si es un fijado.
    pulsado: Option<(usize, usize)>,
    /// A2: los iconos de los programas de la caja Amiga (su `.info`), leídos una vez; `None` si no tiene.
    iconos_amiga: core::cell::RefCell<alloc::collections::BTreeMap<String, Option<kit::imagen::Imagen>>>,
}

impl Estado {
    /// A2: pinta con `pintar` el icono `.info` de `programa` (lo lee la primera vez). Falso si no tiene.
    fn icono_de_amiga(&self, programa: &str, pintar: impl FnOnce(&kit::imagen::Imagen)) -> bool {
        let mut m = self.iconos_amiga.borrow_mut();
        if !m.contains_key(programa) && m.len() < 64 {
            m.insert(programa.to_string(), icono_amiga(programa));
        }
        match m.get(programa) {
            Some(Some(img)) => {
                pintar(img);
                true
            }
            _ => false,
        }
    }
}

fn caja_a_rect(c: Caja) -> Rect {
    Rect::new(c.x, c.y, c.w, c.h)
}

// --- Los ajustes en texto ---------------------------------------------------------------------------------------

/// Una sesión con el servicio de archivos, con su ventana proyectada mientras dura.
struct Sesion {
    lectura: u32,
}

impl Sesion {
    fn abrir() -> Option<Sesion> {
        let (lectura, suyo) = dashos::canal_crear();
        let mut cab = [0u8; a::CABECERA];
        cab[0..4].copy_from_slice(&a::SESION.to_le_bytes());
        let mut r = [0u8; 32];
        let mut ll = [0u32; 1];
        // Al arrancar, el servicio de archivos puede tardar más de 2 s en contestar (comprueba el disco): se espera hasta
        // 10 s, y el dock no sale sin sus fijados (una vez de cuatro, en x86-uso).
        let (n, k, _) = if dashos::canal_pedir(ARCHIVOS(), &cab, &[suyo]) == 0 {
            let mut x = (dashos::E_PLAZO, 0, 0);
            for _ in 0..5 {
                x = dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 2_000_000);
                if x.0 != dashos::E_PLAZO {
                    break;
                }
            }
            x
        } else {
            (-1, 0, 0)
        };
        if n != 32 || k != 1 || dashos::memoria_proyectar(ll[0], VA_ARCHIVOS, true) != 0 {
            if k == 1 {
                dashos::cerrar(ll[0]);
            }
            dashos::cerrar(lectura);
            return None;
        }
        dashos::cerrar(ll[0]);
        Some(Sesion { lectura })
    }

    fn pedir(&self, orden: u32, asa: u32, x: u64, y: u64, nombre: &[u8]) -> (i32, u32, u64, u64, u64) {
        let mut p = [0u8; 256];
        let n = nombre.len().min(224);
        p[0..4].copy_from_slice(&orden.to_le_bytes());
        p[4..8].copy_from_slice(&asa.to_le_bytes());
        p[8..16].copy_from_slice(&x.to_le_bytes());
        p[16..24].copy_from_slice(&y.to_le_bytes());
        p[24..28].copy_from_slice(&(n as u32).to_le_bytes());
        p[32..32 + n].copy_from_slice(&nombre[..n]);
        let mut r = [0u8; 32];
        if dashos::canal_pedir(ARCHIVOS(), &p[..32 + n], &[]) != 0 || dashos::canal_leer_plazo(self.lectura, &mut r, &mut [], 2_000_000).0 != 32 {
            return (-1, 0, 0, 0, 0);
        }
        let u = |i: usize| u64::from_le_bytes(r[i..i + 8].try_into().unwrap());
        (i32::from_le_bytes(r[0..4].try_into().unwrap()), u32::from_le_bytes(r[4..8].try_into().unwrap()), u(8), u(16), u(24))
    }

    fn ventana(&self) -> &'static mut [u8] {
        unsafe { core::slice::from_raw_parts_mut(VA_ARCHIVOS as *mut u8, a::VENTANA) }
    }
}

impl Drop for Sesion {
    fn drop(&mut self) {
        dashos::memoria_quitar(VA_ARCHIVOS);
        dashos::cerrar(self.lectura);
    }
}

struct PorSesion<'a>(&'a Sesion);

impl dashos::asignaciones::Fs for PorSesion<'_> {
    fn pedir(&mut self, orden: u32, asa: u32, x: u64, y: u64, nombre: &[u8]) -> dashos::asignaciones::Resp {
        let (e, asa, a, b, c) = self.0.pedir(orden, asa, x, y, nombre);
        dashos::asignaciones::Resp { e, asa, a, b, c }
    }
    fn ventana(&self) -> &[u8] {
        self.0.ventana()
    }
}

/// `fichero` de `ENV:` o, si no está, de `ENVARC:` (sin sesión: el de fábrica, `SYS:Prefs/Env-Archive`). `Ok(None)` si
/// no está en ninguno.
fn leer_ajuste(fichero: &str) -> Result<Option<Vec<u8>>, String> {
    let max = kit::idioma::texto::MAX_FICHERO;
    let ses = Sesion::abrir().ok_or_else(|| String::from("sin servicio de archivos"))?;
    let Some(tabla) = dashos::asignaciones::pedir_tabla(SESIONES()) else {
        let (e, _, leidos, _, total) = ses.pedir(a::LEER_NOMBRE, 1, 0, max as u64, alloc::format!("Prefs/Env-Archive/{}", fichero).as_bytes());
        return match e {
            a::BIEN if leidos == total => Ok(Some(ses.ventana()[..leidos as usize].to_vec())),
            a::BIEN => Err("demasiado grande".into()),
            a::NO_EXISTE => Ok(None),
            e => Err(alloc::format!("la de fábrica no se deja leer ({})", e)),
        };
    };
    for asignacion in ["ENV", "ENVARC"] {
        let camino = alloc::format!("{}:{}", asignacion, fichero);
        match dashos::asignaciones::abrir(&mut PorSesion(&ses), &tabla, camino.as_bytes()) {
            Ok((r, _)) => {
                let (e, _, leidos, _, _) = ses.pedir(a::LEER, r.asa, 0, max as u64 + 1, b"");
                ses.pedir(a::CERRAR, r.asa, 0, 0, b"");
                if e != a::BIEN {
                    return Err(alloc::format!("{} no se deja leer ({})", camino, e));
                }
                if leidos as usize > max {
                    return Err(alloc::format!("{}: demasiado grande", camino));
                }
                return Ok(Some(ses.ventana()[..leidos as usize].to_vec()));
            }
            Err(a::NO_EXISTE) => {}
            Err(e) => return Err(alloc::format!("{} no se deja leer ({})", camino, e)),
        }
    }
    Ok(None)
}

/// Los pares de un texto de ajustes, o el porqué.
fn pares(bytes: &[u8]) -> Result<Vec<(String, String)>, String> {
    let x = kit::idioma::texto::Ajustes::leer(bytes).map_err(|_| String::from("no es texto, o es enorme"))?;
    Ok(x.todos().map(|(c, v)| (c.to_string(), v.to_string())).collect())
}

/// Las barras en uso (lo que no se lee, lo de serie: lo mismo que hace la barra).
fn leer_barras() -> barra_config::Config {
    let bytes = leer_ajuste(barra_config::FICHERO).ok().flatten().unwrap_or_default();
    barra_config::Config::leer(&bytes).0
}

/// Los ajustes del dock y de los OSD en uso, y lo que se dice de ellos.
fn leer_ajustes() -> (ajustes::Dock, ajustes::Osd, Vec<String>) {
    let mut dicho = Vec::new();
    let dock = match leer_ajuste(ajustes::FICHERO_DOCK).and_then(|b| b.map(|b| pares(&b)).transpose()) {
        Ok(Some(p)) => {
            let (d, problemas) = ajustes::Dock::de_pares(p.iter().map(|(c, v)| (c.as_str(), v.as_str())));
            for x in problemas.iter().take(8) {
                dicho.push(alloc::format!("{}: {}", ajustes::FICHERO_DOCK, x.texto()));
            }
            d
        }
        Ok(None) => ajustes::Dock::de_serie(),
        Err(porque) => {
            dicho.push(alloc::format!("{}: {}; lo de serie", ajustes::FICHERO_DOCK, porque));
            ajustes::Dock::de_serie()
        }
    };
    let osd = match leer_ajuste(ajustes::FICHERO_OSD).and_then(|b| b.map(|b| pares(&b)).transpose()) {
        Ok(Some(p)) => {
            let (o, problemas) = ajustes::Osd::de_pares(p.iter().map(|(c, v)| (c.as_str(), v.as_str())));
            for x in problemas.iter().take(8) {
                dicho.push(alloc::format!("{}: {}", ajustes::FICHERO_OSD, x.texto()));
            }
            o
        }
        Ok(None) => ajustes::Osd::de_serie(),
        Err(porque) => {
            dicho.push(alloc::format!("{}: {}; lo de serie", ajustes::FICHERO_OSD, porque));
            ajustes::Osd::de_serie()
        }
    };
    (dock, osd, dicho)
}

/// Escribe `bytes` en `ENV:<fichero>` por `sesiones` (`ESCRIBIR_ENV`): el dock solo lee `ENV:`, y `sesiones` solo le
/// deja escribir los suyos (`Desktop/dock`). Los bytes van en un objeto de memoria. El estado.
fn escribir_env(fichero: &str, bytes: &[u8]) -> i32 {
    const VA_ESCRIBIR: usize = 0x51_0000_0000;
    let tam = bytes.len().max(1).next_multiple_of(4096);
    let m = dashos::memoria_crear(tam);
    if (m as i32) <= 0 {
        return -1;
    }
    if dashos::memoria_proyectar(m, VA_ESCRIBIR, true) != 0 {
        dashos::cerrar(m);
        return -1;
    }
    unsafe { core::slice::from_raw_parts_mut(VA_ESCRIBIR as *mut u8, bytes.len()) }.copy_from_slice(bytes);
    dashos::memoria_quitar(VA_ESCRIBIR);
    let copia = dashos::llave_duplicar(m, dashos::LEER | dashos::TRANSFERIR, 0);
    dashos::cerrar(m);
    if copia <= 0 {
        return -1;
    }
    let (lectura, suyo) = dashos::canal_crear();
    let mut p = [0u8; 12 + 128];
    let n = fichero.len().min(128);
    p[0..4].copy_from_slice(&s::ESCRIBIR_ENV.to_le_bytes());
    p[4..8].copy_from_slice(&(n as u32).to_le_bytes());
    p[8..12].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    p[12..12 + n].copy_from_slice(&fichero.as_bytes()[..n]);
    let mut r = [0u8; 4];
    let leido = if dashos::canal_pedir(SESIONES(), &p[..12 + n], &[suyo, copia as u32]) == 0 {
        dashos::canal_leer_plazo(lectura, &mut r, &mut [], 5_000_000).0
    } else {
        dashos::cerrar(suyo);
        dashos::cerrar(copia as u32);
        -1
    };
    dashos::cerrar(lectura);
    if leido == 4 { i32::from_le_bytes(r) } else { -1 }
}

/// S27, prueba hostil (solo en la imagen de las pruebas, con la llave "dock-prueba"): escribir y guardar ajustes que no
/// son del dock. `sesiones` los niega todos (y los apunta en el registro común).
fn prueba_hostil_ajustes() {
    let ajenos = ["Desktop/menus", "Sys/locale", "Prefs/Network/hora", "../Desktop/dock", "Desktop/../menus", "/Desktop/dock", "Desktop/dock/../../Sys/locale"];
    let mut dicho = Vec::new();
    let mut bien = true;
    for f in ajenos {
        let (e, g) = (escribir_env(f, b"x = 1\n"), guardar_en_envarc(f));
        bien &= e != 0 && g != 0;
        dicho.push(alloc::format!("{} {}/{}", f, e, g));
    }
    println!("  [dock] hostil: escribir y guardar lo ajeno: {}: {}", dicho.join(", "), if bien { "bien" } else { "MAL" });
}

/// Que `sesiones` copie `ENV:<fichero>` al `ENVARC:` de quien está delante. El estado.
fn guardar_en_envarc(fichero: &str) -> i32 {
    let (lectura, suyo) = dashos::canal_crear();
    let mut m = [0u8; 8 + 128];
    let n = fichero.len().min(128);
    m[0..4].copy_from_slice(&s::GUARDAR_ENV.to_le_bytes());
    m[4..8].copy_from_slice(&(n as u32).to_le_bytes());
    m[8..8 + n].copy_from_slice(&fichero.as_bytes()[..n]);
    let mut r = [0u8; 4];
    let leido = if dashos::canal_pedir(SESIONES(), &m[..8 + n], &[suyo]) == 0 { dashos::canal_leer_plazo(lectura, &mut r, &mut [], 5_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    if leido == 4 { i32::from_le_bytes(r) } else { -1 }
}

/// Fijar o quitar `programa`: el fichero del dock con la lista nueva (sobre lo que había: sus comentarios se quedan), en
/// `ENV:` y guardado. Lo que pasó, para la consola.
fn cambiar_fijado(aj: &mut ajustes::Dock, programa: &str, fijar: bool) -> String {
    use kit::idioma::texto::Ajustes;
    if fijar {
        if !aj.fijado(programa) && ajustes::nombre_valido(programa) && aj.fijados.len() < ajustes::MAX_FIJADOS {
            aj.fijados.push(programa.to_string());
        }
    } else {
        aj.fijados.retain(|p| p != programa);
    }
    let antes = leer_ajuste(ajustes::FICHERO_DOCK).ok().flatten();
    let mut x = antes.as_deref().and_then(|b| Ajustes::leer(b).ok()).unwrap_or_else(|| {
        let mut x = Ajustes::nuevo();
        x.comentar(ajustes::CABECERA_DOCK);
        x
    });
    let _ = x.poner("pinned", &aj.fijados.join(", "));
    let texto = x.texto();
    let usado = escribir_env(ajustes::FICHERO_DOCK, texto.as_bytes());
    let guardado = if usado == 0 { guardar_en_envarc(ajustes::FICHERO_DOCK) } else { -1 };
    alloc::format!("en ENV: {} ({} bytes); guardado: {}", usado, texto.len(), guardado)
}

/// Rama dock-discos: los fijados en otro orden (tras arrastrar uno), en `ENV:` y guardado, como `cambiar_fijado`.
fn ordenar_fijados(aj: &mut ajustes::Dock, nuevo: Vec<String>) -> String {
    use kit::idioma::texto::Ajustes;
    aj.fijados = nuevo;
    let antes = leer_ajuste(ajustes::FICHERO_DOCK).ok().flatten();
    let mut x = antes.as_deref().and_then(|b| Ajustes::leer(b).ok()).unwrap_or_else(|| {
        let mut x = Ajustes::nuevo();
        x.comentar(ajustes::CABECERA_DOCK);
        x
    });
    let _ = x.poner("pinned", &aj.fijados.join(", "));
    let texto = x.texto();
    let usado = escribir_env(ajustes::FICHERO_DOCK, texto.as_bytes());
    let guardado = if usado == 0 { guardar_en_envarc(ajustes::FICHERO_DOCK) } else { -1 };
    alloc::format!("en ENV: {} ({} bytes); guardado: {}", usado, texto.len(), guardado)
}

/// La vigilancia de `ENV:` y `ENV:Desktop` (los suyos y las barras) (avisos de cambio por la puerta), y el temporizador
/// de reintentar.
struct Vigila {
    ids: [u32; VIGILA.len()],
    temporizador: u32,
}

const VIGILA: [&str; 2] = ["ENV:", "ENV:Desktop"];

impl Vigila {
    fn armar(&mut self, puerta: u32) {
        if puerta == 0 {
            return;
        }
        if let (Some(tabla), Some(ses)) = (dashos::asignaciones::pedir_tabla(SESIONES()), Sesion::abrir()) {
            for (k, camino) in VIGILA.iter().enumerate() {
                if self.ids[k] != 0 {
                    continue;
                }
                let Ok((r, _)) = dashos::asignaciones::abrir(&mut PorSesion(&ses), &tabla, camino.as_bytes()) else { continue };
                let copia = dashos::llave_duplicar(puerta, dashos::ESCRIBIR | dashos::TRANSFERIR | dashos::UNA_VEZ, 0);
                if copia > 0 {
                    let (e, id, _, _) = dashos::vigilar::vigilar(ARCHIVOS(), ses.lectura, r.asa, copia as u32, 2_000_000);
                    if e == a::BIEN {
                        self.ids[k] = id;
                        println!("  [dock] vigila {} (avisos de cambio)", camino);
                    }
                }
                ses.pedir(a::CERRAR, r.asa, 0, 0, b"");
            }
        }
        let falta = self.ids.contains(&0);
        if falta && self.temporizador == 0 {
            let copia = dashos::llave_duplicar(puerta, dashos::ESCRIBIR, 0);
            if copia > 0 {
                let t = dashos::temporizador_crear(copia as u32, CADA_VIGILAR_US, CADA_VIGILAR_US);
                dashos::cerrar(copia as u32);
                self.temporizador = if t > 0 { t as u32 } else { 0 };
            }
        } else if !falta && self.temporizador != 0 {
            dashos::cerrar(self.temporizador);
            self.temporizador = 0;
        }
    }

    /// Pide los avisos (los pone a cero) y suelta las vigilancias que acabaron. Si hubo alguno.
    fn avisos(&mut self) -> bool {
        let Some(ses) = Sesion::abrir() else { return false };
        let (e, _, n, _, _) = ses.pedir(a::AVISOS, 0, 0, 0, b"");
        if e != a::BIEN {
            return false;
        }
        for i in 0..n as usize {
            if let Some((id, marcas, _)) = a::leer_aviso(ses.ventana(), i)
                && marcas & (a::AVISO_BORRADO | a::AVISO_FUERA) != 0
            {
                for x in self.ids.iter_mut().filter(|x| **x == id) {
                    *x = 0;
                }
            }
        }
        n > 0
    }
}

// --- Lanzar ------------------------------------------------------------------------------------------------------

/// Pide a `sesiones` que lance `Programs/<nombre>` (como quien está delante). El estado y el proceso.
fn lanzar(c: &mut Cliente, nombre: &str) -> (i32, u64) {
    if !lanzables::nombre_valido(nombre.as_bytes()) && nombre != lanzables::NOMBRE_SHELL {
        return (-3, 0);
    }
    let camino = if nombre == lanzables::NOMBRE_SHELL {
        String::from(core::str::from_utf8(lanzables::SHELL).unwrap_or("System/Shell"))
    } else {
        alloc::format!("{}{}", core::str::from_utf8(lanzables::CAJON).unwrap_or("Programs/"), nombre)
    };
    let mut p = Vec::with_capacity(12 + camino.len());
    p.extend_from_slice(&s::LANZAR.to_le_bytes());
    p.extend_from_slice(&(camino.len() as u32).to_le_bytes());
    p.extend_from_slice(&0u32.to_le_bytes());
    p.extend_from_slice(camino.as_bytes());
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 12];
    let n = if dashos::canal_pedir(SESIONES(), &p, &[suyo]) == 0 {
        let hasta = dashos::ahora_us() + PLAZO_LANZAR_US;
        loop {
            let n = dashos::canal_leer_plazo(lectura, &mut r, &mut [], 20_000).0;
            if n != dashos::E_PLAZO || dashos::ahora_us() >= hasta {
                break n;
            }
            while c.recoger() {}
        }
    } else {
        -1
    };
    dashos::cerrar(lectura);
    if n == 12 { (i32::from_le_bytes(r[0..4].try_into().unwrap()), u64::from_le_bytes(r[4..12].try_into().unwrap())) } else { (i32::MIN, 0) }
}

/// A2 y L5 (`docs/CAJA_LINUX_X86_LOOP.md`): pide a `sesiones` que una caja abra un programa (`LANZAR_AMIGA` con su ruta
/// de dos, o `LANZAR_LINUX` con el nombre de su .desktop). El estado.
fn lanzar_caja(c: &mut Cliente, orden: u32, ruta: &str) -> i32 {
    let n = ruta.len().min(s::MAX_CAMINO_AMIGA);
    let mut p = Vec::with_capacity(8 + n);
    p.extend_from_slice(&orden.to_le_bytes());
    p.extend_from_slice(&(n as u32).to_le_bytes());
    p.extend_from_slice(&ruta.as_bytes()[..n]);
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 4];
    let leido = if dashos::canal_pedir(SESIONES(), &p, &[suyo]) == 0 {
        let hasta = dashos::ahora_us() + PLAZO_LANZAR_US;
        loop {
            let n = dashos::canal_leer_plazo(lectura, &mut r, &mut [], 20_000).0;
            if n != dashos::E_PLAZO || dashos::ahora_us() >= hasta {
                break n;
            }
            while c.recoger() {}
        }
    } else {
        -1
    };
    dashos::cerrar(lectura);
    if leido == 4 { i32::from_le_bytes(r) } else { i32::MIN }
}

/// A2: el icono de un programa de la caja Amiga (`amiga:<ruta de dos>`): su `.info` al lado, leído por el servicio de
/// archivos (`AmigaOS:` es `SYS:Amiga/AmigaOS`, donde lo pone el disco), con `iconos_cajas`. `None` si no lo hay o no se
/// entiende.
fn icono_amiga(programa: &str) -> Option<kit::imagen::Imagen> {
    // L7: los de la caja Linux (`linux:<id>`). L8: el de la lista que da la caja (la del invitado, o la que guardó la
    // última vez: así sale también lo instalado después de hacer la imagen); si no, su PNG en `SYS:Icons/Linux` (de
    // `caja_linux_invitado.py`).
    if let Some(id) = programa.strip_prefix(ajustes::PREFIJO_LINUX) {
        if let Some(img) = icono_de_la_caja_linux(id) {
            return Some(img);
        }
        let camino = alloc::format!("Icons/Linux/{}.png", id);
        let ses = Sesion::abrir()?;
        let (e, _, leidos, _, total) = ses.pedir(a::LEER_NOMBRE, 1, 0, a::VENTANA as u64, camino.as_bytes());
        if e != a::BIEN || leidos != total {
            return None;
        }
        return kit::png::leer(&ses.ventana()[..leidos as usize], 512 * 512).ok();
    }
    let ruta = programa.strip_prefix(ajustes::PREFIJO_AMIGA)?;
    // Con argumentos ("amiga:AmigaOS:Apps/HiP AmigaOS:Apps/Mods/mod.Elysium"), el icono es el del programa.
    let ruta = ruta.split_whitespace().next()?;
    let (vol, resto) = ruta.split_once(':')?;
    let base = match vol {
        v if v.eq_ignore_ascii_case("AmigaOS") => "Amiga/AmigaOS/",
        v if v.eq_ignore_ascii_case("SYS") => "",
        _ => return None,
    };
    let camino = alloc::format!("{}{}.info", base, resto);
    let ses = Sesion::abrir()?;
    let max = a::VENTANA as u64;
    let (e, _, leidos, _, total) = ses.pedir(a::LEER_NOMBRE, 1, 0, max, camino.as_bytes());
    if e != a::BIEN || leidos != total {
        println!("  [dock] {}: sin icono ({})", camino, e);
        return None;
    }
    match iconos_cajas::amiga::leer(&ses.ventana()[..leidos as usize]) {
        Ok(ic) => Some(ic.normal),
        Err(_) => {
            println!("  [dock] {}: el icono no se entiende", camino);
            None
        }
    }
}

/// L8: el icono de `id` en la lista de programas de la caja Linux (`PROGRAMAS_LINUX`, por `sesiones`). Espera poco: la
/// caja contesta en seguida (con lo guardado si Linux no ha arrancado); sin caja, nada.
fn icono_de_la_caja_linux(id: &str) -> Option<kit::imagen::Imagen> {
    const VA_PROGRAMAS_LINUX: usize = VA + (8 << 32);
    const MAX: usize = 32 << 20;
    let (lectura, suyo) = dashos::canal_crear();
    if dashos::canal_pedir(SESIONES(), &s::PROGRAMAS_LINUX.to_le_bytes(), &[suyo]) != 0 {
        dashos::cerrar(lectura);
        return None;
    }
    let mut r = [0u8; 8];
    let mut ll = [0u32; 1];
    let (n, k, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 500_000);
    dashos::cerrar(lectura);
    if n != 8 || k != 1 || i32::from_le_bytes(r[0..4].try_into().unwrap()) != 0 {
        if k == 1 {
            dashos::cerrar(ll[0]);
        }
        return None;
    }
    let largo = u32::from_le_bytes(r[4..8].try_into().unwrap()) as usize;
    let proyectada = largo <= MAX && dashos::memoria_proyectar(ll[0], VA_PROGRAMAS_LINUX, false) == 0;
    dashos::cerrar(ll[0]);
    if !proyectada {
        return None;
    }
    // SAFETY: la memoria que da la caja, proyectada aquí para leer, de al menos `largo` bytes (lo dice ella).
    let b = unsafe { core::slice::from_raw_parts(VA_PROGRAMAS_LINUX as *const u8, largo) };
    let img = s::lista_programas_linux(b)
        .and_then(|(_, mut iconos)| iconos.find(|(i, _)| *i == id))
        .and_then(|(_, png)| kit::png::leer(png, 512 * 512).ok());
    dashos::memoria_quitar(VA_PROGRAMAS_LINUX);
    img
}

// --- Pintar ------------------------------------------------------------------------------------------------------

/// Los nueve puntos del lanzador (`LauncherLogo` en modo "apps"), centrados en `r`, de `lado`.
fn icono_apps(l: &mut Lienzo, r: Rect, lado: i32, color: Color) {
    let (cx, cy) = (r.x + r.w / 2, r.y + r.h / 2);
    let paso = (lado * 3 / 10).max(4);
    let d = (lado / 7).max(3);
    for fy in -1..=1 {
        for fx in -1..=1 {
            l.redondeado(Rect::new(cx + fx * paso - d / 2, cy + fy * paso - d / 2, d, d), d / 2, color);
        }
    }
}

/// Un glifo de Material Symbols trazado con el lienzo (hasta que esté la colección: rama `iconos`), de `lado`.
fn glifo(l: &mut Lienzo, x: i32, y: i32, lado: i32, g: Glifo, color: Color) {
    let k = lado.max(8);
    let o = |v: i32| v * 8;
    let (cx, cy) = (x + k / 2, y + k / 2);
    match g {
        Glifo::Volumen(_) | Glifo::Silencio | Glifo::Altavoz => {
            // La caja y la bocina.
            let u = k / 8;
            l.rellenar(Rect::new(cx - 3 * u - u / 2, cy - u, 2 * u, 2 * u + 1), color);
            for i in 0..(2 * u) {
                l.rellenar(Rect::new(cx - u - u / 2 + i, cy - u - i, 1, 2 * u + 1 + 2 * i), color);
            }
            match g {
                Glifo::Silencio => {
                    l.trazo((o(cx + u), o(cy - u - 1)), (o(cx + 3 * u + 1), o(cy + u + 1)), 14, color);
                    l.trazo((o(cx + 3 * u + 1), o(cy - u - 1)), (o(cx + u), o(cy + u + 1)), 14, color);
                }
                Glifo::Volumen(n) => {
                    l.recortar(Rect::new(cx + u - 1, y, k, k));
                    if n >= 2 {
                        l.borde(Rect::new(cx - u, cy - 2 * u, 4 * u, 4 * u + 1), 2 * u, 2, color);
                    }
                    if n >= 3 {
                        l.borde(Rect::new(cx - 2 * u, cy - 3 * u - 1, 6 * u + 1, 6 * u + 3), 3 * u + 1, 2, color);
                    }
                    l.soltar_recorte();
                }
                _ => {}
            }
        }
        Glifo::Brillo => {
            let r = k / 5;
            l.redondeado(Rect::new(cx - r, cy - r, 2 * r, 2 * r), r, color);
            for (dx, dy) in [(0, -1), (0, 1), (-1, 0), (1, 0), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
                let (a, b) = (r + 2, r + k / 6 + 1);
                l.trazo((o(cx) + dx * o(a) * 7 / 10 * if dx != 0 && dy != 0 { 1 } else { 10 } / 7, o(cy) + dy * o(a)), (o(cx) + dx * o(b), o(cy) + dy * o(b)), 14, color);
            }
        }
        Glifo::BloqMayus(activo) => {
            // La flecha hueca de Mayúsculas y, puesta, la raya de debajo (`shift_lock`); quitada, tachada.
            let u = k / 12;
            let p = [(cx, y + 2 * u), (cx + 5 * u, cy), (cx + 2 * u + u / 2, cy), (cx + 2 * u + u / 2, cy + 3 * u), (cx - 2 * u - u / 2, cy + 3 * u), (cx - 2 * u - u / 2, cy), (cx - 5 * u, cy)];
            for i in 0..p.len() {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                l.trazo((o(a.0), o(a.1)), (o(b.0), o(b.1)), 14, color);
            }
            l.rellenar(Rect::new(cx - 3 * u, cy + 4 * u + 1, 6 * u, 2), color);
            if !activo {
                l.trazo((o(x + 2 * u), o(y + 2 * u)), (o(x + k - 2 * u), o(y + k - 2 * u)), 14, color);
            }
        }
        Glifo::Espacios => {
            // `view_module`: seis cajitas.
            let (w, h) = (k / 4, k / 3);
            for fy in 0..2 {
                for fx in 0..3 {
                    l.redondeado(Rect::new(x + k / 8 + fx * (w + 1), y + k / 6 + fy * (h + 1), w, h), 1, color);
                }
            }
        }
        Glifo::Pantalla => {
            l.borde(Rect::new(x + k / 8, y + k / 6, k * 3 / 4, k / 2), 2, 2, color);
            l.rellenar(Rect::new(cx - k / 6, y + k * 3 / 4, k / 3, 2), color);
        }
    }
}

/// El dock de `m` en su búfer (`w` × `h`): el cuerpo, los elementos con su saltito y su indicador, desplazado por el
/// deslizamiento.
/// La celda `c` crecida a `escala` milésimas, pegada al borde de la pantalla (la lupa crece hacia dentro, como DMS con su
/// `transformOrigin` en el borde) y centrada a lo largo.
fn escalar(c: Caja, escala: i64, borde: ajustes::Borde) -> Caja {
    if escala == 1000 {
        return c;
    }
    let (w, h) = ((c.w as i64 * escala / 1000) as i32, (c.h as i64 * escala / 1000) as i32);
    match borde {
        ajustes::Borde::Abajo => Caja { x: c.x + (c.w - w) / 2, y: c.y + c.h - h, w, h },
        ajustes::Borde::Arriba => Caja { x: c.x + (c.w - w) / 2, y: c.y, w, h },
        ajustes::Borde::Derecha => Caja { x: c.x + c.w - w, y: c.y + (c.h - h) / 2, w, h },
        ajustes::Borde::Izquierda => Caja { x: c.x, y: c.y + (c.h - h) / 2, w, h },
    }
}

/// Escala por `a` (0 a 255) la opacidad de todo el búfer (va premultiplicado: los cuatro canales).
fn atenuar(px: &mut [u32], a: u32) {
    if a >= 255 {
        return;
    }
    for p in px.iter_mut() {
        let c = *p;
        if c != 0 {
            let e = |s: u32| (((c >> s) & 0xff) * a / 255) << s;
            *p = e(24) | e(16) | e(8) | e(0);
        }
    }
}

/// S50: los relieves del tema, si los tiene.
fn relieves(t: &Tema) -> Option<ajustes::Relieves> {
    t.piel.map(|p| match (p.bisel, p.suave) {
        (true, _) => ajustes::Relieves::DeBisel,
        (_, true) => ajustes::Relieves::Suaves,
        _ => ajustes::Relieves::DeCanto,
    })
}

/// S50: el cuerpo del dock con piel: su relieve, la línea de fuera y, echado, el asa rayada del principio.
fn fondo_con_piel(l: &mut Lienzo, p: &kit::piel::Piel, r: Rect, aj: &ajustes::Dock) {
    l.redondeado(r, aj.radio, p.linea);
    l.degradado(r.dentro(1), [(aj.radio - 1).max(0); 4], p.dock);
    l.recortar(Rect::new(r.x + 1, r.y + 1, r.w - 2, 1));
    l.redondeado(r.dentro(1), (aj.radio - 1).max(0), p.dock_luz);
    l.soltar_recorte();
    if p.bisel {
        l.rellenar(Rect::new(r.x + 1, r.y + 1, 1, r.h - 2), p.dock_luz);
    }
    if aj.asa > 0 {
        let asa = Rect::new(r.x + 4, r.y + 5, aj.asa - 8, r.h - 10);
        for y in (0..asa.h).step_by(4) {
            l.rellenar(Rect::new(asa.x, asa.y + y, asa.w, 1), p.borde_hueco);
            l.rellenar(Rect::new(asa.x, asa.y + y + 1, asa.w, 1), p.dock_luz);
        }
    }
}

/// S50: la casilla de un programa (`celda`, su icono): de un lado a otro del dock, en azul si está abierto, teñida con el
/// ratón encima, y la raya que la separa de la de antes (en un tema de formas suaves, una placa redonda y sin rayas).
fn casilla_con_piel(l: &mut Lienzo, p: &kit::piel::Piel, cuerpo: Rect, celda: Rect, aj: &ajustes::Dock, it: &Elemento, encima: bool) {
    let medio = aj.separacion / 2;
    let c = if aj.posicion.vertical() {
        Rect::new(cuerpo.x + 1, celda.y - medio, cuerpo.w - 2, celda.h + aj.separacion)
    } else {
        Rect::new(celda.x - medio, cuerpo.y + 1, celda.w + aj.separacion, cuerpo.h - 2)
    }
    .cruce(cuerpo.dentro(1));
    let abierto = it.con_indicador();
    if p.suave {
        // Una placa redonda, más clara, suelta dentro del dock.
        let c = c.dentro(3);
        if abierto {
            l.degradado(c, [8; 4], p.dock_abierto);
        }
        if encima {
            l.redondeado(c, 8, con_opacidad(p.seleccion, 70));
        }
        return;
    }
    // Las esquinas de la última (y, sin asa, las de la primera), las del dock.
    let (izq, der) = (c.x <= cuerpo.x + 1, c.x + c.w >= cuerpo.x + cuerpo.w - 1);
    let (arriba, abajo) = (c.y <= cuerpo.y + 1, c.y + c.h >= cuerpo.y + cuerpo.h - 1);
    let r = (aj.radio - 1).max(0);
    let radios = [(izq && arriba), (der && arriba), (izq && abajo), (der && abajo)].map(|si| if si { r } else { 0 });
    if abierto {
        l.degradado(c, radios, p.dock_abierto);
    }
    if encima {
        l.redondeado_esquinas(c, radios, con_opacidad(p.seleccion, 36));
    }
    if aj.posicion.vertical() {
        l.rellenar(Rect::new(c.x, c.y, c.w, 1), p.raya);
        l.rellenar(Rect::new(c.x, c.y + 1, c.w, 1), p.dock_luz);
    } else {
        l.rellenar(Rect::new(c.x, c.y, 1, c.h), p.raya);
        l.rellenar(Rect::new(c.x + 1, c.y, 1, c.h), p.dock_luz);
    }
}

fn pintar_dock(px: &mut [u32], w: i32, h: i32, e: &Estado, m: &Muelle, ahora: u64) {
    px.fill(0);
    let aj = &e.aj;
    // S50: un tema puede llevarlo siempre en oscuro.
    let t = &e.tema.de_barra();
    let mut l = Lienzo::new(px, w, h, w as usize);
    let (sx, sy) = dock_modelo::sentido_escondido(aj.posicion);
    let d = m.vista.desliz.entero();
    if d >= m.disp.escondido {
        return;
    }
    let (ox, oy) = (sx * d, sy * d);
    let mover = |c: Caja, dx: i32, dy: i32| Caja { x: c.x + ox + dx, y: c.y + oy + dy, ..c };
    // Rama dock-discos: la lupa (cuánto crece cada uno y, si aparta, cuánto se mueve), el cuerpo que cambia de largo con
    // su muelle, el arrastre de un fijado y el rebote de lo que se abre.
    let vertical = aj.posicion.vertical();
    let a_lo_largo = |c: &Caja| if vertical { c.y + c.h / 2 } else { c.x + c.w / 2 };
    let centros: Vec<Option<i32>> = m.items.iter().zip(&m.disp.celdas).map(|(it, c)| (c.w > 0 && it.tipo != Tipo::Separador).then(|| a_lo_largo(c))).collect();
    let escalas = dock_vivo::escalas(aj, &centros, m.lupa.cursor, m.lupa.valor(ahora));
    let (aparte, crece) = if aj.aumento && aj.aumento_expandir {
        let largos: Vec<i32> = m.disp.celdas.iter().map(|c| if c.w == 0 { 0 } else if vertical { c.h } else { c.w }).collect();
        dock_vivo::apartar(&largos, &escalas, m.disp.crecer)
    } else {
        (alloc::vec![0; m.items.len()], 0)
    };
    let largo_cuerpo = if aj.modo == ajustes::Modo::Compacto { m.cuerpo.entero().max(0) + crece } else if vertical { m.disp.cuerpo.h } else { m.disp.cuerpo.w };
    if !m.items.is_empty() {
        let c0 = m.disp.cuerpo;
        let c0 = if vertical { Caja { y: c0.y + (c0.h - largo_cuerpo) / 2, h: largo_cuerpo, ..c0 } } else { Caja { x: c0.x + (c0.w - largo_cuerpo) / 2, w: largo_cuerpo, ..c0 } };
        let cuerpo = mover(c0, 0, 0);
        if let Some(p) = t.piel {
            fondo_con_piel(&mut l, p, caja_a_rect(cuerpo), aj);
        } else {
            l.redondeado(caja_a_rect(cuerpo), aj.radio, con_opacidad(t.superficie, aj.opacidad * 255 / 100));
        }
        if aj.borde {
            let papel = match aj.color_borde {
                ajustes::PapelBorde::Primario => t.primario,
                ajustes::PapelBorde::Secundario => t.secundario,
                ajustes::PapelBorde::Texto => t.sobre_superficie,
            };
            let g = aj.grosor_borde;
            let r = Rect::new(cuerpo.x - g, cuerpo.y - g, cuerpo.w + 2 * g, cuerpo.h + 2 * g);
            l.borde(r, aj.radio + g, g, con_opacidad(papel, aj.opacidad_borde * 255 / 100));
        }
    }
    let radio_icono = 12 * e.osd_aj.redondez as i32 / 50;
    for (k, it) in m.items.iter().enumerate() {
        let celda = m.disp.celdas[k];
        if celda.w == 0 {
            continue;
        }
        // El saltito y el rebote, hacia dentro de la pantalla; a lo largo, lo que aparta la lupa y el arrastre.
        // El rebote sube lo que deja el hueco de la capa para el saltito (`animationHeadroom`, el 35 % del icono).
        let s = m.vista.salto(&it.clave, ahora) + m.rebotes.iter().find(|r| r.clave == it.clave).map_or(0, |r| r.altura(ahora, 2 * m.disp.cabecera));
        let mut largo = aparte.get(k).copied().unwrap_or(0);
        if let Some(a) = m.arrastre.as_ref().filter(|a| a.activo)
            && it.fijado
            && let Some(p) = aj.fijados.iter().position(|f| f == &it.programa)
        {
            largo += a.desplazado(p, ahora);
        }
        let (lx, ly) = if vertical { (0, largo) } else { (largo, 0) };
        let celda = Caja { x: celda.x + lx, y: celda.y + ly, ..celda };
        let escala = escalas.get(k).copied().unwrap_or(1000);
        // S50: con piel, su casilla (en azul si está abierto) y, debajo del icono, su nombre.
        if let Some(p) = t.piel {
            let cuerpo = caja_a_rect(mover(m.disp.cuerpo, 0, 0));
            let nombre = match it.tipo {
                Tipo::Lanzador => tr(1, "Programs").to_string(),
                Tipo::Separador | Tipo::Desbordado => String::new(),
                _ => dock_modelo::nombre_visible(&it.programa).to_string(),
            };
            casilla_con_piel(&mut l, p, cuerpo, caja_a_rect(mover(celda, 0, 0)), aj, it, m.encima == Some(k));
            if aj.rotulos > 0 && !nombre.is_empty() {
                let c = mover(celda, 0, 0);
                e.rotulo(&mut l, Rect::new(c.x - aj.separacion / 2 + 4, c.y + c.h + 1, c.w + aj.separacion - 8, aj.rotulos), &nombre, t.sobre_superficie);
            }
            if it.tipo == Tipo::Separador {
                continue;
            }
        }
        // Lo que sube (saltito, rebote) y lo que crece (lupa), sin salirse de la capa: lo que se saliera no se vería.
        let traves = if vertical { m.disp.capa.ancho } else { m.disp.capa.alto };
        let desde_borde = if vertical { if sx > 0 { m.disp.capa.ancho - celda.x - celda.w } else { celda.x } } else if sy > 0 { m.disp.capa.alto - celda.y - celda.h } else { celda.y };
        let crecido = (aj.iconos as i64 * escala / 1000) as i32;
        let s = s.clamp(0, (traves - desde_borde - crecido).max(0));
        let c = mover(escalar(celda, escala, aj.posicion), -sx * s, -sy * s);
        let r = caja_a_rect(c);
        let lado = (aj.iconos as i64 * escala / 1000) as i32;
        // El que se arrastra, con el fondo y el filo del primario (`DockAppButton` al arrastrar).
        if m.arrastre.as_ref().is_some_and(|a| a.activo && a.programa == it.programa) && it.fijado {
            l.redondeado(Rect::new(r.x - 2, r.y - 2, r.w + 4, r.h + 4), radio_icono + 2, con_opacidad(t.primario, 46));
            l.borde(Rect::new(r.x - 2, r.y - 2, r.w + 4, r.h + 4), radio_icono + 2, 2, t.primario);
        }
        // `appsDockColorizeActive`: el de la ventana activa, sobre un fondo de su color (`appsDockActiveColorMode`).
        if aj.colorear_activo && it.activo() && it.tipo != Tipo::Lanzador {
            let color = match aj.color_activo {
                ajustes::ColorActivo::Primario => t.primario,
                ajustes::ColorActivo::Secundario => t.secundario,
                ajustes::ColorActivo::ContenedorPrimario => t.contenedor_primario,
                ajustes::ColorActivo::Error => t.error,
                // `Theme.success` de DMS: el verde de Material.
                ajustes::ColorActivo::Exito => 0xff4c_af50,
            };
            l.redondeado(Rect::new(r.x - 3, r.y - 3, r.w + 6, r.h + 6), radio_icono + 3, con_opacidad(color, 90));
        }
        match it.tipo {
            Tipo::Lanzador => icono_apps(&mut l, r, lado - 4, t.sobre_superficie),
            Tipo::Separador => {
                let largo = aj.iconos / 2;
                let rr = if aj.posicion.vertical() { Rect::new(c.x + (c.w - largo) / 2, c.y + (c.h - 2) / 2, largo, 2) } else { Rect::new(c.x + (c.w - 2) / 2, c.y + (c.h - largo) / 2, 2, largo) };
                l.redondeado(rr, 1, t.contorno);
            }
            Tipo::Desbordado => {
                let fondo = con_opacidad(t.primario, if m.encima == Some(k) { 51 } else { 26 });
                l.redondeado(r, radio_icono, fondo);
                // `expand_more`, girado hacia fuera o hacia dentro.
                let (cx, cy, u) = (c.x + c.w / 2, c.y + c.h / 2, aj.iconos / 8);
                let (a, b, cc) = if m.desplegado { ((cx + u, cy - 2 * u), (cx - u, cy), (cx + u, cy + 2 * u)) } else { ((cx - u, cy - 2 * u), (cx + u, cy), (cx - u, cy + 2 * u)) };
                l.trazo((a.0 * 8, a.1 * 8), (b.0 * 8, b.1 * 8), 16, t.sobre_superficie);
                l.trazo((b.0 * 8, b.1 * 8), (cc.0 * 8, cc.1 * 8), 16, t.sobre_superficie);
                if it.cuantos > 0 && !m.desplegado && aj.insignia_desbordado {
                    let txt = alloc::format!("+{}", it.cuantos);
                    let mm = e.medio_medir(&txt);
                    let bw = (mm + 8).max(18);
                    let br = Rect::new(c.x + c.w - bw + 4, c.y - 4, bw, 18);
                    l.redondeado(br, 9, t.primario);
                    e.medio_dibujar(&mut l, br.x + (bw - mm) / 2, br.y + 13, &txt, t.sobre_primario);
                }
            }
            _ => {
                // El icono de las cajas (el .info de Amiga, el PNG de Linux) o el de DashOS; el punto y el latido, a todos.
                // Antes, los de las cajas no llevaban ni punto ni latido (pruebas de uso, 2026-12-11).
                let de_caja = (it.programa.starts_with(ajustes::PREFIJO_AMIGA) || it.programa.starts_with(ajustes::PREFIJO_LINUX))
                    && e.icono_de_amiga(&it.programa, |img| iconos_cajas::dibujo::pintar(&mut l, r.x, r.y, lado, img));
                if !de_caja {
                    match icono_programa::icono(&it.programa, lado as u32) {
                        Some(ic) if ic.px.len() == (ic.lado * ic.lado) as usize => {
                            for y in 0..ic.lado as i32 {
                                for x in 0..ic.lado as i32 {
                                    let p = ic.px[(y * ic.lado as i32 + x) as usize];
                                    l.punto(c.x + x, c.y + y, p | 0xff00_0000, p >> 24);
                                }
                            }
                        }
                        // S50: en un tema de relieves, el objeto de su tipo de aplicación.
                        _ if t.piel.is_some() => {
                            let nombre = kit::iconos::coleccion::de_programa(&it.programa);
                            e.iconos.borrow_mut().pintar_nombre(&mut l, r.x, r.y, lado, nombre, &t);
                        }
                        _ => {
                            // Sin icono, como DMS: un cuadrado redondeado con la inicial en el primario.
                            l.redondeado(r, radio_icono, t.contenedor_alto());
                            l.borde(r, radio_icono, 1, con_opacidad(t.primario, 77));
                            let ini = dock_modelo::inicial(&it.programa);
                            let tam = ((lado * 35) / 100).max(8) as u32;
                            e.letra(&mut l, r, &ini, tam, t.primario);
                        }
                    }
                }
                // El latido: mientras se abre (aún sin ventana), su punto sale y late.
                if let Some((alfa, tam)) = m.latidos.iter().find(|x| x.clave == it.clave).and_then(|x| x.punto(ahora))
                    && !it.con_indicador()
                {
                    let mut abierto = it.clone();
                    abierto.abierto = true;
                    if abierto.tipo == Tipo::Grupo {
                        abierto.ventanas = alloc::vec![(0, false)];
                    }
                    for (p, _) in dock_modelo::indicador(aj, &abierto, celda) {
                        let p = mover(p, -sx * s, -sy * s);
                        let (w, h) = ((p.w as i64 * tam / 1000) as i32, (p.h as i64 * tam / 1000) as i32);
                        let p = Caja { x: p.x + (p.w - w) / 2, y: p.y + (p.h - h) / 2, w: w.max(1), h: h.max(1) };
                        l.redondeado(caja_a_rect(p), p.w.min(p.h) / 2, con_opacidad(t.primario, alfa));
                    }
                }
                // El indicador: el del activo se alarga y se acorta (75 ms), y el último punto crece al salir.
                let (largo_activo, nace) = m.indicadores.de(&it.clave, ahora);
                let puntos = dock_modelo::indicador(aj, it, celda);
                let n = puntos.len();
                let con_largo = puntos.iter().position(|p| p.1).or(if largo_activo > 1000 { Some(0) } else { None });
                for (j, (p, activo)) in puntos.into_iter().enumerate() {
                    let mut p = mover(p, -sx * s, -sy * s);
                    if con_largo == Some(j) {
                        let base = if activo { if vertical { p.h / 3 } else { p.w / 3 } } else if vertical { p.h } else { p.w };
                        let nuevo = (base as i64 * largo_activo / 1000) as i32;
                        p = if vertical { Caja { y: p.y + (p.h - nuevo) / 2, h: nuevo, ..p } } else { Caja { x: p.x + (p.w - nuevo) / 2, w: nuevo, ..p } };
                    }
                    if j + 1 == n && nace != 1000 {
                        let (w, h) = ((p.w as i64 * nace / 1000) as i32, (p.h as i64 * nace / 1000) as i32);
                        p = Caja { x: p.x + (p.w - w) / 2, y: p.y + (p.h - h) / 2, w, h };
                    }
                    if p.w <= 0 || p.h <= 0 {
                        continue;
                    }
                    let rr = caja_a_rect(p);
                    let primario = activo || (con_largo == Some(j) && largo_activo > 2000);
                    l.redondeado(rr, p.w.min(p.h) / 2, if primario { t.primario } else { t.sobre_variante_superficie });
                }
            }
        }
    }
}

impl Estado {
    fn medio_medir(&self, t: &str) -> i32 {
        self.letra.borrow_mut().medir(t, 12).ancho
    }
    fn medio_dibujar(&self, l: &mut Lienzo, x: i32, base: i32, t: &str, color: Color) {
        self.letra.borrow_mut().dibujar(l, x, base, t, 12, color);
    }
    /// S50: el nombre de debajo de un icono, centrado en `r`; si no cabe, con "…".
    fn rotulo(&self, l: &mut Lienzo, r: Rect, t: &str, color: Color) {
        let mut f = self.letra_rotulo.borrow_mut();
        let mut texto: String = t.chars().take(64).collect();
        if f.medir(&texto, 12).ancho > r.w {
            while !texto.is_empty() && f.medir(&alloc::format!("{texto}…"), 12).ancho > r.w {
                texto.pop();
            }
            texto.push('…');
        }
        let m = f.medir(&texto, 12);
        f.dibujar(l, r.x + (r.w - m.ancho) / 2, r.y + (r.h + m.sube - m.baja) / 2, &texto, 12, color);
    }
    fn letra(&self, l: &mut Lienzo, r: Rect, t: &str, tam: u32, color: Color) {
        let mut f = self.letra.borrow_mut();
        let m = f.medir(t, tam);
        f.dibujar(l, r.x + (r.w - m.ancho) / 2, r.y + (r.h + m.sube - m.baja) / 2, t, tam, color);
    }
}

fn color_de(t: &Tema, p: Papel) -> Color {
    match p {
        Papel::Superficie => t.superficie,
        Papel::Primario => t.primario,
        Papel::SobrePrimario => t.sobre_primario,
        Papel::ContenedorSecundario => t.contenedor_secundario(),
        Papel::SobreSuperficie => t.sobre_superficie,
    }
}

/// El OSD en su búfer (con la sombra alrededor), a la escala y la opacidad de ahora (`DOSD`: escala desde el centro).
fn pintar_osd(px: &mut [u32], w: i32, h: i32, que: &Que, aj: &ajustes::Osd, t: &Tema, (escala, opacidad): (i64, i64), medio: &mut Fuente) {
    px.fill(0);
    let mut l = Lienzo::new(px, w, h, w as usize);
    let (ow, oh) = (w - 2 * osd_modelo::SOMBRA, h - 2 * osd_modelo::SOMBRA);
    let (cx, cy) = (osd_modelo::SOMBRA + ow / 2, osd_modelo::SOMBRA + oh / 2);
    let u = muelle::UNO;
    let esc = |v: i32| (v as i64 * escala / u) as i32;
    let x_de = |x: i32| cx + esc(x - ow / 2);
    let y_de = |y: i32| cy + esc(y - oh / 2);
    let alfa = (opacidad.clamp(0, u) * 255 / u) as u32;
    if alfa == 0 {
        return;
    }
    let col = |p: Papel| con_opacidad(color_de(t, p), alfa);
    let r = osd_modelo::redondo(ow, oh, aj.redondez);
    // La sombra (nivel 2 de elevación).
    l.sombra(Rect::new(x_de(0), y_de(0), esc(ow), esc(oh)), esc(r), 2, 0, 6, 70 * alfa / 255);
    for p in osd_modelo::piezas(que, aj, (ow, oh)) {
        match p {
            Pieza::Caja { x, y, w, h, radios, papel } => {
                let rr = Rect::new(x_de(x), y_de(y), esc(w).max(1), esc(h).max(1));
                l.redondeado_esquinas(rr, radios.map(esc), col(papel));
            }
            Pieza::Glifo { x, y, lado, glifo: g, papel } => glifo(&mut l, x_de(x), y_de(y), esc(lado), g, col(papel)),
            Pieza::Texto { x, y, w, h, texto, tam, papel, centrado } => {
                let tam = ((tam as i64 * escala / u) as u32).max(6);
                let m = medio.medir(&texto, tam);
                let (bx, by, bw, bh) = (x_de(x), y_de(y), esc(w), esc(h));
                let tx = if centrado { bx + (bw - m.ancho) / 2 } else { bx };
                l.recortar(Rect::new(bx, by, bw.max(0), bh.max(0)));
                medio.dibujar(&mut l, tx, by + (bh + m.sube - m.baja) / 2, &texto, tam, col(papel));
                l.soltar_recorte();
            }
        }
    }
}

/// El menú del botón derecho (`DockContextMenu`): la superficie flotante, sus filas de 28 (12 regular), las rayas,
/// y la fila bajo el ratón con la capa de estado; "Cerrar" en el color del error al pasar por encima.
fn pintar_menu(px: &mut [u32], m: &Menu, aj: &ajustes::Dock, t: &Tema, fuente: &mut Fuente) {
    px.fill(0);
    // S50: con piel, un menú como los de las ventanas.
    let t = &t.de_barra();
    let (w, h) = m.tam;
    let mut l = Lienzo::new(px, w, h, w as usize);
    match t.piel {
        Some(p) => p.menu(&mut l, Rect::new(0, 0, w, h)),
        None => l.redondeado(Rect::new(0, 0, w, h), aj.radio, t.contenedor()),
    }
    for (k, o) in m.opciones.iter().enumerate() {
        let f = caja_a_rect(m.filas[k]);
        if *o == Opcion::Raya {
            match t.piel {
                Some(p) => p.raya_menu(&mut l, f),
                None => l.rellenar(f, t.variante_contorno),
            }
            continue;
        }
        let cerrar = matches!(o, Opcion::CerrarVentana | Opcion::CerrarTodas);
        let encima = m.encima == Some(k);
        let tinta = match (encima, t.piel) {
            (true, Some(p)) => {
                p.elegido(&mut l, f, false);
                p.sobre_seleccion
            }
            (true, None) => {
                l.redondeado(f, 12 * 38 / 50, if cerrar { con_opacidad(t.error, 31) } else { con_opacidad(t.sobre_superficie, 20) });
                if cerrar { t.error } else { t.sobre_superficie }
            }
            _ => t.sobre_superficie,
        };
        let ix = f.x + dock_modelo::ESPACIO_S;
        let cy = f.y + f.h / 2;
        match o {
            Opcion::Fijar | Opcion::Quitar => {
                // `keep` / `keep_off`: la chincheta.
                l.redondeado(Rect::new(ix + 4, cy - 6, 8, 7), 2, con_opacidad(tinta, 180));
                l.rellenar(Rect::new(ix + 7, cy + 1, 2, 5), con_opacidad(tinta, 180));
                if *o == Opcion::Quitar {
                    l.trazo(((ix + 1) * 8, (cy - 7) * 8), ((ix + 15) * 8, (cy + 7) * 8), 12, con_opacidad(tinta, 180));
                }
            }
            Opcion::CerrarVentana | Opcion::CerrarTodas => {
                l.trazo(((ix + 3) * 8, (cy - 5) * 8), ((ix + 13) * 8, (cy + 5) * 8), 12, con_opacidad(tinta, 180));
                l.trazo(((ix + 13) * 8, (cy - 5) * 8), ((ix + 3) * 8, (cy + 5) * 8), 12, con_opacidad(tinta, 180));
            }
            _ => {}
        }
        let texto = dock_modelo::texto_opcion(o);
        let tx = if matches!(o, Opcion::Ventana { .. }) { ix } else { ix + 16 + dock_modelo::ESPACIO_XS };
        let derecha = if matches!(o, Opcion::Ventana { .. }) { f.x + f.w - 24 } else { f.x + f.w - dock_modelo::ESPACIO_S };
        let mm = fuente.medir(texto, 12);
        l.recortar(Rect::new(tx, f.y, (derecha - tx).max(0), f.h));
        fuente.dibujar(&mut l, tx, cy + (mm.sube - mm.baja) / 2, texto, 12, tinta);
        l.soltar_recorte();
        if matches!(o, Opcion::Ventana { .. }) {
            // El botón de cerrar de la ventana (20 × 20, a la derecha).
            let bx = f.x + f.w - 4 - 20;
            let by = f.y + (f.h - 20) / 2;
            l.trazo(((bx + 6) * 8, (by + 6) * 8), ((bx + 14) * 8, (by + 14) * 8), 10, t.sobre_variante_superficie);
            l.trazo(((bx + 14) * 8, (by + 6) * 8), ((bx + 6) * 8, (by + 14) * 8), 10, t.sobre_variante_superficie);
        }
    }
}

/// La burbuja (`DTooltip`): en el contenedor más alto en oscuro, texto de 12.
fn pintar_burbuja(px: &mut [u32], b: &Burbuja, t: &Tema, fuente: &mut Fuente, redondez: u32) {
    px.fill(0);
    let (w, h) = (b.caja.w, b.caja.h);
    let mut l = Lienzo::new(px, w, h, w as usize);
    l.redondeado(Rect::new(0, 0, w, h), 4 * redondez as i32 / 50, t.sobre_superficie);
    let m = fuente.medir(&b.texto, 12);
    fuente.dibujar(&mut l, dock_modelo::ESPACIO_M, (h + m.sube - m.baja) / 2, &b.texto, 12, t.superficie);
}

// --- Capas ------------------------------------------------------------------------------------------------------

/// Una región de entrada nueva con `c` (o vacía) para la superficie `sup`.
fn poner_entrada(e: &mut Escritor, region: &mut u32, sup: u32, c: Option<Caja>) {
    *region = if *region < PRIMERA_REGION || *region > 60_000 { PRIMERA_REGION } else { *region + 1 };
    let r = *region;
    e.empezar(COMPOSITOR, wl_compositor::req::CREATE_REGION).uint(r).fin();
    if let Some(c) = c {
        e.empezar(r, wl_region::req::ADD).int(c.x).int(c.y).int(c.w.max(1)).int(c.h.max(1)).fin();
    }
    e.empezar(sup, wl_surface::req::SET_INPUT_REGION).uint(r).fin();
    e.empezar(r, wl_region::req::DESTROY).fin();
}

/// Pide la memoria y el búfer de `tam` en `hoja` (la de antes, si cabe).
fn asegurar_bufer(e: &mut Escritor, hoja: &mut Option<Lamina>, tam_antes: &mut (i32, i32), tam: (i32, i32), va: usize, pool: u32, bufer: u32) -> bool {
    if *tam_antes == tam && hoja.is_some() {
        return true;
    }
    if tam_antes.0 > 0 {
        e.empezar(bufer, wl_buffer::req::DESTROY).fin();
    }
    let bytes = (tam.0 * tam.1 * 4) as usize;
    if hoja.as_ref().is_none_or(|h| h.tamano < bytes) {
        if let Some(h) = hoja.take() {
            h.soltar(e);
        }
        let Some(h) = Lamina::nueva(e, bytes.next_multiple_of(4096), va, pool) else {
            *tam_antes = (0, 0);
            return false;
        };
        *hoja = Some(h);
    }
    e.empezar(pool, wl_shm_pool::req::CREATE_BUFFER).uint(bufer).int(0).int(tam.0).int(tam.1).int(tam.0 * 4).uint(0).fin();
    *tam_antes = tam;
    true
}

fn mostrar(e: &mut Escritor, sup: u32, bufer: u32, w: i32, h: i32) {
    e.empezar(sup, wl_surface::req::ATTACH).uint(bufer).int(0).int(0).fin();
    e.empezar(sup, wl_surface::req::DAMAGE).int(0).int(0).int(w).int(h).fin();
    e.empezar(sup, wl_surface::req::COMMIT).fin();
}

impl Estado {
    /// En qué monitores va el dock ahora (los ya conocidos).
    fn monitores(&self) -> Vec<usize> {
        let listas: Vec<usize> = (0..self.salidas.len()).filter(|&i| self.salidas[i].lista).collect();
        let nombres: Vec<&str> = listas.iter().map(|&i| self.salidas[i].nombre.as_str()).collect();
        ajustes::monitores_del_dock(&self.aj, &nombres).into_iter().map(|k| listas[k]).collect()
    }

    fn pantalla(&self, salida: usize) -> (i32, i32) {
        self.salidas.get(salida).map_or((800, 600), |s| (s.ancho.max(1), s.alto.max(1)))
    }

    /// Lo que tiene el dock en el monitor `salida`: (x, y, ancho, alto). Si aparta las ventanas (zona propia), el
    /// compositor lo pone dentro de lo que dejan las barras de ese monitor; si no, en toda la pantalla.
    fn libre(&self, salida: usize) -> (i32, i32, i32, i32) {
        let (sw, sh) = self.pantalla(salida);
        let aj = &self.aj;
        if !aj.activo || aj.autoocultar || aj.ocultar_con_ventanas {
            return (0, 0, sw, sh);
        }
        let nombre = self.salidas.get(salida).map_or("", |s| s.nombre.as_str());
        let nombres: Vec<&str> = self.salidas.iter().filter(|s| s.lista).map(|s| s.nombre.as_str()).collect();
        let (mut ar, mut ab, mut iz, mut de) = (0, 0, 0, 0);
        for b in self.barras.barras.iter().filter(|b| b.visible && b.en_monitor(nombre, &nombres)) {
            let z = b.zona_exclusiva();
            match b.posicion {
                barra_config::Posicion::Arriba => ar += z,
                barra_config::Posicion::Abajo => ab += z,
                barra_config::Posicion::Izquierda => iz += z,
                barra_config::Posicion::Derecha => de += z,
            }
        }
        (iz, ar, (sw - iz - de).max(1), (sh - ar - ab).max(1))
    }

    /// Rehace la lista de cada dock y su disposición (tras un cambio de ventanas o de ajustes). Crea y quita las capas
    /// que hagan falta.
    fn rehacer(&mut self, c: &mut Cliente) {
        let ahora = dashos::ahora_us();
        let quiero = self.monitores();
        let mut e = Escritor::new();
        // Los que sobran, fuera; si cambió la capa (`useOverlayLayer`), todos, y se hacen otra vez en la nueva.
        let otra_capa = self.capa_hecha != self.aj.capa_encima;
        self.capa_hecha = self.aj.capa_encima;
        let mut k = 0;
        while k < self.muelles.len() {
            if otra_capa || !quiero.contains(&self.muelles[k].salida) {
                let mut m = self.muelles.remove(k);
                e.empezar(m.capa(), zwlr_layer_surface_v1::req::DESTROY).fin();
                e.empezar(m.sup(), wl_surface::req::DESTROY).fin();
                if m.bufer.0 > 0 {
                    e.empezar(m.bufer_id(), wl_buffer::req::DESTROY).fin();
                }
                if let Some(h) = m.hoja.take() {
                    h.soltar(&mut e);
                }
                println!("  [dock] fuera del monitor {}", self.salidas.get(m.salida).map_or("?", |s| s.nombre.as_str()));
                self.menu = None;
            } else {
                k += 1;
            }
        }
        for &s in &quiero {
            if self.muelles.iter().any(|m| m.salida == s) {
                continue;
            }
            let libre = (0..MAX_SALIDAS as u32).find(|n| !self.muelles.iter().any(|m| m.base == BASE_DOCK + 10 * n)).unwrap_or(0);
            let base = BASE_DOCK + 10 * libre;
            let l = self.libre(s);
            let disp = dock_modelo::disponer(&self.aj, &[], false, (l.2, l.3));
            let m = Muelle {
                salida: s,
                base,
                va: VA + ((libre as usize + 1) << 32),
                hoja: None,
                bufer: (0, 0),
                configurado: false,
                items: Vec::new(),
                disp: disp.clone(),
                vista: Vista::nueva(ahora, disp.escondido),
                visto: false,
                encima: None,
                desplegado: false,
                lupa: dock_vivo::Lupa::nueva(),
                rebotes: Vec::new(),
                latidos: Vec::new(),
                arrastre: None,
                indicadores: dock_vivo::Indicadores::default(),
                cuerpo: dock_vivo::muelle_cuerpo(muelle::BASE_MS > 0),
                visto_desde: 0,
            };
            e.empezar(COMPOSITOR, wl_compositor::req::CREATE_SURFACE).uint(m.sup()).fin();
            e.empezar(CAPAS, zwlr_layer_shell_v1::req::GET_LAYER_SURFACE).uint(m.capa()).uint(m.sup()).uint(self.salidas[s].objeto).uint(if self.aj.capa_encima { 3 } else { 2 }).texto(Some("dock")).fin();
            self.muelles.push(m);
        }
        for i in 0..self.muelles.len() {
            let l = self.libre(self.muelles[i].salida);
            let pantalla = (l.2, l.3);
            let m = &mut self.muelles[i];
            // `isolateDisplays`: solo las ventanas de su monitor (el compositor las numera en el orden en que da los
            // monitores, el mismo en que el dock los recibe).
            m.items = dock_modelo::construir(&self.aj, &self.ventanas, self.aj.aislar_monitores.then_some(m.salida as u32));
            m.disp = dock_modelo::disponer(&self.aj, &m.items, m.desplegado, pantalla);
            m.encima = None;
            m.arrastre = None;
            // El cuerpo va a su largo nuevo con el muelle (la primera vez, salta).
            let largo = if self.aj.posicion.vertical() { m.disp.cuerpo.h } else { m.disp.cuerpo.w };
            if m.cuerpo.destino == 0 {
                m.cuerpo.saltar(largo as i64 * muelle::UNO);
            } else {
                m.cuerpo.ir(largo as i64 * muelle::UNO);
            }
            // Lo que se estaba abriendo y ya tiene ventana: otro clic lo trae (o abre otro, si se cierra).
            for it in m.items.iter().filter(|it| it.abierto || !it.ventanas.is_empty()) {
                self.abriendo.abierto(&it.programa);
            }
            // El latido de lo que se abría acaba cuando sale su ventana; su punto ya estaba a la vista: no crece otra vez.
            let mut ya_latia = Vec::new();
            for l in m.latidos.iter_mut().filter(|l| l.hasta.is_none()) {
                if let Some(it) = m.items.iter().find(|it| it.clave == l.clave)
                    && (it.abierto || !it.ventanas.is_empty())
                {
                    l.hasta = Some(ahora);
                    ya_latia.push(l.clave.clone());
                    println!("  [dock] {} ya tiene ventana: deja de latir", it.programa);
                }
            }
            // Los indicadores: el punto de una ventana nueva crece; el del activo se alarga.
            let puntos: Vec<(String, usize, bool)> = m.items.iter().filter(|it| it.con_indicador()).map(|it| (it.clave.clone(), it.puntos().len(), it.activo())).collect();
            m.indicadores.poner(&puntos, ahora, muelle::BASE_MS > 0);
            for p in m.indicadores.puntos.iter_mut().filter(|p| ya_latia.contains(&p.clave)) {
                p.nace.saltar(1000 * muelle::UNO);
            }
            // El rebote de lo que se abrió acaba cuando sale su ventana.
            for r in m.rebotes.iter_mut().filter(|r| r.hasta.is_none()) {
                if let Some(it) = m.items.iter().find(|it| it.clave == r.clave)
                    && (it.abierto || !it.ventanas.is_empty())
                {
                    r.hasta = Some(ahora);
                    println!("  [dock] {} ya tiene ventana: el rebote acaba", it.programa);
                }
            }
            let cp = m.disp.capa;
            e.empezar(m.capa(), zwlr_layer_surface_v1::req::SET_SIZE).uint(if cp.anclas & 12 == 12 { 0 } else { cp.ancho as u32 }).uint(if cp.anclas & 3 == 3 { 0 } else { cp.alto as u32 }).fin();
            e.empezar(m.capa(), zwlr_layer_surface_v1::req::SET_ANCHOR).uint(cp.anclas).fin();
            e.empezar(m.capa(), zwlr_layer_surface_v1::req::SET_EXCLUSIVE_ZONE).int(cp.zona).fin();
            e.empezar(m.capa(), zwlr_layer_surface_v1::req::SET_KEYBOARD_INTERACTIVITY).uint(0).fin();
            if !m.configurado {
                e.empezar(m.sup(), wl_surface::req::COMMIT).fin();
            }
        }
        c.mandar(&e);
        for i in 0..self.muelles.len() {
            self.pintar(c, i, true);
        }
    }

    /// Pinta el dock `i` (si está configurado) y, si `entrada`, pone su región de entrada según se vea o no.
    fn pintar(&mut self, c: &mut Cliente, i: usize, entrada: bool) {
        let ahora = dashos::ahora_us();
        let Some(m) = self.muelles.get(i) else { return };
        if !m.configurado {
            return;
        }
        let tam = (m.disp.capa.ancho, m.disp.capa.alto);
        let mut e = Escritor::new();
        let (va, pool, bufer, sup) = (m.va, m.pool(), m.bufer_id(), m.sup());
        let mut hoja = self.muelles[i].hoja.take();
        let mut antes = self.muelles[i].bufer;
        if !asegurar_bufer(&mut e, &mut hoja, &mut antes, tam, va, pool, bufer) {
            println!("  [dock] sin memoria para el dock");
            c.mandar(&e);
            return;
        }
        if let Some(h) = hoja.as_mut() {
            pintar_dock(h.px((tam.0 * tam.1) as usize), tam.0, tam.1, self, &self.muelles[i], ahora);
        }
        let m = &mut self.muelles[i];
        m.hoja = hoja;
        m.bufer = antes;
        if entrada {
            let ve = m.vista.se_ve(&self.aj, ahora);
            let zona = if ve { m.disp.entrada_vista } else { m.disp.entrada_escondida };
            poner_entrada(&mut e, &mut self.region, sup, Some(zona));
        }
        mostrar(&mut e, sup, bufer, tam.0, tam.1);
        c.mandar(&e);
    }

    /// Dónde está la capa del dock `i` en la pantalla (la coloca el compositor: en el borde de lo que dejan las barras,
    /// centrada a lo largo).
    fn origen(&self, i: usize) -> (i32, i32) {
        let m = &self.muelles[i];
        let (lx, ly, sw, sh) = self.libre(m.salida);
        let cp = m.disp.capa;
        let x = if cp.anclas & 4 != 0 && cp.anclas & 8 == 0 { 0 } else if cp.anclas & 8 != 0 && cp.anclas & 4 == 0 { sw - cp.ancho } else { (sw - cp.ancho) / 2 };
        let y = if cp.anclas & 1 != 0 && cp.anclas & 2 == 0 { 0 } else if cp.anclas & 2 != 0 && cp.anclas & 1 == 0 { sh - cp.alto } else { (sh - cp.alto) / 2 };
        (lx + x, ly + y)
    }

    /// El centro del elemento `k` del dock `i`, en la pantalla.
    fn centro_en_pantalla(&self, i: usize, k: usize) -> (i32, i32) {
        let (x, y) = self.origen(i);
        let c = self.muelles[i].disp.celdas[k];
        (x + c.x + c.w / 2, y + c.y + c.h / 2)
    }
}

// --- El OSD -----------------------------------------------------------------------------------------------------

impl Estado {
    fn ensenar_osd(&mut self, c: &mut Cliente, que: Que) {
        let ahora = dashos::ahora_us();
        let tipo = que.tipo();
        match self.osd.ensenar(que, &self.osd_aj, ahora) {
            osd_modelo::Cambio::Nada => {}
            osd_modelo::Cambio::Nuevo => {
                println!("  [dock] OSD {}: {}", tipo, self.osd.que.as_ref().map(Que::etiqueta).unwrap_or_default());
                self.abrir_capa_osd(c);
            }
            osd_modelo::Cambio::Repintar => self.repintar_osd(c),
        }
    }

    /// El tamaño del OSD de ahora, con la sombra.
    fn tam_osd(&mut self) -> (i32, i32) {
        let Some(q) = self.osd.que.clone() else { return (1, 1) };
        let pantalla = self.pantalla(0);
        // Rama sonido-pro: en el del volumen, lo que mide el nombre de la salida (12, como lo pinta).
        let primero = match &q {
            Que::Volumen { salida, .. } if !salida.is_empty() => self.fuente.medir(salida, 12).ancho,
            _ => self.medio.medir(&q.etiqueta(), 14).ancho,
        };
        let ancho_texto = (primero, self.medio.medir("0", 14).ancho);
        let (w, h) = osd_modelo::medir(&q, &self.osd_aj, pantalla, ancho_texto);
        (w + 2 * osd_modelo::SOMBRA, h + 2 * osd_modelo::SOMBRA)
    }

    fn abrir_capa_osd(&mut self, c: &mut Cliente) {
        self.capa_osd(c);
        if self.osd_listo {
            self.repintar_osd(c);
        }
    }

    /// Crea la capa del OSD (si no estaba) y le pone tamaño, anclas y márgenes.
    fn capa_osd(&mut self, c: &mut Cliente) {
        let tam = self.tam_osd();
        let (ax, ay) = self.osd_aj.posicion.alinear();
        let anclas = match ax {
            -1 => 4,
            1 => 8,
            _ => 0,
        } | match ay {
            -1 => 1,
            1 => 2,
            _ => 0,
        };
        let m = osd_modelo::ESPACIO_M - osd_modelo::SOMBRA;
        let mut e = Escritor::new();
        if !self.osd_existe {
            e.empezar(COMPOSITOR, wl_compositor::req::CREATE_SURFACE).uint(SUP_OSD).fin();
            e.empezar(CAPAS, zwlr_layer_shell_v1::req::GET_LAYER_SURFACE).uint(CAPA_OSD).uint(SUP_OSD).uint(0).uint(3).texto(Some("osd")).fin();
            self.osd_existe = true;
            self.osd_listo = false;
        }
        e.empezar(CAPA_OSD, zwlr_layer_surface_v1::req::SET_SIZE).uint(tam.0 as u32).uint(tam.1 as u32).fin();
        e.empezar(CAPA_OSD, zwlr_layer_surface_v1::req::SET_ANCHOR).uint(anclas).fin();
        e.empezar(CAPA_OSD, zwlr_layer_surface_v1::req::SET_MARGIN).int(m).int(m).int(m).int(m).fin();
        e.empezar(CAPA_OSD, zwlr_layer_surface_v1::req::SET_KEYBOARD_INTERACTIVITY).uint(0).fin();
        // Sin entrada: no tapa clics (los de nivel en DMS se pueden tocar; aquí, aún no).
        poner_entrada(&mut e, &mut self.region, SUP_OSD, None);
        if !self.osd_listo {
            e.empezar(SUP_OSD, wl_surface::req::COMMIT).fin();
        }
        c.mandar(&e);
    }

    fn repintar_osd(&mut self, c: &mut Cliente) {
        if !self.osd_listo {
            return;
        }
        let Some(q) = self.osd.que.clone() else { return };
        let tam = self.tam_osd();
        if tam != self.osd_tam && self.osd_tam.0 > 0 {
            // Otro tamaño (otro tipo de OSD): la capa se ajusta; el búfer nuevo va en el mismo commit.
            self.capa_osd(c);
        }
        let mut e = Escritor::new();
        let mut hoja = self.osd_hoja.take();
        let mut antes = self.osd_tam;
        if !asegurar_bufer(&mut e, &mut hoja, &mut antes, tam, VA_OSD, POOL_OSD, BUFER_OSD) {
            println!("  [dock] sin memoria para el OSD");
            c.mandar(&e);
            return;
        }
        let tr = self.osd.transformacion(dashos::ahora_us());
        if let Some(h) = hoja.as_mut() {
            pintar_osd(h.px((tam.0 * tam.1) as usize), tam.0, tam.1, &q, &self.osd_aj, &self.tema, tr, &mut self.medio);
        }
        self.osd_hoja = hoja;
        self.osd_tam = antes;
        mostrar(&mut e, SUP_OSD, BUFER_OSD, tam.0, tam.1);
        c.mandar(&e);
    }

    fn cerrar_osd(&mut self, c: &mut Cliente) {
        let mut e = Escritor::new();
        e.empezar(CAPA_OSD, zwlr_layer_surface_v1::req::DESTROY).fin();
        e.empezar(SUP_OSD, wl_surface::req::DESTROY).fin();
        if self.osd_tam.0 > 0 {
            e.empezar(BUFER_OSD, wl_buffer::req::DESTROY).fin();
        }
        if let Some(h) = self.osd_hoja.take() {
            h.soltar(&mut e);
        }
        c.mandar(&e);
        self.osd_existe = false;
        self.osd_listo = false;
        self.osd_tam = (0, 0);
    }
}

// --- El menú y la burbuja ---------------------------------------------------------------------------------------

impl Estado {
    fn abrir_menu(&mut self, c: &mut Cliente, i: usize, k: usize) {
        self.cerrar_menu(c);
        let it = self.muelles[i].items[k].clone();
        let opciones = dock_modelo::opciones(&it, &self.ventanas);
        if opciones.is_empty() {
            return;
        }
        let ancho_texto = opciones.iter().map(|o| self.fuente.medir(dock_modelo::texto_opcion(o), 12).ancho + if matches!(o, Opcion::Ventana { .. }) { 24 } else { 0 }).max().unwrap_or(0);
        let (w, h, filas) = dock_modelo::medir_menu(&opciones, ancho_texto);
        let pantalla = self.pantalla(self.muelles[i].salida);
        let (x, y) = dock_modelo::sitio_menu(&self.aj, self.centro_en_pantalla(i, k), (w, h), pantalla);
        let mut e = Escritor::new();
        e.empezar(COMPOSITOR, wl_compositor::req::CREATE_SURFACE).uint(SUP_MENU).fin();
        e.empezar(CAPAS, zwlr_layer_shell_v1::req::GET_LAYER_SURFACE).uint(CAPA_MENU).uint(SUP_MENU).uint(self.salidas[self.muelles[i].salida].objeto).uint(3).texto(Some("dock-menu")).fin();
        e.empezar(CAPA_MENU, zwlr_layer_surface_v1::req::SET_SIZE).uint(w as u32).uint(h as u32).fin();
        e.empezar(CAPA_MENU, zwlr_layer_surface_v1::req::SET_ANCHOR).uint(1 | 4).fin();
        e.empezar(CAPA_MENU, zwlr_layer_surface_v1::req::SET_MARGIN).int(y).int(0).int(0).int(x).fin();
        e.empezar(CAPA_MENU, zwlr_layer_surface_v1::req::SET_EXCLUSIVE_ZONE).int(-1).fin();
        e.empezar(CAPA_MENU, zwlr_layer_surface_v1::req::SET_KEYBOARD_INTERACTIVITY).uint(1).fin();
        e.empezar(SUP_MENU, wl_surface::req::COMMIT).fin();
        c.mandar(&e);
        let nombres: Vec<&str> = opciones.iter().map(dock_modelo::texto_opcion).filter(|t| !t.is_empty()).collect();
        // Dónde queda "Fijar" o "Quitar" en la pantalla (para las pruebas).
        let fijar = opciones.iter().position(|o| matches!(o, Opcion::Fijar | Opcion::Quitar)).map(|f| (x + filas[f].x + filas[f].w / 2, y + filas[f].y + filas[f].h / 2));
        println!(
            "  [dock] menú de {} en ({}, {}): {}{}",
            if it.programa.is_empty() { "?" } else { &it.programa },
            x,
            y,
            nombres.join(" · "),
            fijar.map_or(String::new(), |(fx, fy)| alloc::format!("; fijar en ({}, {})", fx, fy))
        );
        self.menu = Some(Menu { muelle: i, programa: it.programa.clone(), elemento: it, opciones, filas, tam: (w, h), encima: None, hoja: None, listo: false, aparece: muelle::Tramo::quieto(255 * muelle::UNO) });
        let aj = self.aj.clone();
        self.muelles[i].vista.poner_menu(true, &aj, dashos::ahora_us());
        self.cerrar_burbuja(c);
    }

    fn repintar_menu(&mut self, c: &mut Cliente) {
        let Some(m) = self.menu.as_mut() else { return };
        if !m.listo {
            return;
        }
        let mut e = Escritor::new();
        let mut hoja = m.hoja.take();
        let mut antes = (0, 0);
        if hoja.is_some() {
            antes = m.tam;
        }
        if !asegurar_bufer(&mut e, &mut hoja, &mut antes, m.tam, VA_MENU, POOL_MENU, BUFER_MENU) {
            c.mandar(&e);
            return;
        }
        if let Some(h) = hoja.as_mut() {
            let px = h.px((m.tam.0 * m.tam.1) as usize);
            pintar_menu(px, m, &self.aj, &self.tema, &mut self.fuente);
            atenuar(px, (m.aparece.valor(dashos::ahora_us()) / muelle::UNO).clamp(0, 255) as u32);
        }
        m.hoja = hoja;
        mostrar(&mut e, SUP_MENU, BUFER_MENU, m.tam.0, m.tam.1);
        c.mandar(&e);
    }

    fn cerrar_menu(&mut self, c: &mut Cliente) {
        let Some(mut m) = self.menu.take() else { return };
        let mut e = Escritor::new();
        e.empezar(CAPA_MENU, zwlr_layer_surface_v1::req::DESTROY).fin();
        e.empezar(SUP_MENU, wl_surface::req::DESTROY).fin();
        if let Some(h) = m.hoja.take() {
            e.empezar(BUFER_MENU, wl_buffer::req::DESTROY).fin();
            h.soltar(&mut e);
        }
        c.mandar(&e);
        let aj = self.aj.clone();
        if let Some(d) = self.muelles.get_mut(m.muelle) {
            d.vista.poner_menu(false, &aj, dashos::ahora_us());
        }
        println!("  [dock] menú cerrado");
    }

    fn abrir_burbuja(&mut self, c: &mut Cliente, i: usize, k: usize) {
        self.cerrar_burbuja(c);
        let it = &self.muelles[i].items[k];
        let texto = match it.tipo {
            Tipo::Lanzador => String::from(tr(1, "Programs")),
            Tipo::Separador => return,
            Tipo::Desbordado => trf(2, "{} more", &[&it.cuantos]),
            _ => String::from(dock_modelo::nombre_visible(&it.programa)),
        };
        let m = self.fuente.medir(&texto, 12);
        // Desde el borde de lo que dejan las barras (donde está el dock), y a la pantalla.
        let (lx, ly, lw, lh) = self.libre(self.muelles[i].salida);
        let (cx, cy) = self.centro_en_pantalla(i, k);
        let mut caja = dock_modelo::sitio_burbuja(&self.aj, (cx - lx, cy - ly), self.aj.grosor(), (m.ancho, m.sube + m.baja), (lw, lh));
        (caja.x, caja.y) = (caja.x + lx, caja.y + ly);
        let mut e = Escritor::new();
        e.empezar(COMPOSITOR, wl_compositor::req::CREATE_SURFACE).uint(SUP_BURBUJA).fin();
        e.empezar(CAPAS, zwlr_layer_shell_v1::req::GET_LAYER_SURFACE).uint(CAPA_BURBUJA).uint(SUP_BURBUJA).uint(self.salidas[self.muelles[i].salida].objeto).uint(3).texto(Some("dock-burbuja")).fin();
        e.empezar(CAPA_BURBUJA, zwlr_layer_surface_v1::req::SET_SIZE).uint(caja.w as u32).uint(caja.h as u32).fin();
        e.empezar(CAPA_BURBUJA, zwlr_layer_surface_v1::req::SET_ANCHOR).uint(1 | 4).fin();
        e.empezar(CAPA_BURBUJA, zwlr_layer_surface_v1::req::SET_MARGIN).int(caja.y).int(0).int(0).int(caja.x).fin();
        e.empezar(CAPA_BURBUJA, zwlr_layer_surface_v1::req::SET_EXCLUSIVE_ZONE).int(-1).fin();
        poner_entrada(&mut e, &mut self.region, SUP_BURBUJA, None);
        e.empezar(SUP_BURBUJA, wl_surface::req::COMMIT).fin();
        c.mandar(&e);
        self.burbuja = Some(Burbuja { texto, caja, hoja: None, listo: false });
    }

    fn repintar_burbuja(&mut self, c: &mut Cliente) {
        let Some(b) = self.burbuja.as_mut() else { return };
        if !b.listo {
            return;
        }
        let tam = (b.caja.w, b.caja.h);
        let mut e = Escritor::new();
        let mut hoja = b.hoja.take();
        let mut antes = if hoja.is_some() { tam } else { (0, 0) };
        if !asegurar_bufer(&mut e, &mut hoja, &mut antes, tam, VA_BURBUJA, POOL_BURBUJA, BUFER_BURBUJA) {
            c.mandar(&e);
            return;
        }
        if let Some(h) = hoja.as_mut() {
            pintar_burbuja(h.px((tam.0 * tam.1) as usize), b, &self.tema, &mut self.fuente, self.osd_aj.redondez);
        }
        b.hoja = hoja;
        mostrar(&mut e, SUP_BURBUJA, BUFER_BURBUJA, tam.0, tam.1);
        c.mandar(&e);
    }

    fn cerrar_burbuja(&mut self, c: &mut Cliente) {
        self.burbuja_en = None;
        let Some(mut b) = self.burbuja.take() else { return };
        let mut e = Escritor::new();
        e.empezar(CAPA_BURBUJA, zwlr_layer_surface_v1::req::DESTROY).fin();
        e.empezar(SUP_BURBUJA, wl_surface::req::DESTROY).fin();
        if let Some(h) = b.hoja.take() {
            e.empezar(BUFER_BURBUJA, wl_buffer::req::DESTROY).fin();
            h.soltar(&mut e);
        }
        c.mandar(&e);
    }
}

// --- Lo que hace un clic ----------------------------------------------------------------------------------------

impl Estado {
    fn activar(&self, c: &mut Cliente, id: u32) {
        let mut e = Escritor::new();
        e.empezar(DOCK, dashos_dock_v1::req::ACTIVAR).uint(id).fin();
        c.mandar(&e);
    }

    fn cerrar_ventana(&self, c: &mut Cliente, id: u32) {
        let mut e = Escritor::new();
        e.empezar(DOCK, dashos_dock_v1::req::CERRAR).uint(id).fin();
        c.mandar(&e);
        println!("  [dock] pide cerrar la ventana {}", id);
    }

    fn abrir_programa(&self, c: &mut Cliente, programa: &str) {
        if let Some(id) = programa.strip_prefix(ajustes::PREFIJO_LINUX) {
            let estado = lanzar_caja(c, s::LANZAR_LINUX, id);
            println!("  [dock] pide a la caja Linux {}: {}", id, estado);
            return;
        }
        if let Some(ruta) = programa.strip_prefix(ajustes::PREFIJO_AMIGA) {
            let estado = lanzar_caja(c, s::LANZAR_AMIGA, ruta);
            println!("  [dock] pide a la caja Amiga {}: {}", ruta, estado);
            return;
        }
        let (estado, pid) = lanzar(c, programa);
        println!("  [dock] lanza Programs/{}: {} (proceso {})", programa, estado, pid);
    }

    /// Rama dock-discos: lo que se ve mientras se abre un programa desde el dock (`al_abrir`, no está en DMS): de serie,
    /// su punto de abierto late hasta que sale la ventana (como GNOME y Windows 11); o el icono bota (macOS); o nada.
    fn al_abrir(&mut self, i: usize, it: &Elemento) {
        let m = &mut self.muelles[i];
        m.rebotes.retain(|r| r.clave != it.clave);
        m.latidos.retain(|l| l.clave != it.clave);
        match dock_vivo::al_abrir(&self.aj, &it.clave, dashos::ahora_us(), muelle::BASE_MS > 0) {
            dock_vivo::AlAbrirVivo::Latido(l) => {
                m.latidos.push(l);
                println!("  [dock] {} late hasta que abra su ventana", it.programa);
            }
            dock_vivo::AlAbrirVivo::Rebote(r) => {
                m.rebotes.push(r);
                println!("  [dock] {} rebota hasta que abra su ventana", it.programa);
            }
            dock_vivo::AlAbrirVivo::Nada => {}
        }
    }

    /// Abre lo de `it` con su latido, salvo que ya se esté abriendo (sin ventana aún): un clic más no lo lanza otra vez.
    fn abrir_una_vez(&mut self, c: &mut Cliente, i: usize, it: &Elemento) {
        if self.abriendo.ya_se_abre(&it.programa, dashos::ahora_us()) {
            println!("  [dock] {} ya se está abriendo: no se lanza otra vez", it.programa);
            return;
        }
        self.abrir_programa(c, &it.programa);
        self.al_abrir(i, it);
    }

    /// `handleLeftClick`.
    fn clic(&mut self, c: &mut Cliente, i: usize, k: usize) {
        let it = self.muelles[i].items[k].clone();
        match it.tipo {
            Tipo::Lanzador => {
                let mut e = Escritor::new();
                e.empezar(DOCK, dashos_dock_v1::req::LANZADOR).fin();
                c.mandar(&e);
                println!("  [dock] pide el lanzador");
            }
            Tipo::Fijado => self.abrir_una_vez(c, i, &it),
            Tipo::Ventana => {
                if let Some((id, _)) = it.ventanas.first() {
                    println!("  [dock] trae la ventana {} ({})", id, it.programa);
                    self.activar(c, *id);
                }
            }
            Tipo::Grupo => match it.ventanas.len() {
                0 => self.abrir_una_vez(c, i, &it),
                1 => {
                    println!("  [dock] trae la ventana {} ({})", it.ventanas[0].0, it.programa);
                    self.activar(c, it.ventanas[0].0);
                }
                n => {
                    // `cycleGroupedToplevels`: la siguiente a la que tiene el teclado.
                    let ahora = it.ventanas.iter().position(|v| v.1).map_or(0, |p| (p + 1) % n);
                    println!("  [dock] pasa a la ventana {} de {} ({})", ahora + 1, n, it.programa);
                    self.activar(c, it.ventanas[ahora].0);
                }
            },
            Tipo::Desbordado => {
                let m = &mut self.muelles[i];
                m.desplegado = !m.desplegado;
                println!("  [dock] desbordado {}", if m.desplegado { "abierto" } else { "cerrado" });
                self.rehacer(c);
            }
            Tipo::Separador => {}
        }
    }

    /// El botón del centro (`middleClickAction`): cerrar (la activa del grupo, o la primera) o abrir otra.
    fn clic_central(&mut self, c: &mut Cliente, i: usize, k: usize) {
        let it = self.muelles[i].items[k].clone();
        if !it.fijable() {
            return;
        }
        if self.aj.clic_central == ajustes::ClicCentral::Abrir || it.ventanas.is_empty() {
            self.abrir_programa(c, &it.programa);
            return;
        }
        let id = it.ventanas.iter().find(|v| v.1).unwrap_or(&it.ventanas[0]).0;
        self.cerrar_ventana(c, id);
    }

    fn elegir_menu(&mut self, c: &mut Cliente, fila: usize, x: i32) {
        let Some(m) = self.menu.as_ref() else { return };
        let Some(o) = m.opciones.get(fila).cloned() else { return };
        let (programa, it, f) = (m.programa.clone(), m.elemento.clone(), m.filas[fila]);
        match o {
            Opcion::Raya => return,
            Opcion::Ventana { id, .. } => {
                if x >= f.x + f.w - 24 {
                    self.cerrar_ventana(c, id);
                } else {
                    println!("  [dock] trae la ventana {} ({}) desde el menú", id, programa);
                    self.activar(c, id);
                }
            }
            Opcion::Fijar | Opcion::Quitar => {
                let fijar = o == Opcion::Fijar;
                let r = cambiar_fijado(&mut self.aj, &programa, fijar);
                println!("  [dock] {} {}: {}", if fijar { "fija" } else { "quita" }, programa, r);
                self.cerrar_menu(c);
                self.rehacer(c);
                return;
            }
            Opcion::CerrarVentana | Opcion::CerrarTodas => {
                for (id, _) in &it.ventanas {
                    self.cerrar_ventana(c, *id);
                }
            }
        }
        self.cerrar_menu(c);
    }
}

fn texto_arg(cuerpo: &[u8], m: &wayland::Message, i: usize) -> String {
    match leer_args(m, cuerpo, &mut core::iter::empty()).ok().as_deref() {
        Some(v) => match v.get(i) {
            Some(Valor::Str(Some(t))) => t.chars().filter(|c| !c.is_control()).collect(),
            _ => String::new(),
        },
        None => String::new(),
    }
}

/// Rama sonido-pro: la memoria del estado del sonido.
/// Rama sonido-pro: lejos de lo demás del programa (la barra tiene el Dash en VA + 10 << 32, y el estado del sonido
/// estuvo ahí: al cerrar el Dash, su memoria se quitaba y la barra caía al leer el estado).
const VA_SONIDO: usize = 0x68_0000_0000;

/// El nombre de la salida del sistema, del estado del sonido (vacío si no se sabe).
fn salida_de_sonido(w: &mut [u32]) -> String {
    for _ in 0..4 {
        for (i, x) in w.iter_mut().enumerate() {
            *x = unsafe { core::ptr::read_volatile((VA_SONIDO + 4 * i) as *const u32) };
        }
        if let Some(e) = sonido_estado::leer(w) {
            return e.nodo(e.defecto).map(|n| n.nombre.clone()).unwrap_or_default();
        }
    }
    String::new()
}

fn principal() -> u64 {
    dashos::monton::con_nombre(&"dock");
    let tabla = dashos::llaves::Tabla::leer();
    if let Some(l) = tabla.buscar("sesiones") {
        LLAVE_SESIONES.store(l, core::sync::atomic::Ordering::Relaxed);
    }
    if let Some(l) = tabla.buscar("archivos") {
        LLAVE_ARCHIVOS.store(l, core::sync::atomic::Ordering::Relaxed);
    }
    // Rama sonido-pro: el estado del servicio de sonido, para decir en el OSD del volumen por dónde suena. El extremo
    // para despertarle no se usa (el servicio solo despierta al mezclador): se da uno de un canal que se cierra.
    let sonido_visto = tabla.buscar("sonido").is_some_and(|l| {
        let m = dashos::memoria_crear(dashos::protocolo::sonido::TAM_ESTADO);
        let (lectura, extremo) = dashos::canal_crear();
        dashos::cerrar(lectura);
        let ok = (m as i32) > 0 && dashos::memoria_proyectar(m, VA_SONIDO, true) == 0;
        let copia = if ok { dashos::llave_duplicar(m, dashos::LEER | dashos::ESCRIBIR | dashos::TRANSFERIR, 0) } else { -1 };
        ok && copia > 0 && dashos::canal_pedir(l, &dashos::protocolo::sonido::SUSCRIBIR.to_le_bytes(), &[copia as u32, extremo]) == 0
    });
    let mut sonido_palabras = alloc::vec![0u32; if sonido_visto { dashos::protocolo::sonido::TAM_ESTADO / 4 } else { 0 }];
    let Some((mut c, puerta)) = Cliente::conectar_con_puerta(MARCA_TIMBRE) else {
        println!("  [dock] sin compositor");
        return 1;
    };
    let Some(globales) = c.globales() else { return 2 };
    let global = |n: &str| globales.iter().find(|g| g.1 == n).map(|g| g.0);
    let (Some(gc), Some(gs), Some(ga), Some(gl), Some(gt)) = (global("wl_compositor"), global("wl_shm"), global("wl_seat"), global("zwlr_layer_shell_v1"), global("dashos_tema_v1")) else {
        println!("  [dock] el compositor no le da capas o tema");
        return 3;
    };
    let Some(gd) = global("dashos_dock_v1") else {
        println!("  [dock] el compositor no le da las ventanas (dashos_dock_v1)");
        return 3;
    };
    let mut e = Escritor::new();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gc).texto(Some("wl_compositor")).uint(6).uint(COMPOSITOR).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gs).texto(Some("wl_shm")).uint(1).uint(SHM).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(ga).texto(Some("wl_seat")).uint(7).uint(ASIENTO).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gl).texto(Some("zwlr_layer_shell_v1")).uint(4).uint(CAPAS).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gt).texto(Some("dashos_tema_v1")).uint(2).uint(TEMA).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gd).texto(Some("dashos_dock_v1")).uint(1).uint(DOCK).fin();
    let mut salidas: Vec<Salida> = Vec::new();
    for (k, g) in globales.iter().filter(|g| g.1 == "wl_output").take(MAX_SALIDAS).enumerate() {
        let objeto = SALIDAS + k as u32;
        e.empezar(REGISTRO, wl_registry::req::BIND).uint(g.0).texto(Some("wl_output")).uint(g.2.min(4)).uint(objeto).fin();
        salidas.push(Salida { objeto, ..Default::default() });
    }
    e.empezar(ASIENTO, wl_seat::req::GET_POINTER).uint(PUNTERO).fin();
    e.empezar(ASIENTO, wl_seat::req::GET_KEYBOARD).uint(TECLADO).fin();
    c.mandar(&e);

    let (aj, osd_aj, dicho) = leer_ajustes();
    for d in &dicho {
        println!("  [dock] {}", d);
    }
    println!(
        "  [dock] ajustes: {}, iconos de {}, {}{}, {} fijados; OSD {}",
        match aj.posicion {
            ajustes::Borde::Abajo => "abajo",
            ajustes::Borde::Arriba => "arriba",
            ajustes::Borde::Izquierda => "a la izquierda",
            ajustes::Borde::Derecha => "a la derecha",
        },
        aj.iconos,
        if aj.autoocultar { "se esconde solo" } else { "fijo" },
        if aj.agrupar { ", agrupado" } else { "" },
        aj.fijados.len(),
        osd_aj.posicion.nombre()
    );
    let mut est = Estado {
        barras: leer_barras(),
        tema: Tema::OSCURO,
        aj,
        osd_aj,
        ventanas: Vec::new(),
        tanda: None,
        espacio: 1,
        volumen: None,
        salidas,
        muelles: Vec::new(),
        capa_hecha: false,
        menu: None,
        abriendo: dock_vivo::Abriendo::default(),
        burbuja: None,
        burbuja_en: None,
        osd: osd_modelo::Estado::default(),
        osd_hoja: None,
        osd_tam: (0, 0),
        osd_listo: false,
        osd_existe: false,
        region: 0,
        ultimo_cuadro: dashos::ahora_us(),
        fuente: Fuente::regular(),
        medio: Fuente::medium(),
        letra: core::cell::RefCell::new(Fuente::medium()),
        letra_rotulo: core::cell::RefCell::new(Fuente::regular()),
        iconos: Default::default(),
        pulsado: None,
        iconos_amiga: core::cell::RefCell::new(alloc::collections::BTreeMap::new()),
    };
    let mut vigila = Vigila { ids: [0; VIGILA.len()], temporizador: 0 };
    vigila.armar(puerta);
    // S27, la imagen de las pruebas: la prueba hostil de los ajustes, al entrar alguien o, si nadie entra, a los 2 min
    // (lo ajeno se niega antes de mirar si hay sesión). No al arrancar: sus negativas van al registro común, en el
    // disco, mientras otras pruebas del arranque sujetan el disco (A15).
    let mut hostil_hasta = tabla.buscar("dock-prueba").map(|_| dashos::ahora_us() + 120_000_000);
    // Dónde está el puntero.
    let (mut sobre, mut px, mut py) = (0u32, 0i32, 0i32);
    let mut cpu = cpu_propia::CpuPropia::new("dock");
    let mut lista_dicha = false;
    // S53, fase 3: los textos (el menú, la burbuja, el OSD) en el idioma de quien está delante; se mira cada tanto. Lo
    // que ya se ve se queda: lo siguiente que se abra sale en el nuevo.
    let delante = catalogo_delante::Delante::nuevo();
    delante.poner(SESIONES(), VA_CATALOGO, CATALOGO, &TEXTOS);
    let mut proximo_idioma = dashos::ahora_us() + CADA_IDIOMA_US;
    loop {
        let ahora = dashos::ahora_us();
        if ahora >= proximo_idioma {
            proximo_idioma = ahora + CADA_IDIOMA_US;
            delante.poner(SESIONES(), VA_CATALOGO, CATALOGO, &TEXTOS);
        }
        // Hacia dónde va cada dock (visto o escondido): así lo que acaba de pasar (el ratón) se mueve ya.
        for m in est.muelles.iter_mut() {
            m.vista.apuntar(&est.aj, &m.disp, ahora);
        }
        // El plazo: un cuadro si algo se mueve; si no, lo siguiente que toque.
        let mut plazo = 1_000_000u64;
        let animando = est.muelles.iter().any(|m| m.vista.desliz.en_marcha || m.vista.saltando(ahora) || m.vista.se_ve(&est.aj, ahora) != m.visto || vivo(m, ahora))
            || est.osd.escala.en_marcha
            || est.osd.que.as_ref().is_some_and(|_| !est.osd.opacidad.acabado(ahora))
            || est.menu.as_ref().is_some_and(|m| m.listo && !m.aparece.acabado(ahora));
        if animando {
            plazo = CUADRO_US;
        }
        cpu.vuelta(animando);
        for m in &est.muelles {
            // Solo una gracia que no ha pasado: una pasada se queda apuntada (no se borra) y daba un plazo de 1 µs, que
            // tenía al dock despierto sin parar (6 s de CPU cada 10 en QEMU).
            if let Some(h) = m.vista.gracia_hasta.filter(|&h| h > ahora) {
                plazo = plazo.min(h - ahora);
            }
            if ahora < m.vista.arranque_us {
                plazo = plazo.min(m.vista.arranque_us - ahora);
            }
        }
        if let Some((_, _, t)) = est.burbuja_en {
            plazo = plazo.min(t.saturating_sub(ahora).max(1));
        }
        if let Some(p) = est.osd.proximo_us(ahora) {
            plazo = plazo.min(p.max(1));
        }
        if let Some(h) = hostil_hasta {
            if ahora >= h || vigila.ids[0] != 0 {
                hostil_hasta = None;
                prueba_hostil_ajustes();
            } else {
                plazo = plazo.min(h - ahora);
            }
        }
        let ev = match c.evento_plazo(plazo) {
            Err(()) => {
                println!("  [dock] se cortó la conexión con el compositor");
                return 5;
            }
            Ok(ev) => ev,
        };
        // El tiempo: animaciones, autoocultar, la burbuja y el OSD.
        let ahora = dashos::ahora_us();
        let paso = ahora.saturating_sub(est.ultimo_cuadro);
        est.ultimo_cuadro = ahora;
        for i in 0..est.muelles.len() {
            let aj = est.aj.clone();
            let m = &mut est.muelles[i];
            let ve = m.vista.apuntar(&aj, &m.disp, ahora);
            let antes = m.vista.desliz.entero();
            let saltos_antes = m.vista.saltos.len();
            // Un salto que se movía en el cuadro de antes (también si acabó entre medias: falta pintarlo donde quedó).
            let saltaba = m.vista.saltando(ahora.saturating_sub(paso));
            // Rama dock-discos: lo que se movía en el cuadro de antes también se pinta donde quedó.
            let vivia = vivo(m, ahora.saturating_sub(paso));
            m.vista.avanzar(ahora, paso, aj.iconos);
            m.cuerpo.avanzar(paso);
            m.indicadores.avanzar(paso);
            m.rebotes.retain(|r| !r.acabado(ahora.saturating_sub(paso)));
            let antes_latidos = m.latidos.len();
            m.latidos.retain(|l| !l.acabado(ahora.saturating_sub(paso)) || l.hasta.is_some());
            if m.latidos.len() < antes_latidos {
                println!("  [dock] deja de latir: no abrió ventana en {} s", dock_vivo::MAX_LATIDO_US / 1_000_000);
            }
            m.latidos.retain(|l| !l.acabado(ahora.saturating_sub(paso)));
            let cambia_vista = ve != m.visto;
            if cambia_vista {
                m.visto = ve;
                if ve {
                    m.visto_desde = ahora;
                }
            }
            // tecla-pegada: solo si algo se movió. Antes, con cualquier salto en la lista (un icono arriba, quieto, con
            // el ratón encima o tras esconderse), se repintaba a cada vuelta; y cada commit trae un aviso del
            // compositor que despierta otra vuelta: unos 500 commits por segundo, el compositor al 95 % solo con eso.
            let repintar = cambia_vista
                || m.vista.desliz.entero() != antes
                || saltaba
                || m.vista.saltando(ahora)
                || m.vista.saltos.len() != saltos_antes
                || vivia
                || vivo(m, ahora);
            if cambia_vista {
                if ve {
                    // Dónde queda cada cosa (para las pruebas: el guion pulsa ahí).
                    let n = est.muelles[i].items.len().min(8);
                    let sitios: Vec<String> = (0..n)
                        .filter(|&k| est.muelles[i].items[k].tipo != Tipo::Separador)
                        .map(|k| {
                            let it = &est.muelles[i].items[k];
                            let (x, y) = est.centro_en_pantalla(i, k);
                            let nombre = if it.tipo == Tipo::Lanzador { "lanzador" } else if it.tipo == Tipo::Desbordado { "más" } else { dock_modelo::nombre_visible(&it.programa) };
                            alloc::format!("{} en ({}, {})", nombre, x, y)
                        })
                        .collect();
                    println!("  [dock] se ve: {}", sitios.join(", "));
                } else {
                    println!("  [dock] se esconde");
                    // Escondido, ningún icono está bajo el ratón: el que estaba arriba baja (si no, al volver a
                    // salir lo haría subido, sin el ratón encima).
                    let m = &mut est.muelles[i];
                    if m.encima.take().is_some() {
                        m.vista.encima_de(None, aj.iconos, ahora, muelle::BASE_MS > 0);
                    }
                }
            }
            if repintar {
                est.pintar(&mut c, i, cambia_vista);
            }
        }
        if let Some((i, k, t)) = est.burbuja_en
            && ahora >= t
        {
            est.burbuja_en = None;
            if est.muelles.get(i).is_some_and(|m| m.encima == Some(k) && m.visto) && est.menu.is_none() {
                est.abrir_burbuja(&mut c, i, k);
            }
        }
        if let Some(m) = est.menu.as_ref()
            && m.listo
            && !m.aparece.acabado(ahora.saturating_sub(paso))
        {
            est.repintar_menu(&mut c);
        }
        let juntadas = est.osd.juntadas;
        let (anima_osd, cerrar_osd) = est.osd.avanzar(ahora, paso);
        if cerrar_osd {
            println!("  [dock] OSD cerrado: juntó {}", juntadas);
            est.cerrar_osd(&mut c);
        } else if anima_osd {
            est.repintar_osd(&mut c);
        }
        // La vigilancia de `ENV:`: avisos o el temporizador de reintentar.
        if c.timbres > 0 {
            c.timbres = 0;
            let hubo = vigila.avisos();
            let antes = vigila.ids;
            vigila.armar(puerta);
            // Alguien entra (hay `ENV:` por primera vez): se abre su escritorio y el dock se ve 5 s, como al arrancar
            // (lo de arrancar pasa detrás de la pantalla de entrada).
            if antes == [0; VIGILA.len()] && vigila.ids != [0; VIGILA.len()] {
                let ahora = dashos::ahora_us();
                for m in &mut est.muelles {
                    m.vista.ensenar(ahora);
                }
                println!("  [dock] entra alguien: se ve 5 s");
            }
            if hubo || antes != vigila.ids {
                let (aj, osd_aj, dicho) = leer_ajustes();
                for d in &dicho {
                    println!("  [dock] {}", d);
                }
                let forma = relieves(&est.tema);
                let (aj, barras) = (aj.del_tema(forma), leer_barras().del_tema(forma.is_some()));
                if barras != est.barras && aj == est.aj && osd_aj == est.osd_aj {
                    // Solo las barras: el dock va a lo que dejan ahora.
                    est.barras = barras;
                    est.cerrar_menu(&mut c);
                    est.cerrar_burbuja(&mut c);
                    est.rehacer(&mut c);
                } else if aj != est.aj || osd_aj != est.osd_aj {
                    println!("  [dock] ajustes en marcha: iconos de {}, {}, {} fijados; OSD {}", aj.iconos, if aj.autoocultar { "se esconde solo" } else { "fijo" }, aj.fijados.len(), osd_aj.posicion.nombre());
                    est.barras = barras;
                    est.aj = aj;
                    est.osd_aj = osd_aj;
                    est.cerrar_menu(&mut c);
                    est.cerrar_burbuja(&mut c);
                    est.rehacer(&mut c);
                }
            }
        }
        let Some((o, orden, cuerpo)) = ev else { continue };
        let palabra = |i: usize| cuerpo.get(4 * i..4 * i + 4).map_or(0, |p| u32::from_le_bytes(p.try_into().unwrap()));
        match (o, orden) {
            (TEMA, dashos_tema_v1::ev::ESQUEMA) => {
                kit::tema::recordar_evento_esquema(&cuerpo);
            }
            (TEMA, dashos_tema_v1::ev::TEMA) => {
                let antes = relieves(&est.tema);
                est.tema = Tema::del_sistema(palabra(0) | 0xff00_0000, palabra(1) != 0);
                // S50: un tema de relieves también manda en la forma del dock (y de la barra, que le deja el sitio).
                let forma = relieves(&est.tema);
                if forma != antes {
                    est.aj = leer_ajustes().0.del_tema(forma);
                    est.barras = leer_barras().del_tema(forma.is_some());
                    est.cerrar_menu(&mut c);
                    est.cerrar_burbuja(&mut c);
                    est.rehacer(&mut c);
                }
                for i in 0..est.muelles.len() {
                    est.pintar(&mut c, i, false);
                }
                est.repintar_osd(&mut c);
                est.repintar_menu(&mut c);
                est.repintar_burbuja(&mut c);
            }
            (o, wl_output::ev::MODE) if (SALIDAS..SALIDAS + MAX_SALIDAS as u32).contains(&o) => {
                if let Some(s) = est.salidas.get_mut((o - SALIDAS) as usize) {
                    s.ancho = palabra(1) as i32;
                    s.alto = palabra(2) as i32;
                }
            }
            (o, wl_output::ev::NAME) if (SALIDAS..SALIDAS + MAX_SALIDAS as u32).contains(&o) => {
                let n = texto_arg(&cuerpo, &tablas::WL_OUTPUT.events[wl_output::ev::NAME as usize], 0);
                if let Some(s) = est.salidas.get_mut((o - SALIDAS) as usize) {
                    s.nombre = n;
                }
            }
            (o, wl_output::ev::DONE) if (SALIDAS..SALIDAS + MAX_SALIDAS as u32).contains(&o) => {
                if let Some(s) = est.salidas.get_mut((o - SALIDAS) as usize) {
                    if !s.lista {
                        println!("  [dock] monitor {}: {}x{}", s.nombre, s.ancho, s.alto);
                    }
                    s.lista = true;
                }
                est.rehacer(&mut c);
            }
            (DOCK, dashos_dock_v1::ev::VENTANA) => {
                let m = &tablas::DASHOS_DOCK_V1.events[dashos_dock_v1::ev::VENTANA as usize];
                let args = leer_args(m, &cuerpo, &mut core::iter::empty()).unwrap_or_default();
                if args.len() == 6 {
                    let v = Ventana { id: args[0].uint(), programa: String::from(args[1].texto()), titulo: String::from(args[2].texto()), espacio: args[3].uint(), salida: args[4].uint(), activa: args[5].uint() & 1 != 0 };
                    let ventanas = &est.ventanas;
                    let t = est.tanda.get_or_insert_with(|| ventanas.clone());
                    match t.iter_mut().find(|x| x.id == v.id) {
                        Some(x) => *x = v,
                        None => {
                            if t.len() < dock_modelo::MAX_VENTANAS {
                                t.push(v);
                            }
                        }
                    }
                }
            }
            (DOCK, dashos_dock_v1::ev::FUERA) => {
                let ventanas = &est.ventanas;
                let id = palabra(0);
                est.tanda.get_or_insert_with(|| ventanas.clone()).retain(|v| v.id != id);
            }
            (DOCK, dashos_dock_v1::ev::HECHO) => {
                let nuevas: Vec<Ventana> = est.tanda.take().unwrap_or_else(|| est.ventanas.clone());
                let cambia_programas = nuevas.len() != est.ventanas.len() || nuevas.iter().zip(&est.ventanas).any(|(a, b)| a.id != b.id || a.programa != b.programa);
                if cambia_programas || !lista_dicha {
                    let mut nombres: Vec<&str> = nuevas.iter().map(|v| v.programa.as_str()).collect();
                    nombres.dedup();
                    println!("  [dock] ventanas: {}{}", nuevas.len(), if nombres.is_empty() { String::new() } else { alloc::format!(" ({})", nombres.join(", ")) });
                    lista_dicha = true;
                }
                est.ventanas = nuevas;
                est.rehacer(&mut c);
                est.repintar_menu(&mut c);
            }
            (DOCK, dashos_dock_v1::ev::ESPACIO) => {
                let n = palabra(0);
                if n != est.espacio {
                    est.espacio = n;
                    est.ensenar_osd(&mut c, Que::Espacio { numero: n });
                }
            }
            (DOCK, dashos_dock_v1::ev::VOLUMEN) => {
                let (nivel, silencio, tecla) = (palabra(0).min(100), palabra(1) != 0, palabra(2) != 0);
                let primero = est.volumen.is_none();
                est.volumen = Some((nivel, silencio));
                // Rama sonido-pro: con el nombre de la salida del sistema, si se sabe.
                let salida = if sonido_visto { salida_de_sonido(&mut sonido_palabras) } else { String::new() };
                let q = Que::Volumen { nivel, silencio, salida };
                if tecla {
                    est.ensenar_osd(&mut c, q);
                } else if est.osd.poner(q.clone()) {
                    est.repintar_osd(&mut c);
                } else if !primero && est.osd.que.is_none() {
                    // Cambió fuera de las teclas y del panel (DMS: cualquier cambio): sale. El panel no se ve aquí.
                    let _ = q;
                }
            }
            (DOCK, dashos_dock_v1::ev::BLOQ_MAYUS) => {
                est.ensenar_osd(&mut c, Que::Mayusculas { activo: palabra(0) != 0 });
            }
            (o, zwlr_layer_surface_v1::ev::CONFIGURE) if est.muelles.iter().any(|m| m.capa() == o) => {
                let mut e = Escritor::new();
                e.empezar(o, zwlr_layer_surface_v1::req::ACK_CONFIGURE).uint(palabra(0)).fin();
                c.mandar(&e);
                let i = est.muelles.iter().position(|m| m.capa() == o).unwrap();
                let primera = !est.muelles[i].configurado;
                est.muelles[i].configurado = true;
                est.pintar(&mut c, i, true);
                if primera {
                    let (ox, oy) = est.origen(i);
                    let m = &est.muelles[i];
                    let s = &est.salidas[m.salida];
                    println!("  [dock] en {} ({}x{}): capa de {}x{} en ({}, {}), {} elementos; escondido hasta que pase el ratón por el borde", s.nombre, s.ancho, s.alto, m.disp.capa.ancho, m.disp.capa.alto, ox, oy, m.items.len());
                }
            }
            (o, zwlr_layer_surface_v1::ev::CLOSED) if est.muelles.iter().any(|m| m.capa() == o) => {
                println!("  [dock] el compositor cerró una capa del dock");
                est.muelles.retain(|m| m.capa() != o);
            }
            (CAPA_OSD, zwlr_layer_surface_v1::ev::CONFIGURE) if est.osd_existe => {
                let mut e = Escritor::new();
                e.empezar(CAPA_OSD, zwlr_layer_surface_v1::req::ACK_CONFIGURE).uint(palabra(0)).fin();
                c.mandar(&e);
                est.osd_listo = true;
                est.repintar_osd(&mut c);
            }
            (CAPA_OSD, zwlr_layer_surface_v1::ev::CLOSED) => {
                est.osd_existe = false;
                est.osd_listo = false;
            }
            (CAPA_MENU, zwlr_layer_surface_v1::ev::CONFIGURE) if est.menu.is_some() => {
                let mut e = Escritor::new();
                e.empezar(CAPA_MENU, zwlr_layer_surface_v1::req::ACK_CONFIGURE).uint(palabra(0)).fin();
                c.mandar(&e);
                if let Some(m) = est.menu.as_mut() {
                    if !m.listo {
                        m.aparece = muelle::Tramo::quieto(0).hacia(dashos::ahora_us(), 255 * muelle::UNO, if muelle::BASE_MS > 0 { 75_000 } else { 0 }, muelle::Curva::SalidaCuartica);
                    }
                    m.listo = true;
                }
                est.repintar_menu(&mut c);
            }
            (CAPA_MENU, zwlr_layer_surface_v1::ev::CLOSED) => est.cerrar_menu(&mut c),
            (CAPA_BURBUJA, zwlr_layer_surface_v1::ev::CONFIGURE) if est.burbuja.is_some() => {
                let mut e = Escritor::new();
                e.empezar(CAPA_BURBUJA, zwlr_layer_surface_v1::req::ACK_CONFIGURE).uint(palabra(0)).fin();
                c.mandar(&e);
                if let Some(b) = est.burbuja.as_mut() {
                    b.listo = true;
                }
                est.repintar_burbuja(&mut c);
            }
            (TECLADO, wl_keyboard::ev::KEYMAP) => {
                if let Some(l) = c.juntador.tomar_llave() {
                    dashos::cerrar(l);
                }
            }
            // El menú tiene el teclado mientras se ve: Esc lo cierra, y también perderlo (un clic en una ventana).
            (TECLADO, wl_keyboard::ev::KEY) if est.menu.is_some() && palabra(2) == KEY_ESC && palabra(3) == 1 => est.cerrar_menu(&mut c),
            (TECLADO, wl_keyboard::ev::LEAVE) if est.menu.is_some() && palabra(1) == SUP_MENU => est.cerrar_menu(&mut c),
            (PUNTERO, wl_pointer::ev::ENTER | wl_pointer::ev::LEAVE | wl_pointer::ev::MOTION) => {
                let antes = sobre;
                match orden {
                    wl_pointer::ev::ENTER => (sobre, px, py) = (palabra(1), palabra(2) as i32 >> 8, palabra(3) as i32 >> 8),
                    wl_pointer::ev::LEAVE => sobre = 0,
                    _ => (px, py) = (palabra(1) as i32 >> 8, palabra(2) as i32 >> 8),
                }
                let ahora = dashos::ahora_us();
                let aj = est.aj.clone();
                for i in 0..est.muelles.len() {
                    let dentro = sobre == est.muelles[i].sup();
                    let m = &mut est.muelles[i];
                    m.vista.poner_raton(dentro, &aj, ahora);
                    // La lupa sigue al ratón a lo largo; el arrastre de un fijado, también.
                    let a_lo_largo = if aj.posicion.vertical() { py } else { px };
                    let lupa = m.lupa.mover(&aj, if dentro && m.visto && m.arrastre.as_ref().is_none_or(|a| !a.activo) { Some(a_lo_largo) } else { None }, ahora);
                    let mut arrastra = false;
                    if dentro && let Some(a) = m.arrastre.as_mut() {
                        let antes_activo = a.activo;
                        arrastra = a.mover(a_lo_largo, aj.iconos + aj.separacion, ahora, muelle::BASE_MS > 0);
                        if a.activo && !antes_activo {
                            println!("  [dock] arrastra {} (fijado {})", a.programa, a.desde + 1);
                        }
                    }
                    if lupa || arrastra {
                        est.pintar(&mut c, i, false);
                    }
                    let m = &mut est.muelles[i];
                    let encima = if dentro && m.visto { m.disp.en(px, py).filter(|&k| m.items[k].tipo != Tipo::Separador) } else { None };
                    if encima != m.encima {
                        m.encima = encima;
                        let clave = encima.map(|k| m.items[k].clave.clone());
                        m.vista.encima_de(clave.as_deref(), aj.iconos, ahora, muelle::BASE_MS > 0);
                        est.cerrar_burbuja(&mut c);
                        // La burbuja sale en el acto al pasar de un icono a otro; solo espera 250 ms al aparecer el dock
                        // (DMS). Arrastrando, ninguna.
                        if let Some(k) = encima
                            && est.muelles[i].arrastre.as_ref().is_none_or(|a| !a.activo)
                        {
                            est.burbuja_en = Some((i, k, ahora.max(est.muelles[i].visto_desde + dock_modelo::ESPERA_BURBUJA_US)));
                        }
                        est.pintar(&mut c, i, false);
                    }
                }
                if dentro_de_alguno(&est, antes) != dentro_de_alguno(&est, sobre) && sobre != 0 && dentro_de_alguno(&est, sobre) {
                    println!("  [dock] el ratón entra en el dock en ({}, {})", px, py);
                }
                if sobre == SUP_MENU || antes == SUP_MENU {
                    let fila = if sobre == SUP_MENU { est.menu.as_ref().and_then(|m| m.filas.iter().position(|f| f.h > 1 && f.contiene(px, py))) } else { None };
                    if let Some(m) = est.menu.as_mut()
                        && m.encima != fila
                    {
                        m.encima = fila;
                        est.repintar_menu(&mut c);
                    }
                }
            }
            // Soltar el izquierdo: deja lo arrastrado en su sitio nuevo, o abre lo pulsado (si sigue debajo).
            (PUNTERO, wl_pointer::ev::BUTTON) if palabra(3) == 0 && palabra(2) == BOTON_IZQUIERDO => {
                let Some((i, k)) = est.pulsado.take() else { continue };
                let arrastre = est.muelles.get_mut(i).and_then(|m| m.arrastre.take());
                if let Some(a) = arrastre.filter(|a| a.activo) {
                    match a.soltar(&est.aj.fijados) {
                        Some(nuevo) => {
                            let lista = nuevo.join(", ");
                            let r = ordenar_fijados(&mut est.aj, nuevo);
                            println!("  [dock] ordena los fijados: {}; {}", lista, r);
                        }
                        None => println!("  [dock] {} vuelve a su sitio", a.programa),
                    }
                    est.rehacer(&mut c);
                    continue;
                }
                if est.muelles.get(i).is_some_and(|m| m.sup() == sobre && m.visto && m.disp.en(px, py) == Some(k)) {
                    est.clic(&mut c, i, k);
                }
            }
            (PUNTERO, wl_pointer::ev::BUTTON) if palabra(3) == 1 => {
                let boton = palabra(2);
                if sobre == SUP_MENU {
                    if boton == BOTON_IZQUIERDO
                        && let Some(fila) = est.menu.as_ref().and_then(|m| m.filas.iter().position(|f| f.h > 1 && f.contiene(px, py)))
                    {
                        est.elegir_menu(&mut c, fila, px);
                    }
                    continue;
                }
                let Some(i) = est.muelles.iter().position(|m| m.sup() == sobre) else { continue };
                let k = est.muelles[i].disp.en(px, py).filter(|_| est.muelles[i].visto);
                est.cerrar_burbuja(&mut c);
                if est.menu.is_some() {
                    est.cerrar_menu(&mut c);
                    continue;
                }
                let Some(k) = k else { continue };
                match boton {
                    // El izquierdo abre al soltar (como DMS); un fijado pulsado 500 ms y movido, se arrastra.
                    BOTON_IZQUIERDO => {
                        est.pulsado = Some((i, k));
                        let it = &est.muelles[i].items[k];
                        if it.fijado
                            && let Some(p) = est.aj.fijados.iter().position(|f| f == &it.programa)
                        {
                            let a_lo_largo = if est.aj.posicion.vertical() { py } else { px };
                            let n = est.aj.fijados.len();
                            let programa = it.programa.clone();
                            est.muelles[i].arrastre = Some(dock_vivo::Arrastre::nuevo(&programa, p, a_lo_largo, dashos::ahora_us(), n));
                        }
                    }
                    BOTON_DERECHO => est.abrir_menu(&mut c, i, k),
                    BOTON_CENTRAL => est.clic_central(&mut c, i, k),
                    _ => {}
                }
            }
            (1, wl_display::ev::ERROR) => {
                println!("  [dock] error de protocolo en el objeto {}", palabra(0));
                return 6;
            }
            _ => {}
        }
    }
}

/// Rama dock-discos: si algo de lo nuevo se mueve en el dock `m` (la lupa, el cuerpo, los indicadores, un rebote o un
/// arrastre). Solo entonces se pide otro cuadro: quieto, el dock no se repinta.
fn vivo(m: &Muelle, ahora: u64) -> bool {
    m.lupa.animando(ahora)
        || m.cuerpo.en_marcha
        || m.indicadores.animando(ahora)
        || m.rebotes.iter().any(|r| !r.acabado(ahora))
        || m.latidos.iter().any(|l| !l.acabado(ahora))
        || m.arrastre.as_ref().is_some_and(|a| a.animando(ahora))
}

fn dentro_de_alguno(est: &Estado, sup: u32) -> bool {
    est.muelles.iter().any(|m| m.sup() == sup)
}
