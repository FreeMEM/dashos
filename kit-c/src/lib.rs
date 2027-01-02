//! El kit de interfaz de DashOS con ABI de C (`kit-c`): las ventanas de los programas de Dash en DashOS.
//!
//! Con `./dash --dashos`, las funciones `mui_*` de Dash (las de MUI en el Amiga) llaman a estas `dash_ui_*`
//! (`include/kit_c.h`). Por dentro es el kit (`kit/`: objetos al modo de MUI y controles de Material 3) y un cliente de
//! Wayland del compositor, como los programas nativos (`usuario/src/bin/ajustes.rs`): el mismo programa de Dash sale
//! con MUI en el Amiga y con Material 3 en DashOS.
//!
//! - Cada cosa que se crea (aplicación, ventana, grupo, control, menú, opción de menú) es un número (> 0), como los
//!   objetos de MUI en Dash.
//! - Una ventana se construye entre `dash_ui_window_begin` y `dash_ui_window_end`, con grupos que se abren y se cierran
//!   (`dash_ui_group_begin`/`end`) y los controles dentro, en orden. Una etiqueta (`dash_ui_label`) seguida de un campo,
//!   un desplegable o una casilla en el mismo grupo pasa a ser la etiqueta de ese control (Material 3); si no, es un
//!   texto.
//! - Los menús de una ventana son los del kit (`kit::menus`, S10): una fila arriba dentro de la ventana o, si el
//!   ajuste de todo el sistema lo dice (`ENV:Desktop/menus`), en la barra de arriba de la pantalla. El compositor
//!   dice dónde (`dashos_menus_v1`) y kit-c se lo da siempre, para que el cambio sea al momento; lo que se elige en la
//!   barra vuelve por el compositor. Con separadores, atajos (la tecla de MUI, como Ctrl y esa tecla), casillas,
//!   opciones y un nivel de submenú (`docs/bitacoras/menus.md`).
//! - Los eventos son números: `dash_ui_on(objeto, clase, número)` y `dash_ui_wait_event` espera al siguiente. Cerrar la
//!   primera ventana da -1 si no se dijo otro número.
//! - El montón es el del programa (`malloc`/`free` del runtime de Dash); los textos van en UTF-8 y los que se devuelven
//!   valen hasta unas cuantas llamadas después (el programa los copia).
//! - El compositor, por la llave que se llama "ventanas" en la tabla de llaves del programa (`dashos::llaves`: quien
//!   lo lanza, `inicio` o `sesiones`, dice qué es cada llave). Sin tabla (un DashOS de antes), la que diga
//!   `dash_ui_usar_llave`, o la 3 si la hay (lo que lanzaba `sesiones`), o la 1.
//! - `dash_llave("selector")`: la llave que se llama así en la tabla, para lo que el runtime de Dash hace por su
//!   cuenta (los ficheros, el selector).

#![no_std]

extern crate alloc;

#[allow(dead_code)]
#[path = "../../usuario/src/ventana_cliente.rs"]
mod ventana_cliente;

/// La consola de un programa lanzado desde el Shell nativo (`dash_con_*`).
pub mod consola;

/// El sonido (`dash_sonido_*`): una corriente por el servicio de sonido, con un hilo que pide las muestras.
pub mod sonido;

use alloc::collections::{BTreeMap, VecDeque};
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use alloc::{format, vec};
use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use core::ffi::{CStr, c_char};
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use dashos::println;
use kit::cajas::Recuadro;
use kit::controles::{Boton, Campo, Casilla, Ciclo, Deslizador, Hijo, Interfaz, Lista, Marca as MarcaGrupo, Progreso, Segmentado, Texto};
use kit::lienzo::{Lienzo, Rect};
use kit::objetos::{Arbol, Atr, Clase, Cuando, Obj, Que, Valor, atr};
use kit::menus::{Cosa as CosaMenu, Datos, Entrada as EntradaMenu, Marca, Menu, Sub};
use kit::tema::Tema;
use ventana_cliente::{ASIENTO, COMPOSITOR, Cliente, Lamina, PUNTERO, REGISTRO, SHM, TECLADO, XDG};
use wayland::Escritor;
use wayland::tablas::{
    dashos_menu_v1, dashos_menus_v1, dashos_tema_v1, wl_buffer, wl_compositor, wl_display, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm_pool,
    wl_surface, xdg_surface, xdg_toplevel, xdg_wm_base,
};

// ---- el montón: el del programa de Dash ----

unsafe extern "C" {
    fn malloc(n: usize) -> *mut u8;
    fn free(p: *mut u8);
    fn exit(codigo: i32) -> !;
}

/// `malloc` del runtime de Dash da bloques alineados a 16: lo que pide más, con hueco delante y el puntero de verdad
/// justo antes.
struct Monton;

unsafe impl GlobalAlloc for Monton {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if l.align() <= 16 {
            return unsafe { malloc(l.size().max(1)) };
        }
        let p = unsafe { malloc(l.size() + l.align() + 16) };
        if p.is_null() {
            return p;
        }
        let a = (p as usize + 16 + l.align() - 1) & !(l.align() - 1);
        unsafe { (a as *mut *mut u8).sub(1).write(p) };
        a as *mut u8
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if l.align() <= 16 {
            unsafe { free(p) }
        } else {
            unsafe { free((p as *mut *mut u8).sub(1).read()) }
        }
    }
}

#[global_allocator]
static MONTON: Monton = Monton;

#[panic_handler]
fn fallo(i: &core::panic::PanicInfo) -> ! {
    println!("  [dash-ui] fallo: {}", i);
    unsafe { exit(20) }
}

// ---- el estado (un solo hilo: el del programa) ----

struct Global<T>(UnsafeCell<Option<T>>);
unsafe impl<T> Sync for Global<T> {}

static ESTADO: Global<Estado> = Global(UnsafeCell::new(None));
/// Los eventos que esperan a `dash_ui_wait_event`. Aparte del estado: los mete el kit (los buzones) mientras atiende al
/// ratón, con el estado prestado.
static COLA: Global<VecDeque<i32>> = Global(UnsafeCell::new(None));

fn est() -> &'static mut Estado {
    unsafe { (*ESTADO.0.get()).get_or_insert_with(Estado::nuevo) }
}

fn cola() -> &'static mut VecDeque<i32> {
    unsafe { (*COLA.0.get()).get_or_insert_with(VecDeque::new) }
}

/// Los eventos de los botones de `dash_ui_request` (por encima de lo que da un programa).
const PREGUNTA: i32 = 0x7fff_0000;

// ---- clases propias ----

/// Un buzón: no se ve; cada valor que le llega (por un aviso de otro objeto) es su evento en la cola.
struct Buzon {
    id: i32,
    /// Los que llegan antes de que el programa recoja uno cuentan como uno (los movimientos del ratón).
    juntar: bool,
}

impl Clase for Buzon {
    fn nombre(&self) -> &'static str {
        "buzón"
    }

    fn ajustar(&self, _a: Atr, _v: Valor, _attrs: &BTreeMap<Atr, Valor>) -> Option<Valor> {
        if !(self.juntar && cola().contains(&self.id)) {
            cola().push_back(self.id);
        }
        None
    }
}

// ---- lo que es cada número ----

#[derive(Clone, Copy, PartialEq)]
enum Cosa {
    App,
    Ventana(usize),
    Grupo(usize),
    /// Un control (o un texto) de la ventana.
    Obj(usize, Obj),
    /// Una etiqueta: su texto, y si pasó a ser la etiqueta de un control, cuál.
    Etiqueta(usize, Obj),
    Menu(usize, usize),
    /// Una opción de un menú: ventana, menú, su puesto y, si está en un submenú, su puesto dentro.
    Opcion(usize, usize, usize, Option<usize>),
}

/// Una cosa de un menú de la ventana, como la da el programa.
enum OpcionMenu {
    /// `numero`: el del menú del kit (1, 2... por ventana, en el orden en que se crean); `id`, el evento del programa.
    Entrada { titulo: String, tecla: String, id: i32, numero: u32, activa: bool, marca: Marca },
    Separador,
    Sub { titulo: String, activo: bool, opciones: Vec<OpcionMenu> },
}

struct MenuVentana {
    titulo: String,
    activo: bool,
    opciones: Vec<OpcionMenu>,
}

/// Qué es un grupo abierto.
enum Grupo {
    Fila,
    Columna,
    /// Con marco y título (`dash_ui_frame_begin`): su `cajas::Recuadro`.
    Recuadro(Obj),
    /// Páginas (`dash_ui_register_begin`), una por hijo: los botones segmentados que las eligen.
    Paginas(Obj),
    /// En dos columnas (`dash_ui_columns_begin`): una etiqueta que no pasó a su control va en su fila.
    Columnas,
}

/// Un grupo abierto mientras se construye una ventana.
struct Marco {
    grupo: Grupo,
    hijos: Vec<Hijo>,
    /// La última etiqueta, si es el último hijo: el control que venga detrás la toma.
    etiqueta: Option<(u32, Obj)>,
}

/// Lo que se ve de una ventana abierta: su superficie, su búfer y el tamaño.
struct Superficie {
    sup: u32,
    xsup: u32,
    top: u32,
    bufer: u32,
    lamina: Lamina,
    /// Cuál de sus dos sitios de memoria usa (cambia al cambiar de tamaño).
    alterna: bool,
    medida: (i32, i32),
    pedida: (i32, i32),
    configurada: bool,
}

struct Ventana {
    titulo: String,
    /// Mientras se construye: el árbol y los grupos abiertos.
    arbol: Option<Arbol>,
    pila: Vec<Marco>,
    menus: Vec<MenuVentana>,
    interfaz: Option<Interfaz>,
    sup: Option<Superficie>,
    /// El número que da su botón de cerrar (`dash_ui_on(v, 2, n)`).
    al_cerrar: Option<i32>,
    /// Las listas y sus líneas.
    listas: BTreeMap<Obj, Vec<String>>,
    /// Las etiquetas que pasaron a un control: su texto.
    etiquetas: BTreeMap<Obj, (String, Option<Obj>)>,
    /// Los grupos de páginas: sus botones, la marca de cada página y la que se ve.
    paginas: Vec<(Obj, Vec<Obj>, usize)>,
    /// Hay que volver a colocar (algo cambió de texto) y dibujar.
    recolocar: bool,
    dicha: bool,
    /// S10: el siguiente número de opción de menú; su `dashos_menu_v1` (si el compositor lo tiene) y lo último que
    /// se le mandó.
    siguiente_numero: u32,
    menu_obj: Option<u32>,
    menu_dicho: Vec<u8>,
    /// Lo último dicho por la consola de lo que se ve de su menú desplegado (`Menus::lo_que_se_ve`).
    menu_visto: String,
    /// Tiene una zona en crudo (`dash_ui_canvas_raw`): sin margen ni esquinas redondas, la zona es toda la ventana.
    cruda: bool,
}

/// Dónde se proyectan los píxeles de las ventanas: dos sitios de 256 MB por ventana desde 320 GB (lejos del montón de
/// Dash, desde 4 GB, y de los PIE, de 128 a 256 GB).
const VA_VENTANAS: usize = 0x50_0000_0000;
const SITIO: usize = 0x1000_0000;
/// Lo más grande de una ventana: lo que cabe en un sitio (8192 × 8192 × 4 = 256 MB). Antes era 1920 × 1200, y en una
/// pantalla mayor (2560 × 1440) lo que pasaba de ahí salía negro en el escritorio (lo vio el usuario).
const MAX_ANCHO: i32 = 8192;
const MAX_ALTO: i32 = 8192;
const _: () = assert!(MAX_ANCHO as usize * MAX_ALTO as usize * 4 <= SITIO);
/// Lo más pequeño de una ventana (Material 3: un diálogo mide al menos 280).
const MIN_ANCHO: i32 = 280;
/// El objeto del tema del sistema (`dashos_tema_v1`), como en Ajustes.
const TEMA: u32 = 43;
/// S10: el objeto de `dashos_menus_v1` (dónde van los menús).
const MENUS: u32 = 44;
/// Los sitios de los menús (`dashos_menus_v1.sitio`).
const SITIO_BARRA: u32 = 1;

struct Estado {
    cosas: Vec<Cosa>,
    ventanas: Vec<Ventana>,
    construyendo: Option<usize>,
    /// El menú que se está llenando (ventana, menú) y, entre `dash_ui_menu_sub_begin` y `_end`, su submenú.
    menu: Option<(usize, usize)>,
    sub: Option<usize>,
    /// Los submenús que se empezaron dentro de otro y no valen (no hay segundo nivel, como en el Amiga): hasta sus
    /// `_sub_end`, lo que venga no se pone en ningún sitio.
    sub_malos: u32,
    /// S10: si el compositor sabe de menús, y dónde van (0 dentro, 1 en la barra).
    con_menus: bool,
    sitio: u32,
    cliente: Option<Cliente>,
    llave: u32,
    siguiente_id: u32,
    tema: Tema,
    tema_actual: (u32, bool),
    puntero: Option<usize>,
    teclado: Option<usize>,
    xy: (i32, i32),
    pulsado: bool,
    /// Los textos devueltos, que valen unas cuantas llamadas.
    textos: [Vec<u8>; 8],
    texto_i: usize,
    /// La pregunta abierta (`dash_ui_request`): solo ella atiende.
    pregunta: Option<usize>,
    /// Las zonas de dibujo (`dash_ui_canvas`).
    zonas: Vec<ZonaC>,
    /// C4: el temporizador: cuándo (µs de `dashos::ahora_us`) y su evento.
    reloj: Option<(u64, i32)>,
    /// El reloj vencido cedió el turno a un evento de la ventana: la vez siguiente es suya (`antes_que_el_reloj`).
    cedido: bool,
    /// Lo dicho por la consola de las ventanas en crudo (teclas, botones, puntero): las primeras de cada, para las
    /// pruebas y para depurar.
    dichos_crudo: [u32; 3],
    /// Lo último copiado de un campo de texto: lo que se pega si no hay portapapeles del sistema.
    copiado: String,
}

/// El portapapeles del sistema (`dash_ui_portapapeles`): 0 si no lo hay.
static LEER_PORTAPAPELES: AtomicUsize = AtomicUsize::new(0);
static PONER_PORTAPAPELES: AtomicUsize = AtomicUsize::new(0);
type Leer = unsafe extern "C" fn(*mut c_char, usize) -> usize;
type Poner = unsafe extern "C" fn(*const c_char, usize);
/// Lo más que se lee de él para un campo (un campo toma menos).
const MAX_PORTAPAPELES: usize = 16384;

/// Una zona de dibujo: su número, su ventana, lo que comparte con el kit y el evento que pide pintarla (al verse por
/// primera vez y con cada tamaño nuevo).
struct ZonaC {
    h: i32,
    w: usize,
    estado: alloc::rc::Rc<core::cell::RefCell<kit::zona::Estado>>,
    al_pintar: Option<i32>,
    avisado: (i32, i32),
}

impl Estado {
    fn nuevo() -> Estado {
        Estado {
            cosas: Vec::new(),
            ventanas: Vec::new(),
            construyendo: None,
            menu: None,
            sub: None,
            sub_malos: 0,
            con_menus: false,
            sitio: 0,
            cliente: None,
            llave: 0,
            siguiente_id: 1000,
            tema: Tema::CLARO,
            tema_actual: (0xff67_50a4, false),
            puntero: None,
            teclado: None,
            xy: (0, 0),
            pulsado: false,
            textos: Default::default(),
            texto_i: 0,
            pregunta: None,
            zonas: Vec::new(),
            reloj: None,
            cedido: false,
            dichos_crudo: [0; 3],
            copiado: String::new(),
        }
    }

    fn cosa(&mut self, c: Cosa) -> i32 {
        self.cosas.push(c);
        self.cosas.len() as i32
    }

    fn de(&self, h: i32) -> Option<Cosa> {
        if h <= 0 { None } else { self.cosas.get(h as usize - 1).copied() }
    }

    fn id(&mut self) -> u32 {
        self.siguiente_id += 1;
        self.siguiente_id
    }

    fn devolver(&mut self, t: &str) -> *const c_char {
        let i = self.texto_i;
        self.texto_i = (i + 1) % self.textos.len();
        let b = &mut self.textos[i];
        b.clear();
        b.extend_from_slice(t.as_bytes());
        b.push(0);
        b.as_ptr() as *const c_char
    }

    /// Se conecta al compositor y pide lo de siempre: compositor, memoria compartida, xdg, el asiento (ratón y
    /// teclado) y el tema del sistema.
    fn conectar(&mut self) -> bool {
        if self.cliente.is_some() {
            return true;
        }
        // La que se llama "ventanas" en la tabla de llaves: lo dice quien lanzó el programa, y manda sobre lo que diga
        // `dash_ui_usar_llave` (el runtime de Dash de antes la adivina por cuántas llaves trae, y con las 4 de
        // `sesiones` se equivoca). Sin tabla (un DashOS de antes): la que se dijo, o la 3 si existe (lo que lanzaba
        // `sesiones`), o la 1 (lo que lanzaba `inicio`).
        let llave = if let Some(l) = dashos::llaves::buscar("ventanas") {
            l
        } else if self.llave != 0 {
            self.llave
        } else if dashos::memoria_tamano(3) != -2 {
            3
        } else {
            1
        };
        ventana_cliente::usar_llave(llave);
        let Some(mut c) = Cliente::conectar() else { return false };
        let Some(globales) = c.globales() else { return false };
        let global = |n: &str| globales.iter().find(|g| g.1 == n).map(|g| (g.0, g.2));
        let (Some(gc), Some(gs), Some(gx), Some(ga)) =
            (global("wl_compositor"), global("wl_shm"), global("xdg_wm_base"), global("wl_seat"))
        else {
            println!("  [dash-ui] al compositor le faltan globales");
            return false;
        };
        let mut e = Escritor::new();
        e.empezar(REGISTRO, wl_registry::req::BIND).uint(gc.0).texto(Some("wl_compositor")).uint(6).uint(COMPOSITOR).fin();
        e.empezar(REGISTRO, wl_registry::req::BIND).uint(gs.0).texto(Some("wl_shm")).uint(1).uint(SHM).fin();
        e.empezar(REGISTRO, wl_registry::req::BIND).uint(gx.0).texto(Some("xdg_wm_base")).uint(6).uint(XDG).fin();
        e.empezar(REGISTRO, wl_registry::req::BIND).uint(ga.0).texto(Some("wl_seat")).uint(7).uint(ASIENTO).fin();
        e.empezar(ASIENTO, wl_seat::req::GET_POINTER).uint(PUNTERO).fin();
        e.empezar(ASIENTO, wl_seat::req::GET_KEYBOARD).uint(TECLADO).fin();
        if let Some((gt, v)) = global("dashos_tema_v1") {
            e.empezar(REGISTRO, wl_registry::req::BIND).uint(gt).texto(Some("dashos_tema_v1")).uint(v.min(2)).uint(TEMA).fin();
        }
        // S10: dónde van los menús. Sin él (un compositor de antes), dentro de la ventana.
        if let Some((gm, _)) = global("dashos_menus_v1") {
            e.empezar(REGISTRO, wl_registry::req::BIND).uint(gm).texto(Some("dashos_menus_v1")).uint(1).uint(MENUS).fin();
            self.con_menus = true;
        }
        c.mandar(&e);
        self.cliente = Some(c);
        true
    }

    fn mandar(&mut self, e: &Escritor) {
        if let Some(c) = self.cliente.as_mut() {
            c.mandar(e);
        }
    }

    fn arbol(&mut self, w: usize) -> Option<&mut Arbol> {
        let v = self.ventanas.get_mut(w)?;
        match v.interfaz.as_mut() {
            Some(i) => Some(&mut i.arbol),
            None => v.arbol.as_mut(),
        }
    }

    /// Un control nuevo en el grupo abierto de la ventana que se construye.
    fn control(&mut self, clase: impl Clase + 'static, attrs: &[(Atr, Valor)]) -> i32 {
        let Some(w) = self.construyendo else { return 0 };
        let tomar_etiqueta = matches!(clase.nombre(), "campo" | "ciclo" | "casilla");
        let v = &mut self.ventanas[w];
        let Some(arbol) = v.arbol.as_mut() else { return 0 };
        let o = arbol.crear(clase, attrs);
        let Some(marco) = v.pila.last_mut() else { return 0 };
        // Una etiqueta justo delante: pasa a ser la de este control (Material 3), si no tiene.
        if let Some((_, et)) = marco.etiqueta.take() {
            if tomar_etiqueta && matches!(marco.hijos.last(), Some(Hijo::Obj(x)) if *x == et) {
                let texto = v.etiquetas.get(&et).map(|e| e.0.clone()).unwrap_or_default();
                marco.hijos.pop();
                arbol.poner(o, atr::ETIQUETA, Valor::Texto(texto));
                if let Some(e) = v.etiquetas.get_mut(&et) {
                    e.1 = Some(o);
                }
            }
        }
        marco.hijos.push(Hijo::Obj(o));
        self.cosa(Cosa::Obj(w, o))
    }

    /// Dónde está una cosa: su ventana y su objeto (el control de una etiqueta que pasó a él).
    fn objeto(&self, h: i32) -> Option<(usize, Obj)> {
        match self.de(h)? {
            Cosa::Obj(w, o) => Some((w, o)),
            Cosa::Etiqueta(w, o) => Some((w, o)),
            _ => None,
        }
    }

    /// Si es un desplegable de `dash_ui_combo` (un ciclo con sus líneas aparte).
    fn combo(&mut self, w: usize, o: Obj) -> bool {
        self.clase(w, o) == "ciclo" && self.ventanas[w].listas.contains_key(&o)
    }

    fn clase(&mut self, w: usize, o: Obj) -> &'static str {
        self.arbol(w).and_then(|a| a.objeto(o)).map_or("", |x| x.clase.nombre())
    }

    /// S10: los menús de la ventana `w` como los del kit: títulos y atajos limpios y recortados, y lo que pasa de los
    /// topes de `wayland::menus`, fuera (y se dice una vez).
    fn datos_menus(&self, w: usize) -> Datos {
        use kit::menus::texto_limpio;
        use wayland::menus::{MAX_ATAJO, MAX_COSAS, MAX_ENTRADAS, MAX_MENUS, MAX_SUB, MAX_TITULO};
        let titulo = |t: &str| {
            let t = texto_limpio(t, MAX_TITULO);
            if t.trim().is_empty() { String::from("?") } else { t }
        };
        let mut entradas = 0usize;
        let mut cortado = false;
        let cosa = |o: &OpcionMenu, entradas: &mut usize, cortado: &mut bool| -> Option<CosaMenu> {
            match o {
                OpcionMenu::Entrada { titulo: t, tecla, numero, activa, marca, .. } => {
                    if *entradas >= MAX_ENTRADAS {
                        *cortado = true;
                        return None;
                    }
                    *entradas += 1;
                    // La tecla de MUI ("Q") es Ctrl y esa tecla.
                    let atajo = match tecla.chars().find(|c| !c.is_control() && !c.is_whitespace()) {
                        Some(c) => texto_limpio(&format!("Ctrl+{}", c.to_uppercase()), MAX_ATAJO),
                        None => String::new(),
                    };
                    Some(CosaMenu::Entrada(EntradaMenu { numero: *numero, titulo: titulo(t), atajo, activa: *activa, marca: *marca }))
                }
                OpcionMenu::Separador => Some(CosaMenu::Separador),
                OpcionMenu::Sub { .. } => None,
            }
        };
        let mut menus = Vec::new();
        for m in self.ventanas[w].menus.iter() {
            if menus.len() >= MAX_MENUS {
                cortado = true;
                break;
            }
            let mut cosas = Vec::new();
            for o in &m.opciones {
                if cosas.len() >= MAX_COSAS {
                    cortado = true;
                    break;
                }
                if let OpcionMenu::Sub { titulo: t, activo, opciones } = o {
                    let mut sub = Vec::new();
                    for x in opciones {
                        if sub.len() >= MAX_SUB {
                            cortado = true;
                            break;
                        }
                        sub.extend(cosa(x, &mut entradas, &mut cortado));
                    }
                    cosas.push(CosaMenu::Sub(Sub { titulo: titulo(t), activo: *activo, cosas: sub }));
                } else {
                    cosas.extend(cosa(o, &mut entradas, &mut cortado));
                }
            }
            menus.push(Menu { titulo: titulo(&m.titulo), activo: m.activo, cosas });
        }
        let datos = Datos { menus };
        if cortado {
            println!("  [dash-ui] los menús de \"{}\" pasan de los topes: lo de más no se ve", self.ventanas[w].titulo);
        }
        match datos.escribir() {
            Ok(_) => datos,
            Err(f) => {
                println!("  [dash-ui] los menús de \"{}\" no valen ({}): sin menús", self.ventanas[w].titulo, f.porque);
                Datos::default()
            }
        }
    }

    /// Los menús de la ventana, otra vez en su interfaz y en el compositor.
    fn rehacer_menu(&mut self, w: usize) {
        if self.ventanas.get(w).is_none_or(|v| v.interfaz.is_none()) {
            return;
        }
        let datos = self.datos_menus(w);
        if let Some(i) = self.ventanas[w].interfaz.as_mut() {
            i.poner_menus(datos);
        }
        self.ventanas[w].recolocar = true;
        self.mandar_menu(w);
    }

    /// S10: los menús de la ventana `w` al compositor, si cambiaron desde lo último.
    fn mandar_menu(&mut self, w: usize) {
        let Some(mid) = self.ventanas.get(w).and_then(|v| v.menu_obj) else { return };
        let datos = self.ventanas[w].interfaz.as_ref().and_then(|i| i.menus.as_ref()).and_then(|m| m.datos.escribir().ok()).unwrap_or_default();
        if datos == self.ventanas[w].menu_dicho {
            return;
        }
        let mut e = Escritor::new();
        e.empezar(mid, dashos_menu_v1::req::PONER).array(&datos).fin();
        self.ventanas[w].menu_dicho = datos;
        self.mandar(&e);
    }

    /// S10: lo que dejó un evento en los menús de la interfaz de `w`: lo elegido, a la cola (con el número del
    /// programa); las marcas que cambiaron, al modelo de kit-c y al compositor; F10 con los menús en la barra, al
    /// compositor.
    fn tras_menus(&mut self, w: usize) {
        let Some(i) = self.ventanas.get_mut(w).and_then(|v| v.interfaz.as_mut()) else { return };
        let mut elegidos = Vec::new();
        while let Some(n) = i.elegido_menu() {
            elegidos.push(n);
        }
        let abrir = core::mem::take(&mut i.abrir_fuera);
        // Lo que se ve de lo desplegado (cambia con el teclado y la rueda), para las pruebas: solo si cambió.
        let visto = i.menus.as_ref().map(|m| m.lo_que_se_ve()).unwrap_or_default();
        if visto != self.ventanas[w].menu_visto {
            if !visto.is_empty() {
                println!("  [dash-ui] se ve: {}", visto);
            }
            self.ventanas[w].menu_visto = visto;
        }
        let Some(i) = self.ventanas.get_mut(w).and_then(|v| v.interfaz.as_mut()) else { return };
        let cambiado = i.menus.as_mut().is_some_and(|m| core::mem::take(&mut m.cambiado));
        if cambiado {
            // Las marcas, de vuelta al modelo de kit-c (si no, rehacer los menús las perdería).
            let marcas: Vec<(u32, Marca)> = i.menus.as_ref().map(|m| m.datos.entradas().map(|(e, _)| (e.numero, e.marca)).collect()).unwrap_or_default();
            for m in self.ventanas[w].menus.iter_mut() {
                for o in m.opciones.iter_mut() {
                    let subs: &mut [OpcionMenu] = match o {
                        OpcionMenu::Sub { opciones, .. } => opciones,
                        _ => core::slice::from_mut(o),
                    };
                    for x in subs {
                        if let OpcionMenu::Entrada { numero, marca, .. } = x
                            && let Some((_, m)) = marcas.iter().find(|p| p.0 == *numero)
                        {
                            *marca = *m;
                        }
                    }
                }
            }
            self.mandar_menu(w);
        }
        for n in elegidos {
            if let Some(id) = self.id_de_numero(w, n) {
                cola().push_back(id);
            }
        }
        if abrir && let Some(mid) = self.ventanas[w].menu_obj {
            let mut e = Escritor::new();
            e.empezar(mid, dashos_menu_v1::req::ABRIR).fin();
            self.mandar(&e);
        }
    }

    /// El evento del programa de la opción `numero` de la ventana `w`.
    fn id_de_numero(&self, w: usize, n: u32) -> Option<i32> {
        fn buscar(os: &[OpcionMenu], n: u32) -> Option<i32> {
            os.iter().find_map(|o| match o {
                OpcionMenu::Entrada { numero, id, .. } if *numero == n => Some(*id),
                OpcionMenu::Sub { opciones, .. } => buscar(opciones, n),
                _ => None,
            })
        }
        self.ventanas.get(w)?.menus.iter().find_map(|m| buscar(&m.opciones, n))
    }

    /// La opción de menú de una cosa `Opcion`.
    fn opcion(&mut self, c: Cosa) -> Option<&mut OpcionMenu> {
        let Cosa::Opcion(w, m, k, j) = c else { return None };
        let o = self.ventanas.get_mut(w)?.menus.get_mut(m)?.opciones.get_mut(k)?;
        match (j, o) {
            (None, o) => Some(o),
            (Some(j), OpcionMenu::Sub { opciones, .. }) => opciones.get_mut(j),
            _ => None,
        }
    }

    /// Las líneas de una lista, otra vez en ella; la elegida sigue dentro.
    fn rehacer_lista(&mut self, w: usize, o: Obj) {
        let Some(lineas) = self.ventanas.get(w).and_then(|v| v.listas.get(&o)) else { return };
        let n = lineas.len() as i64;
        let texto = lineas.iter().map(|l| sin_codigos(l).replace('|', "¦")).collect::<Vec<_>>().join("|");
        if let Some(a) = self.arbol(w) {
            a.poner(o, atr::OPCIONES, Valor::Texto(texto));
            let v = a.leer(o, atr::VALOR).map_or(-1, Valor::int);
            if v >= n {
                a.poner(o, atr::VALOR, Valor::Int(if n > 0 { n - 1 } else { -1 }));
            }
            let p = a.leer(o, atr::PRIMERA).map_or(0, Valor::int);
            if p > 0 && p >= n {
                a.poner(o, atr::PRIMERA, Valor::Int((n - 1).max(0)));
            }
        }
        self.ventanas[w].recolocar = true;
    }

    /// Abre la ventana `w`: su superficie, del tamaño que pide la interfaz.
    fn abrir(&mut self, w: usize) -> bool {
        if self.ventanas.get(w).is_none_or(|v| v.interfaz.is_none()) {
            return false;
        }
        if self.ventanas[w].sup.is_some() {
            return true;
        }
        if !self.conectar() {
            return false;
        }
        let tema = self.tema;
        let (sup, xsup, top, pool, bufer) = (self.id(), self.id(), self.id(), self.id(), self.id());
        let v = &mut self.ventanas[w];
        let i = v.interfaz.as_mut().unwrap();
        i.ctx.tema = tema;
        let m = i.medida();
        let medida = (m.min.0.clamp(MIN_ANCHO, MAX_ANCHO), m.min.1.clamp(64, MAX_ALTO));
        i.colocar(Rect::new(0, 0, medida.0, medida.1));
        let mut e = Escritor::new();
        let Some(lamina) = Lamina::nueva(&mut e, (medida.0 * medida.1 * 4) as usize, VA_VENTANAS + w * 2 * SITIO, pool) else {
            println!("  [dash-ui] sin memoria para una ventana de {}x{}", medida.0, medida.1);
            return false;
        };
        e.empezar(pool, wl_shm_pool::req::CREATE_BUFFER).uint(bufer).int(0).int(medida.0).int(medida.1).int(medida.0 * 4).uint(wayland::shm::ARGB8888).fin();
        e.empezar(COMPOSITOR, wl_compositor::req::CREATE_SURFACE).uint(sup).fin();
        e.empezar(XDG, xdg_wm_base::req::GET_XDG_SURFACE).uint(xsup).uint(sup).fin();
        e.empezar(xsup, xdg_surface::req::GET_TOPLEVEL).uint(top).fin();
        e.empezar(top, xdg_toplevel::req::SET_TITLE).texto(Some(&v.titulo)).fin();
        // S10: sus menús, al compositor (los enseña en la barra si toca).
        let con_menus = self.con_menus && v.interfaz.as_ref().is_some_and(|i| i.menus.as_ref().is_some_and(|m| !m.datos.vacio()));
        let mid = if con_menus { Some(self.siguiente_id + 1) } else { None };
        if let Some(mid) = mid {
            self.siguiente_id += 1;
            e.empezar(MENUS, dashos_menus_v1::req::MENU).uint(mid).uint(sup).fin();
        }
        let v = &mut self.ventanas[w];
        e.empezar(sup, wl_surface::req::COMMIT).fin();
        v.sup = Some(Superficie { sup, xsup, top, bufer, lamina, alterna: false, medida, pedida: (0, 0), configurada: false });
        v.recolocar = false;
        v.menu_obj = mid;
        v.menu_dicho.clear();
        self.mandar(&e);
        self.mandar_menu(w);
        true
    }

    fn cerrar(&mut self, w: usize) {
        let Some(s) = self.ventanas.get_mut(w).and_then(|v| v.sup.take()) else { return };
        let mut e = Escritor::new();
        if let Some(mid) = self.ventanas[w].menu_obj.take() {
            e.empezar(mid, dashos_menu_v1::req::DESTROY).fin();
        }
        e.empezar(s.top, xdg_toplevel::req::DESTROY).fin();
        e.empezar(s.xsup, xdg_surface::req::DESTROY).fin();
        e.empezar(s.sup, wl_surface::req::DESTROY).fin();
        e.empezar(s.bufer, wl_buffer::req::DESTROY).fin();
        s.lamina.soltar(&mut e);
        self.mandar(&e);
        if self.puntero == Some(w) {
            self.puntero = None;
        }
        if self.teclado == Some(w) {
            self.teclado = None;
        }
    }

    fn abiertas(&self) -> usize {
        self.ventanas.iter().filter(|v| v.sup.is_some()).count()
    }

    /// Dibuja la ventana `w` y lo enseña (con `adjuntar`, su búfer nuevo): solo lo que cambió desde la última vez, y
    /// eso es lo que se le dice al compositor que cambió (`damage`). Si no cambió nada, no se le manda nada.
    fn pintar(&mut self, w: usize, adjuntar: bool) {
        let v = &mut self.ventanas[w];
        v.mirar_paginas();
        let (Some(i), Some(s)) = (v.interfaz.as_mut(), v.sup.as_mut()) else { return };
        if !s.configurada {
            return;
        }
        if v.recolocar {
            i.colocar(Rect::new(0, 0, s.medida.0, s.medida.1));
            v.recolocar = false;
        }
        if adjuntar {
            i.olvidar_dibujo();
        }
        let (ancho, alto) = s.medida;
        let danos = {
            let px = s.lamina.px((ancho * alto) as usize);
            let mut l = Lienzo::new(px, ancho, alto, ancho as usize);
            i.dibujar_cambios(&mut l)
        };
        if danos.is_empty() && !adjuntar {
            return;
        }
        let mut e = Escritor::new();
        if adjuntar {
            e.empezar(s.sup, wl_surface::req::ATTACH).uint(s.bufer).int(0).int(0).fin();
        }
        for r in &danos {
            e.empezar(s.sup, wl_surface::req::DAMAGE).int(r.x).int(r.y).int(r.w).int(r.h).fin();
        }
        e.empezar(s.sup, wl_surface::req::COMMIT).fin();
        self.mandar(&e);
    }

    /// Las ventanas con algo cambiado, dibujadas otra vez.
    fn repintar(&mut self) {
        for w in 0..self.ventanas.len() {
            let v = &mut self.ventanas[w];
            let sucia = v.recolocar || v.interfaz.as_ref().is_some_and(|i| !i.arbol.sucios_sin_limpiar().is_empty());
            if sucia && v.sup.as_ref().is_some_and(|s| s.configurada) {
                self.pintar(w, false);
            }
        }
    }

    /// La primera vez que se ve: una línea con su tamaño y dónde están sus botones (para las pruebas y para depurar).
    fn decir(&mut self, w: usize) {
        let v = &mut self.ventanas[w];
        let (Some(i), Some(s)) = (v.interfaz.as_ref(), v.sup.as_ref()) else { return };
        if v.dicha {
            return;
        }
        v.dicha = true;
        let mut botones = String::new();
        // S10: los títulos de los menús, si van en la fila.
        if let Some(m) = i.menus.as_ref().filter(|m| !m.fuera) {
            for (k, menu) in m.datos.menus.iter().enumerate() {
                if let Some(r) = m.sitio_titulo(k) {
                    botones.push_str(&format!("; \"{}\" en ({}, {})", menu.titulo, r.x + r.w / 2, r.y + r.h / 2));
                }
            }
        }
        for (o, r) in &i.sitios {
            let Some(x) = i.arbol.objeto(*o) else { continue };
            if x.clase.nombre() == "botón" {
                let t = x.attrs.get(&atr::TEXTO).map(Valor::texto).unwrap_or_default();
                botones.push_str(&format!("; \"{}\" en ({}, {})", t, r.x + r.w / 2, r.y + r.h / 2));
            }
        }
        println!("  [dash-ui] ventana \"{}\" en pantalla ({}x{}){}", v.titulo, s.medida.0, s.medida.1, botones);
    }

    fn ventana_de(&self, objeto: u32) -> Option<usize> {
        self.ventanas.iter().position(|v| v.sup.as_ref().is_some_and(|s| s.sup == objeto || s.xsup == objeto || s.top == objeto))
    }

    /// Si la ventana `w` atiende al ratón y al teclado (con una pregunta abierta, solo ella).
    fn atiende(&self, w: usize) -> bool {
        self.pregunta.is_none_or(|p| p == w)
    }

    /// Un evento del compositor. Devuelve falso si se cortó la conexión.
    fn atender(&mut self, o: u32, orden: u16, cuerpo: &[u8]) -> bool {
        let palabra = |k: usize| cuerpo.get(4 * k..4 * k + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
        match (o, orden) {
            (XDG, xdg_wm_base::ev::PING) => {
                let mut e = Escritor::new();
                e.empezar(XDG, xdg_wm_base::req::PONG).uint(palabra(0)).fin();
                self.mandar(&e);
            }
            (TEMA, dashos_tema_v1::ev::ESQUEMA) => {
                kit::tema::recordar_evento_esquema(cuerpo);
            }
            (TEMA, dashos_tema_v1::ev::TEMA) => {
                let (color, oscuro) = (palabra(0) | 0xff00_0000, palabra(1) != 0);
                if (color, oscuro) != self.tema_actual {
                    self.tema_actual = (color, oscuro);
                    self.tema = Tema::del_sistema(color, oscuro);
                    for w in 0..self.ventanas.len() {
                        if let Some(i) = self.ventanas[w].interfaz.as_mut() {
                            i.ctx.tema = self.tema;
                        }
                        if self.ventanas[w].sup.as_ref().is_some_and(|s| s.configurada) {
                            self.pintar(w, false);
                        }
                    }
                }
            }
            // S10: dónde van los menús; lo de todas las ventanas cambia en el acto.
            (MENUS, dashos_menus_v1::ev::SITIO) => {
                let sitio = palabra(0);
                if sitio != self.sitio {
                    self.sitio = sitio;
                    println!("  [dash-ui] menús: {}", if sitio == SITIO_BARRA { "en la barra" } else { "dentro de la ventana" });
                    for w in 0..self.ventanas.len() {
                        if let Some(i) = self.ventanas[w].interfaz.as_mut() {
                            i.menus_fuera(sitio == SITIO_BARRA);
                            self.ventanas[w].recolocar = true;
                        }
                        self.ajustar_tamano(w);
                    }
                }
            }
            (TECLADO, wl_keyboard::ev::KEYMAP) => {
                if let Some(l) = self.cliente.as_mut().and_then(|c| c.juntador.tomar_llave()) {
                    dashos::cerrar(l);
                }
            }
            (TECLADO, wl_keyboard::ev::ENTER) => self.teclado = self.ventana_de(palabra(1)),
            (TECLADO, wl_keyboard::ev::LEAVE) => {
                // S10 (menus-pulido): lo desplegado en la fila se cierra si el teclado se va a otra ventana.
                if let Some(w) = self.ventana_de(palabra(1)).or(self.teclado)
                    && self.ventanas[w].interfaz.as_mut().is_some_and(|i| i.teclado_sale())
                {
                    println!("  [dash-ui] menús cerrados: el teclado se fue");
                    self.pintar(w, false);
                }
                self.teclado = None;
            }
            (TECLADO, wl_keyboard::ev::KEY) => {
                if let Some(w) = self.teclado.filter(|&w| self.atiende(w)) {
                    self.decir_crudo(w, 0, format_args!("tecla {} {}", palabra(2), if palabra(3) == 1 { "pulsada" } else { "soltada" }));
                    if let Some(i) = self.ventanas[w].interfaz.as_mut() {
                        if i.tecla(palabra(2), palabra(3) == 1) {
                            self.pintar(w, false);
                        }
                    }
                    self.portapapeles(w);
                    self.tras_menus(w);
                }
            }
            (PUNTERO, wl_pointer::ev::ENTER) => {
                self.puntero = self.ventana_de(palabra(1));
                self.xy = ((palabra(2) as i32) >> 8, (palabra(3) as i32) >> 8);
                self.raton(None);
            }
            (PUNTERO, wl_pointer::ev::LEAVE) => {
                self.pulsado = false;
                self.xy = (-1, -1);
                self.raton(None);
                self.puntero = None;
            }
            (PUNTERO, wl_pointer::ev::MOTION) => {
                self.xy = ((palabra(1) as i32) >> 8, (palabra(2) as i32) >> 8);
                if let Some(w) = self.puntero {
                    let (x, y) = self.xy;
                    self.decir_crudo(w, 2, format_args!("el puntero en ({}, {})", x, y));
                }
                self.raton(None);
            }
            (PUNTERO, wl_pointer::ev::BUTTON) if palabra(2) == 0x110 => {
                self.pulsado = palabra(3) == 1;
                if let Some(w) = self.puntero {
                    let (x, y) = self.xy;
                    self.decir_crudo(w, 1, format_args!("botón 1 {} en ({}, {})", if self.pulsado { "pulsado" } else { "soltado" }, x, y));
                }
                self.raton(Some(palabra(1)));
            }
            // En crudo, también el botón derecho y el medio, encima de la zona (el izquierdo va por el kit).
            (PUNTERO, wl_pointer::ev::BUTTON) if palabra(2) == 0x111 || palabra(2) == 0x112 => {
                if let Some(w) = self.puntero {
                    let (x, y) = self.xy;
                    let b = if palabra(2) == 0x111 { 2 } else { 3 };
                    self.decir_crudo(w, 1, format_args!("botón {} {} en ({}, {})", b, if palabra(3) == 1 { "pulsado" } else { "soltado" }, x, y));
                }
                self.boton_crudo(if palabra(2) == 0x111 { 2 } else { 3 }, palabra(3) == 1);
            }
            (PUNTERO, wl_pointer::ev::AXIS) if palabra(1) == 0 => {
                if let Some(w) = self.puntero.filter(|&w| self.atiende(w)) {
                    let (x, y) = self.xy;
                    if let Some(i) = self.ventanas[w].interfaz.as_mut() {
                        if i.rueda(x, y, kit::controles::pasos_rueda(palabra(2))) {
                            self.pintar(w, false);
                        }
                    }
                    self.tras_menus(w);
                }
            }
            (1, wl_display::ev::ERROR) => {
                println!("  [dash-ui] error de protocolo del compositor ({} {})", palabra(0), palabra(1));
                return false;
            }
            _ => {
                // S10: lo elegido en la barra, en el menú de una ventana.
                if orden == dashos_menu_v1::ev::ELEGIDO
                    && let Some(w) = self.ventanas.iter().position(|v| v.menu_obj == Some(o))
                {
                    let n = palabra(0);
                    let ok = self.ventanas[w].interfaz.as_mut().is_some_and(|i| i.elegir_menu_fuera(n));
                    println!("  [dash-ui] elegido en la barra: {} ({})", n, if ok { "vale" } else { "no se puede elegir" });
                    self.tras_menus(w);
                    self.pintar(w, false);
                    return true;
                }
                if let Some(w) = self.ventana_de(o) {
                    self.de_ventana(w, o, orden, cuerpo);
                }
            }
        }
        true
    }

    /// En una ventana en crudo, las primeras teclas (`cual` 0), botones (1) y movimientos del puntero (2) se dicen por la
    /// consola: así las pruebas ven que llegan.
    fn decir_crudo(&mut self, w: usize, cual: usize, que: core::fmt::Arguments) {
        const CUANTOS: [u32; 3] = [16, 16, 2];
        if self.ventanas.get(w).is_some_and(|v| v.cruda) && self.dichos_crudo[cual] < CUANTOS[cual] {
            self.dichos_crudo[cual] += 1;
            println!("  [dash-ui] en crudo: {}", que);
        }
    }

    /// El botón derecho (2) o el medio (3) en una zona en crudo de la ventana del puntero: su evento de ratón o
    /// teclado (`dash_ui_on` con 4), como el izquierdo.
    fn boton_crudo(&mut self, boton: i32, pulsado: bool) {
        let Some(w) = self.puntero.filter(|&w| self.atiende(w)) else { return };
        let (x, y) = self.xy;
        let Some(z) = self.zonas.iter().find(|z| z.w == w && z.estado.borrow().cruda && z.estado.borrow().sitio.contiene(x, y)) else { return };
        let h = z.h;
        let r = z.estado.borrow().sitio;
        if !z.estado.borrow_mut().boton_crudo(boton, pulsado, x - r.x, y - r.y) {
            return;
        }
        let Some((_, o)) = self.objeto(h) else { return };
        let Some(arbol) = self.arbol(w) else { return };
        let n = arbol.leer(o, atr::ENTRADA).map_or(0, Valor::int).wrapping_add(1);
        arbol.poner(o, atr::ENTRADA, Valor::Int(n));
    }

    /// La zona `h` pasa a crudo en su ventana, si ya tiene interfaz: sin margen ni esquinas redondas, y con el foco del
    /// teclado desde el principio (sin clic).
    fn en_crudo(&mut self, h: i32) {
        let Some((w, o)) = self.objeto(h) else { return };
        let v = &mut self.ventanas[w];
        let Some(i) = v.interfaz.as_mut() else { return };
        v.cruda = true;
        i.margen = 0;
        i.esquinas = 0;
        i.foco = Some(o);
        v.recolocar = true;
    }

    /// La ventana `w` vuelve a lo de siempre si no le queda ninguna zona en crudo.
    fn sin_crudo(&mut self, w: usize) {
        if self.zonas.iter().any(|z| z.w == w && z.estado.borrow().cruda) {
            return;
        }
        let Some(v) = self.ventanas.get_mut(w) else { return };
        v.cruda = false;
        if let Some(i) = v.interfaz.as_mut() {
            i.margen = kit::tema::medidas().margen_dialogo;
            i.esquinas = kit::tema::RADIO_VENTANA;
        }
        v.recolocar = true;
    }

    /// Lo que un campo de texto de la ventana `w` acaba de copiar o quiere pegar (Ctrl con C, X o V): con el
    /// portapapeles del sistema (`dash_ui_portapapeles`) y, sin él, con el del programa.
    fn portapapeles(&mut self, w: usize) {
        let (leer, poner) = (LEER_PORTAPAPELES.load(Relaxed), PONER_PORTAPAPELES.load(Relaxed));
        let Some(i) = self.ventanas.get_mut(w).and_then(|v| v.interfaz.as_mut()) else { return };
        if let Some(t) = i.quiere_copiar() {
            if poner != 0 {
                let f: Poner = unsafe { core::mem::transmute(poner) };
                unsafe { f(t.as_ptr() as *const c_char, t.len()) };
            }
            self.copiado = t;
        }
        if !i.quiere_pegar() {
            return;
        }
        let texto = if leer == 0 {
            self.copiado.clone()
        } else {
            let f: Leer = unsafe { core::mem::transmute(leer) };
            let mut b = vec![0u8; MAX_PORTAPAPELES];
            let n = unsafe { f(b.as_mut_ptr() as *mut c_char, b.len()) }.min(b.len());
            b.truncate(n);
            // (un corte a mitad de una letra: esa, fuera)
            String::from_utf8_lossy(&b).trim_end_matches('\u{fffd}').to_string()
        };
        if i.pegar(&texto) {
            self.pintar(w, false);
        }
    }

    fn raton(&mut self, ms: Option<u32>) {
        let Some(w) = self.puntero.filter(|&w| self.atiende(w)) else { return };
        let ((x, y), pulsado) = (self.xy, self.pulsado);
        let Some(i) = self.ventanas[w].interfaz.as_mut() else { return };
        let cambio = match ms {
            Some(ms) => i.raton_hora(x, y, pulsado, ms),
            None => i.raton(x, y, pulsado),
        };
        if cambio {
            self.pintar(w, false);
        }
        self.tras_menus(w);
    }

    /// Lo de la superficie y la ventana de `w`: configurar (el tamaño) y cerrar.
    fn de_ventana(&mut self, w: usize, o: u32, orden: u16, cuerpo: &[u8]) {
        let palabra = |k: usize| cuerpo.get(4 * k..4 * k + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
        let Some(s) = self.ventanas[w].sup.as_mut() else { return };
        if o == s.top && orden == xdg_toplevel::ev::CONFIGURE {
            s.pedida = (palabra(0) as i32, palabra(1) as i32);
        } else if o == s.top && orden == xdg_toplevel::ev::CLOSE {
            if self.pregunta == Some(w) {
                cola().push_back(PREGUNTA);
            } else if let Some(id) = self.ventanas[w].al_cerrar {
                cola().push_back(id);
            } else if w == self.primera() {
                cola().push_back(-1);
            } else {
                self.cerrar(w);
            }
        } else if o == s.xsup && orden == xdg_surface::ev::CONFIGURE {
            let mut e = Escritor::new();
            e.empezar(s.xsup, xdg_surface::req::ACK_CONFIGURE).uint(palabra(0)).fin();
            if !s.configurada {
                s.configurada = true;
                self.mandar(&e);
                self.pintar(w, true);
                self.decir(w);
                return;
            }
            // Un tamaño nuevo (0 × 0: el propio).
            let propio = self.tamano_propio(w);
            let s = self.ventanas[w].sup.as_mut().unwrap();
            let nueva = if s.pedida.0 > 0 && s.pedida.1 > 0 { (s.pedida.0.min(MAX_ANCHO), s.pedida.1.min(MAX_ALTO)) } else { propio };
            self.cambiar_tamano(w, nueva, e);
        }
    }

    /// Lo que mide la ventana `w` por sí misma (lo mínimo de su interfaz, dentro de los topes).
    fn tamano_propio(&mut self, w: usize) -> (i32, i32) {
        let i = self.ventanas[w].interfaz.as_mut().unwrap();
        let m = i.medida();
        (m.min.0.clamp(MIN_ANCHO, MAX_ANCHO), m.min.1.clamp(64, MAX_ALTO))
    }

    /// La ventana `w` a `nueva`: otra memoria, otro pool y otro búfer; los viejos se sueltan. Lo de `e` (un
    /// `ack_configure`) va delante.
    fn cambiar_tamano(&mut self, w: usize, nueva: (i32, i32), mut e: Escritor) {
        let Some(s) = self.ventanas[w].sup.as_ref() else { return };
        if nueva == s.medida {
            self.mandar(&e);
            return;
        }
        let (pool, bufer) = (self.siguiente_id + 1, self.siguiente_id + 2);
        self.siguiente_id += 2;
        let s = self.ventanas[w].sup.as_mut().unwrap();
        let va = VA_VENTANAS + w * 2 * SITIO + if s.alterna { 0 } else { SITIO };
        let Some(lamina) = Lamina::nueva(&mut e, (nueva.0 * nueva.1 * 4) as usize, va, pool) else {
            self.mandar(&e);
            return;
        };
        e.empezar(pool, wl_shm_pool::req::CREATE_BUFFER).uint(bufer).int(0).int(nueva.0).int(nueva.1).int(nueva.0 * 4).uint(wayland::shm::ARGB8888).fin();
        e.empezar(s.bufer, wl_buffer::req::DESTROY).fin();
        let vieja = core::mem::replace(&mut s.lamina, lamina);
        vieja.soltar(&mut e);
        s.bufer = bufer;
        s.alterna = !s.alterna;
        s.medida = nueva;
        let maximizada = s.pedida.0 > 0;
        self.mandar(&e);
        let v = &mut self.ventanas[w];
        if let Some(i) = v.interfaz.as_mut() {
            i.esquinas = if maximizada || v.cruda { 0 } else { kit::tema::RADIO_VENTANA };
        }
        v.recolocar = true;
        self.pintar(w, true);
    }

    /// S10: con los menús dentro o fuera cambia lo que mide la ventana: si no la ha dimensionado el compositor
    /// (maximizada), toma su tamaño propio; si no, se queda y lo de dentro se coloca otra vez.
    fn ajustar_tamano(&mut self, w: usize) {
        let Some(s) = self.ventanas[w].sup.as_ref() else { return };
        if !s.configurada {
            return;
        }
        if s.pedida.0 > 0 && s.pedida.1 > 0 {
            self.pintar(w, false);
            return;
        }
        let nueva = self.tamano_propio(w);
        let antes = self.ventanas[w].sup.as_ref().unwrap().medida;
        if nueva == antes {
            self.pintar(w, false);
        } else {
            self.cambiar_tamano(w, nueva, Escritor::new());
        }
    }

    /// La primera ventana que se hizo (cerrarla acaba, como en MUI), sin contar las preguntas.
    fn primera(&self) -> usize {
        0
    }

    /// Espera eventos del compositor hasta que haya uno en la cola que cumpla `vale`; lo saca y lo devuelve. -1 si se
    /// corta la conexión o no queda ninguna ventana abierta.
    fn esperar(&mut self, vale: impl Fn(i32) -> bool) -> i32 {
        self.esperar_hasta(vale, None)
    }

    /// Como `esperar`; con `hasta` (la hora de `dashos::ahora_us`), 0 si llega esa hora sin nada en la cola, o antes si
    /// la espera se corta sin evento (en el escritorio, otro hilo que despierta al programa: `dash_ui_wait_event_until`).
    fn esperar_hasta(&mut self, vale: impl Fn(i32) -> bool, hasta: Option<u64>) -> i32 {
        loop {
            if let Some(k) = cola().iter().position(|&id| vale(id)) {
                return cola().remove(k).unwrap();
            }
            self.repintar();
            // Una zona que se ve con otro tamaño (o por primera vez): que el programa la pinte.
            let mut pintar = false;
            for z in self.zonas.iter_mut() {
                let (Some(id), r) = (z.al_pintar, z.estado.borrow().sitio) else { continue };
                if r.w > 0 && r.h > 0 && (r.w, r.h) != z.avisado {
                    z.avisado = (r.w, r.h);
                    cola().push_back(id);
                    pintar = true;
                }
            }
            if pintar {
                continue;
            }
            if self.abiertas() == 0 {
                return -1;
            }
            // C4: el temporizador (`dash_ui_timer`): su evento al llegar la hora; hasta entonces, se espera con plazo. Y
            // con `hasta`, como mucho hasta entonces.
            let ahora = dashos::ahora_us();
            if let Some((fin, id)) = self.reloj
                && ahora >= fin
            {
                match self.antes_que_el_reloj() {
                    None => return -1,
                    Some(true) => continue,
                    Some(false) => {}
                }
                self.reloj = None;
                cola().push_back(id);
                continue;
            }
            if hasta.is_some_and(|h| ahora >= h) {
                match self.antes_que_el_reloj() {
                    None => return -1,
                    Some(true) => continue,
                    Some(false) => return 0,
                }
            }
            let fin = match (self.reloj.map(|r| r.0), hasta) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            let evento = match fin {
                Some(fin) => match self.cliente.as_mut().map(|c| c.evento_plazo(fin - ahora)) {
                    Some(Ok(Some(ev))) => Some(ev),
                    // (sin evento: la hora, o la espera cortada; con `hasta`, se vuelve)
                    Some(Ok(None)) if hasta.is_some() && self.reloj.is_none_or(|r| dashos::ahora_us() < r.0) => return 0,
                    Some(Ok(None)) => continue,
                    _ => None,
                },
                None => self.cliente.as_mut().and_then(|c| c.evento()),
            };
            let Some((o, orden, cuerpo)) = evento else { return -1 };
            if !self.atender(o, orden, &cuerpo) {
                return -1;
            }
        }
    }

    /// Con el temporizador o el plazo vencidos: antes, lo que ya mandó el compositor (ratón, rueda, teclado), sin
    /// esperar. Sin esto, un programa con un `mui_timer` siempre vencido no recibía nunca nada de su ventana (lo encontró
    /// la sesión de Tachyon). `Some(true)` si hay un evento para el programa: solo el primero (cada uno se lee en el
    /// estado de su zona, y soltar pisaría a pulsar), y a la vez siguiente le toca al reloj, que un ratón que no para no
    /// lo deje sin turno. `None` si se cortó la conexión.
    fn antes_que_el_reloj(&mut self) -> Option<bool> {
        if core::mem::take(&mut self.cedido) {
            return Some(false);
        }
        let habia = cola().len();
        while cola().len() == habia {
            let Some((o, orden, cuerpo)) = self.cliente.as_mut()?.evento_plazo(0).ok()? else { return Some(false) };
            if !self.atender(o, orden, &cuerpo) {
                return None;
            }
        }
        self.cedido = true;
        Some(true)
    }

    /// Como `esperar`, sin esperar: 0 si no hay nada (mui_poll_event de Dash en el escritorio, E12).
    fn sondear(&mut self, vale: impl Fn(i32) -> bool) -> i32 {
        loop {
            if let Some(k) = cola().iter().position(|&id| vale(id)) {
                return cola().remove(k).unwrap();
            }
            self.repintar();
            let mut pintar = false;
            for z in self.zonas.iter_mut() {
                let (Some(id), r) = (z.al_pintar, z.estado.borrow().sitio) else { continue };
                if r.w > 0 && r.h > 0 && (r.w, r.h) != z.avisado {
                    z.avisado = (r.w, r.h);
                    cola().push_back(id);
                    pintar = true;
                }
            }
            if pintar {
                continue;
            }
            if self.abiertas() == 0 {
                return -1;
            }
            if let Some((fin, id)) = self.reloj {
                if dashos::ahora_us() >= fin {
                    match self.antes_que_el_reloj() {
                        None => return -1,
                        Some(true) => continue,
                        Some(false) => {}
                    }
                    self.reloj = None;
                    cola().push_back(id);
                    continue;
                }
            }
            match self.cliente.as_mut().map(|c| c.evento_plazo(1)) {
                Some(Ok(Some((o, orden, cuerpo)))) => {
                    if !self.atender(o, orden, &cuerpo) {
                        return -1;
                    }
                }
                Some(Ok(None)) => return 0,
                _ => return -1,
            }
        }
    }
}

// ---- textos ----

unsafe fn texto(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    String::from_utf8_lossy(unsafe { CStr::from_ptr(p) }.to_bytes()).into_owned()
}

/// Los símbolos de Material que se pueden poner dentro de un texto, con "\33I[s:nombre]" ("\33I[c:nombre]", el de contorno,
/// cuando están los dos).
static SIMBOLOS: &[kit::iconos::Simbolo] = {
    use kit::iconos::simbolo::*;
    &[PLAY_ARROW_LLENO, PAUSE_LLENO, STOP_LLENO, SKIP_PREVIOUS_LLENO, SKIP_NEXT_LLENO, FAVORITE_LLENO, FAVORITE, ADD, MUSIC_NOTE, ALBUM, QUEUE_MUSIC,
      SEARCH, CHECK, CLOSE, DELETE, EDIT, SETTINGS, INFO, HARD_DRIVE, ARROW_BACK, ARROW_FORWARD]
};

/// Sin los códigos de MUI (ESC y una letra: "\33c", "\33b"...; "\33P[...]" e "\33I[...]" con su corchete). "\33I[s:nombre]" deja
/// el símbolo `nombre` de `SIMBOLOS` (nada, si no está).
fn sin_codigos(t: &str) -> String {
    let mut out = String::new();
    let mut cs = t.chars().peekable();
    while let Some(c) = cs.next() {
        if c != '\x1b' {
            out.push(c);
            continue;
        }
        let Some(orden) = cs.next() else { break };
        if cs.peek() == Some(&'[') {
            let dentro: String = cs.by_ref().take_while(|c| *c != ']').skip(1).collect();
            if orden == 'I' {
                let n = match dentro.split_once(':') {
                    Some(("s", n)) => SIMBOLOS.iter().position(|s| s.nombre().0 == n),
                    Some(("c", n)) => SIMBOLOS.iter().position(|s| s.nombre() == (n, false)),
                    _ => None,
                };
                out.extend(n.and_then(|n| char::from_u32(kit::texto::SIMBOLO_0 + n as u32)));
            }
        }
    }
    out
}

/// Sin el subrayado que marca la tecla de MUI ("_Guardar").
fn sin_tecla(t: &str) -> String {
    match t.find('_') {
        Some(i) => {
            let mut s = String::from(&t[..i]);
            s.push_str(&t[i + 1..]);
            s
        }
        None => t.to_string(),
    }
}

/// Una etiqueta de formulario como etiqueta de Material: sin códigos, sin la tecla y sin los dos puntos.
fn etiqueta_material(t: &str) -> String {
    sin_tecla(&sin_codigos(t)).trim().trim_end_matches(':').trim().to_string()
}

// ---- la ABI de C (include/kit_c.h) ----

/// La llave con que nació el programa que se llama `nombre` en su tabla de llaves ("ventanas", "archivos",
/// "sesiones", "selector"...): su número, o 0 si no tiene ninguna con ese nombre (o nació sin tabla).
///
/// # Safety
/// `nombre` es un texto de C acabado en cero, o nulo.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_llave(nombre: *const c_char) -> i32 {
    if nombre.is_null() {
        return 0;
    }
    let n = unsafe { CStr::from_ptr(nombre) };
    n.to_str().ok().and_then(dashos::llaves::buscar).map_or(0, |l| l as i32)
}

/// La llave del canal "ventanas" para un programa sin tabla de llaves. Con tabla, manda la que se llama "ventanas".
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_usar_llave(llave: i32) {
    if llave > 0 {
        est().llave = llave as u32;
    }
}

/// La aplicación: se conecta al compositor. 0 si no hay.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_app_begin(_titulo: *const c_char, _base: *const c_char) -> i32 {
    let e = est();
    if let Some(k) = e.cosas.iter().position(|c| *c == Cosa::App) {
        return k as i32 + 1;
    }
    if !e.conectar() {
        return 0;
    }
    kit::texto::usar_simbolos(&SIMBOLOS);
    e.cosa(Cosa::App)
}

/// Cierra las ventanas y suelta el compositor.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_app_end() {
    let e = est();
    for w in 0..e.ventanas.len() {
        e.cerrar(w);
    }
    e.cliente = None;
    e.cosas.clear();
    e.ventanas.clear();
    e.construyendo = None;
    e.menu = None;
    e.sub = None;
    cola().clear();
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_window_begin(titulo: *const c_char, _id: i32) -> i32 {
    let e = est();
    let titulo = sin_codigos(&unsafe { texto(titulo) });
    e.ventanas.push(Ventana {
        titulo,
        arbol: Some(Arbol::new()),
        pila: vec![Marco { grupo: Grupo::Columna, hijos: Vec::new(), etiqueta: None }],
        menus: Vec::new(),
        interfaz: None,
        sup: None,
        al_cerrar: None,
        listas: BTreeMap::new(),
        etiquetas: BTreeMap::new(),
        paginas: Vec::new(),
        recolocar: false,
        dicha: false,
        siguiente_numero: 1,
        menu_obj: None,
        menu_dicho: Vec::new(),
        menu_visto: String::new(),
        cruda: false,
    });
    let w = e.ventanas.len() - 1;
    e.construyendo = Some(w);
    e.cosa(Cosa::Ventana(w))
}

/// Acaba la ventana: su interfaz, con sus menús (en la fila de arriba o en la barra, según el sitio).
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_window_end() {
    let e = est();
    let Some(w) = e.construyendo.take() else { return };
    let tema = e.tema;
    let v = &mut e.ventanas[w];
    while v.pila.len() > 1 {
        v.cerrar_grupo();
    }
    let hijos = v.pila.pop().map(|m| m.hijos).unwrap_or_default();
    let arbol = v.arbol.take().unwrap_or_default();
    let mut i = Interfaz::new(arbol, Hijo::Columna(hijos), tema);
    // Como un diálogo: su margen (24 con Material 3) y esquinas redondas (el búfer es ARGB).
    i.margen = kit::tema::medidas().margen_dialogo;
    i.esquinas = kit::tema::RADIO_VENTANA;
    v.interfaz = Some(i);
    // (una zona que pasó a crudo antes de acabar la ventana: lo que pide, ahora que hay interfaz)
    let crudas: Vec<i32> = e.zonas.iter().filter(|z| z.w == w && z.estado.borrow().cruda).map(|z| z.h).collect();
    for h in crudas {
        e.en_crudo(h);
    }
    if !e.ventanas[w].menus.is_empty() {
        let datos = e.datos_menus(w);
        let fuera = e.sitio == SITIO_BARRA;
        let i = e.ventanas[w].interfaz.as_mut().unwrap();
        i.poner_menus(datos);
        i.menus_fuera(fuera);
    }
    e.menu = None;
    e.sub = None;
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_window_open(win: i32) -> i32 {
    let e = est();
    match e.de(win) {
        Some(Cosa::Ventana(w)) => e.abrir(w) as i32,
        _ => 0,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_window_close(win: i32) {
    let e = est();
    if let Some(Cosa::Ventana(w)) = e.de(win) {
        e.cerrar(w);
    }
}

impl Ventana {
    /// Cierra el último grupo abierto y lo deja en el de fuera. Su primer hijo es su marca (`abrir_grupo`).
    fn cerrar_grupo(&mut self) {
        let Some(m) = self.pila.pop() else { return };
        let mut hijos = m.hijos;
        let g = match m.grupo {
            Grupo::Fila => Hijo::Fila(hijos),
            Grupo::Columna => Hijo::Columna(hijos),
            Grupo::Recuadro(o) => {
                let dentro = hijos.split_off(1);
                hijos.push(Hijo::Recuadro(o, alloc::boxed::Box::new(Hijo::Columna(dentro))));
                Hijo::Columna(hijos)
            }
            Grupo::Paginas(o) => {
                let dentro = hijos.split_off(1);
                hijos.push(Hijo::Obj(o));
                let mut marcas = Vec::new();
                for (k, h) in dentro.into_iter().enumerate() {
                    let Some(a) = self.arbol.as_mut() else { break };
                    let marca = a.crear(MarcaGrupo, &[(atr::OCULTO, Valor::Bool(k != 0))]);
                    hijos.push(Hijo::Columna(vec![Hijo::Obj(marca), h]));
                    marcas.push(marca);
                }
                self.paginas.push((o, marcas, 0));
                Hijo::Columna(hijos)
            }
            Grupo::Columnas => {
                let mut filas: Vec<Hijo> = Vec::new();
                let mut suelta = false;
                for h in hijos {
                    let etiqueta = matches!(&h, Hijo::Obj(o) if self.etiquetas.contains_key(o));
                    match filas.last_mut() {
                        Some(Hijo::Fila(f)) if suelta => f.push(h),
                        _ if etiqueta => filas.push(Hijo::Fila(vec![h])),
                        _ => filas.push(h),
                    }
                    suelta = etiqueta && !suelta;
                }
                Hijo::Columna(filas)
            }
        };
        if let Some(fuera) = self.pila.last_mut() {
            fuera.hijos.push(g);
        }
    }

    /// Enseña la página elegida de cada grupo de páginas, si cambió (un clic, una tecla o el programa).
    fn mirar_paginas(&mut self) {
        let arbol = match self.interfaz.as_mut() {
            Some(i) => &mut i.arbol,
            None => match self.arbol.as_mut() {
                Some(a) => a,
                None => return,
            },
        };
        for (o, marcas, vista) in &mut self.paginas {
            let quiere = arbol.leer(*o, atr::VALOR).map_or(0, Valor::int).max(0) as usize;
            if quiere == *vista || quiere >= marcas.len() {
                continue;
            }
            arbol.poner(marcas[*vista], atr::OCULTO, Valor::Bool(true));
            arbol.poner(marcas[quiere], atr::OCULTO, Valor::Bool(false));
            *vista = quiere;
            self.recolocar = true;
        }
    }
}

/// Abre un grupo en el que se está construyendo. Da su número: el de su marca, para ocultarlo entero.
fn abrir_grupo(grupo: Grupo) -> i32 {
    let e = est();
    let Some(w) = e.construyendo else { return 0 };
    if let Some(m) = e.ventanas[w].pila.last_mut() {
        m.etiqueta = None;
    }
    // (su primer hijo, una marca sin sitio: el número del grupo, para ocultarlo entero)
    let Some(marca) = e.ventanas[w].arbol.as_mut().map(|a| a.crear(MarcaGrupo, &[])) else { return 0 };
    e.ventanas[w].pila.push(Marco { grupo, hijos: vec![Hijo::Obj(marca)], etiqueta: None });
    e.cosa(Cosa::Obj(w, marca))
}

/// Un objeto de la ventana que se construye, sin ponerlo en ningún grupo.
fn suelto(clase: impl Clase + 'static, attrs: &[(Atr, Valor)]) -> Option<(usize, Obj)> {
    let e = est();
    let w = e.construyendo?;
    let o = e.ventanas[w].arbol.as_mut()?.crear(clase, attrs);
    Some((w, o))
}

/// "Una|_Dos|Tres": las opciones, sin códigos ni teclas.
unsafe fn opciones(t: *const c_char) -> Valor {
    let t = unsafe { texto(t) };
    Valor::Texto(t.split('|').map(|o| sin_tecla(&sin_codigos(o))).collect::<Vec<_>>().join("|"))
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_group_begin(horizontal: i32) -> i32 {
    abrir_grupo(if horizontal != 0 { Grupo::Fila } else { Grupo::Columna })
}

/// Un grupo en columna con un marco alrededor y su título (`""`, sin título). Se cierra con `dash_ui_group_end`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_frame_begin(titulo: *const c_char) -> i32 {
    let t = sin_codigos(&unsafe { texto(titulo) });
    let Some((_, o)) = suelto(Recuadro, &[(atr::TEXTO, Valor::Texto(t))]) else { return 0 };
    abrir_grupo(Grupo::Recuadro(o))
}

/// Un grupo de páginas ("Una|Dos|Tres"), cada hijo una: arriba, los botones segmentados que eligen cuál se ve. Da el
/// número de los botones: su valor es la página, y `dash_ui_on(h, 1, id)` avisa al cambiar. Se cierra con
/// `dash_ui_group_end`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_register_begin(titulos: *const c_char) -> i32 {
    let o = unsafe { opciones(titulos) };
    let Some((w, o)) = suelto(Segmentado, &[(atr::OPCIONES, o), (atr::VALOR, Valor::Int(0))]) else { return 0 };
    abrir_grupo(Grupo::Paginas(o));
    est().cosa(Cosa::Obj(w, o))
}

/// Un grupo de etiquetas y controles en dos columnas: la etiqueta que no pueda ir en su control, delante de él. Se cierra
/// con `dash_ui_group_end`.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_columns_begin(_columnas: i32) -> i32 {
    abrir_grupo(Grupo::Columnas)
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_group_end() {
    let e = est();
    let Some(w) = e.construyendo else { return };
    let v = &mut e.ventanas[w];
    if v.pila.len() >= 2 {
        v.cerrar_grupo();
    }
}

/// Un deslizador de `min` a `max`. Su valor, con `dash_ui_get_value`; `dash_ui_on(h, 1, id)` avisa mientras se mueve.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_slider(min: i32, max: i32, valor: i32) -> i32 {
    let (min, max) = (min as i64, max.max(min) as i64);
    est().control(Deslizador, &[(atr::MINIMO, Valor::Int(min)), (atr::MAXIMO, Valor::Int(max)), (atr::VALOR, Valor::Int((valor as i64).clamp(min, max)))])
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_text(t: *const c_char) -> i32 {
    let t = sin_codigos(&unsafe { texto(t) });
    est().control(Texto, &[(atr::TEXTO, Valor::Texto(t))])
}

/// Una etiqueta: un texto que, si le sigue un campo, un desplegable o una casilla, pasa a ser la etiqueta de ese
/// control. Detrás de una casilla sin etiqueta, pasa a ella.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_label(t: *const c_char) -> i32 {
    let original = unsafe { texto(t) };
    let e = est();
    let Some(w) = e.construyendo else { return 0 };
    let limpia = etiqueta_material(&original);
    // Detrás de una casilla sin etiqueta: la suya.
    {
        let v = &mut e.ventanas[w];
        let arbol = v.arbol.as_mut().unwrap();
        let marco = v.pila.last_mut().unwrap();
        if let Some(Hijo::Obj(o)) = marco.hijos.last() {
            let o = *o;
            let casilla = arbol.objeto(o).is_some_and(|x| x.clase.nombre() == "casilla" && !x.attrs.contains_key(&atr::ETIQUETA));
            if casilla {
                arbol.poner(o, atr::ETIQUETA, Valor::Texto(limpia.clone()));
                let et = arbol.crear(Texto, &[]);
                v.etiquetas.insert(et, (limpia, Some(o)));
                return e.cosa(Cosa::Etiqueta(w, et));
            }
        }
    }
    let h = e.control(Texto, &[(atr::TEXTO, Valor::Texto(sin_tecla(&sin_codigos(&original))))]);
    let Some(Cosa::Obj(_, o)) = e.de(h) else { return h };
    let v = &mut e.ventanas[w];
    v.etiquetas.insert(o, (limpia, None));
    v.pila.last_mut().unwrap().etiqueta = Some((h as u32, o));
    e.cosas[h as usize - 1] = Cosa::Etiqueta(w, o);
    h
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_button(t: *const c_char) -> i32 {
    let t = sin_tecla(&sin_codigos(&unsafe { texto(t) }));
    est().control(Boton, &[(atr::TEXTO, Valor::Texto(t))])
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_string(inicial: *const c_char, _maximo: i32) -> i32 {
    let t = unsafe { texto(inicial) };
    est().control(Campo, &[(atr::TEXTO, Valor::Texto(t))])
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_checkbox(marcada: i32) -> i32 {
    est().control(Casilla, &[(atr::VALOR, Valor::Bool(marcada != 0))])
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_cycle(opciones: *const c_char) -> i32 {
    let o = unsafe { self::opciones(opciones) };
    est().control(Ciclo, &[(atr::OPCIONES, o), (atr::VALOR, Valor::Int(0))])
}

/// Un desplegable cuyas opciones se cambian como las líneas de una lista (`dash_ui_list_*`) y que se lee y se pone por su
/// texto (`dash_ui_get_text`, `dash_ui_set_text`). Elegir una avisa por `dash_ui_on(h, 0, id)` y por `(h, 1, id)`; ponerla
/// desde el programa, no.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_combo(t: *const c_char, opciones: *const c_char) -> i32 {
    let lineas = unsafe { texto(opciones) };
    let lineas: Vec<String> = lineas.split('|').filter(|l| !l.is_empty()).map(|l| l.to_string()).collect();
    let e = est();
    let h = e.control(Ciclo, &[(atr::OPCIONES, Valor::Texto(String::new())), (atr::VALOR, Valor::Int(0))]);
    if let Some(Cosa::Obj(w, o)) = e.de(h) {
        e.ventanas[w].listas.insert(o, lineas);
        e.rehacer_lista(w, o);
        unsafe { dash_ui_set_text(h, t) };
    }
    h
}

/// Una barra que se va llenando, de 0 a `max`: su valor, con `dash_ui_set_value`; su texto, encima.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_gauge(max: i32) -> i32 {
    est().control(Progreso, &[(atr::MAXIMO, Valor::Int(max.max(1) as i64)), (atr::VALOR, Valor::Int(0))])
}

/// Una zona de dibujo de al menos `ancho` × `alto` (crece con la ventana). El programa pinta en sus píxeles
/// (`dash_ui_canvas_pixels`) y los enseña (`dash_ui_canvas_show`); `dash_ui_on` con 4, 5 y 6, sus eventos.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_canvas(ancho: i32, alto: i32) -> i32 {
    let z = kit::zona::Zona::new(ancho, alto);
    let estado = z.estado.clone();
    let e = est();
    let Some(w) = e.construyendo else { return 0 };
    let h = e.control(z, &[]);
    if h != 0 {
        e.zonas.push(ZonaC { h, w, estado, al_pintar: None, avisado: (0, 0) });
    }
    h
}

/// Los píxeles de una zona (ARGB, por filas), a la medida con que se ve ahora: su ancho y su alto en `ancho` y `alto`.
/// Valen hasta la siguiente llamada al kit que espere eventos. NULL si no es una zona.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_canvas_pixels(obj: i32, ancho: *mut i32, alto: *mut i32) -> *mut u32 {
    let Some(z) = est().zonas.iter().find(|z| z.h == obj) else { return core::ptr::null_mut() };
    let mut st = z.estado.borrow_mut();
    let (px, w, h) = st.a_medida();
    let p = px.as_mut_ptr();
    unsafe {
        if !ancho.is_null() {
            *ancho = w;
        }
        if !alto.is_null() {
            *alto = h;
        }
    }
    p
}

/// Enseña lo pintado en una zona.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_canvas_show(obj: i32) {
    let e = est();
    let Some(w) = e.zonas.iter().find(|z| z.h == obj).map(|z| z.w) else { return };
    let Some((_, o)) = e.objeto(obj) else { return };
    let Some(arbol) = e.arbol(w) else { return };
    let v = arbol.leer(o, atr::VERSION).map_or(0, Valor::int).wrapping_add(1);
    arbol.poner(o, atr::VERSION, Valor::Int(v));
}

/// Lo último que pasó en una zona: `que` 0 qué fue (1 pulsar, 2 soltar, 3 arrastrar, 4 rueda, 5 tecla), 1 y 2 la x y
/// la y del clic o de la rueda, 3 y 4 la x y la y del puntero ahora, 5 si está encima, 6 si el botón sigue pulsado, 7
/// la rueda (+1 arriba, -1 abajo), 8 el código de la tecla (Linux), 9 si se pulsó (1) o se soltó (0), 10 la letra
/// (Unicode, o 0), 11 los modificadores (1 Mayúsculas, 2 Alt, 4 AltGr, 8 Ctrl, 16 Bloq Mayús), 12 y 13 el ancho y el
/// alto con que se ve, 14 el botón del último pulsar o soltar y 15 el último arrastre (1 moviéndose, 2 soltado, 0 un clic
/// sin mover).
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_canvas_info(obj: i32, que: i32) -> i32 {
    let Some(z) = est().zonas.iter().find(|z| z.h == obj) else { return 0 };
    let e = z.estado.borrow();
    match que {
        0 => e.que,
        1 => e.x,
        2 => e.y,
        3 => e.puntero_x,
        4 => e.puntero_y,
        5 => e.dentro as i32,
        6 => e.pulsado as i32,
        7 => e.rueda,
        8 => e.tecla as i32,
        9 => e.tecla_pulsada as i32,
        10 => e.letra as i32,
        11 => e.modificadores as i32,
        12 => e.sitio.w,
        13 => e.sitio.h,
        14 => e.boton,
        15 => e.arrastre,
        _ => 0,
    }
}

/// Que Tab y Mayúsculas+Tab sean teclas de la zona (con el foco en ella) y no pasen al control siguiente.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_canvas_take_tab(obj: i32, si: i32) {
    if let Some(z) = est().zonas.iter().find(|z| z.h == obj) {
        z.estado.borrow_mut().toma_tab = si != 0;
    }
}

/// Una zona en crudo (1) o como siempre (0), para SDL sobre kit-c (`sdl_kit.c` de Dash): cada tecla es un evento al
/// pulsarla y al soltarla (modificadores incluidos), Tab es suyo, el botón derecho y el medio también son eventos (info
/// 14 dice cuál: 1 izquierdo, 2 derecho, 3 medio) y la ventana va sin margen ni esquinas redondas, así que la zona es
/// toda la ventana y las coordenadas del ratón son las de la ventana. Tiene el foco del teclado sin hacer clic.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_canvas_raw(obj: i32, si: i32) {
    let e = est();
    let Some(z) = e.zonas.iter().find(|z| z.h == obj) else { return };
    let w = z.w;
    z.estado.borrow_mut().cruda = si != 0;
    if si != 0 { e.en_crudo(obj) } else { e.sin_crudo(w) }
}

/// Una zona de tamaño fijo (1), el que pidió al crearla, o que crece con su grupo (0, lo de siempre): las imágenes de
/// MUI en el escritorio (Dash 3.0, E12).
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_canvas_fixed(obj: i32, si: i32) {
    let e = est();
    let Some(z) = e.zonas.iter().find(|z| z.h == obj) else { return };
    let w = z.w;
    z.estado.borrow_mut().fija = si != 0;
    e.ventanas[w].recolocar = true;
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_list() -> i32 {
    let e = est();
    let h = e.control(Lista, &[(atr::OPCIONES, Valor::Texto(String::new())), (atr::VALOR, Valor::Int(-1))]);
    if let Some(Cosa::Obj(w, o)) = e.de(h) {
        e.ventanas[w].listas.insert(o, Vec::new());
    }
    h
}

/// Una línea en `pos` (0 la primera; negativo o pasado el final, al final).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_list_insert(lista: i32, pos: i32, t: *const c_char) {
    let t = unsafe { texto(t) };
    let e = est();
    let Some((w, o)) = e.objeto(lista) else { return };
    let Some(l) = e.ventanas[w].listas.get_mut(&o) else { return };
    let p = if pos < 0 || pos as usize > l.len() { l.len() } else { pos as usize };
    l.insert(p, t);
    e.rehacer_lista(w, o);
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_list_remove(lista: i32, pos: i32) {
    let e = est();
    let Some((w, o)) = e.objeto(lista) else { return };
    let Some(l) = e.ventanas[w].listas.get_mut(&o) else { return };
    if pos >= 0 && (pos as usize) < l.len() {
        l.remove(pos as usize);
        e.rehacer_lista(w, o);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_list_clear(lista: i32) {
    let e = est();
    let Some((w, o)) = e.objeto(lista) else { return };
    if let Some(l) = e.ventanas[w].listas.get_mut(&o) {
        l.clear();
        if let Some(a) = e.arbol(w) {
            a.poner(o, atr::VALOR, Valor::Int(-1));
            a.poner(o, atr::PRIMERA, Valor::Int(0));
        }
        e.rehacer_lista(w, o);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_list_count(lista: i32) -> i32 {
    let e = est();
    e.objeto(lista).and_then(|(w, o)| e.ventanas[w].listas.get(&o)).map_or(0, |l| l.len() as i32)
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_list_get(lista: i32, pos: i32) -> *const c_char {
    let e = est();
    let t = e
        .objeto(lista)
        .and_then(|(w, o)| e.ventanas[w].listas.get(&o))
        .and_then(|l| if pos >= 0 { l.get(pos as usize).cloned() } else { None })
        .unwrap_or_default();
    e.devolver(&t)
}

/// Un menú de la ventana que se construye (o de la última que se hizo): un título de la fila de menús.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_menu_begin(titulo: *const c_char) -> i32 {
    let t = sin_tecla(&sin_codigos(&unsafe { texto(titulo) }));
    let e = est();
    let Some(w) = e.construyendo.or(e.ventanas.len().checked_sub(1)) else { return 0 };
    let v = &mut e.ventanas[w];
    v.menus.push(MenuVentana { titulo: t, activo: true, opciones: Vec::new() });
    let m = v.menus.len() - 1;
    e.menu = Some((w, m));
    e.sub = None;
    e.sub_malos = 0;
    e.rehacer_menu(w);
    e.cosa(Cosa::Menu(w, m))
}

/// Una cosa más en el menú (o en el submenú) que se llena: su número de cosa, o 0 si no hay menú abierto.
fn nueva_opcion(o: impl FnOnce(u32) -> OpcionMenu) -> i32 {
    let e = est();
    let Some((w, m)) = e.menu else { return 0 };
    // Dentro de un submenú que no vale: ni en él ni en el de fuera.
    if e.sub_malos > 0 {
        return 0;
    }
    let v = &mut e.ventanas[w];
    let numero = v.siguiente_numero;
    v.siguiente_numero = v.siguiente_numero.saturating_add(1).min(wayland::menus::MAX_NUMERO);
    let o = o(numero);
    let ops = &mut v.menus[m].opciones;
    let cosa = match e.sub {
        Some(k) => match ops.get_mut(k) {
            Some(OpcionMenu::Sub { opciones, .. }) => {
                opciones.push(o);
                Cosa::Opcion(w, m, k, Some(opciones.len() - 1))
            }
            _ => return 0,
        },
        None => {
            ops.push(o);
            Cosa::Opcion(w, m, ops.len() - 1, None)
        }
    };
    e.rehacer_menu(w);
    e.cosa(cosa)
}

/// Una entrada; `tecla`, la de MUI ("Q": se enseña y vale como Ctrl+Q).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_menu_item(titulo: *const c_char, tecla: *const c_char, id: i32) -> i32 {
    let (t, tecla) = unsafe { (sin_tecla(&sin_codigos(&texto(titulo))), texto(tecla)) };
    nueva_opcion(|numero| OpcionMenu::Entrada { titulo: t, tecla, id, numero, activa: true, marca: Marca::Ninguna })
}

/// S10: una casilla (`marcada` 0 o 1): elegirla la cambia; `dash_ui_get_value` dice cómo está.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_menu_check(titulo: *const c_char, tecla: *const c_char, id: i32, marcada: i32) -> i32 {
    let (t, tecla) = unsafe { (sin_tecla(&sin_codigos(&texto(titulo))), texto(tecla)) };
    nueva_opcion(|numero| OpcionMenu::Entrada { titulo: t, tecla, id, numero, activa: true, marca: Marca::Casilla(marcada != 0) })
}

/// S10: una opción: las seguidas (sin separador por medio) son un grupo, y elegir una desmarca las otras.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_menu_radio(titulo: *const c_char, tecla: *const c_char, id: i32, marcada: i32) -> i32 {
    let (t, tecla) = unsafe { (sin_tecla(&sin_codigos(&texto(titulo))), texto(tecla)) };
    nueva_opcion(|numero| OpcionMenu::Entrada { titulo: t, tecla, id, numero, activa: true, marca: Marca::Opcion(marcada != 0) })
}

/// Las rayas de MUI entre opciones: un separador.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_menu_separator() {
    nueva_opcion(|_| OpcionMenu::Separador);
}

/// S10: un submenú (un nivel, como en el Amiga): lo que venga hasta `dash_ui_menu_sub_end` va dentro. Dentro de otro
/// es un error, como en el Amiga (no hay segundo nivel): devuelve 0, lo dice, y lo que venga hasta su `_sub_end` no se
/// pone (antes iba al submenú abierto, y su `_sub_end` cerraba el de fuera).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_menu_sub_begin(titulo: *const c_char) -> i32 {
    let t = sin_tecla(&sin_codigos(&unsafe { texto(titulo) }));
    let e = est();
    if e.sub.is_some() || e.sub_malos > 0 {
        e.sub_malos = e.sub_malos.saturating_add(1);
        println!("  [dash-ui] submenú \"{}\" dentro de otro: no hay segundo nivel (como en el Amiga); lo suyo no se pone", t);
        return 0;
    }
    let Some((w, m)) = e.menu else { return 0 };
    let ops = &mut e.ventanas[w].menus[m].opciones;
    ops.push(OpcionMenu::Sub { titulo: t, activo: true, opciones: Vec::new() });
    let k = ops.len() - 1;
    e.sub = Some(k);
    e.rehacer_menu(w);
    e.cosa(Cosa::Opcion(w, m, k, None))
}

/// El fin de un submenú: del que no valía (dentro de otro), si lo hay; si no, del abierto.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_menu_sub_end() {
    let e = est();
    if e.sub_malos > 0 {
        e.sub_malos -= 1;
    } else if e.sub.take().is_none() {
        println!("  [dash-ui] fin de submenú sin submenú abierto: nada");
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_menu_end() {
    let e = est();
    e.menu = None;
    e.sub = None;
    e.sub_malos = 0;
}

/// Que `obj` dé el evento `id`: `clase` 0 al pulsarlo, 1 al cambiar su valor o su texto, 2 al cerrar la ventana, 3 con
/// un doble clic en una lista; en una zona de dibujo, 4 con el ratón (clic, rueda) o el teclado, 5 cuando el puntero
/// se mueve encima o sale, 6 cuando hay que pintarla (al verse y con cada tamaño nuevo) y 7 al arrastrar (se mueve con
/// el botón izquierdo pulsado en ella) y al soltar tras arrastrar: `dash_ui_canvas_info` 15 dice cuál. Los de 5 y 7 que
/// llegan antes de que el programa recoja uno cuentan como uno.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_on(obj: i32, clase: i32, id: i32) {
    let e = est();
    if clase == 6 {
        if let Some(z) = e.zonas.iter_mut().find(|z| z.h == obj) {
            z.al_pintar = Some(id);
            z.avisado = (0, 0);
        }
        return;
    }
    if clase == 2 {
        if let Some(Cosa::Ventana(w)) = e.de(obj) {
            e.ventanas[w].al_cerrar = Some(id);
        }
        return;
    }
    let Some((w, o)) = e.objeto(obj) else { return };
    let nombre = e.clase(w, o);
    let (a, cuando) = match (clase, nombre) {
        (0, "ciclo") => (atr::VALOR, Cuando::Siempre),
        (0, _) => (atr::CLIC, Cuando::Igual(Valor::Bool(true))),
        (1, "campo") => (atr::TEXTO, Cuando::Siempre),
        (1, _) => (atr::VALOR, Cuando::Siempre),
        (3, _) => (atr::DOBLE, Cuando::Igual(Valor::Bool(true))),
        (4, "zona") => (atr::ENTRADA, Cuando::Siempre),
        (5, "zona") => (atr::MOVIMIENTO, Cuando::Siempre),
        (7, "zona") => (atr::ARRASTRE, Cuando::Siempre),
        _ => return,
    };
    let Some(arbol) = e.arbol(w) else { return };
    let buzon = arbol.crear(Buzon { id, juntar: matches!(clase, 5 | 7) }, &[]);
    arbol.notificar(o, a, cuando, buzon, atr::VALOR, Que::Disparo);
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_get_text(obj: i32) -> *const c_char {
    let e = est();
    let t = match e.de(obj) {
        Some(Cosa::Ventana(w)) => e.ventanas[w].titulo.clone(),
        Some(Cosa::Etiqueta(w, o)) => e.ventanas[w].etiquetas.get(&o).map(|x| x.0.clone()).unwrap_or_default(),
        Some(Cosa::Menu(w, m)) => e.ventanas[w].menus[m].titulo.clone(),
        Some(c @ Cosa::Opcion(..)) => match e.opcion(c) {
            Some(OpcionMenu::Entrada { titulo, .. } | OpcionMenu::Sub { titulo, .. }) => titulo.clone(),
            _ => String::new(),
        },
        _ => match e.objeto(obj) {
            Some((w, o)) if e.combo(w, o) => {
                let k = e.arbol(w).and_then(|a| a.leer(o, atr::VALOR)).map_or(-1, Valor::int);
                e.ventanas[w].listas[&o].get(k.max(0) as usize).cloned().unwrap_or_default()
            }
            Some((w, o)) => e.arbol(w).and_then(|a| a.leer(o, atr::TEXTO)).map(Valor::texto).unwrap_or_default(),
            None => String::new(),
        },
    };
    e.devolver(&t)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_set_text(obj: i32, t: *const c_char) {
    let t = unsafe { texto(t) };
    let e = est();
    match e.de(obj) {
        Some(Cosa::Ventana(w)) => {
            let t = sin_codigos(&t);
            if let Some(top) = e.ventanas[w].sup.as_ref().map(|s| s.top) {
                let mut es = Escritor::new();
                es.empezar(top, xdg_toplevel::req::SET_TITLE).texto(Some(&t)).fin();
                e.mandar(&es);
            }
            e.ventanas[w].titulo = t;
        }
        Some(Cosa::Etiqueta(w, o)) => {
            let limpia = etiqueta_material(&t);
            let control = e.ventanas[w].etiquetas.get(&o).and_then(|x| x.1);
            if let Some(x) = e.ventanas[w].etiquetas.get_mut(&o) {
                x.0 = limpia.clone();
            }
            if let Some(a) = e.arbol(w) {
                match control {
                    Some(c) => a.poner(c, atr::ETIQUETA, Valor::Texto(limpia)),
                    None => a.poner(o, atr::TEXTO, Valor::Texto(sin_tecla(&sin_codigos(&t)))),
                }
            }
            e.ventanas[w].recolocar = true;
        }
        Some(Cosa::Menu(w, m)) => {
            e.ventanas[w].menus[m].titulo = sin_tecla(&sin_codigos(&t));
            e.rehacer_menu(w);
        }
        Some(c @ Cosa::Opcion(w, ..)) => {
            if let Some(OpcionMenu::Entrada { titulo, .. } | OpcionMenu::Sub { titulo, .. }) = e.opcion(c) {
                *titulo = sin_tecla(&sin_codigos(&t));
            }
            e.rehacer_menu(w);
        }
        _ => {
            let Some((w, o)) = e.objeto(obj) else { return };
            if e.combo(w, o) {
                if let Some(k) = e.ventanas[w].listas[&o].iter().position(|l| *l == t) {
                    let antes = cola().len();
                    if let Some(a) = e.arbol(w) {
                        a.poner(o, atr::VALOR, Valor::Int(k as i64));
                    }
                    cola().truncate(antes);
                }
                return;
            }
            let t = match e.clase(w, o) {
                "campo" => t,
                "botón" | "menú" => sin_tecla(&sin_codigos(&t)),
                _ => sin_codigos(&t),
            };
            let campo = e.clase(w, o) == "campo";
            if let Some(a) = e.arbol(w) {
                if campo {
                    // (lo seleccionado era del texto de antes)
                    a.poner(o, atr::ANCLA, Valor::Int(-1));
                }
                a.poner(o, atr::TEXTO, Valor::Texto(t));
            }
            e.ventanas[w].recolocar = true;
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_get_value(obj: i32) -> i32 {
    let e = est();
    // S10: una casilla u opción de menú: marcada o no.
    if let Some(c @ Cosa::Opcion(..)) = e.de(obj) {
        return match e.opcion(c) {
            Some(OpcionMenu::Entrada { marca: Marca::Casilla(x) | Marca::Opcion(x), .. }) => *x as i32,
            _ => 0,
        };
    }
    let Some((w, o)) = e.objeto(obj) else { return 0 };
    match e.arbol(w).and_then(|a| a.leer(o, atr::VALOR)) {
        Some(Valor::Bool(b)) => *b as i32,
        Some(v) => v.int() as i32,
        None => 0,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_set_value(obj: i32, valor: i32) {
    let e = est();
    // S10: marcar o desmarcar una casilla u opción de menú (marcar una opción desmarca las de su grupo).
    if let Some(c @ Cosa::Opcion(w, ..)) = e.de(obj) {
        let mut opcion_marcada = None;
        match e.opcion(c) {
            Some(OpcionMenu::Entrada { marca: Marca::Casilla(x), .. }) => *x = valor != 0,
            Some(OpcionMenu::Entrada { marca: Marca::Opcion(x), numero, .. }) => {
                *x = valor != 0;
                if valor != 0 {
                    opcion_marcada = Some(*numero);
                }
            }
            _ => return,
        }
        if let Some(n) = opcion_marcada {
            // Las de su grupo, desmarcadas (lo hace el modelo del kit).
            let mut datos = e.datos_menus(w);
            datos.marcar(n, true);
            desmarcar_grupo(e, w, &datos);
        }
        e.rehacer_menu(w);
        return;
    }
    let Some((w, o)) = e.objeto(obj) else { return };
    let v = match e.clase(w, o) {
        "casilla" => Valor::Bool(valor != 0),
        "lista" => {
            let n = e.ventanas[w].listas.get(&o).map_or(0, |l| l.len() as i32);
            Valor::Int(if (0..n).contains(&valor) { valor as i64 } else { -1 })
        }
        _ => Valor::Int(valor as i64),
    };
    if let Some(a) = e.arbol(w) {
        a.poner(o, atr::VALOR, v);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_set_enabled(obj: i32, activo: i32) {
    let e = est();
    match e.de(obj) {
        Some(c @ Cosa::Opcion(w, ..)) => {
            if let Some(OpcionMenu::Entrada { activa: a, .. } | OpcionMenu::Sub { activo: a, .. }) = e.opcion(c) {
                *a = activo != 0;
            }
            e.rehacer_menu(w);
            return;
        }
        Some(Cosa::Menu(w, m)) => {
            e.ventanas[w].menus[m].activo = activo != 0;
            e.rehacer_menu(w);
            return;
        }
        _ => {}
    }
    let Some((w, o)) = e.objeto(obj) else { return };
    let o = match e.de(obj) {
        Some(Cosa::Etiqueta(w2, et)) => e.ventanas[w2].etiquetas.get(&et).and_then(|x| x.1).unwrap_or(o),
        _ => o,
    };
    if let Some(a) = e.arbol(w) {
        a.poner(o, atr::DESACTIVADO, Valor::Bool(activo == 0));
    }
}

/// El peso de un control al repartir lo que sobra en su grupo (100 por defecto, como `MUIA_Weight`; 0: no crece).
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_set_weight(obj: i32, peso: i32) {
    let e = est();
    let Some((w, o)) = e.objeto(obj) else { return };
    if let Some(a) = e.arbol(w) {
        a.poner(o, atr::PESO, Valor::Int(peso.max(0) as i64));
    }
    e.ventanas[w].recolocar = true;
}

/// C4: enseña (1) u oculta (0) un control o un grupo entero; lo oculto no ocupa sitio.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_set_visible(obj: i32, ver: i32) {
    let e = est();
    let Some((w, o)) = e.objeto(obj) else { return };
    if let Some(a) = e.arbol(w) {
        a.poner(o, atr::OCULTO, Valor::Bool(ver == 0));
    }
    e.ventanas[w].recolocar = true;
}

/// C4: dónde está un control en su ventana, en píxeles: `que` 0 el ancho, 1 el alto, 2 la x, 3 la y (0 si no se ve).
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_get_size(obj: i32, que: i32) -> i32 {
    let e = est();
    let Some((w, o)) = e.objeto(obj) else { return 0 };
    let Some(i) = e.ventanas[w].interfaz.as_ref() else { return 0 };
    let Some(r) = i.sitios.get(&o).copied().or_else(|| caja_grupo(i, &i.raiz, o)) else { return 0 };
    match que {
        0 => r.w,
        1 => r.h,
        2 => r.x,
        _ => r.y,
    }
}

/// La caja que junta los controles colocados del grupo cuya marca es `marca` (None: no está, o no se ve nada de él).
fn caja_grupo(i: &Interfaz, h: &Hijo, marca: Obj) -> Option<Rect> {
    fn juntar(i: &Interfaz, h: &Hijo, caja: &mut Option<Rect>) {
        match h {
            Hijo::Obj(o) => {
                if let Some(r) = i.sitios.get(o) {
                    *caja = Some(match *caja {
                        None => *r,
                        Some(c) => {
                            let (x, y) = (c.x.min(r.x), c.y.min(r.y));
                            Rect::new(x, y, (c.x + c.w).max(r.x + r.w) - x, (c.y + c.h).max(r.y + r.h) - y)
                        }
                    });
                }
            }
            Hijo::Fila(hs) | Hijo::Columna(hs) | Hijo::Flujo { hijos: hs, .. } => hs.iter().for_each(|x| juntar(i, x, caja)),
            // (S55: un grupo que se desplaza o con marco junta lo suyo y lo de dentro)
            Hijo::Desplazar(o, h) | Hijo::Recuadro(o, h) => {
                juntar(i, &Hijo::Obj(*o), caja);
                juntar(i, h, caja);
            }
            // (el objeto de un mínimo no es parte del grupo: solo da el ancho)
            Hijo::Minimo(_, h) => juntar(i, h, caja),
            Hijo::Espacio(_) => {}
        }
    }
    let (Hijo::Fila(hs) | Hijo::Columna(hs)) = h else { return None };
    if matches!(hs.first(), Some(Hijo::Obj(x)) if *x == marca) {
        let mut caja = None;
        juntar(i, h, &mut caja);
        return caja;
    }
    hs.iter().find_map(|x| caja_grupo(i, x, marca))
}

/// C4: lleva el foco del teclado a un control.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_set_active(obj: i32) {
    let e = est();
    let Some((w, o)) = e.objeto(obj) else { return };
    let v = &mut e.ventanas[w];
    if let Some(i) = v.interfaz.as_mut() {
        i.foco = Some(o);
        i.foco_teclado = true;
        v.recolocar = true;
    }
}

/// C4: el control con el foco de una ventana (0: ninguno).
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_active(win: i32) -> i32 {
    let e = est();
    let Some(Cosa::Ventana(w)) = e.de(win) else { return 0 };
    let Some(o) = e.ventanas[w].interfaz.as_ref().and_then(|i| i.foco) else { return 0 };
    e.cosas.iter().position(|c| *c == Cosa::Obj(w, o)).map_or(0, |k| k as i32 + 1)
}

/// C4: dónde está el cursor de un campo (en letras desde el principio).
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_get_cursor(obj: i32) -> i32 {
    let e = est();
    let Some((w, o)) = e.objeto(obj) else { return 0 };
    let Some(a) = e.arbol(w) else { return 0 };
    let n = a.leer(o, atr::TEXTO).map_or(0, |t| t.texto().chars().count()) as i64;
    a.leer(o, atr::CURSOR).map_or(n, Valor::int).clamp(0, n) as i32
}

/// C4: pone el cursor de un campo.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_set_cursor(obj: i32, pos: i32) {
    let e = est();
    let Some((w, o)) = e.objeto(obj) else { return };
    if let Some(a) = e.arbol(w) {
        a.poner(o, atr::ANCLA, Valor::Int(-1));
        a.poner(o, atr::CURSOR, Valor::Int(pos.max(0) as i64));
    }
}

/// El portapapeles del sistema para los campos de texto, si quien enlaza kit-c lo tiene (el escritorio): `leer` copia
/// su texto UTF-8 en el búfer (como mucho los bytes que se le dicen) y devuelve cuántos; `poner` lo cambia. Sin ellos
/// (NULL), lo copiado solo se pega dentro del programa.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_portapapeles(leer: Option<Leer>, poner: Option<Poner>) {
    LEER_PORTAPAPELES.store(leer.map_or(0, |f| f as usize), Relaxed);
    PONER_PORTAPAPELES.store(poner.map_or(0, |f| f as usize), Relaxed);
}

/// C4: el temporizador, uno solo: dentro de `ms` milisegundos, `dash_ui_wait_event` da `id`, una vez. Otro lo
/// cambia; `ms` o `id` 0 lo quita.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_timer(ms: i32, id: i32) {
    est().reloj = (ms > 0 && id != 0).then(|| (dashos::ahora_us() + ms as u64 * 1000, id));
}

/// C4: un botón pulsado por el programa: su evento de pulsar, como si se hubiera pulsado.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_press(obj: i32) {
    let e = est();
    let Some((w, o)) = e.objeto(obj) else { return };
    if let Some(a) = e.arbol(w) {
        a.poner(o, atr::CLIC, Valor::Bool(true));
        a.poner(o, atr::CLIC, Valor::Bool(false));
    }
}

/// C4: 1 si la ventana tiene el teclado (es la activa).
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_window_active(win: i32) -> i32 {
    let e = est();
    matches!(e.de(win), Some(Cosa::Ventana(w)) if e.teclado == Some(w)) as i32
}

/// C4: la barra entre dos partes de un grupo, que el usuario arrastra para repartir el sitio. Aún sin arrastre: no
/// ocupa sitio.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_balance() -> i32 {
    est().control(MarcaGrupo, &[])
}

/// S10: las marcas de las opciones, como dice `datos` (con una ya marcada y las de su grupo no): a kit-c.
fn desmarcar_grupo(e: &mut Estado, w: usize, datos: &Datos) {
    let marcas: Vec<(u32, Marca)> = datos.entradas().map(|(x, _)| (x.numero, x.marca)).collect();
    for m in e.ventanas[w].menus.iter_mut() {
        for o in m.opciones.iter_mut() {
            let os: &mut [OpcionMenu] = match o {
                OpcionMenu::Sub { opciones, .. } => opciones,
                _ => core::slice::from_mut(o),
            };
            for x in os {
                if let OpcionMenu::Entrada { numero, marca: marca @ Marca::Opcion(_), .. } = x
                    && let Some((_, nueva)) = marcas.iter().find(|p| p.0 == *numero)
                {
                    *marca = *nueva;
                }
            }
        }
    }
}

/// Pregunta con un diálogo de Material 3 sobre la ventana `win` (0: sobre la aplicación): un título, un texto y los
/// botones de `botones` separados por "|". Las demás ventanas esperan. Devuelve el botón: 1, 2... desde la izquierda,
/// 0 el último (también al cerrar el diálogo).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_ui_request(win: i32, titulo: *const c_char, t: *const c_char, botones: *const c_char) -> i32 {
    let (titulo, t, botones) = unsafe { (texto(titulo), texto(t), texto(botones)) };
    let e = est();
    if !e.conectar() {
        return 0;
    }
    let botones: Vec<String> = if botones.is_empty() { vec!["Ok".into()] } else { botones.split('|').map(|b| sin_tecla(&sin_codigos(b))).collect() };
    let n = botones.len();
    let mut a = Arbol::new();
    let mut hijos = Vec::new();
    let titulo = sin_codigos(&titulo);
    if !titulo.is_empty() {
        hijos.push(Hijo::Obj(a.crear(Texto, &[(atr::TEXTO, Valor::Texto(titulo.clone())), (atr::ESTILO, Valor::Int(1))])));
        hijos.push(Hijo::Espacio(0));
    }
    for linea in sin_codigos(&t).split('\n') {
        hijos.push(Hijo::Obj(a.crear(Texto, &[(atr::TEXTO, Valor::Texto(linea.to_string())), (atr::ESTILO, Valor::Int(2))])));
    }
    hijos.push(Hijo::Espacio(8));
    // Material 3: los botones al final de la fila; el primero, relleno (la acción principal), los demás de texto.
    let mut fila = vec![Hijo::Obj(a.crear(Texto, &[(atr::TEXTO, Valor::Texto(String::new()))]))];
    for (k, b) in botones.iter().enumerate() {
        let o = a.crear(Boton, &[(atr::TEXTO, Valor::Texto(b.clone())), (atr::ESTILO, Valor::Int(if k == 0 { 0 } else { 2 }))]);
        let numero = if k + 1 == n { 0 } else { k as i32 + 1 };
        let buzon = a.crear(Buzon { id: PREGUNTA + 1 + numero, juntar: false }, &[]);
        a.notificar(o, atr::CLIC, Cuando::Igual(Valor::Bool(true)), buzon, atr::VALOR, Que::Disparo);
        fila.push(Hijo::Obj(o));
    }
    hijos.push(Hijo::Fila(fila));
    let mut i = Interfaz::new(a, Hijo::Columna(hijos), e.tema);
    i.margen = kit::tema::medidas().margen_dialogo;
    i.esquinas = kit::tema::RADIO_DIALOGO;
    e.ventanas.push(Ventana {
        titulo: if titulo.is_empty() { "?".into() } else { titulo },
        arbol: None,
        pila: Vec::new(),
        menus: Vec::new(),
        interfaz: Some(i),
        sup: None,
        al_cerrar: None,
        listas: BTreeMap::new(),
        etiquetas: BTreeMap::new(),
        paginas: Vec::new(),
        recolocar: false,
        dicha: false,
        siguiente_numero: 1,
        menu_obj: None,
        menu_dicho: Vec::new(),
        menu_visto: String::new(),
        cruda: false,
    });
    let w = e.ventanas.len() - 1;
    if !e.abrir(w) {
        e.ventanas.pop();
        return 0;
    }
    // Sobre su ventana (el compositor la pone delante de ella).
    let padre = match e.de(win) {
        Some(Cosa::Ventana(p)) => e.ventanas[p].sup.as_ref().map(|s| s.top),
        _ => e.ventanas.iter().find_map(|v| v.sup.as_ref().map(|s| s.top)),
    };
    if let (Some(p), Some(top)) = (padre, e.ventanas[w].sup.as_ref().map(|s| s.top)) {
        if p != top {
            let mut es = Escritor::new();
            es.empezar(top, xdg_toplevel::req::SET_PARENT).uint(p).fin();
            e.mandar(&es);
        }
    }
    let antes = e.pregunta.replace(w);
    let r = e.esperar(|id| id >= PREGUNTA && id <= PREGUNTA + n as i32);
    e.pregunta = antes;
    e.cerrar(w);
    // La ventana se queda en la lista (sin superficie): los números de las demás no cambian.
    if r <= PREGUNTA { 0 } else { r - PREGUNTA - 1 }
}

/// x86-64: la frecuencia del TSC, que el kernel da en rdi al programa y guarda el `_start` del programa de Dash
/// (no el de la biblioteca dashos): sin ella, los temporizadores del kit no miden bien (Dash 3.0, E12b). En DashOS
/// solo (el escritorio de Dash no la usa).
#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_tsc(frecuencia: u64) {
    dashos::FRECUENCIA.store(frecuencia, core::sync::atomic::Ordering::Relaxed);
}


/// El siguiente evento sin esperar: 0 si no hay ninguno, -1 si no queda ventana (mui_poll_event de Dash).
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_poll_event() -> i32 {
    let e = est();
    e.sondear(|id| !(PREGUNTA..=PREGUNTA + 64).contains(&id))
}

/// El siguiente evento; -1 para acabar (la primera ventana cerrada sin `dash_ui_on`, sin compositor o sin ventanas
/// abiertas).
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_wait_event() -> i32 {
    let e = est();
    e.esperar(|id| !(PREGUNTA..=PREGUNTA + 64).contains(&id))
}

/// Como `dash_ui_wait_event`, esperando como mucho `ms` milisegundos: 0 si no llegó nada. En el escritorio vuelve
/// antes (con 0) si otro hilo despierta al programa: así `mui_wait_event_signals` de Dash atiende a sus tareas al
/// momento, sin esperar a un temporizador.
#[unsafe(no_mangle)]
pub extern "C" fn dash_ui_wait_event_until(ms: i32) -> i32 {
    let e = est();
    let hasta = dashos::ahora_us().saturating_add(ms.max(0) as u64 * 1000);
    e.esperar_hasta(|id| !(PREGUNTA..=PREGUNTA + 64).contains(&id), Some(hasta))
}

// ---- el sonido (sonido.rs) ----

/// Abre la corriente de sonido: `canales` 1 o 2, `hz` de 8.000 a 192.000, muestras de 16 bits con signo intercaladas.
/// Con `rellenar`, un hilo de kit-c le pide las muestras cuando cabe más en el anillo (`rellenar(dato, bytes)`, cuadros
/// enteros), y ella las da con `dash_sonido_escribir` desde ese hilo. Distinto de 0 si se abrió.
#[unsafe(no_mangle)]
pub extern "C" fn dash_sonido_abrir(canales: i32, hz: i32, rellenar: Option<unsafe extern "C" fn(*mut core::ffi::c_void, i32)>, dato: *mut core::ffi::c_void) -> i32 {
    sonido::abrir(canales, hz, rellenar, dato)
}

/// Escribe `bytes` bytes de muestras. Devuelve los escritos: todos sin `rellenar` (espera a que quepan); con él, lo que
/// quepa (desde `rellenar`, todo lo que pidió).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dash_sonido_escribir(datos: *const core::ffi::c_void, bytes: i32) -> i32 {
    if datos.is_null() || bytes <= 0 {
        return 0;
    }
    // SAFETY: quien llama da `bytes` bytes que se pueden leer en `datos`.
    let d = unsafe { core::slice::from_raw_parts(datos as *const u8, bytes as usize) };
    sonido::escribir(d) as i32
}

/// Cierra la corriente: el hilo acaba (se espera a su `rellenar`) y el servicio suena lo que quedaba.
#[unsafe(no_mangle)]
pub extern "C" fn dash_sonido_cerrar() {
    sonido::cerrar();
}
