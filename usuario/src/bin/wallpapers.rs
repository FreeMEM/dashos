//! S57: `wallpapers`, el selector de fondos (lo pidió el usuario, 2026-12-09; `docs/diseño/S57-selector-de-fondos.md`).
//!
//! Un programa aparte del fondo de escritorio: `fondo` sigue pintando, y el selector le pide lo que quiere por `ENV:`.
//! Vive toda la sesión, sin verse, hasta que se le llama:
//!
//! - Con Amiga+W (Super+W): el compositor le da el evento `fondos` de `dashos_tema_v1` (versión 10) con la pantalla
//!   que tiene el ratón, y se abre en esa. Otra vez Amiga+W, o Esc, lo cierra sin cambiar nada.
//! - Desde Ajustes > Apariencia (o la orden `Wallpaper SELECTOR`): `request = selector` en
//!   `ENV:Desktop/wallpaper-request`, que vigila (avisos de cambio de `ENV:Desktop`).
//!
//! Es una capa de layer-shell encima de todo, pegada abajo y a lo ancho, con algo más de la mitad del alto: arriba se
//! ve el escritorio, donde sale la vista previa. Tres vistas (Tab o sus botones): franjas (paralelogramos inclinados en
//! carrusel, la elegida ancha), cuadrícula y panal (hexágonos). La disposición, el filtro y el índice son de
//! `kit::fondos::selector`, con sus pruebas en el PC.
//!
//! - Vista previa: al quedarse el ratón quieto en una miniatura, o al moverse con las flechas, el fondo de detrás
//!   cambia con su transición, que sale de la miniatura. Va por `ENV:Desktop/wallpaper-preview` (`image`, `output` y
//!   `point`), que `fondo` vigila: no toca los ajustes. Esc vuelve a lo de antes; Intro o un clic se lo queda: lo
//!   escribe en `ENV:Desktop/wallpaper` y lo guarda en `ENVARC:`, para la pantalla del selector o, con Mayúsculas,
//!   para todas.
//! - Ordenar y filtrar: el color de cada fondo (13 grupos, de su color semilla), con una fila de puntos de color que
//!   filtra; favoritos (la estrella de cada miniatura, o F); la carpeta, el tipo, si llena la pantalla sin estirar, la
//!   fecha y el orden. Al teclar se busca por el nombre (F y R son atajos; para buscar algo que empiece por ellas,
//!   "/" primero o un clic en la caja de buscar).
//! - R: uno al azar (de los que pasan el filtro), en vista previa. Y el pase: cada cuánto, en orden o al azar, de la
//!   carpeta, de los favoritos o del filtro de ahora, y uno distinto en cada pantalla si hay varias (lo hace `fondo`).
//!
//! Las miniaturas se hacen en otro hilo, primero las que se ven, y se guardan en `Home:Apps/wallpapers/thumbnails`
//! (el nombre sale del camino, el tamaño y la fecha: si el fichero cambia, se hace otra). El índice, en
//! `Home:Apps/wallpapers/index` (texto, una línea por fondo: color, medida y favorito). Van en el `Home:` de la persona
//! y no en `State:`, que es del sistema y sin cifrar: los fondos de una persona son suyos.
//!
//! Animaciones de entrada y salida cortas, y el carrusel; ninguna con `selector-animation = off` en los ajustes del
//! fondo (menos movimiento).
//!
//! Llaves: 1 "ventanas" (con el poder de las capas: `CON_CAPAS` del compositor), 2 "archivos", 3 "sesiones" (la tabla
//! de nombres y `ENV:`).

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../ventana_cliente.rs"]
#[allow(dead_code)]
mod ventana_cliente;
#[path = "../fondo_lector.rs"]
#[allow(dead_code)]
mod fondo_lector;
#[path = "../idiomas.rs"]
#[allow(dead_code)]
mod idiomas;

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use dashos::println;
use fondo_lector as lector;
use kit::fondos::ajustes::{self, Config};
use kit::fondos::selector::{self as sel, Ficha, Filtro, Forma, Hacia, Silueta, Vista};
use kit::fondos::{animado, Azar, Marco};
use kit::imagen::Imagen;
use kit::lienzo::{Color, Lienzo, Rect};
use kit::tema::{con_opacidad, Tema};
use kit::texto::Fuente;
use ventana_cliente::*;
use wayland::tablas::{
    dashos_tema_v1, wl_buffer, wl_callback, wl_compositor, wl_display, wl_keyboard, wl_output, wl_pointer, wl_registry,
    wl_seat, wl_shm_pool, wl_surface, zwlr_layer_shell_v1, zwlr_layer_surface_v1,
};
use wayland::Escritor;

dashos::programa!(principal);
dashos::monton!();

const CATALOGO: (&str, u32) = ("wallpapers", 1);
static TEXTOS: idiomas::Puesto = idiomas::Puesto::nuevo();

/// Un texto, en el idioma del usuario (el inglés si no hay catálogo).
fn tr(numero: u32, de_siempre: &'static str) -> &'static str {
    TEXTOS.texto(numero, de_siempre)
}

/// Un texto con huecos y sus valores.
fn trf(numero: u32, de_siempre: &'static str, valores: &[&dyn core::fmt::Display]) -> String {
    TEXTOS.con(numero, de_siempre, valores)
}

/// La marca de la puerta de la conexión: por ella tocan el timbre el hilo de las miniaturas y la vigilancia de `ENV:`.
const MARCA_PUERTA: u64 = 0x5741_4c4c_0000_0001;
// Los objetos propios (los de `ventana_cliente` van del 2 al 14).
const CAPAS: u32 = 20;
const TEMA: u32 = 21;
const SALIDAS: u32 = 24;
const MAX_SALIDAS: usize = 8;
const SUP: u32 = 40;
const CAPA: u32 = 41;
const POOL: u32 = 42;
const BUFER: u32 = 43;
const PRIMER_AVISO: u32 = 0x1000;
const VA_CAPA: usize = 0x5c_0000_0000;

const FICHERO_PIDE: &str = "Desktop/wallpaper-request";
const FICHERO_VISTA: &str = "Desktop/wallpaper-preview";
const CAJON: &str = "Home:Apps/wallpapers";
const CAJON_MINIS: &str = "Home:Apps/wallpapers/thumbnails";
const INDICE: &str = "Home:Apps/wallpapers/index";

/// Lo que hay que estar quieto encima de una miniatura para verla detrás; tras una flecha, algo menos.
const QUIETO_US: u64 = 350_000;
const TECLA_US: u64 = 220_000;
/// Lo que duran la entrada (y la salida) y el carrusel.
const ENTRA_US: u64 = 220_000;
const CARRUSEL_US: u64 = 280_000;
/// Cuánto se espera para escribir el índice tras un cambio (un favorito, un color nuevo).
const INDICE_US: u64 = 3_000_000;
/// Lo más que se guarda de miniaturas en memoria (330 KB cada una): las demás se vuelven a leer de su fichero.
const MAX_MINIS: usize = 72;
/// Las que se piden a la vez al hilo (para que lo que se ve vaya antes).
const MAX_PEDIDAS: usize = 4;
const MAX_FICHERO: u64 = 32 << 20;
const MAX_PX: u64 = 9 << 20;
const FONDO_MINI: u32 = 0xff20_4060;
const PASES: [u32; 6] = [0, 5, 15, 30, 60, 240];
const ESTRELLA: Color = 0xffff_c107;

// --- El hilo de las miniaturas ------------------------------------------------------------------------------------------

struct Trabajo {
    id: u32,
    tanda: u32,
    camino: String,
    tam: u64,
    fecha: u64,
}

struct Hecho {
    id: u32,
    tanda: u32,
    img: Option<Imagen>,
    semilla: u32,
    medida: (u32, u32),
    de_cache: bool,
    porque: String,
}

static TRABAJOS: dashos::hilos::Cola<Trabajo, 64> = dashos::hilos::Cola::nueva();
static HECHOS: dashos::hilos::Cola<Hecho, 64> = dashos::hilos::Cola::nueva();
static TIMBRE: AtomicU32 = AtomicU32::new(0);
static PUERTA: AtomicU32 = AtomicU32::new(0);
/// Si ya está el cajón de las miniaturas (se crea la primera vez que se guarda una).
static CAJON_HECHO: AtomicBool = AtomicBool::new(false);

fn pedir_trabajo(t: Trabajo) -> bool {
    let ok = TRABAJOS.con(|c| c.meter(t).is_ok());
    TIMBRE.fetch_add(1, Ordering::Release);
    dashos::hilos::despertar(&TIMBRE, 1);
    ok
}

fn hilo_miniaturas(_: u64) -> u64 {
    loop {
        let visto = TIMBRE.load(Ordering::Acquire);
        let Some(t) = TRABAJOS.con(|c| c.sacar()) else {
            dashos::hilos::esperar(&TIMBRE, visto, 5_000_000);
            continue;
        };
        let mut h = Some(miniatura(t));
        for _ in 0..200 {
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
            dashos::canal_escribir(p, &[2], &[]);
        }
    }
}

/// La miniatura de un fondo: de su fichero en `CAJON_MINIS` si está y vale; si no, del PNG (y se guarda).
fn miniatura(t: Trabajo) -> Hecho {
    let Trabajo { id, tanda, camino, tam, fecha } = t;
    let mal = |porque: String| Hecho { id, tanda, img: None, semilla: 0, medida: (0, 0), de_cache: false, porque };
    let (w, h) = (sel::MINI_ANCHO, sel::MINI_ALTO);
    if let Some(nombre) = camino.strip_prefix("animated:") {
        let Some(mut a) = animado::crear(nombre, w, h) else { return mal(String::from("no such animated wallpaper")) };
        let mut base = alloc::vec![0u32; w * h];
        a.pintar_base(&mut Marco::entero(w, h, &mut base).unwrap());
        let mut px = base.clone();
        // Un cuadro a los 3 s, para que se vea lo que se mueve.
        a.paso(3000, &Marco::entero(w, h, &mut base.clone()).unwrap(), &mut Marco::entero(w, h, &mut px).unwrap());
        let semilla = kit::semilla::semilla(&px, w, h).unwrap_or(0);
        return Hecho { id, tanda, img: Some(Imagen { ancho: w, alto: h, px }), semilla, medida: (0, 0), de_cache: false, porque: String::new() };
    }
    let fichero = alloc::format!("{}/{}", CAJON_MINIS, sel::nombre_miniatura(&camino, tam, fecha));
    if let Ok(b) = lector::leer(lector::VA_MINIATURAS, &fichero, 1 << 20)
        && let Some((img, semilla, medida)) = sel::miniatura_de_bytes(&b)
    {
        return Hecho { id, tanda, img: Some(img), semilla, medida, de_cache: true, porque: String::new() };
    }
    let bytes = match lector::leer(lector::VA_MINIATURAS, &camino, MAX_FICHERO) {
        Ok(b) => b,
        Err(e) => return mal(e),
    };
    let img = match kit::png::leer(&bytes, MAX_PX) {
        Ok(i) => i,
        Err(e) => return mal(String::from(e.texto())),
    };
    drop(bytes);
    let mini = sel::hacer_miniatura(&img, FONDO_MINI);
    let semilla = kit::semilla::semilla(&img.px, img.ancho, img.alto).unwrap_or(0);
    let medida = (img.ancho as u32, img.alto as u32);
    drop(img);
    if !CAJON_HECHO.load(Ordering::Relaxed) {
        CAJON_HECHO.store(lector::crear_cajon(lector::VA_MINIATURAS, CAJON_MINIS) == 0, Ordering::Relaxed);
    }
    let e = lector::escribir_fichero(lector::VA_MINIATURAS, &fichero, &sel::miniatura_a_bytes(&mini, semilla, medida));
    if e != 0 {
        println!("  [wallpapers] the thumbnail of {} was not saved: {}", camino, e);
    }
    Hecho { id, tanda, img: Some(mini), semilla, medida, de_cache: false, porque: String::new() }
}

// --- El selector ------------------------------------------------------------------------------------------------------

struct Salida {
    objeto: u32,
    nombre: String,
    ancho: i32,
    alto: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Accion {
    Vista(Vista),
    Buscar,
    Azar,
    Cerrar,
    Grupo(Option<u8>),
    Favoritos,
    Carpeta,
    Tipo,
    Llenan,
    Fecha,
    Orden,
    Pase,
    PaseOrden,
    PaseFuente,
    PaseCada,
    /// La estrella de la miniatura (de la lista filtrada).
    Estrella(usize),
    Mini(usize),
}

enum Mini {
    Falta,
    Pedida,
    Hecha(Imagen),
    Mala,
}

const CARPETAS: [Option<&str>; 4] = [None, Some(ajustes::CAJON_HOME), Some(ajustes::CAJON_SYS), Some("animated")];

struct Selector {
    c: Cliente,
    puerta: u32,
    salidas: Vec<Salida>,
    tema: Tema,
    regular: Fuente,
    medium: Fuente,
    teclado: kit::teclado::Teclado,
    // La capa.
    abierto: bool,
    configurada: bool,
    salida: usize,
    ancho: i32,
    alto: i32,
    lamina: Option<Lamina>,
    medida_bufer: (i32, i32),
    aviso: u32,
    siguiente_aviso: u32,
    sucia: bool,
    /// Lo que ha entrado (0 fuera, 1024 dentro), si está saliendo, y la hora del último paso de las animaciones.
    entra: i32,
    saliendo: bool,
    t_anim: u64,
    // Lo que se ve.
    config: Config,
    texto_config: Option<Vec<u8>>,
    fichas: Vec<Ficha>,
    minis: Vec<Mini>,
    tanda: u32,
    pedidas: usize,
    hechas: (u32, u32),
    filtro: Filtro,
    lista: Vec<usize>,
    buscando: bool,
    vista: Vista,
    elegida: usize,
    /// En las franjas, la del centro del carrusel (la ancha): la elegida con el teclado. El ratón cambia la elegida
    /// sin mover el carrusel (si no, la franja de debajo cambiaría sola).
    centro: usize,
    /// Las veces que se ha abierto en la sesión (lo dice al cerrarse: la prueba de arranque sabe cuál es la última).
    veces: u32,
    pos: i32,
    desplaza: i32,
    disp: sel::Disposicion,
    area: Rect,
    botones: Vec<(Rect, Accion)>,
    raton: (i32, i32),
    dentro: bool,
    encima: Option<usize>,
    pulsado: Option<Accion>,
    /// La vista previa que toca (de la lista) y cuándo; y la que se ve (su camino).
    vista_pendiente: Option<(usize, u64)>,
    en_vista: Option<String>,
    indice_sucio: Option<u64>,
    limpiado: bool,
    azar: Azar,
    vigila: lector::Vigila,
    pide_visto: Option<Vec<u8>>,
    idiomas: Option<idiomas::Idiomas>,
    /// Si ya dijo dónde está cada cosa (para las pruebas), desde el último cambio de vista o de filtro.
    dicho: bool,
}

fn ahora_s() -> u64 {
    dashos::hora_ns() / 1_000_000_000
}

/// Un texto de Wayland (largo con el cero, y los bytes) de un cuerpo.
fn texto_de(cuerpo: &[u8]) -> String {
    let n = cuerpo.get(0..4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let b = cuerpo.get(4..4 + n.saturating_sub(1).min(64)).unwrap_or(&[]);
    String::from(core::str::from_utf8(b).unwrap_or(""))
}

/// Mezcla `b` sobre `a` con peso `t` (0 a 255), canal a canal (el alfa también).
fn mezcla(a: u32, b: u32, t: u32) -> u32 {
    let t = t.min(255);
    let mut r = 0u32;
    for s in [0, 8, 16, 24] {
        let x = (a >> s) & 0xff;
        let y = (b >> s) & 0xff;
        r |= ((x * (255 - t) + y * t) / 255) << s;
    }
    r
}

/// El trozo de una imagen de `iw` × `ih` que cubre una caja de `bw` × `bh` sin deformar: (x, y, ancho, alto).
fn recorte(iw: i32, ih: i32, bw: i32, bh: i32) -> (i32, i32, i32, i32) {
    let (iw64, ih64, bw64, bh64) = (iw as i64, ih as i64, bw.max(1) as i64, bh.max(1) as i64);
    if iw64 * bh64 > ih64 * bw64 {
        let cw = (ih64 * bw64 / bh64).max(1) as i32;
        ((iw - cw) / 2, 0, cw, ih)
    } else {
        let ch = (iw64 * bh64 / bw64).max(1) as i32;
        (0, (ih - ch) / 2, iw, ch)
    }
}

/// Pinta la forma `f` con la imagen (cubriéndola, sin deformar) o con un color, dentro de `clip`. `sombra`: cuánto se
/// oscurece (0 a 255). Los bordes de los lados, a medias (suavizados).
#[allow(clippy::too_many_arguments)]
fn pintar_forma(px: &mut [u32], w: i32, clip: Rect, f: &Forma, img: Option<&Imagen>, relleno: Color, sombra: u32) {
    let c = f.caja;
    if c.w <= 0 || c.h <= 0 {
        return;
    }
    let (cx, cy, cw, ch) = img.map_or((0, 0, 1, 1), |i| recorte(i.ancho as i32, i.alto as i32, c.w, c.h));
    for y in c.y.max(clip.y)..(c.y + c.h).min(clip.y + clip.h) {
        let Some((x0, x1)) = f.tramo(y) else { continue };
        let (a, b) = (x0.max(clip.x), x1.min(clip.x + clip.w));
        if a >= b {
            continue;
        }
        let fila = y as usize * w as usize;
        let iy = img.map_or(0, |i| (cy + (y - c.y) * ch / c.h).clamp(0, i.alto as i32 - 1) as usize);
        for x in a..b {
            let mut p = match img {
                Some(i) => i.px[iy * i.ancho + (cx + (x - c.x) * cw / c.w).clamp(0, i.ancho as i32 - 1) as usize],
                None => relleno,
            } | 0xff00_0000;
            if sombra > 0 {
                p = mezcla(p, 0xff00_0000, sombra);
            }
            let k = fila + x as usize;
            px[k] = if x == x0 || x == x1 - 1 { mezcla(px[k], p, 140) } else { p };
        }
    }
}

/// Una estrella de cinco puntas de radio `r` centrada en (`cx`, `cy`), rellena.
fn estrella(px: &mut [u32], w: i32, clip: Rect, (cx, cy): (i32, i32), r: i32, color: Color) {
    // Las puntas, cada 36° desde arriba (coseno y seno × 1000); las pares, fuera; las impares, dentro.
    const CS: [(i32, i32); 10] = [(0, -1000), (588, -809), (951, -309), (951, 309), (588, 809), (0, 1000), (-588, 809), (-951, 309), (-951, -309), (-588, -809)];
    let v: Vec<(i32, i32)> = CS.iter().enumerate().map(|(k, &(c, s))| {
        let rr = if k % 2 == 0 { r } else { r * 382 / 1000 };
        (cx * 1000 + c * rr, cy * 1000 + s * rr)
    }).collect();
    for y in (cy - r).max(clip.y)..(cy + r + 1).min(clip.y + clip.h) {
        for x in (cx - r).max(clip.x)..(cx + r + 1).min(clip.x + clip.w) {
            let (px_, py_) = (x * 1000 + 500, y * 1000 + 500);
            let mut dentro = false;
            let mut j = v.len() - 1;
            for i in 0..v.len() {
                let (xi, yi) = v[i];
                let (xj, yj) = v[j];
                if (yi > py_) != (yj > py_) && (px_ as i64) < (xj - xi) as i64 * (py_ - yi) as i64 / (yj - yi) as i64 + xi as i64 {
                    dentro = !dentro;
                }
                j = i;
            }
            if dentro {
                let k = y as usize * w as usize + x as usize;
                px[k] = mezcla(px[k], color | 0xff00_0000, color >> 24);
            }
        }
    }
}

/// Un chip con texto en (`x`, `y`): su caja. Activo, relleno; si no, con borde.
fn chip(l: &mut Lienzo, f: &mut Fuente, t: &Tema, (x, y): (i32, i32), texto: &str, activo: bool, encima: bool) -> Rect {
    let m = f.medir(texto, 13);
    let r = Rect::new(x, y, m.ancho + 28, 32);
    if t.piel.is_some() {
        let tinta = t.placa(l, r, 0, (0, 0), activo, encima);
        f.dibujar(l, r.x + 14, r.y + 21, texto, 13, tinta);
        return r;
    }
    if activo {
        l.redondeado(r, 16, t.contenedor_secundario());
    } else {
        l.borde(r, 16, 1, t.variante_contorno);
    }
    if encima {
        l.redondeado(r, 16, con_opacidad(t.sobre_superficie, 24));
    }
    f.dibujar(l, r.x + 14, r.y + 21, texto, 13, if activo { t.sobre_contenedor_secundario() } else { t.sobre_variante_superficie });
    r
}

fn nombre_grupo(g: u8) -> &'static str {
    match g {
        0 => tr(1, "red"),
        1 => tr(2, "orange"),
        2 => tr(3, "yellow"),
        3 => tr(4, "lime"),
        4 => tr(5, "green"),
        5 => tr(6, "spring green"),
        6 => tr(7, "cyan"),
        7 => tr(8, "azure"),
        8 => tr(9, "blue"),
        9 => tr(10, "violet"),
        10 => tr(11, "magenta"),
        11 => tr(12, "rose"),
        _ => tr(13, "grey"),
    }
}

impl Selector {
    fn nuevo(c: Cliente, puerta: u32, salidas: Vec<Salida>, tema: Tema) -> Selector {
        Selector {
            c,
            puerta,
            salidas,
            tema,
            regular: Fuente::regular(),
            medium: Fuente::medium(),
            teclado: kit::teclado::Teclado::new(),
            abierto: false,
            configurada: false,
            salida: 0,
            ancho: 0,
            alto: 0,
            lamina: None,
            medida_bufer: (0, 0),
            aviso: 0,
            siguiente_aviso: 0,
            sucia: false,
            entra: 0,
            saliendo: false,
            t_anim: 0,
            config: Config::default(),
            texto_config: None,
            fichas: Vec::new(),
            minis: Vec::new(),
            tanda: 0,
            pedidas: 0,
            hechas: (0, 0),
            filtro: Filtro::default(),
            lista: Vec::new(),
            buscando: false,
            vista: Vista::Franjas,
            elegida: 0,
            centro: 0,
            veces: 0,
            pos: 0,
            desplaza: 0,
            disp: sel::Disposicion::default(),
            area: Rect::default(),
            botones: Vec::new(),
            raton: (-1, -1),
            dentro: false,
            encima: None,
            pulsado: None,
            vista_pendiente: None,
            en_vista: None,
            indice_sucio: None,
            limpiado: false,
            azar: Azar(0x5e1e_c70e ^ dashos::ahora_us() as u32),
            vigila: lector::Vigila::nueva(),
            pide_visto: None,
            idiomas: None,
            dicho: false,
        }
    }

    /// El idioma de quien está delante (si cambió desde la última vez).
    fn poner_idioma(&mut self) {
        let Some(tabla) = dashos::asignaciones::pedir_tabla(lector::SESIONES) else { return };
        let Some(ses) = lector::Sesion::abrir(lector::VA_PRINCIPAL) else { return };
        let mut fs = lector::PorSesion(&ses);
        if let Some(i) = &self.idiomas
            && !i.ha_cambiado(&mut idiomas::PorAsignaciones { fs: &mut fs, tabla: &tabla })
        {
            return;
        }
        self.idiomas = Some(idiomas::arrancar(&mut fs, &tabla, &TEXTOS, CATALOGO));
    }

    fn leer_config(&mut self) {
        match lector::leer_ajuste(ajustes::FICHERO) {
            Ok(Some(b)) => {
                self.config = ajustes::de_texto(&b).0;
                self.texto_config = Some(b);
            }
            _ => {
                self.config = Config::default();
                self.texto_config = None;
            }
        }
    }

    /// Escribe los ajustes de ahora en `ENV:` y los guarda en `ENVARC:`. (ENV, ENVARC).
    fn escribir_config(&mut self) -> (i32, i32) {
        let texto = self.config.a_texto(self.texto_config.as_deref());
        let usado = lector::escribir_env(ajustes::FICHERO, &texto);
        let guardado = if usado == 0 { lector::guardar_en_envarc(ajustes::FICHERO) } else { -1 };
        if usado == 0 {
            self.texto_config = Some(texto);
        }
        (usado, guardado)
    }

    /// Lo que hay: los PNG de `Home:Wallpapers` y `SYS:Wallpapers` y los animados, con el índice puesto al día. Las
    /// miniaturas que ya estaban hechas se quedan.
    fn cargar(&mut self) {
        let mut hay: Vec<(String, u64, u64)> = Vec::new();
        for carpeta in [ajustes::CAJON_HOME, ajustes::CAJON_SYS] {
            match lector::listar_con_fecha(lector::VA_PRINCIPAL, carpeta, sel::MAX_FICHAS) {
                Ok(v) => hay.extend(v.into_iter().filter(|(n, ..)| n.to_ascii_lowercase().ends_with(".png")).map(|(n, t, f)| (alloc::format!("{}/{}", carpeta, n), t, f))),
                Err(e) => println!("  [wallpapers] {} cannot be listed: {}", carpeta, e),
            }
        }
        for n in animado::NOMBRES {
            hay.push((alloc::format!("animated:{}", n), 0, 0));
        }
        let leido = lector::leer(lector::VA_PRINCIPAL, INDICE, 4 << 20).ok();
        let indice = leido.as_deref().map(sel::leer_indice).unwrap_or_default();
        let (fichas, por_mirar) = sel::al_dia(&indice, &hay);
        // Las miniaturas de antes, por su camino, tamaño y fecha.
        let mut viejas: Vec<(String, u64, u64, Imagen)> = Vec::new();
        for (f, m) in self.fichas.iter().zip(core::mem::take(&mut self.minis)) {
            if let Mini::Hecha(img) = m {
                viejas.push((f.camino.clone(), f.tam, f.fecha, img));
            }
        }
        self.minis = fichas
            .iter()
            .map(|f| match viejas.iter().position(|v| v.0 == f.camino && v.1 == f.tam && v.2 == f.fecha) {
                Some(k) => Mini::Hecha(viejas.swap_remove(k).3),
                None => Mini::Falta,
            })
            .collect();
        self.fichas = fichas;
        self.tanda = self.tanda.wrapping_add(1);
        self.pedidas = 0;
        self.hechas = (0, 0);
        if leido.as_deref() != Some(&sel::escribir_indice(&self.fichas)[..]) {
            self.indice_sucio = Some(0);
        }
        println!("  [wallpapers] {} wallpapers ({} to look at)", self.fichas.len(), por_mirar);
    }

    /// Aplica el filtro; la elegida sigue siendo la misma si pasa (si no, la primera).
    fn filtrar(&mut self) {
        let antes = self.lista.get(self.elegida).map(|&i| self.fichas[i].camino.clone());
        self.lista = self.filtro.aplicar(&self.fichas, ahora_s());
        self.elegida = antes.and_then(|c| self.lista.iter().position(|&i| self.fichas[i].camino == c)).unwrap_or(0);
        self.centro = self.elegida;
        self.pos = self.elegida as i32 * sel::PASO;
        self.desplaza = 0;
        self.encima = None;
        self.dicho = false;
        self.sucia = true;
        self.asegurar_visible();
    }

    fn decir_filtro(&self) {
        println!("  [wallpapers] filter: {} ({} of {})", if self.filtro.vacio() { String::from("none") } else { self.filtro.a_texto() }, self.lista.len(), self.fichas.len());
    }

    fn alto_panel(h: i32) -> i32 {
        (h * 56 / 100).clamp(360.min(h), (h - 48).max(200))
    }

    /// Abre el selector en la pantalla `salida` (por su nombre; si no se sabe, la primera).
    fn abrir(&mut self, salida: Option<&str>) {
        if self.abierto {
            if self.saliendo {
                // Se estaba yendo: vuelve.
                self.saliendo = false;
                self.sucia = true;
                self.decir_abierto();
            }
            return;
        }
        if self.salidas.is_empty() {
            return;
        }
        let k = salida.and_then(|n| self.salidas.iter().position(|s| s.nombre.eq_ignore_ascii_case(n))).unwrap_or(0);
        self.salida = k;
        self.veces += 1;
        self.poner_idioma();
        self.leer_config();
        self.cargar();
        let (w, h) = (self.salidas[k].ancho, self.salidas[k].alto);
        self.alto = Self::alto_panel(h);
        self.ancho = w;
        let mut e = Escritor::new();
        e.empezar(COMPOSITOR, wl_compositor::req::CREATE_SURFACE).uint(SUP).fin();
        // Encima de todo (3), pegada abajo (2) y a los lados (4 | 8), con el teclado para ella (1, exclusivo).
        e.empezar(CAPAS, zwlr_layer_shell_v1::req::GET_LAYER_SURFACE).uint(CAPA).uint(SUP).uint(self.salidas[k].objeto).uint(3).texto(Some("wallpapers")).fin();
        e.empezar(CAPA, zwlr_layer_surface_v1::req::SET_ANCHOR).uint(2 | 4 | 8).fin();
        e.empezar(CAPA, zwlr_layer_surface_v1::req::SET_SIZE).uint(0).uint(self.alto as u32).fin();
        e.empezar(CAPA, zwlr_layer_surface_v1::req::SET_KEYBOARD_INTERACTIVITY).uint(1).fin();
        e.empezar(SUP, wl_surface::req::COMMIT).fin();
        self.c.mandar(&e);
        self.abierto = true;
        self.decir_abierto();
        self.configurada = false;
        self.saliendo = false;
        self.entra = if self.config.animar { 0 } else { 1024 };
        self.t_anim = dashos::ahora_us();
        self.buscando = false;
        self.filtro.busca.clear();
        self.vista_pendiente = None;
        self.en_vista = None;
        self.encima = None;
        self.pulsado = None;
        self.limpiado = false;
        self.lista.clear();
        self.filtrar();
        // La elegida, la de ahora en esa pantalla.
        let ahora = String::from(self.config.elegir(&self.salidas[k].nombre, self.tema_oscuro()));
        if let Some(p) = self.lista.iter().position(|&i| self.fichas[i].camino.eq_ignore_ascii_case(&ahora)) {
            self.elegida = p;
            self.centro = p;
            self.pos = p as i32 * sel::PASO;
        }
        println!(
            "  [wallpapers] open on {} ({} × {}): {} wallpapers, view {}, now {}",
            self.salidas[k].nombre, w, h, self.lista.len(), self.vista.nombre(), ahora
        );
    }

    fn tema_oscuro(&self) -> bool {
        // El tema oscuro tiene la superficie oscura.
        let s = self.tema.superficie;
        ((s >> 16) & 0xff) + ((s >> 8) & 0xff) + (s & 0xff) < 384
    }

    /// Quita la capa (al acabar de salir).
    fn destruir(&mut self) {
        if !self.abierto {
            return;
        }
        let mut e = Escritor::new();
        if self.lamina.is_some() {
            e.empezar(BUFER, wl_buffer::req::DESTROY).fin();
        }
        e.empezar(CAPA, zwlr_layer_surface_v1::req::DESTROY).fin();
        e.empezar(SUP, wl_surface::req::DESTROY).fin();
        if let Some(l) = self.lamina.take() {
            l.soltar(&mut e);
        }
        self.c.mandar(&e);
        self.abierto = false;
        self.configurada = false;
        self.medida_bufer = (0, 0);
        self.aviso = 0;
        self.saliendo = false;
        if self.indice_sucio.is_some() {
            self.escribir_indice();
        }
        println!("  [wallpapers] closed (opened {} times)", self.veces);
    }

    /// Se va (con su animación, si la hay).
    fn cerrar(&mut self) {
        self.vista_pendiente = None;
        if self.config.animar && self.configurada {
            self.saliendo = true;
            self.t_anim = dashos::ahora_us();
            self.sucia = true;
        } else {
            self.destruir();
        }
    }

    /// El punto de la pantalla en el centro de la miniatura `k` (de la lista), o el centro del área si no se ve.
    fn punto_de(&self, k: usize) -> (i32, i32) {
        let y0 = self.salidas[self.salida].alto - self.alto;
        match self.disp.forma(k) {
            Some(f) => {
                let (x, y) = f.centro();
                (x, y0 + y)
            }
            None => (self.area.x + self.area.w / 2, y0 + self.area.y + self.area.h / 2),
        }
    }

    /// Dice a `fondo` que el selector está abierto y lo que mide (`selector`), sin vista previa aún: así quita el panel
    /// del sistema si queda debajo.
    fn decir_abierto(&mut self) {
        let texto = alloc::format!("# The wallpaper selector's preview (S57): written and read by the programs, never saved.\nimage = none\nselector = {}\n", self.alto);
        let e = lector::escribir_env(FICHERO_VISTA, texto.as_bytes());
        println!("  [wallpapers] open, {} high: {}", self.alto, e);
    }

    fn vista_previa(&mut self, k: usize) {
        let Some(&i) = self.lista.get(k) else { return };
        let camino = self.fichas[i].camino.clone();
        if self.en_vista.as_deref() == Some(camino.as_str()) {
            return;
        }
        let (x, y) = self.punto_de(k);
        let salida = self.salidas[self.salida].nombre.clone();
        let texto = alloc::format!(
            "# The wallpaper selector's preview (S57): written and read by the programs, never saved.\nimage = {}\noutput = {}\npoint = {} {}\nselector = {}\n",
            camino, salida, x, y, self.alto
        );
        let e = lector::escribir_env(FICHERO_VISTA, texto.as_bytes());
        println!("  [wallpapers] preview {} on {} from ({}, {}): {}", camino, salida, x, y, e);
        self.en_vista = Some(camino);
    }

    /// Quita la vista previa: `fondo` vuelve a lo de sus ajustes, con la transición saliendo de `punto`.
    fn quitar_vista(&mut self, (x, y): (i32, i32)) {
        let texto = alloc::format!("# The wallpaper selector's preview (S57): written and read by the programs, never saved.\nimage = none\npoint = {} {}\n", x, y);
        let e = lector::escribir_env(FICHERO_VISTA, texto.as_bytes());
        if self.en_vista.take().is_some() {
            println!("  [wallpapers] preview off: {}", e);
        }
    }

    /// Esc: vuelve a lo de antes y se va.
    fn volver(&mut self) {
        let p = self.punto_de(self.elegida);
        self.quitar_vista(p);
        println!("  [wallpapers] back, nothing changed");
        self.cerrar();
    }

    /// Intro o clic: se queda con la elegida, en su pantalla o, con `todas`, en todas.
    fn quedar(&mut self, todas: bool) {
        let Some(&i) = self.lista.get(self.elegida) else { return self.volver() };
        let camino = self.fichas[i].camino.clone();
        let p = self.punto_de(self.elegida);
        self.leer_config();
        let salida = if todas || self.salidas.len() <= 1 { None } else { Some(self.salidas[self.salida].nombre.clone()) };
        if salida.is_none() && todas {
            self.config.pantallas.clear();
        }
        self.config.poner_los_dos(salida.as_deref(), &camino);
        let (usado, guardado) = self.escribir_config();
        println!("  [wallpapers] kept {} on {} (ENV: {}, ENVARC: {})", camino, salida.as_deref().unwrap_or("every screen"), usado, guardado);
        // Primero el ajuste y después la vista previa: así `fondo` ya tiene el nuevo al acabar la vista previa.
        self.quitar_vista(p);
        self.cerrar();
    }

    fn escribir_indice(&mut self) {
        self.indice_sucio = None;
        let e = match lector::crear_cajon(lector::VA_PRINCIPAL, CAJON) {
            0 => lector::escribir_fichero(lector::VA_PRINCIPAL, INDICE, &sel::escribir_indice(&self.fichas)),
            e => e,
        };
        println!("  [wallpapers] index: {} wallpapers written ({})", self.fichas.len(), e);
        // Una vez por apertura: las miniaturas que ya no son de ningún fondo, fuera.
        if !self.limpiado && e == 0 {
            self.limpiado = true;
            if let Ok(v) = lector::listar(lector::VA_PRINCIPAL, CAJON_MINIS, 4096) {
                let nombres: Vec<String> = v.into_iter().map(|x| x.0).collect();
                let sobran = sel::sobran(&self.fichas, &nombres);
                for n in sobran.iter().take(64) {
                    lector::borrar(lector::VA_PRINCIPAL, CAJON_MINIS, n);
                }
                if !sobran.is_empty() {
                    println!("  [wallpapers] {} old thumbnails removed", sobran.len().min(64));
                }
            }
        }
    }

    /// Lo que llegó del hilo de las miniaturas.
    fn hecho(&mut self, h: Hecho) {
        if h.tanda != self.tanda {
            return;
        }
        self.pedidas = self.pedidas.saturating_sub(1);
        let id = h.id as usize;
        let Some(f) = self.fichas.get_mut(id) else { return };
        match h.img {
            Some(img) => {
                let cambia = !f.sabida || f.semilla != h.semilla || (f.ancho, f.alto) != h.medida;
                if cambia {
                    f.semilla = h.semilla;
                    (f.ancho, f.alto) = h.medida;
                    f.sabida = true;
                }
                if !h.de_cache && !f.animado() {
                    println!("  [wallpapers] thumbnail of {}: {} × {}, {}", f.camino, f.ancho, f.alto, sel::NOMBRES_GRUPOS[f.grupo() as usize]);
                }
                if cambia {
                    self.indice_sucio.get_or_insert(dashos::ahora_us());
                    if self.filtro.grupo.is_some() || self.filtro.llenan.is_some() || self.filtro.orden == sel::Orden::Color {
                        self.filtrar();
                    }
                }
                self.minis[id] = Mini::Hecha(img);
                if h.de_cache { self.hechas.1 += 1 } else { self.hechas.0 += 1 }
            }
            None => {
                println!("  [wallpapers] no thumbnail for {}: {}", f.camino, h.porque);
                f.sabida = true;
                self.minis[id] = Mini::Mala;
            }
        }
        if self.pedidas == 0 && !self.minis.iter().any(|m| matches!(m, Mini::Falta | Mini::Pedida)) {
            println!("  [wallpapers] thumbnails: {} made, {} from the cache", self.hechas.0, self.hechas.1);
        }
        self.sucia = true;
    }

    /// Pide al hilo las miniaturas que faltan: primero las que se ven, después las de color aún sin saber.
    fn pedir_minis(&mut self) {
        if !self.abierto {
            return;
        }
        let mut quiero: Vec<usize> = self.disp.formas.iter().filter_map(|f| self.lista.get(f.i).copied()).collect();
        for d in 1..6usize {
            for k in [self.elegida.wrapping_sub(d), self.elegida + d] {
                if let Some(&i) = self.lista.get(k) {
                    quiero.push(i);
                }
            }
        }
        quiero.extend((0..self.fichas.len()).filter(|&i| !self.fichas[i].sabida));
        for i in quiero {
            if self.pedidas >= MAX_PEDIDAS {
                break;
            }
            if matches!(self.minis.get(i), Some(Mini::Falta)) {
                let f = &self.fichas[i];
                if pedir_trabajo(Trabajo { id: i as u32, tanda: self.tanda, camino: f.camino.clone(), tam: f.tam, fecha: f.fecha }) {
                    self.minis[i] = Mini::Pedida;
                    self.pedidas += 1;
                }
            }
        }
        // Demasiadas en memoria: fuera las que no se ven, de las más lejanas.
        let hechas = self.minis.iter().filter(|m| matches!(m, Mini::Hecha(_))).count();
        if hechas > MAX_MINIS {
            let visibles: Vec<usize> = self.disp.formas.iter().filter_map(|f| self.lista.get(f.i).copied()).collect();
            let mut otras: Vec<usize> = (0..self.minis.len()).filter(|&i| matches!(self.minis[i], Mini::Hecha(_)) && !visibles.contains(&i)).collect();
            let elegida = self.lista.get(self.elegida).copied().unwrap_or(0);
            otras.sort_by_key(|&i| core::cmp::Reverse((i as i64 - elegida as i64).abs()));
            for i in otras.into_iter().take(hechas - MAX_MINIS) {
                self.minis[i] = Mini::Falta;
            }
        }
    }

    /// Que la elegida se vea (la cuadrícula y el panal se desplazan).
    fn asegurar_visible(&mut self) {
        if self.vista == Vista::Franjas || self.area.vacio() || self.lista.is_empty() {
            return;
        }
        let alto = Rect::new(self.area.x, self.area.y, self.area.w, i32::MAX / 4);
        let todo = sel::disponer(self.vista, self.lista.len(), alto, 0, 0, self.ancho);
        if let Some(f) = todo.forma(self.elegida) {
            let mut caja = f.caja;
            caja.y -= self.desplaza;
            self.desplaza = sel::para_ver(caja, self.area, self.desplaza, todo.alto_total);
        }
    }

    fn mover(&mut self, h: Hacia) {
        if self.lista.is_empty() {
            return;
        }
        let k = sel::vecino(self.vista, self.lista.len(), self.disp.columnas, self.elegida, h);
        if k != self.elegida {
            self.elegida = k;
            self.centro = k;
            if !self.config.animar {
                self.pos = k as i32 * sel::PASO;
            }
            self.asegurar_visible();
            self.vista_pendiente = Some((k, dashos::ahora_us() + TECLA_US));
            self.sucia = true;
        }
    }

    fn cambiar_vista(&mut self, v: Vista) {
        if v == self.vista {
            return;
        }
        self.vista = v;
        self.desplaza = 0;
        self.centro = self.elegida;
        self.pos = self.elegida as i32 * sel::PASO;
        self.dicho = false;
        self.sucia = true;
        // La disposición nueva hace falta para desplazar: se calcula al pintar; aquí, con el área de antes.
        self.disp = sel::disponer(self.vista, self.lista.len(), self.area, self.pos, self.desplaza, self.ancho);
        self.asegurar_visible();
        println!("  [wallpapers] view {}", v.nombre());
    }

    fn al_azar(&mut self) {
        let n = self.lista.len();
        if n == 0 {
            return;
        }
        // Entre los que se pueden enseñar: sin los que no tienen miniatura porque no se leen (rotos, enormes).
        let buenos: Vec<usize> = (0..n).filter(|&k| k != self.elegida && !matches!(self.minis[self.lista[k]], Mini::Mala)).collect();
        if buenos.is_empty() {
            return;
        }
        let k = buenos[self.azar.hasta(buenos.len() as u32) as usize];
        self.elegida = k;
        self.centro = k;
        if !self.config.animar {
            self.pos = k as i32 * sel::PASO;
        }
        self.asegurar_visible();
        println!("  [wallpapers] random: {}", self.fichas[self.lista[k]].camino);
        // Se ve ya (la disposición, al pintar: el punto, del centro si aún no se ve).
        self.disp = sel::disponer(self.vista, n, self.area, if self.vista == Vista::Franjas { k as i32 * sel::PASO } else { self.pos }, self.desplaza, self.ancho);
        self.vista_previa(k);
        self.sucia = true;
    }

    fn favorito(&mut self, k: usize) {
        let Some(&i) = self.lista.get(k) else { return };
        let f = &mut self.fichas[i];
        f.favorito = !f.favorito;
        println!("  [wallpapers] favourite {}: {}", f.camino, if f.favorito { "yes" } else { "no" });
        self.indice_sucio = Some(dashos::ahora_us());
        if self.filtro.favoritos {
            self.filtrar();
            self.decir_filtro();
        }
        self.sucia = true;
    }

    fn escribir_pase(&mut self) {
        let (e, g) = self.escribir_config();
        println!(
            "  [wallpapers] slideshow: every {} min, {}, from {}{} (ENV: {}, ENVARC: {})",
            self.config.pase,
            self.config.pase_orden.nombre(),
            self.config.pase_fuente.nombre(),
            if self.config.pase_cada_pantalla { ", each screen its own" } else { "" },
            e,
            g
        );
    }

    fn hacer(&mut self, a: Accion) {
        self.sucia = true;
        let todas = self.teclado.modificadores() & kit::teclado::MAYUS != 0;
        match a {
            Accion::Vista(v) => self.cambiar_vista(v),
            Accion::Buscar => self.buscando = true,
            Accion::Azar => self.al_azar(),
            Accion::Cerrar => self.volver(),
            Accion::Grupo(g) => {
                self.filtro.grupo = if self.filtro.grupo == g { None } else { g };
                self.filtrar();
                self.decir_filtro();
            }
            Accion::Favoritos => {
                self.filtro.favoritos = !self.filtro.favoritos;
                self.filtrar();
                self.decir_filtro();
            }
            Accion::Carpeta => {
                let k = CARPETAS.iter().position(|c| *c == self.filtro.carpeta.as_deref()).unwrap_or(0);
                self.filtro.carpeta = CARPETAS[(k + 1) % CARPETAS.len()].map(String::from);
                self.filtrar();
                self.decir_filtro();
            }
            Accion::Tipo => {
                self.filtro.tipo = match self.filtro.tipo {
                    sel::Tipo::Todos => sel::Tipo::Imagenes,
                    sel::Tipo::Imagenes => sel::Tipo::Animados,
                    sel::Tipo::Animados => sel::Tipo::Todos,
                };
                self.filtrar();
                self.decir_filtro();
            }
            Accion::Llenan => {
                let s = &self.salidas[self.salida];
                self.filtro.llenan = if self.filtro.llenan.is_some() { None } else { Some((s.ancho as u32, s.alto as u32)) };
                self.filtrar();
                self.decir_filtro();
            }
            Accion::Fecha => {
                let k = sel::Fecha::TODAS.iter().position(|f| *f == self.filtro.fecha).unwrap_or(0);
                self.filtro.fecha = sel::Fecha::TODAS[(k + 1) % sel::Fecha::TODAS.len()];
                self.filtrar();
                self.decir_filtro();
            }
            Accion::Orden => {
                let k = sel::Orden::TODOS.iter().position(|o| *o == self.filtro.orden).unwrap_or(0);
                self.filtro.orden = sel::Orden::TODOS[(k + 1) % sel::Orden::TODOS.len()];
                self.filtrar();
                self.decir_filtro();
            }
            Accion::Pase => {
                let k = PASES.iter().position(|&p| p == self.config.pase).map_or(1, |k| (k + 1) % PASES.len());
                self.config.pase = PASES[k];
                self.escribir_pase();
            }
            Accion::PaseOrden => {
                self.config.pase_orden = match self.config.pase_orden {
                    sel::OrdenPase::Seguido => sel::OrdenPase::Azar,
                    sel::OrdenPase::Azar => sel::OrdenPase::Seguido,
                };
                self.escribir_pase();
            }
            Accion::PaseFuente => {
                self.config.pase_fuente = match self.config.pase_fuente {
                    sel::FuentePase::Carpeta => sel::FuentePase::Favoritos,
                    sel::FuentePase::Favoritos => sel::FuentePase::Filtro,
                    sel::FuentePase::Filtro => sel::FuentePase::Carpeta,
                };
                if self.config.pase_fuente == sel::FuentePase::Filtro {
                    let mut f = self.filtro.clone();
                    f.busca.clear();
                    self.config.pase_filtro = f.a_texto();
                }
                self.escribir_pase();
            }
            Accion::PaseCada => {
                self.config.pase_cada_pantalla = !self.config.pase_cada_pantalla;
                self.escribir_pase();
            }
            Accion::Estrella(k) => self.favorito(k),
            Accion::Mini(k) => {
                self.elegida = k;
                self.quedar(todas);
            }
        }
    }

    fn accion_en(&self, (x, y): (i32, i32)) -> Option<Accion> {
        if let Some(b) = self.botones.iter().rev().find(|(r, _)| r.contiene(x, y)) {
            return Some(b.1);
        }
        if self.area.contiene(x, y) {
            return self.disp.en(x, y).map(Accion::Mini);
        }
        None
    }

    fn raton(&mut self, orden: u16, cuerpo: &[u8]) {
        let palabra = |k: usize| cuerpo.get(4 * k..4 * k + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
        if !self.abierto || self.saliendo {
            return;
        }
        match orden {
            wl_pointer::ev::ENTER => {
                self.dentro = true;
                self.raton = ((palabra(2) as i32) >> 8, (palabra(3) as i32) >> 8);
            }
            wl_pointer::ev::LEAVE => {
                self.dentro = false;
                self.encima = None;
                self.sucia = true;
            }
            wl_pointer::ev::MOTION => {
                self.raton = ((palabra(1) as i32) >> 8, (palabra(2) as i32) >> 8);
                let sobre = match self.accion_en(self.raton) {
                    Some(Accion::Mini(k)) | Some(Accion::Estrella(k)) => Some(k),
                    _ => None,
                };
                if sobre != self.encima {
                    self.encima = sobre;
                    if let Some(k) = sobre {
                        self.vista_pendiente = Some((k, dashos::ahora_us() + QUIETO_US));
                    }
                }
                self.sucia = true;
            }
            wl_pointer::ev::AXIS if palabra(1) == 0 => {
                let v = palabra(2) as i32 >> 8;
                if self.vista == Vista::Franjas {
                    self.mover(if v > 0 { Hacia::Derecha } else { Hacia::Izquierda });
                } else {
                    let max = (self.disp.alto_total - self.area.h).max(0);
                    self.desplaza = (self.desplaza + if v > 0 { 80 } else { -80 }).clamp(0, max);
                    self.sucia = true;
                }
            }
            wl_pointer::ev::BUTTON if palabra(2) == 0x110 => {
                if palabra(3) == 1 {
                    self.pulsado = self.accion_en(self.raton);
                } else if let Some(a) = self.pulsado.take()
                    && self.accion_en(self.raton) == Some(a)
                {
                    self.hacer(a);
                }
            }
            _ => {}
        }
    }

    fn tecla(&mut self, codigo: u32, pulsada: bool) {
        use kit::teclado::Tecla;
        let Some(t) = self.teclado.tecla(codigo, pulsada) else { return };
        if !self.abierto || self.saliendo {
            return;
        }
        let m = self.teclado.modificadores();
        self.sucia = true;
        match t {
            Tecla::Escape if self.buscando || !self.filtro.busca.is_empty() => {
                self.buscando = false;
                self.filtro.busca.clear();
                self.filtrar();
                self.decir_filtro();
            }
            Tecla::Escape => self.volver(),
            Tecla::Intro => self.quedar(m & kit::teclado::MAYUS != 0),
            Tecla::Izquierda => self.mover(Hacia::Izquierda),
            Tecla::Derecha => self.mover(Hacia::Derecha),
            Tecla::Arriba => self.mover(Hacia::Arriba),
            Tecla::Abajo => self.mover(Hacia::Abajo),
            Tecla::Inicio => self.mover(Hacia::Inicio),
            Tecla::Fin => self.mover(Hacia::Fin),
            Tecla::Tabulador => self.cambiar_vista(self.vista.siguiente()),
            Tecla::TabuladorAtras => self.cambiar_vista(self.vista.siguiente().siguiente()),
            Tecla::Retroceso if !self.filtro.busca.is_empty() => {
                self.filtro.busca.pop();
                if self.filtro.busca.is_empty() {
                    self.buscando = false;
                }
                self.filtrar();
                self.decir_filtro();
            }
            Tecla::Letra(ch) if (m & kit::teclado::CTRL != 0 || !self.buscando) && matches!(ch, 'f' | 'F') => self.favorito(self.elegida),
            Tecla::Letra(ch) if (m & kit::teclado::CTRL != 0 || !self.buscando) && matches!(ch, 'r' | 'R') => self.al_azar(),
            Tecla::Letra('/') if !self.buscando => self.buscando = true,
            Tecla::Letra(ch) if !ch.is_control() && m & kit::teclado::CTRL == 0 && (self.buscando || ch != ' ') => {
                if self.filtro.busca.chars().count() < sel::MAX_BUSCA {
                    self.buscando = true;
                    self.filtro.busca.push(ch);
                    self.filtrar();
                    self.decir_filtro();
                }
            }
            _ => {}
        }
    }

    /// Lo que toca con el tiempo: las animaciones, la vista previa pendiente y el índice.
    fn tic(&mut self, ahora: u64) {
        if self.abierto && self.configurada {
            let dt = ahora.saturating_sub(self.t_anim);
            let meta = if self.saliendo { 0 } else { 1024 };
            if self.entra != meta {
                self.entra = if self.config.animar { sel::acercar(self.entra, meta, dt, ENTRA_US) } else { meta };
                self.sucia = true;
            }
            if self.saliendo && self.entra == 0 {
                self.destruir();
                return;
            }
            let meta_pos = self.centro as i32 * sel::PASO;
            if self.vista == Vista::Franjas && self.pos != meta_pos {
                self.pos = if self.config.animar { sel::acercar(self.pos, meta_pos, dt, CARRUSEL_US) } else { meta_pos };
                self.sucia = true;
            }
            self.t_anim = ahora;
            if let Some((k, cuando)) = self.vista_pendiente
                && ahora >= cuando
                && !self.saliendo
            {
                self.vista_pendiente = None;
                // Con el ratón: la que tiene encima pasa a ser la elegida (Intro se queda con lo que se ve).
                if self.encima == Some(k) {
                    self.elegida = k;
                }
                self.vista_previa(k);
                self.sucia = true;
            }
        }
        if let Some(t) = self.indice_sucio
            && ahora >= t + INDICE_US
        {
            self.escribir_indice();
        }
    }

    fn animando(&self) -> bool {
        self.abierto && self.configurada && (self.entra != if self.saliendo { 0 } else { 1024 } || (self.vista == Vista::Franjas && self.pos != self.centro as i32 * sel::PASO))
    }

    /// Cuándo hay que volver a mirar (µs).
    fn plazo(&self, ahora: u64) -> u64 {
        let mut p = u64::MAX;
        if self.animando() && self.aviso == 0 {
            p = ahora + 16_000;
        }
        if let Some((_, t)) = self.vista_pendiente {
            p = p.min(t);
        }
        if let Some(t) = self.indice_sucio {
            p = p.min(t + INDICE_US);
        }
        p
    }

    fn evento_capa(&mut self, o: u32, orden: u16, cuerpo: &[u8]) {
        let palabra = |k: usize| cuerpo.get(4 * k..4 * k + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
        match (o, orden) {
            (CAPA, zwlr_layer_surface_v1::ev::CONFIGURE) if self.abierto => {
                let mut e = Escritor::new();
                e.empezar(CAPA, zwlr_layer_surface_v1::req::ACK_CONFIGURE).uint(palabra(0)).fin();
                self.c.mandar(&e);
                let (w, h) = (palabra(1) as i32, palabra(2) as i32);
                if w > 0 && w <= 16384 {
                    self.ancho = w;
                }
                if h > 0 && h <= 16384 {
                    self.alto = h;
                }
                if !self.configurada {
                    self.t_anim = dashos::ahora_us();
                }
                self.configurada = true;
                self.dicho = false;
                self.sucia = true;
            }
            (CAPA, zwlr_layer_surface_v1::ev::CLOSED) if self.abierto => {
                let p = self.punto_de(self.elegida);
                self.quitar_vista(p);
                self.destruir();
            }
            (o, wl_callback::ev::DONE) if o == self.aviso => self.aviso = 0,
            _ => {}
        }
    }

    /// Repinta si hace falta (y no espera ya un aviso de `frame`).
    fn pintar(&mut self) {
        if !self.abierto || !self.configurada || !self.sucia || self.aviso != 0 {
            return;
        }
        let (w, h) = (self.ancho, self.alto);
        if w <= 0 || h <= 0 {
            return;
        }
        let mut e = Escritor::new();
        if self.medida_bufer != (w, h) {
            if let Some(l) = self.lamina.take() {
                e.empezar(BUFER, wl_buffer::req::DESTROY).fin();
                l.soltar(&mut e);
            }
            match Lamina::nueva(&mut e, (w * h * 4) as usize, VA_CAPA, POOL) {
                Some(l) => self.lamina = Some(l),
                None => {
                    println!("  [wallpapers] no memory for the layer ({} × {})", w, h);
                    self.c.mandar(&e);
                    self.medida_bufer = (0, 0);
                    self.destruir();
                    return;
                }
            }
            e.empezar(POOL, wl_shm_pool::req::CREATE_BUFFER).uint(BUFER).int(0).int(w).int(h).int(w * 4).uint(wayland::shm::ARGB8888).fin();
            self.medida_bufer = (w, h);
        }
        self.sucia = false;
        let Some(mut lam) = self.lamina.take() else { return };
        self.dibujar(lam.px((w * h) as usize), w, h);
        self.lamina = Some(lam);
        self.siguiente_aviso = (self.siguiente_aviso + 1) % 256;
        self.aviso = PRIMER_AVISO + self.siguiente_aviso;
        e.empezar(SUP, wl_surface::req::ATTACH).uint(BUFER).int(0).int(0).fin();
        e.empezar(SUP, wl_surface::req::DAMAGE_BUFFER).int(0).int(0).int(w).int(h).fin();
        e.empezar(SUP, wl_surface::req::FRAME).uint(self.aviso).fin();
        e.empezar(SUP, wl_surface::req::COMMIT).fin();
        self.c.mandar(&e);
        self.pedir_minis();
        if !self.dicho && self.entra == 1024 && !self.saliendo && !self.animando() {
            self.dicho = true;
            self.decir_sitios();
        }
    }

    /// Dónde está cada cosa en la pantalla (para las pruebas con el ratón y el teclado).
    fn decir_sitios(&self) {
        let y0 = self.salidas[self.salida].alto - self.alto;
        let en = |r: Rect| alloc::format!("({}, {})", r.x + r.w / 2, y0 + r.y + r.h / 2);
        let mut minis = String::new();
        for f in self.disp.formas.iter().filter(|f| self.area.contiene(f.centro().0, f.centro().1)).take(4) {
            let (x, y) = f.centro();
            minis.push_str(&alloc::format!(" {} at ({}, {});", f.i, x, y0 + y));
        }
        let boton = |a: Accion| self.botones.iter().find(|b| b.1 == a).map_or(String::from("?"), |b| en(b.0));
        println!(
            "  [wallpapers] view {}: {} of {}, {} columns, chosen {};{} search at {}, random at {}, favourites at {}",
            self.vista.nombre(), self.lista.len(), self.fichas.len(), self.disp.columnas, self.elegida, minis,
            boton(Accion::Buscar), boton(Accion::Azar), boton(Accion::Favoritos)
        );
        let mut puntos = String::new();
        for g in 0..sel::GRUPOS as u8 {
            puntos.push_str(&alloc::format!(" {} {}", sel::NOMBRES_GRUPOS[g as usize], boton(Accion::Grupo(Some(g)))));
        }
        println!("  [wallpapers] colours:{}", puntos);
    }

    fn dibujar(&mut self, px: &mut [u32], w: i32, h: i32) {
        let t = self.tema;
        px.iter_mut().for_each(|p| *p = 0);
        self.botones.clear();
        // Lo que falta por entrar (o lo que ya salió), hacia abajo.
        let dy = (h as i64 * (1024 - self.entra) as i64 / 1024) as i32;
        let pad = if w >= 1600 { 28 } else { 18 };
        let raton = if self.dentro { self.raton } else { (-1, -1) };
        let encima = |r: Rect| r.contiene(raton.0, raton.1);
        let area;
        {
            let mut l = Lienzo::new(px, w, h, w as usize);
            // Opaco: con algo de transparencia se leían detrás las letras de los paneles del escritorio.
            l.redondeado(Rect::new(0, dy, w, h + 40), 28, t.contenedor_bajo() | 0xff00_0000);
            // Fila 1: el título, las vistas, buscar, al azar y cerrar.
            let mut y = dy + 16;
            self.medium.dibujar(&mut l, pad, y + 25, tr(14, "Wallpapers"), 22, t.sobre_superficie);
            let mut x = pad + self.medium.medir(tr(14, "Wallpapers"), 22).ancho + 24;
            for (v, n) in [(Vista::Franjas, tr(15, "Strips")), (Vista::Cuadricula, tr(16, "Grid")), (Vista::Panal, tr(17, "Honeycomb"))] {
                let r = chip(&mut l, &mut self.medium, &t, (x, y + 2), n, self.vista == v, false);
                let on = encima(r);
                if on {
                    l.redondeado(r, 16, con_opacidad(t.sobre_superficie, 24));
                }
                self.botones.push((r, Accion::Vista(v)));
                x = r.x + r.w + 8;
            }
            // A la derecha: cerrar y al azar; en medio, buscar.
            let cerrar = Rect::new(w - pad - 36, y, 36, 36);
            l.redondeado(cerrar, 18, if encima(cerrar) { con_opacidad(t.sobre_superficie, 40) } else { con_opacidad(t.sobre_superficie, 16) });
            self.medium.dibujar(&mut l, cerrar.x + 13, cerrar.y + 24, "×", 18, t.sobre_superficie);
            self.botones.push((cerrar, Accion::Cerrar));
            let texto_azar = tr(18, "Random (R)");
            let wa = self.medium.medir(texto_azar, 13).ancho + 28;
            let ra = chip(&mut l, &mut self.medium, &t, (cerrar.x - 12 - wa, y + 2), texto_azar, false, encima(Rect::new(cerrar.x - 12 - wa, y + 2, wa, 32)));
            self.botones.push((ra, Accion::Azar));
            let bw = (ra.x - 16 - x).min(360);
            if bw >= 120 {
                let b = Rect::new(ra.x - 16 - bw, y + 2, bw, 32);
                l.redondeado(b, 16, con_opacidad(t.sobre_superficie, if self.buscando { 28 } else { 14 }));
                if self.buscando {
                    l.borde(b, 16, 2, t.primario);
                }
                let (texto, color) = if self.filtro.busca.is_empty() {
                    (String::from(tr(19, "Type to search")), con_opacidad(t.sobre_variante_superficie, 160))
                } else {
                    (self.filtro.busca.clone(), t.sobre_superficie)
                };
                self.regular.dibujar(&mut l, b.x + 16, b.y + 21, &texto, 14, color);
                if self.buscando {
                    let mx = if self.filtro.busca.is_empty() { 0 } else { self.regular.medir(&self.filtro.busca, 14).ancho };
                    l.rellenar(Rect::new(b.x + 17 + mx, b.y + 8, 2, 17), t.primario);
                }
                self.botones.push((b, Accion::Buscar));
            }
            // Fila 2: los colores y los filtros (si no caben, siguen debajo).
            y += 48;
            let mut x = pad;
            let todos = Rect::new(x, y + 4, 24, 24);
            l.borde(todos, 12, 2, t.sobre_variante_superficie);
            if self.filtro.grupo.is_none() {
                l.redondeado(Rect::new(x + 7, y + 11, 10, 10), 5, t.sobre_superficie);
            }
            self.botones.push((todos, Accion::Grupo(None)));
            x += 32;
            for g in 0..sel::GRUPOS as u8 {
                let r = Rect::new(x, y + 4, 24, 24);
                if self.filtro.grupo == Some(g) {
                    l.redondeado(Rect::new(x - 3, y + 1, 30, 30), 15, t.sobre_superficie);
                } else if encima(r) {
                    l.redondeado(Rect::new(x - 2, y + 2, 28, 28), 14, con_opacidad(t.sobre_superficie, 90));
                }
                l.redondeado(r, 12, sel::COLORES_GRUPOS[g as usize] | 0xff00_0000);
                self.botones.push((r, Accion::Grupo(Some(g))));
                x += 30;
            }
            x += 12;
            let carpeta = match self.filtro.carpeta.as_deref() {
                None => tr(20, "All folders"),
                Some(c) if c == ajustes::CAJON_HOME => tr(21, "Home"),
                Some(c) if c == ajustes::CAJON_SYS => tr(22, "System"),
                _ => tr(23, "Animated"),
            };
            let tipo = match self.filtro.tipo {
                sel::Tipo::Todos => tr(24, "All types"),
                sel::Tipo::Imagenes => tr(25, "Pictures"),
                sel::Tipo::Animados => tr(23, "Animated"),
            };
            let fecha = match self.filtro.fecha {
                sel::Fecha::Todas => tr(26, "Any date"),
                sel::Fecha::Semana => tr(27, "This week"),
                sel::Fecha::Mes => tr(28, "This month"),
                sel::Fecha::Ano => tr(29, "This year"),
            };
            let orden = match self.filtro.orden {
                sel::Orden::Nombre => tr(30, "By name"),
                sel::Orden::Color => tr(31, "By colour"),
                sel::Orden::Recientes => tr(32, "Newest first"),
            };
            let chips = [
                (String::from(tr(33, "★ Favourites")), self.filtro.favoritos, Accion::Favoritos),
                (String::from(carpeta), self.filtro.carpeta.is_some(), Accion::Carpeta),
                (String::from(tipo), self.filtro.tipo != sel::Tipo::Todos, Accion::Tipo),
                (String::from(tr(34, "Fills the screen")), self.filtro.llenan.is_some(), Accion::Llenan),
                (String::from(fecha), self.filtro.fecha != sel::Fecha::Todas, Accion::Fecha),
                (String::from(orden), self.filtro.orden != sel::Orden::Nombre, Accion::Orden),
            ];
            for (texto, activo, a) in chips {
                let ancho = self.medium.medir(&texto, 13).ancho + 28;
                if x + ancho > w - pad {
                    x = pad;
                    y += 40;
                }
                let r = chip(&mut l, &mut self.medium, &t, (x, y), &texto, activo, encima(Rect::new(x, y, ancho, 32)));
                self.botones.push((r, a));
                x += r.w + 8;
            }
            // Abajo: el nombre, la ayuda y el pase.
            let abajo = dy + h - 54;
            area = Rect::new(pad, y + 44, w - 2 * pad, abajo - (y + 44) - 8);
            let mut xd = w - pad;
            let pase = if self.config.pase == 0 { String::from(tr(35, "Slideshow: off")) } else { trf(36, "Slideshow: every {} min", &[&self.config.pase]) };
            let pase_orden = if self.config.pase_orden == sel::OrdenPase::Azar { tr(37, "Shuffled") } else { tr(38, "In order") };
            let pase_fuente = match self.config.pase_fuente {
                sel::FuentePase::Carpeta => tr(39, "From the folder"),
                sel::FuentePase::Favoritos => tr(40, "From favourites"),
                sel::FuentePase::Filtro => tr(41, "From this filter"),
            };
            let mut de_pase: Vec<(String, bool, Accion)> = alloc::vec![(pase, self.config.pase > 0, Accion::Pase)];
            if self.config.pase > 0 {
                de_pase.push((String::from(pase_orden), self.config.pase_orden == sel::OrdenPase::Azar, Accion::PaseOrden));
                de_pase.push((String::from(pase_fuente), self.config.pase_fuente != sel::FuentePase::Carpeta, Accion::PaseFuente));
                if self.salidas.len() > 1 {
                    de_pase.push((String::from(tr(42, "Each screen its own")), self.config.pase_cada_pantalla, Accion::PaseCada));
                }
            }
            for (texto, activo, a) in de_pase.into_iter().rev() {
                let ancho = self.medium.medir(&texto, 13).ancho + 28;
                xd -= ancho;
                let r = chip(&mut l, &mut self.medium, &t, (xd, abajo + 10), &texto, activo, encima(Rect::new(xd, abajo + 10, ancho, 32)));
                self.botones.push((r, a));
                xd -= 8;
            }
            let de = self.encima.or(Some(self.elegida)).and_then(|k| self.lista.get(k)).map(|&i| &self.fichas[i]);
            if let Some(f) = de {
                let mut texto = String::from(f.nombre());
                if f.animado() {
                    texto.push_str(" · ");
                    texto.push_str(tr(23, "Animated"));
                } else if f.ancho > 0 {
                    texto.push_str(&alloc::format!(" · {} × {}", f.ancho, f.alto));
                }
                if f.sabida && !f.animado() {
                    texto.push_str(" · ");
                    texto.push_str(nombre_grupo(f.grupo()));
                }
                if f.favorito {
                    texto.push_str(" · ★");
                }
                let max = (xd - pad - 16).max(40);
                let texto = recortar(&mut self.medium, &texto, 15, max);
                self.medium.dibujar(&mut l, pad, abajo + 22, &texto, 15, t.sobre_superficie);
            }
            let ayuda = tr(43, "Enter keeps it · Shift+Enter: every screen · Esc goes back · Tab: view · F: favourite · R: random");
            let ayuda = recortar(&mut self.regular, ayuda, 12, (xd - pad - 16).max(40));
            self.regular.dibujar(&mut l, pad, abajo + 42, &ayuda, 12, con_opacidad(t.sobre_variante_superficie, 200));
            if self.lista.is_empty() {
                let texto = tr(44, "No wallpaper matches");
                let m = self.medium.medir(texto, 16).ancho;
                self.medium.dibujar(&mut l, area.x + (area.w - m) / 2, area.y + area.h / 2, texto, 16, t.sobre_variante_superficie);
            }
        }
        // Las miniaturas.
        let area_sin = Rect::new(area.x, area.y - dy, area.w, area.h);
        if self.area != area_sin {
            self.area = area_sin;
        }
        let pos = if self.vista == Vista::Franjas { self.pos } else { 0 };
        self.disp = sel::disponer(self.vista, self.lista.len(), area_sin, pos, self.desplaza, self.ancho);
        let clip = area.cruce(Rect::new(0, 0, w, h));
        let acento = t.primario | 0xff00_0000;
        let formas: Vec<Forma> = self.disp.formas.iter().map(|f| Forma { caja: Rect::new(f.caja.x, f.caja.y + dy, f.caja.w, f.caja.h), ..*f }).collect();
        for f in &formas {
            let i = self.lista[f.i];
            let fi = &self.fichas[i];
            let elegida = f.i == self.elegida;
            let sobre = self.encima == Some(f.i);
            if elegida || sobre {
                let g = if elegida { 4 } else { 2 };
                let borde = Forma { caja: Rect::new(f.caja.x - g, f.caja.y - g, f.caja.w + 2 * g, f.caja.h + 2 * g), ..*f };
                pintar_forma(px, w, clip, &borde, None, if elegida { acento } else { t.sobre_superficie }, 0);
            }
            let img = match &self.minis[i] {
                Mini::Hecha(img) => Some(img),
                _ => None,
            };
            let relleno = if fi.sabida && fi.semilla != 0 { fi.semilla } else { 0xff3a_3a44 };
            // En las franjas, las de los lados un poco más oscuras.
            let sombra = if self.vista == Vista::Franjas && !elegida && !sobre && f.i != self.centro { 70 } else { 0 };
            pintar_forma(px, w, clip, f, img, relleno, sombra);
            // La estrella: llena si es favorita; con el ratón encima, para poder marcarla.
            let (sx, sy) = match f.silueta {
                Silueta::Hexagono => (f.caja.x + f.caja.w / 2, f.caja.y + f.caja.h / 4 + 4),
                _ => (f.caja.x + f.caja.w - 22, f.caja.y + 20),
            };
            let r = Rect::new(sx - 14, sy - 14, 28, 28);
            if fi.favorito {
                estrella(px, w, clip, (sx, sy), 12, 0xc000_0000);
                estrella(px, w, clip, (sx, sy), 10, ESTRELLA);
            } else if sobre {
                estrella(px, w, clip, (sx, sy), 12, 0x9000_0000);
                estrella(px, w, clip, (sx, sy), 10, 0xa0ff_ffff);
            }
            if clip.contiene(sx, sy) {
                self.botones.push((r, Accion::Estrella(f.i)));
            }
        }
        // Lo de encima de las miniaturas (los botones y lo pintado arriba) no se pisa: el área está aparte.
    }
}

/// El texto, cortado con "…" para que quepa en `ancho`.
fn recortar(f: &mut Fuente, t: &str, tam: u32, ancho: i32) -> String {
    if f.medir(t, tam).ancho <= ancho {
        return String::from(t);
    }
    let mut s: String = t.chars().collect();
    while !s.is_empty() && f.medir(&alloc::format!("{}…", s), tam).ancho > ancho {
        s.pop();
    }
    alloc::format!("{}…", s)
}

impl Selector {
    /// La petición de `ENV:Desktop/wallpaper-request` (de Ajustes o de la orden `Wallpaper SELECTOR`): "selector" lo
    /// abre. La primera vez solo se apunta lo que hay (al entrar alguien).
    fn mirar_pide(&mut self, primera: bool) {
        let Ok(Some(b)) = lector::leer_ajuste(FICHERO_PIDE) else { return };
        if self.pide_visto.as_deref() == Some(&b[..]) {
            return;
        }
        self.pide_visto = Some(b.clone());
        if primera {
            return;
        }
        let pide = kit::idioma::texto::Ajustes::leer(&b).ok().and_then(|x| x.valor("request").map(String::from)).unwrap_or_default();
        if pide.split_whitespace().next() == Some("selector") {
            println!("  [wallpapers] asked to open ({})", FICHERO_PIDE);
            self.abrir(None);
        }
    }
}

fn principal() -> u64 {
    dashos::monton::con_nombre(&"wallpapers");
    let Some((mut c, puerta)) = Cliente::conectar_con_puerta(MARCA_PUERTA) else {
        println!("  [wallpapers] no compositor");
        return 1;
    };
    PUERTA.store(puerta, Ordering::Release);
    let Some(globales) = c.globales() else { return 2 };
    let global = |n: &str| globales.iter().find(|g| g.1 == n).map(|g| (g.0, g.2));
    let (Some(gc), Some(gs), Some(ga), Some(gl), Some(gt)) =
        (global("wl_compositor"), global("wl_shm"), global("wl_seat"), global("zwlr_layer_shell_v1"), global("dashos_tema_v1"))
    else {
        println!("  [wallpapers] the compositor gives it no layers or theme");
        return 3;
    };
    if gt.1 < 10 {
        println!("  [wallpapers] the compositor's theme is version {}: no Amiga+W", gt.1);
    }
    let mut e = Escritor::new();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gc.0).texto(Some("wl_compositor")).uint(6).uint(COMPOSITOR).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gs.0).texto(Some("wl_shm")).uint(1).uint(SHM).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(ga.0).texto(Some("wl_seat")).uint(7).uint(ASIENTO).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gl.0).texto(Some("zwlr_layer_shell_v1")).uint(4).uint(CAPAS).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gt.0).texto(Some("dashos_tema_v1")).uint(gt.1.min(10)).uint(TEMA).fin();
    let mut salidas = Vec::new();
    for g in globales.iter().filter(|g| g.1 == "wl_output").take(MAX_SALIDAS) {
        let obj = SALIDAS + salidas.len() as u32;
        e.empezar(REGISTRO, wl_registry::req::BIND).uint(g.0).texto(Some("wl_output")).uint(g.2.min(4)).uint(obj).fin();
        salidas.push(Salida { objeto: obj, nombre: String::new(), ancho: 0, alto: 0 });
    }
    e.empezar(ASIENTO, wl_seat::req::GET_POINTER).uint(PUNTERO).fin();
    e.empezar(ASIENTO, wl_seat::req::GET_KEYBOARD).uint(TECLADO).fin();
    e.empezar(1, wl_display::req::SYNC).uint(SYNC).fin();
    c.mandar(&e);
    let mut tema = Tema::del_sistema(0xff67_50a4, false);
    let mut pendientes = Vec::new();
    loop {
        let Ok(Some((o, orden, cuerpo))) = c.evento_plazo(5_000_000) else {
            println!("  [wallpapers] the compositor does not answer");
            return 4;
        };
        let palabra = |k: usize| cuerpo.get(4 * k..4 * k + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
        match (o, orden) {
            (o, wl_output::ev::MODE) if (SALIDAS..SALIDAS + MAX_SALIDAS as u32).contains(&o) => {
                if let Some(s) = salidas.iter_mut().find(|s| s.objeto == o) {
                    (s.ancho, s.alto) = (palabra(1) as i32, palabra(2) as i32);
                }
            }
            (o, wl_output::ev::NAME) if (SALIDAS..SALIDAS + MAX_SALIDAS as u32).contains(&o) => {
                if let Some(s) = salidas.iter_mut().find(|s| s.objeto == o) {
                    s.nombre = texto_de(&cuerpo);
                }
            }
            (TEMA, dashos_tema_v1::ev::TEMA) => tema = Tema::del_sistema(palabra(0) | 0xff00_0000, palabra(1) != 0),
            (SYNC, wl_callback::ev::DONE) => break,
            (1, wl_display::ev::ERROR) => {
                println!("  [wallpapers] protocol error on object {}", palabra(0));
                return 5;
            }
            _ => pendientes.push((o, orden, cuerpo)),
        }
    }
    salidas.retain(|s| s.ancho > 0 && s.alto > 0 && s.ancho <= 16384 && s.alto <= 16384);
    for (k, s) in salidas.iter_mut().enumerate() {
        if s.nombre.is_empty() {
            s.nombre = alloc::format!("DASHOS-{}", k + 1);
        }
    }
    if salidas.is_empty() {
        println!("  [wallpapers] the screen does not say its size");
        return 6;
    }
    let pila: &'static mut [u8] = alloc::vec![0u8; 256 << 10].leak();
    if dashos::hilos::crear(hilo_miniaturas, 0, pila, 0) < 0 {
        println!("  [wallpapers] the thumbnail thread could not start");
        return 7;
    }
    let mut s = Selector::nuevo(c, puerta, salidas, tema);
    s.vigila.armar_como(s.puerta, "wallpapers");
    if s.vigila.id != 0 {
        s.mirar_pide(true);
    }
    println!("  [wallpapers] ready: Amiga+W opens it ({} screens: {})", s.salidas.len(), s.salidas.iter().map(|x| x.nombre.as_str()).collect::<Vec<_>>().join(", "));
    for (o, orden, cuerpo) in pendientes {
        evento(&mut s, o, orden, &cuerpo);
    }
    loop {
        while let Some(h) = HECHOS.con(|c| c.sacar()) {
            s.hecho(h);
        }
        let ahora = dashos::ahora_us();
        s.tic(ahora);
        s.pintar();
        let ahora = dashos::ahora_us();
        let espera = s.plazo(ahora).saturating_sub(ahora).clamp(1, 30_000_000);
        match s.c.evento_plazo(espera) {
            Ok(Some((1, orden, cuerpo))) if orden == wl_display::ev::ERROR => {
                let objeto = cuerpo.get(0..4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
                println!("  [wallpapers] protocol error on object {}", objeto);
                return 8;
            }
            Ok(Some((o, orden, cuerpo))) => evento(&mut s, o, orden, &cuerpo),
            Ok(None) => {}
            Err(()) => {
                println!("  [wallpapers] the compositor went away");
                return 9;
            }
        }
        // Los timbres de la puerta (las miniaturas, la vigilancia de `ENV:` o su temporizador).
        if s.c.timbres > 0 {
            s.c.timbres = 0;
            let hubo = s.vigila.avisos();
            let antes = s.vigila.id;
            s.vigila.armar_como(s.puerta, "wallpapers");
            if antes == 0 && s.vigila.id != 0 {
                s.mirar_pide(true);
            } else if hubo {
                s.mirar_pide(false);
            }
        }
    }
}

fn evento(s: &mut Selector, o: u32, orden: u16, cuerpo: &[u8]) {
    let palabra = |k: usize| cuerpo.get(4 * k..4 * k + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
    match o {
        TEMA => match orden {
            dashos_tema_v1::ev::TEMA => {
                s.tema = Tema::del_sistema(palabra(0) | 0xff00_0000, palabra(1) != 0);
                s.sucia = true;
            }
            dashos_tema_v1::ev::FONDOS => {
                let salida = texto_de(cuerpo);
                if s.abierto && !s.saliendo {
                    println!("  [wallpapers] Amiga+W again: closes");
                    s.volver();
                } else {
                    println!("  [wallpapers] Amiga+W on {}", if salida.is_empty() { "?" } else { &salida });
                    s.abrir(Some(&salida));
                }
            }
            _ => {}
        },
        PUNTERO => s.raton(orden, cuerpo),
        TECLADO => match orden {
            wl_keyboard::ev::KEYMAP => {
                if let Some(l) = s.c.juntador.tomar_llave()
                    && let Some(Some(m)) = con_mapa_de_teclado(l, palabra(1), kit::teclado::mapa_de_xkb)
                {
                    s.teclado.cambiar(m);
                }
            }
            wl_keyboard::ev::KEY => s.tecla(palabra(2), palabra(3) == 1),
            wl_keyboard::ev::LEAVE => s.teclado = kit::teclado::Teclado::con(s.teclado.mapa()),
            _ => {}
        },
        o if (SALIDAS..SALIDAS + MAX_SALIDAS as u32).contains(&o) => {
            if let Some(x) = s.salidas.iter_mut().find(|x| x.objeto == o) {
                match orden {
                    wl_output::ev::MODE => (x.ancho, x.alto) = (palabra(1) as i32, palabra(2) as i32),
                    wl_output::ev::NAME => x.nombre = texto_de(cuerpo),
                    _ => {}
                }
            }
        }
        _ => s.evento_capa(o, orden, cuerpo),
    }
}
