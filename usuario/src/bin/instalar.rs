//! S32: la ventana "Instalar DashOS". Solo en vivo (arrancado del pendrive): la lanza `inicio` junto al instalador y
//! sale en el escritorio. Hace lo mismo que la orden `Instalar` del Shell, por el mismo servicio, pero sin texto en
//! bloque: todo dibujado (2026-11-28, lo pidió el usuario: "que sea gráficamente atractivo").
//!
//! - Arriba, el disco: su icono, su nombre y tamaño, y una barra a escala con sus particiones ("Ahora"); con una
//!   opción elegida, otra debajo con cómo quedará ("Con DashOS"), y la leyenda (color, nombre corto y tamaño).
//! - "¿Dónde va DashOS?": una tarjeta por opción (junto a Linux o Windows, encogiéndolo; en el espacio libre; borrando
//!   el disco). Los planes se piden al abrir la ventana: cada tarjeta dice ya cómo quedaría ("Linux 4,3 GB · DashOS
//!   10,8 GB") o, apagada, por qué no se puede. Borrar el disco nunca se elige solo.
//! - "Lo que pasará": los pasos del plan, uno por línea con su icono, y los avisos en un recuadro.
//! - Abajo, "Instalar" (y en la Raspberry Pi 5, la casilla de qué arranca por omisión). "Instalar": la ventana del
//!   sistema (`guardian`) pide la contraseña de un administrador para ese plan (la tanda "instalar-sistema <número>");
//!   con ella, el instalador lo aplica. Mientras, una pantalla de espera; al acabar, una de resultado.
//!
//! Los dibujos salen de los tramos exactos que traen "ver" y el plan (líneas "#=", `plan::tramos_exactos`); los pasos,
//! de las líneas "#   - " del plan, y los avisos, de "# Aviso: ".
//!
//! Llaves, por su nombre: "vivo-original" (solo para que `inicio` la lance en vivo), "ventanas", "instalador" y
//! "sesiones". Sin "sesiones" (el pendrive en vivo de la Pi 5, sin `guardian`), solo enseña: "Instalar" va apagado.
//!
//! Para las pruebas escribe en el registro dónde están las tarjetas ("se ofrece encoger la partición N (Linux) en
//! (x, y)") y lo que pasa al pulsarlas ("plan de nvme0 (encoger 2) en pantalla").

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../ventana_cliente.rs"]
mod ventana_cliente;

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
use wayland::tablas::{wl_compositor, wl_display, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface, xdg_surface, xdg_toplevel, xdg_wm_base};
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
    let lista = format!("instalar-sistema {}\n", n);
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
            ["disco", n, s] => {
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Zona {
    Tarjeta(usize),
    Instalar,
    Casilla,
    Volver,
}

enum Fase {
    Elegir,
    Esperando(&'static str, &'static str),
    Hecho { bien: bool, titulo: String, texto: String },
}

struct Estado {
    ver: String,
    disco: Option<String>,
    /// Lo que se encoge (número y de quién), si hay algo.
    parte: Option<(u32, &'static str)>,
    solo_ver: bool,
    es_pi: bool,
    primero: bool,
    opciones: Vec<Eleccion>,
    elegida: Option<usize>,
    encima: Option<Zona>,
    fase: Fase,
}

impl Estado {
    /// Pide los planes de todas las opciones (al abrir, y cuando cambia la casilla de la Pi).
    fn pedir_planes(&mut self, inst: u32) {
        let Some(d) = self.disco.clone() else { return };
        let mut ops = Vec::new();
        if let Some((n, _)) = self.parte {
            ops.push((Opcion::Encoger, format!("encoger {}", n)));
        }
        ops.push((Opcion::Hueco, String::from("hueco")));
        ops.push((Opcion::Borrar, String::from("disco-entero")));
        let defecto = if self.es_pi && self.primero { "defecto dashos\n" } else { "" };
        self.opciones = ops
            .into_iter()
            .map(|(op, modo)| {
                let plan = match pedir(inst, 2, &format!("disco {}\npedido {}\n{}", d, modo, defecto), 30_000_000) {
                    Some((0, t)) => Ok(t),
                    Some((_, t)) => Err(t),
                    None => Err(String::from("el instalador no contesta")),
                };
                Eleccion { op, modo, plan }
            })
            .collect();
        // Lo que se ofrece primero: encoger o el espacio libre, si se puede. Borrar el disco, nunca solo.
        if self.elegida.is_none_or(|k| self.opciones.get(k).is_none_or(|e| e.plan.is_err())) {
            self.elegida = None;
        }
    }

    fn plan_elegido(&self) -> Option<&str> {
        self.elegida.and_then(|k| self.opciones.get(k)).and_then(|e| e.plan.as_deref().ok())
    }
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

/// Un botón relleno (o apagado) con su texto centrado.
fn boton(l: &mut Lienzo, ctx: &mut Contexto, r: Rect, texto: &str, activo: bool, encima: bool) {
    let tema = ctx.tema;
    let (fondo, letra) = if !activo {
        (tema.variante_superficie, GRIS)
    } else if encima {
        (0xff52_3f8f, tema.sobre_primario)
    } else {
        (tema.primario, tema.sobre_primario)
    };
    l.redondeado(r, r.h / 2, fondo);
    let m = ctx.medium.medir(texto, 15).ancho;
    ctx.medium.dibujar(l, r.x + (r.w - m) / 2, r.y + r.h / 2 + 6, texto, 15, letra);
}

/// Todo lo de la ventana. Devuelve las zonas que se pueden pulsar.
fn dibujar(l: &mut Lienzo, ctx: &mut Contexto, e: &Estado, ancho: i32, alto: i32) -> Vec<(Rect, Zona)> {
    let tema = ctx.tema;
    let mut zonas = Vec::new();
    let todo = Rect::new(0, 0, ancho, alto);
    l.borrar(todo, tema.superficie);
    let w = ancho - 2 * MARGEN;

    // La cabecera.
    ctx.regular.dibujar(l, MARGEN, MARGEN + 26, "Instalar DashOS", 26, tema.sobre_superficie);
    let nota = if e.solo_ver { "Solo para ver: desde aquí no se escribe nada en ningún disco." } else { "Nada se escribe hasta que lo confirmes. Lo de otros sistemas no se toca." };
    ctx.regular.dibujar(l, MARGEN, MARGEN + 50, nota, 14, tema.sobre_variante_superficie);
    if e.solo_ver {
        let m = ctx.medium.medir("Solo para ver", 13).ancho;
        let chip = Rect::new(ancho - MARGEN - m - 44, MARGEN + 6, m + 44, 30);
        l.redondeado(chip, 8, tema.contenedor_terciario);
        ctx.simbolos.pintar(l, chip.x + 10, chip.y + 6, 18, simbolo::LOCK, tema.sobre_contenedor_terciario);
        ctx.medium.dibujar(l, chip.x + 34, chip.y + 20, "Solo para ver", 13, tema.sobre_contenedor_terciario);
    }

    match &e.fase {
        Fase::Esperando(titulo, texto) => {
            let cy = alto / 2 - 40;
            l.redondeado(Rect::new(ancho / 2 - 40, cy - 40, 80, 80), 40, tema.contenedor_primario);
            ctx.simbolos.pintar(l, ancho / 2 - 24, cy - 24, 48, simbolo::DOWNLOAD_LLENO, tema.primario);
            let m = ctx.regular.medir(titulo, 22).ancho;
            ctx.regular.dibujar(l, (ancho - m) / 2, cy + 80, titulo, 22, tema.sobre_superficie);
            let m = ctx.regular.medir(texto, 14).ancho;
            ctx.regular.dibujar(l, (ancho - m) / 2, cy + 108, texto, 14, tema.sobre_variante_superficie);
            // Una barra de progreso sin medida (el instalador no dice cuánto falta).
            let b = Rect::new(ancho / 2 - 160, cy + 130, 320, 6);
            l.redondeado(b, 3, tema.variante_superficie);
            l.redondeado(Rect::new(b.x, b.y, b.w / 3, b.h), 3, tema.primario);
            return zonas;
        }
        Fase::Hecho { bien, titulo, texto } => {
            let cy = alto / 2 - 60;
            let (fondo, color, s) = if *bien { (tema.contenedor_primario, tema.primario, simbolo::CHECK) } else { (0xfff9_dedc, tema.error, simbolo::CLOSE) };
            l.redondeado(Rect::new(ancho / 2 - 44, cy - 44, 88, 88), 44, fondo);
            ctx.simbolos.pintar(l, ancho / 2 - 28, cy - 28, 56, s, color);
            let m = ctx.regular.medir(titulo, 24).ancho;
            ctx.regular.dibujar(l, (ancho - m) / 2, cy + 84, titulo, 24, tema.sobre_superficie);
            let mut y = cy + 116;
            for linea in envolver(&mut ctx.regular, texto, 15, w.min(620)).iter().take(4) {
                let m = ctx.regular.medir(linea, 15).ancho;
                ctx.regular.dibujar(l, (ancho - m) / 2, y, linea, 15, tema.sobre_variante_superficie);
                y += 22;
            }
            if !*bien {
                let r = Rect::new((ancho - 140) / 2, y + 16, 140, 40);
                boton(l, ctx, r, "Volver", true, e.encima == Some(Zona::Volver));
                zonas.push((r, Zona::Volver));
            }
            return zonas;
        }
        Fase::Elegir => {}
    }

    // El disco.
    let Some(d) = e.disco.as_deref() else {
        ctx.regular.dibujar(l, MARGEN, MARGEN + 100, "No hay ningún disco donde instalar.", 16, tema.sobre_superficie);
        return zonas;
    };
    let plan = e.plan_elegido();
    let (s_ahora, ahora) = tramos(&e.ver, d, "ahora");
    let despues = plan.map(|p| tramos(p, d, "despues"));
    let alto_disco = if despues.is_some() { 168 } else { 128 };
    let tarjeta = Rect::new(MARGEN, MARGEN + 70, w, alto_disco);
    l.redondeado(tarjeta, 16, FONDO_TARJETA);
    l.redondeado(Rect::new(tarjeta.x + 16, tarjeta.y + 14, 40, 40), 20, tema.contenedor_primario);
    ctx.simbolos.pintar(l, tarjeta.x + 24, tarjeta.y + 22, 24, simbolo::HARD_DRIVE, tema.primario);
    let linea_disco = e.ver.lines().find(|x| x.starts_with(&format!("disco {} ", d))).unwrap_or("");
    let tam_disco: String = linea_disco.split_ascii_whitespace().skip(2).take(2).collect::<Vec<_>>().join(" ");
    ctx.medium.dibujar(l, tarjeta.x + 68, tarjeta.y + 32, &format!("Disco {}", d), 16, tema.sobre_superficie);
    ctx.regular.dibujar(l, tarjeta.x + 68, tarjeta.y + 50, &tam_disco, 13, tema.sobre_variante_superficie);
    let col = 96;
    let bx = tarjeta.x + 16 + col;
    let bw = tarjeta.w - 32 - col;
    ctx.medium.dibujar(l, tarjeta.x + 16, tarjeta.y + 84, "Ahora", 13, tema.sobre_variante_superficie);
    barra(l, ctx, Rect::new(bx, tarjeta.y + 66, bw, 28), s_ahora, &ahora);
    let mut y_leyenda = tarjeta.y + 100;
    if let Some((s_d, ref ts)) = despues {
        ctx.medium.dibujar(l, tarjeta.x + 16, tarjeta.y + 122, "Con DashOS", 13, tema.primario);
        barra(l, ctx, Rect::new(bx, tarjeta.y + 104, bw, 28), s_d, ts);
        y_leyenda = tarjeta.y + 138;
        leyenda(l, ctx, bx, y_leyenda, bw, ts);
    } else {
        leyenda(l, ctx, bx, y_leyenda, bw, &ahora);
    }

    // Las opciones.
    let y0 = tarjeta.y + tarjeta.h + 20;
    ctx.medium.dibujar(l, MARGEN, y0 + 16, "¿Dónde va DashOS?", 16, tema.sobre_superficie);
    let n = e.opciones.len().max(1) as i32;
    let tw = (w - 12 * (n - 1)) / n;
    let th = 96;
    for (k, op) in e.opciones.iter().enumerate() {
        let r = Rect::new(MARGEN + k as i32 * (tw + 12), y0 + 28, tw, th);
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
        let (c_icono, c_titulo) = if !activa {
            (GRIS, GRIS)
        } else if peligro {
            (tema.error, tema.sobre_superficie)
        } else {
            (tema.primario, tema.sobre_superficie)
        };
        ctx.simbolos.pintar(l, r.x + 14, r.y + 14, 24, s, c_icono);
        ctx.medium.dibujar(l, r.x + 46, r.y + 32, &titulo, 15, c_titulo);
        let texto = match &op.plan {
            Ok(p) => {
                let (_, ts) = tramos(p, d, "despues");
                let partes: Vec<String> = ts
                    .iter()
                    .filter_map(|t| {
                        let (_, corto) = color_de(t.nombre, &tema);
                        matches!(corto, "Linux" | "Windows" | "DashOS").then(|| format!("{} {}", corto, t.tam))
                    })
                    .collect();
                if partes.is_empty() { sub.clone() } else { partes.join(" · ") }
            }
            Err(m) => motivo_corto(m),
        };
        if activa {
            // Lo que es y cómo quedaría.
            let (a, b) = (recortar(&mut ctx.regular, &sub, 13, r.w - 28), recortar(&mut ctx.medium, &texto, 13, r.w - 28));
            ctx.regular.dibujar(l, r.x + 14, r.y + 58, &a, 13, tema.sobre_variante_superficie);
            ctx.medium.dibujar(l, r.x + 14, r.y + 78, &b, 13, c_titulo);
        } else {
            // Por qué no se puede, en dos líneas como mucho.
            let lineas = envolver(&mut ctx.regular, &texto, 13, r.w - 28);
            for (k, t) in lineas.iter().take(2).enumerate() {
                let t = if k == 1 && lineas.len() > 2 { recortar(&mut ctx.regular, &format!("{} {}", t, lineas[2]), 13, r.w - 28) } else { t.clone() };
                ctx.regular.dibujar(l, r.x + 14, r.y + 58 + 20 * k as i32, &t, 13, GRIS);
            }
        }
        if activa {
            zonas.push((r, Zona::Tarjeta(k)));
        }
    }

    // Lo que pasará (o qué hacer).
    let pie = alto - MARGEN - 44;
    let mut y = y0 + 28 + th + 28;
    match plan {
        Some(p) => {
            let (pasos, avisos) = pasos_y_avisos(p);
            ctx.medium.dibujar(l, MARGEN, y, "Lo que pasará", 16, tema.sobre_superficie);
            y += 14;
            for a in &avisos {
                let lineas = envolver(&mut ctx.regular, a, 13, w - 48);
                let h = 14 + 18 * lineas.len() as i32;
                if y + h > pie - 8 {
                    break;
                }
                l.redondeado(Rect::new(MARGEN, y, w, h), 10, FONDO_AVISO);
                ctx.simbolos.pintar(l, MARGEN + 10, y + 7, 18, simbolo::INFO, TEXTO_AVISO);
                for (k, t) in lineas.iter().enumerate() {
                    ctx.regular.dibujar(l, MARGEN + 36, y + 20 + 18 * k as i32, t, 13, TEXTO_AVISO);
                }
                y += h + 6;
            }
            y += 8;
            // Un paso por línea (recortado si no cabe), con su icono.
            for p in &pasos {
                if y + 22 > pie - 4 {
                    break;
                }
                let (s, color) = icono_paso(p, &tema);
                ctx.simbolos.pintar(l, MARGEN, y, 18, s, color);
                let t = recortar(&mut ctx.regular, p, 14, w - 32);
                ctx.regular.dibujar(l, MARGEN + 28, y + 14, &t, 14, tema.sobre_superficie);
                y += 24;
            }
        }
        None => {
            let t = if e.opciones.iter().any(|o| o.plan.is_ok()) { "Elige una opción para ver cómo quedará el disco." } else { "En este disco no se puede instalar DashOS." };
            ctx.regular.dibujar(l, MARGEN, y + 4, t, 14, tema.sobre_variante_superficie);
        }
    }

    // El pie: la casilla de la Pi y "Instalar".
    let rb = Rect::new(ancho - MARGEN - 150, pie, 150, 44);
    let activo = plan.is_some() && !e.solo_ver;
    boton(l, ctx, rb, "Instalar", activo, e.encima == Some(Zona::Instalar));
    if activo {
        zonas.push((rb, Zona::Instalar));
    }
    if e.es_pi {
        let caja = Rect::new(MARGEN, pie + 12, 20, 20);
        if e.primero {
            l.redondeado(caja, 4, tema.primario);
            ctx.simbolos.pintar(l, caja.x + 1, caja.y + 1, 18, simbolo::CHECK, tema.sobre_primario);
        } else {
            l.borde(caja, 4, 2, tema.sobre_variante_superficie);
        }
        let t = "Que la Pi arranque DashOS por omisión";
        ctx.regular.dibujar(l, caja.x + 30, caja.y + 15, t, 14, tema.sobre_superficie);
        let m = ctx.regular.medir(t, 14).ancho;
        zonas.push((Rect::new(caja.x - 4, caja.y - 8, 30 + m + 8, 36), Zona::Casilla));
    }
    l.esquinas_transparentes(todo, kit::tema::RADIO_VENTANA);
    zonas
}

fn principal() -> u64 {
    dashos::monton::con_nombre(&"instalar");
    let tabla = dashos::llaves::Tabla::leer();
    let ses = tabla.buscar("sesiones");
    let Some(inst) = tabla.buscar("instalador") else {
        println!("  [instalar] sin el instalador: solo en vivo");
        return 0;
    };
    // Los discos, antes de la ventana: el primero que se puede usar.
    let ver = pedir(inst, 1, "", 30_000_000).map(|r| r.1).unwrap_or_else(|| String::from("El instalador no contesta."));
    let disco = ver
        .lines()
        .filter(|l| l.starts_with("disco ") && !l.contains("no se ofrece"))
        .find_map(|l| l.split_ascii_whitespace().nth(1).map(String::from));
    // En la Raspberry Pi 5 (el instalador lo dice en la primera línea de "ver"): qué arranca por omisión.
    let es_pi = ver.lines().next().is_some_and(|l| l.starts_with("máquina: Raspberry Pi 5"));
    let parte = disco.as_deref().and_then(|d| encogible(&ver, d));
    let mut e = Estado { ver, disco, parte, solo_ver: ses.is_none(), es_pi, primero: false, opciones: Vec::new(), elegida: None, encima: None, fase: Fase::Elegir };
    e.pedir_planes(inst);

    // La llave del compositor no es la 1 (antes va la del pendrive, que solo hace que se lance en vivo).
    if let Some(v) = tabla.buscar("ventanas") {
        usar_llave(v);
    }
    let Some(mut c) = Cliente::conectar() else { return 1 };
    let Some(globales) = c.globales() else { return 1 };
    let global = |n: &str| globales.iter().find(|g| g.1 == n).map(|g| g.0);
    let (Some(gc), Some(gs), Some(gx), Some(ga)) = (global("wl_compositor"), global("wl_shm"), global("xdg_wm_base"), global("wl_seat")) else { return 1 };
    let mut ctx = Contexto::new(Tema::CLARO);

    let tamano = (ANCHO * ALTO * 4) as usize;
    let m = dashos::memoria_crear(tamano);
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
    es.empezar(SHM, wl_shm::req::CREATE_POOL).uint(POOL).llave(copia as u32).int(tamano as i32).fin();
    es.empezar(COMPOSITOR, wl_compositor::req::CREATE_SURFACE).uint(SUPERFICIE).fin();
    es.empezar(XDG, xdg_wm_base::req::GET_XDG_SURFACE).uint(XDG_SUPERFICIE).uint(SUPERFICIE).fin();
    es.empezar(XDG_SUPERFICIE, xdg_surface::req::GET_TOPLEVEL).uint(VENTANA).fin();
    es.empezar(VENTANA, xdg_toplevel::req::SET_TITLE).texto(Some("Instalar DashOS")).fin();
    es.empezar(SUPERFICIE, wl_surface::req::COMMIT).fin();
    c.mandar(&es);
    // El tamaño de verdad: el máximo, o lo que quepa según el compositor (el búfer se crea en el primer `configure`).
    let (mut ancho, mut alto) = (ANCHO, ALTO);
    let presentar = |c: &mut Cliente, ctx: &mut Contexto, e: &Estado, px: &mut [u32], adjuntar: bool, (ancho, alto): (i32, i32)| -> Vec<(Rect, Zona)> {
        let mut l = Lienzo::new(&mut px[..(ancho * alto) as usize], ancho, alto, ancho as usize);
        let zonas = dibujar(&mut l, ctx, e, ancho, alto);
        let mut es = Escritor::new();
        if adjuntar {
            es.empezar(SUPERFICIE, wl_surface::req::ATTACH).uint(BUFER).int(0).int(0).fin();
        }
        es.empezar(SUPERFICIE, wl_surface::req::DAMAGE).int(0).int(0).int(ancho).int(alto).fin();
        es.empezar(SUPERFICIE, wl_surface::req::COMMIT).fin();
        c.mandar(&es);
        zonas
    };
    let (mut x, mut y) = (0i32, 0i32);
    let mut configurada = false;
    let mut zonas: Vec<(Rect, Zona)> = Vec::new();
    let mut pulsada: Option<Zona> = None;
    let zona_en = |zonas: &[(Rect, Zona)], x: i32, y: i32| zonas.iter().find(|(r, _)| r.contiene(x, y)).map(|(_, z)| *z);
    loop {
        let Some((o, orden, cuerpo)) = c.evento() else { return 0 };
        let palabra = |k: usize| u32::from_le_bytes(cuerpo[4 * k..4 * k + 4].try_into().unwrap());
        let mut cambio = false;
        let mut clic: Option<Zona> = None;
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
                if !configurada {
                    configurada = true;
                    let mut es = Escritor::new();
                    es.empezar(POOL, wl_shm_pool::req::CREATE_BUFFER).uint(BUFER).int(0).int(ancho).int(alto).int(ancho * 4).uint(wayland::shm::ARGB8888).fin();
                    c.mandar(&es);
                    zonas = presentar(&mut c, &mut ctx, &e, px, true, (ancho, alto));
                    println!("  [instalar] ventana en pantalla ({} x {}); disco que se ofrece: {:?}", ancho, alto, e.disco);
                    // Para la prueba: dónde están las tarjetas, dentro de la ventana, y qué dice cada una.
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
            }
            (VENTANA, xdg_toplevel::ev::CONFIGURE_BOUNDS) if !configurada => {
                let (w, h) = (palabra(0) as i32, palabra(1) as i32);
                if w > 0 && h > 0 {
                    (ancho, alto) = (w.clamp(ANCHO_MIN, ANCHO), h.clamp(ALTO_MIN, ALTO));
                }
            }
            (PUNTERO, wl_pointer::ev::ENTER) => (x, y) = ((palabra(2) as i32) >> 8, (palabra(3) as i32) >> 8),
            (PUNTERO, wl_pointer::ev::MOTION) => (x, y) = ((palabra(1) as i32) >> 8, (palabra(2) as i32) >> 8),
            (PUNTERO, wl_pointer::ev::BUTTON) if palabra(2) == 0x110 => {
                if palabra(3) == 1 {
                    pulsada = zona_en(&zonas, x, y);
                } else {
                    // Un clic: se suelta en la misma zona donde se pulsó.
                    clic = pulsada.take().filter(|z| zona_en(&zonas, x, y) == Some(*z));
                }
            }
            (PUNTERO, wl_pointer::ev::LEAVE) => {
                (x, y) = (-1, -1);
                pulsada = None;
            }
            (TECLADO, wl_keyboard::ev::KEYMAP) => {
                if let Some(l) = c.juntador.tomar_llave() {
                    dashos::cerrar(l);
                }
            }
            (1, wl_display::ev::ERROR) => return 1,
            _ => {}
        }
        let encima = zona_en(&zonas, x, y);
        if encima != e.encima {
            e.encima = encima;
            cambio = true;
        }
        match clic {
            Some(Zona::Tarjeta(k)) => {
                e.elegida = Some(k);
                if let (Some(d), Some(op)) = (&e.disco, e.opciones.get(k)) {
                    println!("  [instalar] plan de {} ({}) en pantalla{}", d, op.modo, if e.solo_ver { ", solo para ver" } else { "" });
                }
                cambio = true;
            }
            Some(Zona::Casilla) => {
                e.primero = !e.primero;
                println!("  [instalar] la Pi arrancará por omisión {}", if e.primero { "DashOS" } else { "el sistema que ya tenía" });
                e.pedir_planes(inst);
                cambio = true;
            }
            Some(Zona::Volver) => {
                e.fase = Fase::Elegir;
                e.pedir_planes(inst);
                cambio = true;
            }
            Some(Zona::Instalar) => {
                if let (Some(p), Some(ses)) = (e.plan_elegido().map(String::from), ses) {
                    e.fase = Fase::Esperando("Hace falta un administrador", "Escribe la contraseña en la ventana del sistema.");
                    zonas = presentar(&mut c, &mut ctx, &e, px, false, (ancho, alto));
                    let r = confirmar(ses, crc32(p.as_bytes()));
                    let (bien, titulo, texto) = if r != 0 {
                        (false, String::from("No se ha instalado"), String::from("No se confirmó con la contraseña de un administrador. No se ha tocado nada."))
                    } else {
                        e.fase = Fase::Esperando("Instalando DashOS", "No apagues el ordenador.");
                        zonas = presentar(&mut c, &mut ctx, &e, px, false, (ancho, alto));
                        let pi_linux = p.lines().any(|l| l.starts_with("pi ") && l.ends_with(" linux"));
                        let pi = p.lines().any(|l| l.starts_with("pi "));
                        match pedir(inst, 3, &p, 600_000_000) {
                            Some((0, _)) if pi_linux => (true, String::from("DashOS está instalado"), String::from("La Pi sigue arrancando Linux. Para entrar en DashOS una vez, desde Linux: sudo reboot \"0 tryboot\".")),
                            Some((0, _)) if pi => (true, String::from("DashOS está instalado"), String::from("Al reiniciar, la Pi arrancará DashOS.")),
                            Some((0, _)) => (true, String::from("DashOS está instalado"), String::from("Al reiniciar arrancará DashOS, una vez. Después, elígelo en el menú de arranque del ordenador.")),
                            Some((_, t)) => (false, String::from("No se ha instalado"), motivo_corto(&t)),
                            None => (false, String::from("No se ha instalado"), String::from("El instalador no contesta.")),
                        }
                    };
                    println!("  [instalar] {}: {}", titulo, texto);
                    e.fase = Fase::Hecho { bien, titulo, texto };
                    cambio = true;
                }
            }
            None => {}
        }
        if cambio && configurada {
            zonas = presentar(&mut c, &mut ctx, &e, px, false, (ancho, alto));
        }
    }
}
