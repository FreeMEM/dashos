//! S10: la barra de la pantalla y el lanzador, primera versión (`docs/diseño/S10-escritorio.md`). Es un cliente del
//! compositor, como el panel rápido: si se cae, las ventanas siguen en su sitio.
//!
//! La barra es una capa de arriba (wlr-layer-shell) a todo lo ancho, con su zona exclusiva: las ventanas se colocan y
//! se maximizan debajo. Lleva:
//! - A la izquierda, el botón del lanzador.
//! - En medio, el título de la ventana con el teclado. Se lo dice el compositor por `dashos_tema_v1` (evento `titulo`,
//!   solo a la barra): es el de la ventana en la que escribe quien está delante, nunca el de otra, y vacío con la
//!   sesión bloqueada.
//! - A la derecha, la hora (`dashos::hora_ns`, en la zona horaria de `Prefs/timezone` del disco del sistema, que lee al
//!   arrancar por su raíz 1; sin ella, UTC; `dashos::zona`) y el botón del panel rápido, que lo pide
//!   como Super+A (petición `panel`, que el compositor solo le acepta a la barra).
//!
//! El lanzador es otra capa, arriba a la izquierda bajo su botón, con el teclado mientras se ve. Se abre con el botón
//! o con Super sola (el compositor se lo dice con el evento `lanzador`). Enseña los programas de `Programs/` (la barra
//! solo ve ese cajón: su raíz en el servicio de archivos) y busca al escribir. Intro lanza el elegido por `sesiones`,
//! que lo lanza como la persona que está delante; la barra no lanza nada por sí misma. Esc, Super o el botón lo cierran.
//!
//! Material 3, con el tema del sistema, como el panel rápido: la barra sobre el contenedor de superficie, botones de
//! icono tonales (el del lanzador, lleno mientras está abierto), y el lanzador como el panel, con esquinas de 28, el
//! buscador en el contenedor alto y lo elegido en el contenedor secundario.
//!
//! Los avisos (las notificaciones, S10): la barra se suscribe al servicio `avisos` con una "puerta" (una copia marcada
//! del extremo por el que le escribe el compositor: un proceso solo espera en un canal), por la que el servicio toca el
//! timbre cuando hay uno nuevo. La barra lo pide y lo enseña como un toast: una capa arriba a la derecha, bajo la barra,
//! unos segundos, que se cierra sola o con un clic. La campana (a la izquierda de la hora) lleva un punto si hay alguno
//! sin leer; al pulsarla, el historial, en una capa como el panel rápido, con "Borrar todo". Lo que llega retenido (de
//! una sesión que estaba detrás, U6) sale en el historial, no como toast.
//!
//! Trasfondo (como en DMS, solo la idea): a la izquierda de la campana, la CPU y la memoria en una píldora (lo mide la
//! barra con la llamada 29 cada 2 s). Al pulsarla, un desplegable con los procesos (`MONITOR` de `sesiones`: los de la
//! persona de delante con detalle, las cajas con su pastilla, y el sistema y otros usuarios sumados).
//!
//! Llaves: 1 el canal "ventanas" (con las capas, por su nombre), 2 el canal "archivos", 3 el canal "sesiones", 4 el
//! canal "centro" (trasfondo: abrir el monitor del sistema) y 5 el canal "avisos".

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../ventana_cliente.rs"]
#[allow(dead_code)]
mod ventana_cliente;
#[path = "../portapapeles_cliente.rs"]
mod portapapeles_cliente;
#[path = "../lanzables.rs"]
#[allow(dead_code)]
mod lanzables;
#[path = "../lanzador_lista.rs"]
mod lanzador_lista;
#[path = "../reloj.rs"]
#[allow(dead_code)]
mod reloj;
use dashos::zona;
#[path = "../monitor.rs"]
#[allow(dead_code)]
mod monitor;
// S10: los menús del programa activo en la barra (la opción clásica del Amiga).
#[path = "../barra_menus.rs"]
mod barra_menus;
// La barra configurable de DMS (docs/bitacoras/dms-barra.md): el modelo (`ENV:Desktop/bar`) y sus widgets.
#[path = "../barra_config.rs"]
#[allow(dead_code)]
mod barra_config;
#[path = "../barra_widgets.rs"]
mod barra_widgets;
#[path = "../sonido_estado.rs"]
#[allow(dead_code)]
mod sonido_estado;
use barra_config::{Barra as CfgBarra, Config, Posicion};
use barra_widgets::{accion, curva, disponer, pintar, que_quepa, Accion, Datos, Disposicion, Sitio, Vista, DURA_RAPIDA_US, RAPIDA};
// S27, oleada 3: los emergentes y el centro de avisos, como en DMS.
#[path = "../avisos_vista.rs"]
mod avisos_vista;
// Solo la usa la imagen de las pruebas (la llave "barra-prueba").
#[path = "../inundar.rs"]
mod inundar;
#[path = "../avisos_ajustes.rs"]
#[allow(dead_code)]
mod avisos_ajustes;
// S27, oleada 6: el monitor de procesos de DMS (el desplegable de las píldoras de CPU y memoria).
#[path = "../procesos_lista.rs"]
mod procesos_lista;
#[path = "../procesos_vista.rs"]
mod procesos_vista;
#[path = "../dms_medidas.rs"]
#[allow(dead_code)]
mod dms_medidas;
// S27, oleada 3: el Dash del reloj (calendario del mes y lo demás de su Resumen).
#[path = "../dash_reloj.rs"]
mod dash_reloj;
#[path = "../calendario.rs"]
#[allow(dead_code)]
mod calendario;
// S53, fase 3: los textos, en inglés y, por catálogo, en el idioma de quien está delante (se lo da `sesiones`).
#[path = "../catalogo_delante.rs"]
#[allow(dead_code)]
mod catalogo_delante;

/// El nombre de su catálogo y su versión (`tools/catalogo.py` lo lee de aquí). Lo comparten los módulos que solo usa
/// la barra (`avisos_vista`, `procesos_vista`, `dash_reloj`).
const CATALOGO: (&str, u32) = ("barra", 1);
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
const VA_CATALOGO: usize = VA + (14 << 32);
/// Cada cuánto se mira si cambió el idioma de quien está delante. Es poco: `sesiones` lo tiene ya sabido y no lee el
/// disco (con 5 s, la barra tardaba hasta 6 en cambiar de idioma, más si `sesiones` no contestaba a la primera).
const CADA_IDIOMA_US: u64 = 1_000_000;
/// Si `sesiones` aún no contestó (tras cambiar el idioma lee los catálogos del disco), se mira otra vez tan pronto.
const IDIOMA_PENDIENTE_US: u64 = 100_000;

/// Los nombres de los días y de los meses de la fecha de la barra, en el idioma de quien está delante. Cada lista va en
/// un texto, separada por comas (en inglés, "May" es corto y largo: en un texto por nombre, serían el mismo).
fn nombres_fecha() -> barra_config::Nombres {
    fn lista<const N: usize>(texto: &'static str, de_serie: [&'static str; N]) -> [&'static str; N] {
        let mut v = de_serie;
        let mut partes = texto.split(',').map(|x| x.trim());
        for x in v.iter_mut() {
            match partes.next() {
                Some(p) if !p.is_empty() => *x = p,
                _ => return de_serie,
            }
        }
        if partes.next().is_some() { de_serie } else { v }
    }
    let i = barra_config::INGLES;
    barra_config::Nombres {
        dias_largos: lista(tr(1, "Monday,Tuesday,Wednesday,Thursday,Friday,Saturday,Sunday"), i.dias_largos),
        dias_cortos: lista(tr(2, "Mon,Tue,Wed,Thu,Fri,Sat,Sun"), i.dias_cortos),
        meses_largos: lista(tr(3, "January,February,March,April,May,June,July,August,September,October,November,December"), i.meses_largos),
        meses_cortos: lista(tr(4, "Jan,Feb,Mar,Apr,May,Jun,Jul,Aug,Sep,Oct,Nov,Dec"), i.meses_cortos),
    }
}

use alloc::string::String;
use alloc::vec::Vec;
use dashos::println;
use dashos::protocolo::archivos as a;
use dashos::protocolo::sesiones as s;
use kit::iconos::{simbolo, Simbolos};
use kit::lienzo::{Color, Lienzo, Rect};
use lanzador_lista::{Entrada, Lista, MAX_PROGRAMAS, Mundo, Seccion};
use kit::teclado::{Tecla, Teclado};
use kit::tema::Tema;
use kit::texto::Fuente;
use ventana_cliente::*;
use wayland::tablas::{
    self, dashos_dock_v1, dashos_tema_v1, wl_buffer, wl_output, wl_compositor, wl_display, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm_pool, wl_surface,
    zwlr_layer_shell_v1, zwlr_layer_surface_v1,
};
use wayland::{leer_args, Escritor, Valor};

dashos::programa!(principal);
dashos::monton!();

// Las llaves de los canales van en el orden en que se nombra cada uno por primera vez en la lista de `inicio`, no en el
// de la lista de la barra: "archivos" se nombra antes que "sesiones".
const ARCHIVOS: u32 = 2;
const SESIONES: u32 = 3;
/// Trasfondo: el centro de control, para abrir el monitor del sistema ("abrir monitor").
const CENTRO: u32 = 4;
/// Rama sonido-pro: con "sonido" (que se nombra antes que "avisos"), la de los avisos pasa a la 6. Las dos se buscan por
/// su nombre; estos números, por si la tabla no los trae.
const AVISOS: u32 = 6;
const SONIDO: u32 = 5;
/// El estado del servicio de sonido (lo que suena, el espectro), en una memoria de la barra.
/// Rama sonido-pro: lejos de lo demás del programa (la barra tiene el Dash en VA + 10 << 32, y el estado del sonido
/// estuvo ahí: al cerrar el Dash, su memoria se quitaba y la barra caía al leer el estado).
const VA_SONIDO: usize = 0x68_0000_0000;
const MARCA_SONIDO: u64 = 0x534f_4e49_444f_0003;
/// Cada cuánto se mueve el visualizador mientras algo suena (DMS: 25 por segundo).
const VIZ_US: u64 = 40_000;
/// La marca de la puerta por la que el servicio de avisos toca el timbre.
const MARCA_TIMBRE: u64 = 0x4156_4953_0000_0001;
/// S27: la marca de la puerta por la que el centro de control le da los ajustes de los avisos.
const MARCA_AJUSTES: u64 = 0x4156_414a_0000_0001;
// Los objetos propios (los de `ventana_cliente` van del 2 al 14).
const CAPAS: u32 = 20;
const TEMA: u32 = 22;
const SUP_LANZADOR: u32 = 23;
const CAPA_LANZADOR: u32 = 24;
const BUFER_LANZADOR: u32 = 25;
// Los pools del lanzador, del aviso y del historial: cada uno con su memoria, solo mientras se ve (kit-memoria).
const POOL_L: u32 = 32;
/// Unión de `dms-avisos`: el margen derecho del centro de avisos (`avisos_vista`), el de la primera píldora de la barra
/// de antes de `dms-barra` (la tira a 6 y la píldora a 4 de ella).
const LADO: i32 = 10;
/// Trasfondo: el desplegable de los procesos.
const SUP_PROC: u32 = 35;
const CAPA_PROC: u32 = 36;
const BUFER_PROC: u32 = 37;
const POOL_P: u32 = 38;
/// S51, parte 2: las ventanas abiertas (`dashos_dock_v1`, el del dock, que el compositor también da a la barra).
const DOCK: u32 = 40;
const ANCHO_P: i32 = procesos_vista::ANCHO;
const ALTO_P_MAX: i32 = procesos_vista::ALTO_MAX;
/// Cada cuánto se mide la CPU y la memoria de la píldora (y el desplegable, si está abierto).
const CADA_MEDIDA_US: u64 = 2_000_000;
/// Dónde se ve la ventana del servicio de archivos.
const VA_ARCHIVOS: usize = 0x50_0000_0000;

/// Las barras (S27, como DMS): una capa por barra y monitor, de lado a lado; lo de dentro (tira, píldoras, medidas)
/// lo dicen su configuración y `barra_widgets`.
/// El lanzador (S27, como el de DMS y el "spotlight"): en el centro de la pantalla, el buscador arriba y hasta
/// `FILAS` filas de 56 debajo, con un pie de ayuda.
const ANCHO_L: i32 = 600;
const FILAS: usize = 7;
const ALTO_FILA: i32 = 56;
const BUSCADOR: Rect = Rect { x: 16, y: 16, w: ANCHO_L - 32, h: 56 };
const Y_FILAS: i32 = 88;
const PIE_L: i32 = 52;
/// S51 (`docs/diseño/S51-barra-de-tareas.md`): el menú por secciones, como el Kickoff de KDE, junto a su botón: el
/// buscador arriba, las secciones a la izquierda (`ALTO_SECC` cada una) y sus programas a la derecha (`ALTO_FILA_K`).
const ANCHO_K: i32 = 760;
const ALTO_K: i32 = 600;
const BUSCADOR_K: Rect = Rect { x: 16, y: 16, w: ANCHO_K - 32, h: 48 };
const Y_K: i32 = 80;
const ANCHO_SECC: i32 = 232;
const ALTO_SECC: i32 = 40;
const ALTO_FILA_K: i32 = 52;
const PIE_K: i32 = 56;
/// S51: los botones del pie del menú por secciones: el modo de `sesiones` (o bloquear, sin él) y su símbolo.
const ENERGIA_K: [(Option<u32>, kit::iconos::Simbolo); 4] = [
    (None, simbolo::LOCK),
    (Some(dashos::protocolo::sesiones::MODO_SALIR), simbolo::LOGOUT),
    (Some(dashos::protocolo::sesiones::MODO_REINICIAR), simbolo::RESTART_ALT),
    (Some(dashos::protocolo::sesiones::MODO_APAGAR), simbolo::POWER_SETTINGS_NEW),
];
const FILAS_K: usize = ((ALTO_K - Y_K - PIE_K - 8) / ALTO_FILA_K) as usize;
/// Dónde se ven las memorias de los búferes: la barra en `VA`, del ancho que tiene; el lanzador, el toast y el historial,
/// cada uno en la suya, que se pide al abrirlo y se suelta al cerrarlo (kit-memoria: antes, 2,1 MB siempre, con la barra
/// a 3840 de ancho).
const VA_L: usize = VA + (1 << 32);
const VA_P: usize = VA + (4 << 32);
const BOTON_IZQUIERDO: u32 = 0x110;
const BOTON_DERECHO: u32 = 0x111;
const KEY_ESC: u32 = 1;
/// Supr (evdev): cierra el proceso elegido en el monitor.
const KEY_SUPR: u32 = 111;
/// Lo que se espera a `sesiones` y a archivos, como mucho.
const PLAZO_LANZAR_US: u64 = 5_000_000;
/// La raíz de los ajustes del sistema (`SYS:Prefs`) en el servicio de archivos, solo para leer (`RAICES_DE_MAS` de
/// `inicio`): la zona horaria y, S43, las listas de programas de las cajas.
const RAIZ_PREFS: u32 = 1;
/// S43: el disco del sistema entero, solo para leer: los iconos de los programas de las cajas.
const RAIZ_DISCO: u32 = 2;
/// Los iconos de las cajas que se guardan, como mucho.
const MAX_ICONOS: usize = 128;
/// Lo más que se lee de cada lista de programas de las cajas.
const MAX_LISTA_CAJA: usize = 64 * 1024;
/// Todo es una caja, tarea 3: cuánto se espera a la caja Linux por su lista, lo más que mide y dónde se lee.
const PLAZO_PROGRAMAS_LINUX_US: u64 = 1_000_000;
const MAX_PROGRAMAS_LINUX: usize = 32 << 20;
const VA_PROGRAMAS_LINUX: usize = VA + (13 << 32);
const PLAZO_ARCHIVOS_US: u64 = 1_000_000;

/// El estado de la barra: el tema, las barras configuradas (`ENV:Desktop/bar`, lo da el centro), lo que enseñan
/// los widgets y los menús del programa activo.
struct Barra {
    tema: Tema,
    cfg: Config,
    /// S50: la configuración como está en el fichero (`cfg` es ella con la forma que pide el tema).
    leida: Config,
    d: Datos,
    /// S10: los menús del programa activo, si van en la barra.
    mb: barra_menus::MenusBarra,
    /// Los Material Symbols de las barras (kit::iconos), con su caché (rama `iconos`).
    simbolos: Simbolos,
    /// S43: los iconos de los programas de las cajas (su `.info` o su PNG), por `clave_icono`, leídos una vez; `None`
    /// si no tiene. Los usan el lanzador y (S51) la barra de tareas.
    iconos: Iconos,
    /// S51, parte 2: los programas de la barra de tareas (fijados y abiertos), lo que dice el compositor de sus
    /// ventanas ((número, programa, título, activa)) y la tanda que llega.
    tareas: Vec<lanzador_lista::EnBarra>,
    ventanas: Vec<(u32, String, String, bool)>,
    tanda: Option<Vec<(u32, String, String, bool)>>,
}

type Iconos = alloc::collections::BTreeMap<String, Option<kit::imagen::Imagen>>;

/// Un monitor: su global y su objeto `wl_output`, su nombre (DASHOS-1...) y lo que mide.
struct Salida {
    global: u32,
    obj: u32,
    nombre: String,
    ancho: i32,
    alto: i32,
    lista: bool,
}

/// Una barra en un monitor: su superficie, su capa, su búfer y su memoria (en su hueco `slot`), y lo que se ve de ella.
struct Inst {
    barra: String,
    salida: u32,
    salida_obj: u32,
    slot: usize,
    /// Lo que pidió (si cambia, se hace otra): posición, hueco, grosor, zona exclusiva y márgenes.
    firma: (Posicion, i32, i32, i32, i32, i32),
    ancho: i32,
    alto: i32,
    hoja: Option<Lamina>,
    bufer: (i32, i32),
    lista: bool,
    vista: Vista,
    /// Lo pulsado: el sitio, cuándo y, si ya se soltó, cuándo.
    pulso: Option<(Sitio, u64, Option<u64>)>,
    /// Autoocultar (DMS, `autoHide`): `None` si no lo tiene; si no, si está oculta (una tira de 2 en el borde, que la
    /// enseña al llegar el ratón) y cuándo se oculta tras irse el ratón (`autoHideDelay`).
    oculta: Option<bool>,
    ocultar_en: Option<u64>,
    retardo_us: u64,
}

impl Inst {
    fn sup(&self) -> u32 {
        OBJ_INST + 4 * self.slot as u32
    }
    fn capa(&self) -> u32 {
        self.sup() + 1
    }
    fn bufer_obj(&self) -> u32 {
        self.sup() + 2
    }
    fn pool(&self) -> u32 {
        self.sup() + 3
    }
    fn va(&self) -> usize {
        VA_INST + self.slot * VA_PASO
    }
}

/// Los objetos de las barras: 4 por cada una (superficie, capa, búfer y pool), desde `OBJ_INST`; los monitores, desde
/// `OBJ_SALIDA`. Por encima de los de `ventana_cliente` (2 a 14), de la barra (20 a 38), de los menús (45 a 55) y de
/// los avisos y el Dash (unión de `dms-avisos`: 100 a 113, `avisos_vista` y `dash_reloj`).
const OBJ_SALIDA: u32 = 60;
/// Los cuatro objetos del portapapeles (pegar en el buscador del lanzador): lejos de los monitores (60 a 67), de las
/// barras (desde 120) y de sus fuentes (desde 0x2000_0000).
const PP_BASE: u32 = 0x1f00_0000;
const MAX_SALIDAS: usize = 8;
const OBJ_INST: u32 = 120;
const MAX_INST: usize = barra_config::MAX_BARRAS * MAX_SALIDAS;
/// Dónde se ve la memoria de cada barra: una ventana de 4 MB por hueco (3840 x 256 o 64 x 16000 puntos).
const VA_INST: usize = VA + (11 << 32);
const VA_PASO: usize = 4 << 20;
/// Las barras configuradas, de `ENV:Desktop/bar`: el centro de control las escribe en una memoria de la barra y
/// toca el timbre (la misma puerta que los avisos). Cabecera: "BARR", la vez (impar mientras escribe), el largo; luego
/// el texto.
const VA_CFG: usize = VA + (7 << 32);
const TAM_CFG: usize = 16 + barra_config_max();
const fn barra_config_max() -> usize {
    64 * 1024
}

/// Lo que hay ahora en la memoria de la configuración, si es otra vez que `vista` y se lee entera: (vez, texto).
fn leer_cfg(vista: u32) -> Option<(u32, Vec<u8>)> {
    use core::sync::atomic::{fence, Ordering};
    let p = VA_CFG as *const u8;
    for _ in 0..8 {
        // La memoria es nuestra y está proyectada (`suscribir_cfg`); el centro escribe con el mismo orden de vez.
        let leer32 = |o: usize| unsafe { u32::from_le_bytes(core::ptr::read_volatile(p.add(o) as *const [u8; 4])) };
        if leer32(0) != u32::from_le_bytes(*b"BARR") {
            return None;
        }
        let vez = leer32(4);
        if vez == vista || vez & 1 == 1 {
            if vez & 1 == 1 {
                dashos::dormir_us(1000);
                continue;
            }
            return None;
        }
        fence(Ordering::Acquire);
        let n = (leer32(8) as usize).min(barra_config_max());
        let mut v = alloc::vec![0u8; n];
        for (i, x) in v.iter_mut().enumerate() {
            *x = unsafe { core::ptr::read_volatile(p.add(16 + i)) };
        }
        fence(Ordering::Acquire);
        if leer32(4) == vez {
            return Some((vez, v));
        }
    }
    None
}

/// Pide al centro las barras configuradas: le da una memoria para escribirlas y una copia de la puerta del timbre.
fn suscribir_cfg(puerta: u32) -> bool {
    let m = dashos::memoria_crear(TAM_CFG);
    if (m as i32) <= 0 {
        return false;
    }
    if dashos::memoria_proyectar(m, VA_CFG, false) != 0 {
        dashos::cerrar(m);
        return false;
    }
    let copia = dashos::llave_duplicar(m, dashos::LEER | dashos::ESCRIBIR | dashos::TRANSFERIR, 0);
    dashos::cerrar(m);
    if copia <= 0 || puerta == 0 {
        return false;
    }
    dashos::canal_pedir(CENTRO, b"barra suscribir", &[copia as u32, puerta]) == 0
}

/// Dónde se pega un desplegable que sale de la pieza `r` de una barra: anclas, márgenes (arriba, derecha, abajo,
/// izquierda; a 4 de la barra, como los `popupGaps` de DMS) y su monitor.
#[derive(Clone, Copy)]
struct Ancla {
    anclas: u32,
    margen: [i32; 4],
    salida: u32,
}

const A_ARRIBA: u32 = 1;
const A_ABAJO: u32 = 2;
const A_IZQ: u32 = 4;
const A_DER: u32 = 8;

fn ancla_de(i: &Inst, pos: Posicion, r: Rect) -> Ancla {
    let gap = 4;
    let (anclas, margen) = match pos {
        Posicion::Arriba | Posicion::Abajo => {
            let borde = if pos == Posicion::Arriba { A_ARRIBA } else { A_ABAJO };
            let m_borde = if pos == Posicion::Arriba { [gap, 0, 0, 0] } else { [0, 0, gap, 0] };
            if r.x + r.w / 2 > i.ancho / 2 {
                (borde | A_DER, [m_borde[0], (i.ancho - (r.x + r.w)).max(4), m_borde[2], 0])
            } else {
                (borde | A_IZQ, [m_borde[0], 0, m_borde[2], r.x.max(4)])
            }
        }
        Posicion::Izquierda => (A_IZQ | A_ARRIBA, [r.y.max(4), 0, 0, gap]),
        Posicion::Derecha => (A_DER | A_ARRIBA, [r.y.max(4), gap, 0, 0]),
    };
    Ancla { anclas, margen, salida: i.salida_obj }
}

fn ancla_capa(e: &mut Escritor, capa: u32, a: &Ancla) {
    e.empezar(capa, zwlr_layer_surface_v1::req::SET_ANCHOR).uint(a.anclas).fin();
    e.empezar(capa, zwlr_layer_surface_v1::req::SET_MARGIN).int(a.margen[0]).int(a.margen[1]).int(a.margen[2]).int(a.margen[3]).fin();
}

/// Lo que pide una barra en un monitor: posición, hueco al borde, grosor, zona exclusiva y lo que deja al principio y
/// al final a lo largo (una de lado no pisa las de arriba y abajo del mismo monitor).
fn firma_de(cfg: &Config, b: &CfgBarra, salida: &Salida, nombres: &[&str]) -> (Posicion, i32, i32, i32, i32, i32) {
    let (mut ini, mut fin) = (0, 0);
    if b.posicion.vertical() {
        for o in cfg.barras.iter().filter(|o| o.visible && o.en_monitor(&salida.nombre, nombres)) {
            match o.posicion {
                Posicion::Arriba => ini = ini.max(o.zona_exclusiva()),
                Posicion::Abajo => fin = fin.max(o.zona_exclusiva()),
                _ => {}
            }
        }
    }
    (b.posicion, b.hueco_borde(), b.grosor(), b.zona_exclusiva(), ini, fin)
}

/// Crea la capa de una barra en su monitor (como en DMS: una capa de lado a lado, del grosor más el hueco al borde, con
/// su zona exclusiva).
/// Lo que pide de grueso la capa: el hueco y el grosor, o 2 si está oculta.
fn fondo_inst(i: &Inst) -> i32 {
    if i.oculta == Some(true) { 2 } else { i.firma.1 + i.firma.2 }
}

/// Lo que mide la capa (0: lo que dé el monitor).
fn tam_inst(i: &Inst) -> (i32, i32) {
    let f = fondo_inst(i);
    if i.firma.0.vertical() { (f, 0) } else { (0, f) }
}

/// Autoocultar: la enseña o la oculta (cambia su tamaño; el compositor manda otro configure).
fn poner_oculta(c: &mut Cliente, i: &mut Inst, oculta: bool) {
    if i.oculta.is_none() || i.oculta == Some(oculta) {
        return;
    }
    i.oculta = Some(oculta);
    i.ocultar_en = None;
    let (ancho, alto) = tam_inst(i);
    let mut e = Escritor::new();
    e.empezar(i.capa(), zwlr_layer_surface_v1::req::SET_SIZE).uint(ancho as u32).uint(alto as u32).fin();
    e.empezar(i.sup(), wl_surface::req::COMMIT).fin();
    c.mandar(&e);
    println!("  [barra] {}: {}", i.barra, if oculta { "se oculta" } else { "se enseña" });
}

fn crear_inst(e: &mut Escritor, i: &Inst) {
    let (pos, _, _, zona, ini, fin) = i.firma;
    let fondo = fondo_inst(i);
    let (ancho, alto, anclas) = match pos {
        Posicion::Arriba => (0, fondo, A_ARRIBA | A_IZQ | A_DER),
        Posicion::Abajo => (0, fondo, A_ABAJO | A_IZQ | A_DER),
        Posicion::Izquierda => (fondo, 0, A_IZQ | A_ARRIBA | A_ABAJO),
        Posicion::Derecha => (fondo, 0, A_DER | A_ARRIBA | A_ABAJO),
    };
    e.empezar(COMPOSITOR, wl_compositor::req::CREATE_SURFACE).uint(i.sup()).fin();
    e.empezar(CAPAS, zwlr_layer_shell_v1::req::GET_LAYER_SURFACE).uint(i.capa()).uint(i.sup()).uint(i.salida_obj).uint(2).texto(Some("barra")).fin();
    e.empezar(i.capa(), zwlr_layer_surface_v1::req::SET_SIZE).uint(ancho as u32).uint(alto as u32).fin();
    e.empezar(i.capa(), zwlr_layer_surface_v1::req::SET_ANCHOR).uint(anclas).fin();
    if ini > 0 || fin > 0 {
        e.empezar(i.capa(), zwlr_layer_surface_v1::req::SET_MARGIN).int(ini).int(0).int(fin).int(0).fin();
    }
    e.empezar(i.capa(), zwlr_layer_surface_v1::req::SET_EXCLUSIVE_ZONE).int(zona).fin();
    e.empezar(i.capa(), zwlr_layer_surface_v1::req::SET_KEYBOARD_INTERACTIVITY).uint(0).fin();
    e.empezar(i.sup(), wl_surface::req::COMMIT).fin();
}

fn destruir_inst(e: &mut Escritor, i: &mut Inst) {
    e.empezar(i.capa(), zwlr_layer_surface_v1::req::DESTROY).fin();
    e.empezar(i.sup(), wl_surface::req::DESTROY).fin();
    if i.bufer != (0, 0) {
        e.empezar(i.bufer_obj(), wl_buffer::req::DESTROY).fin();
    }
    if let Some(h) = i.hoja.take() {
        h.soltar(e);
    }
}

/// Cuánto va lo pulsado (0 a 1000, con la curva de DMS; al soltar, vuelve) y si sigue moviéndose.
fn progreso_pulso(p: (Sitio, u64, Option<u64>), ahora: u64) -> (i32, bool) {
    let (_, t0, t1) = p;
    let ida = curva(RAPIDA, ((ahora.saturating_sub(t0)) * 1000 / DURA_RAPIDA_US).min(1000) as u32);
    match t1 {
        None => (ida, ahora.saturating_sub(t0) < DURA_RAPIDA_US),
        Some(t1) => {
            let hecho = ((ahora.saturating_sub(t1)) * 1000 / DURA_RAPIDA_US).min(1000) as u32;
            let arriba = curva(RAPIDA, ((t1.saturating_sub(t0)) * 1000 / DURA_RAPIDA_US).min(1000) as u32);
            (arriba * (1000 - curva(RAPIDA, hecho)).max(0) / 1000, hecho < 1000)
        }
    }
}


/// El lanzador abierto: la lista (sin dibujo, `lanzador_lista`) y lo del dibujo.
struct Lanzador {
    lista: Lista,
    encima: Option<usize>,
    /// Si el listado de `Programs/` falló: el porqué.
    fallo: Option<&'static str>,
    /// Lo que mide de alto (lo fija al abrirse).
    alto: i32,
    /// La memoria de su búfer, mientras está abierto.
    hoja: Option<Lamina>,
    simbolos: Simbolos,
    /// S50: la colección de iconos, para los de un tema de relieves (se lee la primera vez que hace falta).
    objetos: core::cell::RefCell<Option<kit::iconos::coleccion::Iconos>>,
    /// S51: si se ve por secciones (lo dice `menu` de la configuración al abrirlo), las que hay y cuál tiene el ratón.
    por_secciones: bool,
    secciones: Vec<(Seccion, usize)>,
    seccion_encima: Option<usize>,
    /// S51: quién está delante, para el pie del menú por secciones (se pregunta al abrirlo).
    persona: String,
    /// El botón del pie que tiene el ratón.
    pie_encima: Option<usize>,
}

impl Lanzador {
    fn ancho(&self) -> i32 {
        if self.por_secciones { ANCHO_K } else { ANCHO_L }
    }

    /// La fila `k` de las que se ven, en la vista que toca.
    fn fila(&self, k: usize) -> Rect {
        if self.por_secciones { Rect::new(ANCHO_SECC + 8, Y_K + k as i32 * ALTO_FILA_K, ANCHO_K - ANCHO_SECC - 16, ALTO_FILA_K) } else { fila(k) }
    }

    /// El icono de un programa en `r`: el suyo, si lo trae; si no, con un tema de relieves, el objeto de su tipo de
    /// aplicación, y sin él su inicial (`letra`: su tamaño y dónde va su base).
    fn icono(&self, l: &mut Lienzo, r: Rect, e: &Entrada, t: &Tema, iconos: &Iconos, medio: &mut Fuente, letra: (i32, u32, i32)) {
        if let Some(Some(img)) = iconos.get(&clave_icono(e)) {
            iconos_cajas::dibujo::pintar(l, r.x, r.y, r.w, img);
        } else if t.piel.is_some() {
            let nombre = if e.mundo == Mundo::Archivos { "gestor-ficheros" } else { kit::iconos::coleccion::de_programa(&e.clave) };
            self.objetos.borrow_mut().get_or_insert_with(Default::default).pintar_nombre(l, r.x, r.y, r.w, nombre, t);
        } else {
            let (radio, tam, base) = letra;
            l.redondeado(r, radio, t.contenedor_primario);
            let inicial: String = textos_entrada(e).0.chars().find(|c| !c.is_control()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
            centrado(medio, l, r, r.y + base, &inicial, tam, t.sobre_contenedor_primario);
        }
    }

    /// La sección `k` de la columna de la izquierda.
    fn seccion(k: usize) -> Rect {
        Rect::new(8, Y_K + k as i32 * ALTO_SECC, ANCHO_SECC - 8, ALTO_SECC)
    }

    /// S51: los botones del pie del menú por secciones (bloquear, cerrar sesión, reiniciar y apagar), a la derecha.
    fn boton_pie(k: usize) -> Rect {
        let lado = 36;
        Rect::new(ANCHO_K - 20 - (ENERGIA_K.len() - k) as i32 * (lado + 8) + 8, ALTO_K - PIE_K + (PIE_K - lado) / 2, lado, lado)
    }

    /// El botón del pie bajo (x, y), si lo hay.
    fn boton_pie_en(&self, x: i32, y: i32) -> Option<usize> {
        if !self.por_secciones {
            return None;
        }
        (0..ENERGIA_K.len()).find(|&k| Self::boton_pie(k).contiene(x, y))
    }

    /// La sección bajo (x, y), si la hay.
    fn seccion_en(&self, x: i32, y: i32) -> Option<usize> {
        if !self.por_secciones {
            return None;
        }
        (0..self.secciones.len()).find(|&k| Self::seccion(k).contiene(x, y))
    }

    /// Ver la sección `k` (y rehacer la lista).
    fn ver_seccion(&mut self, k: usize) {
        if let Some(&(s, _)) = self.secciones.get(k) {
            self.lista.ver_seccion(Some(s));
        }
    }
}

/// S51: el nombre de una sección en el menú.
fn nombre_seccion(s: Seccion) -> &'static str {
    match s {
        Seccion::Favoritos => tr(5, "Favorites"),
        Seccion::Todos => tr(6, "All programs"),
        Seccion::De(c) => nombre_categoria(c),
        Seccion::Mundo(Mundo::Amiga) => "Amiga",
        Seccion::Mundo(Mundo::Linux) => "Linux",
        Seccion::Mundo(_) => tr(7, "Others"),
    }
}

/// S51: el nombre de una categoría en el menú, en el idioma de quien está delante.
fn nombre_categoria(c: lanzador_lista::Categoria) -> &'static str {
    use lanzador_lista::Categoria as C;
    match c {
        C::Internet => "Internet",
        C::Oficina => tr(8, "Office"),
        C::Graficos => tr(9, "Graphics"),
        C::Sonido => tr(10, "Sound and video"),
        C::Juegos => tr(11, "Games"),
        C::Programacion => tr(12, "Programming"),
        C::Utilidades => tr(13, "Utilities"),
        C::Sistema => tr(14, "System"),
    }
}

/// El nombre y la línea de debajo de una entrada del lanzador: la de buscar en los archivos, en el idioma de quien
/// está delante; las demás, como son.
fn textos_entrada(e: &Entrada) -> (String, String) {
    if e.mundo == Mundo::Archivos {
        (trf(15, "Search \"{}\" in the files", &[&e.clave]), String::from(tr(16, "Home and what is inside")))
    } else {
        // Qué es, no dónde está (pruebas de uso, vuelta 22: el menú decía "AmigaOS:Apps/AMines12/" y "Programs/Hangar").
        // Los de Linux traen su descripción del `.desktop`.
        let de = match e.mundo {
            Mundo::Amiga => String::from(tr(72, "Amiga program")),
            Mundo::DashOS if e.de.is_empty() || e.de.starts_with("Programs/") => String::from(tr(73, "DashOS program")),
            _ => e.de.clone(),
        };
        (e.nombre.clone(), de)
    }
}

/// S51: el pie del menú por secciones: se pide a `sesiones` apagar, reiniciar o cerrar sesión (`APAGAR` con su modo,
/// como el panel rápido). Lo que conteste.
fn pedir_apagado(modo: u32) -> i32 {
    use dashos::protocolo::sesiones as s;
    let (lectura, escritura) = dashos::canal_crear();
    let mut p = [0u8; 8];
    p[0..4].copy_from_slice(&s::APAGAR.to_le_bytes());
    p[4..8].copy_from_slice(&modo.to_le_bytes());
    let mut r = [0u8; 4];
    let n = if dashos::canal_pedir(SESIONES, &p, &[escritura]) == 0 { dashos::canal_leer_plazo(lectura, &mut r, &mut [], 2_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    if n == 4 { i32::from_le_bytes(r) } else { i32::MIN }
}

/// S51: el menú por secciones (el Kickoff de KDE, con Material 3): el buscador arriba; a la izquierda, las secciones,
/// la que se ve en el contenedor secundario; a la derecha, sus programas (icono de 32, nombre y de dónde sale); abajo,
/// las teclas y cuántos hay.
fn pintar_kickoff(px: &mut [u32], la: &Lanzador, t: &Tema, iconos: &Iconos, fuente: &mut Fuente, medio: &mut Fuente) {
    px.fill(0);
    let lista = &la.lista;
    let mut l = Lienzo::new(px, ANCHO_K, ALTO_K, ANCHO_K as usize);
    t.suelta(&mut l, Rect::new(0, 0, ANCHO_K, ALTO_K), 16, t.contenedor(), None);
    buscador(&mut l, t, BUSCADOR_K, ANCHO_K);
    if let Some(p) = t.piel {
        // S50: las secciones y los programas, cada uno en su hueco.
        let alto = ALTO_K - Y_K - PIE_K - 7;
        p.hueco(&mut l, Rect::new(8, Y_K - 1, ANCHO_SECC - 8, alto));
        p.hueco(&mut l, Rect::new(ANCHO_SECC + 8, Y_K - 1, ANCHO_K - ANCHO_SECC - 16, alto));
    }
    la.simbolos.pintar(&mut l, BUSCADOR_K.x + 12, BUSCADOR_K.y + 12, 24, simbolo::SEARCH, t.sobre_variante_superficie);
    let x = BUSCADOR_K.x + 48;
    let base = BUSCADOR_K.y + 30;
    let cursor = if lista.busca.is_empty() {
        fuente.dibujar(&mut l, x + 4, base, tr(17, "Search programs and files"), 15, t.sobre_variante_superficie);
        x
    } else {
        let visto = que_quepa(fuente, &lista.busca, 15, BUSCADOR_K.w - 64);
        fuente.dibujar(&mut l, x, base, &visto, 15, t.sobre_superficie);
        x + fuente.medir(&visto, 15).ancho + 1
    };
    l.rellenar(Rect::new(cursor, BUSCADOR_K.y + 12, 2, 24), t.primario);
    // Las secciones (con algo escrito se busca en todas: ninguna marcada).
    let vista = if lista.busca.is_empty() { lista.seccion } else { None };
    for (k, (s, n)) in la.secciones.iter().enumerate() {
        let r = Lanzador::seccion(k);
        let marcada = vista == Some(*s);
        t.fila(&mut l, en_hueco(t, r), r.h / 2, marcada, la.seccion_encima == Some(k), 20);
        let (tinta, tinta_cuenta) = t.tintas_de_fila(marcada);
        let nombre = que_quepa(medio, nombre_seccion(*s), 14, r.w - 64);
        medio.dibujar(&mut l, r.x + 16, r.y + 26, &nombre, 14, tinta);
        let cuenta = alloc::format!("{}", n);
        let w = fuente.medir(&cuenta, 12).ancho;
        fuente.dibujar(&mut l, r.x + r.w - 16 - w, r.y + 25, &cuenta, 12, tinta_cuenta);
    }
    if t.piel.is_none() {
        l.rellenar(Rect::new(ANCHO_SECC, Y_K, 1, ALTO_K - Y_K - PIE_K - 8), t.variante_contorno);
    }
    for k in 0..lista.filas {
        let Some(v) = lista.en_fila(k) else { break };
        let r = la.fila(k);
        let elegido = v == lista.elegido;
        t.fila(&mut l, en_hueco(t, r), 12, elegido, la.encima == Some(v), 20);
        let (tinta, tinta_de) = t.tintas_de_fila(elegido);
        let entrada = &lista.programas[lista.vistos[v]];
        let icono = Rect::new(r.x + 10, r.y + 10, 32, 32);
        la.icono(&mut l, icono, entrada, t, iconos, medio, (10, 15, 22));
        let ancho = r.w - 60 - 12;
        let (nombre_e, de_e) = textos_entrada(entrada);
        let visto = que_quepa(medio, &nombre_e, 14, ancho);
        medio.dibujar(&mut l, r.x + 54, r.y + 23, &visto, 14, tinta);
        let de = que_quepa(fuente, &de_e, 12, ancho);
        fuente.dibujar(&mut l, r.x + 54, r.y + 41, &de, 12, tinta_de);
    }
    if lista.vistos.is_empty() {
        let texto = if la.fallo.is_some() { tr(18, "Programs cannot be read") } else if lista.busca.is_empty() { tr(19, "Nothing in this section") } else { tr(20, "No program has that name") };
        centrado(fuente, &mut l, Rect::new(ANCHO_SECC, Y_K, ANCHO_K - ANCHO_SECC, ALTO_FILA_K), Y_K + 30, texto, 14, t.sobre_variante_superficie);
    }
    let y = ALTO_K - PIE_K;
    if t.piel.is_none() {
        l.rellenar(Rect::new(16, y, ANCHO_K - 32, 1), t.variante_contorno);
    }
    // El pie, como el de KDE (S51; pruebas de uso, vuelta 23: no estaba): quién está delante, cuántos programas se ven,
    // y a la derecha bloquear, cerrar sesión, reiniciar y apagar.
    let cuenta = match lista.vistos.iter().filter(|&&i| lista.programas[i].mundo != Mundo::Archivos).count() {
        1 => String::from(tr(22, "1 program")),
        n => trf(23, "{} programs", &[&n]),
    };
    let avatar = Rect::new(20, y + (PIE_K - 36) / 2, 36, 36);
    if !la.persona.is_empty() {
        l.redondeado(avatar, 18, t.contenedor_primario);
        let inicial: String = la.persona.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
        centrado(medio, &mut l, avatar, avatar.y + 24, &inicial, 15, t.sobre_contenedor_primario);
        medio.dibujar(&mut l, avatar.x + 48, y + 26, &la.persona, 14, t.sobre_superficie);
        fuente.dibujar(&mut l, avatar.x + 48, y + 43, &cuenta, 12, t.sobre_variante_superficie);
    } else {
        fuente.dibujar(&mut l, 24, y + 33, &cuenta, 12, t.sobre_variante_superficie);
    }
    for (k, &(modo, s)) in ENERGIA_K.iter().enumerate() {
        let r = Lanzador::boton_pie(k);
        let encima = la.pie_encima == Some(k);
        t.placa(&mut l, r, r.h / 2, (if encima { t.contenedor_alto() } else { t.contenedor() }, 0), false, encima);
        let tinta = if modo == Some(dashos::protocolo::sesiones::MODO_APAGAR) { t.error } else { t.sobre_variante_superficie };
        la.simbolos.pintar(&mut l, r.x + 8, r.y + 8, 20, s, tinta);
    }
}

/// S43: la clave de un programa en `Lanzador::iconos`.
fn clave_icono(e: &Entrada) -> String {
    alloc::format!("{}:{}", e.mundo.marca(), e.clave)
}

/// S43: dónde está el icono de un programa de las cajas, desde la raíz del disco: el `.info` al lado del programa Amiga
/// (`AmigaOS:` es `Amiga/AmigaOS`, donde lo pone el disco) o el PNG del de Linux (`Icons/Linux`, de
/// `caja_linux_invitado.py`). `None` para los de DashOS, que aún no traen icono (la inicial).
fn camino_icono(e: &Entrada) -> Option<String> {
    match e.mundo {
        Mundo::DashOS | Mundo::Archivos => None,
        Mundo::Linux => Some(alloc::format!("Icons/Linux/{}.png", e.clave)),
        Mundo::Amiga => {
            let (vol, resto) = e.clave.split_once(':')?;
            let base = match vol {
                v if v.eq_ignore_ascii_case("AmigaOS") => "Amiga/AmigaOS/",
                v if v.eq_ignore_ascii_case("SYS") => "",
                // S48, punto 7: los de Paq (`Packages:Amiga/...`).
                v if v.eq_ignore_ascii_case("Packages") => "Packages/",
                _ => return None,
            };
            Some(alloc::format!("{}{}.info", base, resto))
        }
    }
}

/// Lee entero `camino` de la raíz `raiz` en la ventana del servicio de archivos: los bytes, o `None` si no está, no
/// cabe en `max` o no contesta.
fn leer_entero(c: &mut Cliente, lectura: u32, raiz: u32, camino: &str, max: usize) -> Option<usize> {
    if camino.len() > 224 {
        return None;
    }
    let mut p = [0u8; a::CABECERA + 224];
    p[0..4].copy_from_slice(&a::LEER_NOMBRE.to_le_bytes());
    p[4..8].copy_from_slice(&raiz.to_le_bytes());
    p[16..24].copy_from_slice(&(max.min(a::VENTANA) as u64).to_le_bytes());
    p[24..28].copy_from_slice(&(camino.len() as u32).to_le_bytes());
    p[32..32 + camino.len()].copy_from_slice(camino.as_bytes());
    let mut r = [0u8; 32];
    if dashos::canal_pedir(ARCHIVOS, &p[..32 + camino.len()], &[]) != 0 || esperar(c, lectura, &mut r, PLAZO_ARCHIVOS_US) != 32 {
        return None;
    }
    let u = |i: usize| u64::from_le_bytes(r[i..i + 8].try_into().unwrap()) as usize;
    (i32::from_le_bytes(r[0..4].try_into().unwrap()) == a::BIEN && u(8) == u(24) && u(8) <= max.min(a::VENTANA)).then(|| u(8))
}

/// La altura del lanzador con `n` programas: hasta `FILAS` filas, y al menos una (para decir que no hay). Se fija al
/// abrirlo: al buscar no cambia.
fn alto_lanzador(n: usize) -> i32 {
    Y_FILAS + n.clamp(1, FILAS) as i32 * ALTO_FILA + 8 + PIE_L
}

/// La fila `k` de las que se ven del lanzador.
fn fila(k: usize) -> Rect {
    Rect::new(8, Y_FILAS + k as i32 * ALTO_FILA, ANCHO_L - 16, ALTO_FILA)
}


/// El campo de buscar de los dos menús (`r`), en una ventana de `ancho`: con piel, un hueco tan ancho como las listas.
fn buscador(l: &mut Lienzo, t: &Tema, r: Rect, ancho: i32) {
    let r = if t.piel.is_some() { Rect::new(8, r.y, ancho - 16, r.h) } else { r };
    t.tarjeta(l, r, [r.h / 2; 4], t.contenedor_alto());
}

/// S50: la fila `r` de una lista, dentro del borde de su hueco si el tema lo tiene.
fn en_hueco(t: &Tema, r: Rect) -> Rect {
    if t.piel.is_some() { Rect::new(r.x + 1, r.y, r.w - 2, r.h) } else { r }
}

fn centrado(f: &mut Fuente, l: &mut Lienzo, r: Rect, base: i32, texto: &str, tam: u32, color: Color) {
    let ancho = f.medir(texto, tam).ancho;
    f.dibujar(l, r.x + (r.w - ancho) / 2, base, texto, tam, color);
}











/// El lanzador, como el de DMS con Material 3: una hoja en el contenedor de superficie con esquinas de 28; arriba la
/// barra de búsqueda (redonda, en el contenedor alto); cada programa en una fila con su icono (la inicial en un
/// cuadrado redondeado del contenedor primario), su nombre y de dónde sale; lo elegido en el contenedor secundario; y
/// abajo, las teclas.
fn pintar_lanzador(px: &mut [u32], la: &Lanzador, t: &Tema, iconos: &Iconos, fuente: &mut Fuente, medio: &mut Fuente) {
    px.fill(0);
    let alto = la.alto;
    let lista = &la.lista;
    let mut l = Lienzo::new(px, ANCHO_L, alto, ANCHO_L as usize);
    t.suelta(&mut l, Rect::new(0, 0, ANCHO_L, alto), 28, t.contenedor(), None);
    buscador(&mut l, t, BUSCADOR, ANCHO_L);
    if let Some(p) = t.piel {
        p.hueco(&mut l, Rect::new(8, Y_FILAS - 1, ANCHO_L - 16, alto - Y_FILAS - PIE_L - 6));
    }
    la.simbolos.pintar(&mut l, BUSCADOR.x + 12, BUSCADOR.y + 16, 24, simbolo::SEARCH, t.sobre_variante_superficie);
    let x = BUSCADOR.x + 52;
    let base = BUSCADOR.y + 34;
    let cursor = if lista.busca.is_empty() {
        fuente.dibujar(&mut l, x + 4, base, tr(24, "Search programs"), 16, t.sobre_variante_superficie);
        x
    } else {
        let visto = que_quepa(fuente, &lista.busca, 16, BUSCADOR.w - 72);
        fuente.dibujar(&mut l, x, base, &visto, 16, t.sobre_superficie);
        x + fuente.medir(&visto, 16).ancho + 1
    };
    l.rellenar(Rect::new(cursor, BUSCADOR.y + 16, 2, 24), t.primario);
    for k in 0..lista.filas {
        let Some(v) = lista.en_fila(k) else { break };
        let r = fila(k);
        let elegido = v == lista.elegido;
        t.fila(&mut l, en_hueco(t, r), 16, elegido, la.encima == Some(v), 20);
        // (Sin piel, lo de la fila elegida va como lo demás: se distingue por su fondo.)
        let (tinta, tinta_de) = t.tintas_de_fila(elegido && t.piel.is_some());
        let entrada = &lista.programas[lista.vistos[v]];
        let (nombre_e, de_e) = textos_entrada(entrada);
        let nombre = &nombre_e;
        let icono = Rect::new(r.x + 12, r.y + 8, 40, 40);
        la.icono(&mut l, icono, entrada, t, iconos, medio, (12, 18, 27));
        let ancho = r.w - 68 - if elegido { 80 } else { 16 };
        // Los de las cajas, sin etiqueta de su caja (lo pidió el usuario el 2026-12-04): solo el nombre.
        let visto = que_quepa(medio, nombre, 16, ancho);
        medio.dibujar(&mut l, r.x + 68, r.y + 25, &visto, 16, tinta);
        let de = que_quepa(fuente, &de_e, 12, ancho);
        fuente.dibujar(&mut l, r.x + 68, r.y + 44, &de, 12, tinta_de);
        if elegido {
            // "Enter" ("Intro") en una etiqueta con contorno.
            let intro = tr(25, "Enter");
            let w = medio.medir(intro, 12).ancho + 16;
            let e = Rect::new(r.x + r.w - 16 - w, r.y + (r.h - 24) / 2, w, 24);
            l.borde(e, 8, 1, if t.piel.is_some() { tinta_de } else { t.contorno });
            centrado(medio, &mut l, e, e.y + 16, intro, 12, tinta_de);
        }
    }
    if lista.vistos.is_empty() {
        let texto = match (la.fallo, lista.programas.is_empty()) {
            (Some(_), _) => tr(18, "Programs cannot be read"),
            (None, true) => tr(26, "No programs"),
            (None, false) => tr(20, "No program has that name"),
        };
        centrado(fuente, &mut l, Rect::new(0, Y_FILAS, ANCHO_L, ALTO_FILA), Y_FILAS + 33, texto, 14, t.sobre_variante_superficie);
    }
    // El pie: una línea fina y las teclas, y cuántos casan.
    let y = alto - PIE_L;
    if t.piel.is_none() {
        l.rellenar(Rect::new(24, y, ANCHO_L - 48, 1), t.variante_contorno);
    }
    fuente.dibujar(&mut l, 24, y + 31, tr(27, "Arrows: choose · Enter: open · Esc: close"), 12, t.sobre_variante_superficie);
    let cuenta = match lista.vistos.len() {
        1 => String::from(tr(22, "1 program")),
        n => trf(23, "{} programs", &[&n]),
    };
    let w = fuente.medir(&cuenta, 12).ancho;
    fuente.dibujar(&mut l, ANCHO_L - 24 - w, y + 31, &cuenta, 12, t.sobre_variante_superficie);
}

/// Espera la respuesta de otro servicio por `lectura` sin dejar de recoger lo que mande el compositor (que suelta a
/// quien no lee): los eventos quedan guardados para después. Los bytes leídos, o un error.
fn esperar(c: &mut Cliente, lectura: u32, buf: &mut [u8], plazo_us: u64) -> i64 {
    let hasta = dashos::ahora_us() + plazo_us;
    loop {
        let n = dashos::canal_leer_plazo(lectura, buf, &mut [], 20_000).0;
        if n != dashos::E_PLAZO {
            return n;
        }
        while c.recoger() {}
        if dashos::ahora_us() >= hasta {
            return dashos::E_PLAZO;
        }
    }
}

/// Todo es una caja, tarea 3: los programas que tiene instalados la caja Linux, con sus iconos (`PROGRAMAS_LINUX`, por
/// `sesiones`). Nada si la caja no está en marcha o aún no lo sabe.
fn programas_linux(c: &mut Cliente) -> Option<(Vec<Entrada>, Vec<(String, kit::imagen::Imagen)>)> {
    let (lectura, suyo) = dashos::canal_crear();
    if dashos::canal_pedir(SESIONES, &s::PROGRAMAS_LINUX.to_le_bytes(), &[suyo]) != 0 {
        dashos::cerrar(lectura);
        return None;
    }
    let hasta = dashos::ahora_us() + PLAZO_PROGRAMAS_LINUX_US;
    let mut r = [0u8; 8];
    let mut ll = [0u32; 1];
    let (n, k) = loop {
        let (n, k, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 20_000);
        if n != dashos::E_PLAZO || dashos::ahora_us() >= hasta {
            break (n, k);
        }
        while c.recoger() {}
    };
    dashos::cerrar(lectura);
    if n != 8 || k != 1 || i32::from_le_bytes(r[0..4].try_into().unwrap()) != 0 {
        if k == 1 {
            dashos::cerrar(ll[0]);
        }
        return None;
    }
    let largo = u32::from_le_bytes(r[4..8].try_into().unwrap()) as usize;
    if largo > MAX_PROGRAMAS_LINUX || dashos::memoria_proyectar(ll[0], VA_PROGRAMAS_LINUX, false) != 0 {
        dashos::cerrar(ll[0]);
        return None;
    }
    dashos::cerrar(ll[0]);
    // SAFETY: la memoria que da la caja, proyectada aquí para leer, de al menos `largo` bytes (lo dice ella).
    let b = unsafe { core::slice::from_raw_parts(VA_PROGRAMAS_LINUX as *const u8, largo) };
    let r = s::lista_programas_linux(b).map(|(lista, iconos)| {
        let entradas = lanzador_lista::de_linux(lista);
        let imgs = iconos.filter_map(|(id, png)| Some((String::from(id), kit::png::leer(png, 512 * 512).ok()?))).collect();
        (entradas, imgs)
    });
    dashos::memoria_quitar(VA_PROGRAMAS_LINUX);
    r
}

/// Los programas de `Programs/` (la raíz de la barra en el servicio de archivos): los ficheros que se pueden ejecutar
/// y que `sesiones` le dejaría lanzar, por nombre. S43: y los de las cajas, de sus listas en los ajustes del sistema
/// (la raíz 1, `SYS:Prefs`, solo para leer): `Menu/Amiga` y `Menu/Linux`. Sin ellas, solo los de DashOS.
/// S51, parte 2: la clave del icono de un programa de la barra de tareas (la de su entrada, sin los argumentos de los
/// Amiga).
fn clave_tarea(t: &lanzador_lista::EnBarra) -> String {
    let mut e = t.entrada();
    if e.mundo == Mundo::Amiga {
        e.clave = String::from(e.clave.split_whitespace().next().unwrap_or(""));
    }
    clave_icono(&e)
}

/// S51, parte 2: los iconos de la barra de tareas, por orden (los que tienen; `Tarea::icono` es su sitio aquí).
fn imagenes_tareas(b: &Barra) -> Vec<&kit::imagen::Imagen> {
    b.tareas.iter().filter_map(|t| b.iconos.get(&clave_tarea(t)).and_then(|x| x.as_ref())).collect()
}

/// S51, parte 2: si alguna barra lleva la barra de tareas (`dock` o `programas`).
fn con_tareas(b: &Barra) -> bool {
    b.cfg.barras.iter().any(|x| x.activa && x.zonas.iter().flatten().any(|w| w.se_ve() && (w.id == "dock" || w.id == "running_apps")))
}

/// S51, parte 2: rehace los programas de la barra de tareas (los favoritos y las ventanas), lee los iconos que falten
/// y los pone para pintar. Devuelve si cambió lo que se ve.
fn poner_tareas(c: &mut Cliente, b: &mut Barra) -> bool {
    b.tareas = lanzador_lista::en_barra(&b.cfg.favoritos, &b.ventanas);
    if con_tareas(b) {
        let faltan: Vec<Entrada> = b
            .tareas
            .iter()
            .filter(|t| !b.iconos.contains_key(&clave_tarea(t)))
            .map(|t| {
                let mut e = t.entrada();
                if e.mundo == Mundo::Amiga {
                    e.clave = String::from(e.clave.split_whitespace().next().unwrap_or(""));
                }
                e
            })
            .filter(|e| e.mundo != Mundo::DashOS)
            .collect();
        if !faltan.is_empty() && let Ok(lectura) = abrir_archivos() {
            let (leidos, sin) = leer_iconos(c, lectura, &mut b.iconos, &faltan);
            cerrar_archivos(lectura);
            println!("  [barra] iconos de la barra de tareas: {} leídos, {} sin icono", leidos, sin);
        }
    }
    let mut k = 0;
    let nuevas: Vec<barra_widgets::Tarea> = b
        .tareas
        .iter()
        .map(|t| {
            let icono = matches!(b.iconos.get(&clave_tarea(t)), Some(Some(_))).then(|| {
                k += 1;
                k - 1
            });
            let nombre = t.nombre();
            let titulo = t.ventanas.iter().find(|v| v.2).or(t.ventanas.first()).map(|v| v.1.as_str()).filter(|x| !x.is_empty()).unwrap_or(nombre);
            barra_widgets::Tarea {
                inicial: nombre.chars().next().map_or(String::from("?"), |c| c.to_uppercase().collect()),
                texto: String::from(titulo),
                abierto: !t.ventanas.is_empty(),
                activo: t.activo(),
                icono,
            }
        })
        .collect();
    let cambia = nuevas != b.d.tareas;
    b.d.tareas = nuevas;
    cambia
}

/// Una sesión con el servicio de archivos, con su ventana en `VA_ARCHIVOS`: el canal por el que contesta. Se cierra
/// con `cerrar_archivos`.
fn abrir_archivos() -> Result<u32, &'static str> {
    let (lectura, suyo) = dashos::canal_crear();
    let mut cab = [0u8; a::CABECERA];
    cab[0..4].copy_from_slice(&a::SESION.to_le_bytes());
    let mut r = [0u8; 32];
    let mut ll = [0u32; 1];
    let (n, k, _) = if dashos::canal_pedir(ARCHIVOS, &cab, &[suyo]) == 0 {
        dashos::canal_leer_plazo(lectura, &mut r, &mut ll, PLAZO_ARCHIVOS_US)
    } else {
        (-1, 0, 0)
    };
    if n != 32 || k != 1 || dashos::memoria_proyectar(ll[0], VA_ARCHIVOS, false) != 0 {
        if k == 1 {
            dashos::cerrar(ll[0]);
        }
        dashos::cerrar(lectura);
        return Err("sin servicio de archivos");
    }
    dashos::cerrar(ll[0]);
    Ok(lectura)
}

fn cerrar_archivos(lectura: u32) {
    dashos::memoria_quitar(VA_ARCHIVOS);
    dashos::cerrar(lectura);
}

/// Los iconos de los programas de las cajas que aún no se leyeron (como mucho `MAX_ICONOS`, por la memoria): (leídos,
/// sin icono).
fn leer_iconos(c: &mut Cliente, lectura: u32, iconos: &mut alloc::collections::BTreeMap<String, Option<kit::imagen::Imagen>>, entradas: &[Entrada]) -> (u32, u32) {
    let (mut leidos_ahora, mut sin) = (0, 0);
    for e in entradas {
        let clave = clave_icono(e);
        if iconos.len() >= MAX_ICONOS || iconos.contains_key(&clave) {
            continue;
        }
        let Some(camino) = camino_icono(e) else { continue };
        let img = leer_entero(c, lectura, RAIZ_DISCO, &camino, a::VENTANA).and_then(|n| {
            let v = unsafe { core::slice::from_raw_parts(VA_ARCHIVOS as *const u8, n) };
            match e.mundo {
                Mundo::Linux => kit::png::leer(v, 512 * 512).ok(),
                _ => iconos_cajas::amiga::leer(v).ok().map(|ic| ic.normal),
            }
        });
        if img.is_some() { leidos_ahora += 1 } else { sin += 1 }
        iconos.insert(clave, img);
    }
    (leidos_ahora, sin)
}

fn listar(c: &mut Cliente, iconos: &mut alloc::collections::BTreeMap<String, Option<kit::imagen::Imagen>>) -> Result<Vec<Entrada>, &'static str> {
    let lectura = abrir_archivos()?;
    let mut programas = Vec::new();
    let mut desde = 0u64;
    let mut resultado = Ok(());
    loop {
        let mut p = [0u8; a::CABECERA];
        p[0..4].copy_from_slice(&a::LISTAR.to_le_bytes());
        p[8..16].copy_from_slice(&desde.to_le_bytes());
        let mut r = [0u8; 32];
        if dashos::canal_pedir(ARCHIVOS, &p, &[]) != 0 || esperar(c, lectura, &mut r, PLAZO_ARCHIVOS_US) != 32 {
            resultado = Err("archivos no contesta");
            break;
        }
        let estado = i32::from_le_bytes(r[0..4].try_into().unwrap());
        let u64_en = |i: usize| u64::from_le_bytes(r[i..i + 8].try_into().unwrap());
        let (cuantos, siguiente, bytes) = (u64_en(8), u64_en(16), u64_en(24));
        if estado != a::BIEN {
            resultado = Err("no se puede listar");
            break;
        }
        let v = unsafe { core::slice::from_raw_parts(VA_ARCHIVOS as *const u8, (bytes as usize).min(a::VENTANA)) };
        let mut off = 0;
        for _ in 0..cuantos {
            if off + 24 > v.len() {
                break;
            }
            let modo = u16::from_le_bytes([v[off + 16], v[off + 17]]);
            let (tipo, largo, largo_com) = (v[off + 18], v[off + 19] as usize, v[off + 22] as usize);
            let total = 24 + largo + largo_com;
            if off + total > v.len() {
                break;
            }
            let nombre = &v[off + 24..off + 24 + largo];
            if tipo == a::FICHERO && modo & 0o111 != 0 && lanzables::nombre_valido(nombre)
                && let Ok(n) = core::str::from_utf8(nombre)
            {
                programas.push(String::from(n));
            }
            off += total.next_multiple_of(8);
        }
        if siguiente == u64::MAX || cuantos == 0 || programas.len() >= MAX_PROGRAMAS {
            break;
        }
        desde = siguiente;
    }
    // El Shell nativo no está en `Programs/` sino en `SYS:System` (S4b): va en la lista con su nombre.
    if !programas.iter().any(|p| p == lanzables::NOMBRE_SHELL) {
        programas.push(String::from(lanzables::NOMBRE_SHELL));
    }
    let mut entradas: Vec<Entrada> = programas.iter().map(|p| Entrada::dashos(p)).collect();
    // Pruebas de uso, vuelta 13: el explorador tampoco está en `Programs/` (va siempre en marcha).
    entradas.push(Entrada::explorador(tr(70, "Files")));
    entradas.push(Entrada::ajustes(tr(71, "Settings")));
    for (camino, leer) in [
        ("Menu/Amiga", lanzador_lista::de_amiga as fn(&str) -> Vec<Entrada>),
        ("Menu/Linux", lanzador_lista::de_linux),
    ] {
        let Some(leidos) = leer_entero(c, lectura, RAIZ_PREFS, camino, MAX_LISTA_CAJA) else { continue };
        let v = unsafe { core::slice::from_raw_parts(VA_ARCHIVOS as *const u8, leidos) };
        let antes = entradas.len();
        entradas.extend(leer(&String::from_utf8_lossy(v)));
        println!("  [barra] {}: {} programas", camino, entradas.len() - antes);
    }
    // S48, punto 7: los programas Amiga que instaló Paq para todos (`Packages:Paq/Amiga`, que escribe Paq con el mismo
    // formato), del disco entero.
    if let Some(leidos) = leer_entero(c, lectura, RAIZ_DISCO, "Packages/Paq/Amiga", MAX_LISTA_CAJA) {
        let v = unsafe { core::slice::from_raw_parts(VA_ARCHIVOS as *const u8, leidos) };
        let antes = entradas.len();
        entradas.extend(lanzador_lista::de_amiga(&String::from_utf8_lossy(v)));
        println!("  [barra] Packages:Paq/Amiga: {} programas", entradas.len() - antes);
    }
    // Todo es una caja, tarea 3: si la caja Linux está en marcha, sus programas de verdad (los que tiene instalados
    // ahora, con sus iconos) en vez de la lista de cuando se hizo la imagen.
    if let Some((de_linux, iconos_linux)) = programas_linux(c) {
        entradas.retain(|e| e.mundo != Mundo::Linux);
        let n = de_linux.len();
        entradas.extend(de_linux);
        let mut nuevos = 0;
        for (id, img) in iconos_linux {
            let clave = alloc::format!("{}:{}", Mundo::Linux.marca(), id);
            if iconos.get(&clave).is_none_or(|i| i.is_none()) && (iconos.len() < MAX_ICONOS || iconos.contains_key(&clave)) {
                iconos.insert(clave, Some(img));
                nuevos += 1;
            }
        }
        println!("  [barra] la caja Linux tiene {} programas; {} iconos nuevos", n, nuevos);
    }
    // S43: los iconos de los de las cajas que aún no se leyeron (como mucho `MAX_ICONOS`, por la memoria).
    let (leidos_ahora, sin) = leer_iconos(c, lectura, iconos, &entradas);
    if leidos_ahora + sin > 0 {
        println!("  [barra] iconos de las cajas: {} leídos, {} sin icono", leidos_ahora, sin);
    }
    cerrar_archivos(lectura);
    resultado.map(|_| entradas)
}

/// Pide a `sesiones` que lance `Programs/<nombre>` (como quien está delante): su estado y el número del proceso.
fn lanzar(c: &mut Cliente, nombre: &str) -> (i32, u64) {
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
    let n = if dashos::canal_pedir(SESIONES, &p, &[suyo]) == 0 { esperar(c, lectura, &mut r, PLAZO_LANZAR_US) } else { -1 };
    dashos::cerrar(lectura);
    if n == 12 { (i32::from_le_bytes(r[0..4].try_into().unwrap()), u64::from_le_bytes(r[4..12].try_into().unwrap())) } else { (i32::MIN, 0) }
}

/// S43: pide a `sesiones` que una caja abra un programa (`LANZAR_AMIGA` con su ruta de dos, o `LANZAR_LINUX` con el
/// nombre de su `.desktop`), como el dock. El estado; si la caja aún arranca, `sesiones` lo guarda hasta que esté.
/// Una ventana del explorador en `Home:` (pruebas de uso, vuelta 13): `BUSCAR_ARCHIVOS` sin texto, por `sesiones` al
/// explorador de quien está delante. El explorador no se lanza: va siempre en marcha.
fn abrir_explorador(c: &mut Cliente) -> i32 {
    lanzar_caja(c, s::BUSCAR_ARCHIVOS, "")
}

fn lanzar_caja(c: &mut Cliente, orden: u32, ruta: &str) -> i32 {
    let n = ruta.len().min(s::MAX_CAMINO_AMIGA);
    let mut p = Vec::with_capacity(8 + n);
    p.extend_from_slice(&orden.to_le_bytes());
    p.extend_from_slice(&(n as u32).to_le_bytes());
    p.extend_from_slice(&ruta.as_bytes()[..n]);
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 4];
    let leido = if dashos::canal_pedir(SESIONES, &p, &[suyo]) == 0 { esperar(c, lectura, &mut r, PLAZO_LANZAR_US) } else { -1 };
    dashos::cerrar(lectura);
    if leido == 4 { i32::from_le_bytes(r) } else { i32::MIN }
}

/// Trasfondo: el desplegable de los procesos, mientras se ve. S27, oleada 6: el monitor de procesos de DMS
/// (`procesos_vista`).
struct Procesos {
    hoja: Option<Lamina>,
    listo: bool,
    mon: procesos_vista::Monitor,
    /// Quién está delante (lo suyo va con su nombre en la columna del usuario).
    delante: String,
}

/// La CPU de la máquina y la memoria en uso, en décimas (llamada 29: nada de otros procesos).
fn medir_uso(m: &mut monitor::Medidor) -> (Option<u32>, Option<u32>) {
    let presentes = dashos::medir(14, 0).max(0) as u64;
    let ociosos: [Option<u64>; monitor::MAX_NUCLEOS] = core::array::from_fn(|n| {
        let v = dashos::medir(3, n as u64);
        (presentes & (1 << n) != 0 && v >= 0).then_some(v as u64)
    });
    m.nucleos(presentes, &ociosos, dashos::ahora_us());
    m.memoria(dashos::medir(5, 0).max(0) as u64, dashos::medir(6, 0).max(0) as u64);
    (m.total.ultimo(), m.memoria_hist.ultimo())
}

/// Los procesos que deja ver `sesiones` (`MONITOR`, todas las páginas). `false` si no contesta.
fn medir_procesos(m: &mut monitor::Medidor) -> bool {
    let mut entradas = Vec::new();
    let mut total = usize::MAX;
    while entradas.len() < total && entradas.len() < 256 {
        let mut p = [0u8; 8];
        p[0..4].copy_from_slice(&s::MONITOR.to_le_bytes());
        p[4..8].copy_from_slice(&(entradas.len() as u32).to_le_bytes());
        let (lectura, suyo) = dashos::canal_crear();
        let mut r = [0u8; 256];
        let n = if dashos::canal_pedir(SESIONES, &p, &[suyo]) == 0 { dashos::canal_leer_plazo(lectura, &mut r, &mut [], 1_000_000).0 } else { -1 };
        dashos::cerrar(lectura);
        match (n > 0).then(|| monitor::leer_pagina(&r[..n as usize])).flatten() {
            Some((t, v)) if !v.is_empty() => {
                total = t;
                entradas.extend(v);
            }
            Some(_) => break,
            None => return false,
        }
    }
    m.procesos(entradas, dashos::ahora_us());
    true
}

/// La cabecera del monitor (`ProcessSystemHeader` de DMS): el sistema, cuánto lleva encendido y cuántos procesos.
fn cabecera_procesos(m: &monitor::Medidor) -> String {
    let min = dashos::ahora_us() / 60_000_000;
    let encendido = if min < 60 { alloc::format!("{} min", min) } else { alloc::format!("{} h {} min", min / 60, min % 60) };
    let n: u32 = m.vistos.iter().map(|v| v.e.cuantos.max(1)).sum();
    trf(69, "DashOS · up {} · {} processes", &[&encendido, &n])
}

fn pantalla_procesos(c: &mut Cliente, p: &mut Procesos, m: &monitor::Medidor, t: &Tema, fuente: &mut Fuente, medio: &mut Fuente, sim: &Simbolos) {
    let alto = p.mon.alto;
    let Some(hoja) = p.hoja.as_mut() else { return };
    let px = hoja.px((ANCHO_P * alto) as usize);
    p.mon.pintar(px, m, t, fuente, medio, sim, &cabecera_procesos(m));
    let mut e = Escritor::new();
    e.empezar(SUP_PROC, wl_surface::req::ATTACH).uint(BUFER_PROC).int(0).int(0).fin();
    e.empezar(SUP_PROC, wl_surface::req::DAMAGE).int(0).int(0).int(ANCHO_P).int(alto).fin();
    e.empezar(SUP_PROC, wl_surface::req::COMMIT).fin();
    c.mandar(&e);
}

/// Abre el monitor bajo la píldora (`r`): mide dos veces (un cuarto de segundo entre una y otra) para tener ya el uso
/// de cada uno. Se lleva el teclado (el buscador, como en DMS).
fn abrir_procesos(c: &mut Cliente, b: &mut Barra, p: &mut Procesos, m: &mut monitor::Medidor, ancla: Ancla, alto_util: i32) {
    let ok = medir_procesos(m);
    dashos::dormir_us(250_000);
    (b.d.cpu, b.d.memoria) = medir_uso(m);
    let ok = ok && medir_procesos(m);
    p.delante = quien_delante(c);
    p.mon = procesos_vista::Monitor::nuevo(alto_util);
    p.mon.sin_datos = !ok;
    p.mon.poner(m, &p.delante);
    let mut e = Escritor::new();
    let Some(hoja) = Lamina::nueva(&mut e, (ANCHO_P * ALTO_P_MAX * 4) as usize, VA_P, POOL_P) else {
        println!("  [barra] sin memoria para los procesos");
        return;
    };
    p.hoja = Some(hoja);
    p.listo = false;
    b.d.procesos_abierto = true;
    let alto = p.mon.alto;
    e.empezar(POOL_P, wl_shm_pool::req::CREATE_BUFFER).uint(BUFER_PROC).int(0).int(ANCHO_P).int(alto).int(ANCHO_P * 4).uint(0).fin();
    e.empezar(COMPOSITOR, wl_compositor::req::CREATE_SURFACE).uint(SUP_PROC).fin();
    e.empezar(CAPAS, zwlr_layer_shell_v1::req::GET_LAYER_SURFACE).uint(CAPA_PROC).uint(SUP_PROC).uint(ancla.salida).uint(2).texto(Some("procesos")).fin();
    e.empezar(CAPA_PROC, zwlr_layer_surface_v1::req::SET_SIZE).uint(ANCHO_P as u32).uint(alto as u32).fin();
    ancla_capa(&mut e, CAPA_PROC, &ancla);
    e.empezar(CAPA_PROC, zwlr_layer_surface_v1::req::SET_KEYBOARD_INTERACTIVITY).uint(1).fin();
    e.empezar(SUP_PROC, wl_surface::req::COMMIT).fin();
    c.mandar(&e);
    let nombres: Vec<String> = m.los_que_mas(6).iter().map(|v| match v.e.pastilla() {
        Some(x) => alloc::format!("{} [{}]", v.e.titulo(), x),
        None => v.e.titulo(),
    }).collect();
    let (bx, by) = p.mon.sitio_monitor();
    println!("  [barra] procesos abiertos: {} filas{}: {}; abrir el monitor en ({}, {})", m.vistos.len(), if ok { "" } else { " (sesiones no contesta)" }, nombres.join(", "), bx, by);
}

fn cerrar_procesos(c: &mut Cliente, b: &mut Barra, p: &mut Procesos) {
    if !b.d.procesos_abierto {
        return;
    }
    let mut e = Escritor::new();
    e.empezar(CAPA_PROC, zwlr_layer_surface_v1::req::DESTROY).fin();
    e.empezar(SUP_PROC, wl_surface::req::DESTROY).fin();
    e.empezar(BUFER_PROC, wl_buffer::req::DESTROY).fin();
    if let Some(h) = p.hoja.take() {
        h.soltar(&mut e);
    }
    c.mandar(&e);
    p.listo = false;
    b.d.procesos_abierto = false;
    println!("  [barra] procesos cerrados");
}

/// S27, oleada 6: lo que pidió el monitor de procesos (una tecla o un clic). `true` si hay que repintar las barras (se
/// cerró).
#[allow(clippy::too_many_arguments)]
fn hecho_procesos(c: &mut Cliente, b: &mut Barra, p: &mut Procesos, med: &mut monitor::Medidor, hecho: procesos_vista::Hecho, fuente: &mut Fuente, medio: &mut Fuente) -> bool {
    use procesos_vista::Hecho;
    match hecho {
        Hecho::Nada => false,
        Hecho::Repintar => {
            if p.listo {
                pantalla_procesos(c, p, med, &b.tema, fuente, medio, &b.simbolos);
            }
            false
        }
        Hecho::CerrarVentana => {
            cerrar_procesos(c, b, p);
            true
        }
        Hecho::AbrirMonitor => {
            let r = dashos::canal_pedir(CENTRO, b"abrir monitor", &[]);
            println!("  [barra] abre el monitor del sistema: {}", r);
            cerrar_procesos(c, b, p);
            true
        }
        Hecho::Cerrar(x) => {
            let nombre = p.mon.nombre_elegido();
            let dicho = cerrar_proceso(c, x, &nombre);
            p.mon.mensaje = Some(dicho);
            p.mon.lista.elegida = None;
            p.mon.sin_datos = !medir_procesos(med);
            p.mon.poner(med, &p.delante);
            if p.listo {
                pantalla_procesos(c, p, med, &b.tema, fuente, medio, &b.simbolos);
            }
            false
        }
    }
}

/// Donde se ve un momento la memoria con la lista de una tanda (se copia y se quita).
const VA_TANDA: usize = VA + (12 << 32);

/// S27, oleada 6: cierra el proceso `marca` desde el monitor: si es de quien está delante, con `MATAR`; si no (un
/// programa del escritorio, una caja del sistema), con la acción "matar" de la tanda de administrador (la ventana del
/// sistema pide la contraseña de un administrador). Mientras espera, sigue leyendo al compositor. Lo que pasó, en llano.
fn cerrar_proceso(c: &mut Cliente, cerrar: procesos_lista::Cerrar, nombre: &str) -> String {
    use procesos_lista::Cerrar;
    let (marca, admin) = match cerrar {
        Cerrar::Propio(m) => (m, false),
        Cerrar::Administrador(m) => (m, true),
        Cerrar::NoSe => return String::from(tr(28, "A total cannot be closed")),
    };
    if !admin {
        let mut p = [0u8; 12];
        p[0..4].copy_from_slice(&s::MATAR.to_le_bytes());
        p[4..12].copy_from_slice(&marca.to_le_bytes());
        let (lectura, suyo) = dashos::canal_crear();
        let mut r = [0u8; 4];
        let n = if dashos::canal_pedir(SESIONES, &p, &[suyo]) == 0 { esperar(c, lectura, &mut r, 2_000_000) } else { -1 };
        dashos::cerrar(lectura);
        let estado = if n == 4 { i32::from_le_bytes(r) } else { i32::MIN };
        println!("  [barra] monitor: cerrar {} (proceso {}): {}", nombre, marca, estado);
        return match estado {
            s::BIEN => trf(29, "{}: closed", &[&nombre]),
            s::NO_EXISTE => trf(30, "{} is no longer there", &[&nombre]),
            s::PROTEGIDO => trf(31, "{}: an administrator is needed", &[&nombre]),
            _ => String::from(tr(32, "sesiones does not answer")),
        };
    }
    // La tanda: una acción, "kill <marca>", en una memoria que `sesiones` copia.
    let lista = alloc::format!("kill {}\n", marca);
    let mem = dashos::memoria_crear(lista.len());
    if (mem as i32) <= 0 || dashos::memoria_proyectar(mem, VA_TANDA, true) != 0 {
        if (mem as i32) > 0 {
            dashos::cerrar(mem);
        }
        return String::from(tr(33, "No memory to ask for it"));
    }
    // SAFETY: recién proyectada aquí con al menos `lista.len()` bytes; se quita en la línea siguiente.
    unsafe { core::slice::from_raw_parts_mut(VA_TANDA as *mut u8, lista.len()) }.copy_from_slice(lista.as_bytes());
    dashos::memoria_quitar(VA_TANDA);
    let (lectura, suyo) = dashos::canal_crear();
    let mut m = [0u8; 8];
    m[0..4].copy_from_slice(&s::TANDA.to_le_bytes());
    m[4..8].copy_from_slice(&(lista.len() as u32).to_le_bytes());
    let mut r = [0u8; 256];
    let n = if dashos::canal_pedir(SESIONES, &m, &[suyo, mem]) == 0 {
        // Hasta que la persona conteste en la ventana del sistema (dos minutos y un poco más).
        esperar(c, lectura, &mut r, 160_000_000)
    } else {
        dashos::cerrar(suyo);
        dashos::cerrar(mem);
        -1
    };
    dashos::cerrar(lectura);
    let res = dashos::tanda::Resultado::de_bytes(&r[..n.max(0) as usize]);
    let (estado, hechas) = res.map_or((i32::MIN, 0), |x| (x.estado, x.hechas));
    println!("  [barra] monitor: cerrar {} (proceso {}) como administrador: {} ({} hechas)", nombre, marca, estado, hechas);
    if estado == 0 && hechas >= 1 { trf(29, "{}: closed", &[&nombre]) } else { trf(34, "{}: it was not closed", &[&nombre]) }
}

/// S27: quién está delante, de `sesiones` (vacío si no hay nadie o no contesta), para el Dash.
fn quien_delante(c: &mut Cliente) -> String {
    let (lectura, escritura) = dashos::canal_crear();
    let mut r = [0u8; s::LARGO_DELANTE];
    let n = if dashos::canal_pedir(SESIONES, &s::DELANTE.to_le_bytes(), &[escritura]) == 0 { esperar(c, lectura, &mut r, 300_000) } else { -1 };
    dashos::cerrar(lectura);
    if n != s::LARGO_DELANTE as i64 || r[..4] != [0; 4] {
        return String::new();
    }
    let fin = r[4..].iter().position(|&b| b == 0).unwrap_or(16);
    core::str::from_utf8(&r[4..4 + fin]).map(|t| t.chars().filter(|c| !c.is_control()).collect()).unwrap_or_default()
}

/// S10: dónde cae el ratón para los menús: la barra, lo desplegado u otra cosa.
fn donde_menus(sobre: u32, barra: Option<u32>) -> barra_menus::Donde {
    match sobre {
        s if Some(s) == barra => barra_menus::Donde::Barra,
        s if barra_menus::es_suya(s) => barra_menus::Donde::Menu(s),
        _ => barra_menus::Donde::Otro,
    }
}

/// S13: la zona horaria (su puesto en `zona::ZONAS`; 0 es UTC). La pone `leer_zona` al arrancar.
static ZONA: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

fn zona_de_ahora() -> &'static zona::Zona {
    zona::ZONAS.get(ZONA.load(core::sync::atomic::Ordering::Relaxed)).unwrap_or(&zona::UTC)
}

/// S13: lee la zona horaria de `Prefs/timezone` (una línea con su nombre, como "Europe/Madrid"), por la raíz 1 de la barra
/// en el servicio de archivos (los ajustes del sistema, solo para leer). Si no hay fichero, no se entiende o la zona no
/// está en la tabla, se queda UTC. Devuelve el porqué si no se pudo.
fn leer_zona() -> Result<(), &'static str> {
    let (lectura, suyo) = dashos::canal_crear();
    let mut cab = [0u8; a::CABECERA];
    cab[0..4].copy_from_slice(&a::SESION.to_le_bytes());
    let mut r = [0u8; 32];
    let mut ll = [0u32; 1];
    let (n, k, _) = if dashos::canal_pedir(ARCHIVOS, &cab, &[suyo]) == 0 {
        dashos::canal_leer_plazo(lectura, &mut r, &mut ll, PLAZO_ARCHIVOS_US)
    } else {
        (-1, 0, 0)
    };
    if n != 32 || k != 1 || dashos::memoria_proyectar(ll[0], VA_ARCHIVOS, false) != 0 {
        if n >= 0 && k == 1 {
            dashos::cerrar(ll[0]);
        }
        dashos::cerrar(lectura);
        return Err("sin servicio de archivos");
    }
    dashos::cerrar(ll[0]);
    // Una orden: estado, asa y el primer número de la respuesta.
    let pedir = |orden: u32, asa: u32, y: u64, nombre: &str| -> (i32, u32, u64) {
        let mut p = [0u8; a::CABECERA + 16];
        p[0..4].copy_from_slice(&orden.to_le_bytes());
        p[4..8].copy_from_slice(&asa.to_le_bytes());
        p[16..24].copy_from_slice(&y.to_le_bytes());
        p[24..28].copy_from_slice(&(nombre.len() as u32).to_le_bytes());
        p[32..32 + nombre.len()].copy_from_slice(nombre.as_bytes());
        let mut r = [0u8; 32];
        if dashos::canal_pedir(ARCHIVOS, &p[..32 + nombre.len()], &[]) != 0 || dashos::canal_leer_plazo(lectura, &mut r, &mut [], PLAZO_ARCHIVOS_US).0 != 32 {
            return (-1, 0, 0);
        }
        (i32::from_le_bytes(r[0..4].try_into().unwrap()), u32::from_le_bytes(r[4..8].try_into().unwrap()), u64::from_le_bytes(r[8..16].try_into().unwrap()))
    };
    let mut resultado = Err("no hay Prefs/timezone");
    // La raíz 1: `Prefs` del disco del sistema.
    let (e, asa, tam) = pedir(a::BUSCAR, 1, 0, "timezone");
    if e == a::BIEN {
        let (e, _, leidos) = pedir(a::LEER, asa, tam.min(64), "");
        resultado = Err("Prefs/timezone no se lee");
        if e == a::BIEN {
            let v = unsafe { core::slice::from_raw_parts(VA_ARCHIVOS as *const u8, (leidos as usize).min(64)) };
            // Lo mismo que el panel del escritorio de `fondo` (`fondo_panel::leer_zona`).
            resultado = match zona::de_fichero(v).and_then(|z| zona::ZONAS.iter().position(|x| x.nombre == z.nombre)) {
                Some(i) => {
                    ZONA.store(i, core::sync::atomic::Ordering::Relaxed);
                    Ok(())
                }
                None => Err("la zona de Prefs/timezone no está en la tabla"),
            };
        }
        pedir(a::CERRAR, asa, 0, "");
    }
    dashos::memoria_quitar(VA_ARCHIVOS);
    dashos::cerrar(lectura);
    resultado
}

/// La fecha y la hora de ahora en la zona horaria (`ZONA`), si se sabe la hora.
fn hora_ahora() -> Option<reloj::Fecha> {
    let ns = dashos::hora_ns();
    (ns > 0).then(|| reloj::fecha(zona::local_ns(zona_de_ahora(), ns)))
}

/// Cuánto falta para el próximo minuto (o 10 s si no se sabe la hora), en microsegundos.
fn hasta_el_minuto() -> u64 {
    let ns = dashos::hora_ns();
    if ns == 0 { 10_000_000 } else { 60_000_000 - (ns / 1000) % 60_000_000 + 50_000 }
}

/// Todo lo de las barras: los monitores y una capa por cada barra en cada monitor donde va.
struct Barras {
    salidas: Vec<Salida>,
    inst: Vec<Inst>,
    /// Por qué hueco se empieza a buscar sitio para una barra nueva: el siguiente al último que se dio. Así una que se
    /// rehace (S50: al llegar el tema) no estrena los objetos de la que se acaba de quitar, a los que aún le puede
    /// venir de camino un `configure`.
    hueco: usize,
    /// La vez de la configuración que se leyó.
    vez: u32,
    /// Ya se dijo dónde están los botones (para las pruebas: una vez).
    dicho: bool,
}

/// Los nombres de los monitores que ya dijeron el suyo.
fn nombres_salidas(bs: &Barras) -> Vec<String> {
    bs.salidas.iter().filter(|s| s.lista).map(|s| s.nombre.clone()).collect()
}

/// Pone en pantalla lo que dice la configuración: quita las capas que sobran o que cambiaron de forma y crea las que
/// faltan (en caliente: lo demás solo se repinta).
fn reconciliar(c: &mut Cliente, b: &Barra, bs: &mut Barras) {
    let nombres_s = nombres_salidas(bs);
    let nombres: Vec<&str> = nombres_s.iter().map(String::as_str).collect();
    let mut quiero: Vec<(String, usize, (Posicion, i32, i32, i32, i32, i32))> = Vec::new();
    for cb in b.cfg.barras.iter().filter(|cb| cb.activa && cb.visible) {
        for (k, s) in bs.salidas.iter().enumerate().filter(|(_, s)| s.lista) {
            if cb.en_monitor(&s.nombre, &nombres) && quiero.len() < MAX_INST {
                quiero.push((cb.id.clone(), k, firma_de(&b.cfg, cb, s, &nombres)));
            }
        }
        for falta in cb.monitores_que_faltan(&nombres) {
            println!("  [barra] la barra {} pide el monitor {}, que no está", cb.id, falta);
        }
    }
    let mut e = Escritor::new();
    let mut quitadas = 0;
    let salidas = &bs.salidas;
    bs.inst.retain_mut(|i| {
        let vale = quiero.iter().any(|q| q.0 == i.barra && salidas.get(q.1).is_some_and(|s| s.global == i.salida) && q.2 == i.firma);
        if !vale {
            destruir_inst(&mut e, i);
            quitadas += 1;
        }
        vale
    });
    let mut nuevas = 0;
    for (id, k, firma) in quiero {
        let s = &bs.salidas[k];
        if bs.inst.iter().any(|i| i.barra == id && i.salida == s.global) {
            continue;
        }
        let Some(slot) = (0..MAX_INST).map(|n| (bs.hueco + n) % MAX_INST).find(|n| !bs.inst.iter().any(|i| i.slot == *n)) else { break };
        bs.hueco = (slot + 1) % MAX_INST;
        let cb = b.cfg.barra(&id);
        let oculta = cb.is_some_and(|cb| cb.autoocultar).then_some(true);
        let retardo_us = cb.map_or(250, |cb| cb.retardo) as u64 * 1000;
        let i = Inst { barra: id, salida: s.global, salida_obj: s.obj, slot, firma, ancho: 0, alto: 0, hoja: None, bufer: (0, 0), lista: false, vista: Vista::default(), pulso: None, oculta, ocultar_en: None, retardo_us };
        crear_inst(&mut e, &i);
        bs.inst.push(i);
        nuevas += 1;
    }
    c.mandar(&e);
    let en: Vec<String> = bs.inst.iter().map(|i| alloc::format!("{}@{}", i.barra, bs.salidas.iter().find(|s| s.global == i.salida).map_or("?", |s| s.nombre.as_str()))).collect();
    println!("  [barra] barras: {} configuradas; en pantalla: {} ({} nuevas, {} quitadas)", b.cfg.barras.len(), if en.is_empty() { String::from("ninguna") } else { en.join(", ") }, nuevas, quitadas);
}

/// La barra configurada de una capa.
fn cfg_de<'a>(b: &'a Barra, i: &Inst) -> Option<&'a CfgBarra> {
    b.cfg.barra(&i.barra)
}

/// La capa que lleva los menús del programa: la primera barra de arriba del primer monitor que los tenga.
fn inst_menus(b: &Barra, bs: &Barras) -> Option<usize> {
    let principal = bs.salidas.first().map(|s| s.global)?;
    bs.inst.iter().position(|i| i.salida == principal && cfg_de(b, i).is_some_and(|cb| cb.posicion == Posicion::Arriba && cb.zonas.iter().flatten().any(|w| w.id == "menus" && w.activo)))
}

/// Rama sonido-pro: lee el estado del servicio de sonido de su memoria (con su cerrojo de secuencia).
fn leer_sonido(w: &mut [u32]) -> Option<sonido_estado::Estado> {
    for _ in 0..4 {
        for (i, x) in w.iter_mut().enumerate() {
            *x = unsafe { core::ptr::read_volatile((VA_SONIDO + 4 * i) as *const u32) };
        }
        if let Some(e) = sonido_estado::leer(w) {
            return Some(e);
        }
    }
    None
}

/// Pinta una capa (si ya tiene búfer).
fn pintar_inst(c: &mut Cliente, b: &Barra, bs: &mut Barras, k: usize, fuente: &mut Fuente, medio: &mut Fuente) {
    let menus = inst_menus(b, bs) == Some(k);
    let i = &mut bs.inst[k];
    let Some(cb) = b.cfg.barra(&i.barra) else { return };
    if !i.lista || i.hoja.is_none() {
        return;
    }
    if i.oculta == Some(true) {
        // Oculta: la tira de 2 del borde, transparente (solo para que llegue el ratón).
        let (ancho, alto) = (i.ancho, i.alto);
        i.hoja.as_mut().unwrap().px((ancho * alto) as usize).fill(0);
        let mut e = Escritor::new();
        e.empezar(i.sup(), wl_surface::req::ATTACH).uint(i.bufer_obj()).int(0).int(0).fin();
        e.empezar(i.sup(), wl_surface::req::DAMAGE).int(0).int(0).int(ancho).int(alto).fin();
        e.empezar(i.sup(), wl_surface::req::COMMIT).fin();
        c.mandar(&e);
        return;
    }
    let mut d = b.d.clone();
    d.ancho_menus = if menus { b.mb.ancho_fila(medio) } else { 0 };
    let disp = disponer(cb, &d, i.ancho, i.alto, fuente, medio);
    let ahora = dashos::ahora_us();
    i.vista.pulsado = i.pulso.map(|p| (p.0, progreso_pulso(p, ahora).0));
    let (ancho, alto) = (i.ancho, i.alto);
    let px = i.hoja.as_mut().unwrap().px((ancho * alto) as usize);
    let imgs = imagenes_tareas(b);
    pintar(px, ancho, alto, &b.cfg, cb, &d, &disp, &i.vista, &b.tema, fuente, medio, &b.simbolos, &imgs);
    if menus && let Some(fila) = disp.menus {
        let mut l = Lienzo::new(px, ancho, alto, ancho as usize);
        b.mb.pintar_fila(&mut l, &b.tema, fuente, medio, fila, ancho);
    }
    let mut e = Escritor::new();
    e.empezar(i.sup(), wl_surface::req::ATTACH).uint(i.bufer_obj()).int(0).int(0).fin();
    e.empezar(i.sup(), wl_surface::req::DAMAGE).int(0).int(0).int(ancho).int(alto).fin();
    e.empezar(i.sup(), wl_surface::req::COMMIT).fin();
    c.mandar(&e);
}

fn pintar_todas(c: &mut Cliente, b: &Barra, bs: &mut Barras, fuente: &mut Fuente, medio: &mut Fuente) {
    for k in 0..bs.inst.len() {
        pintar_inst(c, b, bs, k, fuente, medio);
    }
}

/// La disposición de la capa `k` ahora.
fn disposicion(b: &Barra, bs: &Barras, k: usize, fuente: &mut Fuente, medio: &mut Fuente) -> Option<Disposicion> {
    let i = &bs.inst[k];
    let cb = cfg_de(b, i)?;
    let mut d = b.d.clone();
    d.ancho_menus = if inst_menus(b, bs) == Some(k) { b.mb.ancho_fila(medio) } else { 0 };
    Some(disponer(cb, &d, i.ancho, i.alto, fuente, medio))
}

/// Para las pruebas: dónde quedan los botones de la primera barra del primer monitor (una vez).
fn decir_botones(b: &Barra, bs: &mut Barras, fuente: &mut Fuente, medio: &mut Fuente) {
    let principal = bs.salidas.first().map(|s| s.global);
    let Some(k) = bs.inst.iter().position(|i| Some(i.salida) == principal && i.lista && i.bufer != (0, 0)) else { return };
    let Some(d) = disposicion(b, bs, k, fuente, medio) else { return };
    let i = &bs.inst[k];
    if bs.dicho {
        return;
    }
    bs.dicho = true;
    let centro = |p: Option<&barra_widgets::Pieza>| p.map_or((-1, -1), |p| (p.r.x + p.r.w / 2, p.r.y + p.r.h / 2));
    println!("  [barra] en pantalla: {}x{}, zona exclusiva {}", i.ancho, i.alto, i.firma.3);
    let (l, p) = (centro(d.de("launcher")), centro(d.de("control_center")));
    println!("  [barra] botones: lanzador en ({}, {}), panel en ({}, {})", l.0, l.1, p.0, p.1);
    let ca = centro(d.de("notifications"));
    println!("  [barra] campana en ({}, {})", ca.0, ca.1);
    let re = centro(d.de("clock"));
    println!("  [barra] reloj en ({}, {})", re.0, re.1);
}

fn principal() -> u64 {
    dashos::monton::con_nombre(&"barra");
    let (mut fuente, mut medio) = (Fuente::regular(), Fuente::medium());
    let Some((mut c, puerta)) = Cliente::conectar_con_puerta(MARCA_TIMBRE) else {
        println!("  [barra] sin compositor");
        return 1;
    };
    // Una copia de la puerta para el centro, que toca el timbre cuando cambian las barras (la otra, para los avisos).
    let puerta_centro = if puerta != 0 { dashos::llave_duplicar(puerta, dashos::ESCRIBIR | dashos::TRANSFERIR | dashos::UNA_VEZ, 0).max(0) as u32 } else { 0 };
    let Some(globales) = c.globales() else { return 2 };
    let global = |n: &str| globales.iter().find(|g| g.1 == n).map(|g| g.0);
    let (Some(gc), Some(gs), Some(ga), Some(gl), Some(gt)) =
        (global("wl_compositor"), global("wl_shm"), global("wl_seat"), global("zwlr_layer_shell_v1"), global("dashos_tema_v1"))
    else {
        println!("  [barra] el compositor no le da capas o tema");
        return 3;
    };
    let global_menus = global("dashos_menus_v1");
    let global_dock = global("dashos_dock_v1");
    let mut e = Escritor::new();
    // S51, parte 2: las ventanas abiertas, para la barra de tareas (sin el global, sin ella).
    if let Some(gd) = global_dock {
        e.empezar(REGISTRO, wl_registry::req::BIND).uint(gd).texto(Some("dashos_dock_v1")).uint(1).uint(DOCK).fin();
    } else {
        println!("  [barra] el compositor no le da las ventanas: sin barra de tareas");
    }
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gc).texto(Some("wl_compositor")).uint(6).uint(COMPOSITOR).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gs).texto(Some("wl_shm")).uint(1).uint(SHM).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(ga).texto(Some("wl_seat")).uint(7).uint(ASIENTO).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gl).texto(Some("zwlr_layer_shell_v1")).uint(4).uint(CAPAS).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gt).texto(Some("dashos_tema_v1")).uint(5).uint(TEMA).fin();
    e.empezar(ASIENTO, wl_seat::req::GET_POINTER).uint(PUNTERO).fin();
    e.empezar(ASIENTO, wl_seat::req::GET_KEYBOARD).uint(TECLADO).fin();
    // Ctrl+V en el buscador del lanzador (pruebas de uso, vuelta 17).
    let mut pp = portapapeles_cliente::Portapapeles::con_base(PP_BASE);
    pp.enlazar(&mut e, &globales, REGISTRO, ASIENTO);
    // Los monitores: un `wl_output` por cada uno (su nombre dice qué barras van en él).
    let mut bs = Barras { salidas: Vec::new(), inst: Vec::new(), hueco: 0, vez: 0, dicho: false };
    for g in globales.iter().filter(|g| g.1 == "wl_output").take(MAX_SALIDAS) {
        let obj = OBJ_SALIDA + bs.salidas.len() as u32;
        e.empezar(REGISTRO, wl_registry::req::BIND).uint(g.0).texto(Some("wl_output")).uint(g.2.min(4)).uint(obj).fin();
        bs.salidas.push(Salida { global: g.0, obj, nombre: String::new(), ancho: 0, alto: 0, lista: false });
    }
    // S10: los menús del programa activo (si el compositor los tiene).
    let mut mb = barra_menus::MenusBarra::default();
    if let Some(gm) = global_menus {
        mb.enlazar(&mut e, gm, globales.iter().find(|g| g.1 == "wl_output").map(|g| g.0));
    }
    c.mandar(&e);
    // S13: la zona horaria, antes de la primera hora. Si el servicio de archivos aún no contesta (la barra arranca antes
    // que él), se vuelve a intentar cada 2 s durante un minuto: antes se quedaba en UTC para siempre y la hora salía
    // una menos en Madrid, a ratos (pruebas de uso, 2026-12-11).
    let mut zona_otra_vez: Option<(u64, u32)> = None;
    if let Err(porque) = leer_zona() {
        println!("  [barra] zona horaria: {}; se queda UTC", porque);
        if porque == "sin servicio de archivos" {
            zona_otra_vez = Some((dashos::ahora_us() + 2_000_000, 30));
        }
    }
    let mut b = Barra { tema: Tema::CLARO, cfg: Config::de_serie(), leida: Config::de_serie(), d: Datos { espacio: 1, espacio_antes: 1, cambio: 1000, ..Datos::default() }, mb,
        simbolos: Simbolos::new(),
        iconos: Default::default(),
        tareas: Vec::new(),
        ventanas: Vec::new(),
        tanda: None,
    };
    // Las barras configuradas: se piden al centro, y se espera un poco a la primera (para no poner las de serie y
    // cambiarlas al momento).
    if suscribir_cfg(puerta_centro) {
        let hasta = dashos::ahora_us() + 600_000;
        while dashos::ahora_us() < hasta {
            if let Some((vez, texto)) = leer_cfg(bs.vez) {
                bs.vez = vez;
                poner_cfg(&mut b, &texto);
                break;
            }
            while c.recoger() {}
            dashos::dormir_us(20_000);
        }
        if bs.vez == 0 {
            println!("  [barra] barras: el centro aún no las dio; las de serie");
        }
    } else {
        println!("  [barra] barras: sin centro; las de serie");
    }
    // S53, fase 3: los textos en el idioma de quien está delante (o del sistema); se mira otra vez cada tanto.
    let delante = catalogo_delante::Delante::nuevo();
    delante.poner(SESIONES, VA_CATALOGO, CATALOGO, &TEXTOS);
    lanzador_lista::poner_idioma_linux(&delante.idioma());
    let mut proximo_idioma = dashos::ahora_us() + CADA_IDIOMA_US;
    poner_hora(&mut b);
    // Trasfondo: lo que se mide (las píldoras y el desplegable) y el desplegable.
    let mut med = monitor::Medidor::default();
    medir_todo(&mut b, &mut med);
    let mut proxima_medida = dashos::ahora_us() + CADA_MEDIDA_US;
    let mut procs = Procesos { hoja: None, listo: false, mon: procesos_vista::Monitor::nuevo(ALTO_P_MAX + 16), delante: String::new() };
    let mut uso_dicho = false;
    // Los avisos (S27, oleada 3: emergentes y centro, como en DMS): se suscribe con la puerta. Lo que ya hubiera no sale
    // como emergente, solo cuenta para la campana.
    let avisos_llave = dashos::llaves::buscar("avisos").unwrap_or(AVISOS);
    let sonido_llave = dashos::llaves::buscar("sonido").unwrap_or(SONIDO);
    let mut avs = avisos_vista::Vista::new(avisos_llave, CENTRO, esperar);
    // Rama sonido-pro: el estado del sonido (lo que suena y su espectro), en una memoria nuestra.
    let mut sonido_palabras = alloc::vec![0u32; dashos::protocolo::sonido::TAM_ESTADO / 4];
    let mut sonido_latido = 0u32;
    let mut medio_id = 0u32;
    let mut proximo_viz = 0u64;
    let mut avisos_sonados = 0u32;
    let mut viz_us = (0u64, 0u64);
    let sonido_mira = {
        use dashos::protocolo::sonido as sp;
        let m = dashos::memoria_crear(sp::TAM_ESTADO);
        let pu = c.puerta_extra(MARCA_SONIDO);
        if (m as i32) > 0 && dashos::memoria_proyectar(m, VA_SONIDO, true) == 0 && pu != 0 {
            let copia = dashos::llave_duplicar(m, dashos::LEER | dashos::ESCRIBIR | dashos::TRANSFERIR, 0);
            dashos::canal_pedir(sonido_llave, &sp::SUSCRIBIR.to_le_bytes(), &[copia.max(0) as u32, pu]) == 0
        } else {
            false
        }
    };
    if puerta != 0 {
        avs.suscribir(&mut c, puerta, dashos::llaves::buscar("barra-prueba").is_some());
        b.d.sin_leer = avs.sin_leer;
        // Los ajustes de los avisos los lee el centro de control (`ENV:Desktop/notifications`) y los da por otra puerta.
        let p2 = c.puerta_extra(MARCA_AJUSTES);
        if p2 != 0 {
            avs.vigilar_ajustes(&mut c, p2);
        }
    }
    let reloj = || avisos_vista::Reloj { ns: dashos::hora_ns(), zona: zona_de_ahora() };
    let mut dash: Option<dash_reloj::Dash> = None;
    let mut la = Lanzador {
        lista: Lista::default(),
        encima: None,
        fallo: None,
        alto: 0,
        hoja: None,
        simbolos: Simbolos::new(),
        objetos: Default::default(),
        por_secciones: false,
        secciones: Vec::new(),
        seccion_encima: None,
        persona: String::new(),
        pie_encima: None,
    };
    let mut lanzador_configurado = false;
    let mut teclado = Teclado::new();
    // Dónde está el puntero: en qué superficie y en qué punto.
    let (mut sobre, mut x, mut y) = (0u32, 0i32, 0i32);
    // Sin monitores que decir su nombre (un compositor sin `wl_output`): uno, el principal.
    if bs.salidas.is_empty() {
        bs.salidas.push(Salida { global: 0, obj: 0, nombre: String::from("DASHOS-1"), ancho: 0, alto: 0, lista: true });
        reconciliar(&mut c, &b, &mut bs);
    }
    // Lo que se anima (DMS): hasta cuándo hay que repintar seguido.
    let mut anima_espacio: Option<u64> = None;
    let pantalla_lanzador = |c: &mut Cliente, la: &mut Lanzador, t: &Tema, iconos: &Iconos, fuente: &mut Fuente, medio: &mut Fuente| {
        let Some(mut hoja) = la.hoja.take() else { return };
        if la.por_secciones {
            pintar_kickoff(hoja.px((ANCHO_K * ALTO_K) as usize), la, t, iconos, fuente, medio);
        } else {
            pintar_lanzador(hoja.px((ANCHO_L * la.alto) as usize), la, t, iconos, fuente, medio);
        }
        la.hoja = Some(hoja);
        let mut e = Escritor::new();
        e.empezar(SUP_LANZADOR, wl_surface::req::ATTACH).uint(BUFER_LANZADOR).int(0).int(0).fin();
        e.empezar(SUP_LANZADOR, wl_surface::req::DAMAGE).int(0).int(0).int(la.ancho()).int(la.alto).fin();
        e.empezar(SUP_LANZADOR, wl_surface::req::COMMIT).fin();
        c.mandar(&e);
    };
    loop {
        let ahora_us = dashos::ahora_us();
        let animando = anima_espacio.is_some() || bs.inst.iter().any(|i| i.pulso.is_some());
        // Rama sonido-pro: lo que suena y el visualizador. Se lee el estado del sonido en cada vuelta (es una copia de
        // memoria); con algo sonando y el widget en alguna barra, se repinta cada `VIZ_US` y se dice al servicio que se
        // mira el espectro (su latido). Sin nada que suene, nada se mueve ni se calcula.
        let viz_activo = sonido_mira && b.d.medio.as_ref().is_some_and(|m| m.2) && b.cfg.barras.iter().any(|cb| cb.activa && cb.visible && cb.zonas.iter().flatten().any(|w| w.id == "music" && w.activo));
        let mut plazo = hasta_el_minuto().min(avs.plazo_us()).min(if dash.as_ref().is_some_and(|d| d.animando()) { 16_000 } else { u64::MAX });
        plazo = plazo.min(proxima_medida.saturating_sub(ahora_us).max(1));
        plazo = plazo.min(proximo_idioma.saturating_sub(ahora_us).max(1));
        if animando {
            plazo = plazo.min(16_000);
        }
        if viz_activo {
            plazo = plazo.min(proximo_viz.saturating_sub(ahora_us).max(1));
        }
        if let Some(t) = bs.inst.iter().filter_map(|i| i.ocultar_en).min() {
            plazo = plazo.min(t.saturating_sub(ahora_us).max(1));
        }
        if pp.ocupado() {
            plazo = plazo.min(20_000);
        }
        let ev = match c.evento_plazo(plazo) {
            Err(()) => {
                println!("  [barra] se cortó la conexión con el compositor");
                return 5;
            }
            Ok(ev) => ev,
        };
        // Las animaciones: el espacio que se ve y lo pulsado.
        if animando {
            let ahora = dashos::ahora_us();
            if let Some(t0) = anima_espacio {
                let hecho = (ahora.saturating_sub(t0) * 1000 / DURA_RAPIDA_US).min(1000) as u32;
                b.d.cambio = curva(RAPIDA, hecho).clamp(0, 1400) as u32;
                if hecho >= 1000 {
                    b.d.cambio = 1000;
                    anima_espacio = None;
                }
            }
            for i in bs.inst.iter_mut() {
                if let Some(p) = i.pulso
                    && !progreso_pulso(p, ahora).1
                    && p.2.is_some()
                {
                    i.pulso = None;
                }
            }
            pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
        }
        // Rama sonido-pro: un aviso nuevo en pantalla suena (el servicio calla con "no molestar" o sin sonidos).
        if avs.emergentes_salidos != avisos_sonados {
            avisos_sonados = avs.emergentes_salidos;
            let b2: Vec<u8> = [dashos::protocolo::sonido::SONAR, dashos::protocolo::sonido::SON_AVISO].iter().flat_map(|w| w.to_le_bytes()).collect();
            dashos::canal_pedir(sonido_llave, &b2, &[]);
        }
        if sonido_mira {
            let ahora = dashos::ahora_us();
            let es = leer_sonido(&mut sonido_palabras);
            let nuevo = es.as_ref().and_then(|e| e.medios.first()).map(|m| (m.titulo.clone(), m.artista.clone(), m.estado == dashos::protocolo::sonido::MED_SUENA));
            medio_id = es.as_ref().and_then(|e| e.medios.first()).map_or(0, |m| m.id);
            let mut repintar = false;
            if nuevo != b.d.medio {
                if let Some((t, a, suena)) = &nuevo {
                    println!("  [barra] música: {} • {}{}", t, a, if *suena { "" } else { " (en pausa)" });
                }
                b.d.medio = nuevo;
                repintar = true;
            }
            if viz_activo && ahora >= proximo_viz {
                proximo_viz = ahora + VIZ_US;
                // El latido: que el servicio calcule el espectro mientras se ve.
                sonido_latido = sonido_latido.wrapping_add(1);
                unsafe { core::ptr::write_volatile((VA_SONIDO + 4 * dashos::protocolo::sonido::W_LATIDO) as *mut u32, sonido_latido) };
                // Las 24 bandas del servicio en 6 barras (de 4 en 4, la mayor), con la escala de raíz de DMS (ya viene).
                if let Some(e) = &es {
                    for k in 0..6 {
                        let v = e.bandas.iter().skip(k * 4).take(4).copied().max().unwrap_or(0) as i32;
                        b.d.viz[k] = (b.d.viz[k] + v) / 2;
                    }
                }
                repintar = true;
            } else if !viz_activo && b.d.viz != [0; 6] {
                b.d.viz = [0; 6];
                repintar = true;
            }
            if repintar {
                let t0 = dashos::ahora_us();
                pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                if viz_activo {
                    viz_us.0 += dashos::ahora_us() - t0;
                    viz_us.1 += 1;
                    if viz_us.1 == 250 {
                        println!("  [barra] visualizador: 250 cuadros, {} us de media por cuadro", viz_us.0 / viz_us.1);
                    }
                }
            }
        }
        // Autoocultar: las que se fue el ratón hace su retardo, fuera.
        let ahora = dashos::ahora_us();
        for i in bs.inst.iter_mut() {
            if i.ocultar_en.is_some_and(|t| ahora >= t) {
                poner_oculta(&mut c, i, true);
            }
        }
        // La zona horaria que no se pudo leer al arrancar.
        if let Some((cuando, quedan)) = zona_otra_vez
            && ahora >= cuando
        {
            zona_otra_vez = match leer_zona() {
                Ok(()) => {
                    println!("  [barra] zona horaria: leída al reintentar");
                    None
                }
                Err("sin servicio de archivos") if quedan > 1 => Some((ahora + 2_000_000, quedan - 1)),
                Err(porque) => {
                    println!("  [barra] zona horaria: {}; se queda UTC", porque);
                    None
                }
            };
        }
        // La hora, en cada vuelta: si cambió el minuto, se repinta.
        let antes = (b.d.hora.clone(), b.d.fecha.clone());
        poner_hora(&mut b);
        if antes != (b.d.hora.clone(), b.d.fecha.clone()) {
            if !antes.0.is_empty() {
                println!("  [barra] la hora se mueve: {} → {}", antes.0, b.d.hora);
            }
            pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
        }
        // S53, fase 3: si cambió el idioma de quien está delante (entró otra persona, o cambió el suyo), de nuevo.
        if dashos::ahora_us() >= proximo_idioma {
            let cambio = delante.poner(SESIONES, VA_CATALOGO, CATALOGO, &TEXTOS);
            proximo_idioma = dashos::ahora_us() + if delante.pendiente() { IDIOMA_PENDIENTE_US } else { CADA_IDIOMA_US };
            if cambio {
                println!("  [barra] idioma: {}", delante.idioma());
                lanzador_lista::poner_idioma_linux(&delante.idioma());
                poner_hora(&mut b);
                pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
            }
        }
        // Trasfondo: la CPU, la memoria y el disco (se repinta si cambia lo que se ve) y, abierto, el desplegable.
        if dashos::ahora_us() >= proxima_medida {
            proxima_medida = dashos::ahora_us() + CADA_MEDIDA_US;
            let redondo = |b: &Barra| (b.d.cpu.map(|d| (d + 5) / 10), b.d.memoria.map(|d| (d + 5) / 10), b.d.disco.map(|d| (d + 5) / 10));
            let antes = redondo(&b);
            medir_todo(&mut b, &mut med);
            if redondo(&b) != antes {
                pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
            }
            if !uso_dicho && b.d.cpu.is_some() && let Some(k) = bs.inst.iter().position(|i| i.lista) {
                uso_dicho = true;
                if let Some(d) = disposicion(&b, &bs, k, &mut fuente, &mut medio) {
                    let p = d.de("cpu").or(d.de("memory"));
                    let (px, py) = p.map_or((-1, -1), |p| (p.r.x + p.r.w / 2, p.r.y + p.r.h / 2));
                    let pc = |v: Option<u32>| v.map_or(String::from("–"), |v| alloc::format!("{} %", (v + 5) / 10));
                    println!("  [barra] CPU y memoria: {} y {}; en ({}, {})", pc(b.d.cpu), pc(b.d.memoria), px, py);
                }
            }
            if b.d.procesos_abierto {
                procs.mon.sin_datos = !medir_procesos(&mut med);
                procs.mon.poner(&med, &procs.delante);
                if procs.listo {
                    pantalla_procesos(&mut c, &mut procs, &med, &b.tema, &mut fuente, &mut medio, &b.simbolos);
                }
            }
        }
        // Los avisos: animaciones y tiempos de los emergentes; y el timbre (los avisos y las barras configuradas, que
        // comparten puerta; los ajustes de los avisos llegan por la suya, en `recibidos`).
        avs.ancho_pantalla = ancho_principal(&bs);
        avs.alto_util = alto_util_principal(&bs);
        avs.tic(&mut c, &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj());
        if avs.reintentar(&mut c) {
            b.d.sin_leer = avs.sin_leer;
            pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
        }
        if let Some(d) = dash.as_mut().filter(|d| d.animando()) {
            d.pintar(&mut c, &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj());
        }
        // Rama sonido-pro: el servicio de sonido despierta a la barra por su puerta cuando cambia lo que suena (el estado
        // ya se leyó arriba); eso no es de los avisos ni de la configuración.
        let del_sonido = c.recibidos.iter().filter(|(m, _)| *m == MARCA_SONIDO).count() as u32;
        if del_sonido > 0 {
            c.recibidos.retain(|(m, _)| *m != MARCA_SONIDO);
            c.timbres = c.timbres.saturating_sub(del_sonido);
        }
        if c.timbres > 0 {
            c.timbres = 0;
            if let Some((vez, texto)) = leer_cfg(bs.vez) {
                bs.vez = vez;
                if poner_cfg(&mut b, &texto) {
                    poner_tareas(&mut c, &mut b);
                    reconciliar(&mut c, &b, &mut bs);
                    pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                }
            }
            for (_, m) in core::mem::take(&mut c.recibidos) {
                avs.del_centro(&mut c, &m, &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj());
            }
            if avs.activo && avs.al_timbre(&mut c, &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj()) {
                b.d.sin_leer = avs.sin_leer;
                pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
            }
        }
        // Lo pegado en el buscador del lanzador (si sigue abierto).
        if let Some(datos) = pp.mover()
            && b.d.lanzador_abierto
        {
            let texto = String::from_utf8_lossy(&datos);
            let mut cambia = false;
            for l in texto.chars().map(|l| if l.is_control() { ' ' } else { l }) {
                cambia |= la.lista.escribir(l);
            }
            if cambia {
                println!("  [barra] pega en el lanzador; busca \"{}\": {}", la.lista.busca, la.lista.nombres());
                if lanzador_configurado {
                    pantalla_lanzador(&mut c, &mut la, &b.tema, &b.iconos, &mut fuente, &mut medio);
                }
            }
        }
        let Some((o, orden, cuerpo)) = ev else { continue };
        {
            let mut e = Escritor::new();
            let del_pp = pp.evento(&mut e, o, orden, &cuerpo, &mut || c.juntador.tomar_llave());
            if !e.bytes.is_empty() {
                c.mandar(&e);
            }
            if del_pp {
                continue;
            }
        }
        let palabra = |i: usize| cuerpo.get(4 * i..4 * i + 4).map_or(0, |p| u32::from_le_bytes(p.try_into().unwrap()));
        // Abrir o cerrar el lanzador.
        let alternar = |c: &mut Cliente, b: &mut Barra, bs: &mut Barras, la: &mut Lanzador, configurado: &mut bool, fuente: &mut Fuente, medio: &mut Fuente| {
            let mut e = Escritor::new();
            if b.d.lanzador_abierto {
                e.empezar(CAPA_LANZADOR, zwlr_layer_surface_v1::req::DESTROY).fin();
                e.empezar(SUP_LANZADOR, wl_surface::req::DESTROY).fin();
                e.empezar(BUFER_LANZADOR, wl_buffer::req::DESTROY).fin();
                if let Some(h) = la.hoja.take() {
                    h.soltar(&mut e);
                }
                c.mandar(&e);
                b.d.lanzador_abierto = false;
                *configurado = false;
                println!("  [barra] lanzador cerrado");
            } else {
                // Los programas, cada vez: pueden haber llegado otros.
                let programas = match listar(c, &mut b.iconos) {
                    Ok(p) => {
                        la.fallo = None;
                        p
                    }
                    Err(porque) => {
                        println!("  [barra] no puede listar Programs: {}", porque);
                        la.fallo = Some(porque);
                        Vec::new()
                    }
                };
                let n = programas.len();
                // S51: por secciones (el Kickoff), o en el centro como DMS.
                la.por_secciones = b.cfg.menu_secciones;
                la.persona = if la.por_secciones { quien_delante(c) } else { String::new() };
                la.pie_encima = None;
                la.seccion_encima = None;
                if la.por_secciones {
                    la.lista.favoritos = b.cfg.favoritos.clone();
                    la.lista.seccion = None;
                    la.lista.poner(programas, FILAS_K);
                    la.secciones = la.lista.secciones();
                    // Se abre en Favoritos si los hay; si no, en Todos.
                    la.ver_seccion(0);
                    la.alto = ALTO_K;
                } else {
                    la.lista.seccion = None;
                    la.lista.poner(programas, n.clamp(1, FILAS));
                    la.alto = alto_lanzador(n);
                }
                la.encima = None;
                let ancho = la.ancho();
                let Some(hoja) = Lamina::nueva(&mut e, (ancho * la.alto * 4) as usize, VA_L, POOL_L) else {
                    println!("  [barra] sin memoria para el lanzador");
                    return;
                };
                la.hoja = Some(hoja);
                e.empezar(POOL_L, wl_shm_pool::req::CREATE_BUFFER).uint(BUFER_LANZADOR).int(0).int(ancho).int(la.alto).int(ancho * 4).uint(0).fin();
                // En el centro de lo que dejan las barras (sin anclas ni zona propia), en la capa de arriba, con el
                // teclado mientras se vea (exclusivo, 1). Por secciones, junto al botón: pegado a la barra principal,
                // en la esquina donde está el botón, a 8 de ella.
                e.empezar(COMPOSITOR, wl_compositor::req::CREATE_SURFACE).uint(SUP_LANZADOR).fin();
                e.empezar(CAPAS, zwlr_layer_shell_v1::req::GET_LAYER_SURFACE).uint(CAPA_LANZADOR).uint(SUP_LANZADOR).uint(0).uint(2).texto(Some("lanzador")).fin();
                e.empezar(CAPA_LANZADOR, zwlr_layer_surface_v1::req::SET_SIZE).uint(ancho as u32).uint(la.alto as u32).fin();
                if la.por_secciones {
                    use barra_config::Posicion as P;
                    let pos = b.cfg.barras.first().map_or(P::Arriba, |x| x.posicion);
                    // Anclas de layer-shell: arriba 1, abajo 2, izquierda 4, derecha 8. Con la barra a la derecha, en
                    // su lado (lo contó el usuario: salía a la izquierda, lejos del botón).
                    let anclas = match pos {
                        P::Abajo => 2 | 4,
                        P::Derecha => 1 | 8,
                        P::Arriba | P::Izquierda => 1 | 4,
                    };
                    e.empezar(CAPA_LANZADOR, zwlr_layer_surface_v1::req::SET_ANCHOR).uint(anclas).fin();
                    e.empezar(CAPA_LANZADOR, zwlr_layer_surface_v1::req::SET_MARGIN).int(8).int(0).int(8).int(8).fin();
                }
                e.empezar(CAPA_LANZADOR, zwlr_layer_surface_v1::req::SET_KEYBOARD_INTERACTIVITY).uint(1).fin();
                e.empezar(SUP_LANZADOR, wl_surface::req::COMMIT).fin();
                c.mandar(&e);
                b.d.lanzador_abierto = true;
                println!(
                    "  [barra] lanzador abierto: {} programas{}",
                    la.lista.programas.len(),
                    if la.por_secciones {
                        alloc::format!("; por secciones: {}", la.secciones.iter().map(|(s, n)| alloc::format!("{} {}", nombre_seccion(*s), n)).collect::<Vec<_>>().join(", "))
                    } else {
                        String::new()
                    }
                );
            }
            pintar_todas(c, b, bs, fuente, medio);
        };
        // Lanza lo elegido y cierra el lanzador.
        let lanzar_elegido = |c: &mut Cliente, b: &mut Barra, bs: &mut Barras, la: &mut Lanzador, configurado: &mut bool, fuente: &mut Fuente, medio: &mut Fuente| {
            let Some(e) = la.lista.elegido().cloned() else { return };
            alternar(c, b, bs, la, configurado, fuente, medio);
            match e.mundo {
                Mundo::DashOS if e.es_explorador() => println!("  [barra] abre el explorador: {}", abrir_explorador(c)),
                Mundo::DashOS if e.es_ajustes() => println!("  [barra] abre Ajustes: {}", dashos::canal_pedir(CENTRO, b"abrir apariencia", &[])),
                Mundo::DashOS => {
                    let (estado, pid) = lanzar(c, &e.clave);
                    println!("  [barra] lanza Programs/{}: {} (proceso {})", e.clave, estado, pid);
                }
                Mundo::Amiga => println!("  [barra] pide a la caja Amiga {}: {}", e.clave, lanzar_caja(c, s::LANZAR_AMIGA, &e.clave)),
                Mundo::Linux => println!("  [barra] pide a la caja Linux {}: {}", e.clave, lanzar_caja(c, s::LANZAR_LINUX, &e.clave)),
                // S43: buscar en los archivos, por `sesiones` y el explorador de quien está delante.
                Mundo::Archivos => println!("  [barra] busca \"{}\" en los archivos: {}", e.clave, lanzar_caja(c, s::BUSCAR_ARCHIVOS, &e.clave)),
            }
        };
        // S10: lo de los menús del programa activo.
        if let Some(repintar) = b.mb.evento(&mut c, o, orden, &cuerpo, &b.tema.clone(), &mut fuente, &mut medio) {
            if repintar {
                pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
            }
            continue;
        }
        // Los monitores: su nombre y su tamaño; al decir `done` la primera vez, sus barras.
        if (OBJ_SALIDA..OBJ_SALIDA + MAX_SALIDAS as u32).contains(&o) {
            let Some(s) = bs.salidas.iter_mut().find(|s| s.obj == o) else { continue };
            match orden {
                wl_output::ev::MODE => (s.ancho, s.alto) = (palabra(1) as i32, palabra(2) as i32),
                wl_output::ev::NAME => {
                    let m = &tablas::WL_OUTPUT.events[wl_output::ev::NAME as usize];
                    if let Ok([Valor::Str(Some(n))]) = leer_args(m, &cuerpo, &mut core::iter::empty()).as_deref() {
                        s.nombre = n.chars().filter(|c| !c.is_control()).take(32).collect();
                    }
                }
                wl_output::ev::DONE => {
                    if s.nombre.is_empty() {
                        s.nombre = alloc::format!("DASHOS-{}", o - OBJ_SALIDA + 1);
                    }
                    let nueva = !s.lista;
                    s.lista = true;
                    if nueva {
                        println!("  [barra] monitor {}: {}x{}", s.nombre, s.ancho, s.alto);
                        reconciliar(&mut c, &b, &mut bs);
                    }
                }
                _ => {}
            }
            continue;
        }
        // Un monitor que llega o que se va (multimonitor: el controlador llega después que la barra).
        if o == REGISTRO {
            let m = &tablas::WL_REGISTRY.events[orden as usize];
            match (orden, leer_args(m, &cuerpo, &mut core::iter::empty()).ok().as_deref()) {
                (wl_registry::ev::GLOBAL, Some([Valor::Uint(g), Valor::Str(Some(i)), Valor::Uint(v)])) if *i == "wl_output" && bs.salidas.len() < MAX_SALIDAS => {
                    let Some(obj) = (0..MAX_SALIDAS as u32).map(|k| OBJ_SALIDA + k).find(|ob| !bs.salidas.iter().any(|s| s.obj == *ob)) else { continue };
                    let mut e = Escritor::new();
                    e.empezar(REGISTRO, wl_registry::req::BIND).uint(*g).texto(Some("wl_output")).uint((*v).min(4)).uint(obj).fin();
                    c.mandar(&e);
                    bs.salidas.retain(|s| s.global != 0);
                    bs.salidas.push(Salida { global: *g, obj, nombre: String::new(), ancho: 0, alto: 0, lista: false });
                }
                (wl_registry::ev::GLOBAL_REMOVE, Some([Valor::Uint(g)])) if bs.salidas.iter().any(|s| s.global == *g) => {
                    let s = bs.salidas.iter().position(|s| s.global == *g).unwrap();
                    let s = bs.salidas.remove(s);
                    println!("  [barra] el monitor {} se fue", s.nombre);
                    let mut e = Escritor::new();
                    e.empezar(s.obj, wl_output::req::RELEASE).fin();
                    c.mandar(&e);
                    reconciliar(&mut c, &b, &mut bs);
                }
                _ => {}
            }
            continue;
        }
        // Las capas de las barras.
        if let Some(k) = bs.inst.iter().position(|i| i.capa() == o) {
            match orden {
                zwlr_layer_surface_v1::ev::CONFIGURE => {
                    let (ancho, alto) = ((palabra(1) as i32).clamp(1, 8192), (palabra(2) as i32).clamp(1, 8192));
                    let i = &mut bs.inst[k];
                    let mut e = Escritor::new();
                    e.empezar(i.capa(), zwlr_layer_surface_v1::req::ACK_CONFIGURE).uint(palabra(0)).fin();
                    if (ancho, alto) != i.bufer {
                        if i.bufer != (0, 0) {
                            e.empezar(i.bufer_obj(), wl_buffer::req::DESTROY).fin();
                        }
                        if let Some(h) = i.hoja.take() {
                            h.soltar(&mut e);
                        }
                        let tam = (ancho * alto * 4) as usize;
                        let hoja = if tam <= VA_PASO { Lamina::nueva(&mut e, tam, i.va(), i.pool()) } else { None };
                        let Some(hoja) = hoja else {
                            println!("  [barra] sin memoria para la barra {} ({}x{})", i.barra, ancho, alto);
                            i.bufer = (0, 0);
                            c.mandar(&e);
                            continue;
                        };
                        i.hoja = Some(hoja);
                        e.empezar(i.pool(), wl_shm_pool::req::CREATE_BUFFER).uint(i.bufer_obj()).int(0).int(ancho).int(alto).int(ancho * 4).uint(0).fin();
                        i.bufer = (ancho, alto);
                    }
                    c.mandar(&e);
                    (i.ancho, i.alto, i.lista) = (ancho, alto, true);
                    pintar_inst(&mut c, &b, &mut bs, k, &mut fuente, &mut medio);
                    decir_botones(&b, &mut bs, &mut fuente, &mut medio);
                    decir_hora(&b);
                }
                zwlr_layer_surface_v1::ev::CLOSED => {
                    let mut i = bs.inst.remove(k);
                    println!("  [barra] el compositor cerró la barra {}", i.barra);
                    let mut e = Escritor::new();
                    destruir_inst(&mut e, &mut i);
                    c.mandar(&e);
                }
                _ => {}
            }
            continue;
        }
        match (o, orden) {
            (TEMA, dashos_tema_v1::ev::TEMA) => {
                b.tema = Tema::del_sistema(palabra(0) | 0xff00_0000, palabra(1) != 0);
                // S50: un tema de relieves también manda en la forma de la barra.
                let cfg = b.leida.del_tema(b.tema.piel.is_some());
                if cfg != b.cfg {
                    b.cfg = cfg;
                    poner_tareas(&mut c, &mut b);
                    reconciliar(&mut c, &b, &mut bs);
                }
                pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                // Ajustes en texto: el tema cambia en marcha (lo pone el centro, de `ENV:Desktop/appearance`).
                println!("  [barra] tema del sistema: {}, color {:06x}", if palabra(1) != 0 { "oscuro" } else { "claro" }, palabra(0) & 0xff_ffff);
                if b.d.lanzador_abierto && lanzador_configurado {
                    pantalla_lanzador(&mut c, &mut la, &b.tema, &b.iconos, &mut fuente, &mut medio);
                }
                avs.repintar(&mut c, &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj());
                if let Some(d) = dash.as_mut() {
                    d.pintar(&mut c, &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj());
                }
                if procs.listo {
                    pantalla_procesos(&mut c, &mut procs, &med, &b.tema, &mut fuente, &mut medio, &b.simbolos);
                }
            }
            (TEMA, dashos_tema_v1::ev::TITULO) => {
                let m = &tablas::DASHOS_TEMA_V1.events[dashos_tema_v1::ev::TITULO as usize];
                let titulo = match leer_args(m, &cuerpo, &mut core::iter::empty()).ok().as_deref() {
                    Some([Valor::Str(Some(t))]) => t.chars().filter(|c| !c.is_control()).collect(),
                    _ => String::new(),
                };
                if titulo != b.d.titulo {
                    println!("  [barra] título: {}", if titulo.is_empty() { "(ninguno)" } else { &titulo });
                    b.d.titulo = titulo;
                    pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                }
            }
            // S27, oleada 2: el estado de la red y del volumen, que da el panel.
            (TEMA, dashos_tema_v1::ev::ESTADO) => {
                let nuevo = Some((palabra(0).min(2), palabra(1).min(100), palabra(2) != 0));
                if nuevo != b.d.estado {
                    b.d.estado = nuevo;
                    let (red, nivel, silencio) = nuevo.unwrap();
                    println!("  [barra] estado: red {}, volumen {}{}", ["sin servicio", "sin dirección", "conectada"][red as usize], nivel, if silencio { " (silencio)" } else { "" });
                    pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                }
            }
            // S27: los espacios de trabajo, del compositor (el que se ve se alarga con la curva de DMS).
            (TEMA, dashos_tema_v1::ev::ESPACIOS) => {
                let (actual, ocupados) = (palabra(0).clamp(1, 9), palabra(1) & 0x1ff);
                if (actual, ocupados) != (b.d.espacio, b.d.ocupados) {
                    if actual != b.d.espacio {
                        b.d.espacio_antes = b.d.espacio;
                        b.d.cambio = 0;
                        anima_espacio = Some(dashos::ahora_us());
                    }
                    (b.d.espacio, b.d.ocupados) = (actual, ocupados);
                    // Dónde queda el 1 (para las pruebas: un clic ahí lo pide).
                    let principal = bs.salidas.first().map(|s| s.global);
                    let k = bs.inst.iter().position(|i| Some(i.salida) == principal && i.lista);
                    let d = k.and_then(|k| disposicion(&b, &bs, k, &mut fuente, &mut medio));
                    let p = d.as_ref().and_then(|d| d.de("workspaces"));
                    let uno = p.and_then(|p| p.celdas.iter().find(|c| c.2 == 1)).map_or((-1, -1), |c| (c.0.x + c.0.w / 2, c.0.y + c.0.h / 2));
                    println!("  [barra] espacios: se ve el {} de {}; el 1 en ({}, {})", actual, p.map_or(0, |p| p.celdas.len()), uno.0, uno.1);
                    pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                }
            }
            (TEMA, dashos_tema_v1::ev::LANZADOR) => {
                alternar(&mut c, &mut b, &mut bs, &mut la, &mut lanzador_configurado, &mut fuente, &mut medio);
            }
            (CAPA_LANZADOR, zwlr_layer_surface_v1::ev::CONFIGURE) if b.d.lanzador_abierto => {
                let mut e = Escritor::new();
                e.empezar(CAPA_LANZADOR, zwlr_layer_surface_v1::req::ACK_CONFIGURE).uint(palabra(0)).fin();
                c.mandar(&e);
                lanzador_configurado = true;
                pantalla_lanzador(&mut c, &mut la, &b.tema, &b.iconos, &mut fuente, &mut medio);
            }
            (CAPA_PROC, zwlr_layer_surface_v1::ev::CONFIGURE) if b.d.procesos_abierto => {
                let mut e = Escritor::new();
                e.empezar(CAPA_PROC, zwlr_layer_surface_v1::req::ACK_CONFIGURE).uint(palabra(0)).fin();
                c.mandar(&e);
                procs.listo = true;
                pantalla_procesos(&mut c, &mut procs, &med, &b.tema, &mut fuente, &mut medio, &b.simbolos);
            }
            (CAPA_PROC, zwlr_layer_surface_v1::ev::CLOSED) => {
                cerrar_procesos(&mut c, &mut b, &mut procs);
                pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
            }
            (o, zwlr_layer_surface_v1::ev::CONFIGURE) if dash.as_ref().is_some_and(|d| d.es(o)) => {
                if let Some(d) = dash.as_mut() {
                    d.configurar(&mut c, palabra(0), palabra(2) as i32, &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj());
                }
            }
            (o, zwlr_layer_surface_v1::ev::CLOSED) if dash.as_ref().is_some_and(|d| d.es(o)) => {
                if let Some(d) = dash.take() {
                    d.cerrar(&mut c);
                }
            }
            (o, zwlr_layer_surface_v1::ev::CONFIGURE) if avs.configurar(&mut c, o, palabra(0), palabra(2) as i32, &b.tema,
                &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj()) => {}
            (o, zwlr_layer_surface_v1::ev::CLOSED) if avs.cerrada(&mut c, o) => {
                b.d.historial_abierto = avs.centro_abierto();
                pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
            }
            (CAPA_LANZADOR, zwlr_layer_surface_v1::ev::CLOSED) => {
                b.d.lanzador_abierto = false;
                lanzador_configurado = false;
                pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
            }
            (TECLADO, wl_keyboard::ev::KEYMAP) => {
                // S56, paso 1a: las teclas, con la distribución que manda el compositor (la elegida).
                if let Some(l) = c.juntador.tomar_llave() {
                    if let Some(Some(m)) = con_mapa_de_teclado(l, palabra(1), kit::teclado::mapa_de_xkb) {
                        teclado.cambiar(m);
                    }
                }
            }
            // S10: con un menú abierto (su capa tiene el teclado), las teclas son suyas; y si el teclado se va, se cierra.
            (TECLADO, wl_keyboard::ev::KEY) if b.mb.tecla(&mut c, palabra(2), palabra(3) == 1, &b.tema.clone(), &mut fuente, &mut medio) => {
                pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
            }
            (TECLADO, wl_keyboard::ev::LEAVE) => {
                if b.mb.teclado_sale(&mut c, palabra(1), &b.tema.clone(), &mut fuente, &mut medio) {
                    pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                }
            }
            // S27, oleada 6: con el monitor de procesos abierto (tiene el teclado), las teclas son suyas.
            (TECLADO, wl_keyboard::ev::KEY) if b.d.procesos_abierto && !b.d.lanzador_abierto => {
                let (codigo, pulsada) = (palabra(2), palabra(3) == 1);
                let tecla = teclado.tecla(codigo, pulsada);
                if !pulsada {
                    continue;
                }
                let busca = procs.mon.lista.busca.clone();
                let hecho = procs.mon.tecla(tecla, codigo == KEY_SUPR, codigo == KEY_ESC);
                if procs.mon.lista.busca != busca {
                    println!("  [barra] monitor: busca \"{}\": {}", procs.mon.lista.busca, procs.mon.resumen());
                }
                if hecho_procesos(&mut c, &mut b, &mut procs, &mut med, hecho, &mut fuente, &mut medio) {
                    pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                }
            }
            (PUNTERO, wl_pointer::ev::AXIS) if sobre == SUP_PROC && b.d.procesos_abierto && palabra(1) == 0 => {
                procs.mon.rueda(kit::controles::pasos_rueda(palabra(2)));
                if procs.listo {
                    pantalla_procesos(&mut c, &mut procs, &med, &b.tema, &mut fuente, &mut medio, &b.simbolos);
                }
            }
            // S27: con el Dash abierto (tiene el teclado), las teclas son suyas.
            (TECLADO, wl_keyboard::ev::KEY) if dash.is_some() && !b.d.lanzador_abierto => {
                if palabra(3) == 1 && let Some(d) = dash.as_mut()
                    && let dash_reloj::Hecho::Cerrar = d.tecla(&mut c, palabra(2), &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj())
                    && let Some(d) = dash.take()
                {
                    d.cerrar(&mut c);
                }
            }
            // S27: con el centro de avisos abierto (tiene el teclado), las teclas son suyas.
            (TECLADO, wl_keyboard::ev::KEY) if avs.centro_abierto() && !b.d.lanzador_abierto => {
                avs.tecla(&mut c, palabra(2), palabra(3) == 1, &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj());
                if b.d.historial_abierto != avs.centro_abierto() {
                    b.d.historial_abierto = avs.centro_abierto();
                    pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                }
            }
            // S51, parte 2: las ventanas abiertas, por tandas (como el dock): al acabar cada una, la barra de tareas.
            (DOCK, dashos_dock_v1::ev::VENTANA) => {
                let m = &tablas::DASHOS_DOCK_V1.events[dashos_dock_v1::ev::VENTANA as usize];
                let args = leer_args(m, &cuerpo, &mut core::iter::empty()).unwrap_or_default();
                if let [Valor::Uint(id), Valor::Str(Some(programa)), Valor::Str(titulo), _, _, Valor::Uint(estado)] = args.as_slice() {
                    let v = (*id, String::from(*programa), String::from(titulo.unwrap_or("")), estado & 1 != 0);
                    let ventanas = &b.ventanas;
                    let t = b.tanda.get_or_insert_with(|| ventanas.clone());
                    if let Some(k) = t.iter().position(|x| x.0 == v.0) {
                        t[k] = v;
                    } else if t.len() < 128 {
                        t.push(v);
                    }
                }
            }
            (DOCK, dashos_dock_v1::ev::FUERA) => {
                let id = palabra(0);
                let ventanas = &b.ventanas;
                b.tanda.get_or_insert_with(|| ventanas.clone()).retain(|v| v.0 != id);
            }
            (DOCK, dashos_dock_v1::ev::HECHO) => {
                if let Some(t) = b.tanda.take() {
                    b.ventanas = t;
                }
                // Al registro, solo si cambian los programas o cuál tiene el teclado (no con cada título).
                let resumen = |b: &Barra| b.tareas.iter().map(|t| (t.programa.clone(), t.ventanas.len(), t.activo())).collect::<Vec<_>>();
                let antes = resumen(&b);
                if poner_tareas(&mut c, &mut b) {
                    if con_tareas(&b) && resumen(&b) != antes {
                        println!("  [barra] barra de tareas: {}", b.tareas.iter().map(|t| alloc::format!("{}{}", t.nombre(), if t.ventanas.is_empty() { "" } else if t.activo() { "*" } else { "+" })).collect::<Vec<_>>().join(" "));
                    }
                    pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                }
            }
            (TECLADO, wl_keyboard::ev::KEY) if b.d.lanzador_abierto => {
                let (codigo, pulsada) = (palabra(2), palabra(3) == 1);
                if codigo == KEY_ESC {
                    if pulsada {
                        alternar(&mut c, &mut b, &mut bs, &mut la, &mut lanzador_configurado, &mut fuente, &mut medio);
                    }
                    continue;
                }
                let mut cambia = false;
                let ctrl = teclado.modificadores() & kit::teclado::CTRL != 0;
                match teclado.tecla(codigo, pulsada) {
                    // Ctrl+V pega lo del portapapeles (llega luego, por `pp.mover`).
                    Some(Tecla::Letra('v' | 'V')) if ctrl => {
                        let mut e = Escritor::new();
                        if pp.pegar(&mut e, false) {
                            println!("  [barra] el lanzador pide lo del portapapeles");
                        }
                        c.mandar(&e);
                    }
                    Some(Tecla::Letra(_)) if ctrl => {}
                    Some(Tecla::Letra(l)) => cambia = la.lista.escribir(l),
                    Some(Tecla::Retroceso) => cambia = la.lista.borrar(),
                    Some(Tecla::Abajo | Tecla::Tabulador) => la.lista.mover(true),
                    Some(Tecla::Arriba | Tecla::TabuladorAtras) => la.lista.mover(false),
                    // S51: las flechas de los lados cambian de sección.
                    Some(t @ (Tecla::Izquierda | Tecla::Derecha)) if la.por_secciones && !la.secciones.is_empty() => {
                        let n = la.secciones.len();
                        let ahora = la.secciones.iter().position(|x| Some(x.0) == la.lista.seccion).unwrap_or(0);
                        la.ver_seccion(if t == Tecla::Derecha { (ahora + 1) % n } else { (ahora + n - 1) % n });
                    }
                    Some(Tecla::Intro) => {
                        lanzar_elegido(&mut c, &mut b, &mut bs, &mut la, &mut lanzador_configurado, &mut fuente, &mut medio);
                        continue;
                    }
                    _ => {
                        if !pulsada {
                            continue;
                        }
                    }
                }
                if cambia {
                    println!("  [barra] busca \"{}\": {}", la.lista.busca, la.lista.nombres());
                }
                if lanzador_configurado {
                    pantalla_lanzador(&mut c, &mut la, &b.tema, &b.iconos, &mut fuente, &mut medio);
                }
            }
            (PUNTERO, wl_pointer::ev::ENTER | wl_pointer::ev::LEAVE | wl_pointer::ev::MOTION) => {
                match orden {
                    wl_pointer::ev::ENTER => (sobre, x, y) = (palabra(1), palabra(2) as i32 >> 8, palabra(3) as i32 >> 8),
                    wl_pointer::ev::LEAVE => {
                        // Autoocultar: el ratón se va de una barra: se oculta tras su retardo.
                        let ahora = dashos::ahora_us();
                        if let Some(i) = bs.inst.iter_mut().find(|i| i.sup() == sobre && i.oculta == Some(false)) {
                            i.ocultar_en = Some(ahora + i.retardo_us);
                        }
                        sobre = 0
                    }
                    _ => (x, y) = (palabra(1) as i32 >> 8, palabra(2) as i32 >> 8),
                }
                // Autoocultar: el ratón llega a una barra oculta (su tira del borde): se enseña.
                if orden == wl_pointer::ev::ENTER
                    && let Some(i) = bs.inst.iter_mut().find(|i| i.sup() == sobre)
                {
                    i.ocultar_en = None;
                    poner_oculta(&mut c, i, false);
                }
                // S10: los menús (pasar por los títulos, por las entradas).
                let donde = donde_menus(sobre, inst_menus(&b, &bs).map(|k| bs.inst[k].sup()));
                if b.mb.raton(&mut c, donde, x, y, None, &b.tema.clone(), &mut fuente, &mut medio) == Some(true) {
                    pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                }
                // Lo que queda bajo el puntero en cada barra: se repinta solo la que cambia.
                for k in 0..bs.inst.len() {
                    let encima = if sobre == bs.inst[k].sup() { disposicion(&b, &bs, k, &mut fuente, &mut medio).and_then(|d| d.en(x, y)) } else { None };
                    if encima != bs.inst[k].vista.encima {
                        bs.inst[k].vista.encima = encima;
                        pintar_inst(&mut c, &b, &mut bs, k, &mut fuente, &mut medio);
                    }
                }
                let fila_encima = if sobre == SUP_LANZADOR {
                    (0..la.lista.filas).find(|&k| la.fila(k).contiene(x, y)).and_then(|k| la.lista.en_fila(k))
                } else {
                    None
                };
                // S51: pasar el ratón por una sección la abre, como en KDE.
                let seccion_encima = if sobre == SUP_LANZADOR { la.seccion_en(x, y) } else { None };
                if seccion_encima != la.seccion_encima {
                    la.seccion_encima = seccion_encima;
                    if let Some(k) = seccion_encima {
                        la.ver_seccion(k);
                        println!("  [barra] sección {}: {}", nombre_seccion(la.secciones[k].0), la.lista.nombres());
                    }
                    if b.d.lanzador_abierto && lanzador_configurado {
                        pantalla_lanzador(&mut c, &mut la, &b.tema, &b.iconos, &mut fuente, &mut medio);
                    }
                }
                let pie_encima = if sobre == SUP_LANZADOR { la.boton_pie_en(x, y) } else { None };
                if pie_encima != la.pie_encima {
                    la.pie_encima = pie_encima;
                    if b.d.lanzador_abierto && lanzador_configurado {
                        pantalla_lanzador(&mut c, &mut la, &b.tema, &b.iconos, &mut fuente, &mut medio);
                    }
                }
                let encima_p = if sobre == SUP_PROC { procs.mon.en(x, y) } else { None };
                if b.d.procesos_abierto && encima_p != procs.mon.encima {
                    procs.mon.encima = encima_p;
                    if procs.listo {
                        pantalla_procesos(&mut c, &mut procs, &med, &b.tema, &mut fuente, &mut medio, &b.simbolos);
                    }
                }
                // Los avisos: el ratón sobre los emergentes (para su tiempo) y sobre el centro.
                avs.raton(&mut c, sobre, x, y, &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj());
                if fila_encima != la.encima {
                    la.encima = fila_encima;
                    if b.d.lanzador_abierto && lanzador_configurado {
                        pantalla_lanzador(&mut c, &mut la, &b.tema, &b.iconos, &mut fuente, &mut medio);
                    }
                }
            }
            // S10: un botón sobre los menús (los títulos en la barra, lo desplegado): suyo.
            (PUNTERO, wl_pointer::ev::BUTTON)
                if b.mb.raton(&mut c, donde_menus(sobre, inst_menus(&b, &bs).map(|k| bs.inst[k].sup())), x, y, Some((palabra(2), palabra(3) == 1)), &b.tema.clone(), &mut fuente, &mut medio).is_some() =>
            {
                pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
            }
            (PUNTERO, wl_pointer::ev::AXIS) if barra_menus::es_suya(sobre) && palabra(1) == 0 => {
                b.mb.rueda(&mut c, sobre, x, y, kit::controles::pasos_rueda(palabra(2)), &b.tema.clone(), &mut fuente, &mut medio);
            }
            // El botón derecho sobre una barra: sus ajustes (Ajustes > Barra), como el "Bar settings" de DMS.
            (PUNTERO, wl_pointer::ev::BUTTON) if palabra(2) == BOTON_DERECHO && palabra(3) == 1 && bs.inst.iter().any(|i| i.sup() == sobre) => {
                let r = dashos::canal_pedir(CENTRO, b"abrir barra", &[]);
                println!("  [barra] abre Ajustes > Barra: {}", r);
            }
            // Soltar sobre una barra: lo pulsado vuelve a su forma (la animación sigue).
            (PUNTERO, wl_pointer::ev::BUTTON) if palabra(2) == BOTON_IZQUIERDO && palabra(3) == 0 => {
                let ahora = dashos::ahora_us();
                for i in bs.inst.iter_mut() {
                    if let Some(p) = i.pulso.as_mut()
                        && p.2.is_none()
                    {
                        p.2 = Some(ahora.max(p.1 + DURA_RAPIDA_US / 3));
                    }
                }
            }
            (PUNTERO, wl_pointer::ev::BUTTON) if palabra(2) == BOTON_IZQUIERDO && palabra(3) == 1 => {
                if let Some(k) = bs.inst.iter().position(|i| i.sup() == sobre && i.lista) {
                    let Some(d) = disposicion(&b, &bs, k, &mut fuente, &mut medio) else { continue };
                    let Some(sitio) = d.en(x, y) else { continue };
                    bs.inst[k].pulso = Some((sitio, dashos::ahora_us(), None));
                    let pieza = d.pieza(sitio).map(|p| p.r).unwrap_or(Rect::new(x, y, 1, 1));
                    let pos = cfg_de(&b, &bs.inst[k]).map_or(Posicion::Arriba, |cb| cb.posicion);
                    let ancla = ancla_de(&bs.inst[k], pos, pieza);
                    match accion(&d, sitio) {
                        Accion::Lanzador => alternar(&mut c, &mut b, &mut bs, &mut la, &mut lanzador_configurado, &mut fuente, &mut medio),
                        Accion::Espacio(n) => {
                            // S27: ver ese espacio; lo hace el compositor, que contesta con `espacios`.
                            let mut e = Escritor::new();
                            e.empezar(TEMA, dashos_tema_v1::req::ESPACIO).uint(n).fin();
                            c.mandar(&e);
                            println!("  [barra] pide el espacio {}", n);
                        }
                        Accion::Panel => {
                            let mut e = Escritor::new();
                            e.empezar(TEMA, dashos_tema_v1::req::PANEL).fin();
                            c.mandar(&e);
                            println!("  [barra] pide el panel rápido");
                        }
                        Accion::Procesos => {
                            if b.d.procesos_abierto {
                                cerrar_procesos(&mut c, &mut b, &mut procs);
                            } else {
                                abrir_procesos(&mut c, &mut b, &mut procs, &mut med, ancla, alto_util_principal(&bs));
                            }
                        }
                        // S27 (dms-avisos): el reloj abre o cierra el Dash (con el centro de avisos abierto, se cierra
                        // antes).
                        Accion::Reloj => match dash.take() {
                            Some(d) => d.cerrar(&mut c),
                            None => {
                                avs.cerrar_centro(&mut c);
                                b.d.historial_abierto = false;
                                let actuales = avs.actuales(&mut c, 8);
                                let persona = quien_delante(&mut c);
                                dash = dash_reloj::Dash::abrir(&mut c, &reloj(), ancho_principal(&bs), actuales, persona, (b.d.cpu, b.d.memoria));
                            }
                        },
                        // Rama sonido-pro: los botones de la música, al programa que suena (por el servicio).
                        Accion::Medio(n) if medio_id != 0 => {
                            use dashos::protocolo::sonido as sp;
                            let orden = [sp::ORDEN_ANTERIOR, sp::ORDEN_REPRODUCIR_PAUSAR, sp::ORDEN_SIGUIENTE][(n as usize).clamp(1, 3) - 1];
                            let b2: Vec<u8> = [sp::MEDIOS_ORDEN, medio_id, orden].iter().flat_map(|w| w.to_le_bytes()).collect();
                            dashos::canal_pedir(sonido_llave, &b2, &[]);
                            println!("  [barra] música: botón {}", n);
                        }
                        // S51, parte 2: un programa de la barra de tareas: traer su ventana (la siguiente a la que
                        // tiene el teclado, si son varias) o, sin ventanas, abrirlo.
                        Accion::Tarea(i) => {
                            if let Some(t) = b.tareas.get(i).cloned() {
                                if t.ventanas.is_empty() {
                                    let e = t.entrada();
                                    let r = match e.mundo {
                                        Mundo::DashOS if e.es_explorador() => abrir_explorador(&mut c),
                                        Mundo::DashOS if e.es_ajustes() => dashos::canal_pedir(CENTRO, b"abrir apariencia", &[]) as i32,
                                        Mundo::DashOS => lanzar(&mut c, &e.clave).0,
                                        Mundo::Amiga => lanzar_caja(&mut c, s::LANZAR_AMIGA, &e.clave),
                                        Mundo::Linux => lanzar_caja(&mut c, s::LANZAR_LINUX, &e.clave),
                                        Mundo::Archivos => 0,
                                    };
                                    println!("  [barra] barra de tareas: abre {}: {}", t.programa, r);
                                } else {
                                    let k = t.ventanas.iter().position(|v| v.2).map_or(0, |k| (k + 1) % t.ventanas.len());
                                    let id = t.ventanas[k].0;
                                    let mut e = Escritor::new();
                                    e.empezar(DOCK, dashos_dock_v1::req::ACTIVAR).uint(id).fin();
                                    c.mandar(&e);
                                    println!("  [barra] barra de tareas: trae la ventana {} de {}", id, t.programa);
                                }
                            }
                        }
                        Accion::Avisos if avs.activo => {
                            avs.alternar_centro(&mut c, &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj());
                            b.d.historial_abierto = avs.centro_abierto();
                            b.d.sin_leer = avs.sin_leer;
                        }
                        _ => {}
                    }
                    pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                } else if sobre == SUP_PROC && b.d.procesos_abierto {
                    // S27, oleada 6: el monitor de procesos (filtros, columnas, filas, cerrar, el monitor del sistema).
                    let hecho = procs.mon.clic(x, y);
                    if hecho_procesos(&mut c, &mut b, &mut procs, &mut med, hecho, &mut fuente, &mut medio) {
                        pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                    }
                } else if dash.as_ref().is_some_and(|d| d.suya(sobre)) {
                    let hecho = match dash.as_mut() {
                        Some(d) => d.clic(&mut c, x, y, &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj()),
                        None => dash_reloj::Hecho::Nada,
                    };
                    match hecho {
                        dash_reloj::Hecho::Nada => {}
                        otro => {
                            if let Some(d) = dash.take() {
                                d.cerrar(&mut c);
                            }
                            if let dash_reloj::Hecho::CentroDeAvisos = otro {
                                avs.alternar_centro(&mut c, &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj());
                                b.d.historial_abierto = avs.centro_abierto();
                                pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                            }
                        }
                    }
                } else if avs.suya(sobre) {
                    avs.clic(&mut c, sobre, x, y, &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj());
                    if b.d.historial_abierto != avs.centro_abierto() || b.d.sin_leer != avs.sin_leer {
                        b.d.historial_abierto = avs.centro_abierto();
                        b.d.sin_leer = avs.sin_leer;
                        pintar_todas(&mut c, &b, &mut bs, &mut fuente, &mut medio);
                    }
                } else if sobre == SUP_LANZADOR && b.d.lanzador_abierto && let Some(k) = la.boton_pie_en(x, y) {
                    // S51: el pie del menú por secciones. Se cierra el menú y se pide a `sesiones` (bloquear, o apagar,
                    // reiniciar o cerrar sesión, como el panel rápido).
                    alternar(&mut c, &mut b, &mut bs, &mut la, &mut lanzador_configurado, &mut fuente, &mut medio);
                    let que = ["bloquear", "cerrar sesión", "reiniciar", "apagar"][k];
                    match ENERGIA_K[k].0 {
                        // Bloquear, al compositor, como el candado del panel (`sesiones` no deja: la barra no es de la
                        // persona).
                        None => {
                            let mut e = Escritor::new();
                            e.empezar(TEMA, dashos_tema_v1::req::BLOQUEAR).fin();
                            c.mandar(&e);
                            println!("  [barra] menú: bloquear");
                        }
                        Some(modo) => println!("  [barra] menú: {}: {}", que, pedir_apagado(modo)),
                    }
                } else if sobre == SUP_LANZADOR && b.d.lanzador_abierto {
                    if let Some(k) = (0..la.lista.filas).find(|&k| la.fila(k).contiene(x, y)).and_then(|k| la.lista.en_fila(k)) {
                        la.lista.elegido = k;
                        lanzar_elegido(&mut c, &mut b, &mut bs, &mut la, &mut lanzador_configurado, &mut fuente, &mut medio);
                    }
                }
                continue;
            }
            // La rueda sobre el centro de avisos.
            (PUNTERO, wl_pointer::ev::AXIS) if avs.suya(sobre) && palabra(1) == 0 => {
                avs.rueda(&mut c, sobre, kit::controles::pasos_rueda(palabra(2)), &b.tema, &mut avisos_vista::Letras { f: &mut fuente, m: &mut medio }, &reloj());
            }
            (1, wl_display::ev::ERROR) => {
                println!("  [barra] error de protocolo en el objeto {}", palabra(0));
                return 6;
            }
            _ => {}
        }
    }
}

/// Las barras configuradas nuevas (el texto de `ENV:Desktop/bar`; vacío, lo de serie). Si cambian, `true`.
fn poner_cfg(b: &mut Barra, texto: &[u8]) -> bool {
    let (cfg, avisos) = if texto.is_empty() { (Config::de_serie(), Vec::new()) } else { Config::leer(texto) };
    for a in avisos.iter().take(8) {
        println!("  [barra] {}: {}", barra_config::FICHERO, a);
    }
    if avisos.len() > 8 {
        println!("  [barra] {}: y {} cosas más", barra_config::FICHERO, avisos.len() - 8);
    }
    if cfg == b.leida {
        return false;
    }
    let resumen: Vec<String> = cfg
        .barras
        .iter()
        .map(|cb| alloc::format!("{} {} [{} | {} | {}]", cb.id, cb.posicion.nombre(), barra_config::escribir_zona(&cb.zonas[0]), barra_config::escribir_zona(&cb.zonas[1]), barra_config::escribir_zona(&cb.zonas[2])))
        .collect();
    println!("  [barra] configuración: {}", resumen.join(", "));
    b.cfg = cfg.del_tema(b.tema.piel.is_some());
    b.leida = cfg;
    poner_hora(b);
    true
}

/// La hora y la fecha de los widgets (con el formato de la configuración).
fn poner_hora(b: &mut Barra) {
    match hora_ahora() {
        Some(f) => {
            b.d.hora = alloc::format!("{:02}:{:02}", f.hora, f.minuto);
            b.d.fecha = barra_config::formato_fecha_con(&b.cfg.formato_fecha, f.anio, f.mes, f.dia, f.semana, &nombres_fecha());
            b.d.dia_mes = alloc::format!("{:02}/{:02}", f.dia, f.mes);
        }
        None => {
            b.d.hora.clear();
            b.d.fecha.clear();
            b.d.dia_mes.clear();
        }
    }
}

/// S13: la hora local de la zona, cómo va respecto a UTC ahora, y la hora en UTC (una vez, para las pruebas).
fn decir_hora(b: &Barra) {
    static DICHA: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    if DICHA.swap(true, core::sync::atomic::Ordering::Relaxed) {
        return;
    }
    match hora_ahora() {
        Some(f) => {
            let ns = dashos::hora_ns();
            let z = zona_de_ahora();
            let mut eti = [0u8; 10];
            let n = zona::etiqueta(z, ns / 1_000_000_000, &mut eti);
            let utc = reloj::fecha(ns);
            println!(
                "  [barra] hora: {:02}:{:02} ({}, {}; en UTC, las {:02}:{:02}), {} {}",
                f.hora, f.minuto, z.nombre, core::str::from_utf8(&eti[..n]).unwrap_or("?"), utc.hora, utc.minuto, b.d.hora, b.d.fecha
            );
        }
        None => println!("  [barra] hora: no se sabe"),
    }
}

/// La CPU, la memoria y el disco de los widgets.
fn medir_todo(b: &mut Barra, med: &mut monitor::Medidor) {
    let (cpu, mem) = medir_uso(med);
    b.d.cpu = cpu;
    b.d.memoria = mem;
    let (usada, total) = (dashos::medir(5, 0).max(0) as u64, dashos::medir(6, 0).max(0) as u64);
    b.d.memoria_bytes = (total > 0).then_some((usada, total));
    if b.cfg.barras.iter().any(|cb| cb.zonas.iter().flatten().any(|w| w.id == "disk" && w.activo)) {
        b.d.disco = medir_disco();
    }
}

/// Lo ocupado del disco del sistema (INFO de la sesión de archivos de la barra), en décimas de %.
fn medir_disco() -> Option<u32> {
    let (lectura, suyo) = dashos::canal_crear();
    let mut cab = [0u8; a::CABECERA];
    cab[0..4].copy_from_slice(&a::SESION.to_le_bytes());
    let mut r = [0u8; 32];
    let mut ll = [0u32; 1];
    let (n, k, _) = if dashos::canal_pedir(ARCHIVOS, &cab, &[suyo]) == 0 { dashos::canal_leer_plazo(lectura, &mut r, &mut ll, PLAZO_ARCHIVOS_US) } else { (-1, 0, 0) };
    if n >= 0 && k == 1 {
        dashos::cerrar(ll[0]);
    }
    let mut res = None;
    if n == 32 && k == 1 {
        let mut p = [0u8; a::CABECERA];
        p[0..4].copy_from_slice(&a::INFO.to_le_bytes());
        if dashos::canal_pedir(ARCHIVOS, &p, &[]) == 0 && dashos::canal_leer_plazo(lectura, &mut r, &mut [], PLAZO_ARCHIVOS_US).0 == 32 {
            let u = |i: usize| u64::from_le_bytes(r[i..i + 8].try_into().unwrap());
            let (estado, tam, libre) = (i32::from_le_bytes(r[0..4].try_into().unwrap()), u(8), u(16));
            if estado == a::BIEN && tam > 0 {
                res = Some((tam.saturating_sub(libre) * 1000 / tam) as u32);
            }
        }
    }
    dashos::cerrar(lectura);
    res
}

/// Unión de `dms-avisos`: lo que queda de alto en el primer monitor bajo sus barras de arriba y de abajo (su zona
/// exclusiva), para que el centro de avisos quepa; 1080 si aún no se sabe lo que mide.
fn alto_util_principal(bs: &Barras) -> i32 {
    let Some(s) = bs.salidas.first().filter(|s| s.alto > 0) else { return 1080 };
    let zonas: i32 = bs.inst.iter().filter(|i| i.salida == s.global && !i.firma.0.vertical()).map(|i| i.firma.3.max(0)).sum();
    (s.alto - zonas).max(1)
}

/// Unión de `dms-avisos`: el ancho del primer monitor (donde salen los emergentes, el centro de avisos y el Dash, que
/// piden su capa sin monitor), o el de su primera barra si aún no se sabe; 800 sin nada.
fn ancho_principal(bs: &Barras) -> i32 {
    let s = bs.salidas.first();
    match s.map(|s| s.ancho).filter(|&a| a > 0) {
        Some(a) => a,
        None => bs.inst.iter().find(|i| s.is_some_and(|s| s.global == i.salida)).or(bs.inst.first()).map_or(800, |i| i.ancho.max(1)),
    }
}
