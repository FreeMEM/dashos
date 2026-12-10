//! S32: la ventana "Instalar DashOS", un asistente por pasos como los de siempre, todo dibujado (sin texto en bloque;
//! lo pidió el usuario el 2026-11-28). Solo en vivo (arrancado del pendrive): la lanza `inicio` junto al instalador.
//! Hace lo mismo que la orden `Instalar` del Shell, por el mismo servicio.
//!
//! 1. Bienvenida: qué es, que nada cambia hasta el final y qué arrancará después.
//! 2. Disco: una tarjeta por disco, con su barra; el pendrive del que se arrancó sale apagado, con el porqué.
//! 3. Dónde: el disco "Ahora" y "Con DashOS", y una tarjeta por opción (junto a Linux o Windows, encogiéndolo; en el
//!    espacio libre; borrar el disco), cada una con cómo quedaría o, apagada, por qué no se puede. Al encoger, un
//!    deslizador reparte el sitio entre DashOS (de `plan::MINIMO_DASHOS` a lo más que se pueda) y el otro sistema.
//!    Borrar el disco nunca se elige solo.
//! 4. Resumen: el disco antes y después, los pasos con su icono, los avisos y, si algo se encoge o se borra, la casilla
//!    "He hecho una copia de seguridad", que hace falta para instalar. En la Pi, qué arranca por omisión.
//! 5. Instalando: `guardian` pide la contraseña de un administrador para ese plan (la tanda "instalar-sistema
//!    <número>"); con ella, el instalador lo aplica y va contando por una página compartida (la tercera llave de
//!    `INSTALAR`): las fases con su marca, una barra y lo copiado del sistema.
//! 6. Listo: el resultado, con "Reiniciar ahora" (por `sesiones`, que deja a esta ventana reiniciar) o "Volver".
//!
//! Con el ratón; Intro hace lo principal de la página y Esc vuelve atrás. Los dibujos salen de los tramos exactos de
//! "ver" y del plan (líneas "#=", `plan::tramos_exactos`); los pasos, de las líneas "#   - " del plan.
//!
//! Llaves, por su nombre: "vivo-original" (solo para que `inicio` la lance en vivo), "ventanas", "instalador" y
//! "sesiones". Sin "sesiones" (el pendrive en vivo de la Pi 5, sin `guardian`), solo enseña: "Instalar ahora" va apagado.
//!
//! Para las pruebas escribe en el registro cada página con dónde está lo que se puede pulsar ("página disco: siguiente
//! en (x, y), ...") y lo que pasa ("plan de nvme0 (encoger 2) en pantalla").

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../ventana_cliente.rs"]
mod ventana_cliente;
// S56, paso 1a: la zona horaria, la cuenta y el nombre del equipo (los pasos del asistente, con la Bienvenida), y lo que
// se escribe con ellos en el disco nuevo.
#[path = "../instalador/ajustes.rs"]
#[allow(dead_code)]
mod ajustes;
#[allow(unused_imports)]
mod cuentas {
    pub use dashos::cuentas::*;
}
#[path = "../asistente.rs"]
#[allow(dead_code)]
mod asistente;
#[path = "../idiomas.rs"]
#[allow(dead_code)]
mod idiomas;
/// El catálogo de la ventana (aún no lo hay: sus textos de antes van en castellano, S53 paso 4); el del kit trae los de
/// los pasos del asistente.
const CATALOGO: (&str, u32) = ("instalar", 1);
static TEXTOS: idiomas::Puesto = idiomas::Puesto::nuevo();

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use dashos::println;
use kit::controles::Contexto;
use kit::iconos::simbolo;
use kit::iconos::Simbolo;
use kit::lienzo::{Color, Lienzo, Rect};
use kit::tema::Tema;
use kit::texto::Fuente;
use ventana_cliente::*;
use wayland::tablas::{wl_buffer, wl_compositor, wl_display, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface, xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland::Escritor;

dashos::programa!(principal);
dashos::monton!();

/// Lo más que mide la ventana. Si el compositor dice que cabe menos (`configure_bounds`, antes del primer `configure`),
/// se hace de ese tamaño.
const ANCHO: i32 = 960;
const ALTO: i32 = 720;
/// Lo menos: más estrecha, las tarjetas no caben en su fila.
const ANCHO_MIN: i32 = 640;
const ALTO_MIN: i32 = 480;
const MARGEN: i32 = 24;
const VA_TEXTO: usize = 0x47_0000_0000;
const VA_LISTA: usize = 0x46_0000_0000;
const MAX_TEXTO: usize = 64 * 1024;
/// La página del progreso de una instalación, compartida con el instalador.
const VA_PROGRESO: usize = 0x49_0000_0000;
/// S56, paso 1a: como en el servicio `instalador`: la línea tras el plan con los ajustes del primer arranque, y la de la
/// respuesta con el código de recuperación de la cuenta nueva.
const MARCA_AJUSTES: &str = "#== ajustes\n";
const LINEA_CODIGO: &str = "#= recuperacion\t";

/// Los fondos de las tarjetas (Material 3, superficie clara: contenedor bajo y alto).
const FONDO_TARJETA: Color = 0xfff3_edf7;
const FONDO_ENCIMA: Color = 0xffec_e6f0;
const FONDO_AVISO: Color = 0xfffc_eeda;
const TEXTO_AVISO: Color = 0xff6b_4500;
const GRIS: Color = 0xff79_747e;

/// Una orden al instalador (como `ordenes/src/base/instalar.rs`): (estado, texto).
fn pedir(llave: u32, orden: u32, entrada: &str, plazo: u64) -> Option<(i32, String)> {
    let m = dashos::memoria_crear(MAX_TEXTO);
    if (m as i32) <= 0 || dashos::memoria_proyectar(m, VA_TEXTO, true) != 0 {
        return None;
    }
    let n = entrada.len().min(MAX_TEXTO);
    unsafe { core::slice::from_raw_parts_mut(VA_TEXTO as *mut u8, n) }.copy_from_slice(&entrada.as_bytes()[..n]);
    let copia = dashos::llave_duplicar(m, dashos::LEER | dashos::ESCRIBIR | dashos::TRANSFERIR, 0);
    let (lectura, suyo) = dashos::canal_crear();
    let mut p = [0u8; 8];
    p[0..4].copy_from_slice(&orden.to_le_bytes());
    p[4..8].copy_from_slice(&(n as u32).to_le_bytes());
    let mut r = [0u8; 8];
    let res = if copia > 0 && dashos::canal_escribir(llave, &p, &[suyo, copia as u32]) == 0 {
        let (k, _, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut [], plazo);
        (k == 8).then(|| {
            let largo = (u32::from_le_bytes(r[4..8].try_into().unwrap()) as usize).min(MAX_TEXTO);
            let t = unsafe { core::slice::from_raw_parts(VA_TEXTO as *const u8, largo) };
            (i32::from_le_bytes(r[0..4].try_into().unwrap()), String::from_utf8_lossy(t).into_owned())
        })
    } else {
        None
    };
    dashos::cerrar(lectura);
    dashos::memoria_quitar(VA_TEXTO);
    dashos::cerrar(m);
    res
}

/// La tanda "instalar <n>" a `sesiones`: `guardian` pide la contraseña de un administrador. 0 si se confirmó.
fn confirmar(sesiones: u32, n: u32) -> i32 {
    use dashos::protocolo::sesiones as s;
    let lista = format!("install-system {}\n", n);
    let mem = dashos::memoria_crear(lista.len());
    if (mem as i32) <= 0 || dashos::memoria_proyectar(mem, VA_LISTA, true) != 0 {
        return -1;
    }
    unsafe { core::slice::from_raw_parts_mut(VA_LISTA as *mut u8, lista.len()) }.copy_from_slice(lista.as_bytes());
    dashos::memoria_quitar(VA_LISTA);
    let (lectura, suyo) = dashos::canal_crear();
    let mut m = [0u8; 8];
    m[0..4].copy_from_slice(&s::TANDA.to_le_bytes());
    m[4..8].copy_from_slice(&(lista.len() as u32).to_le_bytes());
    let r = if dashos::canal_escribir(sesiones, &m, &[suyo, mem]) == 0 {
        let mut r = [0u8; 256];
        let (n, _, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut [], 160_000_000);
        if n > 0 { dashos::tanda::Resultado::de_bytes(&r[..n as usize]).map_or(-1, |r| r.estado) } else { -1 }
    } else {
        -1
    };
    dashos::cerrar(lectura);
    r
}

fn crc32(t: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in t {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

/// La partición que se puede encoger para hacer sitio en el disco `d`, según el texto de "ver": la mayor con NTFS
/// (Windows) o ext2/3/4 (Linux). Su número y de quién es. Si no tiene sitio o algo lo impide, lo dice el plan.
fn encogible(ver: &str, d: &str) -> Option<(u32, &'static str)> {
    let mut dentro = false;
    let mut mejor: Option<(u64, u32, &'static str)> = None;
    for l in ver.lines() {
        if let Some(r) = l.strip_prefix("disco ") {
            dentro = r.split_ascii_whitespace().next() == Some(d);
            continue;
        }
        let Some((n, resto)) = l.trim_start().split_once(": ") else { continue };
        let (Ok(n), true) = (n.parse::<u32>(), dentro && l.starts_with("  ")) else { continue };
        let quien = if resto.contains(", NTFS") {
            "Windows"
        } else if resto.contains(", ext2") || resto.contains(", ext3") || resto.contains(", ext4") {
            "Linux"
        } else {
            continue;
        };
        let tam = tamano_texto(resto);
        if mejor.is_none_or(|m| tam > m.0) {
            mejor = Some((tam, n, quien));
        }
    }
    mejor.map(|m| (m.1, m.2))
}

/// El tamaño entre paréntesis al final de una línea ("(3,4 GB)"), en MB, para comparar.
fn tamano_texto(l: &str) -> u64 {
    let Some(t) = l.rsplit_once('(').and_then(|(_, t)| t.strip_suffix(')')) else { return 0 };
    let Some((num, unidad)) = t.split_once(' ') else { return 0 };
    let (ent, dec) = num.split_once(',').unwrap_or((num, "0"));
    let decimas = ent.parse::<u64>().unwrap_or(0) * 10 + dec.chars().next().and_then(|c| c.to_digit(10)).unwrap_or(0) as u64;
    decimas * match unidad { "TB" => 1024 * 1024, "GB" => 1024, _ => 1 } / 10
}

/// Un tramo de "#=": dónde empieza y acaba (sectores), su tamaño escrito y su nombre.
struct Tramo<'a> {
    desde: u64,
    hasta: u64,
    tam: &'a str,
    nombre: &'a str,
}

/// Los tramos de la clase `clase` ("ahora", "antes" o "despues") del disco `d` en `t`, con los sectores del disco.
fn tramos<'a>(t: &'a str, d: &str, clase: &str) -> (u64, Vec<Tramo<'a>>) {
    let (mut sectores, mut dentro, mut v) = (0u64, false, Vec::new());
    for l in t.lines() {
        let Some(r) = l.strip_prefix("#= ") else { continue };
        let c: Vec<&str> = r.split('\t').collect();
        match c.as_slice() {
            ["disco", n, s] | ["disco", n, s, _] => {
                dentro = *n == d;
                if dentro {
                    sectores = s.parse().unwrap_or(0);
                }
            }
            [k, a, b, tam, nombre] if dentro && *k == clase => {
                if let (Ok(desde), Ok(hasta)) = (a.parse(), b.parse()) {
                    v.push(Tramo { desde, hasta, tam, nombre });
                }
            }
            _ => {}
        }
    }
    (sectores, v)
}

/// Los bytes por sector del disco `d` en `t` (la línea "#= disco"; 512 si no lo dice).
fn tam_sector(t: &str, d: &str) -> u64 {
    t.lines()
        .filter_map(|l| l.strip_prefix("#= disco\t"))
        .map(|r| r.split('\t').collect::<Vec<_>>())
        .find(|c| c.first() == Some(&d))
        .and_then(|c| c.get(2).and_then(|x| x.parse().ok()))
        .unwrap_or(512)
}

/// Un número de un "#= <clave> <número>" de `t`.
fn numero_de(t: &str, clave: &str) -> Option<u64> {
    t.lines().find_map(|l| l.strip_prefix("#= ")?.strip_prefix(clave)?.strip_prefix('\t')?.trim().parse().ok())
}

/// Un tamaño en bytes como lo escribe el plan ("4,3 GB", "512 MB").
fn tamano(b: u64) -> String {
    const GB: u64 = 1 << 30;
    if b >= GB {
        format!("{},{} GB", b / GB, b % GB * 10 / GB)
    } else {
        format!("{} MB", b >> 20)
    }
}

/// El color de una partición por lo que es, y su nombre corto.
fn color_de(nombre: &str, tema: &Tema) -> (Color, &'static str) {
    if nombre.contains("DashOS, DashFS") {
        (tema.primario, "DashOS")
    } else if nombre.contains("arranque de DashOS") {
        (0xff9a_82db, "Arranque de DashOS")
    } else if nombre.contains("Linux") || nombre.contains(", ext") {
        (0xffd9_7a1c, "Linux")
    } else if nombre.contains("NTFS") || nombre.contains("Windows") {
        (0xff1f_6fb5, "Windows")
    } else if nombre.contains("EFI") || nombre.contains("FAT") {
        (0xff3f_8f72, "Arranque")
    } else {
        (tema.contorno, "Otra")
    }
}

/// Lo que va entre comillas en un nombre ("rootfs"), si lo hay.
fn etiqueta(nombre: &str) -> Option<&str> {
    let (_, r) = nombre.split_once('"')?;
    let (e, _) = r.split_once('"')?;
    (!e.is_empty()).then_some(e)
}

/// La primera parte de un motivo (hasta los dos puntos), con mayúscula: "Linux está casi lleno".
fn motivo_corto(t: &str) -> String {
    let p = t.lines().next().unwrap_or("").split(": ").next().unwrap_or("");
    let mut c = p.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::from("No se puede"),
    }
}

/// Las líneas de `texto` que caben en `ancho` a `tam` píxeles, cortando por palabras.
fn envolver(f: &mut Fuente, texto: &str, tam: u32, ancho: i32) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let mut linea = String::new();
    for p in texto.split(' ').filter(|p| !p.is_empty()) {
        let prueba = if linea.is_empty() { String::from(p) } else { format!("{} {}", linea, p) };
        if !linea.is_empty() && f.medir(&prueba, tam).ancho > ancho {
            v.push(core::mem::take(&mut linea));
            linea = String::from(p);
        } else {
            linea = prueba;
        }
    }
    if !linea.is_empty() {
        v.push(linea);
    }
    v
}

/// `texto` en una línea de `ancho` a `tam` píxeles: entero si cabe; si no, recortado por palabras con "…".
fn recortar(f: &mut Fuente, texto: &str, tam: u32, ancho: i32) -> String {
    if f.medir(texto, tam).ancho <= ancho {
        return String::from(texto);
    }
    let mut t = String::new();
    for p in texto.split(' ') {
        let prueba = if t.is_empty() { format!("{}…", p) } else { format!("{} {}…", t, p) };
        if f.medir(&prueba, tam).ancho > ancho {
            break;
        }
        t = if t.is_empty() { String::from(p) } else { format!("{} {}", t, p) };
    }
    t.push('…');
    t
}

/// Los pasos ("#   - ", con sus líneas de continuación) y los avisos ("# Aviso: ") de un plan.
fn pasos_y_avisos(plan: &str) -> (Vec<String>, Vec<String>) {
    let (mut pasos, mut avisos): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for l in plan.lines() {
        if let Some(r) = l.strip_prefix("#   - ") {
            pasos.push(String::from(r.trim()));
        } else if let Some(r) = l.strip_prefix("#     ") {
            if let Some(u) = pasos.last_mut() {
                u.push(' ');
                u.push_str(r.trim());
            }
        } else if let Some(r) = l.strip_prefix("# Aviso: ") {
            avisos.push(String::from(r.trim()));
        }
    }
    (pasos, avisos)
}

/// El icono de un paso, por lo que dice.
fn icono_paso(p: &str, tema: &Tema) -> (Simbolo, Color) {
    if p.contains("SE BORRA") || p.contains("se pierde") {
        (simbolo::DELETE, tema.error)
    } else if p.contains("copia de las tablas") {
        (simbolo::SHIELD, tema.primario)
    } else if p.contains("encoge") {
        (simbolo::TUNE, tema.primario)
    } else if p.contains("autoboot") || p.contains("menú de arranque") || p.contains("próximo arranque") {
        (simbolo::RESTART_ALT, tema.primario)
    } else if p.starts_with("Se crea") || p.contains("se añade") {
        (simbolo::ADD, tema.primario)
    } else {
        (simbolo::CHECK, tema.primario)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Opcion {
    Encoger,
    Hueco,
    Borrar,
}

/// Una opción con su plan (o por qué no se puede).
struct Eleccion {
    op: Opcion,
    modo: String,
    plan: Result<String, String>,
}

/// Las páginas del asistente, en orden.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pagina {
    Bienvenida,
    Disco,
    Donde,
    /// S56, paso 1a: la zona horaria, y la cuenta con el nombre del equipo.
    Zona,
    Cuenta,
    Resumen,
    Instalando,
    Listo,
}

impl Pagina {
    fn nombre(self) -> &'static str {
        match self {
            Pagina::Bienvenida => "bienvenida",
            Pagina::Disco => "disco",
            Pagina::Donde => "dónde",
            Pagina::Zona => "zona",
            Pagina::Cuenta => "cuenta",
            Pagina::Resumen => "resumen",
            Pagina::Instalando => "instalando",
            Pagina::Listo => "listo",
        }
    }
}

/// Lo que se puede pulsar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Zona {
    Empezar,
    Atras,
    Siguiente,
    Disco(usize),
    Tarjeta(usize),
    Deslizador,
    Copia,
    Casilla,
    Instalar,
    Reiniciar,
    Volver,
    /// S56: lo de un paso del asistente (una fila, un campo).
    Paso(asistente::Toque),
}

impl Zona {
    fn nombre(self) -> String {
        match self {
            Zona::Empezar => String::from("empezar"),
            Zona::Atras => String::from("atrás"),
            Zona::Siguiente => String::from("siguiente"),
            Zona::Disco(k) => format!("disco {}", k),
            Zona::Tarjeta(k) => format!("opción {}", k),
            Zona::Deslizador => String::from("deslizador"),
            Zona::Copia => String::from("copia"),
            Zona::Casilla => String::from("casilla"),
            Zona::Instalar => String::from("instalar"),
            Zona::Reiniciar => String::from("reiniciar"),
            Zona::Volver => String::from("volver"),
            Zona::Paso(t) => t.nombre(),
        }
    }
}

/// Un disco de "ver": su nombre, su tamaño escrito y, si no se ofrece, por qué.
struct DiscoInfo {
    nombre: String,
    tam: String,
    no: Option<String>,
}

/// Las fases que se enseñan mientras se instala, con las palabras de `Entorno::apuntar` que las empiezan y las acaban.
const FASES: &[(&str, &[&str], &[&str])] = &[
    ("Comprobar el disco y el plan", &["plan comprobado"], &["plan comprobado"]),
    ("Guardar una copia de las tablas", &["copia de las tablas"], &["copia de las tablas"]),
    ("Hacer sitio", &["encoger la partición", "ext4 ya cabe"], &["encogida", "ext4 ya cabe"]),
    ("Copiar DashOS", &["copiando el sistema"], &["sistema copiado"]),
    ("Preparar el arranque", &["formateando", "cargador", "partición de arranque", "autoboot", "entrada ", "NVRAM"], &["cargador puesto", "partición de arranque de DashOS lista", "menú de arranque", "autoboot"]),
    ("Escribir la tabla de particiones", &["tabla de particiones escrita", "tabla MBR escrita"], &["tabla de particiones escrita", "tabla MBR escrita"]),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum EstadoFase {
    Pendiente,
    EnCurso,
    Hecha,
}

struct Estado {
    ver: String,
    discos: Vec<DiscoInfo>,
    disco: Option<usize>,
    /// Lo que se encoge en el disco elegido (número y de quién), si hay algo.
    parte: Option<(u32, &'static str)>,
    solo_ver: bool,
    es_pi: bool,
    primero: bool,
    opciones: Vec<Eleccion>,
    elegida: Option<usize>,
    /// Al encoger: lo que se pide para DashOS (bytes; None, lo más que se pueda) y el máximo (el del plan sin pedir).
    pedido_dashos: Option<u64>,
    max_dashos: u64,
    min_dashos: u64,
    /// Al encoger: lo menos que se queda el otro sistema (con lo más para DashOS).
    min_otro: u64,
    arrastrando: bool,
    copia_hecha: bool,
    pagina: Pagina,
    fases: Vec<EstadoFase>,
    copia: (u64, u64),
    paso_texto: String,
    resultado: (bool, String, String),
    encima: Option<Zona>,
    /// S56, paso 1a: el idioma y el teclado del sistema (los de la primera pantalla del pendrive), la zona, la cuenta
    /// con el nombre del equipo, y el código de recuperación de la cuenta nueva (para enseñarlo al acabar).
    idioma: String,
    teclado: String,
    zona: asistente::PasoZona,
    cuenta: asistente::PasoCuenta,
    codigo: String,
}

impl Estado {
    fn nombre_disco(&self) -> Option<&str> {
        self.disco.and_then(|k| self.discos.get(k)).map(|d| d.nombre.as_str())
    }

    /// Pide los planes de todas las opciones del disco elegido (al elegir disco, al cambiar la casilla de la Pi o el
    /// tamaño de DashOS).
    fn pedir_planes(&mut self, inst: u32) {
        let Some(d) = self.nombre_disco().map(String::from) else { return };
        self.parte = encogible(&self.ver, &d);
        let mut ops = Vec::new();
        if let Some((n, _)) = self.parte {
            ops.push((Opcion::Encoger, format!("encoger {}", n)));
        }
        ops.push((Opcion::Hueco, String::from("hueco")));
        ops.push((Opcion::Borrar, String::from("disco-entero")));
        let defecto = if self.es_pi && self.primero { "defecto dashos\n" } else { "" };
        let pedido = self.pedido_dashos;
        self.opciones = ops
            .into_iter()
            .map(|(op, modo)| {
                let con_tamano = match (op, pedido) {
                    (Opcion::Encoger, Some(b)) => format!("{} {}", modo, b),
                    _ => modo.clone(),
                };
                let plan = match pedir(inst, 2, &format!("disco {}\npedido {}\n{}", d, con_tamano, defecto), 30_000_000) {
                    Some((0, t)) => Ok(t),
                    Some((_, t)) => Err(t),
                    None => Err(String::from("el instalador no contesta")),
                };
                Eleccion { op, modo, plan }
            })
            .collect();
        // El máximo para DashOS al encoger: lo que da el plan sin tamaño pedido.
        if pedido.is_none() {
            if let Some(Ok(p)) = self.opciones.iter().find(|o| o.op == Opcion::Encoger).map(|o| &o.plan) {
                self.max_dashos = bytes_dashos(p, &d);
                self.min_dashos = numero_de(p, "dashos-minimo").unwrap_or(4 << 30);
                self.min_otro = bytes_otro(p, &d);
            }
        }
        // Borrar el disco nunca queda elegido solo.
        if self.elegida.is_some_and(|k| self.opciones.get(k).is_none_or(|e| e.plan.is_err())) {
            self.elegida = None;
        }
    }

    /// S56: lo elegido, como lo escribe el servicio.
    fn ajustes(&self) -> ajustes::Ajustes {
        let c = &self.cuenta.campos;
        ajustes::Ajustes {
            idioma: self.idioma.clone(),
            teclado: self.teclado.clone(),
            zona: String::from(self.zona.zona),
            completo: String::from(c[asistente::COMPLETO].texto.trim()),
            usuario: String::from(c[asistente::USUARIO].texto.trim()),
            equipo: ajustes::equipo_normal(&c[asistente::EQUIPO].texto),
        }
    }

    fn eleccion(&self) -> Option<&Eleccion> {
        self.elegida.and_then(|k| self.opciones.get(k))
    }

    fn plan_elegido(&self) -> Option<&str> {
        self.eleccion().and_then(|e| e.plan.as_deref().ok())
    }

    /// Si se puede pasar de la página de ahora a la siguiente.
    fn puede_seguir(&self) -> bool {
        match self.pagina {
            Pagina::Bienvenida => true,
            Pagina::Disco => self.disco.and_then(|k| self.discos.get(k)).is_some_and(|d| d.no.is_none()),
            Pagina::Donde => self.plan_elegido().is_some(),
            Pagina::Zona | Pagina::Cuenta => true,
            _ => false,
        }
    }

    /// Si "Instalar ahora" está encendido: hay plan, no es solo para ver y, si algo se encoge o se borra, se marcó que
    /// hay copia de seguridad.
    fn puede_instalar(&self) -> bool {
        !self.solo_ver && self.plan_elegido().is_some() && (self.copia_hecha || self.eleccion().is_some_and(|e| e.op == Opcion::Hueco))
    }

    /// Un aviso del instalador mientras instala: qué fase empieza o acaba.
    fn avisar(&mut self, linea: &str) {
        self.paso_texto = String::from(linea);
        for (k, (_, empieza, acaba)) in FASES.iter().enumerate() {
            let empieza = empieza.iter().any(|p| linea.contains(p));
            let acaba = acaba.iter().any(|p| linea.contains(p));
            if empieza || acaba {
                // Lo que estaba en curso y no es esta, se da por hecho; y lo de antes, también (la página del progreso se
                // mira cada 200 ms: un aviso rápido puede no verse).
                for (j, f) in self.fases.iter_mut().enumerate() {
                    if j != k && (*f == EstadoFase::EnCurso || j < k) {
                        *f = EstadoFase::Hecha;
                    }
                }
                self.fases[k] = if acaba { EstadoFase::Hecha } else { EstadoFase::EnCurso };
            }
        }
    }

    /// Lo que va de la instalación, de 0 a 1000.
    fn por_mil(&self) -> u64 {
        let total = self.fases.len().max(1) as u64;
        let hechas = self.fases.iter().filter(|f| **f == EstadoFase::Hecha).count() as u64;
        let copia = FASES.iter().position(|f| f.0 == "Copiar DashOS").filter(|&k| self.fases.get(k) == Some(&EstadoFase::EnCurso));
        let dentro = match (copia, self.copia) {
            (Some(_), (h, t)) if t > 0 => h * 1000 / t,
            _ => 0,
        };
        ((hechas * 1000 + dentro) / total).min(1000)
    }
}

/// Los bytes de la partición de DashOS en un plan (el tramo "despues" que es DashOS).
fn bytes_dashos(plan: &str, d: &str) -> u64 {
    let ts = tam_sector(plan, d);
    let (_, despues) = tramos(plan, d, "despues");
    despues.iter().find(|t| t.nombre.contains("DashOS, DashFS")).map_or(0, |t| (t.hasta - t.desde) * ts)
}

/// Los bytes del sistema que se encoge (Linux o Windows) en un plan.
fn bytes_otro(plan: &str, d: &str) -> u64 {
    let ts = tam_sector(plan, d);
    let (_, despues) = tramos(plan, d, "despues");
    despues.iter().find(|t| t.nombre.contains("encogida")).map_or(0, |t| (t.hasta - t.desde) * ts)
}

/// El nombre en llano de un aviso del instalador (lo que va en la pantalla de progreso).
fn fase_actual(e: &Estado) -> &'static str {
    e.fases
        .iter()
        .position(|f| *f == EstadoFase::EnCurso)
        .or_else(|| e.fases.iter().position(|f| *f == EstadoFase::Pendiente))
        .map_or("Terminando", |k| FASES[k].0)
}

/// Una barra con las particiones a escala: lo libre, en gris; cada una, al menos 6 píxeles; su nombre dentro si cabe.
fn barra(l: &mut Lienzo, ctx: &mut Contexto, r: Rect, sectores: u64, ts: &[Tramo]) {
    let tema = ctx.tema;
    l.redondeado(r, 8, tema.variante_superficie);
    if sectores == 0 {
        return;
    }
    let mut ocupada = r.x;
    for t in ts {
        let a = r.x + (t.desde as u128 * r.w as u128 / sectores as u128) as i32;
        let b = r.x + (t.hasta as u128 * r.w as u128).div_ceil(sectores as u128) as i32;
        let a = a.max(ocupada).min(r.x + r.w - 6);
        let b = b.max(a + 6).min(r.x + r.w);
        ocupada = b;
        let (color, corto) = color_de(t.nombre, &tema);
        let s = Rect::new(a + 1, r.y + 2, (b - a - 2).max(2), r.h - 4);
        l.redondeado(s, 6, color);
        let corto = if corto == "Arranque de DashOS" { "Arranque" } else { corto };
        let m = ctx.medium.medir(corto, 13).ancho;
        if m + 12 <= s.w && s.h >= 18 {
            ctx.medium.dibujar(l, s.x + (s.w - m) / 2, s.y + s.h / 2 + 5, corto, 13, 0xffff_ffff);
        }
    }
}

/// La leyenda de unos tramos: un punto de color y "Linux «rootfs» 4,3 GB" (con "nueva" si lo es). Devuelve dónde acaba.
fn leyenda(l: &mut Lienzo, ctx: &mut Contexto, x: i32, y: i32, ancho: i32, ts: &[Tramo]) -> i32 {
    let tema = ctx.tema;
    let (mut lx, mut ly) = (x, y + 14);
    for t in ts {
        let (color, corto) = color_de(t.nombre, &tema);
        let mut rotulo = String::from(corto);
        if let Some(e) = etiqueta(t.nombre) {
            rotulo = format!("{} «{}»", rotulo, e);
        }
        let nueva = t.nombre.contains("nueva");
        let w = 16 + ctx.medium.medir(&rotulo, 13).ancho + 6 + ctx.regular.medir(t.tam, 13).ancho + if nueva { 52 } else { 0 } + 22;
        if lx > x && lx + w > x + ancho {
            (lx, ly) = (x, ly + 20);
        }
        l.redondeado(Rect::new(lx, ly - 10, 10, 10), 5, color);
        ctx.medium.dibujar(l, lx + 16, ly, &rotulo, 13, tema.sobre_superficie);
        let tx = lx + 16 + ctx.medium.medir(&rotulo, 13).ancho + 6;
        ctx.regular.dibujar(l, tx, ly, t.tam, 13, tema.sobre_variante_superficie);
        if nueva {
            let px = tx + ctx.regular.medir(t.tam, 13).ancho + 8;
            l.redondeado(Rect::new(px, ly - 13, 44, 18), 9, tema.contenedor_primario);
            ctx.medium.dibujar(l, px + 7, ly, "nueva", 12, tema.sobre_contenedor_primario);
        }
        lx += w;
    }
    ly + 8
}

/// Un botón: relleno (el principal), de texto (los demás) o apagado, con su texto centrado.
fn boton(l: &mut Lienzo, ctx: &mut Contexto, r: Rect, texto: &str, principal: bool, activo: bool, encima: bool, peligro: bool) {
    let tema = ctx.tema;
    let base = if peligro { tema.error } else { tema.primario };
    let letra = if !activo {
        l.redondeado(r, r.h / 2, tema.variante_superficie);
        GRIS
    } else if principal {
        l.redondeado(r, r.h / 2, if encima { mezclar(base, 0xff00_0000, 40) } else { base });
        tema.sobre_primario
    } else {
        if encima {
            l.redondeado(r, r.h / 2, FONDO_ENCIMA);
        }
        base
    };
    let m = ctx.medium.medir(texto, 15).ancho;
    ctx.medium.dibujar(l, r.x + (r.w - m) / 2, r.y + r.h / 2 + 6, texto, 15, letra);
}

/// `a` con un poco de `b` (de 0 a 255).
fn mezclar(a: Color, b: Color, n: u32) -> Color {
    let c = |s: u32| (((a >> s) & 0xff) * (255 - n) + ((b >> s) & 0xff) * n) / 255;
    0xff00_0000 | c(16) << 16 | c(8) << 8 | c(0)
}

/// Una casilla con su texto. Devuelve su zona.
fn casilla(l: &mut Lienzo, ctx: &mut Contexto, x: i32, y: i32, texto: &str, marcada: bool) -> Rect {
    let tema = ctx.tema;
    let caja = Rect::new(x, y, 20, 20);
    if marcada {
        l.redondeado(caja, 4, tema.primario);
        ctx.simbolos.pintar(l, caja.x + 1, caja.y + 1, 18, simbolo::CHECK, tema.sobre_primario);
    } else {
        l.borde(caja, 4, 2, tema.sobre_variante_superficie);
    }
    ctx.regular.dibujar(l, x + 30, y + 15, texto, 14, tema.sobre_superficie);
    let m = ctx.regular.medir(texto, 14).ancho;
    Rect::new(x - 4, y - 8, 30 + m + 8, 36)
}

/// Un icono en un círculo de color suave.
fn icono_redondo(l: &mut Lienzo, ctx: &mut Contexto, x: i32, y: i32, lado: i32, s: Simbolo, fondo: Color, color: Color) {
    l.redondeado(Rect::new(x, y, lado, lado), lado / 2, fondo);
    let i = lado * 3 / 5;
    ctx.simbolos.pintar(l, x + (lado - i) / 2, y + (lado - i) / 2, i, s, color);
}

/// La tarjeta del disco: icono, nombre y tamaño; la barra de ahora y, con un plan, la de después y su leyenda.
fn tarjeta_disco(l: &mut Lienzo, ctx: &mut Contexto, e: &Estado, r: Rect, d: &str, plan: Option<&str>) {
    let tema = ctx.tema;
    l.redondeado(r, 16, FONDO_TARJETA);
    icono_redondo(l, ctx, r.x + 16, r.y + 14, 40, simbolo::HARD_DRIVE, tema.contenedor_primario, tema.primario);
    let tam = e.discos.iter().find(|x| x.nombre == d).map_or("", |x| x.tam.as_str());
    ctx.medium.dibujar(l, r.x + 68, r.y + 32, &format!("Disco {}", d), 16, tema.sobre_superficie);
    ctx.regular.dibujar(l, r.x + 68, r.y + 50, tam, 13, tema.sobre_variante_superficie);
    let (s_ahora, ahora) = tramos(&e.ver, d, "ahora");
    let col = 96;
    let (bx, bw) = (r.x + 16 + col, r.w - 32 - col);
    ctx.medium.dibujar(l, r.x + 16, r.y + 84, "Ahora", 13, tema.sobre_variante_superficie);
    barra(l, ctx, Rect::new(bx, r.y + 66, bw, 28), s_ahora, &ahora);
    match plan.map(|p| tramos(p, d, "despues")) {
        Some((s_d, ts)) => {
            ctx.medium.dibujar(l, r.x + 16, r.y + 122, "Con DashOS", 13, tema.primario);
            barra(l, ctx, Rect::new(bx, r.y + 104, bw, 28), s_d, &ts);
            leyenda(l, ctx, bx, r.y + 138, bw, &ts);
        }
        None => {
            leyenda(l, ctx, bx, r.y + 100, bw, &ahora);
        }
    }
}

/// El paso a paso de arriba: Disco · Dónde · Resumen · Instalar, con el de ahora resaltado.
fn pasos_arriba(l: &mut Lienzo, ctx: &mut Contexto, e: &Estado, ancho: i32) {
    let tema = ctx.tema;
    let pasos = [
        (Pagina::Disco, "Disco"),
        (Pagina::Donde, "Dónde"),
        (Pagina::Zona, asistente::PasoZona::corto()),
        (Pagina::Cuenta, asistente::PasoCuenta::corto()),
        (Pagina::Resumen, "Resumen"),
        (Pagina::Instalando, "Instalar"),
    ];
    let actual = pasos.iter().position(|(p, _)| *p == e.pagina).unwrap_or(if e.pagina == Pagina::Listo { pasos.len() } else { 0 });
    // Si no caben todos con su nombre (en la mitad de la ventana), solo el de ahora lo lleva.
    let completo: i32 = pasos.iter().map(|(_, t)| 28 + ctx.medium.medir(t, 13).ancho).sum::<i32>() + 24 * (pasos.len() as i32 - 1);
    let con_nombre = |k: usize| completo <= ancho / 2 + 40 || k == actual;
    let pasos: Vec<(Pagina, &str)> = pasos.iter().enumerate().map(|(k, (p, t))| (*p, if con_nombre(k) { *t } else { "" })).collect();
    let anchos: Vec<i32> = pasos.iter().map(|(_, t)| if t.is_empty() { 22 } else { 28 + ctx.medium.medir(t, 13).ancho }).collect();
    let total: i32 = anchos.iter().sum::<i32>() + 24 * (pasos.len() as i32 - 1);
    let mut x = ancho - MARGEN - total;
    let y = MARGEN + 8;
    for (k, (_, t)) in pasos.iter().enumerate() {
        let (fondo, letra, texto) = if k < actual {
            (tema.primario, tema.sobre_primario, None)
        } else if k == actual {
            (tema.primario, tema.sobre_primario, Some(format!("{}", k + 1)))
        } else {
            (tema.variante_superficie, GRIS, Some(format!("{}", k + 1)))
        };
        l.redondeado(Rect::new(x, y, 22, 22), 11, fondo);
        match texto {
            None => ctx.simbolos.pintar(l, x + 3, y + 3, 16, simbolo::CHECK, letra),
            Some(n) => {
                let m = ctx.medium.medir(&n, 12).ancho;
                ctx.medium.dibujar(l, x + (22 - m) / 2, y + 16, &n, 12, letra);
            }
        }
        ctx.medium.dibujar(l, x + 28, y + 16, t, 13, if k <= actual { tema.sobre_superficie } else { GRIS });
        x += anchos[k];
        if k + 1 < pasos.len() {
            l.rellenar(Rect::new(x + 4, y + 11, 16, 1), tema.variante_contorno);
            x += 24;
        }
    }
}

/// Todo lo de la ventana. Devuelve las zonas que se pueden pulsar.
fn dibujar(l: &mut Lienzo, ctx: &mut Contexto, e: &mut Estado, ancho: i32, alto: i32) -> Vec<(Rect, Zona)> {
    let tema = ctx.tema;
    let mut zonas = Vec::new();
    let todo = Rect::new(0, 0, ancho, alto);
    l.borrar(todo, tema.superficie);
    let w = ancho - 2 * MARGEN;
    let pie = alto - MARGEN - 44;
    // Los botones de abajo: "Atrás" a la izquierda y el principal a la derecha.
    let r_principal = Rect::new(ancho - MARGEN - 170, pie, 170, 44);
    let r_atras = Rect::new(ancho - MARGEN - 170 - 12 - 110, pie, 110, 44);

    if e.solo_ver && e.pagina != Pagina::Bienvenida {
        let m = ctx.medium.medir("Solo para ver", 13).ancho;
        let chip = Rect::new(MARGEN, pie + 7, m + 44, 30);
        l.redondeado(chip, 8, tema.contenedor_terciario);
        ctx.simbolos.pintar(l, chip.x + 10, chip.y + 6, 18, simbolo::LOCK, tema.sobre_contenedor_terciario);
        ctx.medium.dibujar(l, chip.x + 34, chip.y + 20, "Solo para ver", 13, tema.sobre_contenedor_terciario);
    }

    match e.pagina {
        Pagina::Bienvenida => {
            let cx = ancho / 2;
            let y = (alto / 2 - 200).max(MARGEN);
            l.redondeado(Rect::new(cx - 44, y, 88, 88), 26, tema.primario);
            let m = ctx.medium.medir("D", 56).ancho;
            ctx.medium.dibujar(l, cx - m / 2, y + 66, "D", 56, tema.sobre_primario);
            let t = "Te damos la bienvenida a DashOS";
            let m = ctx.regular.medir(t, 28).ancho;
            ctx.regular.dibujar(l, cx - m / 2, y + 134, t, 28, tema.sobre_superficie);
            let t = if e.solo_ver { "Mira cómo quedaría DashOS en este ordenador. Desde aquí no se escribe nada." } else { "Este asistente instala DashOS en este ordenador." };
            let m = ctx.regular.medir(t, 15).ancho;
            ctx.regular.dibujar(l, cx - m / 2, y + 162, t, 15, tema.sobre_variante_superficie);
            let arranque = if e.es_pi {
                "En la Raspberry Pi, tu Linux sigue arrancando como siempre; DashOS, cuando tú lo pidas."
            } else {
                "DashOS se añade al menú de arranque del ordenador; lo que ya había sigue ahí."
            };
            let filas: [(Simbolo, &str, &str); 3] = [
                (simbolo::SHIELD, "Nada cambia hasta el final", "Puedes mirar todas las opciones: el disco no se toca hasta que lo confirmes."),
                (simbolo::HARD_DRIVE, "Junto a lo que ya tienes", "DashOS puede compartir el disco con Linux o Windows, o usar uno vacío."),
                (simbolo::RESTART_ALT, "Tú eliges qué arranca", arranque),
            ];
            let fw = w.min(620);
            let fx = cx - fw / 2;
            let mut fy = y + 196;
            for (s, titulo, texto) in filas {
                icono_redondo(l, ctx, fx, fy, 40, s, tema.contenedor_primario, tema.primario);
                ctx.medium.dibujar(l, fx + 56, fy + 16, titulo, 15, tema.sobre_superficie);
                let t = recortar(&mut ctx.regular, texto, 13, fw - 56);
                ctx.regular.dibujar(l, fx + 56, fy + 35, &t, 13, tema.sobre_variante_superficie);
                fy += 56;
            }
            boton(l, ctx, r_principal, "Empezar", true, true, e.encima == Some(Zona::Empezar), false);
            zonas.push((r_principal, Zona::Empezar));
        }
        Pagina::Disco => {
            pasos_arriba(l, ctx, e, ancho);
            ctx.regular.dibujar(l, MARGEN, MARGEN + 26, "Elige el disco", 26, tema.sobre_superficie);
            ctx.regular.dibujar(l, MARGEN, MARGEN + 50, "Dónde va a ir DashOS. La barra enseña lo que tiene ahora.", 14, tema.sobre_variante_superficie);
            let mut y = MARGEN + 72;
            if e.discos.is_empty() {
                ctx.regular.dibujar(l, MARGEN, y + 20, "No hay ningún disco donde instalar.", 16, tema.sobre_superficie);
            }
            for (k, di) in e.discos.iter().enumerate() {
                let r = Rect::new(MARGEN, y, w, 92);
                if r.y + r.h > pie - 8 {
                    break;
                }
                let activo = di.no.is_none();
                let elegido = e.disco == Some(k);
                let fondo = if elegido { tema.contenedor_primario } else if e.encima == Some(Zona::Disco(k)) && activo { FONDO_ENCIMA } else { FONDO_TARJETA };
                l.redondeado(r, 14, fondo);
                if elegido {
                    l.borde(r, 14, 2, tema.primario);
                }
                icono_redondo(l, ctx, r.x + 16, r.y + 14, 36, simbolo::HARD_DRIVE, if activo { tema.contenedor_primario } else { tema.variante_superficie }, if activo { tema.primario } else { GRIS });
                ctx.medium.dibujar(l, r.x + 64, r.y + 30, &format!("Disco {}", di.nombre), 15, if activo { tema.sobre_superficie } else { GRIS });
                let sub = match &di.no {
                    Some(m) => m.clone(),
                    None => di.tam.clone(),
                };
                let sub = recortar(&mut ctx.regular, &sub, 13, r.w - 80);
                ctx.regular.dibujar(l, r.x + 64, r.y + 48, &sub, 13, if activo { tema.sobre_variante_superficie } else { GRIS });
                let (s, ts) = tramos(&e.ver, &di.nombre, "ahora");
                barra(l, ctx, Rect::new(r.x + 16, r.y + 60, r.w - 32, 20), s, &ts);
                if activo {
                    zonas.push((r, Zona::Disco(k)));
                }
                y += r.h + 10;
            }
            boton(l, ctx, r_atras, "Atrás", false, true, e.encima == Some(Zona::Atras), false);
            zonas.push((r_atras, Zona::Atras));
            boton(l, ctx, r_principal, "Siguiente", true, e.puede_seguir(), e.encima == Some(Zona::Siguiente), false);
            if e.puede_seguir() {
                zonas.push((r_principal, Zona::Siguiente));
            }
        }
        Pagina::Donde => {
            pasos_arriba(l, ctx, e, ancho);
            ctx.regular.dibujar(l, MARGEN, MARGEN + 26, "¿Dónde va DashOS?", 26, tema.sobre_superficie);
            let d = e.nombre_disco().unwrap_or("?");
            let plan = e.plan_elegido();
            let alto_disco = if plan.is_some() { 168 } else { 128 };
            let tarjeta = Rect::new(MARGEN, MARGEN + 46, w, alto_disco);
            tarjeta_disco(l, ctx, e, tarjeta, d, plan);
            // Las opciones.
            let n = e.opciones.len().max(1) as i32;
            let tw = (w - 12 * (n - 1)) / n;
            let th = 96;
            let y0 = tarjeta.y + tarjeta.h + 14;
            for (k, op) in e.opciones.iter().enumerate() {
                let r = Rect::new(MARGEN + k as i32 * (tw + 12), y0, tw, th);
                let activa = op.plan.is_ok();
                let elegida = e.elegida == Some(k);
                let encima = e.encima == Some(Zona::Tarjeta(k)) && activa;
                let peligro = op.op == Opcion::Borrar;
                let fondo = if elegida { if peligro { 0xfff9_dedc } else { tema.contenedor_primario } } else if encima { FONDO_ENCIMA } else { FONDO_TARJETA };
                l.redondeado(r, 14, fondo);
                if elegida {
                    l.borde(r, 14, 2, if peligro { tema.error } else { tema.primario });
                }
                let quien = e.parte.map_or("Linux", |p| p.1);
                let (s, titulo, sub) = match op.op {
                    Opcion::Encoger => (simbolo::TUNE, format!("Junto a {}", quien), format!("Se le hace sitio encogiendo {}", quien)),
                    Opcion::Hueco => (simbolo::ADD, String::from("En el espacio libre"), String::from("Lo que hay no se toca")),
                    Opcion::Borrar => (simbolo::DELETE, String::from("Borrar el disco"), String::from("Se pierde todo lo que tiene")),
                };
                let (c_icono, c_titulo) = if !activa { (GRIS, GRIS) } else if peligro { (tema.error, tema.sobre_superficie) } else { (tema.primario, tema.sobre_superficie) };
                ctx.simbolos.pintar(l, r.x + 14, r.y + 14, 24, s, c_icono);
                let titulo = recortar(&mut ctx.medium, &titulo, 15, r.w - 60);
                ctx.medium.dibujar(l, r.x + 46, r.y + 32, &titulo, 15, c_titulo);
                match &op.plan {
                    Ok(p) => {
                        let (_, ts) = tramos(p, d, "despues");
                        let partes: Vec<String> = ts
                            .iter()
                            .filter_map(|t| {
                                let (_, corto) = color_de(t.nombre, &tema);
                                matches!(corto, "Linux" | "Windows" | "DashOS").then(|| format!("{} {}", corto, t.tam))
                            })
                            .collect();
                        let resumen = if partes.is_empty() { sub.clone() } else { partes.join(" · ") };
                        let (a, b) = (recortar(&mut ctx.regular, &sub, 13, r.w - 28), recortar(&mut ctx.medium, &resumen, 13, r.w - 28));
                        ctx.regular.dibujar(l, r.x + 14, r.y + 58, &a, 13, tema.sobre_variante_superficie);
                        ctx.medium.dibujar(l, r.x + 14, r.y + 78, &b, 13, c_titulo);
                        zonas.push((r, Zona::Tarjeta(k)));
                    }
                    Err(m) => {
                        let lineas = envolver(&mut ctx.regular, &motivo_corto(m), 13, r.w - 28);
                        for (j, t) in lineas.iter().take(2).enumerate() {
                            let t = if j == 1 && lineas.len() > 2 { recortar(&mut ctx.regular, &format!("{} {}", t, lineas[2]), 13, r.w - 28) } else { t.clone() };
                            ctx.regular.dibujar(l, r.x + 14, r.y + 58 + 20 * j as i32, &t, 13, GRIS);
                        }
                    }
                }
            }
            // Al encoger: cuánto se queda DashOS (y el resto, Linux o Windows), arrastrando.
            let y1 = y0 + th + 18;
            if e.eleccion().is_some_and(|o| o.op == Opcion::Encoger && o.plan.is_ok()) && e.max_dashos > e.min_dashos && y1 + 50 < pie {
                // El hueco entero, como en el disco: el otro sistema a la izquierda y DashOS a la derecha; el asa es la
                // frontera, entre lo menos que se queda el otro y lo menos que necesita DashOS.
                let quien = e.parte.map_or("Linux", |p| p.1);
                let actual = e.pedido_dashos.unwrap_or(e.max_dashos).clamp(e.min_dashos, e.max_dashos);
                let total = e.min_otro + e.max_dashos;
                let otro = total - actual;
                ctx.medium.dibujar(l, MARGEN, y1 + 4, "Cuánto para cada uno", 14, tema.sobre_superficie);
                ctx.regular.dibujar(l, MARGEN + 170, y1 + 4, "arrastra la frontera", 13, GRIS);
                let pista = Rect::new(MARGEN, y1 + 14, w, 30);
                let hx = pista.x + (otro as u128 * pista.w as u128 / total.max(1) as u128) as i32;
                l.redondeado(pista, 8, tema.primario);
                l.redondeado(Rect::new(pista.x, pista.y, hx - pista.x, pista.h), 8, 0xffd9_7a1c);
                l.rellenar(Rect::new(hx - 8, pista.y, 8, pista.h), 0xffd9_7a1c);
                let t_otro = format!("{} {}", quien, tamano(otro));
                let t_dash = format!("DashOS {}", tamano(actual));
                let (mo, md) = (ctx.medium.medir(&t_otro, 13).ancho, ctx.medium.medir(&t_dash, 13).ancho);
                if mo + 24 < hx - pista.x {
                    ctx.medium.dibujar(l, pista.x + 12, pista.y + 20, &t_otro, 13, 0xffff_ffff);
                }
                if md + 24 < pista.x + pista.w - hx {
                    ctx.medium.dibujar(l, pista.x + pista.w - md - 12, pista.y + 20, &t_dash, 13, 0xffff_ffff);
                }
                let asa = if e.arrastrando || e.encima == Some(Zona::Deslizador) { tema.contenedor_primario } else { 0xffff_ffff };
                l.redondeado(Rect::new(hx - 5, pista.y - 4, 10, pista.h + 8), 5, tema.sobre_superficie);
                l.redondeado(Rect::new(hx - 3, pista.y - 2, 6, pista.h + 4), 3, asa);
                zonas.push((Rect::new(pista.x - 6, pista.y - 6, pista.w + 12, pista.h + 12), Zona::Deslizador));
            } else if plan.is_none() {
                let t = if e.opciones.iter().any(|o| o.plan.is_ok()) { "Elige una opción para ver cómo quedará el disco." } else { "En este disco no se puede instalar DashOS." };
                ctx.regular.dibujar(l, MARGEN, y1 + 4, t, 14, tema.sobre_variante_superficie);
            }
            boton(l, ctx, r_atras, "Atrás", false, true, e.encima == Some(Zona::Atras), false);
            zonas.push((r_atras, Zona::Atras));
            boton(l, ctx, r_principal, "Siguiente", true, e.puede_seguir(), e.encima == Some(Zona::Siguiente), false);
            if e.puede_seguir() {
                zonas.push((r_principal, Zona::Siguiente));
            }
        }
        // S56, paso 1a: la zona horaria y la cuenta, con los pasos del asistente.
        Pagina::Zona | Pagina::Cuenta => {
            pasos_arriba(l, ctx, e, ancho);
            let (titulo, sub) = if e.pagina == Pagina::Zona {
                (asistente::PasoZona::titulo(), asistente::PasoZona::subtitulo())
            } else {
                (asistente::PasoCuenta::titulo(), asistente::PasoCuenta::subtitulo())
            };
            ctx.regular.dibujar(l, MARGEN, MARGEN + 26, titulo, 26, tema.sobre_superficie);
            let sub = recortar(&mut ctx.regular, sub, 14, w);
            ctx.regular.dibujar(l, MARGEN, MARGEN + 52, &sub, 14, tema.sobre_variante_superficie);
            let r = Rect::new(MARGEN, MARGEN + 72, w, pie - 16 - MARGEN - 72);
            let encima = match e.encima {
                Some(Zona::Paso(t)) => Some(t),
                _ => None,
            };
            let mut f = asistente::Letras { regular: &mut ctx.regular, medium: &mut ctx.medium };
            let toques = if e.pagina == Pagina::Zona { e.zona.dibujar(l, &mut f, &tema, r, encima) } else { e.cuenta.dibujar(l, &mut f, &tema, r, encima) };
            zonas.extend(toques.into_iter().map(|(r, t)| (r, Zona::Paso(t))));
            boton(l, ctx, r_atras, "Atrás", false, true, e.encima == Some(Zona::Atras), false);
            zonas.push((r_atras, Zona::Atras));
            boton(l, ctx, r_principal, "Siguiente", true, true, e.encima == Some(Zona::Siguiente), false);
            zonas.push((r_principal, Zona::Siguiente));
        }
        Pagina::Resumen => {
            pasos_arriba(l, ctx, e, ancho);
            ctx.regular.dibujar(l, MARGEN, MARGEN + 26, "Revisa antes de instalar", 26, tema.sobre_superficie);
            let d = e.nombre_disco().unwrap_or("?");
            let plan = e.plan_elegido().unwrap_or("");
            let tarjeta = Rect::new(MARGEN, MARGEN + 46, w, 168);
            tarjeta_disco(l, ctx, e, tarjeta, d, Some(plan));
            let mut y = tarjeta.y + tarjeta.h + 12;
            // S56, paso 1a: lo elegido para el sistema nuevo (sin la contraseña), en dos líneas.
            for linea in resumen_ajustes(&e.ajustes()) {
                let t = recortar(&mut ctx.regular, &linea, 14, w - 28);
                ctx.simbolos.pintar(l, MARGEN, y, 18, simbolo::TUNE, tema.primario);
                ctx.regular.dibujar(l, MARGEN + 28, y + 14, &t, 14, tema.sobre_superficie);
                y += 24;
            }
            y += 4;
            let peligro = e.eleccion().is_some_and(|o| o.op == Opcion::Borrar);
            if peligro {
                let r = Rect::new(MARGEN, y, w, 40);
                l.redondeado(r, 10, 0xfff9_dedc);
                ctx.simbolos.pintar(l, r.x + 12, r.y + 10, 20, simbolo::DELETE, tema.error);
                ctx.medium.dibujar(l, r.x + 42, r.y + 25, &format!("Se borrará todo lo que hay en el disco {}.", d), 14, tema.error);
                y += 48;
            }
            let (pasos, avisos) = pasos_y_avisos(plan);
            for a in &avisos {
                let t = recortar(&mut ctx.regular, a, 13, w - 48);
                if y + 34 > pie - 70 {
                    break;
                }
                l.redondeado(Rect::new(MARGEN, y, w, 30), 10, FONDO_AVISO);
                ctx.simbolos.pintar(l, MARGEN + 10, y + 6, 18, simbolo::INFO, TEXTO_AVISO);
                ctx.regular.dibujar(l, MARGEN + 36, y + 20, &t, 13, TEXTO_AVISO);
                y += 36;
            }
            let necesita_copia = e.eleccion().is_some_and(|o| o.op != Opcion::Hueco);
            let reservado = 30 * (necesita_copia as i32 + e.es_pi as i32) + 8;
            for p in &pasos {
                if y + 24 > pie - reservado {
                    break;
                }
                let (s, color) = icono_paso(p, &tema);
                ctx.simbolos.pintar(l, MARGEN, y, 18, s, color);
                let t = recortar(&mut ctx.regular, p, 14, w - 32);
                ctx.regular.dibujar(l, MARGEN + 28, y + 14, &t, 14, tema.sobre_superficie);
                y += 24;
            }
            let mut yc = pie - reservado + 8;
            if necesita_copia {
                let r = casilla(l, ctx, MARGEN, yc, "He hecho una copia de seguridad de lo que me importa", e.copia_hecha);
                zonas.push((r, Zona::Copia));
                yc += 30;
            }
            if e.es_pi {
                let r = casilla(l, ctx, MARGEN, yc, "Que la Pi arranque DashOS por omisión", e.primero);
                zonas.push((r, Zona::Casilla));
            }
            boton(l, ctx, r_atras, "Atrás", false, true, e.encima == Some(Zona::Atras), false);
            zonas.push((r_atras, Zona::Atras));
            boton(l, ctx, r_principal, "Instalar ahora", true, e.puede_instalar(), e.encima == Some(Zona::Instalar), peligro);
            if e.puede_instalar() {
                zonas.push((r_principal, Zona::Instalar));
            }
        }
        Pagina::Instalando => {
            pasos_arriba(l, ctx, e, ancho);
            ctx.regular.dibujar(l, MARGEN, MARGEN + 26, "Instalando DashOS", 26, tema.sobre_superficie);
            ctx.regular.dibujar(l, MARGEN, MARGEN + 50, "No apagues el ordenador ni quites el pendrive.", 14, tema.sobre_variante_superficie);
            let pm = e.por_mil();
            let y = MARGEN + 90;
            let b = Rect::new(MARGEN, y, w, 12);
            l.redondeado(b, 6, tema.variante_superficie);
            l.redondeado(Rect::new(b.x, b.y, (b.w as u64 * pm / 1000).max(12) as i32, b.h), 6, tema.primario);
            let t = format!("{} %", pm / 10);
            ctx.medium.dibujar(l, MARGEN, y + 36, fase_actual(e), 15, tema.sobre_superficie);
            let m = ctx.medium.medir(&t, 15).ancho;
            ctx.medium.dibujar(l, MARGEN + w - m, y + 36, &t, 15, tema.primario);
            let mut fy = y + 66;
            for (k, (nombre, _, _)) in FASES.iter().enumerate() {
                let f = e.fases.get(k).copied().unwrap_or(EstadoFase::Pendiente);
                match f {
                    EstadoFase::Hecha => icono_redondo(l, ctx, MARGEN, fy, 26, simbolo::CHECK, tema.primario, tema.sobre_primario),
                    EstadoFase::EnCurso => {
                        l.redondeado(Rect::new(MARGEN, fy, 26, 26), 13, tema.contenedor_primario);
                        l.redondeado(Rect::new(MARGEN + 8, fy + 8, 10, 10), 5, tema.primario);
                    }
                    EstadoFase::Pendiente => l.borde(Rect::new(MARGEN, fy, 26, 26), 13, 2, tema.variante_contorno),
                }
                let mut texto = String::from(*nombre);
                if f == EstadoFase::EnCurso && *nombre == "Copiar DashOS" && e.copia.1 > 0 {
                    texto = format!("{} ({} de {})", nombre, tamano(e.copia.0), tamano(e.copia.1));
                }
                ctx.regular.dibujar(l, MARGEN + 40, fy + 18, &texto, 15, if f == EstadoFase::Pendiente { GRIS } else { tema.sobre_superficie });
                fy += 36;
            }
        }
        Pagina::Listo => {
            let (bien, titulo, texto) = &e.resultado;
            let cy = alto / 2 - 80;
            let (fondo, color, s) = if *bien { (tema.contenedor_primario, tema.primario, simbolo::CHECK) } else { (0xfff9_dedc, tema.error, simbolo::CLOSE) };
            icono_redondo(l, ctx, ancho / 2 - 44, cy - 44, 88, s, fondo, color);
            let m = ctx.regular.medir(titulo, 26).ancho;
            ctx.regular.dibujar(l, (ancho - m) / 2, cy + 86, titulo, 26, tema.sobre_superficie);
            let mut y = cy + 118;
            for linea in envolver(&mut ctx.regular, texto, 15, w.min(620)).iter().take(4) {
                let m = ctx.regular.medir(linea, 15).ancho;
                ctx.regular.dibujar(l, (ancho - m) / 2, y, linea, 15, tema.sobre_variante_superficie);
                y += 22;
            }
            // S56, paso 1a: el código de recuperación de la cuenta nueva, para apuntarlo (solo se enseña aquí).
            if *bien && !e.codigo.is_empty() {
                let r = Rect::new((ancho - w.min(620)) / 2, y + 6, w.min(620), 74);
                l.redondeado(r, 12, FONDO_TARJETA);
                let t = asistente::texto_codigo(&e.cuenta.campos[asistente::USUARIO].texto);
                let t = recortar(&mut ctx.regular, &t, 13, r.w - 32);
                ctx.regular.dibujar(l, r.x + 16, r.y + 24, &t, 13, tema.sobre_variante_superficie);
                let m = ctx.medium.medir(&e.codigo, 20).ancho;
                ctx.medium.dibujar(l, r.x + (r.w - m) / 2, r.y + 56, &e.codigo, 20, tema.primario);
            }
            if *bien {
                boton(l, ctx, r_principal, "Reiniciar ahora", true, true, e.encima == Some(Zona::Reiniciar), false);
                zonas.push((r_principal, Zona::Reiniciar));
            } else {
                boton(l, ctx, r_principal, "Volver", true, true, e.encima == Some(Zona::Volver), false);
                zonas.push((r_principal, Zona::Volver));
            }
        }
    }
    l.esquinas_transparentes(todo, kit::tema::RADIO_VENTANA);
    zonas
}

/// `INSTALAR` con la página del progreso: espera la respuesta a ratos y, entre medias, llama a `cada` con lo nuevo
/// de la página (el texto del paso y lo hecho del paso largo) para pintarlo.
fn instalar_con_progreso(llave: u32, plan: &str, mut cada: impl FnMut(Option<&str>, u64, u64)) -> Option<(i32, String)> {
    let m = dashos::memoria_crear(MAX_TEXTO);
    let pg = dashos::memoria_crear(4096);
    if (m as i32) <= 0 || (pg as i32) <= 0 || dashos::memoria_proyectar(m, VA_TEXTO, true) != 0 || dashos::memoria_proyectar(pg, VA_PROGRESO, true) != 0 {
        return None;
    }
    let n = plan.len().min(MAX_TEXTO);
    unsafe { core::slice::from_raw_parts_mut(VA_TEXTO as *mut u8, n) }.copy_from_slice(&plan.as_bytes()[..n]);
    let copia = dashos::llave_duplicar(m, dashos::LEER | dashos::ESCRIBIR | dashos::TRANSFERIR, 0);
    let copia_pg = dashos::llave_duplicar(pg, dashos::LEER | dashos::ESCRIBIR | dashos::TRANSFERIR, 0);
    let (lectura, suyo) = dashos::canal_crear();
    let mut p = [0u8; 8];
    p[0..4].copy_from_slice(&3u32.to_le_bytes());
    p[4..8].copy_from_slice(&(n as u32).to_le_bytes());
    let mut r = [0u8; 8];
    let mut visto = 0u32;
    let inicio = dashos::ahora_us();
    let mut res = None;
    if copia > 0 && copia_pg > 0 && dashos::canal_escribir(llave, &p, &[suyo, copia as u32, copia_pg as u32]) == 0 {
        loop {
            let (k, _, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut [], 200_000);
            let base = VA_PROGRESO as *const u8;
            let contador = unsafe { core::ptr::read_volatile(base as *const u32) };
            if contador != visto {
                visto = contador;
                let largo = (unsafe { core::ptr::read_volatile(base.add(4) as *const u32) } as usize).min(256);
                let hecho = unsafe { core::ptr::read_volatile(base.add(8) as *const u64) };
                let total = unsafe { core::ptr::read_volatile(base.add(16) as *const u64) };
                let t = String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(base.add(24), largo) }).into_owned();
                cada(Some(&t), hecho, total);
            }
            if k == 8 {
                let largo = (u32::from_le_bytes(r[4..8].try_into().unwrap()) as usize).min(MAX_TEXTO);
                let t = unsafe { core::slice::from_raw_parts(VA_TEXTO as *const u8, largo) };
                res = Some((i32::from_le_bytes(r[0..4].try_into().unwrap()), String::from_utf8_lossy(t).into_owned()));
                break;
            }
            if k != dashos::E_PLAZO || dashos::ahora_us() - inicio > 900_000_000 {
                break;
            }
        }
    }
    dashos::cerrar(lectura);
    dashos::memoria_quitar(VA_TEXTO);
    dashos::memoria_quitar(VA_PROGRESO);
    dashos::cerrar(m);
    dashos::cerrar(pg);
    res
}

/// Reiniciar por `sesiones` (el permiso de apagar de la ventana): 0 si lo hace.
fn reiniciar(ses: u32) -> i32 {
    use dashos::protocolo::sesiones as s;
    let (lectura, escritura) = dashos::canal_crear();
    let mut p = [0u8; 8];
    p[0..4].copy_from_slice(&s::APAGAR.to_le_bytes());
    p[4..8].copy_from_slice(&s::MODO_REINICIAR.to_le_bytes());
    let mut r = [0u8; 4];
    let n = if dashos::canal_escribir(ses, &p, &[escritura]) == 0 { dashos::canal_leer_plazo(lectura, &mut r, &mut [], 2_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    if n == 4 { i32::from_le_bytes(r) } else { -1 }
}

/// Ocho bytes del azar (para el nombre del equipo que se propone); sin azar, la hora.
fn azar_u64() -> u64 {
    let mut b = [0u8; 8];
    if dashos::azar(&mut b) == Some(true) { u64::from_le_bytes(b) } else { dashos::ahora_us() }
}

/// S56, paso 1a: las líneas de lo elegido en el resumen (sin la contraseña).
fn resumen_ajustes(a: &ajustes::Ajustes) -> [String; 2] {
    let teclado = ajustes::TECLADOS.iter().find(|t| t.0 == a.teclado).map_or(a.teclado.as_str(), |t| t.1);
    asistente::lineas_resumen(&ajustes::nombre_idioma(&a.idioma), teclado, &ajustes::nombre_zona(&a.zona), &a.completo, &a.usuario, &a.equipo)
}

/// S56, paso 1a: una sesión con el servicio de archivos, para leer los ficheros de idioma por la tabla de nombres
/// (`dashos::asignaciones`): el catálogo del kit, con los textos de los pasos del asistente.
struct Archivos {
    canal: u32,
    lectura: u32,
}

const VA_ARCHIVOS: usize = 0x4a_0000_0000;

impl Archivos {
    fn abrir(canal: u32) -> Option<Archivos> {
        use dashos::protocolo::archivos as a;
        let (lectura, suyo) = dashos::canal_crear();
        let mut cab = [0u8; a::CABECERA];
        cab[0..4].copy_from_slice(&a::SESION.to_le_bytes());
        let mut r = [0u8; 32];
        let mut ll = [0u32; 1];
        let (n, k, _) = if dashos::canal_escribir(canal, &cab, &[suyo]) == 0 { dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 2_000_000) } else { (-1, 0, 0) };
        if n != 32 || k != 1 || dashos::memoria_proyectar(ll[0], VA_ARCHIVOS, true) != 0 {
            if k == 1 {
                dashos::cerrar(ll[0]);
            }
            dashos::cerrar(lectura);
            return None;
        }
        dashos::cerrar(ll[0]);
        Some(Archivos { canal, lectura })
    }
}

impl Drop for Archivos {
    fn drop(&mut self) {
        dashos::memoria_quitar(VA_ARCHIVOS);
        dashos::cerrar(self.lectura);
    }
}

impl dashos::asignaciones::Fs for Archivos {
    fn pedir(&mut self, orden: u32, asa: u32, x: u64, y: u64, nombre: &[u8]) -> dashos::asignaciones::Resp {
        let mut p = [0u8; 256];
        let n = nombre.len().min(224);
        p[0..4].copy_from_slice(&orden.to_le_bytes());
        p[4..8].copy_from_slice(&asa.to_le_bytes());
        p[8..16].copy_from_slice(&x.to_le_bytes());
        p[16..24].copy_from_slice(&y.to_le_bytes());
        p[24..28].copy_from_slice(&(n as u32).to_le_bytes());
        p[32..32 + n].copy_from_slice(&nombre[..n]);
        let mut r = [0u8; 32];
        if dashos::canal_escribir(self.canal, &p[..32 + n], &[]) != 0 || dashos::canal_leer_plazo(self.lectura, &mut r, &mut [], 2_000_000).0 != 32 {
            return dashos::asignaciones::Resp { e: -1, asa: 0, a: 0, b: 0, c: 0 };
        }
        let u = |i: usize| u64::from_le_bytes(r[i..i + 8].try_into().unwrap());
        dashos::asignaciones::Resp { e: i32::from_le_bytes(r[0..4].try_into().unwrap()), asa: u32::from_le_bytes(r[4..8].try_into().unwrap()), a: u(8), b: u(16), c: u(24) }
    }

    fn ventana(&self) -> &[u8] {
        // SAFETY: proyectada en `abrir` (`VENTANA` bytes) y quitada al soltarla.
        unsafe { core::slice::from_raw_parts(VA_ARCHIVOS as *const u8, dashos::protocolo::archivos::VENTANA) }
    }
}

/// S56, paso 1a: el idioma de la persona (como el centro de control, `poner_idioma`): pone los catálogos del kit y de la
/// ventana. Sin tabla de nombres o sin servicio de archivos, nada (los textos de siempre). Solo si cambió.
fn poner_idioma(archivos: Option<u32>, ses: Option<u32>, antes: Option<idiomas::Idiomas>) -> Option<idiomas::Idiomas> {
    let (Some(canal), Some(ses)) = (archivos, ses) else { return antes };
    let Some(tabla) = dashos::asignaciones::pedir_tabla(ses) else { return antes };
    let Some(mut fs) = Archivos::abrir(canal) else { return antes };
    if let Some(i) = antes {
        if !i.ha_cambiado(&mut idiomas::PorAsignaciones { fs: &mut fs, tabla: &tabla }) {
            return Some(i);
        }
    }
    let i = idiomas::arrancar(&mut fs, &tabla, &TEXTOS, CATALOGO);
    println!("  [instalar] idioma de la ventana: {}", i.local.idiomas.first().map_or("english", |s| s.as_str()));
    Some(i)
}

fn principal() -> u64 {
    dashos::monton::con_nombre(&"instalar");
    let tabla = dashos::llaves::Tabla::leer();
    let ses = tabla.buscar("sesiones");
    let archivos = tabla.buscar("archivos");
    let Some(inst) = tabla.buscar("instalador") else {
        println!("  [instalar] sin el instalador: solo en vivo");
        return 0;
    };
    let ver = pedir(inst, 1, "", 30_000_000).map(|r| r.1).unwrap_or_else(|| String::from("El instalador no contesta."));
    // Los discos de "ver": "disco <nombre> <tamaño> <unidad> (...)[: por qué no se ofrece]".
    let discos: Vec<DiscoInfo> = ver
        .lines()
        .filter_map(|l| l.strip_prefix("disco "))
        .map(|r| {
            let c: Vec<&str> = r.split_ascii_whitespace().collect();
            let no = r.split_once("): ").map(|(_, m)| String::from(m.trim_end_matches(", no se ofrece")));
            let no = no.map(|m| {
                let mut c = m.chars();
                c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
            });
            DiscoInfo { nombre: String::from(c.first().copied().unwrap_or("?")), tam: c.get(1..3).map_or(String::new(), |x| x.join(" ")), no }
        })
        .collect();
    let es_pi = ver.lines().next().is_some_and(|l| l.starts_with("máquina: Raspberry Pi 5"));
    let mut e = Estado {
        disco: discos.iter().position(|d| d.no.is_none()),
        ver,
        discos,
        parte: None,
        solo_ver: ses.is_none(),
        es_pi,
        primero: false,
        opciones: Vec::new(),
        elegida: None,
        pedido_dashos: None,
        max_dashos: 0,
        min_dashos: 4 << 30,
        min_otro: 0,
        arrastrando: false,
        copia_hecha: false,
        pagina: Pagina::Bienvenida,
        fases: alloc::vec![EstadoFase::Pendiente; FASES.len()],
        copia: (0, 0),
        paso_texto: String::new(),
        resultado: (false, String::new(), String::new()),
        encima: None,
        idioma: String::from(ajustes::IDIOMA_DE_SERIE),
        teclado: String::from("es"),
        zona: asistente::PasoZona::nuevo(dashos::zona::ZONAS.iter().map(|z| z.nombre).collect(), "UTC"),
        cuenta: asistente::PasoCuenta::nuevo(&ajustes::equipo_propuesto(azar_u64())),
        codigo: String::new(),
    };
    // S56, paso 1a: el idioma y el teclado del sistema (los de la primera pantalla del pendrive), y con el idioma, la
    // zona que se propone.
    if let Some((_, _, idioma, teclado, _)) = ses.and_then(asistente::idioma_sistema) {
        e.zona = asistente::PasoZona::nuevo(dashos::zona::ZONAS.iter().map(|z| z.nombre).collect(), ajustes::zona_por_idioma(&idioma));
        e.idioma = idioma;
        e.teclado = teclado;
    }
    println!("  [instalar] sistema nuevo: idioma {}, teclado {}, zona propuesta {}, equipo propuesto {}", e.idioma, e.teclado, e.zona.zona, e.cuenta.campos[asistente::EQUIPO].texto);
    let mut idioma_ventana = poner_idioma(archivos, ses, None);
    let mut teclado = kit::teclado::Teclado::con(kit::teclado::mapa(&e.teclado).unwrap_or(kit::teclado::MAPAS[0]));

    // La llave del compositor no es la 1 (antes va la del pendrive, que solo hace que se lance en vivo).
    if let Some(v) = tabla.buscar("ventanas") {
        usar_llave(v);
    }
    let Some(mut c) = Cliente::conectar() else { return 1 };
    let Some(globales) = c.globales() else { return 1 };
    let global = |n: &str| globales.iter().find(|g| g.1 == n).map(|g| g.0);
    let (Some(gc), Some(gs), Some(gx), Some(ga)) = (global("wl_compositor"), global("wl_shm"), global("xdg_wm_base"), global("wl_seat")) else { return 1 };
    let mut ctx = Contexto::new(Tema::CLARO);

    let tamano_b = (ANCHO * ALTO * 4) as usize;
    let m = dashos::memoria_crear(tamano_b);
    if (m as i32) <= 0 || dashos::memoria_proyectar(m, VA, true) != 0 {
        return 1;
    }
    let copia = dashos::llave_duplicar(m, dashos::LEER | dashos::TRANSFERIR, 0);
    let px = unsafe { core::slice::from_raw_parts_mut(VA as *mut u32, (ANCHO * ALTO) as usize) };
    let mut es = Escritor::new();
    es.empezar(REGISTRO, wl_registry::req::BIND).uint(gc).texto(Some("wl_compositor")).uint(6).uint(COMPOSITOR).fin();
    es.empezar(REGISTRO, wl_registry::req::BIND).uint(gs).texto(Some("wl_shm")).uint(1).uint(SHM).fin();
    es.empezar(REGISTRO, wl_registry::req::BIND).uint(gx).texto(Some("xdg_wm_base")).uint(6).uint(XDG).fin();
    es.empezar(REGISTRO, wl_registry::req::BIND).uint(ga).texto(Some("wl_seat")).uint(7).uint(ASIENTO).fin();
    es.empezar(ASIENTO, wl_seat::req::GET_POINTER).uint(PUNTERO).fin();
    es.empezar(ASIENTO, wl_seat::req::GET_KEYBOARD).uint(TECLADO).fin();
    es.empezar(SHM, wl_shm::req::CREATE_POOL).uint(POOL).llave(copia as u32).int(tamano_b as i32).fin();
    es.empezar(COMPOSITOR, wl_compositor::req::CREATE_SURFACE).uint(SUPERFICIE).fin();
    es.empezar(XDG, xdg_wm_base::req::GET_XDG_SURFACE).uint(XDG_SUPERFICIE).uint(SUPERFICIE).fin();
    es.empezar(XDG_SUPERFICIE, xdg_surface::req::GET_TOPLEVEL).uint(VENTANA).fin();
    es.empezar(VENTANA, xdg_toplevel::req::SET_TITLE).texto(Some("Instalar DashOS")).fin();
    es.empezar(SUPERFICIE, wl_surface::req::COMMIT).fin();
    c.mandar(&es);
    let (mut ancho, mut alto) = (ANCHO, ALTO);
    // El búfer de ahora (otro, con un número nuevo, cada vez que cambia el tamaño: al maximizar o al aparecer la barra).
    let mut bufer = BUFER;
    let presentar = |c: &mut Cliente, ctx: &mut Contexto, e: &mut Estado, px: &mut [u32], adjuntar: Option<u32>, (ancho, alto): (i32, i32)| -> Vec<(Rect, Zona)> {
        let mut l = Lienzo::new(&mut px[..(ancho * alto) as usize], ancho, alto, ancho as usize);
        let zonas = dibujar(&mut l, ctx, e, ancho, alto);
        let mut es = Escritor::new();
        if let Some(b) = adjuntar {
            es.empezar(SUPERFICIE, wl_surface::req::ATTACH).uint(b).int(0).int(0).fin();
        }
        es.empezar(SUPERFICIE, wl_surface::req::DAMAGE).int(0).int(0).int(ancho).int(alto).fin();
        es.empezar(SUPERFICIE, wl_surface::req::COMMIT).fin();
        c.mandar(&es);
        zonas
    };
    // Para las pruebas: cada página nueva, con dónde está lo que se puede pulsar (dentro de la ventana).
    let anunciar = |e: &Estado, zonas: &[(Rect, Zona)]| {
        let lista: Vec<String> = zonas.iter().map(|(r, z)| format!("{} en ({}, {})", z.nombre(), r.x + r.w / 2, r.y + r.h / 2)).collect();
        println!("  [instalar] página {}: {}", e.pagina.nombre(), lista.join(", "));
        if e.pagina == Pagina::Donde {
            for (k, op) in e.opciones.iter().enumerate() {
                let centro = zonas.iter().find(|(_, z)| *z == Zona::Tarjeta(k)).map(|(r, _)| (r.x + r.w / 2, r.y + r.h / 2));
                match (&op.plan, centro) {
                    (Ok(_), Some(c)) if op.op == Opcion::Encoger => {
                        let (n, q) = e.parte.unwrap_or((0, "?"));
                        println!("  [instalar] se ofrece encoger la partición {} ({}) en {:?}", n, q, c);
                    }
                    (Ok(_), Some(c)) => println!("  [instalar] se ofrece {} en {:?}", op.modo, c),
                    (Err(m), _) => println!("  [instalar] {}: no se puede: {}", op.modo, m.lines().next().unwrap_or("")),
                    _ => {}
                }
            }
        }
    };
    let (mut x, mut y) = (0i32, 0i32);
    let mut configurada = false;
    let mut nuevo_tamano: Option<(i32, i32)> = None;
    let mut maximizar = false;
    let mut zonas: Vec<(Rect, Zona)> = Vec::new();
    let mut pulsada: Option<Zona> = None;
    let zona_en = |zonas: &[(Rect, Zona)], x: i32, y: i32| zonas.iter().find(|(r, _)| r.contiene(x, y)).map(|(_, z)| *z);
    // Del deslizador: los bytes de DashOS para una x de la ventana (la frontera: a la izquierda, el otro sistema).
    let bytes_en = |e: &Estado, ancho: i32, x: i32| -> u64 {
        let w = (ancho - 2 * MARGEN).max(1) as u64;
        let total = e.min_otro + e.max_dashos;
        let otro = (x - MARGEN).clamp(0, w as i32) as u64 * total / w;
        let b = total.saturating_sub(otro);
        // A medio GB.
        let paso = 512u64 << 20;
        (b / paso * paso).clamp(e.min_dashos, e.max_dashos)
    };
    loop {
        let Some((o, orden, cuerpo)) = c.evento() else { return 0 };
        let palabra = |k: usize| u32::from_le_bytes(cuerpo[4 * k..4 * k + 4].try_into().unwrap());
        let antes = e.pagina;
        let mut cambio = false;
        let mut clic: Option<Zona> = None;
        let mut soltado = false;
        match (o, orden) {
            (XDG, xdg_wm_base::ev::PING) => {
                let mut es = Escritor::new();
                es.empezar(XDG, xdg_wm_base::req::PONG).uint(palabra(0)).fin();
                c.mandar(&es);
            }
            (XDG_SUPERFICIE, xdg_surface::ev::CONFIGURE) => {
                let mut es = Escritor::new();
                es.empezar(XDG_SUPERFICIE, xdg_surface::req::ACK_CONFIGURE).uint(palabra(0)).fin();
                c.mandar(&es);
                if let (true, Some(t)) = (configurada, nuevo_tamano.take()) {
                    if t != (ancho, alto) {
                        // Otro búfer del tamaño nuevo en la misma memoria; el de antes se suelta.
                        (ancho, alto) = t;
                        let mut es = Escritor::new();
                        es.empezar(bufer, wl_buffer::req::DESTROY).fin();
                        bufer = if bufer == BUFER { 200 } else { bufer + 1 };
                        es.empezar(POOL, wl_shm_pool::req::CREATE_BUFFER).uint(bufer).int(0).int(ancho).int(alto).int(ancho * 4).uint(wayland::shm::ARGB8888).fin();
                        c.mandar(&es);
                        zonas = presentar(&mut c, &mut ctx, &mut e, px, Some(bufer), (ancho, alto));
                        println!("  [instalar] ventana de {} x {}", ancho, alto);
                        anunciar(&e, &zonas);
                    }
                } else if !configurada {
                    configurada = true;
                    let mut es = Escritor::new();
                    if let Some(t) = nuevo_tamano.take() {
                        (ancho, alto) = t;
                    }
                    es.empezar(POOL, wl_shm_pool::req::CREATE_BUFFER).uint(bufer).int(0).int(ancho).int(alto).int(ancho * 4).uint(wayland::shm::ARGB8888).fin();
                    c.mandar(&es);
                    zonas = presentar(&mut c, &mut ctx, &mut e, px, Some(bufer), (ancho, alto));
                    if maximizar {
                        let mut es = Escritor::new();
                        es.empezar(VENTANA, xdg_toplevel::req::SET_MAXIMIZED).fin();
                        c.mandar(&es);
                    }
                    println!("  [instalar] ventana en pantalla ({} x {}); disco que se ofrece: {:?}", ancho, alto, e.nombre_disco());
                    anunciar(&e, &zonas);
                }
            }
            (VENTANA, xdg_toplevel::ev::CONFIGURE_BOUNDS) if !configurada => {
                let (w, h) = (palabra(0) as i32, palabra(1) as i32);
                if w > 0 && h > 0 {
                    (ancho, alto) = (w.clamp(ANCHO_MIN, ANCHO), h.clamp(ALTO_MIN, ALTO));
                    // En una pantalla pequeña (lo que cabe no llega a lo más que mide), maximizada: así el compositor
                    // la deja dentro de lo que no tapan las barras, también si la barra sale después (al entrar). Se
                    // pide tras el primer dibujo: antes, la ventana no está en pantalla y el compositor no hace caso.
                    maximizar = w <= ANCHO && h <= ALTO;
                }
            }
            // El tamaño que pide el compositor (maximizada): se aplica en el `configure` de la superficie que sigue.
            (VENTANA, xdg_toplevel::ev::CONFIGURE) => {
                let (w, h) = (palabra(0) as i32, palabra(1) as i32);
                if w > 0 && h > 0 {
                    nuevo_tamano = Some((w.clamp(ANCHO_MIN, ANCHO), h.clamp(ALTO_MIN, ALTO)));
                }
            }
            (PUNTERO, wl_pointer::ev::ENTER) => (x, y) = ((palabra(2) as i32) >> 8, (palabra(3) as i32) >> 8),
            (PUNTERO, wl_pointer::ev::MOTION) => {
                (x, y) = ((palabra(1) as i32) >> 8, (palabra(2) as i32) >> 8);
                if e.arrastrando {
                    let b = bytes_en(&e, ancho, x);
                    if e.pedido_dashos != Some(b) {
                        e.pedido_dashos = Some(b);
                        cambio = true;
                    }
                }
            }
            (PUNTERO, wl_pointer::ev::BUTTON) if palabra(2) == 0x110 => {
                if palabra(3) == 1 {
                    pulsada = zona_en(&zonas, x, y);
                    if pulsada == Some(Zona::Deslizador) {
                        e.arrastrando = true;
                        e.pedido_dashos = Some(bytes_en(&e, ancho, x));
                        cambio = true;
                    }
                } else {
                    // Un clic: se suelta en la misma zona donde se pulsó.
                    clic = pulsada.take().filter(|z| zona_en(&zonas, x, y) == Some(*z) || *z == Zona::Deslizador);
                    soltado = e.arrastrando;
                    e.arrastrando = false;
                }
            }
            (PUNTERO, wl_pointer::ev::LEAVE) => {
                (x, y) = (-1, -1);
                pulsada = None;
                soltado = e.arrastrando;
                e.arrastrando = false;
            }
            (TECLADO, wl_keyboard::ev::KEYMAP) => {
                // S56, paso 1a: las teclas, con la distribución que manda el compositor (la elegida).
                if let Some(l) = c.juntador.tomar_llave() {
                    if let Some(Some(m)) = con_mapa_de_teclado(l, palabra(1), kit::teclado::mapa_de_xkb) {
                        teclado.cambiar(m);
                    }
                }
            }
            // S56: al tener el teclado, el idioma otra vez (si cambió: la ventana nace antes de que entre nadie).
            (TECLADO, wl_keyboard::ev::ENTER) => {
                let antes = idioma_ventana.as_ref().map(|i| i.local.idiomas.first().cloned());
                idioma_ventana = poner_idioma(archivos, ses, idioma_ventana.take());
                if idioma_ventana.as_ref().map(|i| i.local.idiomas.first().cloned()) != antes {
                    cambio = true;
                }
            }
            // Intro: lo principal de la página; Esc: atrás. En la zona y la cuenta, lo demás va a sus campos.
            (TECLADO, wl_keyboard::ev::KEY) => {
                let (codigo, pulsada) = (palabra(2), palabra(3) == 1);
                let t = teclado.tecla(codigo, pulsada);
                if pulsada {
                    clic = match codigo {
                        28 | 96 => zonas.iter().map(|(_, z)| *z).find(|z| matches!(z, Zona::Empezar | Zona::Siguiente | Zona::Instalar | Zona::Reiniciar | Zona::Volver)),
                        1 => zonas.iter().map(|(_, z)| *z).find(|z| *z == Zona::Atras),
                        _ => None,
                    };
                    if clic.is_none() {
                        if let Some(t) = t {
                            cambio |= match e.pagina {
                                Pagina::Zona => e.zona.tecla(t),
                                Pagina::Cuenta => e.cuenta.tecla(t),
                                _ => false,
                            };
                        }
                    }
                }
            }
            (PUNTERO, wl_pointer::ev::AXIS) if e.pagina == Pagina::Zona && palabra(1) == 0 => {
                e.zona.desplazar(if (palabra(2) as i32) > 0 { 3 } else { -3 });
                cambio = true;
            }
            (1, wl_display::ev::ERROR) => return 1,
            _ => {}
        }
        let encima = zona_en(&zonas, x, y);
        if encima != e.encima {
            e.encima = encima;
            cambio = true;
        }
        // Se soltó el deslizador: el plan con el tamaño nuevo.
        if soltado {
            e.pedir_planes(inst);
            if let (Some(d), Some(b)) = (e.nombre_disco(), e.pedido_dashos) {
                println!("  [instalar] {} para DashOS en {}", tamano(b), d);
            }
            cambio = true;
        }
        match clic {
            Some(Zona::Empezar) => {
                // S56, paso 1a: la ventana nace con el sistema, antes de la primera pantalla: el idioma y el teclado
                // elegidos allí, otra vez, y con el idioma, la zona que se propone.
                if let Some((_, _, idioma, tecl, _)) = ses.and_then(asistente::idioma_sistema) {
                    if idioma != e.idioma || tecl != e.teclado {
                        e.zona = asistente::PasoZona::nuevo(dashos::zona::ZONAS.iter().map(|z| z.nombre).collect(), ajustes::zona_por_idioma(&idioma));
                        println!("  [instalar] sistema nuevo: idioma {}, teclado {}, zona propuesta {}", idioma, tecl, e.zona.zona);
                        e.idioma = idioma;
                        e.teclado = tecl;
                    }
                }
                e.pagina = Pagina::Disco;
            }
            Some(Zona::Disco(k)) => {
                if e.disco != Some(k) {
                    e.disco = Some(k);
                    e.elegida = None;
                    e.pedido_dashos = None;
                }
                cambio = true;
            }
            Some(Zona::Siguiente) => match e.pagina {
                Pagina::Disco => {
                    e.pedir_planes(inst);
                    // Lo que se ofrece primero: encoger o el espacio libre, si se puede (borrar, nunca solo).
                    if e.elegida.is_none() {
                        e.elegida = e.opciones.iter().position(|o| o.op != Opcion::Borrar && o.plan.is_ok());
                    }
                    e.pagina = Pagina::Donde;
                }
                Pagina::Donde => e.pagina = Pagina::Zona,
                Pagina::Zona => {
                    println!("  [instalar] zona elegida: {}", e.zona.zona);
                    e.pagina = Pagina::Cuenta;
                }
                // La cuenta, comprobada: si algo no vale, se dice en su campo y no se sigue.
                Pagina::Cuenta => match e.cuenta.comprobar(&cuentas::Cuentas::vacia()) {
                    Ok(()) => {
                        let a = e.ajustes();
                        println!("  [instalar] cuenta {} ({}), equipo {}", a.usuario, a.completo, a.equipo);
                        e.pagina = Pagina::Resumen;
                    }
                    Err(m) => {
                        println!("  [instalar] la cuenta no vale: {:?}", m);
                        cambio = true;
                    }
                },
                _ => {}
            },
            Some(Zona::Atras) => {
                e.pagina = match e.pagina {
                    Pagina::Disco => Pagina::Bienvenida,
                    Pagina::Donde => Pagina::Disco,
                    Pagina::Zona => Pagina::Donde,
                    Pagina::Cuenta => Pagina::Zona,
                    Pagina::Resumen => Pagina::Cuenta,
                    p => p,
                };
            }
            Some(Zona::Tarjeta(k)) => {
                e.elegida = Some(k);
                e.copia_hecha = false;
                if let (Some(d), Some(op)) = (e.nombre_disco(), e.opciones.get(k)) {
                    println!("  [instalar] plan de {} ({}) en pantalla{}", d, op.modo, if e.solo_ver { ", solo para ver" } else { "" });
                }
                cambio = true;
            }
            Some(Zona::Copia) => {
                e.copia_hecha = !e.copia_hecha;
                cambio = true;
            }
            Some(Zona::Casilla) => {
                e.primero = !e.primero;
                println!("  [instalar] la Pi arrancará por omisión {}", if e.primero { "DashOS" } else { "el sistema que ya tenía" });
                e.pedir_planes(inst);
                cambio = true;
            }
            Some(Zona::Volver) => {
                e.pagina = Pagina::Resumen;
                e.pedir_planes(inst);
            }
            Some(Zona::Reiniciar) => {
                if let Some(ses) = ses {
                    let r = reiniciar(ses);
                    println!("  [instalar] reiniciar: {}", r);
                }
            }
            Some(Zona::Instalar) => {
                if let (Some(p), Some(ses)) = (e.plan_elegido().map(String::from), ses) {
                    e.pagina = Pagina::Instalando;
                    e.fases = alloc::vec![EstadoFase::Pendiente; FASES.len()];
                    // Sin encoger, esa fase no va.
                    if !e.eleccion().is_some_and(|o| o.op == Opcion::Encoger) {
                        e.fases[2] = EstadoFase::Hecha;
                    }
                    e.paso_texto = String::from("Se pide la contraseña de un administrador");
                    zonas = presentar(&mut c, &mut ctx, &mut e, px, None, (ancho, alto));
                    anunciar(&e, &zonas);
                    let r = confirmar(ses, crc32(p.as_bytes()));
                    e.resultado = if r != 0 {
                        (false, String::from("No se ha instalado"), String::from("No se confirmó con la contraseña de un administrador. No se ha tocado nada."))
                    } else {
                        let pi_linux = p.lines().any(|l| l.starts_with("pi ") && l.ends_with(" linux"));
                        let pi = p.lines().any(|l| l.starts_with("pi "));
                        // S56, paso 1a: detrás del plan (lo confirmado), los ajustes del sistema nuevo con la contraseña de
                        // la cuenta, que no se queda en ningún sitio: se borra aquí en cuanto se manda.
                        let mut entrada = format!("{}{}{}", p, MARCA_AJUSTES, e.ajustes().texto(Some(e.cuenta.campos[asistente::CLAVE].texto.as_bytes())));
                        e.cuenta.borrar_claves();
                        let respuesta = instalar_con_progreso(inst, &entrada, |t, hecho, total| {
                            if let Some(t) = t {
                                if t != e.paso_texto {
                                    e.avisar(t);
                                }
                            }
                            e.copia = (hecho, total);
                            presentar(&mut c, &mut ctx, &mut e, px, None, (ancho, alto));
                        });
                        unsafe { entrada.as_bytes_mut() }.fill(0);
                        // El código de recuperación de la cuenta nueva (la línea que no va al registro del disco).
                        if let Some((0, t)) = &respuesta {
                            if let Some(c) = t.lines().find_map(|l| l.strip_prefix(LINEA_CODIGO)) {
                                e.codigo = String::from(c.trim());
                                println!("  [instalar] cuenta {} hecha, con su código de recuperación (en la pantalla)", e.cuenta.campos[asistente::USUARIO].texto);
                            }
                        }
                        match respuesta {
                            Some((0, _)) if pi_linux => (true, String::from("DashOS está instalado"), String::from("La Pi sigue arrancando Linux. Para entrar en DashOS una vez, desde Linux: sudo\u{a0}reboot\u{a0}\"0\u{a0}tryboot\".")),
                            Some((0, _)) if pi => (true, String::from("DashOS está instalado"), String::from("Al reiniciar, la Pi arrancará DashOS.")),
                            Some((0, _)) => (true, String::from("DashOS está instalado"), String::from("Al reiniciar arrancará DashOS, una vez. Después, elígelo en el menú de arranque del ordenador.")),
                            Some((_, t)) => (false, String::from("No se ha instalado"), motivo_corto(&t)),
                            None => (false, String::from("No se ha instalado"), String::from("El instalador no contesta.")),
                        }
                    };
                    println!("  [instalar] {}: {}", e.resultado.1, e.resultado.2);
                    e.pagina = Pagina::Listo;
                }
            }
            Some(Zona::Paso(t)) => {
                cambio |= match e.pagina {
                    Pagina::Zona => e.zona.tocar(t),
                    Pagina::Cuenta => e.cuenta.tocar(t),
                    _ => false,
                };
                if e.pagina == Pagina::Zona {
                    println!("  [instalar] zona: {}", e.zona.zona);
                }
            }
            Some(Zona::Deslizador) | None => {}
        }
        if e.pagina != antes {
            cambio = true;
        }
        if cambio && configurada {
            let habia: Vec<Zona> = zonas.iter().map(|(_, z)| *z).collect();
            zonas = presentar(&mut c, &mut ctx, &mut e, px, None, (ancho, alto));
            // Se dice la página otra vez si cambia lo que se puede pulsar (al marcar la copia, "Instalar ahora").
            if e.pagina != antes || zonas.iter().map(|(_, z)| *z).collect::<Vec<_>>() != habia {
                anunciar(&e, &zonas);
            }
        }
    }
}
