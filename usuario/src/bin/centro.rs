//! S10c, fase C1: el centro de control, la ventana de Ajustes (diseño en `docs/diseño/S10c-centro-de-control.md`, con
//! ideas del de DMS). A la izquierda, las categorías; a la derecha, la elegida:
//! - **Permisos** (Prefs de U6): lo que el usuario ha concedido a cada programa, y quitarlo, que lo revoca en el acto
//!   (`sesiones`, RETIRAR).
//! - **Seguridad** (U6): el registro de `sesiones` (negativas y fallos), lo último primero. Solo se lee.
//! - **Discos**: cuánto mide el disco del sistema, cuánto está ocupado y cuánto libre (INFO de `archivos`). Solo se
//!   lee; su sesión con `archivos` no tiene derechos y está encerrada en `C`.
//! - **Pantallas**: lo que el compositor dice de cada pantalla (un `wl_output` por monitor): nombre, tamaño, sitio,
//!   frecuencia y escala. Solo se lee.
//! - **Apariencia** (S10c, C3): modo claro u oscuro y color de acento; el esquema sale del color con
//!   `Tema::desde_color` (Material 3). Se elige con Intro o doble clic, se guarda en `Prefs/apariencia` y lo reparte
//!   el compositor (`dashos_tema_v1`). Uno de los colores es "del fondo": la semilla que saca el programa `fondo` de
//!   la imagen de escritorio. Sus esquemas (claro y oscuro) los calcula el centro una vez, al elegirlo o al cambiar de
//!   fondo (sin FPU cuestan medio segundo), los guarda con la apariencia y los da al compositor, que los reparte: los
//!   demás programas no los calculan. Debajo, los fondos de `Wallpapers/`: elegir uno se lo pide a `fondo`, y si lo pone,
//!   se guarda en `Prefs/fondo`.
//! - **Monitor del sistema** (trasfondo): los procesos que deja ver `sesiones` (`MONITOR`: los de la persona de
//!   delante con detalle, las cajas con su pastilla, el sistema y otros usuarios sumados), con CPU, memoria, usuario y
//!   grupo, cada 2 s. Intro en la cabecera cambia el orden (CPU, memoria, nombre, usuario); "Cerrar proceso" (o Supr)
//!   pide a `sesiones` que lo cierre, que solo lo hace si es de quien está delante.
//! - **Panel del escritorio** (trasfondo, como TrasfondoPrefs): si se enseña, la esquina, el intervalo, las gráficas y
//!   qué bloques. Se guarda en `Prefs/monitor` y se le dice al fondo ("monitor"), que lo relee.
//! - **Acerca de**: la versión, cuánto lleva encendido, la fecha y hora (A14; en la zona horaria del sistema, como la
//!   barra: `SYS:Prefs/timezone`) y cuántos procesos hay.
//! - **Cuentas** (rama `cuentas-2`, el `Usuarios` de S4b; la última): quién usa el equipo, de `State:Accounts/`, con
//!   su número, sus grupos y si está borrada (hasta cuándo se puede devolver). Crear una cuenta (el nombre, en el
//!   campo), borrarla o devolverla y ponerla o quitarla de un grupo son acciones de la tanda de administrador (S36): la
//!   ventana del sistema pide la contraseña de un administrador (y, al crear, la de la cuenta nueva, y enseña su código
//!   de recuperación). "Mi contraseña" cambia la de la persona de delante (`CLAVE_PROPIA`), también en la ventana del
//!   sistema. Lo mismo que la orden `Usuario` del Shell.
//!
//! Por su canal "centro" solo se le pide que abra una categoría ("abrir permisos"): nadie cambia un ajuste desde fuera.
//! Y "zona" (S27, oleada 6): el nombre de la zona horaria del sistema, para el reloj de la pantalla de bloqueo.
//! Si el mensaje trae una llave, cuando se cierra la ventana se contesta por ella (4 bytes a cero). Ver y quitar lo
//! concedido solo se lo deja `sesiones` a quien se llama "centro" (o `guardian`), y ese nombre lo da `inicio`.
//!
//! Teclado: flechas para elegir, Tab para pasar de la lista de categorías a la de la derecha, Supr para quitar, Esc para
//! cerrar. Ratón: elegir y el botón Quitar o Cerrar.
//!
//! Llaves (en el orden en que se nombró cada canal en el sistema): 1 "ventanas", 2 "archivos", 3 "sesiones", 4 el canal
//! "fondo" (C3) y 5 su canal "centro".

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../ventana_cliente.rs"]
#[allow(dead_code)]
mod ventana_cliente;
#[path = "../monitor.rs"]
#[allow(dead_code)]
mod monitor;
#[path = "../idiomas.rs"]
mod idiomas;
// Ajustes > Barra (docs/bitacoras/dms-barra.md): el modelo de las barras de DMS, sus widgets y el editor.
#[path = "../barra_config.rs"]
#[allow(dead_code)]
mod barra_config;
#[path = "../barra_widgets.rs"]
#[allow(dead_code)]
mod barra_widgets;
#[path = "../barra_editor.rs"]
mod barra_editor;
// S27, oleada 3: el centro de control configurable (`controlCenterWidgets` de DMS) y los ajustes de los avisos.
#[path = "../cc_rejilla.rs"]
#[allow(dead_code)]
mod cc_rejilla;
#[path = "../avisos_ajustes.rs"]
#[allow(dead_code)]
mod avisos_ajustes;
// S27: Ajustes > Dock (el dock y los avisos en pantalla, como los de DMS).
#[path = "../dock_ajustes.rs"]
#[allow(dead_code)]
mod dock_ajustes;
// Rama dock-discos: los discos del escritorio (el panel del Workbench), en la misma página.
#[path = "../discos_ajustes.rs"]
#[allow(dead_code)]
mod discos_ajustes;
#[path = "../panel_sitio.rs"]
#[allow(dead_code)]
mod panel_sitio;
// M7 (`docs/CHIPS_LOOP.md`): Ajustes > Caja Amiga, la ROM de la máquina entera (`ENVARC:Amiga/machine`).
#[path = "../rom_amiga.rs"]
#[allow(dead_code)]
mod rom_amiga;

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};
use dashos::println;
use dashos::protocolo::sesiones as s;
use dashos::zona;
use dashos::servicio::{cerrar_llaves, recibir, Recibido, MAX_DATOS, MAX_LLAVES};
use alloc::boxed::Box;
use kit::cajas::{Desplazable, Recuadro};
use kit::controles::{Boton, Campo, Ciclo, Hijo, Interfaz, Interruptor, Lista, Muestras, Segmentado, Texto};
use kit::lienzo::{Lienzo, Rect};
use kit::objetos::{atr, Arbol, Cuando, Que, Valor};
use kit::tema::Tema;
use ventana_cliente::*;
use wayland::tablas::{
    dashos_tema_v1, wl_buffer, wl_compositor, wl_display, wl_keyboard, wl_output, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
    xdg_surface, xdg_toplevel, xdg_wm_base, zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1,
};
use wayland::aspecto::{self, Ajuste, Aspecto, Caja, Escala};
use wayland::curvas::Curva;
use wayland::escena::efectos::{self, Efectos, Momento, Objetivo, Perfil, Tipo as TipoEfecto};
use wayland::Escritor;

dashos::programa!(principal);
dashos::monton!();

/// Idiomas (paso 4): el nombre de su catálogo y su versión (`tools/catalogo.py` lo lee de aquí), y el catálogo en uso.
const CATALOGO: (&str, u32) = ("centro", 1);
static TEXTOS: idiomas::Puesto = idiomas::Puesto::nuevo();

/// Un texto, en el idioma del usuario (el castellano si no hay catálogo).
fn tr(numero: u32, de_siempre: &'static str) -> &'static str {
    TEXTOS.texto(numero, de_siempre)
}

/// Un texto con huecos y sus valores.
fn trf(numero: u32, de_siempre: &'static str, valores: &[&dyn core::fmt::Display]) -> String {
    TEXTOS.con(numero, de_siempre, valores)
}

const ARCHIVOS: u32 = 2;
const SESIONES: u32 = 3;
/// C3: el fondo de escritorio, que dice su color y pone otra imagen.
const FONDO: u32 = 4;
const CANAL: u32 = 5;
/// Lo que mide al abrirse (cabe en la pantalla de 800 × 600 de las pruebas); se agranda por sus bordes o maximizada.
const ANCHO: i32 = 720;
const ALTO: i32 = 500;
/// Lo que mide al abrirse en una pantalla grande (de 1600x1000 o más).
const ANCHO_GRANDE: i32 = 1000;
const ALTO_GRANDE: i32 = 720;
/// S55: lo que llena lo que sobra a lo alto al final de una sección: así los botones de abajo quedan abajo.
struct Hueco;

impl kit::objetos::Clase for Hueco {
    fn nombre(&self) -> &'static str {
        "hueco"
    }

    fn medida(&self, _a: &alloc::collections::BTreeMap<kit::objetos::Atr, Valor>, _c: &mut kit::controles::Contexto) -> kit::grupos::Medida {
        kit::grupos::Medida::elastica(0, 0)
    }
}

/// S55: cuántas filas pide la lista de la derecha en cada categoría y si crece con lo que sobre (con su barra). Las
/// que cambian crecen; en las demás (ajustes, datos) se ven todas y se desplaza la categoría entera.
fn filas_de(cat: usize, n: usize) -> (i64, bool) {
    match cat {
        CUENTAS | PANEL_CC => (3, true),
        BARRA_CAT => (n.clamp(1, barra_config::MAX_BARRAS) as i64, false),
        PERMISOS | SEGURIDAD | APARIENCIA | MONITOR_SIS => (4, true),
        _ => (n.max(1) as i64, false),
    }
}

/// Lo más que se pide de memoria para la ventana maximizada (una pantalla de 1920 × 1200).
const MAX_ANCHO: i32 = 1920;
const MAX_ALTO: i32 = 1200;
/// La segunda dirección del búfer, para cambiar de tamaño sin soltar el que se ve; y sus números de pool y búfer.
const VA_2: usize = 0x44_0000_0000;
const POOL_2: u32 = 41;
const BUFER_2: u32 = 42;
/// Las categorías, por su nombre de enlace (lo que va tras "abrir") y el que se ve. Irán creciendo (S10c).
const CATEGORIAS: &[(&str, &str)] = &[
    ("permisos", "Permisos"),
    ("seguridad", "Seguridad"),
    ("discos", "Discos"),
    ("pantallas", "Pantallas"),
    ("apariencia", "Apariencia"),
    ("monitor", "Monitor del sistema"),
    ("escritorio", "Escritorio"),
    ("acerca", "Acerca de"),
    // Rama `cuentas-2`: al final, para no mover las de antes (el guion de la prueba las recorre con las flechas).
    ("cuentas", "Cuentas"),
    // Las de S27 (DMS), también tras Acerca de, por lo mismo.
    ("barra", "Barra"),
    // Unión de `dms-avisos`: también tras Acerca de.
    ("avisos", "Avisos"),
    ("panel", "Centro de control"),
    // Unión de `dms-dock`: también tras Acerca de.
    ("dock", "Dock"),
    // Rama sonido-pro: también tras Acerca de.
    ("sonido", "Sonido"),
    // M7: también tras Acerca de.
    ("amiga", "Caja Amiga"),
    // S52: también al final.
    ("ventanas", "Ventanas"),
    // S58: también al final.
    ("efectos", "Efectos"),
];
/// El icono de cada categoría (Material Symbols, en el orden de `CATEGORIAS`).
const ICONOS_CATEGORIAS: [kit::iconos::Simbolo; CATEGORIAS.len()] = {
    use kit::iconos::simbolo as m;
    // Unión de union-dms: Cuentas, Barra, Avisos, Centro de control y Dock, tras Acerca de.
    [m::KEY, m::SHIELD, m::HARD_DRIVE, m::MONITOR, m::PALETTE, m::MONITOR_HEART, m::DASHBOARD, m::INFO, m::MANAGE_ACCOUNTS, m::TOOLBAR, m::NOTIFICATIONS, m::TUNE, m::DOCK_TO_BOTTOM, m::VOLUME_UP, m::MEMORY, m::GRID_VIEW, m::SLIDESHOW_LLENO]
};
/// El nombre que se ve de la categoría `k` de `CATEGORIAS`, en el idioma del usuario (el de la tabla es el de la
/// consola, siempre en castellano).
fn nombre_categoria(k: usize) -> &'static str {
    match k {
        0 => tr(1, "Permissions"),
        1 => tr(2, "Security"),
        2 => tr(3, "Disks"),
        3 => tr(4, "Displays"),
        4 => tr(5, "Appearance"),
        5 => tr(6, "System Monitor"),
        6 => tr(7, "Desktop"),
        7 => tr(8, "About"),
        8 => tr(104, "Accounts"),
        // Unión de `dms-barra`: tras Cuentas (el guion de la prueba baja con las flechas hasta Acerca de).
        9 => tr(124, "Bar"),
        10 => tr(200, "Notifications"),
        11 => tr(201, "Control center"),
        12 => tr(126, "Dock"),
        13 => tr(900, "Sound"),
        14 => tr(914, "Amiga box"),
        15 => tr(987, "Windows"),
        16 => tr(1012, "Effects"),
        _ => "",
    }
}
const MONITOR_SIS: usize = 5;
/// S27, oleada 3: los avisos y el centro de control (el panel rápido).
const AVISOS_CAT: usize = 10;
const PANEL_CC: usize = 11;
const PANEL_FONDO: usize = 6;
/// Rama `cuentas-2`: las cuentas de usuario.
const CUENTAS: usize = 8;
/// Ajustes > Barra: las barras del escritorio y sus widgets (el modelo de DMS).
const BARRA_CAT: usize = 9;
/// S27: Ajustes > Dock.
const DOCK: usize = 12;
/// Rama sonido-pro: Ajustes > Sonido.
const SONIDO_CAT: usize = 13;
/// M7: Ajustes > Caja Amiga (la ROM de la máquina entera).
const AMIGA_CAT: usize = 14;
/// S52, parte 4: Ajustes > Ventanas (el mosaico).
const VENTANAS_CAT: usize = 15;
/// S58: Ajustes > Efectos (las animaciones del mosaico y de las ventanas).
const EFECTOS_CAT: usize = 16;
/// El objeto del tema en la versión 8 (para `ventanas`), en la ventana del centro: aparte del de `TEMA_OBJ`, que se
/// queda en la 3.
const TEMA_VENTANAS_OBJ: u32 = 90;
/// Los ajustes del panel del monitor (S44, parte 2: en `ENV:` y `ENVARC:`, como los demás ajustes en texto).
const FICHERO_MONITOR: &str = "Desktop/monitor";
/// Cada cuánto se vuelve a medir con el monitor a la vista.
const CADA_MONITOR_US: u64 = 2_000_000;
const DISCOS: usize = 2;
const PANTALLAS: usize = 3;
const APARIENCIA: usize = 4;
/// El objeto de la primera pantalla (`wl_output`), tras los de `ventana_cliente`; las demás, desde `SALIDAS_MAS`.
const SALIDA: u32 = 40;
const SALIDAS_MAS: u32 = 50;
/// Lo más de pantallas que se miran.
const MAX_PANTALLAS: usize = 8;
/// El objeto del tema del sistema (`dashos_tema_v1`).
const TEMA_OBJ: u32 = 43;
/// La barra de DashOS (la del compositor, como la de los programas de las cajas): moverla, redimensionarla por sus
/// bordes, maximizarla y cerrarla (`zxdg_decoration_manager_v1`, modo del servidor). Lo pidió el usuario (2026-12-01).
const DECO_MGR: u32 = 46;
const DECO: u32 = 47;
/// Los colores de acento que se ofrecen (el primero, el violeta de referencia de Material 3).
// Los acentos y, detrás, el monocromo (dms-barra: el `scheme-monochrome` de matugen que usa DMS en shiva) y los
// temas fijos de S50: Zafiro (al estilo de AmigaOS 4), Terminal (la web freemem.space), Ámbar (al de MorphOS) y Ocho
// colores (al de los escritorios Amiga de ocho colores), que pidió el usuario.
const COLORES: &[(&str, u32)] = &[kit::tema::ACENTOS[0], kit::tema::ACENTOS[1], kit::tema::ACENTOS[2], kit::tema::ACENTOS[3], ("Monocromo", kit::tema::MONOCROMO), ("Zafiro", kit::tema::ZAFIRO), ("Terminal", kit::tema::TERMINAL), ("Ámbar", kit::tema::AMBAR), ("Ocho colores", kit::tema::OCHO)];
/// S53: cómo se llama cada uno de `COLORES` en `Desktop/appearance` (`accent`).
const ID_COLORES: [&str; COLORES.len()] = ["violet", "blue", "green", "orange", "mono", "sapphire", "terminal", "amber", "eight-colors"];
/// S50: los temas enteros, en tarjetas (Ajustes > Apariencia > Tema): su color y si son oscuros. Los dos
/// primeros son DashOS, claro y oscuro, con el acento que se elija debajo; los demás traen sus colores y su fondo, y se
/// pueden poner también en el otro modo.
const TEMAS: [(u32, bool); 6] = [
    (kit::tema::ACENTOS[1].1, false),
    (kit::tema::ACENTOS[1].1, true),
    (kit::tema::ZAFIRO, false),
    (kit::tema::AMBAR, false),
    (kit::tema::OCHO, false),
    (kit::tema::TERMINAL, true),
];
/// Los colores de `COLORES` que son un acento (los que siguen son temas enteros, `TEMAS`).
const ACENTOS_SUELTOS: usize = 5;
/// El acento que se pone al volver a Claro u Oscuro desde un tema entero.
const ACENTO_DE_VUELTA: usize = 1;

fn nombre_tema(k: usize) -> &'static str {
    match k {
        0 => tr(1230, "Light"),
        1 => tr(1231, "Dark"),
        2 => tr(1232, "Sapphire"),
        3 => tr(1234, "Amber"),
        4 => tr(1235, "Eight Colors"),
        _ => tr(1233, "Terminal"),
    }
}

/// La tarjeta del tema de una apariencia.
fn tarjeta_de(ap: &Apariencia) -> usize {
    let color = COLORES.get(ap.color).map_or(0, |c| c.1);
    TEMAS.iter().skip(2).position(|t| t.0 == color).map_or(ap.oscuro as usize, |k| k + 2)
}

/// C3: el color "del fondo", tras los de la tabla.
const DEL_FONDO: usize = COLORES.len();
/// Las filas de Apariencia: los dos modos, los colores fijos, la paleta del fondo, (S26) el aspecto de los programas de
/// las cajas, como DashOS u originales, y lo que se amplían las ventanas Amiga (decisión del usuario del 2026-11-13:
/// una fila que pasa por automático, 1x, 2x y 3x) y hasta cuánta memoria pide la caja Amiga para sus programas (otra
/// fila, que pasa por 64, 128, 256, 512 y 1024 MB). Después, un fondo por fila.
const FILA_PALETA: usize = 2 + COLORES.len();
const FILA_CAJAS_DASHOS: usize = FILA_PALETA + 1;
const FILA_CAJAS_ORIGINAL: usize = FILA_PALETA + 2;
const FILA_ESCALA_AMIGA: usize = FILA_PALETA + 3;
const FILA_MEMORIA_AMIGA: usize = FILA_PALETA + 4;
const FILA_TOPE_LINUX: usize = FILA_PALETA + 5;
/// El estilo y el tamaño del cursor (lo pidió el usuario, 2026-12-09).
const FILA_CURSOR: usize = FILA_PALETA + 6;
const FILA_CURSOR_TAMANO: usize = FILA_PALETA + 7;
const FILAS_FIJAS: usize = FILA_PALETA + 8;
/// S50: las tarjetas de los temas. No son filas de la lista (esos números son de sus fondos): van muy por encima.
const FILA_TEMA: usize = 1 << 20;
/// Los topes de memoria de la caja Amiga que da su fila, en MB.
const MEMORIAS_AMIGA: [u32; 5] = [64, 128, 256, 512, 1024];
/// Todo es una caja, tarea 2: el tope de la memoria del invitado de la caja Linux (0: automático, lo que da la regla de
/// la máquina). Se guarda en `Desktop/boxes` (`memory linux ...`) y lo aplica la caja con el globo, en el acto.
const TOPES_LINUX: [u32; 5] = [0, 512, 1024, 1536, 2048];
/// Lo que se elige en el desplegable de ampliar las ventanas Amiga, en su orden.
const ESCALAS_AMIGA: [Escala; 4] = [Escala::Auto, Escala::Fija(1), Escala::Fija(2), Escala::Fija(3)];

/// Cómo se dice la escala de las ventanas Amiga en su fila.
fn nombre_escala(e: Escala) -> String {
    match e {
        Escala::Auto => String::from("automático"),
        Escala::Fija(f) => alloc::format!("{}x", f),
    }
}
/// Lo mismo, como se ve en la ventana: en el idioma del usuario.
fn escala_visible(e: Escala) -> String {
    match e {
        Escala::Auto => String::from(tr(9, "automatic")),
        Escala::Fija(f) => alloc::format!("{}x", f),
    }
}
const PERMISOS: usize = 0;
const SEGURIDAD: usize = 1;
/// Teclas de Linux que mira el centro antes que el kit.
const TECLA_ESC: u32 = 1;
const TECLA_SUPR: u32 = 111;

/// Una petición a `sesiones` con su llave de respuesta: los bytes de la respuesta (como mucho 2 s).
fn a_sesiones(p: &[u8], r: &mut [u8]) -> isize {
    let (lectura, suyo) = dashos::canal_crear();
    let n = if dashos::canal_pedir(SESIONES, p, &[suyo]) == 0 {
        dashos::canal_leer_plazo(lectura, r, &mut [], 2_000_000).0 as isize
    } else {
        -1
    };
    dashos::cerrar(lectura);
    n
}

/// Lo concedido, como (programa, servicio), pidiéndolo por páginas.
fn concedidos() -> Vec<(String, String)> {
    let mut todos = Vec::new();
    loop {
        let mut p = [0u8; 8];
        p[0..4].copy_from_slice(&s::CONCEDIDOS.to_le_bytes());
        p[4..8].copy_from_slice(&(todos.len() as u32).to_le_bytes());
        let mut r = [0u8; MAX_DATOS];
        let n = a_sesiones(&p, &mut r);
        let u32_en = |i: usize| u32::from_le_bytes(r[i..i + 4].try_into().unwrap());
        if n < 16 || u32_en(0) as i32 != s::BIEN {
            println!("  [centro] sesiones no da lo concedido ({} bytes)", n);
            break;
        }
        let (total, van) = (u32_en(4) as usize, u32_en(8) as usize);
        if van == 0 || 16 + van * s::CONCEDIDO > n as usize {
            break;
        }
        let texto = |b: &[u8]| String::from(core::str::from_utf8(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]).unwrap_or("?"));
        for k in 0..van {
            let e = &r[16 + k * s::CONCEDIDO..16 + (k + 1) * s::CONCEDIDO];
            todos.push((texto(&e[..16]), texto(&e[16..])));
        }
        if todos.len() >= total {
            break;
        }
    }
    todos
}

/// Retira lo concedido a `programa` para `servicio`: el estado que da `sesiones`.
fn retirar(programa: &str, servicio: &str) -> i32 {
    let mut p = [0u8; 12 + 32];
    let (lp, ls) = (programa.len().min(16), servicio.len().min(16));
    p[0..4].copy_from_slice(&s::RETIRAR.to_le_bytes());
    p[4..8].copy_from_slice(&(lp as u32).to_le_bytes());
    p[8..12].copy_from_slice(&(ls as u32).to_le_bytes());
    p[12..12 + lp].copy_from_slice(&programa.as_bytes()[..lp]);
    p[12 + lp..12 + lp + ls].copy_from_slice(&servicio.as_bytes()[..ls]);
    let mut r = [0u8; 4];
    if a_sesiones(&p[..12 + lp + ls], &mut r) == 4 { i32::from_le_bytes(r) } else { i32::MIN }
}

/// El registro de seguridad entero (como mucho las últimas 64 entradas), lo último primero, ya en texto.
fn registro() -> Vec<String> {
    let mut lineas = Vec::new();
    let mut desde = 0u64;
    loop {
        let mut p = [0u8; 12];
        p[0..4].copy_from_slice(&s::REGISTRO.to_le_bytes());
        p[4..12].copy_from_slice(&desde.to_le_bytes());
        let mut r = [0u8; MAX_DATOS];
        let n = a_sesiones(&p, &mut r);
        if n < 8 {
            println!("  [centro] sesiones no da el registro ({} bytes)", n);
            break;
        }
        let u32_en = |i: usize| u32::from_le_bytes(r[i..i + 4].try_into().unwrap());
        let (van, total) = (u32_en(0) as usize, u32_en(4) as usize);
        if van == 0 || 8 + van * s::ENTRADA_REGISTRO > n as usize {
            break;
        }
        let texto = |b: &[u8]| String::from(core::str::from_utf8(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]).unwrap_or("?"));
        for k in 0..van {
            let e = &r[8 + k * s::ENTRADA_REGISTRO..8 + (k + 1) * s::ENTRADA_REGISTRO];
            let (tipo, estado) = (u32::from_le_bytes(e[0..4].try_into().unwrap()), i32::from_le_bytes(e[4..8].try_into().unwrap()));
            let accion = match tipo {
                s::R_MATAR => tr(10, "kill"),
                s::R_SERVICIO => tr(11, "service"),
                s::R_ENTRAR => tr(12, "sign in"),
                s::R_FALLO => tr(13, "crash"),
                s::R_LANZAR => tr(14, "launch"),
                s::R_ADMIN => tr(15, "administer"),
                s::R_APAGAR => tr(16, "shut down"),
                s::R_AJUSTE | s::R_AJUSTE_ESCRIBIR => tr(100, "save a setting"),
                _ => "?",
            };
            let como = match estado {
                0 => String::from(tr(17, "done")),
                s::PROTEGIDO => String::from(tr(18, "denied")),
                e => trf(19, "error {}", &[&e]),
            };
            // En llano (pruebas de uso, vuelta 20: salía "caja-linux · service maquinas · done"): el programa con su
            // nombre visible y, en un servicio, la frase de su permiso.
            let (quien, que) = (texto(&e[8..24]), texto(&e[24..40]));
            let quien = kit::textos::nombre_de_sonido(&quien);
            let hecho = if tipo == s::R_SERVICIO { alloc::format!("{}", dashos::permisos_texto::frase(&que).traducida(tr)) } else { alloc::format!("{} {}", accion, que) };
            lineas.push(alloc::format!("{} · {} · {}", quien, hecho, como).replace('|', "¦"));
        }
        desde += van as u64;
        if desde as usize >= total {
            break;
        }
    }
    lineas.reverse();
    lineas
}

/// Fecha y hora ("aaaa-mm-dd hh:mm") de `ns` nanosegundos desde 1970, tal cual (UTC, o la hora local si viene de
/// `zona::local_ns`): días a fecha civil, el algoritmo `civil_from_days` de Howard Hinnant (de dominio público).
fn fecha(ns: u64) -> String {
    let s = ns / 1_000_000_000;
    let (dias, segundos) = ((s / 86_400) as i64, s % 86_400);
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    alloc::format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d, segundos / 3600, segundos % 3600 / 60)
}

/// Megas con un decimal, en castellano ("7,0 MB").
fn megas(b: u64) -> String {
    let d = b * 10 / (1 << 20);
    alloc::format!("{}{}{} MB", d / 10, kit::textos::decimal(), d % 10)
}

/// Lo de "Discos": una sesión con `archivos` y su INFO (tamaño y libre).
fn discos() -> Vec<String> {
    use dashos::protocolo::archivos as a;
    let mut l = Vec::new();
    if let Some(ses) = Sesion::abrir() {
        let (e, _, tam, libre, _) = ses.pedir(a::INFO, 0, 0, 0, "");
        if e == a::BIEN {
            let ocupado = tam.saturating_sub(libre);
            l.push(trf(20, "System disk: {}", &[&megas(tam)]));
            l.push(trf(21, "Used: {} ({}%)", &[&megas(ocupado), &(ocupado * 100 / tam.max(1))]));
            l.push(trf(22, "Free: {}", &[&megas(libre)]));
        }
    }
    if l.is_empty() {
        l.push(String::from(tr(23, "The file service is not responding")));
    }
    // La acción (con Intro o doble clic): la hace `archivos` si `guardian` da por buena una contraseña de administrador.
    // Es siempre la última fila: por su sitio se sabe que es ella (el texto cambia con el idioma).
    l.push(String::from(tr(24, "Check the disk (requires an administrator)")));
    l
}

/// Lo que se dice tras "Comprobar el disco", en llano (A15: lo hace el comprobador aparte, con los datos).
fn resultado_comprobar(estado: i32, problemas: u64) -> String {
    use dashos::protocolo::archivos::{EN_USO, LLENO, PROTEGIDO};
    match estado {
        0 if problemas == 0 => tr(25, "Checked, data included: no problems").into(),
        0 if problemas == 1 => tr(26, "Checked: 1 problem").into(),
        0 => trf(27, "Checked: {} problems", &[&problemas]),
        EN_USO => tr(28, "The disk is busy: try again").into(),
        LLENO => tr(29, "Interrupted: the disk is almost full").into(),
        PROTEGIDO => tr(30, "Not checked: an administrator is required").into(),
        e => trf(31, "Not checked ({})", &[&e]),
    }
}

/// Comprobar el disco: la acción de administrador "comprobar" (U5) por `sesiones`, que se lo pregunta a `guardian`.
/// S3: dice a `sesiones` el ajuste `memory amiga`, para que ponga a la caja Amiga ese tope, y el tope de la caja Linux
/// (`linux` MB, 0 automático; todo es una caja, tarea 2), que pasa a su caja. Lo que conteste (0 si lo puso), o
/// `i32::MIN` si no contesta.
fn cajas_a_sesiones(mb: u32, linux: u32) -> i32 {
    let mut p = [0u8; 12];
    p[0..4].copy_from_slice(&s::CAJAS_CAMBIADAS.to_le_bytes());
    p[4..8].copy_from_slice(&mb.to_le_bytes());
    p[8..12].copy_from_slice(&linux.to_le_bytes());
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 4];
    let n = if dashos::canal_pedir(SESIONES, &p, &[suyo]) == 0 { dashos::canal_leer_plazo(lectura, &mut r, &mut [], 2_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    if n == 4 { i32::from_le_bytes(r) } else { i32::MIN }
}

/// Lo último que se dijo a `sesiones` de las cajas: la memoria Amiga en los 32 bits altos y el tope Linux en los bajos.
/// De serie, lo que `sesiones` ya da por bueno sin que se lo digan.
static CAJAS_DICHAS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new((aspecto::MEMORIA_DE_SERIE as u64) << 32);

/// Dice a `sesiones` la memoria de las cajas de `cajas` si no es lo último que se le dijo (al arrancar, al entrar
/// alguien y cuando cambia `ENV:`; lo que se elige en Apariencia se dice ahí mismo).
fn cajas_al_dia(cajas: &Ajuste) {
    let (amiga, linux) = (cajas.memoria_de_caja(Caja::Amiga), tope_linux(cajas));
    let ahora = (amiga as u64) << 32 | linux as u64;
    if CAJAS_DICHAS.swap(ahora, core::sync::atomic::Ordering::AcqRel) != ahora {
        let r = cajas_a_sesiones(amiga, linux);
        println!("  [centro] memoria de las cajas a sesiones: Amiga {} MB, tope Linux {} MB (0: automático): {}", amiga, linux, r);
    }
}

/// Todo es una caja, tarea 2: el tope de la caja Linux en `Desktop/boxes`, en MB, o 0 (automático).
fn tope_linux(cajas: &Ajuste) -> u32 {
    cajas.memorias.iter().find(|c| c.0 == Caja::Linux).map_or(0, |c| c.1)
}

/// Rama `cuentas-2`: una cuenta en la lista de Cuentas: su nombre, si está borrada y sus grupos.
struct FilaCuenta {
    nombre: String,
    borrada: bool,
    grupos: Vec<String>,
}

/// Rama `cuentas-2`: las cuentas de `State:Accounts/` (que leen todos), como filas en llano y por nombre. Sin poder
/// leerlas, una fila que lo dice.
fn cuentas() -> (Vec<String>, Vec<FilaCuenta>) {
    use dashos::cuentas as cu;
    use dashos::protocolo::archivos as a;
    let Some(ses) = Sesion::abrir() else { return (alloc::vec![String::from(tr(105, "The accounts cannot be read"))], Vec::new()) };
    let mut leer = |f: &str| -> Vec<u8> {
        let camino = alloc::format!("{}/{}", cu::CAJON, f);
        let (e, _, leidos, _, _) = ses.pedir_bytes(a::LEER_NOMBRE, 1, 0, cu::MAX_FICHERO as u64, camino.as_bytes());
        if e == a::BIEN { ses.ventana()[..leidos as usize].to_vec() } else { Vec::new() }
    };
    let (u, g) = (leer(cu::USUARIOS), leer(cu::GRUPOS));
    let (c, ..) = cu::Cuentas::leer(&u, &g);
    let mut lineas = Vec::new();
    let mut filas = Vec::new();
    for x in c.todas() {
        let grupos: Vec<String> = c.grupos().filter(|gr| gr.miembros().contains(&x.uid)).map(|gr| String::from(gr.nombre.as_str())).collect();
        let quien = if x.completo.as_str().is_empty() || x.completo.as_str() == x.nombre.as_str() {
            String::from(x.nombre.as_str())
        } else {
            alloc::format!("{} ({})", x.completo.as_str(), x.nombre.as_str())
        };
        let mut linea = alloc::format!("{} · {}", quien, trf(106, "number {}", &[&x.uid]));
        if !grupos.is_empty() {
            linea.push_str(" · ");
            linea.push_str(&grupos.join(", "));
        }
        if let cu::Estado::Retirada(desde) = x.estado {
            // La fecha, sin la hora (`fecha` la da en UTC, "aaaa-mm-dd hh:mm").
            let hasta = fecha((desde + cu::PLAZO_RETIRADA_S).saturating_mul(1_000_000_000));
            linea.push_str(" · ");
            linea.push_str(&trf(107, "deleted: can be restored until {}", &[&hasta.split(' ').next().unwrap_or("?")]));
        }
        lineas.push(linea);
        filas.push(FilaCuenta { nombre: String::from(x.nombre.as_str()), borrada: !x.activa(), grupos });
    }
    if lineas.is_empty() {
        lineas.push(String::from(tr(105, "The accounts cannot be read")));
    }
    (lineas, filas)
}

/// Donde se ve un momento la memoria con la lista de una tanda (se copia y se quita).
const VA_TANDA: usize = 0x58_0000_0000;

/// Rama `cuentas-2`: una tanda de acciones de cuentas a `sesiones` (como la orden `Usuario`); espera a que el usuario
/// conteste en la ventana del sistema (dos minutos, y un poco más). El estado y cuántas se hicieron; `i32::MIN` si
/// `sesiones` no contesta.
fn tanda_de_cuentas(lista: &str) -> (i32, u32) {
    let mem = dashos::memoria_crear(lista.len().max(1));
    if (mem as i32) <= 0 {
        return (i32::MIN, 0);
    }
    if dashos::memoria_proyectar(mem, VA_TANDA, true) != 0 {
        dashos::cerrar(mem);
        return (i32::MIN, 0);
    }
    // SAFETY: recién proyectada aquí con al menos `lista.len()` bytes; se quita en la línea siguiente.
    unsafe { core::slice::from_raw_parts_mut(VA_TANDA as *mut u8, lista.len()) }.copy_from_slice(lista.as_bytes());
    dashos::memoria_quitar(VA_TANDA);
    let (lectura, suyo) = dashos::canal_crear();
    let mut m = [0u8; 8];
    m[0..4].copy_from_slice(&s::TANDA.to_le_bytes());
    m[4..8].copy_from_slice(&(lista.len() as u32).to_le_bytes());
    let r = if dashos::canal_pedir(SESIONES, &m, &[suyo, mem]) == 0 {
        let mut r = [0u8; 256];
        let (n, _, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut [], 160_000_000);
        dashos::tanda::Resultado::de_bytes(&r[..n.max(0) as usize]).map_or((i32::MIN, 0), |x| (x.estado, x.hechas as u32))
    } else {
        dashos::cerrar(suyo);
        dashos::cerrar(mem);
        (i32::MIN, 0)
    };
    dashos::cerrar(lectura);
    r
}

/// Rama `cuentas-2`: cambiar la contraseña de la persona de delante (`CLAVE_PROPIA`); la pide la ventana del sistema.
fn mi_contrasena() -> i32 {
    let mut m = [0u8; 8];
    m[0..4].copy_from_slice(&s::CLAVE_PROPIA.to_le_bytes());
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 4];
    let n = if dashos::canal_pedir(SESIONES, &m, &[suyo]) == 0 { dashos::canal_leer_plazo(lectura, &mut r, &mut [], 160_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    if n == 4 { i32::from_le_bytes(r) } else { i32::MIN }
}

/// Lo que se dice tras una acción de Cuentas, en llano.
fn resultado_cuentas(e: i32) -> String {
    match e {
        0 => String::from(tr(108, "Done")),
        s::PROTEGIDO => String::from(tr(109, "Not done: it was not confirmed in the system window")),
        s::OCUPADO => String::from(tr(110, "Another one is already waiting in the system window")),
        s::NO_EXISTE => String::from(tr(111, "It does not exist")),
        i32::MIN => String::from(tr(112, "sesiones does not answer")),
        e => match dashos::cuentas::Fallo::de_estado(e) {
            Some(f) => String::from(f.texto()),
            None => trf(113, "Not done ({})", &[&e]),
        },
    }
}

/// Rama `cuentas-2`, para las pruebas: lo que hay en Cuentas y dónde queda en la ventana la lista, el campo y cada botón.
fn decir_sitios_cuentas(i: &Interfaz, objs: &[kit::objetos::Obj], lineas: &[String]) {
    let mut sitios = Vec::new();
    for (o, nombre) in objs.iter().zip(["lista", "campo", "nueva", "grupo", "mi contraseña", "borrar"]) {
        if let Some(r) = i.sitios.get(o) {
            sitios.push(alloc::format!("{} ({}, {})", nombre, r.x + r.w / 2, if nombre == "lista" { r.y } else { r.y + r.h / 2 }));
        }
    }
    println!("  [centro] Cuentas: {}", lineas.join("; "));
    println!("  [centro] Cuentas, sitios: {}", sitios.join(" "));
}

/// El estado y cuántos problemas.
fn comprobar_disco() -> (i32, u64) {
    let accion = b"comprobar";
    let mut p = [0u8; 12 + 9];
    p[0..4].copy_from_slice(&s::ADMINISTRAR.to_le_bytes());
    p[4..8].copy_from_slice(&(accion.len() as u32).to_le_bytes());
    p[12..].copy_from_slice(accion);
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 12];
    // Hasta que el usuario conteste y se compruebe: 30 s.
    let n = if dashos::canal_pedir(SESIONES, &p, &[suyo]) == 0 { dashos::canal_leer_plazo(lectura, &mut r, &mut [], 30_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    if n != 12 {
        return (i32::MIN, 0);
    }
    (i32::from_le_bytes(r[0..4].try_into().unwrap()), u64::from_le_bytes(r[4..12].try_into().unwrap()))
}

/// Donde se proyecta la ventana de la sesión con `archivos` (la de Wayland va en `VA`).
const VA_ARCHIVOS: usize = 0x50_0000_0000;
/// Rama `fondos`: los ajustes del fondo de escritorio en texto (los escriben la herramienta de fondos y la orden `Wallpaper`).
const FICHERO_FONDO_ENV: &str = "Desktop/wallpaper";
/// S26: el aspecto de los programas de las cajas (el texto de `wayland::aspecto`). S44, parte 2: en `ENV:` (en uso) y
/// `ENVARC:` (guardado), como los demás ajustes en texto.
const FICHERO_CAJAS: &str = "Desktop/boxes";
/// S44, parte 2: el `Home:` de verdad (el volumen cifrado de quien entra), que `sesiones` le da al centro al entrar.
/// Antes de entrar nadie no está: lo que se mira ahí sale vacío.
const RAIZ_HOME: u32 = dashos::protocolo::sesiones::RAIZ_HOME as u32;
/// S37: el tema de iconos elegido, `Desktop/icons` de `ENV:` y `ENVARC:` (`kit::iconos::freedesktop`).
const FICHERO_ICONOS: &str = kit::iconos::freedesktop::FICHERO_ELECCION;

/// Una sesión con el servicio de archivos, con su ventana proyectada (se quita al soltarla).
struct Sesion {
    lectura: u32,
}

impl Sesion {
    fn abrir() -> Option<Sesion> {
        use dashos::protocolo::archivos as a;
        let (lectura, suyo) = dashos::canal_crear();
        let mut cab = [0u8; a::CABECERA];
        cab[0..4].copy_from_slice(&a::SESION.to_le_bytes());
        let mut r = [0u8; 32];
        let mut ll = [0u32; 1];
        let (n, k, _) = if dashos::canal_pedir(ARCHIVOS, &cab, &[suyo]) == 0 {
            dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 2_000_000)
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

    /// Una orden: (estado, asa, a, b, c) de la respuesta.
    fn pedir(&self, orden: u32, asa: u32, x: u64, y: u64, nombre: &str) -> (i32, u32, u64, u64, u64) {
        self.pedir_bytes(orden, asa, x, y, &nombre.as_bytes()[..nombre.len().min(96)])
    }

    /// Lo mismo, con el nombre en bytes y de hasta 224 (los caminos de los ficheros de idioma).
    fn pedir_bytes(&self, orden: u32, asa: u32, x: u64, y: u64, nombre: &[u8]) -> (i32, u32, u64, u64, u64) {
        let mut p = [0u8; 256];
        let n = nombre.len().min(224);
        p[0..4].copy_from_slice(&orden.to_le_bytes());
        p[4..8].copy_from_slice(&asa.to_le_bytes());
        p[8..16].copy_from_slice(&x.to_le_bytes());
        p[16..24].copy_from_slice(&y.to_le_bytes());
        p[24..28].copy_from_slice(&(n as u32).to_le_bytes());
        p[32..32 + n].copy_from_slice(&nombre[..n]);
        let mut r = [0u8; 32];
        if dashos::canal_pedir(ARCHIVOS, &p[..32 + n], &[]) != 0 || dashos::canal_leer_plazo(self.lectura, &mut r, &mut [], 2_000_000).0 != 32 {
            return (-1, 0, 0, 0, 0);
        }
        let u64_en = |i: usize| u64::from_le_bytes(r[i..i + 8].try_into().unwrap());
        (i32::from_le_bytes(r[0..4].try_into().unwrap()), u32::from_le_bytes(r[4..8].try_into().unwrap()), u64_en(8), u64_en(16), u64_en(24))
    }

    fn ventana(&self) -> &'static mut [u8] {
        unsafe { core::slice::from_raw_parts_mut(VA_ARCHIVOS as *mut u8, dashos::protocolo::archivos::VENTANA) }
    }
}

impl Drop for Sesion {
    fn drop(&mut self) {
        dashos::memoria_quitar(VA_ARCHIVOS);
        dashos::cerrar(self.lectura);
    }
}

/// La sesión con `archivos`, para `dashos::asignaciones` (leer los ficheros de idioma por la tabla de nombres).
struct PorSesion<'a>(&'a Sesion);

impl dashos::asignaciones::Fs for PorSesion<'_> {
    fn pedir(&mut self, orden: u32, asa: u32, x: u64, y: u64, nombre: &[u8]) -> dashos::asignaciones::Resp {
        let (e, asa, a, b, c) = self.0.pedir_bytes(orden, asa, x, y, nombre);
        dashos::asignaciones::Resp { e, asa, a, b, c }
    }

    fn ventana(&self) -> &[u8] {
        self.0.ventana()
    }
}

/// Idiomas (paso 4): lee el idioma del usuario (`locale.prefs`) y pone el catálogo del kit y el del centro. Sin tabla
/// de nombres o sin servicio de archivos no se hace nada: todo sigue en castellano.
///
/// `antes` es lo que se leyó la vez anterior: el centro vive toda la sesión, así que antes de abrir su ventana mira si
/// el `locale.prefs` cambió (`ha_cambiado`: el servicio de archivos no avisa de los cambios), y solo entonces lo lee
/// todo otra vez. Así un cambio de idioma se ve al reabrir Ajustes.
fn poner_idioma(antes: Option<idiomas::Idiomas>) -> Option<idiomas::Idiomas> {
    let Some(tabla) = dashos::asignaciones::pedir_tabla(SESIONES) else { return antes };
    let Some(ses) = Sesion::abrir() else { return antes };
    let mut fs = PorSesion(&ses);
    if let Some(i) = antes {
        if !i.ha_cambiado(&mut idiomas::PorAsignaciones { fs: &mut fs, tabla: &tabla }) {
            return Some(i);
        }
    }
    Some(idiomas::arrancar(&mut fs, &tabla, &TEXTOS, CATALOGO))
}

/// C3: los colores del fondo: la semilla y sus dos esquemas (claro y oscuro, diez colores cada uno, en el orden de
/// `Tema::colores`), calculados una vez.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DelFondo {
    semilla: u32,
    esquemas: [u32; kit::tema::ESQUEMAS],
}

/// Lo más largo del nombre de un tema de cursores instalado (el de su cajón en `Icons/`).
const MAX_TEMA_CURSOR: usize = 48;
/// Los temas de cursores que se ofrecen, como mucho.
const MAX_TEMAS_CURSOR: usize = 16;
/// Lo más que se lee de un fichero de cursor (los animados con muchos tamaños rondan unos pocos MB).
const MAX_FICHERO_CURSOR: usize = 4 << 20;
/// Donde se ve un momento la memoria del paquete de cursores, mientras se llena.
const VA_CURSORES: usize = 0x5a_0000_0000;
/// Cómo se dice cada estilo de cursor en `Desktop/appearance` (`cursor`), y cada tamaño (`cursor-size`).
const ID_ESTILOS_CURSOR: [&str; 3] = ["amiga", "theme", "installed"];
const ID_TAMANOS_CURSOR: [&str; 3] = ["normal", "large", "huge"];

/// El cursor de Ajustes > Apariencia (lo pidió el usuario, 2026-12-09): el estilo (0, Amiga, el rojo; 1, del tema, con
/// el acento; 2, un tema Xcursor instalado en `Icons/`, con el nombre de su cajón) y el tamaño (0, normal; 1, grande;
/// 2, muy grande). El nombre va en un arreglo para que la apariencia siga siendo `Copy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cursor {
    estilo: u8,
    tamano: u8,
    tema: [u8; MAX_TEMA_CURSOR],
    largo: u8,
}

impl Cursor {
    const DE_SERIE: Cursor = Cursor { estilo: 0, tamano: 0, tema: [0; MAX_TEMA_CURSOR], largo: 0 };

    /// Uno de los estilos propios (0 o 1), sin tema.
    fn propio(estilo: u8, tamano: u8) -> Cursor {
        Cursor { estilo: estilo.min(1), tamano: tamano.min(2), ..Cursor::DE_SERIE }
    }

    /// El tema instalado `nombre`, o nada si el nombre no vale (largo, o con algo que no va en un camino).
    fn instalado(nombre: &str, tamano: u8) -> Option<Cursor> {
        if nombre.is_empty() || nombre.len() > MAX_TEMA_CURSOR || !kit::iconos::freedesktop::nombre_seguro(nombre) || nombre.contains('|') {
            return None;
        }
        let mut tema = [0u8; MAX_TEMA_CURSOR];
        tema[..nombre.len()].copy_from_slice(nombre.as_bytes());
        Some(Cursor { estilo: 2, tamano: tamano.min(2), tema, largo: nombre.len() as u8 })
    }

    fn tema(&self) -> &str {
        core::str::from_utf8(&self.tema[..self.largo as usize]).unwrap_or("")
    }

    /// Para el registro.
    fn nombre(&self) -> String {
        let estilo = match self.estilo {
            0 => String::from("Amiga"),
            1 => String::from("del tema"),
            _ => alloc::format!("instalado {}", self.tema()),
        };
        alloc::format!("{}, {}", estilo, ID_TAMANOS_CURSOR[self.tamano.min(2) as usize])
    }
}

/// La apariencia: modo, color (uno de `COLORES` o `DEL_FONDO`), los colores del fondo (los últimos calculados) y el
/// cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Apariencia {
    oscuro: bool,
    color: usize,
    fondo: Option<DelFondo>,
    cursor: Cursor,
}

impl Apariencia {
    /// La de serie (S26, como en Material You y DMS): claro, con la paleta del fondo. Hasta que se sabe el color del
    /// fondo (o si no hay fondo), el violeta de referencia.
    const DE_SERIE: Apariencia = Apariencia { oscuro: false, color: DEL_FONDO, fondo: None, cursor: Cursor::DE_SERIE };

    /// El color que va al compositor: el de la tabla, o la semilla del fondo (sin ella, el de serie).
    fn semilla(&self) -> u32 {
        match self.fondo {
            Some(f) if self.color == DEL_FONDO => f.semilla,
            _ if self.color == DEL_FONDO => COLORES[0].1,
            _ => COLORES[self.color.min(COLORES.len() - 1)].1,
        }
    }

    fn nombre(&self) -> &'static str {
        match (self.color, self.fondo) {
            (DEL_FONDO, Some(_)) => "Del fondo",
            (DEL_FONDO, None) => "Paleta del fondo (sin calcular)",
            (k, _) => COLORES[k].0,
        }
    }

    fn modo(&self) -> &'static str {
        if self.oscuro { "oscuro" } else { "claro" }
    }

    /// El tema de la ventana del propio centro (con los esquemas del fondo ya hechos, sin calcular).
    fn tema(&self) -> Tema {
        if let (DEL_FONDO, Some(f)) = (self.color, self.fondo) {
            kit::tema::recordar_esquemas(f.semilla, &f.esquemas);
        }
        Tema::del_sistema(self.semilla(), self.oscuro)
    }

    /// Lo que se manda al compositor por el objeto del tema (enlazado con `version`): con el color del fondo, antes sus
    /// esquemas, si los entiende (versión 2); y el tema.
    fn mandar(&self, e: &mut Escritor, version: u32) {
        if let (DEL_FONDO, Some(f), 2..) = (self.color, self.fondo, version) {
            let mut b = [0u8; 4 * kit::tema::ESQUEMAS];
            for (k, c) in f.esquemas.iter().enumerate() {
                b[4 * k..4 * k + 4].copy_from_slice(&c.to_le_bytes());
            }
            e.empezar(TEMA_OBJ, dashos_tema_v1::req::ESQUEMA).uint(f.semilla).array(&b).fin();
        }
        e.empezar(TEMA_OBJ, dashos_tema_v1::req::PONER).uint(self.semilla()).uint(self.oscuro as u32).fin();
    }

    /// Lo mismo que lee `leer_apariencia`, para comparar al releer.
    fn guardable(&self) -> (bool, usize, u32, Cursor) {
        (self.oscuro, self.color, if self.color == DEL_FONDO { self.semilla() } else { 0 }, self.cursor)
    }
}

/// Un color de 6 cifras hexadecimales, opaco.
fn hex6(t: &str) -> Option<u32> {
    (t.len() == 6).then(|| u32::from_str_radix(t, 16).ok()).flatten().map(|c| 0xff00_0000 | c)
}

/// Ajustes en texto (`docs/bitacoras/ajustes-texto.md`): la apariencia es `Desktop/appearance` de `ENV:` (en uso)
/// y de `ENVARC:` (guardada), en el formato de `kit::idioma::texto`: `modo` (claro u oscuro), `acento` (un color de
/// `COLORES`, o `fondo`) y, con la paleta del fondo, `semilla` y `esquemas` (los colores calculados, para no
/// calcularlos otra vez; se pueden borrar). La misma que escribe la orden `Ajuste`. Antes de entrar nadie no hay `ENV:`:
/// vale la de fábrica (`SYS:Prefs/Env-Archive`, por `ENVARC:`) y lo que se elija queda en uso sin guardarse.
const FICHERO_TEMA: &str = "Desktop/appearance";
const CABECERA_TEMA: &str = "The theme (Settings > Appearance; the commands `Setting theme` and `Setting accent`). This file rules.\nmode: light or dark. accent: violet, blue, green, orange, mono, sapphire, amber, eight-colors, terminal or wallpaper (the palette of the desktop wallpaper).\nseed and schemes: the wallpaper colors, worked out by the control center; they can be deleted.\ncursor: amiga (no line), theme or installed (with cursor-theme, its drawer in Icons/). cursor-size: normal (no line), large or huge.";

/// El fichero de ajustes `fichero` de `ENV:` o, si no está, de `ENVARC:`. `Err` con el porqué ("no hay" si en ninguno).
fn leer_ajuste(fichero: &str) -> Result<Vec<u8>, String> {
    leer_ajuste_de(fichero, &["ENV", "ENVARC"])
}

/// Si el ajuste está en `ENV:` (el que el usuario puso en marcha), y no solo en `ENVARC:` o de fábrica. Si no se sabe
/// (sin servicio o sin tabla), `true`: quien pregunta se queda con lo que había.
fn ajuste_en_env(fichero: &str) -> bool {
    !matches!(leer_ajuste_de(fichero, &["ENV"]).as_deref().map_err(String::as_str), Err("no hay"))
}

/// S27, oleada 6: el nombre de la zona horaria de `Prefs/timezone` del disco del sistema (la primera línea, como la lee la
/// barra), o nada si no hay, no se lee o no parece un nombre de zona.
fn zona_del_sistema() -> String {
    use dashos::protocolo::archivos as a;
    let Some(ses) = Sesion::abrir() else { return String::new() };
    let (e, _, leidos, _, _) = ses.pedir_bytes(a::LEER_NOMBRE, 1, 0, 64, b"Prefs/timezone");
    if e != a::BIEN {
        return String::new();
    }
    let v = &ses.ventana()[..(leidos as usize).min(64)];
    let linea = core::str::from_utf8(v).ok().and_then(|t| t.lines().next()).map(str::trim).unwrap_or("");
    if linea.len() <= 32 && linea.bytes().all(|c| c.is_ascii_graphic()) { String::from(linea) } else { String::new() }
}

/// `leer_ajuste` mirando solo en las asignaciones de `capas`, en su orden.
fn leer_ajuste_de(fichero: &str, capas: &[&str]) -> Result<Vec<u8>, String> {
    use dashos::protocolo::archivos as a;
    let ses = Sesion::abrir().ok_or_else(|| String::from("sin servicio de archivos"))?;
    let Some(tabla) = dashos::asignaciones::pedir_tabla(SESIONES) else {
        // Sin tabla de nombres (al arrancar, `sesiones` aún no contesta): la de fábrica, por la raíz 1 (el disco).
        let (e, _, leidos, _, total) = ses.pedir_bytes(a::LEER_NOMBRE, 1, 0, kit::idioma::texto::MAX_FICHERO as u64, alloc::format!("Prefs/Env-Archive/{}", fichero).as_bytes());
        return match e {
            a::BIEN if leidos == total => Ok(ses.ventana()[..leidos as usize].to_vec()),
            a::BIEN => Err("demasiado grande".into()),
            a::NO_EXISTE => Err("no hay".into()),
            e => Err(alloc::format!("la de fábrica no se deja leer ({})", e)),
        };
    };
    let mut fs = PorSesion(&ses);
    let mut l = idiomas::PorAsignaciones { fs: &mut fs, tabla: &tabla };
    for asignacion in capas {
        let camino = alloc::format!("{}:{}", asignacion, fichero);
        match idiomas::Lector::leer(&mut l, &camino, kit::idioma::texto::MAX_FICHERO) {
            Ok((b, _)) => return Ok(b),
            Err(idiomas::Falta::NoExiste) => {}
            Err(idiomas::Falta::Otra(e)) => return Err(alloc::format!("{} no se deja leer ({})", camino, e)),
        }
    }
    Err("no hay".into())
}

/// La apariencia de su texto. `Err` con el porqué.
fn apariencia_de_texto(bytes: &[u8]) -> Result<Apariencia, String> {
    let x = kit::idioma::texto::Ajustes::leer(bytes).map_err(|_| String::from("no es texto"))?;
    let (modo, acento) = (x.valor("mode"), x.valor("accent"));
    if modo.is_none() && acento.is_none() {
        // Vacío o solo comentarios (también a medio escribir: el aviso siguiente trae lo demás): como si no estuviera.
        return Err("no hay".into());
    }
    let oscuro = match modo.unwrap_or("light") {
        "light" => false,
        "dark" => true,
        otro => return Err(alloc::format!("mode {:?} no es light ni dark", otro)),
    };
    // El cursor: lo que no se entienda, como si no estuviera (el tema sigue valiendo).
    let tamano = x.valor("cursor-size").and_then(|t| ID_TAMANOS_CURSOR.iter().position(|c| c.eq_ignore_ascii_case(t))).unwrap_or(0) as u8;
    let cursor = match x.valor("cursor").and_then(|t| ID_ESTILOS_CURSOR.iter().position(|c| c.eq_ignore_ascii_case(t))) {
        Some(2) => x.valor("cursor-theme").and_then(|t| Cursor::instalado(t, tamano)).unwrap_or(Cursor::propio(0, tamano)),
        Some(k) => Cursor::propio(k as u8, tamano),
        None => Cursor::propio(0, tamano),
    };
    let acento = acento.unwrap_or("wallpaper");
    if acento != "wallpaper" {
        let color = ID_COLORES.iter().position(|c| c.eq_ignore_ascii_case(acento)).ok_or_else(|| alloc::format!("accent {:?} no es ninguno", acento))?;
        return Ok(Apariencia { oscuro, color, fondo: None, cursor });
    }
    // La paleta del fondo, con lo calculado si está entero (si no, se calcula al usarla).
    let fondo = x.valor("seed").and_then(hex6).map(|semilla| {
        let resto: Option<Vec<u32>> = x.valor("schemes").unwrap_or("").split_whitespace().map(hex6).collect();
        let esquemas = match resto.and_then(|v| <[u32; kit::tema::ESQUEMAS]>::try_from(v).ok()) {
            Some(e) => e,
            None => kit::tema::esquemas(semilla),
        };
        DelFondo { semilla, esquemas }
    });
    Ok(Apariencia { oscuro, color: DEL_FONDO, fondo, cursor })
}

/// La apariencia en uso (`ENV:`) o, sin ella, la guardada o la de fábrica. `Err` con el porqué ("no hay").
fn leer_apariencia() -> Result<Apariencia, String> {
    apariencia_de_texto(&leer_ajuste(FICHERO_TEMA)?)
}

/// El texto de la apariencia, sobre el que había (`antes`, si es texto: sus comentarios y lo demás se quedan).
fn texto_de_apariencia(ap: &Apariencia, antes: Option<&[u8]>) -> Vec<u8> {
    use kit::idioma::texto::Ajustes;
    let mut x = antes.and_then(|b| Ajustes::leer(b).ok()).unwrap_or_else(|| {
        let mut x = Ajustes::nuevo();
        x.comentar(CABECERA_TEMA);
        x
    });
    let _ = x.poner("mode", if ap.oscuro { "dark" } else { "light" });
    match (ap.color, ap.fondo) {
        (DEL_FONDO, f) => {
            let _ = x.poner("accent", "wallpaper");
            match f {
                Some(f) => {
                    let _ = x.poner("seed", &alloc::format!("{:06x}", f.semilla & 0xff_ffff));
                    let colores: Vec<String> = f.esquemas.iter().map(|c| alloc::format!("{:06x}", c & 0xff_ffff)).collect();
                    let _ = x.poner("schemes", &colores.join(" "));
                }
                None => {
                    x.quitar("seed");
                    x.quitar("schemes");
                }
            }
        }
        (k, _) => {
            let _ = x.poner("accent", ID_COLORES[k.min(ID_COLORES.len() - 1)]);
            x.quitar("seed");
            x.quitar("schemes");
        }
    }
    // El cursor, solo si no es el de serie (así el fichero de siempre no cambia).
    match ap.cursor.estilo {
        0 => {
            x.quitar("cursor");
        }
        k => {
            let _ = x.poner("cursor", ID_ESTILOS_CURSOR[k.min(2) as usize]);
        }
    }
    if ap.cursor.estilo == 2 {
        let _ = x.poner("cursor-theme", ap.cursor.tema());
    } else {
        x.quitar("cursor-theme");
    }
    match ap.cursor.tamano {
        0 => {
            x.quitar("cursor-size");
        }
        k => {
            let _ = x.poner("cursor-size", ID_TAMANOS_CURSOR[k.min(2) as usize]);
        }
    }
    x.texto().into_bytes()
}

/// Escribe `bytes` en `ENV:<fichero>` (lo crea, con su cajón, si no está). Los bytes, o el porqué ("sin sesión" si no
/// hay `ENV:`: antes de entrar nadie).
fn escribir_env(fichero: &str, bytes: &[u8]) -> Result<usize, String> {
    use dashos::asignaciones as asig;
    use dashos::protocolo::archivos as a;
    let tabla = asig::pedir_tabla(SESIONES).ok_or_else(|| String::from("sin tabla de nombres"))?;
    let ses = Sesion::abrir().ok_or_else(|| String::from("sin servicio de archivos"))?;
    if bytes.len() > ses.ventana().len() {
        return Err("demasiado grande".into());
    }
    let mut fs = PorSesion(&ses);
    let camino = alloc::format!("ENV:{}", fichero);
    // Sin `ENV:` (antes de entrar nadie, o tras salir) no hay dónde.
    if asig::mirar(&mut fs, &tabla, b"ENV:").is_err() {
        return Err("sin sesión".into());
    }
    let malo = |e: i32| alloc::format!("{} ({})", camino, e);
    // Los cajones de delante.
    if let Some((cajones, _)) = fichero.rsplit_once('/') {
        let mut c = String::from("ENV:");
        for (k, parte) in cajones.split('/').enumerate() {
            if k > 0 {
                c.push('/');
            }
            c.push_str(parte);
            match asig::abrir(&mut fs, &tabla, c.as_bytes()) {
                Ok((r, _)) => {
                    ses.pedir(a::CERRAR, r.asa, 0, 0, "");
                }
                Err(a::NO_EXISTE) => {
                    let (r, _) = asig::crear(&mut fs, &tabla, c.as_bytes(), a::CAJON).map_err(malo)?;
                    ses.pedir(a::CERRAR, r.asa, 0, 0, "");
                }
                Err(e) => return Err(malo(e)),
            }
        }
    }
    let asa = match asig::abrir(&mut fs, &tabla, camino.as_bytes()) {
        Ok((r, _)) => {
            let (e, ..) = ses.pedir(a::TAMANO, r.asa, 0, 0, "");
            if e != a::BIEN {
                ses.pedir(a::CERRAR, r.asa, 0, 0, "");
                return Err(malo(e));
            }
            r.asa
        }
        Err(a::NO_EXISTE) => asig::crear(&mut fs, &tabla, camino.as_bytes(), a::FICHERO).map_err(malo)?.0.asa,
        Err(e) => return Err(malo(e)),
    };
    ses.ventana()[..bytes.len()].copy_from_slice(bytes);
    let (e, _, escritos, _, _) = ses.pedir(a::ESCRIBIR, asa, 0, bytes.len() as u64, "");
    ses.pedir(a::CERRAR, asa, 0, 0, "");
    if e != a::BIEN || escritos as usize != bytes.len() {
        return Err(malo(if e != a::BIEN { e } else { a::LLENO }));
    }
    Ok(bytes.len())
}

/// S10, "Dónde van los menús de un programa" (`docs/bitacoras/menus.md`): el ajuste de todo el sistema es
/// `Desktop/menus` de `ENV:` (en uso) y `ENVARC:` (guardado), clave `place`: `window` (de serie, una fila en cada
/// ventana) o `bar` (los del programa activo en la barra de arriba, como en el Amiga). El centro lo aplica en marcha:
/// se lo dice al compositor, que lo reparte a todos los programas y a la barra. La misma clave que escribe la orden
/// `Ajuste menus`.
const FICHERO_MENUS: &str = "Desktop/menus";
const CABECERA_MENUS: &str = "Where the menus of the programs go (Settings > Desktop; the command `Setting menus`). This file rules.\nplace: window (a row in each window) or bar (those of the active program in the top bar, as on the Amiga).";
const SITIO_DENTRO: u32 = 0;
const SITIO_BARRA: u32 = 1;
/// El sitio de los menús que tiene el compositor ahora (lo último que se le puso).
static MENUS_EN_USO: AtomicU32 = AtomicU32::new(SITIO_DENTRO);

/// El sitio de los menús de `ENV:` (o el guardado, o el de fábrica). `Err` con el porqué ("no hay" si no está).
fn leer_sitio_menus() -> Result<u32, String> {
    let bytes = leer_ajuste(FICHERO_MENUS)?;
    let x = kit::idioma::texto::Ajustes::leer(&bytes).map_err(|_| String::from("no es texto"))?;
    match x.valor("place") {
        None => Err("no hay".into()),
        Some(v) if v.eq_ignore_ascii_case("window") => Ok(SITIO_DENTRO),
        Some(v) if v.eq_ignore_ascii_case("bar") => Ok(SITIO_BARRA),
        Some(v) => Err(alloc::format!("place {:?} no es window ni bar", v)),
    }
}

/// El objeto de `dashos_menus_v1` (en la conexión de un momento y en la de la ventana).
const MENUS_OBJ: u32 = 45;

/// Rama `centro-vivo`: la conexión de la ventana de Ajustes abierta, para poner en el compositor lo que llega por el
/// canal mientras tanto (el compositor lleva una conexión por proceso: otra de un momento se le mezclaría con esta).
struct ConVentana<'a> {
    c: &'a mut Cliente,
    /// La versión del tema enlazada en `TEMA_OBJ`, o `None` si no se enlazó.
    tema: Option<u32>,
    /// El global de `dashos_menus_v1`, y si ya se enlazó en `MENUS_OBJ`.
    menus: Option<u32>,
    menus_enlazado: &'a mut bool,
}

/// Dice al compositor dónde van los menús: por la conexión de la ventana, si está abierta (sin esperar: lo hace en su
/// orden), o con una de un momento. 0 si lo hizo; -1 si no.
fn poner_menus_en_compositor(sitio: u32, via: &mut Option<ConVentana>) -> i32 {
    const SYNC: u32 = 44;
    if let Some(v) = via.as_mut() {
        let Some(gm) = v.menus else { return -1 };
        let mut e = Escritor::new();
        if !*v.menus_enlazado {
            e.empezar(REGISTRO, wl_registry::req::BIND).uint(gm).texto(Some("dashos_menus_v1")).uint(1).uint(MENUS_OBJ).fin();
            *v.menus_enlazado = true;
        }
        e.empezar(MENUS_OBJ, wayland::tablas::dashos_menus_v1::req::PONER_SITIO).uint(sitio).fin();
        v.c.mandar(&e);
        MENUS_EN_USO.store(sitio, Ordering::Relaxed);
        return 0;
    }
    let mut conexion = None;
    for _ in 0..20 {
        if let Some(mut c) = Cliente::conectar() {
            if let Some(g) = c.globales() {
                conexion = Some((c, g));
                break;
            }
            adios_al_compositor();
        }
        dashos::dormir_us(50_000);
    }
    let Some((mut c, globales)) = conexion else { return -1 };
    let Some(gm) = globales.iter().find(|g| g.1 == "dashos_menus_v1").map(|g| g.0) else {
        adios_al_compositor();
        return -1;
    };
    let mut e = Escritor::new();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gm).texto(Some("dashos_menus_v1")).uint(1).uint(MENUS_OBJ).fin();
    e.empezar(MENUS_OBJ, wayland::tablas::dashos_menus_v1::req::PONER_SITIO).uint(sitio).fin();
    e.empezar(1, wl_display::req::SYNC).uint(SYNC).fin();
    c.mandar(&e);
    while let Some((o, orden, _)) = c.evento() {
        if o == SYNC && orden == wayland::tablas::wl_callback::ev::DONE {
            adios_al_compositor();
            MENUS_EN_USO.store(sitio, Ordering::Relaxed);
            return 0;
        }
    }
    adios_al_compositor();
    -1
}

/// Ajustes > Escritorio: el otro sitio para los menús, en `ENV:` (sobre lo que había), guardado en `ENVARC:` y puesto
/// en el compositor. Lo que pasó, para la consola.
fn cambiar_sitio_menus(via: &mut Option<ConVentana>) -> String {
    use kit::idioma::texto::Ajustes;
    let nuevo = if MENUS_EN_USO.load(Ordering::Relaxed) == SITIO_BARRA { SITIO_DENTRO } else { SITIO_BARRA };
    let antes = leer_ajuste(FICHERO_MENUS).ok();
    let mut x = antes.as_deref().and_then(|b| Ajustes::leer(b).ok()).unwrap_or_else(|| {
        let mut x = Ajustes::nuevo();
        x.comentar(CABECERA_MENUS);
        x
    });
    let _ = x.poner("place", if nuevo == SITIO_BARRA { "bar" } else { "window" });
    let usado = escribir_env(FICHERO_MENUS, x.texto().as_bytes());
    let guardado = if usado.is_ok() { guardar_en_envarc(FICHERO_MENUS) } else { -1 };
    let puesto = poner_menus_en_compositor(nuevo, via);
    alloc::format!(
        "en ENV: {}; guardado: {}; en el compositor: {}",
        match usado {
            Ok(n) => alloc::format!("{} bytes", n),
            Err(e) => e,
        },
        guardado,
        if puesto == 0 { "sí" } else { "no" }
    )
}

/// Los menús de `ENV:`, si son otros que los que tiene el compositor (lo llaman el arranque y los avisos de cambio).
/// Sin ajuste (o tras salir de la sesión), los de serie: dentro.
fn aplicar_sitio_menus(de_donde: &str, via: &mut Option<ConVentana>) {
    let sitio = match leer_sitio_menus() {
        Ok(s) => s,
        Err(porque) if porque == "no hay" => SITIO_DENTRO,
        Err(porque) => {
            println!("  [centro] {}: {}; los menús se quedan donde están", FICHERO_MENUS, porque);
            return;
        }
    };
    if sitio != MENUS_EN_USO.load(Ordering::Relaxed) {
        let puesto = poner_menus_en_compositor(sitio, via);
        println!("  [centro] menús en marcha: {}, de {}; en el compositor: {}", if sitio == SITIO_BARRA { "en la barra" } else { "dentro de las ventanas" }, de_donde, if puesto == 0 { "sí" } else { "no" });
    }
}

/// Usar: la apariencia en `ENV:` (sobre lo que había allí). Los bytes, o el porqué.
fn usar_apariencia(ap: &Apariencia) -> Result<usize, String> {
    let antes = leer_ajuste(FICHERO_TEMA).ok();
    escribir_env(FICHERO_TEMA, &texto_de_apariencia(ap, antes.as_deref()))
}

/// Guardar: que `sesiones` copie `ENV:<fichero>` al `ENVARC:` del usuario (el centro no tiene su `Home:`). El estado.
fn guardar_en_envarc(fichero: &str) -> i32 {
    let (lectura, suyo) = dashos::canal_crear();
    let mut m = [0u8; 8 + 128];
    let n = fichero.len().min(128);
    m[0..4].copy_from_slice(&s::GUARDAR_ENV.to_le_bytes());
    m[4..8].copy_from_slice(&(n as u32).to_le_bytes());
    m[8..8 + n].copy_from_slice(&fichero.as_bytes()[..n]);
    let mut r = [0u8; 4];
    let leido = if dashos::canal_pedir(SESIONES, &m[..8 + n], &[suyo]) == 0 {
        dashos::canal_leer_plazo(lectura, &mut r, &mut [], 5_000_000).0
    } else {
        dashos::cerrar(suyo);
        -1
    };
    dashos::cerrar(lectura);
    if leido == 4 { i32::from_le_bytes(r) } else { -1 }
}

// ---------------------------------------------------------------------------------------------------------------
// Las barras del escritorio (`docs/bitacoras/dms-barra.md`): `ENV:Desktop/bar`, el modelo de DMS. La barra no ve
// `ENV:` (es del sistema y `ENV:` está en el `RAM:` de quien entra): se suscribe aquí con una memoria suya y una copia
// de la puerta de su timbre; el centro le escribe el texto en la memoria y toca el timbre cada vez que cambia (por la
// ventana de Ajustes, por la orden `Ajuste` o `ImportarDMS`, o a mano: lo dicen los avisos de cambio de `ENV:`).

const FICHERO_BARRA: &str = barra_config::FICHERO;
/// Dónde ve el centro la memoria de la barra.
const VA_BARRA: usize = 0x46_0000_0000;
/// Lo más que se escribe (el resto de la memoria de la barra; la cabecera son 16 bytes).
const MAX_BARRA: usize = kit::idioma::texto::MAX_FICHERO;
/// La puerta del timbre de la barra (0, nadie suscrito) y la última vez escrita.
static PUERTA_BARRA: AtomicU32 = AtomicU32::new(0);
static VEZ_BARRA: AtomicU32 = AtomicU32::new(0);
/// Una firma de lo último que se le dio (para no tocar el timbre si no cambió).
static FIRMA_BARRA: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(u64::MAX);

/// La barra se suscribe: su memoria (para escribir) y su puerta. La de antes, si había, se suelta.
fn suscribir_barra(memoria: u32, puerta: u32) -> bool {
    let vieja = PUERTA_BARRA.swap(0, Ordering::Relaxed);
    if vieja != 0 {
        dashos::cerrar(vieja);
        dashos::memoria_quitar(VA_BARRA);
    }
    let tam = dashos::memoria_tamano(memoria);
    if tam < (16 + MAX_BARRA) as i64 || dashos::memoria_proyectar(memoria, VA_BARRA, true) != 0 {
        dashos::cerrar(memoria);
        dashos::cerrar(puerta);
        return false;
    }
    dashos::cerrar(memoria);
    PUERTA_BARRA.store(puerta, Ordering::Relaxed);
    FIRMA_BARRA.store(u64::MAX, Ordering::Relaxed);
    true
}

fn firma(b: &[u8]) -> u64 {
    // FNV-1a: solo para saber si cambió.
    b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100_0000_01b3))
}

/// Algo que se dio a la barra o al panel no cupo en su cola: se les da otra vez en cuanto se pueda (`dar_lo_que_queda`). El centro
/// no los espera: ellos sí esperan al centro, y se quedarían los dos parados.
static QUEDA_POR_DAR: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// Cada cuánto se vuelve a dar lo que no cupo.
const DAR_OTRA_VEZ_US: u64 = 500_000;

/// Manda `m` a la puerta de la barra o del panel. Si no cabe, queda por dar.
fn dar_por(puerta: u32, m: &[u8]) -> i64 {
    let e = dashos::canal_escribir(puerta, m, &[]);
    if e == dashos::E_LIMITE {
        QUEDA_POR_DAR.store(true, Ordering::Relaxed);
    }
    e
}

/// Vuelve a dar a la barra y al panel lo que hay, si algo no cupo.
fn dar_lo_que_queda(dados: &mut (Option<avisos_ajustes::Ajustes>, Option<cc_rejilla::Rejilla>)) {
    if QUEDA_POR_DAR.swap(false, Ordering::Relaxed) {
        *dados = (None, None);
        aplicar_avisos_y_cc(dados);
        barra_al_dia("lo que quedó por dar");
    }
}

/// Da a la barra `texto` (vacío: lo de serie) si es otro que lo último que se le dio: lo escribe en su memoria (la vez,
/// impar mientras escribe) y toca su timbre. Lo que pasó, para la consola (`None` si no había que hacer nada).
fn dar_a_la_barra(texto: &[u8]) -> Option<&'static str> {
    use core::sync::atomic::{fence, Ordering as O};
    let puerta = PUERTA_BARRA.load(O::Relaxed);
    if puerta == 0 {
        return None;
    }
    let texto = &texto[..texto.len().min(MAX_BARRA)];
    if FIRMA_BARRA.swap(firma(texto), O::Relaxed) == firma(texto) {
        return None;
    }
    let p = VA_BARRA as *mut u8;
    let poner32 = |o: usize, v: u32| unsafe { core::ptr::write_volatile(p.add(o) as *mut [u8; 4], v.to_le_bytes()) };
    let vez = VEZ_BARRA.load(O::Relaxed);
    // La memoria es de la barra, proyectada para escribir en `suscribir_barra`; la cabecera va por delante.
    poner32(0, u32::from_le_bytes(*b"BARR"));
    poner32(4, vez | 1);
    fence(O::Release);
    for (i, &x) in texto.iter().enumerate() {
        unsafe { core::ptr::write_volatile(p.add(16 + i), x) };
    }
    poner32(8, texto.len() as u32);
    fence(O::Release);
    let nueva = (vez | 1).wrapping_add(1).max(2);
    poner32(4, nueva);
    VEZ_BARRA.store(nueva, O::Relaxed);
    let e = dashos::canal_escribir(puerta, b"barra", &[]);
    if e == dashos::E_LIMITE {
        // Su cola, llena: ya está en su memoria, y el timbre se toca luego.
        FIRMA_BARRA.store(u64::MAX, O::Relaxed);
        QUEDA_POR_DAR.store(true, O::Relaxed);
        return Some("la barra está ocupada: se le da luego");
    }
    if e != 0 {
        // La barra se fue: ya no se le escribe.
        PUERTA_BARRA.store(0, O::Relaxed);
        dashos::cerrar(puerta);
        dashos::memoria_quitar(VA_BARRA);
        return Some("la barra ya no escucha");
    }
    Some("dado a la barra")
}

/// Ajustes > Barra: hay cambios en `ENV:` sin Guardar ni Usar (al cerrar se guardan, como en DMS).
static BARRA_PENDIENTE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// La configuración de un texto (vacío, lo de serie).
fn config_barra(texto: &[u8]) -> barra_config::Config {
    if texto.is_empty() { barra_config::Config::de_serie() } else { barra_config::Config::leer(texto).0 }
}

/// Las filas de la lista de barras: nombre, posición y monitores.
fn filas_barras(c: &barra_config::Config) -> Vec<String> {
    c.barras
        .iter()
        .map(|b| {
            let mon = match &b.monitores {
                barra_config::Monitores::Todos => String::from(tr(1064, "all monitors")),
                barra_config::Monitores::Estos(m) => m.join(", "),
            };
            let n = b.zonas.iter().flatten().filter(|w| w.se_ve()).count();
            let apagada = if b.activa { String::new() } else { alloc::format!(" ({})", tr(1083, "switched off")) };
            alloc::format!("{} · {} · {} · {}{}", b.nombre, b.posicion.nombre(), mon, trf(1066, "{} widgets", &[&n]), apagada)
        })
        .collect()
}

/// Usar: la configuración en `ENV:` (sobre lo que había, sus comentarios se quedan) y a la barra, que cambia ya. Antes
/// de entrar nadie no hay `ENV:`: solo a la barra (en uso, sin guardarse). Lo que pasó, para la consola.
fn usar_barra(c: &barra_config::Config) -> String {
    let antes = leer_ajuste(FICHERO_BARRA).ok();
    let texto = match c.escribir(antes.as_deref()) {
        Ok(t) => t,
        Err(porque) => return alloc::format!("no se escribe: {}", porque),
    };
    let en_env = match escribir_env(FICHERO_BARRA, &texto) {
        Ok(n) => alloc::format!("en ENV: ({} bytes)", n),
        Err(porque) => alloc::format!("en ENV: no ({})", porque),
    };
    let dado = dar_a_la_barra(&texto).unwrap_or("la barra ya lo tenía");
    alloc::format!("{}; {}", en_env, dado)
}

/// Lo que hay ahora en `ENV:Desktop/bar` (o lo guardado o lo de fábrica), para la barra: vacío si no hay.
fn texto_barra() -> Vec<u8> {
    match leer_ajuste(FICHERO_BARRA) {
        Ok(b) => b,
        Err(porque) => {
            if porque != "no hay" {
                println!("  [centro] {}: {}; la barra se queda con lo de serie", FICHERO_BARRA, porque);
            }
            Vec::new()
        }
    }
}

/// Da a la barra lo que haya ahora, si cambió. S51: con los fijados del dock detrás, los favoritos de su menú por
/// secciones (la barra no lee el `ENV:` de la sesión).
fn barra_al_dia(de_donde: &str) {
    let mut texto = texto_barra();
    let fijados = leer_ajuste(dock_ajustes::FICHERO_DOCK).ok().and_then(|b| kit::idioma::texto::Ajustes::leer(&b).ok().and_then(|x| x.valor("pinned").map(String::from)));
    if let Some(f) = fijados
        && !f.contains('\n')
    {
        if !texto.is_empty() && !texto.ends_with(b"\n") {
            texto.push(b'\n');
        }
        texto.extend_from_slice(alloc::format!("favorites = {}\n", f).as_bytes());
    }
    if let Some(q) = dar_a_la_barra(&texto) {
        println!("  [centro] barras ({} bytes, de {}): {}", texto.len(), de_donde, q);
    }
}

/// C3: una petición al fondo de escritorio (por la llave 4), con una llave para la respuesta: (estado, semilla, ancho,
/// alto, milisegundos) y el nombre del que se ve (tras "semilla"). Leer una imagen grande en QEMU tarda: hasta 30 s.
/// S50, fase 2: lo que trae un tema fijo además de sus colores: si es oscuro y su fondo (en `SYS:Wallpapers`; con `|`, el
/// del modo claro y el del oscuro).
fn tema_completo(color: u32) -> Option<(bool, &'static str)> {
    match color | 0xff00_0000 {
        c if c == kit::tema::ZAFIRO => Some((false, "zafiro.png")),
        c if c == kit::tema::AMBAR => Some((false, "ambar.png")),
        c if c == kit::tema::OCHO => Some((false, "ocho-colores.png|ocho-colores-noche.png")),
        c if c == kit::tema::TERMINAL => Some((true, "terminal.png")),
        _ => None,
    }
}

fn al_fondo(pedido: &str) -> (i32, u32, u32, u32, u32, String) {
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 20 + 64];
    let n = if dashos::canal_pedir(FONDO, pedido.as_bytes(), &[suyo]) == 0 {
        dashos::canal_leer_plazo(lectura, &mut r, &mut [], 30_000_000).0
    } else {
        -1
    };
    dashos::cerrar(lectura);
    if n < 20 {
        return (-1, 0, 0, 0, 0, String::new());
    }
    let u = |i: usize| u32::from_le_bytes(r[i..i + 4].try_into().unwrap());
    let nombre = core::str::from_utf8(&r[20..n as usize]).unwrap_or("");
    (u(0) as i32, u(4), u(8), u(12), u(16), String::from(nombre))
}

/// Rama `centro-vivo`: al entrar alguien, que `fondo` ponga el fondo guardado ("guardado": lo lee de
/// `ENV:Desktop/wallpaper`; si ya es el que se ve, no lo vuelve a pintar). `fondo` arranca antes que el servicio de archivos y entonces no puede
/// leerlo; al salir `ENV:`, la sesión y el disco ya están. La semilla del que se ve, si se ve alguno.
fn fondo_al_entrar() -> Option<u32> {
    let (estado, semilla, w, h, ms, nombre) = al_fondo("guardado");
    if estado == 0 {
        println!("  [centro] al entrar, el fondo guardado: {} en pantalla ({} × {}, {} ms), semilla {:06x}", nombre, w, h, ms, semilla & 0xff_ffff);
        Some(semilla)
    } else {
        println!("  [centro] al entrar, el fondo guardado no se pone ({}); se queda lo que había", estado);
        None
    }
}

/// C3: los fondos que hay (los PNG de `Home:Wallpapers` y de `SYS:Wallpapers`, como mucho 16), por orden y sin repetir: un
/// nombre de los dos es el de `Home:`, como lo busca el fondo. Antes de entrar nadie no hay `Home:`: los del sistema.
fn fondos() -> Vec<String> {
    let mut l = fondos_de(RAIZ_HOME);
    for n in fondos_de(1) {
        if l.len() < 16 && !l.contains(&n) {
            l.push(n);
        }
    }
    l.sort();
    l
}

/// Los PNG de `Wallpapers` de la raíz `raiz` (como mucho 16).
fn fondos_de(raiz: u32) -> Vec<String> {
    use dashos::protocolo::archivos as a;
    let mut l = Vec::new();
    let Some(ses) = Sesion::abrir() else { return l };
    let (e, asa, _, _, _) = ses.pedir(a::BUSCAR, raiz, 0, 0, "Wallpapers");
    if e != a::BIEN {
        return l;
    }
    let mut desde = 0u64;
    'pag: while l.len() < 16 {
        let (e, _, cuantas, siguiente, usados) = ses.pedir(a::LISTAR, asa, desde, 0, "");
        if e != a::BIEN || cuantas == 0 {
            break;
        }
        let v = ses.ventana();
        let mut p = 0usize;
        for _ in 0..cuantas {
            // Tamaño, fecha, modo, tipo, largo del nombre, bits, largo del comentario, un 0; el nombre y el comentario.
            if p + 24 > (usados as usize).min(v.len()) {
                break 'pag;
            }
            let (tipo, ln, lc) = (v[p + 18], v[p + 19] as usize, v[p + 22] as usize);
            let nombre = v.get(p + 24..p + 24 + ln).and_then(|b| core::str::from_utf8(b).ok()).unwrap_or("");
            if tipo == a::FICHERO && nombre.to_lowercase().ends_with(".png") && !nombre.contains('|') && l.len() < 16 {
                l.push(String::from(nombre));
            }
            p = (p + 24 + ln + lc).next_multiple_of(8);
        }
        if siguiente == u64::MAX {
            break;
        }
        desde = siguiente;
    }
    ses.pedir(a::CERRAR, asa, 0, 0, "");
    l
}

/// C3: saca los colores del fondo que se ve: pide su semilla al fondo y, si cambió, calcula los esquemas (una vez).
/// `semilla`: la que ya se sabe (al poner otro fondo, la da su respuesta). `Err` con el porqué si no hay fondo.
fn colores_del_fondo(ap: &mut Apariencia, semilla: Option<u32>) -> Result<(), String> {
    let semilla = match semilla {
        Some(s) => s,
        None => {
            let (estado, s, ..) = al_fondo("semilla");
            if estado != 0 {
                return Err(alloc::format!("no hay fondo en pantalla ({})", estado));
            }
            s
        }
    };
    // Una imagen sin ningún color que valga (gris): el de serie.
    let semilla = if semilla == 0 {
        println!("  [centro] el fondo no tiene color: el de serie");
        COLORES[0].1
    } else {
        semilla | 0xff00_0000
    };
    if ap.fondo.is_some_and(|f| f.semilla == semilla) {
        println!("  [centro] colores del fondo: semilla {:06x}, ya calculados", semilla & 0xff_ffff);
        return Ok(());
    }
    let t0 = dashos::ahora_us();
    let esquemas = kit::tema::esquemas(semilla);
    println!("  [centro] colores del fondo: semilla {:06x}, esquemas claro y oscuro en {} ms", semilla & 0xff_ffff, (dashos::ahora_us() - t0) / 1000);
    ap.fondo = Some(DelFondo { semilla, esquemas });
    Ok(())
}

/// S26: el aspecto de los programas de las cajas, de `ENV:Desktop/boxes` (o `ENVARC:`, o lo de fábrica). `Err` con
/// el porqué si no hay o no se entiende (y entonces, el de serie: todo como DashOS).
fn leer_cajas() -> Result<Ajuste, String> {
    let bytes = leer_ajuste(FICHERO_CAJAS)?;
    if bytes.len() > aspecto::MAX_TEXTO {
        return Err("demasiado largo".into());
    }
    Ajuste::entender(&bytes).map_err(|_| String::from("no se entiende"))
}

/// S44, parte 2: el ajuste de las cajas, en `ENV:` y guardado en `ENVARC:` (por `sesiones`). Lo que pasó, para la
/// consola: antes de entrar nadie no hay `ENV:`, y se queda en uso sin guardarse (como la apariencia).
fn guardar_cajas(cajas: &Ajuste) -> String {
    match escribir_env(FICHERO_CAJAS, cajas.escribir().as_bytes()) {
        Ok(n) => {
            let guardado = guardar_en_envarc(FICHERO_CAJAS);
            let releido = leer_cajas().as_ref() == Ok(cajas);
            alloc::format!("guardado: {} ({} bytes); releído: {}", guardado, n, if releido { "sí" } else { "no" })
        }
        Err(porque) if porque == "sin sesión" => String::from("en uso (sin sesión: no se guarda)"),
        Err(porque) => alloc::format!("no se guarda ({})", porque),
    }
}


/// Las filas de la lista de Apariencia: los fondos de `Wallpapers/`, con una marca en el que se ve (C3), los temas de iconos y
/// la herramienta de fondos. El modo, el color, el aspecto de las cajas, su escala y su memoria van en controles (lo
/// pidió el usuario el 2026-12-01): cada uno hace lo de su fila de antes, que sigue numerada igual (`FILA_*`); las de la
/// lista van desde `FILAS_FIJAS`. También los nombres de los fondos.
/// S57: pide el selector de fondos a `wallpapers` (lo abre al ver la petición en `ENV:Desktop/wallpaper-request`).
fn pedir_selector_fondos() -> Result<usize, String> {
    let texto = alloc::format!("# What asks the wallpaper programs for something (written and read, never saved).\nrequest = selector {}\n", dashos::ahora_us());
    escribir_env("Desktop/wallpaper-request", texto.as_bytes())
}

fn apariencia(_ap: &Apariencia, _cajas: &Ajuste) -> (Vec<String>, Vec<String>) {
    let marca = |si: bool| if si { alloc::format!(" · {}", tr(32, "selected")) } else { String::new() };
    let mut l: Vec<String> = Vec::new();
    let lista = fondos();
    let (estado, _, _, _, _, visto) = al_fondo("semilla");
    for f in &lista {
        let en_pantalla = if estado == 0 && *f == visto { alloc::format!(" · {}", tr(42, "on screen")) } else { String::new() };
        l.push(alloc::format!("{}{}", trf(43, "Wallpaper: {}", &[f]), en_pantalla));
    }
    // S37: el estilo de los iconos de DashOS (A tonal, B volumen, C biselado), que cambia con cada Intro.
    let actual = leer_ajuste(FICHERO_ICONOS).ok();
    let estilo = actual.as_deref().map_or(Default::default(), kit::iconos::freedesktop::estilo_de);
    l.push(trf(1067, "Icon style: {}", &[&estilo.nombre()]));
    // S37: los iconos de los ficheros, si el usuario ha instalado algún tema de Linux en `Home:Icons/` (si no, no hay
    // nada que elegir y no sale): los de DashOS o uno de ellos.
    let temas = temas_iconos();
    // Rama `fondos`: la herramienta de fondos (al final, para no mover las filas de antes).
    let herramienta = String::from(tr(240, "Desktop wallpapers: open the wallpaper tool…"));
    if !temas.is_empty() {
        let elegido = actual.as_deref().and_then(kit::iconos::freedesktop::eleccion_de);
        l.push(alloc::format!("{}{}", tr(1068, "Icons: the DashOS ones"), marca(elegido.is_none())));
        for (cajon, nombre) in &temas {
            l.push(alloc::format!("{}{}", trf(1069, "Icons: {}", &[nombre]), marca(elegido.as_deref() == Some(cajon.as_str()))));
        }
    }
    l.push(herramienta);
    // S57: y el selector de fondos (Amiga+W), la última.
    l.push(String::from(tr(1011, "Desktop wallpapers: open the selector (Amiga+W)…")));
    (l, lista)
}

/// S37: los temas de iconos de Linux que hay en `Icons/` (los cajones con un `index.theme` que se lee y no está
/// oculto, como mucho 16), por orden: su cajón y el nombre que dice.
fn temas_iconos() -> Vec<(String, String)> {
    use dashos::protocolo::archivos as a;
    use kit::iconos::freedesktop as fd;
    let mut l = Vec::new();
    let Some(ses) = Sesion::abrir() else { return l };
    let (e, asa, _, _, _) = ses.pedir(a::BUSCAR, RAIZ_HOME, 0, 0, fd::CAJON_TEMAS);
    if e != a::BIEN {
        return l;
    }
    let mut cajones = Vec::new();
    let mut desde = 0u64;
    'pag: while cajones.len() < 16 {
        let (e, _, cuantas, siguiente, usados) = ses.pedir(a::LISTAR, asa, desde, 0, "");
        if e != a::BIEN || cuantas == 0 {
            break;
        }
        let v = ses.ventana();
        let mut p = 0usize;
        for _ in 0..cuantas {
            if p + 24 > (usados as usize).min(v.len()) {
                break 'pag;
            }
            let (tipo, ln, lc) = (v[p + 18], v[p + 19] as usize, v[p + 22] as usize);
            let nombre = v.get(p + 24..p + 24 + ln).and_then(|b| core::str::from_utf8(b).ok()).unwrap_or("");
            if tipo == a::CAJON && fd::nombre_seguro(nombre) && !nombre.contains('|') && cajones.len() < 16 {
                cajones.push(String::from(nombre));
            }
            p = (p + 24 + ln + lc).next_multiple_of(8);
        }
        if siguiente == u64::MAX {
            break;
        }
        desde = siguiente;
    }
    ses.pedir(a::CERRAR, asa, 0, 0, "");
    for c in cajones {
        let (e, asa, tam, _, _) = ses.pedir(a::BUSCAR, RAIZ_HOME, 0, 0, &alloc::format!("{}/{}/index.theme", fd::CAJON_TEMAS, c));
        if e != a::BIEN {
            continue;
        }
        let max = (ses.ventana().len() as u64).min(fd::MAX_INDEX as u64);
        let (e, _, leidos, _, _) = ses.pedir(a::LEER, asa, 0, tam.min(max), "");
        ses.pedir(a::CERRAR, asa, 0, 0, "");
        if e != a::BIEN || tam > max {
            continue;
        }
        if let Ok(t) = fd::leer_index(&c, &ses.ventana()[..leidos.min(max) as usize]) {
            if !t.oculto {
                l.push((c, t.nombre.replace('|', " ")));
            }
        }
    }
    l.sort();
    l
}

/// Los cajones de `camino` en la raíz `raiz` con un nombre que vale (como mucho `max`).
fn cajones_de(ses: &Sesion, raiz: u32, camino: &str, max: usize) -> Vec<String> {
    use dashos::protocolo::archivos as a;
    let mut cajones = Vec::new();
    let (e, asa, _, _, _) = ses.pedir(a::BUSCAR, raiz, 0, 0, camino);
    if e != a::BIEN {
        return cajones;
    }
    let mut desde = 0u64;
    'pag: while cajones.len() < max {
        let (e, _, cuantas, siguiente, usados) = ses.pedir(a::LISTAR, asa, desde, 0, "");
        if e != a::BIEN || cuantas == 0 {
            break;
        }
        let v = ses.ventana();
        let mut p = 0usize;
        for _ in 0..cuantas {
            if p + 24 > (usados as usize).min(v.len()) {
                break 'pag;
            }
            let (tipo, ln, lc) = (v[p + 18], v[p + 19] as usize, v[p + 22] as usize);
            let nombre = v.get(p + 24..p + 24 + ln).and_then(|b| core::str::from_utf8(b).ok()).unwrap_or("");
            if tipo == a::CAJON && kit::iconos::freedesktop::nombre_seguro(nombre) && !nombre.contains('|') && cajones.len() < max {
                cajones.push(String::from(nombre));
            }
            p = (p + 24 + ln + lc).next_multiple_of(8);
        }
        if siguiente == u64::MAX {
            break;
        }
        desde = siguiente;
    }
    ses.pedir(a::CERRAR, asa, 0, 0, "");
    cajones
}

/// Las raíces donde se buscan los temas de cursores, por orden: `Home:Icons` y `SYS:Icons` (si está).
const RAICES_CURSORES: [u32; 2] = [RAIZ_HOME, 1];

/// Los temas de cursores instalados (lo pidió el usuario, 2026-12-09): los cajones de `Home:Icons` y `SYS:Icons` con un
/// cajón `cursors` dentro, sin repetir y por orden, como mucho `MAX_TEMAS_CURSOR`.
fn temas_cursores() -> Vec<String> {
    use dashos::protocolo::archivos as a;
    use kit::iconos::freedesktop as fd;
    let mut l: Vec<String> = Vec::new();
    let Some(ses) = Sesion::abrir() else { return l };
    for raiz in RAICES_CURSORES {
        for c in cajones_de(&ses, raiz, fd::CAJON_TEMAS, 64) {
            if l.len() >= MAX_TEMAS_CURSOR || c.len() > MAX_TEMA_CURSOR || l.contains(&c) {
                continue;
            }
            let (e, asa, _, _, _) = ses.pedir(a::BUSCAR, raiz, 0, 0, &alloc::format!("{}/{}/cursors", fd::CAJON_TEMAS, c));
            if e == a::BIEN {
                ses.pedir(a::CERRAR, asa, 0, 0, "");
                l.push(c);
            }
        }
    }
    l.sort();
    l
}

/// Un fichero entero de la raíz `raiz`, por trozos de la ventana, si mide como mucho `tope`.
fn leer_entero(ses: &Sesion, raiz: u32, camino: &str, tope: usize) -> Option<Vec<u8>> {
    use dashos::protocolo::archivos as a;
    let ventana = ses.ventana().len();
    let mut bytes: Vec<u8> = Vec::new();
    loop {
        let (e, _, leidos, _, total) = ses.pedir_bytes(a::LEER_NOMBRE, raiz, bytes.len() as u64, ventana as u64, camino.as_bytes());
        if e != a::BIEN || total > tope as u64 {
            return None;
        }
        let falta = (total as usize).saturating_sub(bytes.len());
        let leidos = (leidos as usize).min(ventana).min(falta);
        bytes.extend_from_slice(&ses.ventana()[..leidos]);
        if leidos == falta {
            return Some(bytes);
        }
        if leidos == 0 {
            return None;
        }
    }
}

/// El paquete de cursores del tema instalado `tema` (`wayland::cursores::escribir_paquete`): por cada forma, el primer
/// fichero de sus nombres de Xcursor que esté en `Icons/<tema>/cursors/` (de `Home:` o, si no, de `SYS:`) y empiece
/// como un Xcursor. Los nombres iguales o los ficheros iguales van una vez. Cuántas formas tiene; sin ninguna, nada.
fn paquete_de_cursores(tema: &str) -> Option<(Vec<u8>, usize)> {
    use kit::iconos::freedesktop as fd;
    use wayland::cursores as wc;
    let ses = Sesion::abrir()?;
    let mut formas: Vec<(u32, usize)> = Vec::new();
    let mut ficheros: Vec<Vec<u8>> = Vec::new();
    // Cada nombre ya leído y su fichero.
    let mut vistos: Vec<(&str, usize)> = Vec::new();
    let mut total = 0usize;
    for f in 1..=wc::forma::MAX {
        'nombres: for &n in wc::nombres_xcursor(f) {
            if let Some(&(_, k)) = vistos.iter().find(|x| x.0 == n) {
                formas.push((f, k));
                break;
            }
            for raiz in RAICES_CURSORES {
                let camino = alloc::format!("{}/{}/cursors/{}", fd::CAJON_TEMAS, tema, n);
                let Some(d) = leer_entero(&ses, raiz, &camino, MAX_FICHERO_CURSOR) else { continue };
                if !d.starts_with(b"Xcur") {
                    continue;
                }
                let k = match ficheros.iter().position(|x| *x == d) {
                    Some(k) => k,
                    // Ya no cabe: esta forma, del estilo Amiga.
                    None if total + d.len() + 4096 > wc::MAX_PAQUETE => break 'nombres,
                    None => {
                        total += d.len();
                        ficheros.push(d);
                        ficheros.len() - 1
                    }
                };
                vistos.push((n, k));
                formas.push((f, k));
                break 'nombres;
            }
        }
    }
    (!formas.is_empty()).then(|| (wc::escribir_paquete(&formas, &ficheros), formas.len()))
}

/// Lo del cursor que va al compositor por el objeto del tema (enlazado en `version`; desde la 9): el estilo propio y el
/// tamaño o, con un tema instalado, su paquete en una memoria. Si el tema no se deja leer, el Amiga. Lo hecho, para el
/// registro (nada si el compositor no sabe de cursores).
fn mandar_cursor(e: &mut Escritor, version: u32, c: &Cursor) -> Option<String> {
    if version < 9 {
        return None;
    }
    if c.estilo == 2 {
        match paquete_de_cursores(c.tema()) {
            Some((p, formas)) => {
                let mem = dashos::memoria_crear(p.len());
                if (mem as i32) > 0 && dashos::memoria_proyectar(mem, VA_CURSORES, true) == 0 {
                    // SAFETY: recién proyectada aquí con al menos `p.len()` bytes; se quita en la línea siguiente.
                    unsafe { core::slice::from_raw_parts_mut(VA_CURSORES as *mut u8, p.len()) }.copy_from_slice(&p);
                    dashos::memoria_quitar(VA_CURSORES);
                    e.empezar(TEMA_OBJ, dashos_tema_v1::req::CURSORES_INSTALADOS).uint(c.tamano as u32).llave(mem).uint(p.len() as u32).fin();
                    return Some(alloc::format!("{} ({} formas, {} bytes)", c.nombre(), formas, p.len()));
                }
                if (mem as i32) > 0 {
                    dashos::cerrar(mem);
                }
            }
            None => {}
        }
        e.empezar(TEMA_OBJ, dashos_tema_v1::req::CURSORES).uint(0).uint(c.tamano as u32).fin();
        return Some(alloc::format!("{}: no se lee; el Amiga", c.nombre()));
    }
    e.empezar(TEMA_OBJ, dashos_tema_v1::req::CURSORES).uint(c.estilo as u32).uint(c.tamano as u32).fin();
    Some(c.nombre())
}

/// Lo que se sabe de una pantalla (de su `wl_output`): su objeto, nombre, sitio, ancho, alto, frecuencia en mHz y
/// escala.
#[derive(Default, Clone)]
struct Pantalla {
    objeto: u32,
    nombre: String,
    x: i32,
    y: i32,
    ancho: i32,
    alto: i32,
    mhz: i32,
    escala: i32,
}

/// Lo de "Pantallas". Con una, su nombre y tamaño, su frecuencia y su escala. Con varias (multimonitor), una línea por
/// pantalla, de izquierda a derecha, con dónde está dicho en palabras (a la izquierda, en medio, a la derecha), y
/// después la frecuencia y la escala (las de todas, si son iguales).
fn pantallas(ps: &[Pantalla]) -> Vec<String> {
    let mut ps: Vec<&Pantalla> = ps.iter().filter(|p| p.ancho > 0).collect();
    if ps.is_empty() {
        return alloc::vec![String::from(tr(44, "The compositor has not reported any display"))];
    }
    ps.sort_by_key(|p| (p.x, p.y));
    // En milésimas de hercio: "60 Hz", o con dos decimales si los tiene ("59.95 Hz"; antes "60,000 Hz", que en inglés se
    // leía sesenta mil).
    let hz = |mhz: i32| {
        let cent = (mhz + 5) / 10;
        if cent % 100 == 0 { alloc::format!("{} Hz", cent / 100) } else { alloc::format!("{}{}{:02} Hz", cent / 100, kit::textos::decimal(), cent % 100) }
    };
    let mut l: Vec<String> = if ps.len() == 1 {
        alloc::vec![trf(45, "Display {}: {} × {}", &[&ps[0].nombre, &ps[0].ancho, &ps[0].alto])]
    } else {
        let n = ps.len();
        let sitio = |k: usize| if k == 0 { tr(46, "on the left") } else if k + 1 == n { tr(47, "on the right") } else { tr(48, "in the middle") };
        ps.iter().enumerate().map(|(k, p)| trf(49, "Display {}: {} × {}, {}", &[&p.nombre, &p.ancho, &p.alto, &sitio(k)])).collect()
    };
    if ps.iter().all(|p| p.mhz == ps[0].mhz) {
        l.push(trf(50, "Refresh rate: {}", &[&hz(ps[0].mhz)]));
    } else {
        l.push(trf(51, "Refresh rates: {}", &[&ps.iter().map(|p| hz(p.mhz)).collect::<Vec<_>>().join(", ")]));
    }
    if ps.iter().all(|p| p.escala == ps[0].escala) {
        l.push(trf(52, "Scale: {}", &[&ps[0].escala.max(1)]));
    } else {
        l.push(trf(53, "Scales: {}", &[&ps.iter().map(|p| alloc::format!("{}", p.escala.max(1))).collect::<Vec<_>>().join(", ")]));
    }
    l
}

/// Lo de "Acerca de": una línea por dato.
fn acerca() -> Vec<String> {
    let mut l = Vec::new();
    l.push(trf(54, "DashOS, version {}", &[&env!("CARGO_PKG_VERSION")]));
    let s = dashos::ahora_us() / 1_000_000;
    l.push(trf(55, "Up for {} min {} s", &[&(s / 60), &(s % 60)]));
    let ns = dashos::hora_ns();
    // En la zona del sistema, como la barra y el panel de `fondo`, con su nombre (UTC si no hay o no está en la tabla).
    let z = zona::buscar(&zona_del_sistema()).unwrap_or(&zona::UTC);
    let cuando = alloc::format!("{} ({})", fecha(zona::local_ns(z, ns)), z.nombre);
    l.push(if ns > 0 { trf(56, "Date and time: {}", &[&cuando]) } else { String::from(tr(57, "Date and time: unknown")) });
    // Cuántos procesos: la cabecera de la primera página de `PROCESOS` (cuántos van y cuántos hay).
    let mut p = [0u8; 12];
    p[0..4].copy_from_slice(&s::PROCESOS.to_le_bytes());
    let mut r = [0u8; MAX_DATOS];
    if a_sesiones(&p, &mut r) >= 8 {
        l.push(trf(58, "Running processes: {}", &[&u32::from_le_bytes(r[4..8].try_into().unwrap())]));
    }
    // La memoria: páginas de 4 KB en total y libres, y lo que ocupa el núcleo (los contadores 5, 6 y 7 de la llamada
    // 29, que no dicen nada de otros procesos).
    // También (12 y 13) las páginas del montón del kernel y las que no estaban libres al arrancar (la imagen del kernel,
    // lo del firmware y su pantalla).
    let c = |n: u64| dashos::llamada(29, [n, 0, 0, 0, 0]).0;
    let (total, libres, nucleo, monton, arranque) = (c(5), c(6), c(7), c(12), c(13));
    if total > 0 && libres <= total {
        let mb = |paginas: u64| paginas * 4096 * 10 / (1 << 20);
        let d = |x: u64| alloc::format!("{}{}{}", x / 10, kit::textos::decimal(), x % 10);
        l.push(trf(59, "Memory in use: {} MB of {} MB (kernel, {} MB, and its heap, {} MB; {} MB were already reserved at boot)",
            &[&d(mb(total - libres)), &(mb(total) / 10), &d(nucleo * 10 / (1 << 20)), &d(mb(monton)), &d(mb(arranque))]));
    }
    // Lo que tiene cobrado el grupo de cada proceso que se ve (`MEMORIA`, por páginas): los tres que más, en la ventana;
    // la lista entera, en la consola.
    let mut gasto: Vec<(String, u64)> = Vec::new();
    loop {
        let mut p = [0u8; 12];
        p[0..4].copy_from_slice(&s::MEMORIA.to_le_bytes());
        p[4..12].copy_from_slice(&(gasto.len() as u64).to_le_bytes());
        if a_sesiones(&p, &mut r) < 8 {
            break;
        }
        let van = (u32::from_le_bytes(r[0..4].try_into().unwrap()) as usize).min(s::POR_PAGINA);
        for i in 0..van {
            let e = &r[8 + s::ENTRADA_MEMORIA * i..8 + s::ENTRADA_MEMORIA * (i + 1)];
            let fin = e[..16].iter().position(|&c| c == 0).unwrap_or(16);
            gasto.push((String::from(core::str::from_utf8(&e[..fin]).unwrap_or("?")), u64::from_le_bytes(e[24..32].try_into().unwrap())));
        }
        if van == 0 || gasto.len() >= 256 {
            break;
        }
    }
    gasto.sort_by(|a, b| b.1.cmp(&a.1));
    let mb = |b: u64| { let d = b * 10 / (1 << 20); alloc::format!("{}{}{} MB", d / 10, kit::textos::decimal(), d % 10) };
    if !gasto.is_empty() {
        let tres: Vec<String> = gasto.iter().take(3).map(|(n, b)| alloc::format!("{} {}", kit::textos::nombre_de_programa(n), mb(*b))).collect();
        l.push(trf(60, "Top memory users: {}", &[&tres.join(", ")]));
        let todo: Vec<String> = gasto.iter().map(|(n, b)| alloc::format!("{} {}", n, mb(*b))).collect();
        let suma: u64 = gasto.iter().map(|g| g.1).sum();
        println!("  [centro] memoria por proceso ({} procesos, {} en total): {}", gasto.len(), mb(suma), todo.join("; "));
    }
    l
}

/// Trasfondo: el monitor del sistema a la vista: lo medido, el orden y las filas que se ven (en ese orden).
struct VistaMonitor {
    med: monitor::Medidor,
    orden: usize,
    filas: Vec<monitor::Visto>,
    medido: u64,
    sin_datos: bool,
    /// S6b, rama `cuentas`: el nombre de cada usuario, de `State:Accounts/usuarios` (se lee al abrir el monitor).
    nombres: Vec<(u32, String)>,
}

const ORDENES: [&str; 4] = ["CPU", "memoria", "nombre", "usuario"];

/// El orden `k` de `ORDENES`, como se ve en la cabecera: en el idioma del usuario.
fn nombre_orden(k: usize) -> &'static str {
    match k {
        0 => tr(61, "CPU"),
        1 => tr(62, "memory"),
        2 => tr(63, "name"),
        3 => tr(64, "user"),
        _ => "",
    }
}

/// El nombre de un usuario: el de su cuenta (`nombres`), "sistema" si no es una persona, o su número.
fn usuario(uid: u32, nombres: &[(u32, String)]) -> String {
    match nombres.iter().find(|n| n.0 == uid) {
        Some(n) => n.1.clone(),
        None if uid < s::PRIMERA_PERSONA => String::from(tr(65, "system")),
        None => alloc::format!("{}", uid),
    }
}

/// S6b, rama `cuentas`: los nombres de las cuentas, de `State:Accounts/usuarios` (que leen todos), por la raíz del disco.
/// Sin él, ninguno (salen por su número).
fn nombres_de_cuentas() -> Vec<(u32, String)> {
    use dashos::protocolo::archivos as a;
    let Some(ses) = Sesion::abrir() else { return Vec::new() };
    let camino = alloc::format!("{}/{}", dashos::cuentas::CAJON, dashos::cuentas::USUARIOS);
    let (e, _, leidos, _, _) = ses.pedir_bytes(a::LEER_NOMBRE, 1, 0, dashos::cuentas::MAX_FICHERO as u64, camino.as_bytes());
    if e != a::BIEN {
        return Vec::new();
    }
    let (c, ..) = dashos::cuentas::Cuentas::leer(&ses.ventana()[..leidos as usize], b"");
    c.todas().map(|x| (x.uid, String::from(x.nombre.as_str()))).collect()
}

/// Mide los núcleos (para el reparto) y los procesos (`MONITOR`, todas sus páginas). `false` si `sesiones` no contesta.
fn medir_monitor(v: &mut VistaMonitor) -> bool {
    let presentes = dashos::medir(14, 0).max(0) as u64;
    let ociosos: [Option<u64>; monitor::MAX_NUCLEOS] = core::array::from_fn(|n| {
        let x = dashos::medir(3, n as u64);
        (presentes & (1 << n) != 0 && x >= 0).then_some(x as u64)
    });
    v.med.nucleos(presentes, &ociosos, dashos::ahora_us());
    let mut entradas = Vec::new();
    let mut total = usize::MAX;
    let mut ok = true;
    while entradas.len() < total && entradas.len() < 256 {
        let mut p = [0u8; 8];
        p[0..4].copy_from_slice(&s::MONITOR.to_le_bytes());
        p[4..8].copy_from_slice(&(entradas.len() as u32).to_le_bytes());
        let mut r = [0u8; MAX_DATOS];
        let n = a_sesiones(&p, &mut r);
        match (n > 0).then(|| monitor::leer_pagina(&r[..n as usize])).flatten() {
            Some((t, x)) if !x.is_empty() => {
                total = t;
                entradas.extend(x);
            }
            Some(_) => break,
            None => {
                ok = false;
                break;
            }
        }
    }
    if ok {
        v.med.procesos(entradas, dashos::ahora_us());
    }
    v.sin_datos = !ok;
    v.medido = dashos::ahora_us();
    ordenar(v);
    ok
}

fn ordenar(v: &mut VistaMonitor) {
    let mut f = v.med.vistos.clone();
    match v.orden {
        0 => f.sort_by(|a, b| b.cpu.cmp(&a.cpu).then(b.e.memoria.cmp(&a.e.memoria))),
        1 => f.sort_by(|a, b| b.e.memoria.cmp(&a.e.memoria)),
        2 => f.sort_by(|a, b| a.e.visto().to_lowercase().cmp(&b.e.visto().to_lowercase())),
        _ => f.sort_by(|a, b| a.e.uid.cmp(&b.e.uid).then(b.cpu.cmp(&a.cpu))),
    }
    // Las sumas, siempre al final.
    f.sort_by_key(|x| matches!(x.e.clase, monitor::M_SISTEMA | monitor::M_OTROS));
    v.filas = f;
}

/// Las filas del monitor: la cabecera (Intro cambia el orden) y una por proceso, en columnas separadas por tabuladores.
fn lineas_monitor(v: &VistaMonitor) -> Vec<String> {
    // Cabe en la ventana de siempre (560 de ancho): el usuario y el grupo van con el nombre; CPU y memoria, en columnas.
    let mut l = alloc::vec![trf(66, "By {}\tCPU\tMemory", &[&nombre_orden(v.orden)])];
    if v.sin_datos {
        l.push(String::from(tr(67, "The session service is not responding")));
    }
    for x in &v.filas {
        let nombre = match x.e.pastilla() {
            Some(p) => alloc::format!("{} [{}]", x.e.visto(), p),
            None => x.e.visto(),
        };
        // Los del escritorio se ven, pero no se cierran desde aquí.
        // Usuario y grupo (el grupo solo si no es el propio del usuario) y, si es del escritorio, que no se cierra.
        let quien = match x.e.clase {
            monitor::M_SISTEMA | monitor::M_OTROS => String::new(),
            _ => {
                let u = if x.e.gid == x.e.uid { usuario(x.e.uid, &v.nombres) } else { alloc::format!("{}/{}", usuario(x.e.uid, &v.nombres), x.e.gid) };
                if x.e.escritorio { alloc::format!(" {}", trf(68, "({}, desktop)", &[&u])) } else { alloc::format!(" ({})", u) }
            }
        };
        l.push(alloc::format!("{}{}\t{}\t{}", nombre.replace(['|', '\t'], " "), quien, monitor::por_ciento(x.cpu), monitor::bytes(x.e.memoria)));
    }
    l
}

/// Trasfondo: los ajustes del panel del escritorio (los de serie si no hay o no se entienden).
fn leer_ajustes_monitor() -> monitor::Ajustes {
    match leer_ajuste(FICHERO_MONITOR).map(|b| String::from(core::str::from_utf8(&b).unwrap_or(""))) {
        Ok(t) => monitor::Ajustes::leer(&t).unwrap_or_else(|porque| {
            println!("  [centro] {}: {}; los de serie", FICHERO_MONITOR, porque);
            monitor::Ajustes::DE_SERIE
        }),
        Err(_) => monitor::Ajustes::DE_SERIE,
    }
}

/// S52, parte 4: Ajustes > Ventanas, en `ENV:windows` (y guardado). El compositor lo recibe por
/// `dashos_tema_v1.ventanas`.
const FICHERO_VENTANAS: &str = "windows";
const HUECOS_VENTANAS: [i32; 6] = [16, 8, 4, 0, 24, 32];
/// Los anchos de Super+R (en milésimas, como los dice el compositor) y cómo se dicen.
const ANCHOS_VENTANAS: [(&str, &str); 4] = [
    ("333,500,667", "1/3, 1/2 y 2/3"),
    ("500,1000", "1/2 y entera"),
    ("250,500,750", "1/4, 1/2 y 3/4"),
    ("333,500,667,1000", "1/3, 1/2, 2/3 y entera"),
];

/// Cómo se dicen los anchos `k` de `ANCHOS_VENTANAS`, en el idioma de quien está delante.
fn anchos_visibles(k: usize) -> &'static str {
    match k {
        0 => tr(1189, "1/3, 1/2 and 2/3"),
        1 => tr(1190, "1/2 and full"),
        2 => tr(1191, "1/4, 1/2 and 3/4"),
        _ => tr(1192, "1/3, 1/2, 2/3 and full"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AjVentanas {
    /// Bit n-1: en el espacio n, las nuevas entran en la tira.
    mosaico: u32,
    hueco: i32,
    /// En `ANCHOS_VENTANAS`.
    anchos: usize,
    guias: bool,
}

impl Default for AjVentanas {
    fn default() -> Self {
        AjVentanas { mosaico: 0, hueco: 16, anchos: 0, guias: true }
    }
}

impl AjVentanas {
    /// El texto que entiende el compositor (y el que se guarda).
    fn texto(&self) -> String {
        let espacios: Vec<String> = (1..=9).filter(|n| self.mosaico & (1 << (n - 1)) != 0).map(|n| alloc::format!("{}", n)).collect();
        alloc::format!(
            "tiling = {}\ngap = {}\nwidths = {}\nguides = {}\n",
            espacios.join(","),
            self.hueco,
            ANCHOS_VENTANAS[self.anchos.min(ANCHOS_VENTANAS.len() - 1)].0,
            if self.guias { "yes" } else { "no" }
        )
    }
}

fn leer_ventanas() -> AjVentanas {
    let mut a = AjVentanas::default();
    let Some(b) = leer_ajuste(FICHERO_VENTANAS).ok() else { return a };
    let Ok(x) = kit::idioma::texto::Ajustes::leer(&b) else { return a };
    if let Some(v) = x.valor("tiling") {
        a.mosaico = v.split(',').filter_map(|n| n.trim().parse::<u32>().ok()).filter(|n| (1..=9).contains(n)).fold(0, |m, n| m | 1 << (n - 1));
    }
    if let Some(h) = x.valor("gap").and_then(|v| v.trim().parse::<i32>().ok()).filter(|h| (0..=64).contains(h)) {
        a.hueco = h;
    }
    if let Some(k) = x.valor("widths").and_then(|v| ANCHOS_VENTANAS.iter().position(|w| w.0 == v.trim().replace(' ', ""))) {
        a.anchos = k;
    }
    if let Some(g) = x.valor("guides") {
        a.guias = !matches!(g.trim(), "0" | "no");
    }
    a
}

/// Las filas de Ajustes > Ventanas: con la fila que cambia cada una (`None`, las cabeceras): 1 a 9 los espacios, 10 el
/// hueco, 11 los anchos, 12 las guías.
fn filas_ventanas(a: &AjVentanas) -> Vec<(Option<usize>, String)> {
    let cab = |t: &str| (None, alloc::format!("{}{}", kit::controles::CABECERA_AJUSTES, t));
    let mut v = alloc::vec![cab(tr(988, "New windows, tiled (Super+Alt+T on the workspace)"))];
    for n in 1..=9usize {
        v.push((Some(n), trf(989, "Workspace {}: {}", &[&n, &si_no(a.mosaico & (1 << (n - 1)) != 0)])));
    }
    v.push(cab(tr(990, "The strip")));
    v.push((Some(10), trf(991, "Gap between windows: {}", &[&alloc::format!("{} px", a.hueco)])));
    v.push((Some(11), trf(992, "Super+R widths: {}", &[&anchos_visibles(a.anchos.min(ANCHOS_VENTANAS.len() - 1))])));
    v.push(cab(tr(993, "Dragging")));
    v.push((Some(12), trf(994, "Show where the window will land: {}", &[&si_no(a.guias)])));
    v
}

fn lineas_ventanas(a: &AjVentanas) -> Vec<String> {
    filas_ventanas(a).into_iter().map(|f| f.1).collect()
}

/// Cambia la fila `k` de Ajustes > Ventanas (la opción siguiente), en `ENV:` y guardado. Lo que pasó, para la consola.
fn cambiar_ventanas(a: &mut AjVentanas, k: usize) -> Option<String> {
    let fila = filas_ventanas(a).get(k)?.0?;
    match fila {
        1..=9 => a.mosaico ^= 1 << (fila - 1),
        10 => a.hueco = HUECOS_VENTANAS[(HUECOS_VENTANAS.iter().position(|&h| h == a.hueco).map_or(0, |i| i + 1)) % HUECOS_VENTANAS.len()],
        11 => a.anchos = (a.anchos + 1) % ANCHOS_VENTANAS.len(),
        12 => a.guias = !a.guias,
        _ => return None,
    }
    let antes = leer_ajuste(FICHERO_VENTANAS).ok();
    let mut x = antes.as_deref().and_then(|b| kit::idioma::texto::Ajustes::leer(b).ok()).unwrap_or_else(|| {
        let mut x = kit::idioma::texto::Ajustes::nuevo();
        x.comentar("Settings > Windows (S52): tiling (the workspaces where new windows tile), gap, the widths of Super+R\n(in thousandths) and guides (show where a dragged window will land: yes or no).");
        x
    });
    let texto = a.texto();
    for linea in texto.lines() {
        if let Some((c, v)) = linea.split_once(" = ") {
            let _ = x.poner(c, v);
        }
    }
    let usado = escribir_env(FICHERO_VENTANAS, x.texto().as_bytes());
    let guardado = if usado.is_ok() { guardar_en_envarc(FICHERO_VENTANAS) } else { -1 };
    Some(alloc::format!("{}: en ENV: {}; guardado: {}", FICHERO_VENTANAS, usado.map_or_else(|e| e, |n| alloc::format!("{} bytes", n)), guardado))
}

fn si_no(b: bool) -> &'static str {
    if b { tr(69, "yes") } else { tr(70, "no") }
}

/// S58: Ajustes > Efectos, en `ENV:Desktop/effects` (y guardado), el texto de `wayland::escena::efectos`. El compositor
/// lo recibe por `dashos_tema_v1.efectos` (versión 11).
const FICHERO_EFECTOS: &str = "Desktop/effects";

fn leer_efectos() -> Efectos {
    match leer_ajuste(FICHERO_EFECTOS) {
        Ok(b) => Efectos::de_texto(core::str::from_utf8(&b).unwrap_or("")),
        Err(_) => Efectos::default(),
    }
}

/// Lo que se puede elegir en cada fila de Ajustes > Efectos (cada una, su objetivo y momento): el tipo, su curva y
/// cuánto, y cómo se dice. La primera, la de serie del perfil "Vivo".
fn opciones_efecto(o: Objetivo, m: Momento) -> Vec<(TipoEfecto, Option<Curva>, &'static str)> {
    use TipoEfecto as T;
    match (o, m) {
        (Objetivo::Mosaico, Momento::Desplazar) => alloc::vec![
            (T::Deslizar, Some(Curva::muelle(700, 550)), tr(1013, "slide, with bounce")),
            (T::Deslizar, Some(Curva::muelle(800, 1000)), tr(1014, "slide, smooth")),
            (T::Ninguno, None, tr(135, "none")),
        ],
        (Objetivo::Ventanas, Momento::Mover) => alloc::vec![
            (T::Deslizar, Some(Curva::muelle(800, 600)), tr(1013, "slide, with bounce")),
            (T::Deslizar, Some(Curva::muelle(800, 1000)), tr(1014, "slide, smooth")),
            (T::Ninguno, None, tr(135, "none")),
        ],
        (Objetivo::Ventanas, Momento::Abrir) => alloc::vec![
            (T::Crecer, Some(Curva::bezier(50, 900, 100, 1050)), tr(1015, "grow from the center")),
            (T::Desvanecer, Some(Curva::Lineal), tr(1016, "fade in")),
            (T::Destello, None, tr(1017, "flash around the edges")),
            (T::Ninguno, None, tr(135, "none")),
        ],
        (Objetivo::Ventanas, Momento::Cerrar) => alloc::vec![
            (T::Crecer, Some(Curva::bezier(400, 0, 900, 500)), tr(1018, "shrink and fade out")),
            (T::Desvanecer, Some(Curva::Lineal), tr(1019, "fade out")),
            (T::Destello, None, tr(1017, "flash around the edges")),
            (T::Ninguno, None, tr(135, "none")),
        ],
        (Objetivo::Escritorios, Momento::Cambiar) => alloc::vec![
            (T::DeslizarFundido, Some(Curva::bezier(200, 900, 200, 1000)), tr(1020, "slide and fade")),
            (T::Deslizar, Some(Curva::bezier(200, 900, 200, 1000)), tr(1021, "slide")),
            (T::Desvanecer, Some(Curva::Lineal), tr(1022, "fade")),
            (T::Ninguno, None, tr(135, "none")),
        ],
        (Objetivo::Bordes, Momento::Activa) => alloc::vec![
            (T::Giro, None, tr(1023, "spinning colors")),
            (T::Fijo, None, tr(1024, "solid")),
            (T::Ninguno, None, tr(135, "none")),
        ],
        (Objetivo::Bordes, Momento::Siempre) => alloc::vec![
            (T::Neon, None, tr(1025, "neon")),
            (T::Fijo, None, tr(1024, "solid")),
            (T::Ninguno, None, tr(135, "none")),
        ],
        _ => Vec::new(),
    }
}

/// Las filas de efectos, en su orden, con su etiqueta.
fn filas_de_efectos() -> [(Objetivo, Momento, &'static str); 7] {
    [
        (Objetivo::Mosaico, Momento::Desplazar, tr(1026, "Scrolling the tiling view: {}")),
        (Objetivo::Ventanas, Momento::Mover, tr(1027, "Windows moving in the strip: {}")),
        (Objetivo::Ventanas, Momento::Abrir, tr(1028, "Opening a window: {}")),
        (Objetivo::Ventanas, Momento::Cerrar, tr(1029, "Closing a window: {}")),
        (Objetivo::Escritorios, Momento::Cambiar, tr(1030, "Switching workspaces: {}")),
        (Objetivo::Bordes, Momento::Activa, tr(1031, "Border of the active window: {}")),
        (Objetivo::Bordes, Momento::Siempre, tr(1032, "Border of the box windows: {}")),
    ]
}

/// Cuál de `opciones_efecto` es el efecto `e` (el mismo tipo y, si la opción la tiene, la misma curva; si no, la
/// primera del tipo).
fn opcion_de(e: &efectos::Efecto, opciones: &[(TipoEfecto, Option<Curva>, &'static str)]) -> Option<usize> {
    opciones.iter().position(|o| o.0 == e.tipo && o.1.is_none_or(|c| c == e.curva)).or_else(|| opciones.iter().position(|o| o.0 == e.tipo))
}

fn nombre_perfil(p: Perfil) -> &'static str {
    match p {
        Perfil::Sobrio => tr(1033, "Sober (no bounce, no spinning)"),
        Perfil::Vivo => tr(1034, "Vivid (all four)"),
        Perfil::Ninguno => tr(1035, "None"),
        Perfil::Propio => tr(1036, "Custom"),
    }
}

/// Las filas de Ajustes > Efectos, con lo que cambia cada una (`None`, las cabeceras): 0 el perfil, 1 menos
/// movimiento, 10 y siguientes las de `filas_de_efectos`.
fn filas_efectos(e: &Efectos) -> Vec<(Option<usize>, String)> {
    let cab = |t: &str| (None, alloc::format!("{}{}", kit::controles::CABECERA_AJUSTES, t));
    let mut v = alloc::vec![cab(tr(1037, "Profile"))];
    v.push((Some(0), trf(1038, "Effects: {}", &[&nombre_perfil(e.perfil)])));
    v.push((Some(1), trf(1039, "Reduce motion (only a short fade): {}", &[&si_no(e.menos_movimiento)])));
    v.push(cab(tr(1040, "Each effect")));
    for (k, (o, m, etiqueta)) in filas_de_efectos().into_iter().enumerate() {
        let opciones = opciones_efecto(o, m);
        let puesto = e.puesto(o, m);
        let nombre = opcion_de(&puesto, &opciones).map_or(efectos::nombre_tipo(puesto.tipo), |i| opciones[i].2);
        v.push((Some(10 + k), etiqueta.replace("{}", nombre)));
    }
    v
}

fn lineas_efectos(e: &Efectos) -> Vec<String> {
    filas_efectos(e).into_iter().map(|f| f.1).collect()
}

/// Cambia la fila `k` de Ajustes > Efectos (la opción siguiente), en `ENV:` y guardado. El perfil pasa al siguiente
/// (Vivo, Sobrio, Ninguno) y lo pone todo; cambiar un efecto deja el perfil en "propio". Lo que pasó, para la consola.
fn cambiar_efectos(e: &mut Efectos, k: usize) -> Option<String> {
    let fila = filas_efectos(e).get(k)?.0?;
    match fila {
        0 => {
            let menos = e.menos_movimiento;
            let siguiente = match e.perfil {
                Perfil::Vivo => Perfil::Sobrio,
                Perfil::Sobrio => Perfil::Ninguno,
                Perfil::Ninguno | Perfil::Propio => Perfil::Vivo,
            };
            *e = Efectos::perfil(siguiente);
            e.menos_movimiento = menos;
        }
        1 => e.menos_movimiento = !e.menos_movimiento,
        10.. => {
            let (o, m, _) = *filas_de_efectos().get(fila - 10)?;
            let opciones = opciones_efecto(o, m);
            let ahora = e.puesto(o, m);
            let i = opcion_de(&ahora, &opciones).map_or(0, |i| (i + 1) % opciones.len());
            let (tipo, curva, _) = opciones[i];
            // Lo demás (duración, colores, cuánto), el de ese tipo en el perfil "Vivo" si lo tiene; si no, lo que había.
            let vivo = Efectos::perfil(Perfil::Vivo).puesto(o, m);
            let base = if vivo.tipo == tipo { vivo } else { ahora };
            let mut nuevo = efectos::Efecto { tipo, ..base };
            if let Some(c) = curva {
                nuevo.curva = c;
            }
            if matches!(tipo, TipoEfecto::Desvanecer) {
                nuevo.duracion_ms = 250;
            }
            if matches!(tipo, TipoEfecto::Destello) {
                nuevo.duracion_ms = if m == Momento::Abrir { 600 } else { 450 };
                nuevo.color = efectos::COLOR_DESTELLO;
            }
            if matches!(tipo, TipoEfecto::Deslizar) && o == Objetivo::Escritorios {
                nuevo.duracion_ms = 350;
            }
            e.poner(o, m, nuevo);
            e.perfil = Perfil::Propio;
        }
        _ => return None,
    }
    let antes = leer_ajuste(FICHERO_EFECTOS).ok();
    let mut x = antes.as_deref().and_then(|b| kit::idioma::texto::Ajustes::leer(b).ok()).unwrap_or_else(|| {
        let mut x = kit::idioma::texto::Ajustes::nuevo();
        x.comentar("Settings > Effects (S58): profile (vivid, sober, none or custom), reduce_motion (yes or no) and one line per\neffect, target.moment = type with its duration, curve (bezier:x1,y1,x2,y2 or spring:stiffness:damping) and more.");
        x
    });
    for linea in e.a_texto().lines() {
        if let Some((c, v)) = linea.split_once(" = ") {
            let _ = x.poner(c, v);
        }
    }
    let usado = escribir_env(FICHERO_EFECTOS, x.texto().as_bytes());
    let guardado = if usado.is_ok() { guardar_en_envarc(FICHERO_EFECTOS) } else { -1 };
    Some(alloc::format!("{}: en ENV: {}; guardado: {}", FICHERO_EFECTOS, usado.map_or_else(|e| e, |n| alloc::format!("{} bytes", n)), guardado))
}

/// La esquina `k` de `monitor::ESQUINAS`, como se ve: en el idioma del usuario.
fn nombre_esquina(k: usize) -> &'static str {
    match k {
        0 => tr(71, "top left"),
        1 => tr(72, "top right"),
        2 => tr(73, "bottom left"),
        3 => tr(74, "bottom right"),
        _ => "",
    }
}

/// El bloque `k` de `monitor::BLOQUES`, como se ve: en el idioma del usuario.
fn nombre_bloque(k: usize) -> &'static str {
    match k {
        0 => tr(75, "Time and date"),
        1 => tr(76, "CPU per core"),
        2 => tr(77, "Memory"),
        3 => tr(78, "Top processes"),
        4 => tr(3, "Disks"),
        5 => tr(79, "Network"),
        _ => "",
    }
}

/// S59: los ficheros del sitio que eligió la persona para cada panel (los escriben `fondo` y `workbench` al moverlos con
/// Amiga; aquí se vacían con "volver a su sitio").
const SITIO_PANEL: &str = "Desktop/monitor-place";
const SITIO_DISCOS: &str = "Desktop/disks-place";

/// S59: si el panel del fichero `f` está movido (tiene un sitio que se entiende).
fn panel_movido(f: &str) -> bool {
    leer_ajuste(f).ok().and_then(|b| panel_sitio::Sitio::leer(core::str::from_utf8(&b).ok()?)).is_some()
}

/// S59: deja el panel del fichero `f` en su sitio de siempre (un fichero sin sitio, en `ENV:` y guardado).
fn volver_a_su_sitio(f: &str) -> String {
    match escribir_env(f, b"# S59: in its usual place\n") {
        Ok(_) => alloc::format!("{} en su sitio; guardado: {}", f, guardar_en_envarc(f)),
        Err(porque) => alloc::format!("{} no se vacía ({})", f, porque),
    }
}

/// Las filas de Escritorio: (S10) dónde van los menús de los programas; y las del panel del fondo: enseñarlo, la
/// esquina, el intervalo, las gráficas y un bloque por fila. S59, al final: enseñar el panel de los discos, volver cada
/// panel a su sitio y cómo moverlos.
fn lineas_panel(aj: &monitor::Ajustes) -> Vec<String> {
    let esquina = monitor::ESQUINAS.iter().position(|e| e.0 == aj.esquina).map_or("", nombre_esquina);
    let sitio = if MENUS_EN_USO.load(Ordering::Relaxed) == SITIO_BARRA { tr(103, "in the top bar") } else { tr(102, "in the window") };
    let mut l = alloc::vec![
        trf(101, "Program menus: {}", &[&sitio]),
        trf(80, "Show the panel on the desktop: {}", &[&si_no(aj.mostrar)]),
        trf(81, "Corner: {}", &[&esquina]),
        trf(82, "Update interval: {} s", &[&aj.intervalo]),
        trf(83, "Graphs: {}", &[&si_no(aj.graficas)]),
    ];
    for k in 0..monitor::BLOQUES.len() {
        l.push(alloc::format!("{}: {}", nombre_bloque(k), si_no(aj.bloques & (1 << k) != 0)));
    }
    l.push(trf(1176, "Show the disks panel on the desktop: {}", &[&si_no(leer_dock().2.mostrar)]));
    l.push(String::from(if panel_movido(SITIO_PANEL) { tr(1177, "System panel: moved (Enter puts it back in its place)") } else { tr(1178, "System panel: in its place") }));
    l.push(String::from(if panel_movido(SITIO_DISCOS) { tr(1179, "Disks panel: moved (Enter puts it back in its place)") } else { tr(1180, "Disks panel: in its place") }));
    l.push(String::from(tr(1181, "To move a panel, hold Amiga and drag it; to resize it, drag an edge or use the right button")));
    l
}

/// Cambia la fila `k` del panel del escritorio (la siguiente opción) y lo guarda; se lo dice al fondo.
fn cambiar_panel(aj: &mut monitor::Ajustes, k: usize) -> Option<String> {
    // S59: las filas de los paneles (al final): los discos, en su fichero; volver a su sitio; la de cómo moverlos, nada.
    let n = 4 + monitor::BLOQUES.len();
    match k.checked_sub(n) {
        Some(0) => return cambiar_discos(&mut leer_dock().2, 0),
        Some(1) => {
            let r = volver_a_su_sitio(SITIO_PANEL);
            return Some(alloc::format!("{}; el fondo: {}", r, al_fondo("monitor").0));
        }
        Some(2) => return Some(volver_a_su_sitio(SITIO_DISCOS)),
        Some(_) => return None,
        None => {}
    }
    match k {
        0 => aj.mostrar = !aj.mostrar,
        1 => {
            let i = monitor::ESQUINAS.iter().position(|e| e.0 == aj.esquina).unwrap_or(0);
            aj.esquina = monitor::ESQUINAS[(i + 1) % monitor::ESQUINAS.len()].0;
        }
        2 => {
            let i = monitor::INTERVALOS.iter().position(|&x| x == aj.intervalo).unwrap_or(0);
            aj.intervalo = monitor::INTERVALOS[(i + 1) % monitor::INTERVALOS.len()];
        }
        3 => aj.graficas = !aj.graficas,
        k if k - 4 < monitor::BLOQUES.len() => aj.bloques ^= 1 << (k - 4),
        _ => return None,
    }
    let texto = aj.escribir();
    let guardado = match escribir_env(FICHERO_MONITOR, texto.as_bytes()) {
        Ok(n) => alloc::format!("guardado: {} ({} bytes); releído: {}", guardar_en_envarc(FICHERO_MONITOR), n, if leer_ajustes_monitor() == *aj { "sí" } else { "no" }),
        Err(porque) => alloc::format!("no se guarda ({})", porque),
    };
    let fondo = al_fondo("monitor").0;
    Some(alloc::format!("{}; el fondo: {}", guardado, fondo))
}

/// S27, Ajustes > Dock: los ajustes del dock y de los avisos en pantalla en uso (`ENV:Desktop/dock` y `osd`, o los
/// guardados, o lo de serie). Lo que no se entiende queda de serie, como en el dock.
fn leer_dock() -> (dock_ajustes::Dock, dock_ajustes::Osd, discos_ajustes::Discos) {
    let pares = |f: &str| -> Vec<(String, String)> {
        leer_ajuste(f).ok().and_then(|b| kit::idioma::texto::Ajustes::leer(&b).ok()).map_or(Vec::new(), |x| x.todos().map(|(c, v)| (String::from(c), String::from(v))).collect())
    };
    let d = pares(dock_ajustes::FICHERO_DOCK);
    let o = pares(dock_ajustes::FICHERO_OSD);
    let k = pares(discos_ajustes::FICHERO);
    (
        dock_ajustes::Dock::de_pares(d.iter().map(|(c, v)| (c.as_str(), v.as_str()))).0,
        dock_ajustes::Osd::de_pares(o.iter().map(|(c, v)| (c.as_str(), v.as_str()))).0,
        discos_ajustes::Discos::de_pares(k.iter().map(|(c, v)| (c.as_str(), v.as_str()))).0,
    )
}

const OPACIDADES_DISCOS: [u32; 5] = [100, 90, 80, 66, 50];

const ICONOS_DOCK: [i32; 5] = [32, 40, 48, 56, 64];
const OPACIDADES_DOCK: [u32; 5] = [100, 90, 80, 66, 50];

fn nombre_borde(b: dock_ajustes::Borde) -> &'static str {
    match b {
        dock_ajustes::Borde::Abajo => tr(127, "bottom"),
        dock_ajustes::Borde::Arriba => tr(128, "top"),
        dock_ajustes::Borde::Izquierda => tr(46, "on the left"),
        dock_ajustes::Borde::Derecha => tr(47, "on the right"),
    }
}

fn nombre_pos_osd(p: dock_ajustes::PosOsd) -> &'static str {
    use dock_ajustes::PosOsd as P;
    match p {
        P::ArribaCentro => tr(129, "top centre"),
        P::AbajoCentro => tr(130, "bottom centre"),
        P::ArribaIzquierda => tr(71, "top left"),
        P::ArribaDerecha => tr(72, "top right"),
        P::AbajoIzquierda => tr(73, "bottom left"),
        P::AbajoDerecha => tr(74, "bottom right"),
        P::IzquierdaCentro => tr(131, "on the left, vertical"),
        P::DerechaCentro => tr(132, "on the right, vertical"),
    }
}

/// Las filas de Ajustes > Dock.
/// Una fila de Ajustes > Dock: qué ajuste cambia (S50: todas las del dock de DankMaterialShell, por las secciones de
/// sus ajustes: General, Programas, Aspecto, Aumento y Avanzado; lo pidió el usuario el 2026-12-09).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FilaDock {
    Activo,
    Posicion,
    Monitores,
    UltimoMonitor,
    Modo,
    Alinear,
    Autoocultar,
    OcultarConVentanas,
    ClicCentral,
    AlAbrir,
    Agrupar,
    SepararFijados,
    MostrarAbiertos,
    Lanzador,
    MaxFijados,
    MaxAbiertos,
    Insignia,
    Iconos,
    Separacion,
    Relleno,
    Margen,
    Hueco,
    Opacidad,
    Radio,
    Indicador,
    ColorearActivo,
    ColorActivo,
    Borde,
    ColorBorde,
    OpacidadBorde,
    GrosorBorde,
    Aumento,
    EscalaAumento,
    PerfilAumento,
    AumentoExpandir,
    PantallaCompleta,
    CapaEncima,
    AislarMonitores,
    OsdPosicion,
    OsdSiempre,
    OsdVolumen,
    OsdBrillo,
    OsdEspacio,
    OsdMayusculas,
    Discos(usize),
}

const SEPARACIONES_DOCK: [i32; 6] = [0, 2, 4, 8, 12, 16];
const MARGENES_DOCK: [i32; 6] = [0, 4, 8, 12, 16, 24];
const HUECOS_DOCK: [i32; 5] = [0, 4, 8, 16, -4];
const RADIOS_DOCK: [i32; 6] = [0, 3, 8, 12, 16, 24];
const MAXIMOS_DOCK: [i32; 6] = [0, 3, 5, 8, 10, 15];
const ESCALAS_AUMENTO: [i32; 4] = [115, 130, 145, 160];
const GROSORES_BORDE: [i32; 4] = [1, 2, 3, 4];
const OPACIDADES_BORDE: [i32; 4] = [100, 75, 50, 25];

/// Las filas de Ajustes > Dock: cada una con lo que cambia (las cabeceras de sección, sin nada). Lo que depende de otro
/// ajuste solo sale si ese está puesto, como en DMS (la alineación, con la barra de tareas; el color, con el borde...).
fn filas_dock(d: &dock_ajustes::Dock, o: &dock_ajustes::Osd, k: &discos_ajustes::Discos) -> Vec<(Option<FilaDock>, String)> {
    use dock_ajustes::*;
    use FilaDock as F;
    let mut v: Vec<(Option<FilaDock>, String)> = Vec::new();
    let cab = |v: &mut Vec<(Option<FilaDock>, String)>, t: &str| v.push((None, alloc::format!("{}{}", kit::controles::CABECERA_AJUSTES, t)));
    let px = |n: i32| alloc::format!("{} px", n);
    let limite = |n: u32| if n == 0 { String::from(tr(933, "no limit")) } else { alloc::format!("{}", n) };
    cab(&mut v, tr(934, "General"));
    v.push((Some(F::Activo), trf(137, "Show the dock: {}", &[&si_no(d.activo)])));
    v.push((Some(F::Posicion), trf(138, "Where: {}", &[&nombre_borde(d.posicion)])));
    let monitores = if d.monitores.is_empty() { String::from(tr(935, "all")) } else { d.monitores.join(", ") };
    v.push((Some(F::Monitores), trf(936, "Displays: {}", &[&monitores])));
    v.push((Some(F::UltimoMonitor), trf(937, "With a single display, show on it: {}", &[&si_no(d.ultimo_monitor)])));
    v.push((Some(F::Modo), trf(938, "Style: {}", &[&match d.modo { Modo::Compacto => tr(939, "compact"), Modo::Barra => tr(940, "taskbar") }])));
    if d.modo == Modo::Barra {
        let al = match (d.alinear, d.posicion.vertical()) {
            (Alinear::Inicio, false) => tr(46, "on the left"),
            (Alinear::Fin, false) => tr(47, "on the right"),
            (Alinear::Inicio, true) => tr(128, "top"),
            (Alinear::Fin, true) => tr(127, "bottom"),
            (Alinear::Centro, _) => tr(941, "centered"),
        };
        v.push((Some(F::Alinear), trf(942, "Alignment: {}", &[&al])));
    }
    v.push((Some(F::Autoocultar), trf(140, "Hide by itself: {}", &[&si_no(d.autoocultar)])));
    if d.autoocultar {
        v.push((Some(F::OcultarConVentanas), trf(943, "Hide only while a window covers it: {}", &[&si_no(d.ocultar_con_ventanas)])));
    }
    v.push((Some(F::ClicCentral), trf(944, "Middle click on an app: {}", &[&match d.clic_central { ClicCentral::Cerrar => tr(945, "closes its window"), ClicCentral::Abrir => tr(946, "opens another") }])));
    v.push((Some(F::AlAbrir), trf(164, "When a program opens: {}", &[&match d.al_abrir {
        AlAbrir::Latido => tr(165, "its dot pulses"),
        AlAbrir::Rebote => tr(166, "the icon bounces"),
        AlAbrir::Nada => tr(167, "nothing"),
    }])));
    cab(&mut v, tr(947, "Apps"));
    v.push((Some(F::Agrupar), trf(141, "Group each program's windows: {}", &[&si_no(d.agrupar)])));
    v.push((Some(F::MostrarAbiertos), trf(948, "Show running apps that are not pinned: {}", &[&si_no(d.mostrar_abiertos)])));
    v.push((Some(F::SepararFijados), trf(949, "Separate pinned and running apps: {}", &[&si_no(d.separar_fijados)])));
    v.push((Some(F::Lanzador), trf(950, "Apps button: {}", &[&si_no(d.lanzador)])));
    v.push((Some(F::MaxFijados), trf(951, "Pinned apps shown, at most: {}", &[&limite(d.max_fijados)])));
    v.push((Some(F::MaxAbiertos), trf(952, "Running apps shown, at most: {}", &[&limite(d.max_abiertos)])));
    if d.max_fijados > 0 || d.max_abiertos > 0 {
        v.push((Some(F::Insignia), trf(953, "How many don't fit, on the more button: {}", &[&si_no(d.insignia_desbordado)])));
    }
    let fijados = if d.fijados.is_empty() { String::from(tr(136, "none (pin them with the right button on the dock)")) } else { d.fijados.iter().map(|f| nombre_fijado(f)).collect::<Vec<_>>().join(", ") };
    v.push((None, trf(144, "Pinned: {}", &[&fijados])));
    cab(&mut v, tr(954, "Appearance"));
    v.push((Some(F::Iconos), trf(139, "Icon size: {} px", &[&d.iconos])));
    v.push((Some(F::Separacion), trf(955, "Between icons: {}", &[&px(d.separacion)])));
    v.push((Some(F::Relleno), trf(956, "Padding: {}", &[&px(d.relleno)])));
    v.push((Some(F::Margen), trf(957, "Margin from the screen edge: {}", &[&px(d.margen)])));
    v.push((Some(F::Hueco), trf(958, "Gap windows leave: {}", &[&px(d.hueco)])));
    v.push((Some(F::Opacidad), trf(143, "Opacity: {} %", &[&d.opacidad])));
    v.push((Some(F::Radio), trf(959, "Corners: {}", &[&px(d.radio)])));
    let indicador = match d.indicador {
        Indicador::Circulo => tr(133, "a dot"),
        Indicador::Linea => tr(134, "a line"),
        Indicador::Ninguno => tr(135, "none"),
    };
    v.push((Some(F::Indicador), trf(142, "Mark for open programs: {}", &[&indicador])));
    v.push((Some(F::ColorearActivo), trf(960, "Colorize active: {}", &[&si_no(d.colorear_activo)])));
    if d.colorear_activo {
        v.push((Some(F::ColorActivo), trf(961, "Active color: {}", &[&match d.color_activo {
            ColorActivo::Primario => tr(962, "primary"),
            ColorActivo::Secundario => tr(963, "secondary"),
            ColorActivo::ContenedorPrimario => tr(964, "primary container"),
            ColorActivo::Error => tr(965, "error"),
            ColorActivo::Exito => tr(966, "success"),
        }])));
    }
    v.push((Some(F::Borde), trf(967, "Border: {}", &[&si_no(d.borde)])));
    if d.borde {
        v.push((Some(F::ColorBorde), trf(968, "Border color: {}", &[&match d.color_borde {
            PapelBorde::Texto => tr(969, "the text one"),
            PapelBorde::Primario => tr(962, "primary"),
            PapelBorde::Secundario => tr(963, "secondary"),
        }])));
        v.push((Some(F::OpacidadBorde), trf(970, "Border opacity: {} %", &[&d.opacidad_borde])));
        v.push((Some(F::GrosorBorde), trf(971, "Border thickness: {}", &[&px(d.grosor_borde)])));
    }
    cab(&mut v, tr(972, "Magnification"));
    v.push((Some(F::Aumento), trf(973, "Magnify on hover: {}", &[&si_no(d.aumento)])));
    if d.aumento {
        v.push((Some(F::EscalaAumento), trf(974, "How much it grows: {} %", &[&d.escala_aumento])));
        v.push((Some(F::PerfilAumento), trf(975, "Magnification shape: {}", &[&match d.perfil_aumento {
            PerfilAumento::Parabolico => tr(976, "parabolic"),
            PerfilAumento::Coseno => tr(977, "cosine"),
            PerfilAumento::Gauss => tr(978, "bell"),
        }])));
        v.push((Some(F::AumentoExpandir), trf(163, "Magnifying pushes the neighbours aside: {}", &[&si_no(d.aumento_expandir)])));
    }
    cab(&mut v, tr(979, "Advanced"));
    v.push((Some(F::PantallaCompleta), trf(980, "Over fullscreen: {}", &[&si_no(d.pantalla_completa)])));
    v.push((Some(F::CapaEncima), trf(981, "On the overlay layer: {}", &[&si_no(d.capa_encima)])));
    v.push((Some(F::AislarMonitores), trf(982, "Each display, only its windows: {}", &[&si_no(d.aislar_monitores)])));
    cab(&mut v, tr(983, "On-screen notices"));
    v.push((Some(F::OsdPosicion), trf(145, "On-screen notices: {}", &[&nombre_pos_osd(o.posicion)])));
    v.push((Some(F::OsdSiempre), trf(146, "Always show the value: {}", &[&si_no(o.siempre_valor)])));
    v.push((Some(F::OsdVolumen), trf(984, "Volume notice: {}", &[&si_no(o.volumen)])));
    v.push((Some(F::OsdBrillo), trf(985, "Brightness notice: {}", &[&si_no(o.brillo)])));
    v.push((Some(F::OsdEspacio), trf(147, "Notice when switching workspace: {}", &[&si_no(o.espacio)])));
    v.push((Some(F::OsdMayusculas), trf(148, "Caps Lock notice: {}", &[&si_no(o.mayusculas)])));
    cab(&mut v, tr(986, "Desktop disks"));
    let discos: Vec<String> = alloc::vec![
        // Los discos del escritorio (el panel del Workbench, `ENV:Desktop/disks`).
        trf(150, "Desktop disks: {}", &[&si_no(k.mostrar)]),
        trf(151, "Disks: {}", &[&match (k.lado, k.altura) {
            (discos_ajustes::Lado::Derecha, discos_ajustes::Altura::Arriba) => tr(72, "top right"),
            (discos_ajustes::Lado::Derecha, discos_ajustes::Altura::Centro) => tr(152, "on the right, in the middle"),
            (discos_ajustes::Lado::Derecha, discos_ajustes::Altura::Abajo) => tr(74, "bottom right"),
            (discos_ajustes::Lado::Izquierda, discos_ajustes::Altura::Arriba) => tr(71, "top left"),
            (discos_ajustes::Lado::Izquierda, discos_ajustes::Altura::Centro) => tr(153, "on the left, in the middle"),
            (discos_ajustes::Lado::Izquierda, discos_ajustes::Altura::Abajo) => tr(73, "bottom left"),
        }]),
        trf(154, "Disk size: {}", &[&match k.tamano {
            discos_ajustes::Tamano::Pequeno => tr(155, "small"),
            discos_ajustes::Tamano::Mediano => tr(156, "medium"),
            discos_ajustes::Tamano::Grande => tr(157, "large"),
        }]),
        trf(158, "Disk opacity: {} %", &[&k.opacidad]),
        trf(159, "Used space of each disk: {}", &[&si_no(k.espacio)]),
        trf(160, "Disk animations: {}", &[&si_no(k.animaciones)]),
    ];
    v.extend(discos.into_iter().enumerate().map(|(j, t)| (Some(F::Discos(j)), t)));
    v
}

/// El nombre corto de un fijado: sin "amiga:" ni "linux:", sin sus argumentos y sin la ruta.
fn nombre_fijado(f: &str) -> &str {
    let f = f.strip_prefix("amiga:").or_else(|| f.strip_prefix("linux:")).unwrap_or(f);
    let f = f.split_whitespace().next().unwrap_or(f);
    f.rsplit(['/', ':']).next().unwrap_or(f)
}

fn lineas_dock(d: &dock_ajustes::Dock, o: &dock_ajustes::Osd, k: &discos_ajustes::Discos) -> Vec<String> {
    filas_dock(d, o, k).into_iter().map(|f| f.1).collect()
}

/// Cambia la fila `k` de Ajustes > Dock (la opción siguiente), en `ENV:` (sobre lo que había: los comentarios se quedan)
/// y guardado; el dock vigila `ENV:` y lo aplica en marcha. Lo que pasó, para la consola. `monitores`: los nombres de
/// los que hay, para elegir en cuál sale.
fn cambiar_dock(d: &mut dock_ajustes::Dock, o: &mut dock_ajustes::Osd, discos: &mut discos_ajustes::Discos, k: usize, monitores: &[String]) -> Option<String> {
    use dock_ajustes::*;
    use FilaDock as F;
    let fila = filas_dock(d, o, discos).get(k)?.0?;
    let siguiente = |v: &[i32], x: i32| v[(v.iter().position(|&y| y == x).map_or(0, |i| i + 1)) % v.len()];
    let del_osd = match fila {
        F::Discos(j) => return cambiar_discos(discos, j),
        F::OsdPosicion => {
            let i = POSICIONES_OSD.iter().position(|p| p.0 == o.posicion).unwrap_or(0);
            o.posicion = POSICIONES_OSD[(i + 1) % POSICIONES_OSD.len()].0;
            true
        }
        F::OsdSiempre => {
            o.siempre_valor = !o.siempre_valor;
            true
        }
        F::OsdVolumen => {
            o.volumen = !o.volumen;
            true
        }
        F::OsdBrillo => {
            o.brillo = !o.brillo;
            true
        }
        F::OsdEspacio => {
            o.espacio = !o.espacio;
            true
        }
        F::OsdMayusculas => {
            o.mayusculas = !o.mayusculas;
            true
        }
        _ => {
            match fila {
                F::Activo => d.activo = !d.activo,
                F::Posicion => {
                    d.posicion = match d.posicion {
                        Borde::Abajo => Borde::Izquierda,
                        Borde::Izquierda => Borde::Arriba,
                        Borde::Arriba => Borde::Derecha,
                        Borde::Derecha => Borde::Abajo,
                    }
                }
                // Todos, y luego cada uno de los que hay (y otra vez todos).
                F::Monitores => {
                    let ahora = d.monitores.first().and_then(|m| monitores.iter().position(|x| x == m));
                    d.monitores = match ahora {
                        None if d.monitores.is_empty() => monitores.first().map(|m| alloc::vec![m.clone()]).unwrap_or_default(),
                        Some(i) if i + 1 < monitores.len() => alloc::vec![monitores[i + 1].clone()],
                        _ => Vec::new(),
                    };
                }
                F::UltimoMonitor => d.ultimo_monitor = !d.ultimo_monitor,
                F::Modo => d.modo = if d.modo == Modo::Compacto { Modo::Barra } else { Modo::Compacto },
                F::Alinear => {
                    d.alinear = match d.alinear {
                        Alinear::Inicio => Alinear::Centro,
                        Alinear::Centro => Alinear::Fin,
                        Alinear::Fin => Alinear::Inicio,
                    }
                }
                F::Autoocultar => d.autoocultar = !d.autoocultar,
                F::OcultarConVentanas => d.ocultar_con_ventanas = !d.ocultar_con_ventanas,
                F::ClicCentral => d.clic_central = if d.clic_central == ClicCentral::Cerrar { ClicCentral::Abrir } else { ClicCentral::Cerrar },
                F::AlAbrir => {
                    d.al_abrir = match d.al_abrir {
                        AlAbrir::Latido => AlAbrir::Rebote,
                        AlAbrir::Rebote => AlAbrir::Nada,
                        AlAbrir::Nada => AlAbrir::Latido,
                    }
                }
                F::Agrupar => d.agrupar = !d.agrupar,
                F::SepararFijados => d.separar_fijados = !d.separar_fijados,
                F::MostrarAbiertos => d.mostrar_abiertos = !d.mostrar_abiertos,
                F::Lanzador => d.lanzador = !d.lanzador,
                F::MaxFijados => d.max_fijados = siguiente(&MAXIMOS_DOCK, d.max_fijados as i32) as u32,
                F::MaxAbiertos => d.max_abiertos = siguiente(&MAXIMOS_DOCK, d.max_abiertos as i32) as u32,
                F::Insignia => d.insignia_desbordado = !d.insignia_desbordado,
                F::Iconos => d.iconos = siguiente(&ICONOS_DOCK, d.iconos),
                F::Separacion => d.separacion = siguiente(&SEPARACIONES_DOCK, d.separacion),
                F::Relleno => d.relleno = siguiente(&SEPARACIONES_DOCK, d.relleno),
                F::Margen => d.margen = siguiente(&MARGENES_DOCK, d.margen),
                F::Hueco => d.hueco = siguiente(&HUECOS_DOCK, d.hueco),
                F::Opacidad => {
                    let v: Vec<i32> = OPACIDADES_DOCK.iter().map(|&x| x as i32).collect();
                    d.opacidad = siguiente(&v, d.opacidad as i32) as u32;
                }
                F::Radio => d.radio = siguiente(&RADIOS_DOCK, d.radio),
                F::Indicador => {
                    d.indicador = match d.indicador {
                        Indicador::Circulo => Indicador::Linea,
                        Indicador::Linea => Indicador::Ninguno,
                        Indicador::Ninguno => Indicador::Circulo,
                    }
                }
                F::ColorearActivo => d.colorear_activo = !d.colorear_activo,
                F::ColorActivo => {
                    let i = ColorActivo::TODOS.iter().position(|&c| c == d.color_activo).unwrap_or(0);
                    d.color_activo = ColorActivo::TODOS[(i + 1) % ColorActivo::TODOS.len()];
                }
                F::Borde => d.borde = !d.borde,
                F::ColorBorde => {
                    d.color_borde = match d.color_borde {
                        PapelBorde::Texto => PapelBorde::Primario,
                        PapelBorde::Primario => PapelBorde::Secundario,
                        PapelBorde::Secundario => PapelBorde::Texto,
                    }
                }
                F::OpacidadBorde => d.opacidad_borde = siguiente(&OPACIDADES_BORDE, d.opacidad_borde as i32) as u32,
                F::GrosorBorde => d.grosor_borde = siguiente(&GROSORES_BORDE, d.grosor_borde),
                F::Aumento => d.aumento = !d.aumento,
                F::EscalaAumento => d.escala_aumento = siguiente(&ESCALAS_AUMENTO, d.escala_aumento as i32) as u32,
                F::PerfilAumento => {
                    d.perfil_aumento = match d.perfil_aumento {
                        PerfilAumento::Parabolico => PerfilAumento::Coseno,
                        PerfilAumento::Coseno => PerfilAumento::Gauss,
                        PerfilAumento::Gauss => PerfilAumento::Parabolico,
                    }
                }
                F::AumentoExpandir => d.aumento_expandir = !d.aumento_expandir,
                F::PantallaCompleta => d.pantalla_completa = !d.pantalla_completa,
                F::CapaEncima => d.capa_encima = !d.capa_encima,
                F::AislarMonitores => d.aislar_monitores = !d.aislar_monitores,
                _ => return None,
            }
            false
        }
    };
    let (fichero, cabecera, pares) = if del_osd { (FICHERO_OSD, CABECERA_OSD, o.a_pares()) } else { (FICHERO_DOCK, CABECERA_DOCK, d.a_pares()) };
    Some(escribir_dock(fichero, cabecera, &pares))
}

/// Los ajustes del dock o de sus avisos (`fichero`), en `ENV:` (sobre lo que haya, con `cabecera` si no hay nada) y
/// guardados. Lo que pasó, para la consola.
fn escribir_dock(fichero: &str, cabecera: &str, pares: &[(&str, String)]) -> String {
    let antes = leer_ajuste(fichero).ok();
    let mut x = antes.as_deref().and_then(|b| kit::idioma::texto::Ajustes::leer(b).ok()).unwrap_or_else(|| {
        let mut x = kit::idioma::texto::Ajustes::nuevo();
        x.comentar(cabecera);
        x
    });
    for (c, v) in pares {
        let _ = x.poner(c, v);
    }
    let usado = escribir_env(fichero, x.texto().as_bytes());
    let guardado = if usado.is_ok() { guardar_en_envarc(fichero) } else { -1 };
    alloc::format!("{}: en ENV: {}; guardado: {}", fichero, usado.map_or_else(|e| e, |n| alloc::format!("{} bytes", n)), guardado)
}

/// Cambia la fila `k` de los discos del escritorio (de Ajustes > Dock): como `cambiar_dock`, en `ENV:Desktop/disks`
/// y guardado; el Workbench vigila `ENV:` y lo aplica en marcha.
fn cambiar_discos(d: &mut discos_ajustes::Discos, k: usize) -> Option<String> {
    use discos_ajustes::*;
    match k {
        0 => d.mostrar = !d.mostrar,
        1 => {
            // Por las seis esquinas y lados: arriba, en el centro y abajo a la derecha; luego a la izquierda.
            (d.lado, d.altura) = match (d.lado, d.altura) {
                (Lado::Derecha, Altura::Arriba) => (Lado::Derecha, Altura::Centro),
                (Lado::Derecha, Altura::Centro) => (Lado::Derecha, Altura::Abajo),
                (Lado::Derecha, Altura::Abajo) => (Lado::Izquierda, Altura::Arriba),
                (Lado::Izquierda, Altura::Arriba) => (Lado::Izquierda, Altura::Centro),
                (Lado::Izquierda, Altura::Centro) => (Lado::Izquierda, Altura::Abajo),
                (Lado::Izquierda, Altura::Abajo) => (Lado::Derecha, Altura::Arriba),
            }
        }
        2 => {
            d.tamano = match d.tamano {
                Tamano::Pequeno => Tamano::Mediano,
                Tamano::Mediano => Tamano::Grande,
                Tamano::Grande => Tamano::Pequeno,
            }
        }
        3 => d.opacidad = OPACIDADES_DISCOS[OPACIDADES_DISCOS.iter().position(|&x| x == d.opacidad).map_or(0, |i| i + 1) % OPACIDADES_DISCOS.len()],
        4 => d.espacio = !d.espacio,
        5 => d.animaciones = !d.animaciones,
        _ => return None,
    }
    let antes = leer_ajuste(FICHERO).ok();
    let mut x = antes.as_deref().and_then(|b| kit::idioma::texto::Ajustes::leer(b).ok()).unwrap_or_else(|| {
        let mut x = kit::idioma::texto::Ajustes::nuevo();
        x.comentar(CABECERA);
        x
    });
    for (c, v) in &d.a_pares() {
        let _ = x.poner(c, v);
    }
    let usado = escribir_env(FICHERO, x.texto().as_bytes());
    let guardado = if usado.is_ok() { guardar_en_envarc(FICHERO) } else { -1 };
    Some(alloc::format!("{}: en ENV: {}; guardado: {}", FICHERO, usado.map_or_else(|e| e, |n| alloc::format!("{} bytes", n)), guardado))
}

/// Rama sonido-pro, Ajustes > Sonido: lo que se guarda en `ENV:Sound` (texto de ajustes, como los demás) y se le dice
/// al servicio de sonido al arrancar y al cambiar. El mezclador (la ventana "Sonido") cambia lo mismo en marcha; aquí
/// se elige lo que queda.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct AjSonido {
    tema: u32,
    sonidos: bool,
    volumen_sonidos: u32,
    preajuste: u32,
    limitador: bool,
    espacial: u32,
    latencia: u32,
}

const FICHERO_SONIDO: &str = "Sound";
const CABECERA_SONIDO: &str = "The sound settings (Settings > Sound). The control center reads them at startup and gives them to the sound service.\n\
theme: crystal, soft or retro. sounds: yes or no. sounds_volume: 0-100. equalizer: flat, bass, treble, voice, rock, electronic,\n\
classical or night. limiter: yes or no. spatial: off, widen or headphones. latency: normal, low or powersave.";
/// Cómo se escriben en `ENV:Sound` (S53: en inglés) los temas, los preajustes del ecualizador, el sonido espacial y la
/// latencia. Cómo se ven, en `tema_sonido`, `preajuste_sonido` y `espacial`, en el mismo orden.
const TEMAS_SONIDO_ID: [&str; 3] = ["crystal", "soft", "retro"];
const PREAJUSTES_SONIDO_ID: [&str; 8] = ["flat", "bass", "treble", "voice", "rock", "electronic", "classical", "night"];
const ESPACIAL_ID: [&str; 3] = ["off", "widen", "headphones"];
const LATENCIAS_ID: [&str; 3] = ["normal", "low", "powersave"];
const VOLUMENES_SONIDOS: [u32; 5] = [100, 70, 50, 30, 10];

impl AjSonido {
    const DE_SERIE: AjSonido = AjSonido { tema: 0, sonidos: true, volumen_sonidos: 70, preajuste: 0, limitador: true, espacial: 0, latencia: 0 };

    fn de_pares<'a>(pares: impl Iterator<Item = (&'a str, &'a str)>) -> AjSonido {
        let mut a = AjSonido::DE_SERIE;
        let indice = |lista: &[&str], v: &str| lista.iter().position(|x| x.eq_ignore_ascii_case(v)).map(|i| i as u32);
        for (c, v) in pares {
            match c {
                "theme" => a.tema = indice(&TEMAS_SONIDO_ID, v).unwrap_or(a.tema),
                "sounds" => a.sonidos = v != "no",
                "sounds_volume" => a.volumen_sonidos = v.parse::<u32>().map_or(a.volumen_sonidos, |x| x.min(100)),
                "equalizer" => a.preajuste = indice(&PREAJUSTES_SONIDO_ID, v).unwrap_or(a.preajuste),
                "limiter" => a.limitador = v != "no",
                "spatial" => a.espacial = indice(&ESPACIAL_ID, v).unwrap_or(a.espacial),
                "latency" => a.latencia = indice(&LATENCIAS_ID, v).unwrap_or(a.latencia),
                _ => {}
            }
        }
        a
    }

    fn a_pares(&self) -> Vec<(&'static str, String)> {
        let sn = |b: bool| String::from(if b { "yes" } else { "no" });
        alloc::vec![
            ("theme", String::from(TEMAS_SONIDO_ID[self.tema as usize % 3])),
            ("sounds", sn(self.sonidos)),
            ("sounds_volume", alloc::format!("{}", self.volumen_sonidos)),
            ("equalizer", String::from(PREAJUSTES_SONIDO_ID[self.preajuste as usize % 8])),
            ("limiter", sn(self.limitador)),
            ("spatial", String::from(ESPACIAL_ID[self.espacial as usize % 3])),
            ("latency", String::from(LATENCIAS_ID[self.latencia as usize % 3])),
        ]
    }
}

fn leer_sonido() -> AjSonido {
    let x = leer_ajuste(FICHERO_SONIDO).ok().and_then(|b| kit::idioma::texto::Ajustes::leer(&b).ok());
    match x {
        Some(x) => AjSonido::de_pares(x.todos()),
        None => AjSonido::DE_SERIE,
    }
}

/// La llave del servicio de sonido, que se pide a `sesiones` la primera vez (el centro no la trae de `inicio`: se
/// nombraría antes que el servicio y lo serviría él). 0 si no se da.
static LLAVE_SONIDO: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

fn llave_sonido() -> u32 {
    let l = LLAVE_SONIDO.load(Ordering::Relaxed);
    if l != 0 {
        return l;
    }
    use dashos::protocolo::sesiones as s;
    let nombre = b"sonido";
    let mut p = [0u8; 12 + 6];
    p[0..4].copy_from_slice(&s::SERVICIO.to_le_bytes());
    p[4..8].copy_from_slice(&(nombre.len() as u32).to_le_bytes());
    p[12..].copy_from_slice(nombre);
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 4];
    let mut ll = [0u32; 1];
    let (n, k, _) = if dashos::canal_pedir(SESIONES, &p, &[suyo]) == 0 { dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 3_000_000) } else { (-1, 0, 0) };
    dashos::cerrar(lectura);
    if n == 4 && i32::from_le_bytes(r) == 0 && k == 1 {
        LLAVE_SONIDO.store(ll[0], Ordering::Relaxed);
        println!("  [centro] sesiones le da el sonido");
        return ll[0];
    }
    println!("  [centro] sin la llave del sonido ({})", if n == 4 { i32::from_le_bytes(r) } else { n as i32 });
    0
}

/// Dice al servicio de sonido los ajustes (al arrancar y al cambiar alguno).
fn usar_sonido(a: &AjSonido) -> bool {
    use dashos::protocolo::sonido as sp;
    let l = llave_sonido();
    if l == 0 {
        return false;
    }
    let mandar = |w: &[u32]| {
        let b: Vec<u8> = w.iter().flat_map(|x| x.to_le_bytes()).collect();
        dashos::canal_pedir(l, &b, &[]) == 0
    };
    let mut ok = mandar(&[sp::SONIDOS, a.tema, !a.sonidos as u32, a.volumen_sonidos]);
    ok &= mandar(&[sp::EFECTO, sp::EF_EQ_PREAJUSTE, a.preajuste]);
    ok &= mandar(&[sp::EFECTO, sp::EF_LIMITADOR, a.limitador as u32]);
    ok &= mandar(&[sp::EFECTO, sp::EF_ESPACIAL_MODO, a.espacial]);
    ok &= mandar(&[sp::PERIODO, a.latencia]);
    ok
}

// ---------------------------------------------------------------------------------------------------------------
// M7 (`docs/CHIPS_LOOP.md`; lo pidió el usuario, 2026-11-29): Ajustes > Caja Amiga, la ROM de la máquina entera
// (`caja-maquina`). El ajuste es `ENVARC:Amiga/machine` (`usuario/src/rom_amiga.rs`): `kickstart = <camino>`, o sin él la
// de AROS. "Elegir ROM…" enseña lo que hay en `Home:Amiga/ROM`, como Apariencia enseña los fondos de `Wallpapers/` (el
// selector de ficheros no sirve aquí: da la asa y el nombre, nunca el camino, y el ajuste es un camino). La ROM no se
// copia ni se lee: solo se mira lo que mide (256 KB, 512 KB o 1 MB).
//
// S44, parte 2: el ajuste es el de la persona, en `ENV:` (en uso) y `ENVARC:` (guardado, por `sesiones`), y `Home:`
// es su volumen cifrado (`RAIZ_HOME`, que `sesiones` le da al centro al entrar). Antes de entrar nadie no hay ni lo
// uno ni lo otro: se ve lo de fábrica y no se guarda. La máquina de las pruebas la lanza el kernel antes de entrar
// nadie, así que aún no ve esto: lee su propio cajón (`caja/pegamento/src/maquina_rom.rs`) hasta que la lance
// `sesiones` como la persona.

/// Lo de Ajustes > Caja Amiga.
struct AjAmiga {
    eleccion: rom_amiga::Eleccion,
    /// Lo que no se entendió del ajuste, si algo.
    problema: Option<String>,
    /// Lo que hay en `Home:Amiga/ROM` (nombre y tamaño), tras "Elegir ROM…".
    roms: Option<Vec<(String, u64)>>,
}

/// La raíz y el camino desde ella de un camino de ROM: `Home:` es `RAIZ_HOME`, `SYS:` la 1. Otros nombres, nada.
fn raiz_de_camino(camino: &str) -> Option<(u32, &str)> {
    let (v, resto) = camino.split_once(':')?;
    if v.eq_ignore_ascii_case("Home") {
        Some((RAIZ_HOME, resto))
    } else if v.eq_ignore_ascii_case("SYS") {
        Some((1, resto))
    } else {
        None
    }
}

/// El texto del ajuste (`ENV:`, `ENVARC:` o lo de fábrica). `Err` con el porqué ("no hay").
fn texto_rom_amiga() -> Result<Vec<u8>, String> {
    leer_ajuste(rom_amiga::FICHERO)
}

fn leer_rom_amiga() -> AjAmiga {
    let (eleccion, problema) = match texto_rom_amiga() {
        Ok(b) => match kit::idioma::texto::Ajustes::leer(&b) {
            Ok(x) => {
                let pares: Vec<(String, String)> = x.todos().map(|(c, v)| (String::from(c), String::from(v))).collect();
                let (e, p) = rom_amiga::de_pares(pares.iter().map(|(c, v)| (c.as_str(), v.as_str())));
                (e, p.first().map(|p| p.texto()))
            }
            Err(_) => (rom_amiga::Eleccion::Aros, Some(String::from("no es texto"))),
        },
        Err(porque) if porque == "no hay" => (rom_amiga::Eleccion::Aros, None),
        Err(porque) => (rom_amiga::Eleccion::Aros, Some(porque)),
    };
    AjAmiga { eleccion, problema, roms: None }
}

/// Lo que mide el fichero `camino` (`Home:` o `SYS:`), o `Err` con el porqué.
fn mide_rom(camino: &str) -> Result<u64, String> {
    use dashos::protocolo::archivos as a;
    let (raiz, resto) = raiz_de_camino(camino).ok_or_else(|| String::from("no se sabe mirar ese volumen"))?;
    let ses = Sesion::abrir().ok_or_else(|| String::from("sin servicio de archivos"))?;
    let (e, _, tam, _, modo) = ses.pedir_bytes(a::BUSCAR, raiz, 1, 0, resto.as_bytes());
    match e {
        a::BIEN if ((modo >> 16) & 0xff) as u8 != a::FICHERO => Err(String::from(tr(916, "not a file"))),
        a::BIEN => Ok(tam),
        a::NO_EXISTE => Err(String::from(tr(917, "no longer there"))),
        e => Err(alloc::format!("no se deja mirar ({})", e)),
    }
}

/// Los ficheros de `Home:Amiga/ROM` (como mucho 32), con lo que miden, por orden.
fn roms_en_cajon() -> Vec<(String, u64)> {
    use dashos::protocolo::archivos as a;
    let mut l = Vec::new();
    let Some(ses) = Sesion::abrir() else { return l };
    let Some((_, cajon)) = raiz_de_camino(rom_amiga::CAJON) else { return l };
    let (e, asa, _, _, _) = ses.pedir(a::BUSCAR, RAIZ_HOME, 0, 0, cajon);
    if e != a::BIEN {
        return l;
    }
    let mut desde = 0u64;
    'pag: while l.len() < 32 {
        let (e, _, cuantas, siguiente, usados) = ses.pedir(a::LISTAR, asa, desde, 0, "");
        if e != a::BIEN || cuantas == 0 {
            break;
        }
        let v = ses.ventana();
        let mut p = 0usize;
        for _ in 0..cuantas {
            if p + 24 > (usados as usize).min(v.len()) {
                break 'pag;
            }
            let (tipo, ln, lc) = (v[p + 18], v[p + 19] as usize, v[p + 22] as usize);
            let tam = u64::from_le_bytes(v[p..p + 8].try_into().unwrap());
            let nombre = v.get(p + 24..p + 24 + ln).and_then(|b| core::str::from_utf8(b).ok()).unwrap_or("");
            if tipo == a::FICHERO && !nombre.is_empty() && !nombre.contains('|') && rom_amiga::camino_valido(&rom_amiga::camino_en_cajon(nombre)) && l.len() < 32 {
                l.push((String::from(nombre), tam));
            }
            p = (p + 24 + ln + lc).next_multiple_of(8);
        }
        if siguiente == u64::MAX {
            break;
        }
        desde = siguiente;
    }
    ses.pedir(a::CERRAR, asa, 0, 0, "");
    l.sort();
    l
}

/// Pone la elección en `ENV:` (sobre lo que había: sus comentarios y lo demás se quedan) y la guarda en `ENVARC:`, por
/// `sesiones`. Lo que pasó, para la consola.
fn guardar_rom_amiga(e: &rom_amiga::Eleccion) -> String {
    use kit::idioma::texto::Ajustes;
    let antes = texto_rom_amiga().ok();
    let mut x = antes.as_deref().and_then(|b| Ajustes::leer(b).ok()).unwrap_or_else(|| {
        let mut x = Ajustes::nuevo();
        x.comentar(rom_amiga::CABECERA);
        x
    });
    match rom_amiga::valor(e) {
        Some(v) => {
            if x.poner(rom_amiga::CLAVE, v).is_err() {
                return String::from("el camino no cabe en el ajuste");
            }
        }
        None => {
            x.quitar(rom_amiga::CLAVE);
        }
    }
    match escribir_env(rom_amiga::FICHERO, x.texto().as_bytes()) {
        Ok(n) => alloc::format!("ENV:{}: {} bytes; guardado en ENVARC:: {}", rom_amiga::FICHERO, n, guardar_en_envarc(rom_amiga::FICHERO)),
        Err(porque) if porque == "sin sesión" => String::from("sin sesión: no se guarda"),
        Err(porque) => alloc::format!("ENV:{}: no se escribe ({})", rom_amiga::FICHERO, porque),
    }
}

/// Las filas de Ajustes > Caja Amiga: la ROM en uso, "Elegir ROM…", "Usar AROS" y, tras elegir, las de
/// `Home:Amiga/ROM`.
fn lineas_amiga(aj: &AjAmiga) -> Vec<String> {
    let elegido = |si: bool| if si { alloc::format!(" · {}", tr(32, "selected")) } else { String::new() };
    let en_uso = match &aj.eleccion {
        rom_amiga::Eleccion::Aros => String::from(tr(918, "AROS (the free one, default)")),
        rom_amiga::Eleccion::Rom(c) => match mide_rom(c) {
            Ok(t) if rom_amiga::largo_valido(t) => alloc::format!("{} ({})", c, rom_amiga::tamano_visible(t)),
            Ok(t) => trf(919, "{} · {} long: AROS is used", &[c, &rom_amiga::tamano_visible(t)]),
            Err(porque) => trf(920, "{} · {}: AROS is used", &[c, &porque]),
        },
    };
    let mut l = alloc::vec![trf(921, "Amiga ROM: {}", &[&en_uso])];
    if let Some(p) = &aj.problema {
        l[0].push_str(&alloc::format!(" ({})", p));
    }
    l.push(trf(922, "Choose ROM… (in {})", &[&rom_amiga::CAJON]));
    l.push(alloc::format!("{}{}", tr(923, "Use AROS"), elegido(aj.eleccion == rom_amiga::Eleccion::Aros)));
    if let Some(roms) = &aj.roms {
        if roms.is_empty() {
            l.push(trf(924, "There is nothing in {}: put your ROM there", &[&rom_amiga::CAJON]));
        }
        for (n, t) in roms {
            let camino = rom_amiga::camino_en_cajon(n);
            if rom_amiga::largo_valido(*t) {
                l.push(alloc::format!("{}{}", trf(925, "ROM: {} · {}", &[n, &rom_amiga::tamano_visible(*t)]), elegido(aj.eleccion == rom_amiga::Eleccion::Rom(camino))));
            } else {
                l.push(trf(926, "{} · {}: not a ROM (256 KB, 512 KB or 1 MB)", &[n, &rom_amiga::tamano_visible(*t)]));
            }
        }
    }
    l.into_iter().map(|f| f.replace('|', "¦")).collect()
}

/// La fila `k` de Ajustes > Caja Amiga: 1 enseña las ROM de `Home:Amiga/ROM`; 2 vuelve a AROS; las de las ROM la eligen
/// (si mide lo que una ROM). Lo que pasó, para la consola.
fn cambiar_amiga(aj: &mut AjAmiga, k: usize) -> Option<String> {
    match k {
        1 => {
            let roms = roms_en_cajon();
            let n = roms.len();
            aj.roms = Some(roms);
            Some(alloc::format!("elegir ROM: {} ficheros en {}", n, rom_amiga::CAJON))
        }
        2 => {
            aj.eleccion = rom_amiga::Eleccion::Aros;
            aj.problema = None;
            Some(alloc::format!("usar AROS; {}", guardar_rom_amiga(&aj.eleccion)))
        }
        k if k >= 3 => {
            let (n, _) = aj.roms.as_ref()?.get(k - 3)?.clone();
            let camino = rom_amiga::camino_en_cajon(&n);
            // Lo que mide ahora (pudo cambiar desde que se listó).
            match mide_rom(&camino) {
                Ok(t) if rom_amiga::largo_valido(t) => {
                    aj.eleccion = rom_amiga::Eleccion::Rom(camino.clone());
                    aj.problema = None;
                    Some(alloc::format!("ROM {} ({}); {}", camino, rom_amiga::tamano_visible(t), guardar_rom_amiga(&aj.eleccion)))
                }
                Ok(t) => Some(alloc::format!("{}: mide {}, no es una ROM; no se elige", camino, rom_amiga::tamano_visible(t))),
                Err(porque) => Some(alloc::format!("{}: {}; no se elige", camino, porque)),
            }
        }
        _ => None,
    }
}

/// Cómo se ven, en el idioma de quien está delante, un tema de sonido, un preajuste del ecualizador y el sonido
/// espacial (en el orden de `TEMAS_SONIDO_ID`, `PREAJUSTES_SONIDO_ID` y `ESPACIAL_ID`).
fn tema_sonido(k: usize) -> &'static str {
    match k {
        0 => tr(1070, "Crystal"),
        1 => tr(1071, "Soft"),
        _ => tr(1072, "Retro"),
    }
}
fn preajuste_sonido(k: usize) -> &'static str {
    match k {
        0 => tr(1073, "Flat"),
        1 => tr(1074, "Bass"),
        2 => tr(1075, "Treble"),
        3 => tr(1076, "Voice"),
        4 => tr(1077, "Rock"),
        5 => tr(1078, "Electronic"),
        6 => tr(1079, "Classical"),
        _ => tr(1080, "Night"),
    }
}
fn espacial(k: usize) -> &'static str {
    match k {
        0 => tr(1065, "off"),
        1 => tr(1081, "widen"),
        _ => tr(1082, "headphones"),
    }
}

/// Las filas de Ajustes > Sonido.
fn lineas_sonido(a: &AjSonido) -> Vec<String> {
    let latencia = match a.latencia {
        1 => tr(901, "for playing (64 frames, 1.3 ms)"),
        2 => tr(902, "saving (1,024 frames, 21 ms)"),
        _ => tr(903, "normal (256 frames, 5.3 ms)"),
    };
    alloc::vec![
        String::from(tr(904, "Open the Sound mixer")),
        trf(905, "Sound theme: {}", &[&tema_sonido(a.tema as usize % 3)]),
        trf(906, "System sounds: {}", &[&si_no(a.sonidos)]),
        trf(907, "Volume of the sounds: {} %", &[&a.volumen_sonidos]),
        trf(908, "Equalizer: {}", &[&preajuste_sonido(a.preajuste as usize % 8)]),
        trf(909, "Limiter: {}", &[&si_no(a.limitador)]),
        trf(910, "Spatial sound: {}", &[&espacial(a.espacial as usize % 3)]),
        trf(911, "Latency: {}", &[&latencia]),
        String::from(tr(912, "Try the notification sound")),
    ]
}

/// Cambia la fila `k` de Ajustes > Sonido (la opción siguiente) y lo guarda y lo dice al servicio. La 0 abre la ventana
/// "Sonido" y la última suena el aviso. Lo que pasó, para la consola.
fn cambiar_sonido(a: &mut AjSonido, k: usize) -> Option<String> {
    use dashos::protocolo::sonido as sp;
    match k {
        0 | 8 => {
            let l = llave_sonido();
            let w: &[u32] = if k == 0 { &[sp::VENTANA] } else { &[sp::SONAR, sp::SON_AVISO] };
            let b: Vec<u8> = w.iter().flat_map(|x| x.to_le_bytes()).collect();
            let r = if l != 0 { dashos::canal_pedir(l, &b, &[]) } else { -1 };
            return Some(alloc::format!("{}: {}", if k == 0 { "abrir la ventana Sonido" } else { "probar el aviso" }, r));
        }
        1 => a.tema = (a.tema + 1) % 3,
        2 => a.sonidos = !a.sonidos,
        3 => a.volumen_sonidos = VOLUMENES_SONIDOS[(VOLUMENES_SONIDOS.iter().position(|&v| v == a.volumen_sonidos).map_or(0, |i| i + 1)) % VOLUMENES_SONIDOS.len()],
        4 => a.preajuste = (a.preajuste + 1) % 8,
        5 => a.limitador = !a.limitador,
        6 => a.espacial = (a.espacial + 1) % 3,
        7 => a.latencia = (a.latencia + 1) % 3,
        _ => return None,
    }
    let antes = leer_ajuste(FICHERO_SONIDO).ok();
    let mut x = antes.as_deref().and_then(|b| kit::idioma::texto::Ajustes::leer(b).ok()).unwrap_or_else(|| {
        let mut x = kit::idioma::texto::Ajustes::nuevo();
        x.comentar(CABECERA_SONIDO);
        x
    });
    for (c, v) in a.a_pares() {
        let _ = x.poner(c, &v);
    }
    let usado = escribir_env(FICHERO_SONIDO, x.texto().as_bytes());
    let guardado = if usado.is_ok() { guardar_en_envarc(FICHERO_SONIDO) } else { -1 };
    let dicho = usar_sonido(a);
    Some(alloc::format!("{}: en ENV: {}; guardado: {}; al sonido: {}", FICHERO_SONIDO, usado.map_or_else(|e| e, |n| alloc::format!("{} bytes", n)), guardado, if dicho { "sí" } else { "no" }))
}

/// Las filas de la lista: "programa · servicio". Sin '|', que separa las filas (un nombre así no lo da `inicio`).
/// Sin nada concedido, una fila que lo dice (Quitar no hace nada en ella: no hay qué).
fn filas(lista: &[(String, String)]) -> String {
    if lista.is_empty() {
        return String::from(tr(84, "No program has been granted permissions"));
    }
    // En llano (pruebas de uso, vuelta 20: salía "caja-linux · maquinas"): el programa con su nombre visible y la frase
    // del permiso ("Linux box · start virtual machines (the Linux box)").
    let f: Vec<String> = lista
        .iter()
        .map(|(p, s)| alloc::format!("{} · {}", kit::textos::nombre_de_sonido(p), dashos::permisos_texto::frase(s).traducida(tr)).replace('|', "¦"))
        .collect();
    f.join("|")
}

/// La ventana, abierta en la categoría `categoria`, hasta que el usuario la cierra.
// ---------------------------------------------------------------------------------------------------------------
// S27, oleada 3: los ajustes de los avisos y el centro de control, en texto (`ENV:Desktop/notifications` y
// `ENV:Desktop/control-center`; S36, regla 1). El centro los lee (de `ENV:` o, sin él, de `ENVARC:`), los aplica en
// marcha y se los da a quien los usa: los de los avisos al servicio de avisos (que se los pasa a la barra), y el del
// centro de control al panel, por la puerta que este le dio ("cc vigilar"). Así el panel y la barra no leen ficheros.

const FICHERO_AVISOS: &str = "Desktop/notifications";
const FICHERO_CC: &str = "Desktop/control-center";
const CABECERA_CC: &str = "The control center (Settings > Control Center, or Edit in the panel itself). This file rules.\ncolumns: from 4 to 12. widgets: comma separated, each \"name width\" (in columns, in halves), with \"x height\" if not 1,\n\"small\" for a 48 px row and \"@column:row\" to pin its place. The names are DMS's:\nuser, settings, lock, power, edit, volumeSlider, brightnessSlider, wifi, bluetooth, audioOutput, audioInput, nightMode, darkMode,\ndoNotDisturb, idleInhibitor, battery, diskUsage, runningApps, wallpaper.";
/// La puerta del panel (una copia de su canal con el compositor), para darle el centro de control; 0 sin ella.
static PUERTA_PANEL: AtomicU32 = AtomicU32::new(0);
/// Lo que manda el centro por esa puerta, delante de la rejilla en bytes.
const CCFG: &[u8; 4] = b"CCFG";

/// El centro de control en uso (`ENV:`, o `ENVARC:`, o lo de serie). `Err` con el porqué si el fichero no vale (y
/// entonces, lo de serie).
fn leer_cc() -> Result<cc_rejilla::Rejilla, String> {
    let bytes = match leer_ajuste(FICHERO_CC) {
        Ok(b) => b,
        Err(e) if e == "no hay" => return Ok(cc_rejilla::Rejilla::de_serie()),
        Err(e) => return Err(e),
    };
    let x = kit::idioma::texto::Ajustes::leer(&bytes).map_err(|_| String::from("no es texto"))?;
    cc_rejilla::Rejilla::leer(x.valor("columns"), x.valor("widgets")).map_err(|e| alloc::format!("no se entiende ({:?})", e))
}

/// El texto del centro de control, sobre el que había (sus comentarios y lo demás se quedan).
fn texto_de_cc(r: &cc_rejilla::Rejilla) -> Vec<u8> {
    use kit::idioma::texto::Ajustes;
    let antes = leer_ajuste(FICHERO_CC).ok();
    let mut x = antes.as_deref().and_then(|b| Ajustes::leer(b).ok()).unwrap_or_else(|| {
        let mut x = Ajustes::nuevo();
        x.comentar(CABECERA_CC);
        x
    });
    let mut m = [0u8; 1024];
    let n = r.escribir(&mut m).unwrap_or(0);
    let _ = x.poner("columns", &alloc::format!("{}", r.columnas));
    let _ = x.poner("widgets", core::str::from_utf8(&m[..n]).unwrap_or(""));
    x.texto().into_bytes()
}

/// Da el centro de control al panel por su puerta (si la dio). El estado de escribir.
fn dar_cc_al_panel(r: &cc_rejilla::Rejilla) -> i64 {
    let puerta = PUERTA_PANEL.load(Ordering::Relaxed);
    if puerta == 0 {
        return -1;
    }
    let mut m = [0u8; 4 + 3 + 6 * cc_rejilla::MAX];
    m[..4].copy_from_slice(CCFG);
    let n = r.escribir_bytes(&mut m[4..]);
    let e = dar_por(puerta, &m[..4 + n]);
    if e == dashos::E_CERRADO {
        dashos::cerrar(puerta);
        PUERTA_PANEL.store(0, Ordering::Relaxed);
    }
    e
}

/// Pone el centro de control en `ENV:` (se ve ya: se lo da al panel) y, con `guardar`, también en `ENVARC:`. Lo que
/// pasó, para decirlo.
fn usar_cc(r: &cc_rejilla::Rejilla, guardar: bool) -> String {
    let usado = escribir_env(FICHERO_CC, &texto_de_cc(r));
    let guardado = if guardar && usado.is_ok() { Some(guardar_en_envarc(FICHERO_CC)) } else { None };
    let panel = dar_cc_al_panel(r);
    alloc::format!("en uso: {}; guardado: {}; al panel: {}", match usado {
        Ok(b) => alloc::format!("{} bytes", b),
        Err(e) => e,
    }, guardado.map_or(String::from("no"), |g| alloc::format!("{}", g)), panel)
}

/// Los ajustes de los avisos en uso. `Err` con el porqué si no valen (y entonces, los de serie).
/// Dónde salen los avisos, como se dice (el nombre del fichero es "top-center").
fn posicion_visible(p: avisos_ajustes::Posicion) -> &'static str {
    use avisos_ajustes::Posicion as P;
    match p {
        P::ArribaDerecha => tr(1183, "top right"),
        P::ArribaIzquierda => tr(1184, "top left"),
        P::ArribaCentro => tr(1185, "top center"),
        P::AbajoDerecha => tr(1186, "bottom right"),
        P::AbajoIzquierda => tr(1187, "bottom left"),
        P::AbajoCentro => tr(1188, "bottom center"),
    }
}

fn leer_ajustes_avisos() -> Result<avisos_ajustes::Ajustes, String> {
    let bytes = match leer_ajuste(FICHERO_AVISOS) {
        Ok(b) => b,
        Err(e) if e == "no hay" => return Ok(avisos_ajustes::Ajustes::DE_SERIE),
        Err(e) => return Err(e),
    };
    let x = kit::idioma::texto::Ajustes::leer(&bytes).map_err(|_| String::from("no es texto"))?;
    let mut a = avisos_ajustes::Ajustes::DE_SERIE;
    // Una clave que no vale no tira las demás: se dice y se queda la de serie.
    let mut malas = Vec::new();
    for c in avisos_ajustes::CLAVES {
        if let Some(v) = x.valor(c)
            && let Err(e) = a.poner(c, v)
        {
            malas.push(alloc::format!("{} ({})", c, e));
        }
    }
    if !malas.is_empty() {
        println!("  [centro] {}: no valen {}; se quedan las de serie", FICHERO_AVISOS, malas.join(", "));
    }
    Ok(a)
}

fn texto_de_avisos(a: &avisos_ajustes::Ajustes) -> Vec<u8> {
    use kit::idioma::texto::Ajustes;
    let antes = leer_ajuste(FICHERO_AVISOS).ok();
    let mut x = antes.as_deref().and_then(|b| Ajustes::leer(b).ok()).unwrap_or_else(|| {
        let mut x = Ajustes::nuevo();
        x.comentar(avisos_ajustes::CABECERA);
        x
    });
    for c in avisos_ajustes::CLAVES {
        let mut b = [0u8; 40];
        let n = a.valor(c, &mut b);
        let _ = x.poner(c, core::str::from_utf8(&b[..n]).unwrap_or(""));
    }
    x.texto().into_bytes()
}

/// La puerta de la barra (una copia de su canal con el compositor) para darle los ajustes de los avisos; 0 sin ella.
static PUERTA_AVISOS_BARRA: AtomicU32 = AtomicU32::new(0);
const AVAJ: &[u8; 4] = b"AVAJ";

/// Da los ajustes de los avisos a la barra por su puerta (la barra se los pasa al servicio de avisos). El estado.
fn dar_ajustes_a_avisos(a: &avisos_ajustes::Ajustes) -> i64 {
    let puerta = PUERTA_AVISOS_BARRA.load(Ordering::Relaxed);
    if puerta == 0 {
        return -1;
    }
    let mut m = [0u8; 4 + avisos_ajustes::LARGO];
    m[..4].copy_from_slice(AVAJ);
    let n = a.escribir(&mut m[4..]);
    let e = dar_por(puerta, &m[..4 + n]);
    if e == dashos::E_CERRADO {
        dashos::cerrar(puerta);
        PUERTA_AVISOS_BARRA.store(0, Ordering::Relaxed);
    }
    e
}

fn usar_avisos(a: &avisos_ajustes::Ajustes, guardar: bool) -> String {
    let usado = escribir_env(FICHERO_AVISOS, &texto_de_avisos(a));
    let guardado = if guardar && usado.is_ok() { Some(guardar_en_envarc(FICHERO_AVISOS)) } else { None };
    let barra = dar_ajustes_a_avisos(a);
    alloc::format!("en uso: {}; guardado: {}; a la barra: {}", match usado {
        Ok(b) => alloc::format!("{} bytes", b),
        Err(e) => e,
    }, guardado.map_or(String::from("no"), |g| alloc::format!("{}", g)), barra)
}

/// Lo de `ENV:` cambió (o se arranca): se leen los dos y se dan a quien los usa, si son otros que los que se dieron.
fn aplicar_avisos_y_cc(dados: &mut (Option<avisos_ajustes::Ajustes>, Option<cc_rejilla::Rejilla>)) {
    match leer_ajustes_avisos() {
        Ok(a) if dados.0 != Some(a) => {
            println!("  [centro] avisos en marcha: emergentes {}, animación {} ms; a la barra: {}", a.posicion.nombre(), a.animacion_ms, dar_ajustes_a_avisos(&a));
            dados.0 = Some(a);
        }
        Ok(_) => {}
        // Unión de union-dms: si se quitó el de `ENV:` y lo de debajo (`ENVARC:`, la de fábrica) no vale, lo de serie,
        // como al arrancar ("vuelven al quitar el fichero"); si lo que no vale es lo de `ENV:`, lo que había.
        Err(e) if !ajuste_en_env(FICHERO_AVISOS) && dados.0 != Some(avisos_ajustes::Ajustes::DE_SERIE) => {
            let a = avisos_ajustes::Ajustes::DE_SERIE;
            println!("  [centro] {}: {}; lo de serie (no está en ENV:)", FICHERO_AVISOS, e);
            println!("  [centro] avisos en marcha: emergentes {}, animación {} ms; a la barra: {}", a.posicion.nombre(), a.animacion_ms, dar_ajustes_a_avisos(&a));
            dados.0 = Some(a);
        }
        Err(e) => println!("  [centro] {}: {}; se quedan los que había", FICHERO_AVISOS, e),
    }
    match leer_cc() {
        Ok(r) if dados.1.map(|d| (d.columnas, d.puestos().to_vec())) != Some((r.columnas, r.puestos().to_vec())) => {
            println!("  [centro] centro de control en marcha: {} mosaicos en {} columnas; al panel: {}", r.n, r.columnas, dar_cc_al_panel(&r));
            dados.1 = Some(r);
        }
        Ok(_) => {}
        Err(e) if !ajuste_en_env(FICHERO_CC) => {
            let r = cc_rejilla::Rejilla::de_serie();
            if dados.1.map(|d| (d.columnas, d.puestos().to_vec())) != Some((r.columnas, r.puestos().to_vec())) {
                println!("  [centro] {}: {}; el de serie (no está en ENV:)", FICHERO_CC, e);
                println!("  [centro] centro de control en marcha: {} mosaicos en {} columnas; al panel: {}", r.n, r.columnas, dar_cc_al_panel(&r));
                dados.1 = Some(r);
            }
        }
        Err(e) => println!("  [centro] {}: {}; se queda el que había", FICHERO_CC, e),
    }
}

/// Las filas de Ajustes > Avisos (Intro cambia una a la siguiente opción).
fn lineas_avisos(a: &avisos_ajustes::Ajustes) -> Vec<String> {
    let tiempo = |ms: u32| if ms == 0 { String::from(tr(210, "until closed")) } else { alloc::format!("{} s", ms / 1000) };
    let horario = match a.horario {
        Some(h) => alloc::format!("{:02}:{:02} a {:02}:{:02}", h.desde / 60, h.desde % 60, h.hasta / 60, h.hasta % 60),
        None => String::from(tr(211, "no schedule")),
    };
    alloc::vec![
        trf(212, "Where they appear: {}", &[&posicion_visible(a.posicion)]),
        trf(213, "Animation: {} ms", &[&a.animacion_ms]),
        trf(214, "Time for normal notifications: {}", &[&tiempo(a.tiempos_ms[1])]),
        trf(215, "Time for urgent ones: {}", &[&tiempo(a.tiempos_ms[2])]),
        trf(216, "Time bar: {}", &[&si_no(a.barra_tiempo)]),
        trf(217, "Urgent ones show in do not disturb: {}", &[&si_no(a.urgentes_pasan)]),
        trf(218, "Scheduled do not disturb: {}", &[&horario]),
        trf(219, "No text in popups: {}", &[&si_no(a.privado)]),
        trf(220, "A click on the notification runs its action: {}", &[&si_no(a.cuerpo_hace_accion)]),
        trf(221, "Days in the history: {}", &[&if a.dias_historial == 0 { String::from(tr(222, "always")) } else { alloc::format!("{}", a.dias_historial) }]),
    ]
}

/// Cambia la fila `k` de Avisos a la siguiente opción. `false` si no hay tal fila.
fn cambiar_avisos(a: &mut avisos_ajustes::Ajustes, k: usize) -> bool {
    use avisos_ajustes::Posicion as P;
    let siguiente = |v: u32, opciones: &[u32]| opciones[(opciones.iter().position(|&x| x == v).map_or(0, |i| i + 1)) % opciones.len()];
    match k {
        0 => {
            let orden = [P::ArribaCentro, P::ArribaDerecha, P::ArribaIzquierda, P::AbajoCentro, P::AbajoDerecha, P::AbajoIzquierda];
            a.posicion = orden[(orden.iter().position(|&p| p == a.posicion).unwrap_or(0) + 1) % orden.len()];
        }
        1 => a.animacion_ms = siguiente(a.animacion_ms as u32, &[0, 200, 400, 800]) as u16,
        2 => a.tiempos_ms[1] = siguiente(a.tiempos_ms[1], &[3000, 5000, 8000, 10000, 0]),
        3 => a.tiempos_ms[2] = siguiente(a.tiempos_ms[2], &[0, 10000, 30000]),
        4 => a.barra_tiempo = !a.barra_tiempo,
        5 => a.urgentes_pasan = !a.urgentes_pasan,
        6 => {
            a.horario = match a.horario.map(|h| h.desde) {
                None => Some(avisos_ajustes::Horario { desde: 22 * 60, hasta: 7 * 60, dias: avisos_ajustes::TODOS_LOS_DIAS }),
                Some(d) if d == 22 * 60 => Some(avisos_ajustes::Horario { desde: 23 * 60, hasta: 8 * 60, dias: avisos_ajustes::TODOS_LOS_DIAS }),
                _ => None,
            }
        }
        7 => a.privado = !a.privado,
        8 => a.cuerpo_hace_accion = !a.cuerpo_hace_accion,
        9 => a.dias_historial = siguiente(a.dias_historial as u32, &[1, 3, 7, 14, 30, 0]) as u16,
        _ => return false,
    }
    true
}

/// Las filas de Ajustes > Centro de control: cada mosaico con su ancho (Intro lo cambia; Quitar lo quita; Subir y Bajar
/// lo mueven), los que se pueden añadir (Intro lo añade) y volver a lo de serie.
fn lineas_cc(r: &cc_rejilla::Rejilla) -> Vec<String> {
    let mut l: Vec<String> = r.puestos().iter().enumerate().map(|(k, p)| {
        let d = p.def();
        let ancho = if p.w2 % 2 == 0 { alloc::format!("{}", p.w2 / 2) } else { alloc::format!("{}{}5", p.w2 / 2, kit::textos::decimal()) };
        let mut t = if p.w2 == 2 { trf(1182, "{}. {} · 1 column", &[&(k + 1), &d.nombre]) } else { trf(230, "{}. {} · {} columns", &[&(k + 1), &d.nombre, &ancho]) };
        if p.pequeno {
            t.push_str(tr(231, " · small"));
        }
        if !d.disponible {
            t.push_str(tr(232, " · not available yet"));
        }
        t
    }).collect();
    for d in cc_rejilla::CATALOGO.iter().filter(|d| !r.puestos().iter().any(|p| p.def().id == d.id)) {
        l.push(trf(233, "Add: {}", &[&d.nombre]));
    }
    l.push(trf(234, "Columns: {}", &[&r.columnas]));
    l.push(String::from(tr(235, "Back to defaults")));
    l
}

/// Intro en la fila `k` de Centro de control. Lo que se hizo, si algo.
fn cambiar_cc(r: &mut cc_rejilla::Rejilla, k: usize) -> Option<String> {
    if k < r.n {
        // El ancho: 1, 2, 4, 8 columnas (o lo que quepa) y vuelta.
        let p = r.puestos[k];
        let anchos = [2u8, 4, 8, 10, 16];
        let siguiente = anchos.iter().copied().find(|&w| w > p.w2).unwrap_or(2);
        r.ancho(k, siguiente);
        return Some(alloc::format!("{}: {} columnas", p.def().id, r.puestos[k].w2 as f32 / 2.0));
    }
    let faltan: Vec<usize> = (0..cc_rejilla::CATALOGO.len()).filter(|&d| !r.puestos().iter().any(|p| p.def as usize == d)).collect();
    let i = k - r.n;
    if let Some(&d) = faltan.get(i) {
        return r.anadir(d).then(|| alloc::format!("añadido {}", cc_rejilla::CATALOGO[d].id));
    }
    match i - faltan.len() {
        0 => {
            r.columnas = if r.columnas >= cc_rejilla::MAX_COLUMNAS { cc_rejilla::MIN_COLUMNAS } else { r.columnas + 1 };
            Some(alloc::format!("{} columnas", r.columnas))
        }
        1 => {
            *r = cc_rejilla::Rejilla::de_serie();
            Some(String::from("lo de serie"))
        }
        _ => None,
    }
}

/// S27, oleada 3: si en la ventana se cambiaron los avisos o el centro de control (están en `ENV:`; al cerrar, se guardan).
static CAMBIO_AVISOS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static CAMBIO_CC: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// La ventana de Ajustes, abierta en `categoria`, hasta que se cierra. Mientras, se atiende el canal; si llega otro
/// "abrir", pasa a esa categoría y su llave va a `respuestas` (se contesta al cerrar).
fn ventana(categoria: usize, ce: &mut Centro, respuestas: &mut Vec<u32>) {
    // S27: cerrar es Guardar. Lo que se cambió en Apariencia y no se guardó ni se dejó en uso (Usar), al cerrar se guarda.
    let mut pendiente = false;
    ventana_dentro(categoria, ce, respuestas, &mut pendiente);
    // Sin ventana, el hilo del canal ya no toca su puerta (despierta al bucle principal).
    poner_puerta(0);
    if pendiente {
        println!("  [centro] al cerrar, la apariencia se guarda en ENVARC:: {}", guardar_en_envarc(FICHERO_TEMA));
    }
    if BARRA_PENDIENTE.swap(false, Ordering::Relaxed) {
        println!("  [centro] al cerrar, las barras se guardan en ENVARC:: {}", guardar_en_envarc(FICHERO_BARRA));
    }
    if CAMBIO_AVISOS.swap(false, Ordering::Relaxed) {
        println!("  [centro] al cerrar, los avisos se guardan en ENVARC:: {}", guardar_en_envarc(FICHERO_AVISOS));
    }
    if CAMBIO_CC.swap(false, Ordering::Relaxed) {
        println!("  [centro] al cerrar, el centro de control se guarda en ENVARC:: {}", guardar_en_envarc(FICHERO_CC));
    }
    adios_al_compositor();
    dashos::memoria_quitar(VA);
    dashos::memoria_quitar(VA_2);
    println!("  [centro] cerrado");
}

fn ventana_dentro(categoria: usize, ce: &mut Centro, respuestas: &mut Vec<u32>, pendiente: &mut bool) -> Option<()> {
    // Con una puerta: por ella el hilo del canal despierta al bucle de la ventana cuando llega algo.
    let (mut c, puerta) = Cliente::conectar_con_puerta(MARCA_PUERTA)?;
    poner_puerta(puerta);
    let globales = c.globales()?;
    let global = |n: &str| globales.iter().find(|g| g.1 == n).map(|g| g.0);
    // Los menús, por si hay que ponerlos en el compositor con la ventana abierta (se enlazan la primera vez).
    let gm = global("dashos_menus_v1");
    let mut menus_enlazado = false;
    let (Some(gc), Some(gs), Some(gx), Some(ga)) =
        (global("wl_compositor"), global("wl_shm"), global("xdg_wm_base"), global("wl_seat"))
    else {
        return None;
    };
    // Todas las pantallas (multimonitor): un `wl_output` por cada una.
    let gps: Vec<u32> = globales.iter().filter(|g| g.1 == "wl_output").map(|g| g.0).take(MAX_PANTALLAS).collect();
    let gt = global("dashos_tema_v1");
    let gd = global("zxdg_decoration_manager_v1");
    // La versión del tema que se enlaza: la 2 trae los esquemas (C3).
    // La 3, el aspecto de los programas de las cajas (S26).
    // La 9, los cursores (2026-12-09). El centro no mira los eventos de este objeto: ninguno le estorba.
    // La 11 (S58), los efectos.
    let version_tema = globales.iter().find(|g| g.1 == "dashos_tema_v1").map_or(1, |g| g.2.min(11));
    // S52: si el compositor sabe de Ajustes > Ventanas (la versión 8).
    let con_ventanas = globales.iter().any(|g| g.1 == "dashos_tema_v1" && g.2 >= 8);
    let mut pantalla: Vec<Pantalla> = Vec::new();
    let mut lista = concedidos();
    let mut arbol = Arbol::new();
    let nombres: Vec<&str> = (0..CATEGORIAS.len()).map(nombre_categoria).collect();
    let lado = arbol.crear(Lista, &[
        (atr::OPCIONES, Valor::Texto(nombres.join("|"))),
        (atr::FILAS, Valor::Int(CATEGORIAS.len() as i64)),
        (atr::VALOR, Valor::Int(categoria as i64)),
        // S55: a su ancho; lo que sobra, para el contenido.
        (atr::PESO, Valor::Int(0)),
        // La de navegación de Material 3: sin contenedor y la categoría elegida en una píldora, con su icono.
        (atr::ESTILO, Valor::Int(1)),
        (atr::ICONOS, Valor::Texto(ICONOS_CATEGORIAS.map(|s| s.trazado()).join("|"))),
    ]);
    // S55: la lista de categorías y lo de la derecha se desplazan cada uno por su lado (lo que no quepa en la ventana).
    // Lo que piden de alto como mínimo (con menos no se ve nada útil); lo que no quepa, a desplazarse.
    let d_lado = arbol.crear(Desplazable, &[(atr::MINIMO, Valor::Int(200))]);
    let d_der = arbol.crear(Desplazable, &[(atr::MINIMO, Valor::Int(200))]);
    // S55: los marcos con título de cada parte (la tarjeta de Material 3, el grupo con marco de MUI).
    let rq_tema = arbol.crear(Recuadro, &[(atr::TEXTO, Valor::Texto(tr(996, "Theme").into()))]);
    let rq_cajas = arbol.crear(Recuadro, &[(atr::TEXTO, Valor::Texto(tr(997, "Boxes").into()))]);
    let rq_fondos = arbol.crear(Recuadro, &[(atr::TEXTO, Valor::Texto(tr(998, "Wallpapers and icons").into()))]);
    let rq_mosaicos = arbol.crear(Recuadro, &[(atr::TEXTO, Valor::Texto(tr(999, "Quick panel tiles").into()))]);
    // El marco de la lista con su barra de botones (Permisos, Monitor, Cuentas), sin título.
    let rq_lista = arbol.crear(Recuadro, &[]);
    // (sin peso: lo que sobre es para lo que crece, como la lista; el hueco solo empuja los botones abajo)
    let relleno = arbol.crear(Hueco, &[(atr::PESO, Valor::Int(0))]);
    // Apariencia (2026-12-01): sus controles, creados antes que la lista y los botones: Tab va en el orden en que se
    // crearon (de la lista de la izquierda al modo, el color, la paleta, las cajas, la escala, la memoria y la lista).
    let ap_modo_t = arbol.crear(Texto, &[(atr::TEXTO, Valor::Texto(tr(929, "Mode").into()))]);
    let ap_color_t = arbol.crear(Texto, &[(atr::TEXTO, Valor::Texto(tr(930, "Accent color").into()))]);
    let ap_modo = arbol.crear(Segmentado, &[(atr::OPCIONES, Valor::Texto(alloc::format!("{}|{}", tr(33, "Light mode"), tr(34, "Dark mode")))), (atr::VALOR, Valor::Int(0))]);
    let ap_color = arbol.crear(Muestras, &[(atr::OPCIONES, Valor::Texto(COLORES[..ACENTOS_SUELTOS].iter().map(|c| alloc::format!("{:06x}", c.1 & 0xff_ffff)).collect::<Vec<_>>().join("|"))), (atr::VALOR, Valor::Int(0))]);
    let ap_fondo = arbol.crear(Interruptor, &[(atr::ETIQUETA, Valor::Texto(tr(36, "Wallpaper palette").into())), (atr::VALOR, Valor::Bool(false))]);
    // El cursor (2026-12-09): el estilo (Amiga, del tema o uno de los temas instalados) y el tamaño.
    let temas_cursor = temas_cursores();
    let mut estilos_cursor = alloc::vec![String::from(tr(1004, "Amiga")), String::from(tr(1005, "Theme color"))];
    estilos_cursor.extend(temas_cursor.iter().cloned());
    let ap_cursor = arbol.crear(Ciclo, &[(atr::OPCIONES, Valor::Texto(estilos_cursor.join("|"))), (atr::VALOR, Valor::Int(0)), (atr::ETIQUETA, Valor::Texto(tr(1006, "Pointer").into()))]);
    let ap_cursor_tam = arbol.crear(Ciclo, &[(atr::OPCIONES, Valor::Texto(alloc::format!("{}|{}|{}", tr(1007, "Normal"), tr(1008, "Large"), tr(1009, "Very large")))), (atr::VALOR, Valor::Int(0)), (atr::ETIQUETA, Valor::Texto(tr(1010, "Pointer size").into()))]);
    let ap_cajas = arbol.crear(Interruptor, &[(atr::ETIQUETA, Valor::Texto(tr(38, "Sandboxed programs: DashOS look").into())), (atr::VALOR, Valor::Bool(true))]);
    let ap_escala = arbol.crear(Ciclo, &[(atr::OPCIONES, Valor::Texto(ESCALAS_AMIGA.iter().map(|&e| escala_visible(e)).collect::<Vec<_>>().join("|"))), (atr::VALOR, Valor::Int(0)), (atr::ETIQUETA, Valor::Texto(tr(927, "Scale Amiga windows").into()))]);
    let ap_memoria = arbol.crear(Ciclo, &[(atr::OPCIONES, Valor::Texto(MEMORIAS_AMIGA.iter().map(|m| alloc::format!("{} MB", m)).collect::<Vec<_>>().join("|"))), (atr::VALOR, Valor::Int(0)), (atr::ETIQUETA, Valor::Texto(tr(928, "Amiga sandbox memory").into()))]);
    let ap_linux = arbol.crear(Ciclo, &[(atr::OPCIONES, Valor::Texto(TOPES_LINUX.iter().map(|&m| if m == 0 { String::from(tr(932, "Automatic")) } else { alloc::format!("{} MB", m) }).collect::<Vec<_>>().join("|"))), (atr::VALOR, Valor::Int(0)), (atr::ETIQUETA, Valor::Texto(tr(931, "Linux sandbox limit").into()))]);
    // Material 3: la categoría como título y su explicación como texto secundario; Quitar, tonal; Cerrar, de texto.
    let titulo = arbol.crear(Texto, &[(atr::TEXTO, Valor::Texto(String::new())), (atr::ESTILO, Valor::Int(1))]);
    let explica = arbol.crear(Texto, &[(atr::TEXTO, Valor::Texto(String::new())), (atr::ESTILO, Valor::Int(2)), (atr::PARTIR, Valor::Bool(true))]);
    let permisos = arbol.crear(Lista, &[(atr::OPCIONES, Valor::Texto(String::new())), (atr::FILAS, Valor::Int(4)), (atr::VALOR, Valor::Int(-1))]);
    // El selector de fondos, con sus miniaturas, a la vista (pruebas de uso, vuelta 22: era la última fila de una lista de
    // nombres de fichero, debajo de veinte fondos). Debajo de la lista y creado después de ella: el kit
    // sigue con Tab el orden en que se crean los controles, y así las cuentas de Tab de antes (la prueba de arranque llega
    // con ellas al modo, a las muestras y a la lista) no cambian.
    // Su marca no empieza por "ap-": esas las toma Apariencia como filas.
    let ap_selector = arbol.crear(Boton, &[(atr::TEXTO, Valor::Texto(tr(1193, "Choose wallpaper…").into())), (atr::ESTILO, Valor::Int(1))]);
    // S50: las tarjetas de los temas (creadas aquí por lo mismo que el selector: las cuentas de Tab).
    let ap_tema = arbol.crear(kit::tarjetas::Tarjetas, &[
        (atr::OPCIONES, Valor::Texto(TEMAS.iter().enumerate().map(|(k, t)| alloc::format!("{};{:06x};{}", nombre_tema(k), t.0 & 0xff_ffff, t.1 as u32)).collect::<Vec<_>>().join("|"))),
        (atr::VALOR, Valor::Int(-1)),
    ]);
    // S55: Centro de control: cambiar el ancho del mosaico elegido, añadir uno, las columnas y volver a lo de serie.
    let cc_ancho = arbol.crear(Boton, &[(atr::TEXTO, Valor::Texto(tr(1000, "Width").into())), (atr::ESTILO, Valor::Int(2))]);
    let cc_anadir = arbol.crear(Ciclo, &[(atr::OPCIONES, Valor::Texto(String::new())), (atr::VALOR, Valor::Int(0)), (atr::ETIQUETA, Valor::Texto(tr(1001, "Add to panel").into())), (atr::PESO, Valor::Int(0))]);
    let cc_anadir_b = arbol.crear(Boton, &[(atr::TEXTO, Valor::Texto(tr(1002, "Add").into())), (atr::ESTILO, Valor::Int(1))]);
    let cc_columnas = arbol.crear(Ciclo, &[
        (atr::OPCIONES, Valor::Texto((cc_rejilla::MIN_COLUMNAS..=cc_rejilla::MAX_COLUMNAS).map(|c| alloc::format!("{}", c)).collect::<Vec<_>>().join("|"))),
        (atr::VALOR, Valor::Int(0)),
        (atr::ETIQUETA, Valor::Texto(tr(1003, "Columns").into())),
        (atr::PESO, Valor::Int(0)),
    ]);
    let cc_serie = arbol.crear(Boton, &[(atr::TEXTO, Valor::Texto(tr(235, "Back to defaults").into())), (atr::ESTILO, Valor::Int(2))]);
    // Ajustes > Barra: el editor de las zonas (no mide nada en las demás categorías).
    let editor = arbol.crear(barra_editor::EditorBarra, &[(barra_editor::ACTIVO, Valor::Bool(false)), (barra_editor::ANADIR, Valor::Int(-1))]);
    let quitar = arbol.crear(Boton, &[(atr::TEXTO, Valor::Texto(tr(85, "Remove").into())), (atr::ESTILO, Valor::Int(1))]);
    let cerrar = arbol.crear(Boton, &[(atr::TEXTO, Valor::Texto(tr(86, "Close").into())), (atr::ESTILO, Valor::Int(2))]);
    // Ajustes en texto: Usar y Cancelar (Guardar es el botón de Quitar en Apariencia), como en las Prefs del Amiga.
    let usar = arbol.crear(Boton, &[(atr::TEXTO, Valor::Texto(tr(97, "Use").into())), (atr::ESTILO, Valor::Int(2))]);
    let cancelar = arbol.crear(Boton, &[(atr::TEXTO, Valor::Texto(tr(98, "Cancel").into())), (atr::ESTILO, Valor::Int(2))]);
    let marca = arbol.crear(Texto, &[(atr::TEXTO, Valor::Texto(String::new()))]);
    arbol.notificar(quitar, atr::CLIC, Cuando::Igual(Valor::Bool(true)), marca, atr::TEXTO, Que::Fijo(Valor::Texto("quitar".into())));
    arbol.notificar(permisos, atr::DOBLE, Cuando::Igual(Valor::Bool(true)), marca, atr::TEXTO, Que::Fijo(Valor::Texto("elegir".into())));
    arbol.notificar(cerrar, atr::CLIC, Cuando::Igual(Valor::Bool(true)), marca, atr::TEXTO, Que::Fijo(Valor::Texto("cerrar".into())));
    arbol.notificar(usar, atr::CLIC, Cuando::Igual(Valor::Bool(true)), marca, atr::TEXTO, Que::Fijo(Valor::Texto("usar".into())));
    arbol.notificar(cancelar, atr::CLIC, Cuando::Igual(Valor::Bool(true)), marca, atr::TEXTO, Que::Fijo(Valor::Texto("cancelar".into())));
    // Rama `cuentas-2`: en Cuentas, el nombre para una cuenta nueva o un grupo, y el botón de los grupos.
    let campo = arbol.crear(Campo, &[(atr::TEXTO, Valor::Texto(String::new())), (atr::ETIQUETA, Valor::Texto(tr(114, "Name (new account or group)").into()))]);
    let grupo = arbol.crear(Boton, &[(atr::TEXTO, Valor::Texto(tr(115, "Group").into())), (atr::ESTILO, Valor::Int(2))]);
    arbol.notificar(grupo, atr::CLIC, Cuando::Igual(Valor::Bool(true)), marca, atr::TEXTO, Que::Fijo(Valor::Texto("grupo".into())));
    for (o, que) in [(cc_ancho, "cc-ancho"), (cc_anadir_b, "cc-anadir"), (cc_serie, "cc-serie"), (ap_selector, "selector-fondos")] {
        arbol.notificar(o, atr::CLIC, Cuando::Igual(Valor::Bool(true)), marca, atr::TEXTO, Que::Fijo(Valor::Texto(que.into())));
    }
    arbol.notificar(cc_columnas, atr::VALOR, Cuando::Siempre, marca, atr::TEXTO, Que::Fijo(Valor::Texto("cc-columnas".into())));
    // Apariencia con controles de verdad (lo pidió el usuario el 2026-12-01): cada uno, al cambiar, deja su nombre en la
    // marca y el bucle hace lo de su fila (`ap-*`).
    for (o, que) in [(ap_modo, "ap-modo"), (ap_color, "ap-color"), (ap_tema, "ap-tema"), (ap_fondo, "ap-fondo"), (ap_cursor, "ap-cursor"), (ap_cursor_tam, "ap-cursor-tam"), (ap_cajas, "ap-cajas"), (ap_escala, "ap-escala"), (ap_memoria, "ap-memoria"), (ap_linux, "ap-linux")] {
        arbol.notificar(o, atr::VALOR, Cuando::Siempre, marca, atr::TEXTO, Que::Fijo(Valor::Texto(que.into())));
    }
    // Los controles de Apariencia, como están la apariencia y las cajas (solo lo que cambia; lo que dejen en la marca
    // se borra: no es del usuario).
    let sincronizar = |i: &mut Interfaz, ap: &Apariencia, cajas: &Ajuste| {
        let valores = [
            (ap_modo, Valor::Int(ap.oscuro as i64)),
            (ap_color, Valor::Int(if ap.color < ACENTOS_SUELTOS { ap.color as i64 } else { -1 })),
            (ap_tema, Valor::Int(tarjeta_de(ap) as i64)),
            (ap_fondo, Valor::Bool(ap.color == DEL_FONDO)),
            (ap_cursor, Valor::Int(match ap.cursor.estilo {
                2 => temas_cursor.iter().position(|t| t == ap.cursor.tema()).map_or(0, |k| k as i64 + 2),
                k => k as i64,
            })),
            (ap_cursor_tam, Valor::Int(ap.cursor.tamano as i64)),
            (ap_cajas, Valor::Bool(cajas.general == Aspecto::Dashos)),
            (ap_escala, Valor::Int(ESCALAS_AMIGA.iter().position(|&e| e == cajas.escala_de_caja(Caja::Amiga)).unwrap_or(0) as i64)),
            (ap_memoria, Valor::Int(MEMORIAS_AMIGA.iter().position(|&m| m == cajas.memoria_de_caja(Caja::Amiga)).unwrap_or(2) as i64)),
            (ap_linux, Valor::Int(TOPES_LINUX.iter().position(|&m| m == tope_linux(cajas)).unwrap_or(0) as i64)),
        ];
        for (o, v) in valores {
            if i.arbol.leer(o, atr::VALOR) != Some(&v) {
                i.arbol.poner(o, atr::VALOR, v);
            }
        }
        i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
    };
    // S55: la ventana por cajas, como en MUI o GTK. A la izquierda, las categorías (se desplazan si no caben); a la
    // derecha, la categoría: su título, su explicación (partida en líneas) y lo suyo, que se desplaza entero; y abajo, fuera
    // de lo que se desplaza, los botones de la ventana. Los botones que actúan sobre una lista van con ella, en su marco
    // (Permisos, Monitor, Cuentas, Centro de control), y bajan de línea si no caben.
    let raiz_de = |cat: usize| {
        let objs = |v: &[kit::objetos::Obj]| v.iter().map(|&o| Hijo::Obj(o)).collect::<Vec<Hijo>>();
        let barra = |v: &[kit::objetos::Obj]| Hijo::Flujo { al_final: true, hijos: objs(v) };
        let mut columna = alloc::vec![Hijo::Obj(titulo), Hijo::Obj(explica)];
        match cat {
            APARIENCIA => {
                columna.push(Hijo::Recuadro(rq_tema, Box::new(Hijo::Columna(alloc::vec![
                    Hijo::Obj(ap_tema),
                    Hijo::Obj(ap_modo_t),
                    Hijo::Obj(ap_modo),
                    Hijo::Obj(ap_color_t),
                    Hijo::Obj(ap_color),
                    Hijo::Obj(ap_fondo),
                    Hijo::Flujo { al_final: false, hijos: objs(&[ap_cursor, ap_cursor_tam]) },
                ]))));
                columna.push(Hijo::Recuadro(rq_cajas, Box::new(Hijo::Columna(alloc::vec![
                    Hijo::Obj(ap_cajas),
                    Hijo::Flujo { al_final: false, hijos: objs(&[ap_escala, ap_memoria, ap_linux]) },
                ]))));
                columna.push(Hijo::Recuadro(rq_fondos, Box::new(Hijo::Columna(alloc::vec![Hijo::Obj(permisos), Hijo::Flujo { al_final: false, hijos: objs(&[ap_selector]) }]))));
            }
            PERMISOS | MONITOR_SIS => columna.push(Hijo::Recuadro(rq_lista, Box::new(Hijo::Columna(alloc::vec![Hijo::Obj(permisos), barra(&[quitar])])))),
            // Rama `cuentas-2`: la lista de cuentas, el nombre para una cuenta nueva o un grupo, y Crear, Grupo y Borrar.
            CUENTAS => columna.push(Hijo::Recuadro(rq_lista, Box::new(Hijo::Columna(alloc::vec![Hijo::Obj(permisos), Hijo::Obj(campo), barra(&[cancelar, grupo, quitar])])))),
            PANEL_CC => {
                columna.push(Hijo::Recuadro(rq_mosaicos, Box::new(Hijo::Columna(alloc::vec![Hijo::Obj(permisos), barra(&[cc_ancho, cancelar, usar, quitar])]))));
                columna.push(Hijo::Flujo { al_final: false, hijos: objs(&[cc_anadir, cc_anadir_b, cc_columnas, cc_serie]) });
            }
            // Unión de `dms-barra`: el editor de la barra bajo la lista de barras.
            BARRA_CAT => columna.extend(objs(&[permisos, editor])),
            _ => columna.push(Hijo::Obj(permisos)),
        }
        columna.push(Hijo::Obj(relleno));
        // Ajustes en texto (Apariencia, Barra): Cancelar, Usar y Guardar, como en las Prefs del Amiga.
        let abajo = match cat {
            APARIENCIA | BARRA_CAT => barra(&[cancelar, usar, quitar, cerrar]),
            CUENTAS => barra(&[usar, cerrar]),
            _ => barra(&[cerrar]),
        };
        Hijo::Fila(alloc::vec![
            Hijo::Desplazar(d_lado, Box::new(Hijo::Obj(lado))),
            Hijo::Columna(alloc::vec![Hijo::Desplazar(d_der, Box::new(Hijo::Columna(columna))), abajo]),
        ])
    };
    let raiz = raiz_de(categoria);
    let mut i = Interfaz::new(arbol, raiz, Tema::CLARO);
    // Material 3: esquinas redondeadas (el búfer es ARGB); maximizada, en ángulo recto. 24 de margen.
    i.esquinas = kit::tema::RADIO_VENTANA;
    i.margen = 24;
    i.foco = Some(permisos);
    // Lo de la derecha según la categoría.
    let mut cat = categoria;
    // La apariencia en uso (la de `ENV:`, o la elegida antes de entrar nadie) y la de al abrir, para Cancelar.
    let mut ap = ce.uso;
    let al_abrir = ce.uso;
    println!("  [centro] apariencia en uso: {}, color {}", ap.modo(), ap.nombre());
    // S26: el aspecto de los programas de las cajas; si no hay o no se entiende, el de serie (todo como DashOS).
    let mut cajas = match leer_cajas() {
        Ok(a) => a,
        Err(porque) => {
            if porque != "no hay" {
                println!("  [centro] aspecto de las cajas guardado: {}; se queda el de serie", porque);
            }
            Ajuste::DE_SERIE
        }
    };
    // S3: el tope de la caja Amiga lo pone el kernel, desde su ajuste; `sesiones` no lee Prefs del usuario: se lo dice el
    // centro (al cambiarlo, también).
    cajas_al_dia(&cajas);
    // Los controles de Apariencia, desde el principio como están (pruebas de uso, vuelta 21: abierta por "abrir apariencia",
    // salía "Light mode", violeta y 64 MB con el escritorio en oscuro; solo se ponían al cambiar de categoría, y Guardar
    // habría dejado el tema de fábrica).
    sincronizar(&mut i, &ap, &cajas);
    // Los fondos de las filas de Apariencia, en su orden.
    let mut lista_fondos: Vec<String> = Vec::new();
    i.ctx.tema = ap.tema();
    let mut lineas_registro: Vec<String> = Vec::new();
    // Trasfondo: el monitor del sistema y los ajustes del panel del escritorio.
    let mut vm = VistaMonitor { med: monitor::Medidor::default(), orden: 0, filas: Vec::new(), medido: 0, sin_datos: false, nombres: nombres_de_cuentas() };
    let mut aj_panel = leer_ajustes_monitor();
    // Rama `cuentas-2`: las cuentas de las filas de Cuentas (en su orden).
    let mut filas_cuentas: Vec<FilaCuenta> = Vec::new();
    // Ajustes > Barra: lo de `ENV:Desktop/bar` al abrir (para Cancelar), lo que se edita y la barra elegida.
    let barra_al_abrir = texto_barra();
    let mut cfg_barra = config_barra(&barra_al_abrir);
    let mut barra_k = 0usize;
    i.arbol.poner(editor, atr::TEXTO, Valor::Texto(String::from_utf8_lossy(&cfg_barra.escribir(None).unwrap_or_default()).into_owned()));
    // S27, oleada 3: los avisos y el centro de control, como estén en uso.
    let mut aj_avisos = leer_ajustes_avisos().unwrap_or(avisos_ajustes::Ajustes::DE_SERIE);
    let mut cc = leer_cc().unwrap_or_else(|_| cc_rejilla::Rejilla::de_serie());
    let (mut aj_dock, mut aj_osd, mut aj_discos) = leer_dock();
    let mut aj_ventanas = leer_ventanas();
    let mut aj_efectos = leer_efectos();
    // Rama sonido-pro: los ajustes del sonido guardados, al servicio (al arrancar el centro: así quedan tras reiniciar).
    let mut aj_sonido = leer_sonido();
    // M7: la ROM de la máquina entera (se lee al entrar en la categoría).
    let mut aj_amiga = AjAmiga { eleccion: rom_amiga::Eleccion::Aros, problema: None, roms: None };
    if aj_sonido != AjSonido::DE_SERIE {
        let dicho = usar_sonido(&aj_sonido);
        println!("  [centro] los ajustes del sonido guardados, al servicio: {}", if dicho { "sí" } else { "no" });
    }
    // S55: Centro de control: en la lista, los mosaicos puestos; en el desplegable de añadir, los que faltan; y las
    // columnas. Lo que dejen en la marca se borra (no es del usuario).
    let cc_al_dia = |i: &mut Interfaz, cc: &cc_rejilla::Rejilla| {
        let l = lineas_cc(cc);
        i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(l[..cc.n.min(l.len())].join("|")));
        let faltan: Vec<&str> = cc_rejilla::CATALOGO.iter().filter(|d| !cc.puestos().iter().any(|p| p.def().id == d.id)).map(|d| d.nombre).collect();
        i.arbol.poner(cc_anadir, atr::OPCIONES, Valor::Texto(faltan.join("|")));
        let v = i.arbol.leer(cc_anadir, atr::VALOR).map_or(0, Valor::int).clamp(0, (faltan.len() as i64 - 1).max(0));
        i.arbol.poner(cc_anadir, atr::VALOR, Valor::Int(v));
        i.arbol.poner(cc_anadir, atr::DESACTIVADO, Valor::Bool(faltan.is_empty()));
        i.arbol.poner(cc_anadir_b, atr::DESACTIVADO, Valor::Bool(faltan.is_empty()));
        i.arbol.poner(cc_columnas, atr::VALOR, Valor::Int((cc.columnas - cc_rejilla::MIN_COLUMNAS) as i64));
        i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
    };
    let poner = |i: &mut Interfaz, cat: usize, lista: &[(String, String)], reg: &[String]| {
        let (explicacion, contenido) = if cat == PERMISOS {
            (tr(87, "What each program may use. Removing a permission revokes it immediately."), filas(lista))
        } else if cat == SEGURIDAD {
            (tr(88, "Denied requests and crashes, most recent first."), reg.join("|"))
        } else if cat == DISCOS {
            (tr(89, "How much space your data takes up."), reg.join("|"))
        } else if cat == APARIENCIA {
            (tr(90, "Mode, color and wallpaper. Press Enter or double-click to select."), reg.join("|"))
        } else if cat == PANTALLAS {
            (tr(91, "What the compositor reports for each display."), reg.join("|"))
        } else if cat == MONITOR_SIS {
            (tr(92, "Your processes in detail; everything else, summed up."), reg.join("|"))
        } else if cat == PANEL_FONDO {
            (tr(93, "The menus and the monitor on the desktop. Press Enter to change a row."), reg.join("|"))
        } else if cat == CUENTAS {
            (tr(116, "Who uses this computer; changes, with an administrator."), reg.join("|"))
        } else if cat == BARRA_CAT {
            (tr(125, "The bars and their widgets. Changes show at once."), reg.join("|"))
        } else if cat == AVISOS_CAT {
            (tr(236, "Popups and do not disturb. Enter changes a row; it shows at once."), reg.join("|"))
        } else if cat == PANEL_CC {
            (tr(237, "What the quick panel shows and in what order. Enter changes the width or adds; it shows at once."), reg.join("|"))
        } else if cat == DOCK {
            (tr(161, "The dock, the on-screen notices and the desktop disks. Enter changes a row."), reg.join("|"))
        } else if cat == EFECTOS_CAT {
            (tr(1041, "How the tiling view, the windows and the workspaces move: bounce, grow, slide and fade, a spinning border. Enter changes a row; it applies at once."), reg.join("|"))
        } else if cat == VENTANAS_CAT {
            (tr(995, "How windows are placed: tiled like niri, the gap, the widths and the drag guides. Enter changes a row; it applies at once."), reg.join("|"))
        } else if cat == SONIDO_CAT {
            (tr(913, "Sounds, effects and latency. Enter changes a row."), reg.join("|"))
        } else if cat == AMIGA_CAT {
            (tr(915, "The ROM of the whole machine: your own Kickstart or AROS. Enter or double-click to choose; it applies when the machine starts."), reg.join("|"))
        } else {
            (tr(94, "The system."), reg.join("|"))
        };
        i.arbol.poner(titulo, atr::TEXTO, Valor::Texto(nombre_categoria(cat).into()));
        i.arbol.poner(explica, atr::TEXTO, Valor::Texto(explicacion.into()));
        i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(contenido));
        // Las categorías de ajustes ("Etiqueta: valor" por fila): la lista de ajustes del kit, con sus interruptores y
        // sus valores, que se cambian con un clic (lo pidió el usuario el 2026-12-01).
        let de_ajustes = matches!(cat, DOCK | SONIDO_CAT | AVISOS_CAT | PANEL_FONDO | AMIGA_CAT | VENTANAS_CAT | EFECTOS_CAT);
        i.arbol.poner(permisos, atr::ESTILO, Valor::Int(if de_ajustes { 2 } else { 0 }));
        // Rama `cuentas-2`: en Cuentas, debajo de la lista van el campo y dos filas de botones: la lista pide menos filas
        // (crece con lo que sobre) para que todo quepa en la ventana (las filas, más abajo, con las de Barra).
        i.arbol.poner(permisos, atr::VALOR, Valor::Int(-1));
        i.arbol.poner(permisos, atr::PRIMERA, Valor::Int(0));
        // En Barra, la lista son las barras (una fila cada una) y debajo va el editor.
        // S55: las listas que cambian (Permisos, Seguridad, el monitor, las cuentas, los fondos, los mosaicos) crecen con
        // lo que sobre y tienen su barra; en las demás se ven todas las filas y se desplaza la categoría entera.
        let (filas, crece) = filas_de(cat, reg.len());
        i.arbol.poner(permisos, atr::FILAS, Valor::Int(filas));
        i.arbol.poner(permisos, atr::CRECE, Valor::Bool(crece));
        // S55: a lo ancho no pide todo su texto (lo que no quepa, con "…"): la ventana puede ser más estrecha.
        i.arbol.poner(permisos, atr::ELASTICO, Valor::Bool(true));
        i.arbol.poner(editor, barra_editor::ACTIVO, Valor::Bool(cat == BARRA_CAT));
        let texto_quitar = match cat {
            MONITOR_SIS => tr(95, "End Process"),
            APARIENCIA | BARRA_CAT => tr(99, "Save"),
            CUENTAS => tr(117, "Delete"),
            _ => tr(85, "Remove"),
        };
        i.arbol.poner(quitar, atr::TEXTO, Valor::Texto(texto_quitar.into()));
        // S50: Guardar es el botón principal de la ventana (tonal en los temas de Material, como siempre).
        i.arbol.poner(quitar, atr::ESTILO, Valor::Int(if matches!(cat, APARIENCIA | BARRA_CAT) { 3 } else { 1 }));
        // Rama `cuentas-2`: en Cuentas, Cancelar es "Nueva cuenta" y Usar es "Mi contraseña". En Centro de control, Usar
        // y Cancelar mueven el mosaico elegido.
        let texto_usar = match cat {
            CUENTAS => tr(118, "My password"),
            PANEL_CC => tr(238, "Up"),
            _ => tr(97, "Use"),
        };
        let texto_cancelar = match cat {
            CUENTAS => tr(119, "Create"),
            PANEL_CC => tr(239, "Down"),
            _ => tr(98, "Cancel"),
        };
        i.arbol.poner(usar, atr::TEXTO, Valor::Texto(texto_usar.into()));
        i.arbol.poner(cancelar, atr::TEXTO, Valor::Texto(texto_cancelar.into()));
    };
    if cat == SEGURIDAD {
        lineas_registro = registro();
    } else if cat == DISCOS {
        lineas_registro = discos();
    } else if cat == APARIENCIA {
        (lineas_registro, lista_fondos) = apariencia(&ap, &cajas);
    } else if cat == PANTALLAS {
        lineas_registro = pantallas(&pantalla);
    } else if cat == MONITOR_SIS {
        medir_monitor(&mut vm);
        dashos::dormir_us(250_000);
        medir_monitor(&mut vm);
        lineas_registro = lineas_monitor(&vm);
    } else if cat == PANEL_FONDO {
        lineas_registro = lineas_panel(&aj_panel);
    } else if cat == CUENTAS {
        (lineas_registro, filas_cuentas) = cuentas();
    } else if cat == BARRA_CAT {
        lineas_registro = filas_barras(&cfg_barra);
    } else if cat == AVISOS_CAT {
        lineas_registro = lineas_avisos(&aj_avisos);
    } else if cat == PANEL_CC {
        lineas_registro = lineas_cc(&cc);
    } else if cat == DOCK {
        lineas_registro = lineas_dock(&aj_dock, &aj_osd, &aj_discos);
    } else if cat == VENTANAS_CAT {
        lineas_registro = lineas_ventanas(&aj_ventanas);
    } else if cat == EFECTOS_CAT {
        lineas_registro = lineas_efectos(&aj_efectos);
    } else if cat == SONIDO_CAT {
        lineas_registro = lineas_sonido(&aj_sonido);
    } else if cat == AMIGA_CAT {
        aj_amiga = leer_rom_amiga();
        lineas_registro = lineas_amiga(&aj_amiga);
    } else if cat != PERMISOS {
        lineas_registro = acerca();
    }
    poner(&mut i, cat, &lista, &lineas_registro);
    // S55: lo que mide al abrirse: lo de siempre, o lo mínimo que pide la interfaz si es más.
    let minimo = |i: &mut Interfaz| {
        let m = i.medida().min;
        (m.0.clamp(1, MAX_ANCHO), m.1.clamp(1, MAX_ALTO))
    };
    let (mut ancho0, mut alto0) = {
        let m = minimo(&mut i);
        (ANCHO.max(m.0), ALTO.max(m.1))
    };
    if cat == PANEL_CC {
        cc_al_dia(&mut i, &cc);
    }
    i.colocar(Rect::new(0, 0, ancho0, alto0));
    let mut min_dicho = minimo(&mut i);
    println!("  [centro] mínimo {}x{}", min_dicho.0, min_dicho.1);

    let tamano = (ancho0 * alto0 * 4) as usize;
    let mut m = dashos::memoria_crear(tamano);
    if (m as i32) <= 0 {
        return None;
    }
    let r = (|| {
        if dashos::memoria_proyectar(m, VA, true) != 0 {
            return None;
        }
        let copia = dashos::llave_duplicar(m, dashos::LEER | dashos::TRANSFERIR, 0);
        let mut px = unsafe { core::slice::from_raw_parts_mut(VA as *mut u32, (ancho0 * alto0) as usize) };
        // Lo de cambiar de tamaño (Super+Arriba maximiza): la medida, dónde está el búfer, cuál es y lo que se pide.
        let (mut medida, mut va, mut bufer, mut pool, mut pedida) = ((ancho0, alto0), VA, BUFER, POOL, (0i32, 0i32));
        // S55: si el compositor la tiene maximizada, a pantalla completa o en mosaico (el tamaño es suyo).
        let mut sujeta = false;
        let mut e = Escritor::new();
        e.empezar(REGISTRO, wl_registry::req::BIND).uint(gc).texto(Some("wl_compositor")).uint(6).uint(COMPOSITOR).fin();
        e.empezar(REGISTRO, wl_registry::req::BIND).uint(gs).texto(Some("wl_shm")).uint(1).uint(SHM).fin();
        e.empezar(REGISTRO, wl_registry::req::BIND).uint(gx).texto(Some("xdg_wm_base")).uint(6).uint(XDG).fin();
        e.empezar(REGISTRO, wl_registry::req::BIND).uint(ga).texto(Some("wl_seat")).uint(7).uint(ASIENTO).fin();
        for (k, &gp) in gps.iter().enumerate() {
            let objeto = if k == 0 { SALIDA } else { SALIDAS_MAS + k as u32 - 1 };
            e.empezar(REGISTRO, wl_registry::req::BIND).uint(gp).texto(Some("wl_output")).uint(4).uint(objeto).fin();
            pantalla.push(Pantalla { objeto, ..Default::default() });
        }
        // S10c: el tema del sistema. El centro lo pone (el compositor solo se lo deja a él): el guardado, al abrir.
        if let Some(gt) = gt {
            e.empezar(REGISTRO, wl_registry::req::BIND).uint(gt).texto(Some("dashos_tema_v1")).uint(version_tema).uint(TEMA_OBJ).fin();
            ap.mandar(&mut e, version_tema);
            if let Some(hecho) = mandar_cursor(&mut e, version_tema, &ap.cursor) {
                println!("  [centro] cursor al abrir: {}", hecho);
            }
            // S52: otro, en la 8, para Ajustes > Ventanas.
            if con_ventanas {
                e.empezar(REGISTRO, wl_registry::req::BIND).uint(gt).texto(Some("dashos_tema_v1")).uint(8).uint(TEMA_VENTANAS_OBJ).fin();
            }
        }
        e.empezar(ASIENTO, wl_seat::req::GET_POINTER).uint(PUNTERO).fin();
        e.empezar(ASIENTO, wl_seat::req::GET_KEYBOARD).uint(TECLADO).fin();
        e.empezar(SHM, wl_shm::req::CREATE_POOL).uint(POOL).llave(copia as u32).int(tamano as i32).fin();
        e.empezar(POOL, wl_shm_pool::req::CREATE_BUFFER).uint(BUFER).int(0).int(ancho0).int(alto0).int(ancho0 * 4).uint(wayland::shm::ARGB8888).fin();
        e.empezar(COMPOSITOR, wl_compositor::req::CREATE_SURFACE).uint(SUPERFICIE).fin();
        e.empezar(XDG, xdg_wm_base::req::GET_XDG_SURFACE).uint(XDG_SUPERFICIE).uint(SUPERFICIE).fin();
        e.empezar(XDG_SUPERFICIE, xdg_surface::req::GET_TOPLEVEL).uint(VENTANA).fin();
        e.empezar(VENTANA, xdg_toplevel::req::SET_TITLE).texto(Some(tr(96, "Settings"))).fin();
        // S55: no se deja hacer más pequeña de lo que pide su interfaz.
        e.empezar(VENTANA, xdg_toplevel::req::SET_MIN_SIZE).int(min_dicho.0).int(min_dicho.1).fin();
        // La barra de DashOS, antes del primer commit.
        if let Some(gd) = gd {
            e.empezar(REGISTRO, wl_registry::req::BIND).uint(gd).texto(Some("zxdg_decoration_manager_v1")).uint(1).uint(DECO_MGR).fin();
            e.empezar(DECO_MGR, zxdg_decoration_manager_v1::req::GET_TOPLEVEL_DECORATION).uint(DECO).uint(VENTANA).fin();
            e.empezar(DECO, zxdg_toplevel_decoration_v1::req::SET_MODE).uint(2).fin();
        }
        e.empezar(SUPERFICIE, wl_surface::req::COMMIT).fin();
        c.mandar(&e);
        let presentar = |c: &mut Cliente, i: &mut Interfaz, px: &mut [u32], (w, h): (i32, i32), adjuntar: Option<u32>| {
            let mut l = Lienzo::new(&mut px[..(w * h) as usize], w, h, w as usize);
            i.dibujar(&mut l);
            let mut e = Escritor::new();
            if let Some(b) = adjuntar {
                e.empezar(SUPERFICIE, wl_surface::req::ATTACH).uint(b).int(0).int(0).fin();
            }
            e.empezar(SUPERFICIE, wl_surface::req::DAMAGE).int(0).int(0).int(w).int(h).fin();
            e.empezar(SUPERFICIE, wl_surface::req::COMMIT).fin();
            c.mandar(&e);
        };
        // Otro tamaño (el que pide el compositor o, S55, el mínimo de otra categoría): un búfer nuevo, y a colocar y pintar.
        // `e` lleva lo que haya que mandar antes (el ack del configure).
        macro_rules! redimensionar {
            ($e:ident, $nueva:expr, $crece:expr) => {{
                let mut e = $e;
                let nueva: (i32, i32) = $nueva;
                let otra_va = if va == VA { VA_2 } else { VA };
                let m2 = if nueva != medida { dashos::memoria_crear((nueva.0 * nueva.1 * 4) as usize) } else { 0 };
                if (m2 as i32) > 0 && dashos::memoria_proyectar(m2, otra_va, true) == 0 {
                    // Pool y búfer nuevos con los otros números; los viejos se destruyen y su memoria se suelta.
                    let copia2 = dashos::llave_duplicar(m2, dashos::LEER | dashos::TRANSFERIR, 0);
                    let (otro_pool, otro) = if bufer == BUFER { (POOL_2, BUFER_2) } else { (POOL, BUFER) };
                    e.empezar(bufer, wl_buffer::req::DESTROY).fin();
                    e.empezar(pool, wl_shm_pool::req::DESTROY).fin();
                    e.empezar(SHM, wl_shm::req::CREATE_POOL).uint(otro_pool).llave(copia2 as u32).int(nueva.0 * nueva.1 * 4).fin();
                    e.empezar(otro_pool, wl_shm_pool::req::CREATE_BUFFER).uint(otro).int(0).int(nueva.0).int(nueva.1).int(nueva.0 * 4).uint(wayland::shm::ARGB8888).fin();
                    c.mandar(&e);
                    dashos::memoria_quitar(va);
                    dashos::cerrar(m);
                    px = unsafe { core::slice::from_raw_parts_mut(otra_va as *mut u32, (nueva.0 * nueva.1) as usize) };
                    (m, va, bufer, pool, medida) = (m2, otra_va, otro, otro_pool, nueva);
                    i.colocar(Rect::new(0, 0, medida.0, medida.1));
                    // S55: redondeada salvo si la sujeta el compositor (maximizada, en mosaico).
                    i.esquinas = if sujeta { 0 } else { kit::tema::RADIO_VENTANA };
                    presentar(&mut c, &mut i, px, medida, Some(bufer));
                    if $crece {
                        println!("  [centro] crece a {}x{} (lo mínimo de {})", medida.0, medida.1, CATEGORIAS[cat].1);
                    } else if pedida.0 > 0 {
                        println!("  [centro] el compositor pide {}x{}", medida.0, medida.1);
                    } else {
                        println!("  [centro] vuelve a {}x{}", medida.0, medida.1);
                    }
                } else {
                    if (m2 as i32) > 0 {
                        dashos::cerrar(m2);
                    }
                    c.mandar(&e);
                }
            }};
        }
        let (mut x, mut y, mut pulsado, mut configurada) = (0i32, 0i32, false, false);
        let (mut agrandada, mut crecer) = (false, None::<(i32, i32)>);
        loop {
            // Lo que se pidió al saber la pantalla, ya configurada la ventana (antes no se le puede dar otro búfer).
            if configurada && let Some((pa, pl)) = crecer.take() {
                let nueva = (ANCHO_GRANDE.max(ancho0).min(MAX_ANCHO), ALTO_GRANDE.max(alto0).min(MAX_ALTO));
                if !sujeta && pedida == (0, 0) && medida == (ancho0, alto0) && nueva != medida {
                    (ancho0, alto0) = nueva;
                    println!("  [centro] pantalla de {}x{}: se abre a {}x{}", pa, pl, nueva.0, nueva.1);
                    let e = Escritor::new();
                    redimensionar!(e, nueva, false);
                }
            }
            let Ok(ev) = c.evento_plazo(200_000) else { return None };
            // Sin evento (el plazo, o el timbre del hilo del canal), el objeto 0, que no es de nadie: no cambia nada, y
            // el resto de la vuelta (el canal, el monitor cada 2 s) se hace igual.
            let (o, orden, cuerpo) = ev.unwrap_or((0, 0, Vec::new()));
            let palabra = |k: usize| u32::from_le_bytes(cuerpo[4 * k..4 * k + 4].try_into().unwrap());
            let mut cambio = match (o, orden) {
                (XDG, xdg_wm_base::ev::PING) => {
                    let mut e = Escritor::new();
                    e.empezar(XDG, xdg_wm_base::req::PONG).uint(palabra(0)).fin();
                    c.mandar(&e);
                    false
                }
                // El tamaño que pide el compositor llega antes que el configure de la superficie, que lo cierra.
                (VENTANA, xdg_toplevel::ev::CONFIGURE) => {
                    pedida = (palabra(0) as i32, palabra(1) as i32);
                    // S55: los estados (1 maximizada, 2 pantalla completa, 5 a 8 en mosaico): el tamaño es del compositor.
                    let n = (palabra(2) as usize / 4).min(cuerpo.len().saturating_sub(12) / 4);
                    sujeta = (0..n).any(|k| matches!(palabra(3 + k), 1 | 2 | 5..=8));
                    false
                }
                (XDG_SUPERFICIE, xdg_surface::ev::CONFIGURE) if configurada => {
                    let mut e = Escritor::new();
                    e.empezar(XDG_SUPERFICIE, xdg_surface::req::ACK_CONFIGURE).uint(palabra(0)).fin();
                    // 0 × 0: el tamaño propio; si no, el pedido, sin pasar del tope.
                    let nueva = if pedida.0 > 0 && pedida.1 > 0 { (pedida.0.min(MAX_ANCHO), pedida.1.min(MAX_ALTO)) } else { (ancho0, alto0) };
                    redimensionar!(e, nueva, false);
                    false
                }
                (XDG_SUPERFICIE, xdg_surface::ev::CONFIGURE) => {
                    let mut e = Escritor::new();
                    e.empezar(XDG_SUPERFICIE, xdg_surface::req::ACK_CONFIGURE).uint(palabra(0)).fin();
                    c.mandar(&e);
                    if !configurada {
                        configurada = true;
                        presentar(&mut c, &mut i, px, medida, Some(bufer));
                        println!("  [centro] {} en pantalla: {} concedidos", CATEGORIAS[cat].1, lista.len());
                        if cat == MONITOR_SIS || cat == PANEL_FONDO || cat == DOCK {
                            println!("  [centro] {}: {}", CATEGORIAS[cat].1, lineas_registro.join("; "));
                        }
                        // Dónde queda la lista de la derecha en la ventana (las pruebas del ratón la buscan).
                        if let Some(r) = i.sitios.get(&permisos) {
                            println!("  [centro] lista en ({}, {}), filas de {}", r.x, r.y, kit::tema::medidas().fila);
                        }
                        if let Some(r) = i.sitios.get(&quitar) {
                            println!("  [centro] botón Quitar en ({}, {})", r.x + r.w / 2, r.y + r.h / 2);
                        }
                        if cat == CUENTAS {
                            decir_sitios_cuentas(&i, &[permisos, campo, cancelar, grupo, usar, quitar], &lineas_registro);
                        }
                    }
                    false
                }
                (VENTANA, xdg_toplevel::ev::CLOSE) => return Some(()),
                (o, wl_output::ev::GEOMETRY) if pantalla.iter().any(|p| p.objeto == o) => {
                    let p = pantalla.iter_mut().find(|p| p.objeto == o).unwrap();
                    (p.x, p.y) = (palabra(0) as i32, palabra(1) as i32);
                    false
                }
                (o, wl_output::ev::MODE) if pantalla.iter().any(|p| p.objeto == o) => {
                    let p = pantalla.iter_mut().find(|p| p.objeto == o).unwrap();
                    (p.ancho, p.alto, p.mhz) = (palabra(1) as i32, palabra(2) as i32, palabra(3) as i32);
                    // En una pantalla grande, más grande al abrirse (pruebas de uso, vuelta 19: a 2560x1440 no cabían
                    // todas las categorías). Solo si nadie la ha cambiado aún de tamaño ni la sujeta el compositor.
                    if !agrandada && p.ancho >= 1600 && p.alto >= 1000 {
                        agrandada = true;
                        crecer = Some((p.ancho, p.alto));
                    }
                    false
                }
                (o, wl_output::ev::SCALE) if pantalla.iter().any(|p| p.objeto == o) => {
                    pantalla.iter_mut().find(|p| p.objeto == o).unwrap().escala = palabra(0) as i32;
                    false
                }
                (o, wl_output::ev::NAME) if pantalla.iter().any(|p| p.objeto == o) => {
                    let n = (palabra(0) as usize).saturating_sub(1).min(cuerpo.len().saturating_sub(4)).min(32);
                    pantalla.iter_mut().find(|p| p.objeto == o).unwrap().nombre = String::from(core::str::from_utf8(&cuerpo[4..4 + n]).unwrap_or("?"));
                    false
                }
                // Una pantalla que llega con la ventana abierta (multimonitor): se enlaza también.
                (REGISTRO, wl_registry::ev::GLOBAL) if pantalla.len() < MAX_PANTALLAS => {
                    let n = (palabra(1) as usize).saturating_sub(1).min(cuerpo.len().saturating_sub(8));
                    if cuerpo.get(8..8 + n) == Some(b"wl_output".as_slice()) {
                        let objeto = if pantalla.is_empty() { SALIDA } else { SALIDAS_MAS + pantalla.len() as u32 - 1 };
                        let mut e = Escritor::new();
                        e.empezar(REGISTRO, wl_registry::req::BIND).uint(palabra(0)).texto(Some("wl_output")).uint(4).uint(objeto).fin();
                        c.mandar(&e);
                        pantalla.push(Pantalla { objeto, ..Default::default() });
                    }
                    false
                }
                (PUNTERO, wl_pointer::ev::ENTER) => {
                    (x, y) = ((palabra(2) as i32) >> 8, (palabra(3) as i32) >> 8);
                    i.raton(x, y, pulsado)
                }
                (PUNTERO, wl_pointer::ev::MOTION) => {
                    (x, y) = ((palabra(1) as i32) >> 8, (palabra(2) as i32) >> 8);
                    i.raton_hora(x, y, pulsado, palabra(0))
                }
                (PUNTERO, wl_pointer::ev::BUTTON) if palabra(2) == 0x110 => {
                    pulsado = palabra(3) == 1;
                    i.raton_hora(x, y, pulsado, palabra(1))
                }
                (PUNTERO, wl_pointer::ev::LEAVE) => {
                    pulsado = false;
                    i.raton(-1, -1, false)
                }
                // La rueda (eje vertical, 0): desplaza la lista de debajo.
                (PUNTERO, wl_pointer::ev::AXIS) if palabra(1) == 0 => i.rueda(x, y, kit::controles::pasos_rueda(palabra(2))),
                (TECLADO, wl_keyboard::ev::KEYMAP) => {
                    if let Some(l) = c.juntador.tomar_llave() {
                        dashos::cerrar(l);
                    }
                    false
                }
                (TECLADO, wl_keyboard::ev::KEY) if palabra(3) == 1 && palabra(2) == TECLA_ESC => return Some(()),
                (TECLADO, wl_keyboard::ev::KEY) if palabra(3) == 1 && palabra(2) == TECLA_SUPR && i.foco == Some(permisos) && (cat == PERMISOS || cat == MONITOR_SIS) => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto("quitar-supr".into()));
                    false
                }
                (TECLADO, wl_keyboard::ev::KEY) => i.tecla(palabra(2), palabra(3) == 1),
                (1, wl_display::ev::ERROR) => {
                    println!("  [centro] error de protocolo");
                    return None;
                }
                _ => false,
            };
            // Rama `centro-vivo`: el canal, a la vez. Lo que llegó se atiende ya (un `Ajuste` desde el Shell, el modo del
            // panel...); un "abrir" pasa a su categoría.
            c.timbres = 0;
            while let Some(m) = sacar() {
                let mut via = Some(ConVentana { c: &mut c, tema: gt.map(|_| version_tema), menus: gm, menus_enlazado: &mut menus_enlazado });
                if let Some((otra, llave)) = atender(m, ce, &mut via) {
                    respuestas.extend(llave);
                    i.arbol.poner(lado, atr::VALOR, Valor::Int(otra as i64));
                }
            }
            // Lo de fuera cambió el tema en uso (el de `ENV:`, el modo del panel): la ventana lo sigue.
            if ce.uso.guardable() != ap.guardable() {
                ap = ce.uso;
                i.ctx.tema = ap.tema();
                if cat == APARIENCIA {
                    (lineas_registro, lista_fondos) = apariencia(&ap, &cajas);
                    i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                }
                // Y sus controles (el modo oscuro del panel con Apariencia abierta dejaba "Light mode" marcado).
                sincronizar(&mut i, &ap, &cajas);
                cambio = true;
            }
            // Otra categoría elegida en la barra lateral.
            let elegida = i.arbol.leer(lado, atr::VALOR).map_or(-1, Valor::int);
            if let Ok(nueva) = usize::try_from(elegida)
                && nueva < CATEGORIAS.len()
                && nueva != cat
            {
                cat = nueva;
                if cat == PERMISOS {
                    lista = concedidos();
                    println!("  [centro] {}: {} concedidos", CATEGORIAS[cat].1, lista.len());
                } else if cat != SEGURIDAD {
                    lineas_registro = match cat {
                        DISCOS => discos(),
                        PANTALLAS => pantallas(&pantalla),
                        APARIENCIA => {
                            let (l, f) = apariencia(&ap, &cajas);
                            lista_fondos = f;
                            sincronizar(&mut i, &ap, &cajas);
                            println!("  [centro] Apariencia: {}, color {}; cajas {}", ap.modo(), ap.nombre(), if cajas.general == Aspecto::Dashos { "como DashOS" } else { "originales" });
                            l
                        }
                        MONITOR_SIS => {
                            // Los nombres de las cuentas, al día cada vez que se entra al monitor.
                            vm.nombres = nombres_de_cuentas();
                            medir_monitor(&mut vm);
                            dashos::dormir_us(250_000);
                            medir_monitor(&mut vm);
                            lineas_monitor(&vm)
                        }
                        PANEL_FONDO => {
                            aj_panel = leer_ajustes_monitor();
                            lineas_panel(&aj_panel)
                        }
                        CUENTAS => {
                            let (l, f) = cuentas();
                            filas_cuentas = f;
                            l
                        }
                        BARRA_CAT => filas_barras(&cfg_barra),
                        AVISOS_CAT => {
                            aj_avisos = leer_ajustes_avisos().unwrap_or(aj_avisos);
                            lineas_avisos(&aj_avisos)
                        }
                        PANEL_CC => {
                            cc = leer_cc().unwrap_or(cc);
                            lineas_cc(&cc)
                        }
                        DOCK => {
                            (aj_dock, aj_osd, aj_discos) = leer_dock();
                            lineas_dock(&aj_dock, &aj_osd, &aj_discos)
                        }
                        VENTANAS_CAT => {
                            aj_ventanas = leer_ventanas();
                            lineas_ventanas(&aj_ventanas)
                        }
                        EFECTOS_CAT => {
                            aj_efectos = leer_efectos();
                            lineas_efectos(&aj_efectos)
                        }
                        SONIDO_CAT => {
                            aj_sonido = leer_sonido();
                            lineas_sonido(&aj_sonido)
                        }
                        AMIGA_CAT => {
                            aj_amiga = leer_rom_amiga();
                            lineas_amiga(&aj_amiga)
                        }
                        _ => acerca(),
                    };
                    println!("  [centro] {}: {}", CATEGORIAS[cat].1, lineas_registro.join("; "));
                } else {
                    lineas_registro = registro();
                    let hostil = lineas_registro.iter().any(|l| l.starts_with("hostil · "));
                    println!("  [centro] {}, con negativas del hostil: {}; {} entradas", CATEGORIAS[cat].1, if hostil { "sí" } else { "no" }, lineas_registro.len());
                }
                poner(&mut i, cat, &lista, &lineas_registro);
                if cat == PANEL_CC {
                    cc_al_dia(&mut i, &cc);
                }
                // S55: otra categoría empieza por arriba.
                i.arbol.poner(d_der, atr::DESPLAZADO, Valor::Int(0));
                i.arbol.poner(d_der, atr::DESPLAZADO_X, Valor::Int(0));
                // Rama `cuentas-2`: Cuentas lleva el campo y el botón de los grupos; las demás, no.
                i.raiz = raiz_de(cat);
                // Lo de la derecha cambió de medida (trasfondo: las columnas del monitor): se vuelve a colocar.
                i.colocar(Rect::new(0, 0, medida.0, medida.1));
                // S55: su mínimo, al compositor; y si la ventana es más pequeña (y suya), crece hasta él.
                let m = minimo(&mut i);
                if m != min_dicho {
                    min_dicho = m;
                    let mut e = Escritor::new();
                    e.empezar(VENTANA, xdg_toplevel::req::SET_MIN_SIZE).int(m.0).int(m.1).fin();
                    c.mandar(&e);
                    println!("  [centro] mínimo {}x{}", m.0, m.1);
                }
                if !sujeta && (medida.0 < m.0 || medida.1 < m.1) {
                    let e = Escritor::new();
                    redimensionar!(e, (medida.0.max(m.0), medida.1.max(m.1)), true);
                }
                if cat == CUENTAS {
                    decir_sitios_cuentas(&i, &[permisos, campo, cancelar, grupo, usar, quitar], &lineas_registro);
                }
                cambio = true;
            }
            // Rama `cuentas-2`: en Cuentas, el botón de borrar dice "Devolver" si la elegida está borrada.
            if cat == CUENTAS {
                let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                let borrada = usize::try_from(v).ok().and_then(|k| filas_cuentas.get(k)).is_some_and(|f| f.borrada);
                let texto = if borrada { tr(120, "Restore") } else { tr(117, "Delete") };
                if i.arbol.leer(quitar, atr::TEXTO).map(Valor::texto).as_deref() != Some(texto) {
                    i.arbol.poner(quitar, atr::TEXTO, Valor::Texto(texto.into()));
                    cambio = true;
                }
            }
            let accion_cuentas = match i.arbol.leer(marca, atr::TEXTO).map(Valor::texto).as_deref() {
                Some(m @ ("cancelar" | "usar" | "grupo" | "quitar" | "quitar-supr")) if cat == CUENTAS => Some(String::from(m)),
                _ => None,
            };
            if let Some(que) = accion_cuentas {
                i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                let elegida = usize::try_from(v).ok().and_then(|k| filas_cuentas.get(k));
                let escrito = i.arbol.leer(campo, atr::TEXTO).map(Valor::texto).unwrap_or_default();
                let escrito = String::from(escrito.trim());
                // Lo que se pide, en las palabras de la tanda (`dashos::tanda`), y para decirlo.
                let pedido: Result<String, &str> = match (que.as_str(), elegida) {
                    ("usar", _) => Ok(String::new()),
                    ("cancelar", _) if escrito.is_empty() || escrito.contains(char::is_whitespace) => Err(tr(121, "Type above the name of the new account")),
                    ("cancelar", _) => Ok(alloc::format!("create {} 0", escrito)),
                    (_, None) => Err(tr(122, "Choose an account in the list")),
                    ("grupo", _) if escrito.is_empty() || escrito.contains(char::is_whitespace) => Err(tr(123, "Type above the name of the group")),
                    ("grupo", Some(f)) => Ok(alloc::format!("{} {} {}", if f.grupos.contains(&escrito) { "leave" } else { "join" }, f.nombre, escrito)),
                    (_, Some(f)) => Ok(alloc::format!("{} {}", if f.borrada { "restore" } else { "delete" }, f.nombre)),
                };
                let dicho = match pedido {
                    Err(porque) => String::from(porque),
                    Ok(t) if t.is_empty() => {
                        let e = mi_contrasena();
                        println!("  [centro] Cuentas: mi contraseña: {} ({})", e, resultado_cuentas(e));
                        resultado_cuentas(e)
                    }
                    Ok(t) => {
                        let (e, hechas) = tanda_de_cuentas(&t);
                        println!("  [centro] Cuentas: \"{}\": {} ({}; {} hechas)", t, e, resultado_cuentas(e), hechas);
                        if e == 0 && que == "cancelar" {
                            i.arbol.poner(campo, atr::TEXTO, Valor::Texto(String::new()));
                        }
                        resultado_cuentas(e)
                    }
                };
                (lineas_registro, filas_cuentas) = cuentas();
                lineas_registro.push(dicho);
                println!("  [centro] Cuentas: {}", lineas_registro.join("; "));
                i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                i.arbol.poner(permisos, atr::VALOR, Valor::Int(v.min(filas_cuentas.len() as i64 - 1)));
                cambio = true;
            }
            if cat == BARRA_CAT {
                // La barra elegida en la lista de barras.
                let sel = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                if sel >= 0 && sel as usize != barra_k {
                    barra_k = sel as usize;
                    i.arbol.poner(editor, atr::VALOR, Valor::Int(sel));
                    i.arbol.poner(editor, barra_editor::ABIERTO, Valor::Texto(String::new()));
                    cambio = true;
                }
                // Soltado fuera del editor: lo pulsado se olvida.
                if !pulsado && i.arbol.leer(editor, barra_editor::PRESION).is_some_and(|v| !v.texto().is_empty()) {
                    i.arbol.poner(editor, barra_editor::PRESION, Valor::Texto(String::new()));
                }
                let pedido = i.arbol.leer(editor, barra_editor::ACCION).map(Valor::texto).unwrap_or_default();
                if !pedido.is_empty() {
                    i.arbol.poner(editor, barra_editor::ACCION, Valor::Texto(String::new()));
                    let p: Vec<&str> = pedido.split(' ').collect();
                    let cambia_cfg = match p[0] {
                        // Abrir o cerrar las opciones de un widget, o el catálogo de una zona: solo se ve.
                        "abrir" => {
                            let ya = i.arbol.leer(editor, barra_editor::ABIERTO).map(Valor::texto).unwrap_or_default();
                            let nuevo = alloc::format!("{},{}", p.get(1).unwrap_or(&""), p.get(2).unwrap_or(&""));
                            i.arbol.poner(editor, barra_editor::ABIERTO, Valor::Texto(if ya == nuevo { String::new() } else { nuevo }));
                            false
                        }
                        "anadir" => {
                            let z = p.get(1).and_then(|z| z.parse::<i64>().ok()).unwrap_or(-1);
                            let ya = i.arbol.leer(editor, barra_editor::ANADIR).map_or(-1, Valor::int);
                            i.arbol.poner(editor, barra_editor::ANADIR, Valor::Int(if ya == z { -1 } else { z }));
                            false
                        }
                        _ => true,
                    };
                    if cambia_cfg {
                        if p[0] == "elegido" {
                            i.arbol.poner(editor, barra_editor::ANADIR, Valor::Int(-1));
                        }
                        let monitores: Vec<String> = pantalla.iter().filter(|x| !x.nombre.is_empty()).map(|x| x.nombre.clone()).collect();
                        let monitores = if monitores.is_empty() { alloc::vec![String::from("DASHOS-1"), String::from("DASHOS-2")] } else { monitores };
                        let hecho = barra_config::aplicar_pedido(&mut cfg_barra, &mut barra_k, &pedido, &monitores).unwrap_or_else(|| String::from("no se entiende"));
                        let en_env = usar_barra(&cfg_barra);
                        BARRA_PENDIENTE.store(true, Ordering::Relaxed);
                        println!("  [centro] Barra: {}: {}; {}", pedido, hecho, en_env);
                        // S51: con el estilo KDE, el dock se apaga (iría encima de la barra de abajo); con el de DashOS,
                        // vuelve.
                        if pedido == "global estilo" && aj_dock.activo == cfg_barra.estilo_kde() {
                            aj_dock.activo = !cfg_barra.estilo_kde();
                            let r = escribir_dock(dock_ajustes::FICHERO_DOCK, dock_ajustes::CABECERA_DOCK, &aj_dock.a_pares());
                            println!("  [centro] Barra: el dock, {}: {}", if aj_dock.activo { "encendido" } else { "apagado" }, r);
                        }
                        lineas_registro = filas_barras(&cfg_barra);
                        poner(&mut i, cat, &lista, &lineas_registro);
                        i.arbol.poner(permisos, atr::VALOR, Valor::Int(barra_k as i64));
                        i.arbol.poner(editor, atr::VALOR, Valor::Int(barra_k as i64));
                        i.arbol.poner(editor, atr::TEXTO, Valor::Texto(String::from_utf8_lossy(&cfg_barra.escribir(None).unwrap_or_default()).into_owned()));
                    }
                    i.colocar(Rect::new(0, 0, medida.0, medida.1));
                    cambio = true;
                }
            }
            // Apariencia: un control cambiado hace lo de su fila (`ap_fila`), como "elegir" en la lista de antes.
            let mut ap_fila: Option<i64> = None;
            if cat == APARIENCIA
                && let Some(que) = i.arbol.leer(marca, atr::TEXTO).map(Valor::texto).filter(|t| t.starts_with("ap-"))
            {
                let v = |o| i.arbol.leer(o, atr::VALOR);
                ap_fila = match que.as_str() {
                    "ap-modo" => v(ap_modo).map(|x| x.int().clamp(0, 1)),
                    "ap-color" => v(ap_color).map(|x| 2 + x.int()).filter(|&k| k >= 2),
                    "ap-tema" => v(ap_tema).map(|x| FILA_TEMA as i64 + x.int().clamp(0, TEMAS.len() as i64 - 1)),
                    // Encender la paleta del fondo es su fila; apagarla, volver al primer color fijo.
                    "ap-fondo" => Some(if v(ap_fondo).is_some_and(|x| x.bool()) { FILA_PALETA as i64 } else { 2 }),
                    "ap-cajas" => Some(if v(ap_cajas).is_some_and(|x| x.bool()) { FILA_CAJAS_DASHOS } else { FILA_CAJAS_ORIGINAL } as i64),
                    "ap-escala" => Some(FILA_ESCALA_AMIGA as i64),
                    "ap-memoria" => Some(FILA_MEMORIA_AMIGA as i64),
                    "ap-linux" => Some(FILA_TOPE_LINUX as i64),
                    "ap-cursor" => Some(FILA_CURSOR as i64),
                    "ap-cursor-tam" => Some(FILA_CURSOR_TAMANO as i64),
                    _ => None,
                };
                i.arbol.poner(marca, atr::TEXTO, Valor::Texto(if ap_fila.is_some() { "elegir".into() } else { String::new() }));
            }
            match i.arbol.leer(marca, atr::TEXTO).map(Valor::texto).as_deref() {
                Some("cerrar") => return Some(()),
                Some("elegir") if cat == MONITOR_SIS => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    if i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int) == 0 {
                        vm.orden = (vm.orden + 1) % ORDENES.len();
                        ordenar(&mut vm);
                        lineas_registro = lineas_monitor(&vm);
                        i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                        println!("  [centro] Monitor: por {}: {}", ORDENES[vm.orden], lineas_registro[1..].join("; "));
                        cambio = true;
                    }
                }
                Some("elegir") if cat == PANEL_FONDO && i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int) == 0 => {
                    // S10: dónde van los menús: el otro sitio, en `ENV:` (se ve ya) y guardado.
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let r = cambiar_sitio_menus(&mut Some(ConVentana { c: &mut c, tema: gt.map(|_| version_tema), menus: gm, menus_enlazado: &mut menus_enlazado }));
                    lineas_registro = lineas_panel(&aj_panel);
                    println!("  [centro] Escritorio: {}; {}", lineas_registro[0], r);
                    i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                    cambio = true;
                }
                Some("elegir") if cat == AVISOS_CAT => {
                    // S27: la siguiente opción, en `ENV:` (se ve ya: el servicio de avisos se la da a la barra).
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                    if let Ok(k) = usize::try_from(v) && cambiar_avisos(&mut aj_avisos, k) {
                        let r = usar_avisos(&aj_avisos, false);
                        ce.dados.0 = Some(aj_avisos);
                        CAMBIO_AVISOS.store(true, Ordering::Relaxed);
                        lineas_registro = lineas_avisos(&aj_avisos);
                        println!("  [centro] Avisos: {}; {}", lineas_registro[k], r);
                        i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                        cambio = true;
                    }
                }
                Some("elegir") if cat == SONIDO_CAT => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                    if let Some(r) = usize::try_from(v).ok().and_then(|k| cambiar_sonido(&mut aj_sonido, k)) {
                        lineas_registro = lineas_sonido(&aj_sonido);
                        println!("  [centro] Sonido: {}; {}", lineas_registro[v as usize], r);
                        i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                        cambio = true;
                    }
                }
                Some("elegir") if cat == AMIGA_CAT => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                    if let Some(r) = usize::try_from(v).ok().and_then(|k| cambiar_amiga(&mut aj_amiga, k)) {
                        lineas_registro = lineas_amiga(&aj_amiga);
                        println!("  [centro] Caja Amiga: {}; {}", r, lineas_registro.join("; "));
                        i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                        cambio = true;
                    }
                }
                Some("elegir") if cat == DOCK => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                    if let Some(r) = usize::try_from(v).ok().and_then(|k| cambiar_dock(&mut aj_dock, &mut aj_osd, &mut aj_discos, k, &pantalla.iter().filter(|p| p.ancho > 0).map(|p| p.nombre.clone()).collect::<Vec<String>>())) {
                        lineas_registro = lineas_dock(&aj_dock, &aj_osd, &aj_discos);
                        println!("  [centro] Dock: {}; {}", lineas_registro[v as usize], r);
                        i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                        cambio = true;
                    }
                }
                Some("elegir") if cat == VENTANAS_CAT => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                    if let Some(r) = usize::try_from(v).ok().and_then(|k| cambiar_ventanas(&mut aj_ventanas, k)) {
                        // Al compositor, ya.
                        let puesto = if con_ventanas {
                            let mut e = Escritor::new();
                            e.empezar(TEMA_VENTANAS_OBJ, dashos_tema_v1::req::VENTANAS).texto(Some(&aj_ventanas.texto())).fin();
                            c.mandar(&e);
                            0
                        } else {
                            -1
                        };
                        lineas_registro = lineas_ventanas(&aj_ventanas);
                        println!("  [centro] Ventanas: {}; {}; al compositor: {}", lineas_registro[v as usize], r, puesto);
                        i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                        cambio = true;
                    }
                }
                Some("elegir") if cat == EFECTOS_CAT => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                    if let Some(r) = usize::try_from(v).ok().and_then(|k| cambiar_efectos(&mut aj_efectos, k)) {
                        // Al compositor, ya (versión 11).
                        let puesto = if version_tema >= 11 {
                            let mut e = Escritor::new();
                            e.empezar(TEMA_OBJ, dashos_tema_v1::req::EFECTOS).texto(Some(&aj_efectos.a_texto())).fin();
                            c.mandar(&e);
                            0
                        } else {
                            -1
                        };
                        lineas_registro = lineas_efectos(&aj_efectos);
                        println!("  [centro] Efectos: {}; {}; al compositor: {}", lineas_registro[v as usize], r, puesto);
                        i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                        cambio = true;
                    }
                }
                Some("elegir") if cat == PANEL_CC => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                    if let Some(hecho) = usize::try_from(v).ok().and_then(|k| cambiar_cc(&mut cc, k)) {
                        let r = usar_cc(&cc, false);
                        ce.dados.1 = Some(cc);
                        CAMBIO_CC.store(true, Ordering::Relaxed);
                        lineas_registro = lineas_cc(&cc);
                        println!("  [centro] Centro de control: {}; {}", hecho, r);
                        cc_al_dia(&mut i, &cc);
                        cambio = true;
                    }
                }
                Some(como @ ("quitar" | "quitar-supr" | "usar" | "cancelar")) if cat == PANEL_CC => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                    let k = usize::try_from(v).unwrap_or(usize::MAX);
                    let hecho = match como {
                        "usar" => k.checked_sub(1).is_some_and(|a| cc.mover(k, a)).then(|| (alloc::format!("sube {}", cc.puestos[k - 1].def().id), k - 1)),
                        "cancelar" => cc.mover(k, k + 1).then(|| (alloc::format!("baja {}", cc.puestos[k + 1].def().id), k + 1)),
                        _ => {
                            let id = cc.puestos().get(k).map(|p| p.def().id);
                            cc.quitar(k).then(|| (alloc::format!("quita {}", id.unwrap_or("?")), k.min(cc.n.saturating_sub(1))))
                        }
                    };
                    if let Some((que, fila)) = hecho {
                        let r = usar_cc(&cc, false);
                        ce.dados.1 = Some(cc);
                        CAMBIO_CC.store(true, Ordering::Relaxed);
                        lineas_registro = lineas_cc(&cc);
                        println!("  [centro] Centro de control: {}; {}", que, r);
                        cc_al_dia(&mut i, &cc);
                        i.arbol.poner(permisos, atr::VALOR, Valor::Int(fila as i64));
                        cambio = true;
                    }
                }
                Some("selector-fondos") if cat == APARIENCIA => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    println!("  [centro] Apariencia: abre el selector de fondos: {}", match pedir_selector_fondos() { Ok(_) => String::from("0"), Err(e) => e });
                }
                // S55: el ancho del elegido, añadir el del desplegable, las columnas y volver a lo de serie.
                Some(q @ ("cc-ancho" | "cc-anadir" | "cc-columnas" | "cc-serie")) if cat == PANEL_CC => {
                    let q = String::from(q);
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let valor = |i: &Interfaz, o| i.arbol.leer(o, atr::VALOR).map_or(-1, Valor::int);
                    let (n, faltan) = (cc.n, cc_rejilla::CATALOGO.len().saturating_sub(cc.n));
                    let hecho = match q.as_str() {
                        "cc-ancho" => usize::try_from(valor(&i, permisos)).ok().filter(|&k| k < cc.n).and_then(|k| cambiar_cc(&mut cc, k)),
                        "cc-anadir" => usize::try_from(valor(&i, cc_anadir)).ok().filter(|&k| k < faltan).and_then(|k| cambiar_cc(&mut cc, n + k)),
                        "cc-serie" => cambiar_cc(&mut cc, n + faltan + 1),
                        _ => {
                            let c = (cc_rejilla::MIN_COLUMNAS as i64 + valor(&i, cc_columnas).max(0)).min(cc_rejilla::MAX_COLUMNAS as i64) as u8;
                            (c != cc.columnas).then(|| {
                                cc.columnas = c;
                                alloc::format!("{} columnas", c)
                            })
                        }
                    };
                    if let Some(hecho) = hecho {
                        let r = usar_cc(&cc, false);
                        ce.dados.1 = Some(cc);
                        CAMBIO_CC.store(true, Ordering::Relaxed);
                        lineas_registro = lineas_cc(&cc);
                        println!("  [centro] Centro de control: {}; {}", hecho, r);
                        cc_al_dia(&mut i, &cc);
                        cambio = true;
                    }
                }
                Some("elegir") if cat == PANEL_FONDO => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                    if let Some(r) = usize::try_from(v - 1).ok().and_then(|k| cambiar_panel(&mut aj_panel, k)) {
                        lineas_registro = lineas_panel(&aj_panel);
                        println!("  [centro] Escritorio: {}; {}", lineas_registro[v as usize], r);
                        i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                        cambio = true;
                    }
                }
                Some(como @ ("quitar" | "quitar-supr")) if cat == MONITOR_SIS => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                    let como = if como == "quitar" { "con el botón" } else { "con Supr" };
                    let quitar_desde = if vm.sin_datos { 2 } else { 1 };
                    if let Some(x) = usize::try_from(v - quitar_desde).ok().and_then(|k| vm.filas.get(k)).cloned() {
                        if x.e.marca == 0 {
                            println!("  [centro] Monitor: {} es una suma: no se cierra", x.e.titulo());
                        } else {
                            let mut p = [0u8; 12];
                            p[0..4].copy_from_slice(&s::MATAR.to_le_bytes());
                            p[4..12].copy_from_slice(&x.e.marca.to_le_bytes());
                            let mut r = [0u8; 8];
                            let n = a_sesiones(&p, &mut r);
                            let estado = if n >= 4 { i32::from_le_bytes(r[0..4].try_into().unwrap()) } else { -99 };
                            let dicho = match estado {
                                s::BIEN => "cerrado",
                                s::PROTEGIDO if x.e.escritorio => "es del escritorio: no se cierra",
                                s::PROTEGIDO => "no es tuyo: no se cierra",
                                s::NO_EXISTE => "ya no está",
                                _ => "sesiones no contesta",
                            };
                            println!("  [centro] Monitor: cerrar {} {}: {} ({}); era el proceso {}", x.e.titulo(), como, estado, dicho, x.e.marca);
                            medir_monitor(&mut vm);
                            lineas_registro = lineas_monitor(&vm);
                            i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                            i.arbol.poner(permisos, atr::VALOR, Valor::Int(-1));
                            cambio = true;
                        }
                    }
                }
                Some("elegir") if cat == APARIENCIA => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let v = ap_fila.unwrap_or_else(|| i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int).max(-1 - FILAS_FIJAS as i64) + FILAS_FIJAS as i64);
                    let mut v = if v < 0 { -1 } else { v };
                    let antes = ap;
                    // S50: una tarjeta: la de un tema entero es su color (que trae modo y fondo); Claro y Oscuro, su modo,
                    // y con el acento de vuelta si se sale de un tema entero.
                    if v >= FILA_TEMA as i64 {
                        let k = (v as usize - FILA_TEMA).min(TEMAS.len() - 1);
                        let (color, oscuro) = TEMAS[k];
                        println!("  [centro] Tema: {}", nombre_tema(k));
                        v = match COLORES.iter().position(|c| c.1 == color).filter(|&k| k >= ACENTOS_SUELTOS) {
                            Some(k) => 2 + k as i64,
                            None => {
                                if (ACENTOS_SUELTOS..COLORES.len()).contains(&ap.color) {
                                    ap.color = ACENTO_DE_VUELTA;
                                }
                                oscuro as i64
                            }
                        };
                    }
                    match v {
                        0 | 1 => ap.oscuro = v == 1,
                        k if (2..2 + COLORES.len() as i64).contains(&k) => {
                            ap.color = (k - 2) as usize;
                            // S50, fase 2: un tema fijo (Zafiro, Terminal) trae su modo y su fondo.
                            if let Some((oscuro, fondo)) = tema_completo(COLORES[ap.color].1) {
                                ap.oscuro = oscuro;
                                // Sin mirar si está en la lista de Ajustes, que solo lleva los 16 primeros: el servicio lo dice.
                                let (estado, ..) = al_fondo(&alloc::format!("poner {}", fondo));
                                let guardado = if estado == 0 { guardar_en_envarc(FICHERO_FONDO_ENV) } else { -1 };
                                println!("  [centro] Tema {}: modo {}, fondo {} ({}; guardado: {})", COLORES[ap.color].0, if oscuro { "oscuro" } else { "claro" }, fondo, estado, guardado);
                            }
                        }
                        // C3: el color del fondo: su semilla, y sus esquemas si no estaban.
                        // S26: los programas de las cajas, como DashOS o con su aspecto de siempre. Se guarda y se da al
                        // compositor, que lo reparte a las cajas.
                        k if k == FILA_CAJAS_DASHOS as i64 || k == FILA_CAJAS_ORIGINAL as i64 => {
                            cajas.general = if k == FILA_CAJAS_DASHOS as i64 { Aspecto::Dashos } else { Aspecto::Original };
                            // Las excepciones por caja que ya digan lo mismo que el general sobran.
                            let general = cajas.general;
                            cajas.cajas.retain(|c| c.1 != general);
                            let texto = cajas.escribir();
                            if gt.is_some() && version_tema >= 3 {
                                let mut e = Escritor::new();
                                e.empezar(TEMA_OBJ, dashos_tema_v1::req::CAJAS).texto(Some(&texto)).fin();
                                c.mandar(&e);
                            }
                            println!("  [centro] Programas de las cajas: {}; {}", if general == Aspecto::Dashos { "como DashOS" } else { "originales" }, guardar_cajas(&cajas));
                            (lineas_registro, lista_fondos) = apariencia(&ap, &cajas);
                            i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                            cambio = true;
                        }
                        // Ampliar las ventanas Amiga: cada vez, la siguiente (automático, 1x, 2x, 3x y otra vez
                        // automático). Se guarda en `Desktop/boxes` (`scale amiga ...`; sin línea, automático) y se da
                        // al compositor, como el aspecto.
                        k if k == FILA_ESCALA_AMIGA as i64 => {
                            let siguiente = ESCALAS_AMIGA[i.arbol.leer(ap_escala, atr::VALOR).map_or(0, Valor::int).clamp(0, ESCALAS_AMIGA.len() as i64 - 1) as usize];
                            cajas.escalas.retain(|c| c.0 != Caja::Amiga);
                            if siguiente != Escala::Auto {
                                cajas.escalas.push((Caja::Amiga, siguiente));
                            }
                            let texto = cajas.escribir();
                            if gt.is_some() && version_tema >= 3 {
                                let mut e = Escritor::new();
                                e.empezar(TEMA_OBJ, dashos_tema_v1::req::CAJAS).texto(Some(&texto)).fin();
                                c.mandar(&e);
                            }
                            println!("  [centro] Ampliar ventanas Amiga: {}; {}", nombre_escala(siguiente), guardar_cajas(&cajas));
                            (lineas_registro, lista_fondos) = apariencia(&ap, &cajas);
                            i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                            cambio = true;
                        }
                        // La memoria de la caja Amiga: cada vez, el siguiente tope (64, 128, 256, 512, 1024 MB y otra
                        // vez 64). Se guarda en `Desktop/boxes` (`memory amiga ...`; sin línea, el de serie) y se da al
                        // compositor, que lo reparte a la caja: su 68k crece según pidan sus programas, hasta ahí.
                        k if k == FILA_MEMORIA_AMIGA as i64 => {
                            let siguiente = MEMORIAS_AMIGA[i.arbol.leer(ap_memoria, atr::VALOR).map_or(2, Valor::int).clamp(0, MEMORIAS_AMIGA.len() as i64 - 1) as usize];
                            cajas.memorias.retain(|c| c.0 != Caja::Amiga);
                            if siguiente != aspecto::MEMORIA_DE_SERIE {
                                cajas.memorias.push((Caja::Amiga, siguiente));
                            }
                            let texto = cajas.escribir();
                            if gt.is_some() && version_tema >= 3 {
                                let mut e = Escritor::new();
                                e.empezar(TEMA_OBJ, dashos_tema_v1::req::CAJAS).texto(Some(&texto)).fin();
                                c.mandar(&e);
                            }
                            let guardado = guardar_cajas(&cajas);
                            // S3: el tope de verdad lo pone el kernel; se lo pide `sesiones` (se lo dice el centro).
                            CAJAS_DICHAS.store((siguiente as u64) << 32 | tope_linux(&cajas) as u64, core::sync::atomic::Ordering::Release);
                            let tope = cajas_a_sesiones(siguiente, tope_linux(&cajas));
                            println!("  [centro] Memoria de la caja Amiga: {} MB; {}; tope del grupo: {}", siguiente, guardado, tope);
                            (lineas_registro, lista_fondos) = apariencia(&ap, &cajas);
                            i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                            cambio = true;
                        }
                        // Todo es una caja, tarea 2: el tope de la caja Linux. Se guarda en `Desktop/boxes` (`memory
                        // linux ...`; sin línea, automático) y se le dice a `sesiones`, que se lo pasa a la caja.
                        k if k == FILA_TOPE_LINUX as i64 => {
                            let siguiente = TOPES_LINUX[i.arbol.leer(ap_linux, atr::VALOR).map_or(0, Valor::int).clamp(0, TOPES_LINUX.len() as i64 - 1) as usize];
                            cajas.memorias.retain(|c| c.0 != Caja::Linux);
                            if siguiente != 0 {
                                cajas.memorias.push((Caja::Linux, siguiente));
                            }
                            let guardado = guardar_cajas(&cajas);
                            CAJAS_DICHAS.store((cajas.memoria_de_caja(Caja::Amiga) as u64) << 32 | siguiente as u64, core::sync::atomic::Ordering::Release);
                            let dicho = cajas_a_sesiones(cajas.memoria_de_caja(Caja::Amiga), siguiente);
                            println!("  [centro] Tope de la caja Linux: {}; {}; a la caja: {}", if siguiente == 0 { String::from("automático") } else { alloc::format!("{} MB", siguiente) }, guardado, dicho);
                            (lineas_registro, lista_fondos) = apariencia(&ap, &cajas);
                            i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                            cambio = true;
                        }
                        // El cursor: el estilo o el tamaño elegidos. Va al compositor como el tema, abajo.
                        k if k == FILA_CURSOR as i64 || k == FILA_CURSOR_TAMANO as i64 => {
                            let estilo = i.arbol.leer(ap_cursor, atr::VALOR).map_or(0, Valor::int).max(0) as usize;
                            let tamano = i.arbol.leer(ap_cursor_tam, atr::VALOR).map_or(0, Valor::int).clamp(0, 2) as u8;
                            ap.cursor = match estilo {
                                0 | 1 => Cursor::propio(estilo as u8, tamano),
                                k => temas_cursor.get(k - 2).and_then(|t| Cursor::instalado(t, tamano)).unwrap_or(Cursor::propio(0, tamano)),
                            };
                        }
                        k if k == FILA_PALETA as i64 => match colores_del_fondo(&mut ap, None) {
                            Ok(()) => ap.color = DEL_FONDO,
                            Err(porque) => println!("  [centro] Color del fondo: {}; se queda el de antes", porque),
                        },
                        // C3: otro fondo. Si `fondo` lo pone, se guarda; y si el color es el del fondo, sale del nuevo.
                        k if k >= FILAS_FIJAS as i64 && ((k as usize - FILAS_FIJAS) < lista_fondos.len()) => {
                            let nombre = lista_fondos[k as usize - FILAS_FIJAS].clone();
                            let (estado, semilla, w, h, ms, _) = al_fondo(&alloc::format!("poner {}", nombre));
                            if estado == 0 {
                                // `fondo` ya lo apuntó en `ENV:Desktop/wallpaper`: se guarda en `ENVARC:` (sin sesión, no).
                                let guardado = guardar_en_envarc(FICHERO_FONDO_ENV);
                                println!("  [centro] Fondo {}: en pantalla ({} × {}, {} ms), semilla {:06x}; guardado: {}", nombre, w, h, ms, semilla & 0xff_ffff, guardado);
                                if ap.color == DEL_FONDO && let Err(porque) = colores_del_fondo(&mut ap, Some(semilla)) {
                                    println!("  [centro] Color del fondo: {}; se queda el de antes", porque);
                                }
                            } else {
                                println!("  [centro] Fondo {}: no se pone ({}); se queda el de antes y el tema también", nombre, estado);
                            }
                            (lineas_registro, lista_fondos) = apariencia(&ap, &cajas);
                            i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                            cambio = true;
                        }
                        // Rama `fondos`: la herramienta de fondos (la última fila). La abre `fondo`, encima de todo.
                        // S57: el selector de fondos (la última fila): lo abre `wallpapers`, al ver la petición en
                        // `ENV:Desktop/wallpaper-request`.
                        k if k as usize + 1 == FILAS_FIJAS + lineas_registro.len() && lineas_registro.last().is_some_and(|l| l.starts_with(tr(1011, "Desktop wallpapers: open the selector (Amiga+W)…"))) => {
                            let r = pedir_selector_fondos();
                            println!("  [centro] Apariencia: abre el selector de fondos: {}", match r { Ok(_) => String::from("0"), Err(e) => e });
                        }
                        k if k as usize + 2 == FILAS_FIJAS + lineas_registro.len() && lineas_registro.iter().rev().nth(1).is_some_and(|l| l.starts_with(tr(240, "Desktop wallpapers: open the wallpaper tool…"))) => {
                            let (estado, ..) = al_fondo("abrir");
                            println!("  [centro] Apariencia: abre la herramienta de fondos: {}", estado);
                        }
                        // S37: los iconos de los ficheros (los de DashOS o un tema de Linux de `Home:Icons/`). Va a
                        // `ENV:` y se guarda en `ENVARC:`; el explorador lo lee al prepararse.
                        // S37: el estilo de los iconos: el siguiente (A, B, C y otra vez A), en `ENV:` y `ENVARC:`.
                        k if k == (FILAS_FIJAS + lista_fondos.len()) as i64 => {
                            let antes = leer_ajuste(FICHERO_ICONOS).ok();
                            let siguiente = antes.as_deref().map_or(Default::default(), kit::iconos::freedesktop::estilo_de).siguiente();
                            let texto = kit::iconos::freedesktop::texto_de_estilo(siguiente, antes.as_deref());
                            let usado = escribir_env(FICHERO_ICONOS, texto.as_bytes());
                            let guardado = if usado.is_ok() { guardar_en_envarc(FICHERO_ICONOS) } else { -1 };
                            println!("  [centro] Estilo de iconos: {}; en ENV: {:?}; guardado: {}", siguiente.nombre(), usado, guardado);
                            (lineas_registro, lista_fondos) = apariencia(&ap, &cajas);
                            i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                            cambio = true;
                        }
                        k if k > (FILAS_FIJAS + lista_fondos.len()) as i64 => {
                            let temas = temas_iconos();
                            let j = k as usize - FILAS_FIJAS - lista_fondos.len() - 1;
                            if j <= temas.len() {
                                let tema = if j == 0 { None } else { Some(temas[j - 1].0.as_str()) };
                                let antes = leer_ajuste(FICHERO_ICONOS).ok();
                                let texto = kit::iconos::freedesktop::texto_de_eleccion(tema, antes.as_deref());
                                let usado = escribir_env(FICHERO_ICONOS, texto.as_bytes());
                                let guardado = if usado.is_ok() { guardar_en_envarc(FICHERO_ICONOS) } else { -1 };
                                println!("  [centro] Iconos: {}; en ENV: {:?}; guardado: {}", tema.unwrap_or("los de DashOS"), usado, guardado);
                                (lineas_registro, lista_fondos) = apariencia(&ap, &cajas);
                                i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                                cambio = true;
                            }
                        }
                        _ => {}
                    }
                    if ap.guardable() != antes.guardable() || (v >= 0 && v < FILA_PALETA as i64) {
                        i.ctx.tema = ap.tema();
                        (lineas_registro, lista_fondos) = apariencia(&ap, &cajas);
                        i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                        if gt.is_some() {
                            let mut e = Escritor::new();
                            ap.mandar(&mut e, version_tema);
                            if ap.cursor != antes.cursor
                                && let Some(hecho) = mandar_cursor(&mut e, version_tema, &ap.cursor)
                            {
                                println!("  [centro] Apariencia: cursor {}", hecho);
                            }
                            c.mandar(&e);
                        }
                        // Se ve ya y va a `ENV:` (en uso); Guardar, Usar o cerrar deciden si se guarda.
                        ce.uso = ap;
                        match usar_apariencia(&ap) {
                            Ok(bytes) => {
                                *pendiente = true;
                                let releida = leer_apariencia().map(|g| g.guardable()) == Ok(ap.guardable());
                                println!("  [centro] Apariencia: {}, color {}; en ENV: ({} bytes); releída: {}", ap.modo(), ap.nombre(), bytes, if releida { "sí" } else { "no" });
                            }
                            Err(porque) => println!("  [centro] Apariencia: {}, color {}; en uso ({}: no se guarda)", ap.modo(), ap.nombre(), porque),
                        }
                        cambio = true;
                    }
                    sincronizar(&mut i, &ap, &cajas);
                    cambio = true;
                }
                // Ajustes en texto: Guardar (`ENV:` a `ENVARC:`, por `sesiones`), Usar (se queda en `ENV:`, sin guardar) y
                // Cancelar (vuelve a como estaba al abrir).
                Some("quitar") if cat == BARRA_CAT => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let g = guardar_en_envarc(FICHERO_BARRA);
                    BARRA_PENDIENTE.store(false, Ordering::Relaxed);
                    println!("  [centro] Barra: Guardar en ENVARC:: {}", g);
                    cambio = true;
                }
                Some("usar") if cat == BARRA_CAT => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    BARRA_PENDIENTE.store(false, Ordering::Relaxed);
                    println!("  [centro] Barra: Usar: en ENV:, sin guardar");
                }
                Some("cancelar") if cat == BARRA_CAT => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    cfg_barra = config_barra(&barra_al_abrir);
                    barra_k = 0;
                    let en_env = usar_barra(&cfg_barra);
                    BARRA_PENDIENTE.store(false, Ordering::Relaxed);
                    println!("  [centro] Barra: Cancelar: vuelve a como estaba; {}", en_env);
                    lineas_registro = filas_barras(&cfg_barra);
                    poner(&mut i, cat, &lista, &lineas_registro);
                    i.arbol.poner(editor, atr::VALOR, Valor::Int(0));
                    i.arbol.poner(editor, atr::TEXTO, Valor::Texto(String::from_utf8_lossy(&cfg_barra.escribir(None).unwrap_or_default()).into_owned()));
                    i.colocar(Rect::new(0, 0, medida.0, medida.1));
                    cambio = true;
                }
                Some("quitar") if cat == APARIENCIA => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let usado = usar_apariencia(&ap);
                    let e = if usado.is_ok() { guardar_en_envarc(FICHERO_TEMA) } else { -1 };
                    if e == 0 {
                        *pendiente = false;
                    }
                    println!("  [centro] Apariencia: Guardar: {}{}", e, usado.err().map_or(String::new(), |p| alloc::format!(" ({})", p)));
                }
                Some("usar") if cat == APARIENCIA => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    *pendiente = false;
                    println!("  [centro] Apariencia: Usar: en ENV:, sin guardar");
                }
                Some("cancelar") if cat == APARIENCIA => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let cursor_antes = ap.cursor;
                    ap = al_abrir;
                    ce.uso = ap;
                    *pendiente = false;
                    i.ctx.tema = ap.tema();
                    (lineas_registro, lista_fondos) = apariencia(&ap, &cajas);
                    i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                    if gt.is_some() {
                        let mut e = Escritor::new();
                        ap.mandar(&mut e, version_tema);
                        if ap.cursor != cursor_antes {
                            mandar_cursor(&mut e, version_tema, &ap.cursor);
                        }
                        c.mandar(&e);
                    }
                    let usado = usar_apariencia(&ap);
                    println!("  [centro] Apariencia: Cancelar: vuelve a {}, color {} ({})", ap.modo(), ap.nombre(), usado.map_or_else(|p| p, |b| alloc::format!("{} bytes en ENV:", b)));
                    sincronizar(&mut i, &ap, &cajas);
                    cambio = true;
                }
                Some("usar") | Some("cancelar") => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                }
                Some("elegir") if cat == DISCOS => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                    // La acción es la última fila de Discos (lo que diga depende del idioma: se mira el sitio).
                    if usize::try_from(v).is_ok_and(|v| v + 1 == lineas_registro.len()) {
                        let (estado, problemas) = comprobar_disco();
                        println!("  [centro] Comprobar el disco: {}, {} problemas", estado, problemas);
                        let linea = resultado_comprobar(estado, problemas);
                        lineas_registro = discos();
                        lineas_registro.insert(lineas_registro.len() - 1, linea);
                        i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                        i.arbol.poner(permisos, atr::VALOR, Valor::Int(-1));
                        i.arbol.poner(permisos, atr::PRIMERA, Valor::Int(0));
                        cambio = true;
                    }
                }
                Some("elegir") => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                }
                Some("quitar") | Some("quitar-supr") if cat != PERMISOS => {
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                }
                Some(como @ ("quitar" | "quitar-supr")) => {
                    let como = if como == "quitar" { "con el botón" } else { "con Supr" };
                    i.arbol.poner(marca, atr::TEXTO, Valor::Texto(String::new()));
                    let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                    if let Some((prog, serv)) = usize::try_from(v).ok().and_then(|v| lista.get(v)).cloned() {
                        let estado = retirar(&prog, &serv);
                        lista = concedidos();
                        println!("  [centro] quita a {} el permiso de {} {}: {}; quedan {}", prog, serv, como, estado, lista.len());
                        println!("  [centro] Permisos, lo que se ve: {}", filas(&lista));
                        i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(filas(&lista)));
                        i.arbol.poner(permisos, atr::VALOR, Valor::Int(-1));
                        i.arbol.poner(permisos, atr::PRIMERA, Valor::Int(0));
                        cambio = true;
                    }
                }
                _ => {}
            }
            // Trasfondo: el monitor a la vista se mide cada 2 s; lo elegido sigue en el mismo proceso.
            if cat == MONITOR_SIS && dashos::ahora_us().saturating_sub(vm.medido) >= CADA_MONITOR_US {
                let v = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int);
                let quitar_desde = if vm.sin_datos { 2 } else { 1 };
                let elegido = usize::try_from(v - quitar_desde).ok().and_then(|k| vm.filas.get(k)).map(|x| x.e.clave());
                medir_monitor(&mut vm);
                lineas_registro = lineas_monitor(&vm);
                i.arbol.poner(permisos, atr::OPCIONES, Valor::Texto(lineas_registro.join("|")));
                let quitar_desde = if vm.sin_datos { 2 } else { 1 };
                let nuevo = match elegido {
                    Some(c) => vm.filas.iter().position(|x| x.e.clave() == c).map_or(-1, |k| (k + quitar_desde) as i64),
                    None => v.min(0),
                };
                i.arbol.poner(permisos, atr::VALOR, Valor::Int(nuevo));
                cambio = true;
            }
            // S55: los botones de una lista, apagados sin nada elegido (Crear y Mi contraseña, no); y las listas que enseñan
            // todas sus filas, al día si cambió cuántas son.
            let sin_eleccion = i.arbol.leer(permisos, atr::VALOR).map_or(-1, Valor::int) < 0;
            let apagados: &[(kit::objetos::Obj, bool)] = match cat {
                PERMISOS | MONITOR_SIS => &[(quitar, sin_eleccion)],
                CUENTAS => &[(quitar, sin_eleccion), (grupo, sin_eleccion), (cancelar, false), (usar, false)],
                PANEL_CC => &[(quitar, sin_eleccion), (usar, sin_eleccion), (cancelar, sin_eleccion), (cc_ancho, sin_eleccion)],
                _ => &[(quitar, false), (usar, false), (cancelar, false)],
            };
            for &(o, si) in apagados {
                if i.arbol.leer(o, atr::DESACTIVADO).map_or(false, Valor::bool) != si {
                    i.arbol.poner(o, atr::DESACTIVADO, Valor::Bool(si));
                    cambio = true;
                }
            }
            let n_opciones = i.arbol.leer(permisos, atr::OPCIONES).map_or(0, |v| v.texto().split('|').count());
            let (filas, _) = filas_de(cat, n_opciones);
            if i.arbol.leer(permisos, atr::FILAS).map_or(0, Valor::int) != filas {
                i.arbol.poner(permisos, atr::FILAS, Valor::Int(filas));
                i.colocar(Rect::new(0, 0, medida.0, medida.1));
                cambio = true;
            }
            if cambio && configurada {
                presentar(&mut c, &mut i, px, medida, None);
            }
        }
    })();
    dashos::cerrar(m);
    r
}

/// C2: quién puede pedir "modo oscuro" o "modo claro" por el canal del centro, y leer o guardar los mosaicos del panel
/// ("panel leer", "panel guardar ..."): el panel rápido.
const PIDEN_MODO: &[&str] = &["panel"];

/// C2: el modo pedido por el panel, aunque la ventana esté cerrada: con el color guardado, se pone en el compositor
/// (una conexión de un momento) y, si se pudo, se guarda; si no, el disco no cambia (no dice algo que no se ve). El
/// estado: 0, o -1 si no se pudo poner.
fn aplicar_modo(oscuro: bool, uso: &mut Apariencia, via: &mut Option<ConVentana>) -> i32 {
    let ap = Apariencia { oscuro, ..*uso };
    if poner_en_compositor(&ap, None, false, via) != 0 {
        return -1;
    }
    *uso = ap;
    // En `ENV:` y guardado en `ENVARC:` (el panel no tiene Usar). Sin sesión, solo en uso.
    let guardado = match usar_apariencia(&ap) {
        Ok(_) => guardar_en_envarc(FICHERO_TEMA),
        Err(porque) => {
            println!("  [centro] modo (lo pide el panel): {}", porque);
            -2
        }
    };
    println!("  [centro] modo {} (lo pide el panel), guardado: {}", if oscuro { "oscuro" } else { "claro" }, guardado);
    0
}

/// Pone la apariencia (y, con `cajas`, el aspecto de los programas de las cajas, S26) en el compositor: por la conexión
/// de la ventana, si está abierta (sin esperar), o con una de un momento. 0 si el compositor lo hizo; -1 si no se pudo.
fn poner_en_compositor(ap: &Apariencia, cajas: Option<&Ajuste>, cursor: bool, via: &mut Option<ConVentana>) -> i32 {
    if let Some(v) = via.as_mut() {
        let Some(version) = v.tema else { return -1 };
        let mut e = Escritor::new();
        ap.mandar(&mut e, version);
        if cursor && let Some(hecho) = mandar_cursor(&mut e, version, &ap.cursor) {
            println!("  [centro] cursor: {}", hecho);
        }
        if let Some(cajas) = cajas
            && version >= 3
        {
            e.empezar(TEMA_OBJ, dashos_tema_v1::req::CAJAS).texto(Some(&cajas.escribir())).fin();
        }
        v.c.mandar(&e);
        return 0;
    }
    // Recién cerrada la conexión anterior, el compositor puede no haberla soltado aún: unos intentos.
    let mut conexion = None;
    for _ in 0..20 {
        if let Some(mut c) = Cliente::conectar() {
            if let Some(g) = c.globales() {
                conexion = Some((c, g));
                break;
            }
            adios_al_compositor();
        }
        dashos::dormir_us(50_000);
    }
    let Some((mut c, globales)) = conexion else { return -1 };
    // Al acabar, adiós al compositor: si no, la conexión siguiente le llega como la misma y rechaza sus objetos
    // ("número de objeto nuevo malo"); los reintentos lo tapaban.
    let adios = adios_al_compositor;
    let Some((gt, version)) = globales.iter().find(|g| g.1 == "dashos_tema_v1").map(|g| (g.0, g.2.min(11))) else {
        adios();
        return -1;
    };
    const SYNC: u32 = 44;
    let mut e = Escritor::new();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gt).texto(Some("dashos_tema_v1")).uint(version).uint(TEMA_OBJ).fin();
    ap.mandar(&mut e, version);
    // El cursor (2026-12-09), si cambió o al arrancar.
    if cursor && let Some(hecho) = mandar_cursor(&mut e, version, &ap.cursor) {
        println!("  [centro] cursor: {}", hecho);
    }
    if let Some(cajas) = cajas
        && version >= 3
    {
        e.empezar(TEMA_OBJ, dashos_tema_v1::req::CAJAS).texto(Some(&cajas.escribir())).fin();
        // S52: y al entrar, Ajustes > Ventanas (si el compositor sabe).
        if version >= 8 {
            e.empezar(TEMA_OBJ, dashos_tema_v1::req::VENTANAS).texto(Some(&leer_ventanas().texto())).fin();
        }
        // S58: y los efectos (si el compositor sabe).
        if version >= 11 {
            e.empezar(TEMA_OBJ, dashos_tema_v1::req::EFECTOS).texto(Some(&leer_efectos().a_texto())).fin();
        }
    }
    e.empezar(1, wl_display::req::SYNC).uint(SYNC).fin();
    c.mandar(&e);
    // Hasta que el compositor conteste al sync, no ha hecho lo de antes; un error de protocolo corta la conexión.
    while let Some((o, orden, _)) = c.evento() {
        if o == SYNC && orden == wayland::tablas::wl_callback::ev::DONE {
            adios();
            return 0;
        }
    }
    adios();
    -1
}

/// Adiós al compositor por el canal "ventanas". Con el compositor atareado (al arrancar) su cola puede estar llena: se
/// reintenta hasta 5 s. Un adiós perdido le dejaría la conexión vieja, y la siguiente (la ventana de Ajustes) le
/// llegaría como la misma: "número de objeto nuevo malo" (S26: pasó con el tema puesto al arrancar).
fn adios_al_compositor() {
    for _ in 0..5_000 {
        let e = dashos::canal_escribir(VENTANAS, &[wayland::canal::TROZO_ADIOS], &[]);
        if e == 0 || e == dashos::E_CERRADO {
            return;
        }
        dashos::dormir_us(1_000);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Ajustes en texto (`docs/bitacoras/ajustes-texto.md`): el centro vigila `ENV:` con los avisos de cambio del servicio
// de archivos (`VIGILAR`) y aplica lo que cambie sin reiniciar nada: el idioma (`ENV:Sys/locale`, o su IFF) y el tema
// (`ENV:Desktop/appearance`, que reparte el compositor a todos, la barra incluida). Lo cambie quien lo cambie: la
// orden `Ajuste`, un editor, otro programa.

/// La marca con que llega lo que el centro se manda a sí mismo por "yo:centro" (la que le pone `inicio`).
const MARCA_PROPIA: u64 = u64::MAX;
/// Cada cuánto se intenta vigilar `ENV:` mientras no se puede (antes de entrar nadie, o tras salir).
const CADA_VIGILAR_US: u64 = 2_000_000;
/// Lo que se vigila: `ENV:` (para ver aparecer los cajones; y los de la raíz, `windows` y `Sound`) y los cajones de los
/// ajustes que aplica. S53, paso 4: ya no `ENV:Escritorio`, que no tiene nada que se lea.
const VIGILA: [&str; 3] = ["ENV:", "ENV:Sys", "ENV:Desktop"];
/// El tema en texto: `modo` (claro u oscuro) y `acento` (un color de `ACENTOS`, o `fondo`).
const TEMA_TEXTO: &str = "ENV:Desktop/appearance";

/// Las vigilancias de `ENV:`: su número en el servicio (0, sin poner) y el temporizador de reintentar.
struct Vigila {
    ids: [u32; VIGILA.len()],
    temporizador: u32,
    /// Lo último que se dijo de un tema de `ENV:` que no se entiende: no se repite en cada aviso.
    dicho: Option<String>,
    /// Rama `fondos`: el último `ENV:Desktop/wallpaper` visto (si cambia, el fondo es otro y, con la paleta del fondo,
    /// el tema sale del nuevo).
    fondo_visto: Option<Vec<u8>>,
}

/// La llave "yo:centro" (para escribirse a sí mismo), o 0.
fn yo() -> u32 {
    dashos::llaves::Tabla::leer().buscar("yo:centro").unwrap_or(0)
}

impl Vigila {
    fn nueva() -> Vigila {
        Vigila { ids: [0; VIGILA.len()], temporizador: 0, dicho: None, fondo_visto: None }
    }

    /// Pone las vigilancias que falten (las que se pueden: sin `ENV:` no hay ninguna). Si falta alguna, el temporizador
    /// para reintentar; si están todas, sin él.
    fn armar(&mut self) {
        let yo = yo();
        if let (Some(tabla), Some(ses), true) = (dashos::asignaciones::pedir_tabla(SESIONES), Sesion::abrir(), yo != 0) {
            for (k, camino) in VIGILA.iter().enumerate() {
                if self.ids[k] != 0 {
                    continue;
                }
                let Ok((r, _)) = dashos::asignaciones::abrir(&mut PorSesion(&ses), &tabla, camino.as_bytes()) else { continue };
                let puerta = dashos::llave_duplicar(yo, dashos::ESCRIBIR | dashos::TRANSFERIR | dashos::UNA_VEZ, 0);
                if puerta > 0 {
                    let (e, id, _, _) = dashos::vigilar::vigilar(ARCHIVOS, ses.lectura, r.asa, puerta as u32, 2_000_000);
                    if e == dashos::protocolo::archivos::BIEN {
                        self.ids[k] = id;
                        println!("  [centro] vigila {} (avisos de cambio)", camino);
                    }
                }
                ses.pedir(dashos::protocolo::archivos::CERRAR, r.asa, 0, 0, "");
            }
        }
        // Sin `ENV:` no hay que vigilar dentro; con él, el cajón que falte se vigila al aparecer (lo dice el de `ENV:`).
        let falta_env = self.ids[0] == 0;
        if falta_env && self.temporizador == 0 && yo != 0 {
            let copia = dashos::llave_duplicar(yo, dashos::ESCRIBIR, 0);
            if copia > 0 {
                let t = dashos::temporizador_crear(copia as u32, CADA_VIGILAR_US, CADA_VIGILAR_US);
                dashos::cerrar(copia as u32);
                self.temporizador = if t > 0 { t as u32 } else { 0 };
            }
        } else if !falta_env && self.temporizador != 0 {
            dashos::cerrar(self.temporizador);
            self.temporizador = 0;
        }
    }

    /// Pide los avisos (los pone a cero: el siguiente cambio vuelve a sonar) y suelta las vigilancias que acabaron
    /// (`ENV:` se fue con la sesión, o se borró un cajón). Si hubo alguno.
    fn avisos(&mut self) -> bool {
        use dashos::protocolo::archivos as a;
        let Some(ses) = Sesion::abrir() else { return false };
        let (e, _, n, _, _) = ses.pedir(a::AVISOS, 0, 0, 0, "");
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

/// Unos textos de la ventana en el idioma en uso, para el registro: el título, una categoría, y la suma "System (N)" y la
/// caja Amiga del monitor (que salen del catálogo del kit).
fn lo_que_se_ve() -> String {
    let suma = monitor::Entrada { marca: 0, cpu_us: 0, memoria: 0, uid: 0, gid: 0, clase: monitor::M_SISTEMA, cuantos: 3, nombre: String::new(), escritorio: false };
    let caja = monitor::Entrada { clase: monitor::M_CAJA_AMIGA, cuantos: 0, ..suma.clone() };
    alloc::format!("{}; {}; {}; {}", tr(96, "Settings"), nombre_categoria(5), suma.visto(), caja.visto())
}

/// Algo cambió en `ENV:` (o es hora de reintentar vigilarlo): pide los avisos, vuelve a vigilar lo que falte, y aplica el
/// idioma y el tema si son otros.
fn al_cambiar_env(v: &mut Vigila, idioma: &mut Option<idiomas::Idiomas>, uso: &mut Apariencia, via: &mut Option<ConVentana>) {
    let hubo = v.avisos();
    let antes = v.ids;
    v.armar();
    // Recién armado (acaba de entrar alguien) o con avisos: se mira todo.
    if !hubo && antes == v.ids {
        return;
    }
    // Todo es una caja, tarea 2: la memoria de las cajas (`Desktop/boxes`), por si la de quien entra es otra.
    if let Ok(cajas) = leer_cajas() {
        cajas_al_dia(&cajas);
    }
    // Acaba de entrar alguien (sale `ENV:`): el fondo que tiene guardado.
    let semilla_al_entrar = if antes[0] == 0 && v.ids[0] != 0 { fondo_al_entrar() } else { None };
    // Rama `fondos`: otro `Desktop/wallpaper` (la herramienta de fondos, la orden `Wallpaper` o a mano): que `fondo` lo
    // ponga ("guardado": si ya lo puso, no lo repite) y, con la paleta del fondo, el tema sale del nuevo.
    let fondo_ahora = leer_ajuste(FICHERO_FONDO_ENV).ok();
    if semilla_al_entrar.is_some() {
        v.fondo_visto = fondo_ahora;
    } else if fondo_ahora.is_some() && fondo_ahora != v.fondo_visto {
        v.fondo_visto = fondo_ahora;
        if uso.color == DEL_FONDO {
            let (estado, semilla, _, _, _, nombre) = al_fondo("guardado");
            if estado == 0 && semilla != 0 && semilla != uso.semilla() {
                let mut ap = *uso;
                match colores_del_fondo(&mut ap, Some(semilla)) {
                    Ok(()) => {
                        let puesto = poner_en_compositor(&ap, None, false, via);
                        let usado = usar_apariencia(&ap);
                        println!("  [centro] fondo nuevo ({}): el tema sale de él, semilla {:06x}; en el compositor: {}; en ENV: {:?}", nombre, semilla & 0xff_ffff, if puesto == 0 { "sí" } else { "no" }, usado.is_ok());
                        if puesto == 0 {
                            *uso = ap;
                        }
                    }
                    Err(porque) => println!("  [centro] fondo nuevo ({}): {}; se queda el tema", nombre, porque),
                }
            }
        }
    }
    // El idioma: se carga otra vez sin mirar firmas (el aviso ya dice que cambió).
    if let (Some(tabla), Some(ses)) = (dashos::asignaciones::pedir_tabla(SESIONES), Sesion::abrir()) {
        let nuevo = idiomas::arrancar(&mut PorSesion(&ses), &tabla, &TEXTOS, CATALOGO);
        let de = |i: &idiomas::Idiomas| (i.local.idiomas.clone(), i.local.pais_nombre.clone());
        if idioma.as_ref().map(de) != Some(de(&nuevo)) {
            println!("  [centro] idioma en marcha: {} ({}), de {}", nuevo.local.idioma(), nuevo.local.pais_nombre, nuevo.origen.unwrap_or("lo de serie"));
            // Lo que se ve con él (el título, una categoría y una suma del monitor, del catálogo del kit): las pruebas de
            // arranque miran que Ajustes sale en castellano al entrar Ana y en inglés con `Setting language english`.
            println!("  [centro] se ve: {}", lo_que_se_ve());
        }
        *idioma = Some(nuevo);
    }
    // S10: dónde van los menús.
    aplicar_sitio_menus("ENV:Desktop/menus", via);
    // Las barras del escritorio, si cambiaron.
    barra_al_dia("ENV:");
    // El tema: el de `ENV:`, si es otro que el que está en uso. Sin tema guardado, al entrar, el que está en uso (con
    // la paleta del fondo que acaba de salir, si es la suya).
    let tema = match leer_apariencia() {
        Ok(ap) => {
            v.dicho = None;
            Some(ap)
        }
        Err(porque) if porque == "no hay" => {
            v.dicho = None;
            semilla_al_entrar.map(|_| *uso)
        }
        Err(porque) => {
            if v.dicho.as_deref() != Some(porque.as_str()) {
                println!("  [centro] {}: {}; se queda el tema que hay", TEMA_TEXTO, porque);
                v.dicho = Some(porque);
            }
            None
        }
    };
    if let Some(mut ap) = tema {
        // La paleta del fondo: al entrar, la del fondo que se acaba de poner (si es la que había, ya calculada). Sin
        // sus colores calculados: los del que está en uso, si es la misma paleta; si no, se calculan.
        if ap.color == DEL_FONDO && let Some(s) = semilla_al_entrar {
            let _ = colores_del_fondo(&mut ap, Some(s));
        } else if ap.color == DEL_FONDO && ap.fondo.is_none() {
            if uso.color == DEL_FONDO && uso.fondo.is_some() {
                ap.fondo = uso.fondo;
            } else {
                let _ = colores_del_fondo(&mut ap, None);
            }
        }
        if ap.guardable() != uso.guardable() {
            let puesto = poner_en_compositor(&ap, None, ap.cursor != uso.cursor, via);
            println!("  [centro] tema en marcha: {}, color {}, de {}; en el compositor: {}", ap.modo(), ap.nombre(), TEMA_TEXTO, if puesto == 0 { "sí" } else { "no" });
            if puesto == 0 {
                *uso = ap;
            }
        }
    }
}

/// S26: el centro es también el servicio del tema. Al arrancar, pone en el compositor lo guardado (si no hay nada, lo
/// de serie: claro, con la paleta del fondo, y los programas de las cajas como DashOS), y el compositor lo reparte a
/// quien escucha (los programas de DashOS y las cajas). Con la paleta del fondo, pide su color al fondo de escritorio y
/// calcula los esquemas si no estaban guardados para ese color (una vez; si estaban, ni eso). Sin fondo, el violeta de
/// referencia.
fn aplicar_al_arrancar() -> Apariencia {
    // Antes de entrar nadie: la de fábrica (por `ENVARC:`, su capa de `SYS:`), o la de serie.
    let mut ap = match leer_apariencia() {
        Ok(ap) => ap,
        Err(porque) => {
            if porque != "no hay" {
                println!("  [centro] al arrancar, {}: {}; la de serie", FICHERO_TEMA, porque);
            }
            Apariencia::DE_SERIE
        }
    };
    let cajas = leer_cajas().unwrap_or(Ajuste::DE_SERIE);
    let antes = ap.guardable();
    if ap.color == DEL_FONDO {
        // El fondo arranca antes que el centro, pero quizá aún no contesta (sin canal, -1; sin pantalla, -6): unos
        // intentos. Sin fondo que valga (-7, por ejemplo una imagen que no se lee), sin más.
        for intento in 0..8 {
            match colores_del_fondo(&mut ap, None) {
                Ok(()) => break,
                Err(porque) => {
                    let otra = porque.contains("(-1)") || porque.contains("(-6)");
                    if !otra || intento == 7 {
                        println!("  [centro] al arrancar, paleta del fondo: {}; el color de serie", porque);
                        break;
                    }
                    dashos::dormir_us(400_000);
                }
            }
        }
    }
    let mut puesto = -1;
    for _ in 0..10 {
        puesto = poner_en_compositor(&ap, Some(&cajas), true, &mut None);
        if puesto == 0 {
            break;
        }
        dashos::dormir_us(300_000);
    }
    // S10: los menús, si la de fábrica dice otra cosa que lo de serie.
    aplicar_sitio_menus("ENVARC:Desktop/menus", &mut None);
    // Lo calculado no se guarda: antes de entrar nadie no hay `ENV:` (se queda en uso).
    let guardado: Option<i32> = None;
    let _ = antes;
    println!(
        "  [centro] al arrancar: tema {}, color {} ({:06x}), programas de las cajas {}; en el compositor: {}{}",
        ap.modo(),
        ap.nombre(),
        ap.semilla() & 0xff_ffff,
        if cajas.general == Aspecto::Dashos { "como DashOS" } else { "originales" },
        if puesto == 0 { "sí" } else { "no" },
        guardado.map_or(String::new(), |g| alloc::format!("; guardado: {}", g))
    );
    ap
}

// ---------------------------------------------------------------------------------------------------------------
// El canal y la ventana a la vez (rama `centro-vivo`): con la ventana de Ajustes abierta, el centro sigue atendiendo
// su canal (los avisos de cambio de `ENV:`, la barra, el panel, otro "abrir"). Un hilo aparte lee el canal, deja cada
// mensaje en una cola y despierta a quien atiende: sin ventana, al bucle principal, que espera en una palabra; con ella,
// al bucle de la ventana, tocando la puerta de su conexión con el compositor (un proceso solo espera en un canal). Como
// el de `fondo`. Lo que haya que poner en el compositor con la ventana abierta (el tema, los menús) va por la conexión
// de la ventana: el compositor lleva una por proceso, y otra de un momento se le mezclaría con la suya.

/// Un mensaje del canal "centro": los datos, las llaves y la marca.
struct Mensaje {
    datos: Vec<u8>,
    llaves: Vec<u32>,
    marca: u64,
}

/// La cola entre el hilo del canal y quien atiende. Llena, el hilo espera a que se saque alguno: lo de detrás se queda en
/// la cola del canal, que limita el kernel, y no se tira nada.
static COLA: dashos::hilos::Cola<Mensaje, MAX_COLA> = dashos::hilos::Cola::nueva();
const MAX_COLA: usize = 16;
/// Cuántos mensajes ha dejado el hilo en la cola: el bucle principal, sin ventana, espera en ella.
static LLEGADOS: AtomicU32 = AtomicU32::new(0);
/// Cuántos se han sacado con la cola llena: el hilo, con la cola llena, espera en ella.
static SACADOS: AtomicU32 = AtomicU32::new(0);
/// Nadie más puede escribir en el canal: al vaciar la cola, el centro acaba.
static CANAL_CERRADO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// La puerta de la conexión de la ventana abierta (0: sin ventana). Se usa y se cambia con el cerrojo de la cola tomado:
/// así el hilo nunca escribe por una llave ya cerrada (y quizá dada después a otra cosa).
static PUERTA: AtomicU32 = AtomicU32::new(0);
/// La marca de esa puerta: lo que llega por ella no se mezcla con lo del compositor.
const MARCA_PUERTA: u64 = 0xce47_0001;
/// La pila del hilo del canal: solo lee y copia mensajes.
const PILA_HILO: usize = 32 << 10;

/// Llegó algo (o se cerró el canal): despierta al bucle principal y, si hay ventana, toca su puerta.
fn avisar_llegada() {
    LLEGADOS.fetch_add(1, Ordering::Release);
    dashos::hilos::despertar(&LLEGADOS, 1);
    COLA.con(|_| {
        let p = PUERTA.load(Ordering::Acquire);
        if p != 0 {
            // Llena la cola del canal de la ventana, el timbre sobra: ya hay otros esperando.
            dashos::canal_escribir(p, &[1], &[]);
        }
    });
}

/// El hilo del canal "centro": recoge cada mensaje y lo deja en la cola.
fn hilo_canal(_: u64) -> u64 {
    let mut buf = [0u8; MAX_DATOS];
    let mut ll = [0u32; MAX_LLAVES];
    loop {
        let (n, k, marca) = match recibir(CANAL, &mut buf, &mut ll) {
            Recibido::Mensaje { n, k, marca } => (n, k, marca),
            Recibido::Cerrado => {
                CANAL_CERRADO.store(true, Ordering::Release);
                avisar_llegada();
                return 0;
            }
            Recibido::Nada => continue,
        };
        let mut m = Some(Mensaje { datos: buf[..n].to_vec(), llaves: ll[..k].to_vec(), marca });
        loop {
            let visto = SACADOS.load(Ordering::Acquire);
            // Llena, `meter` la devuelve y se espera.
            m = COLA.con(|c| m.take().and_then(|x| c.meter(x).err()));
            if m.is_none() {
                break;
            }
            dashos::hilos::esperar(&SACADOS, visto, 0);
        }
        avisar_llegada();
    }
}

/// El siguiente mensaje de la cola, si hay. Si estaba llena, despierta al hilo.
fn sacar() -> Option<Mensaje> {
    let (llena, m) = COLA.con(|c| (c.llena(), c.sacar()));
    if m.is_some() && llena {
        SACADOS.fetch_add(1, Ordering::Release);
        dashos::hilos::despertar(&SACADOS, 1);
    }
    m
}

/// La puerta de la ventana que se abre (0, ninguna) o, al cerrarse, que ya no la hay (y se suelta la que había).
fn poner_puerta(p: u32) {
    COLA.con(|_| {
        let antes = PUERTA.swap(p, Ordering::AcqRel);
        if antes != 0 && antes != p {
            dashos::cerrar(antes);
        }
    });
}

/// Lo que el centro lleva entre un mensaje y otro (con la ventana abierta, también).
struct Centro {
    /// El directorio de `inicio` (sin marca): la marca y el nombre de cada cliente del canal.
    nombres: alloc::collections::BTreeMap<u64, String>,
    /// Pedidos que no se entienden (los tres primeros se dicen).
    malos: u64,
    /// La apariencia en uso: la ponen el arranque, la ventana, el panel y los cambios de `ENV:`.
    uso: Apariencia,
    idioma: Option<idiomas::Idiomas>,
    vigila: Vigila,
    /// S27, oleada 3: los avisos y el centro de control que se dieron (al servicio y al panel).
    dados: (Option<avisos_ajustes::Ajustes>, Option<cc_rejilla::Rejilla>),
}

/// Atiende un mensaje del canal. Si pide abrir Ajustes en una categoría, la categoría y la llave para contestar al
/// cerrarla (si trajo): eso lo hace quien llama (abrirla, o con la ventana abierta, pasar a ella).
fn atender(m: Mensaje, ce: &mut Centro, via: &mut Option<ConVentana>) -> Option<(usize, Option<u32>)> {
    let (buf, n, ll, k, marca) = (&m.datos[..], m.datos.len(), &m.llaves[..], m.llaves.len(), m.marca);
    // Lo suyo: un timbre del servicio de archivos o el temporizador de reintentar.
    if marca == MARCA_PROPIA {
        cerrar_llaves(ll);
        al_cambiar_env(&mut ce.vigila, &mut ce.idioma, &mut ce.uso, via);
        aplicar_avisos_y_cc(&mut ce.dados);
        return None;
    }
    // Sin marca: las entradas del directorio de `inicio` (8 bytes de marca y 16 de nombre), para saber quién es quién.
    if marca == 0 {
        if n == 24 && ce.nombres.len() < 64 {
            let de = u64::from_le_bytes(buf[..8].try_into().unwrap());
            let nombre = &buf[8..24];
            let nombre = core::str::from_utf8(&nombre[..nombre.iter().position(|&c| c == 0).unwrap_or(16)]).unwrap_or("");
            ce.nombres.insert(de, nombre.into());
        }
        cerrar_llaves(ll);
        return None;
    }
    // S27, oleada 6: la zona horaria del sistema (`SYS:Prefs/timezone`), para el reloj de la pantalla de bloqueo de
    // `guardian`, que no lee ficheros. Solo eso, y a quien la pida: no es nada que guardar ni cambia nada.
    if buf == b"zona" && k >= 1 {
        let zona = zona_del_sistema();
        dashos::canal_escribir(ll[0], zona.as_bytes(), &[]);
        cerrar_llaves(ll);
        return None;
    }
    let pedido = core::str::from_utf8(buf).unwrap_or("");
    let categoria = pedido.strip_prefix("abrir ").and_then(|c| CATEGORIAS.iter().position(|x| x.0 == c));
    // C2: el modo y los mosaicos del panel, solo del panel rápido. A otro, lo de un pedido que no vale (-1).
    let del_panel = ce.nombres.get(&marca).is_some_and(|n| PIDEN_MODO.contains(&n.as_str()));
    let modo = match pedido {
        "modo oscuro" => Some(true),
        "modo claro" => Some(false),
        _ => None,
    }
    .filter(|_| del_panel);
    let de_la_barra = ce.nombres.get(&marca).is_some_and(|n| n == "barra");
    // Rama `fondos`: la herramienta de fondos (el panel rápido, la barra, el escritorio): la abre `fondo`.
    if buf == b"abrir fondos" {
        let (estado, ..) = al_fondo("abrir");
        println!("  [centro] abre la herramienta de fondos (lo pide {}): {}", ce.nombres.get(&marca).map_or("alguien", |n| n.as_str()), estado);
        if k >= 1 {
            dashos::canal_escribir(ll[0], &estado.to_le_bytes(), &[]);
        }
        cerrar_llaves(ll);
        return None;
    }
    // Las barras: solo la barra (por el nombre que da `inicio`) se suscribe, con su memoria y su puerta.
    if buf == b"barra suscribir" {
        if de_la_barra && k == 2 {
            let bien = suscribir_barra(ll[0], ll[1]);
            println!("  [centro] la barra se suscribe a las barras: {}", if bien { "sí" } else { "no (memoria que no vale)" });
            if bien {
                barra_al_dia("al suscribirse");
            }
        } else {
            // A otro, lo de un pedido que no vale (-1), por la primera llave; y nada más.
            println!("  [centro] suscribirse a las barras sin ser la barra: no");
            if k >= 1 {
                dashos::canal_escribir(ll[0], &(-1i32).to_le_bytes(), &[]);
            }
            cerrar_llaves(ll);
        }
        return None;
    }
    // S27, oleada 3: el panel da su puerta ("cc vigilar"): por ella le llega el centro de control cada vez que cambie. Se
    // le contesta con el que hay.
    if del_panel && buf == b"cc vigilar" && k >= 2 {
        let antes = PUERTA_PANEL.swap(ll[1], Ordering::Relaxed);
        if antes != 0 {
            dashos::cerrar(antes);
        }
        let r = leer_cc().unwrap_or_else(|e| {
            println!("  [centro] {}: {}; se queda el de serie", FICHERO_CC, e);
            cc_rejilla::Rejilla::de_serie()
        });
        println!("  [centro] el panel vigila el centro de control: {} mosaicos; se lo da: {}", r.n, dar_cc_al_panel(&r));
        dashos::canal_escribir(ll[0], &0i32.to_le_bytes(), &[]);
        ce.dados.1 = Some(r);
        dashos::cerrar(ll[0]);
        cerrar_llaves(&ll[2..]);
        return None;
    }
    // La barra da su puerta ("avisos vigilar"): por ella le llegan los ajustes de los avisos.
    if de_la_barra && buf == b"avisos vigilar" && k >= 2 {
        let antes = PUERTA_AVISOS_BARRA.swap(ll[1], Ordering::Relaxed);
        if antes != 0 {
            dashos::cerrar(antes);
        }
        let a = leer_ajustes_avisos().unwrap_or(avisos_ajustes::Ajustes::DE_SERIE);
        println!("  [centro] la barra vigila los avisos: emergentes {}; se los da: {}", a.posicion.nombre(), dar_ajustes_a_avisos(&a));
        dashos::canal_escribir(ll[0], &0i32.to_le_bytes(), &[]);
        ce.dados.0 = Some(a);
        dashos::cerrar(ll[0]);
        cerrar_llaves(&ll[2..]);
        return None;
    }
    // El panel guarda lo que se editó en él (en bytes): en `ENV:` y en `ENVARC:`. Lo que no vale, -1 y nada.
    if del_panel && let Some(bytes) = buf.strip_prefix(b"cc guardar ") {
        let estado: i32 = match cc_rejilla::Rejilla::leer_bytes(bytes) {
            Some(r) => {
                let hecho = usar_cc(&r, true);
                println!("  [centro] centro de control (lo pide el panel): {} mosaicos; {}", r.n, hecho);
                ce.dados.1 = Some(r);
                if hecho.contains("guardado: 0") { 0 } else { -3 }
            }
            None => {
                println!("  [centro] centro de control (lo pide el panel): no se entiende; nada");
                -1
            }
        };
        if k >= 1 {
            dashos::canal_escribir(ll[0], &estado.to_le_bytes(), &[]);
        }
        cerrar_llaves(ll);
        return None;
    }
    if let Some(oscuro) = modo {
        let estado = aplicar_modo(oscuro, &mut ce.uso, via);
        if k >= 1 {
            dashos::canal_escribir(ll[0], &estado.to_le_bytes(), &[]);
        }
        cerrar_llaves(ll);
        return None;
    }
    match categoria {
        Some(cat) => {
            println!("  [centro] abre {}", CATEGORIAS[cat].1);
            // Si trae llave, se contesta por ella al cerrar la ventana (0); lo demás que traiga sobra.
            cerrar_llaves(ll.get(1..).unwrap_or(&[]));
            Some((cat, ll.first().copied()))
        }
        None => {
            // Los tres primeros se dicen; los demás (una inundación) solo se cuentan.
            ce.malos += 1;
            if ce.malos <= 3 {
                println!("  [centro] pedido que no se entiende ({} bytes): nada", n);
            }
            // Si trae llave, se contesta -1: el pedido no valía (y no se abrió nada).
            if k >= 1 {
                dashos::canal_escribir(ll[0], &(-1i32).to_le_bytes(), &[]);
            }
            cerrar_llaves(ll);
            None
        }
    }
}

fn principal() -> u64 {
    dashos::monton::con_nombre(&"centro");
    // La apariencia, lo primero; el idioma (paso 4), antes de abrir ninguna ventana. Va tras poner el tema, que no
    // enseña textos: así el tema no espera a `sesiones` (la tabla de nombres) ni a los ficheros de idioma.
    let uso = aplicar_al_arrancar();
    let mut ce = Centro { nombres: alloc::collections::BTreeMap::new(), malos: 0, uso, idioma: poner_idioma(None), vigila: Vigila::nueva(), dados: (None, None) };
    // Ajustes en texto: vigilar `ENV:` (sin sesión aún, se reintenta con un temporizador).
    ce.vigila.armar();
    aplicar_avisos_y_cc(&mut ce.dados);
    // El canal "centro", en su hilo (vive lo que el programa).
    let pila: &'static mut [u8] = alloc::vec![0u8; PILA_HILO].leak();
    if dashos::hilos::crear(hilo_canal, 0, pila, 0) < 0 {
        println!("  [centro] no se pudo lanzar el hilo de su canal");
        return 1;
    }
    loop {
        let visto = LLEGADOS.load(Ordering::Acquire);
        while let Some(m) = sacar() {
            let Some((cat, llave)) = atender(m, &mut ce, &mut None) else { continue };
            ce.idioma = poner_idioma(ce.idioma.take());
            let mut respuestas: Vec<u32> = llave.into_iter().collect();
            ventana(cat, &mut ce, &mut respuestas);
            // Lo de `ENV:` se aplicó con la ventana abierta; esto, por si algo se quedó sin dar.
            aplicar_avisos_y_cc(&mut ce.dados);
            // A quien pidió abrirla con una llave (también si lo pidió con la ventana ya abierta): 0, cerrada.
            for l in respuestas {
                dashos::canal_escribir(l, &0i32.to_le_bytes(), &[]);
                dashos::cerrar(l);
            }
        }
        if CANAL_CERRADO.load(Ordering::Acquire) && COLA.con(|c| c.is_empty()) {
            return 0;
        }
        let plazo = if QUEDA_POR_DAR.load(Ordering::Relaxed) { DAR_OTRA_VEZ_US } else { 0 };
        dashos::hilos::esperar(&LLEGADOS, visto, plazo);
        dar_lo_que_queda(&mut ce.dados);
    }
}
