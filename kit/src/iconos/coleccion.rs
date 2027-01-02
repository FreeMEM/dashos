//! La colección de iconos de DashOS: carpetas, tipos de fichero, volúmenes y aparatos (`kit/iconos/dashos.iconos`, que
//! explica el formato). Cada icono son capas de trazados en una rejilla de 64, cada una en un papel (un tono que sale
//! del tema: el icono toma el color del acento), y quizá un emblema (un Material Symbol lleno).
//!
//! Los tonos se sacan de los papeles del `Tema` con mezclas (enteros): calcular paletas HCT sin FPU cuesta cientos de
//! milisegundos, y el tema ya trae el acento en sus tonos 40, 90 y 10 (o 80, 30 y 90 en oscuro).

use alloc::vec::Vec;

use super::objetos::{self, Objeto};
use super::puntos;
use super::trazado::Matriz;
use super::{lado_valido, mascara_material, rasterizar, Cache, Simbolo};
use crate::lienzo::{Color, Lienzo, Rect};
use crate::tema::{con_opacidad, mezcla, Tema};

static TEXTO: &str = include_str!("../../iconos/dashos.iconos");
static APLICACIONES: &str = include_str!("../../iconos/aplicaciones.iconos");
/// Los emblemas que solo usan los estilos B y C, comprimidos con zlib (`tools/iconos_material.py`): unos 65 KB de
/// trazados en 20 KB. Se descomprimen la primera vez que se elige B o C.
pub(crate) static EMBLEMAS_BC: &[u8] = include_bytes!("../../iconos/emblemas-bc.z");

/// Los emblemas de B y C, descomprimidos (una vez por programa: el texto se queda en memoria, como si fuera estático).
fn emblemas_bc() -> Vec<Simbolo> {
    emblemas_de(EMBLEMAS_BC)
}

/// Los emblemas de un bloque comprimido ("nombre trazado" por línea); vacío si no se descomprime.
pub(crate) fn emblemas_de(z: &[u8]) -> Vec<Simbolo> {
    let Ok(bytes) = crate::png::zlib(z, 256 * 1024) else { return Vec::new() };
    let Ok(texto) = alloc::string::String::from_utf8(bytes) else { return Vec::new() };
    let texto: &'static str = alloc::boxed::Box::leak(texto.into_boxed_str());
    let mut v: Vec<Simbolo> = texto
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(nombre, d)| Simbolo { nombre, lleno: true, d })
        .collect();
    v.sort_by(|a, b| a.nombre.cmp(b.nombre));
    v
}

/// El tono de una capa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Papel {
    Fondo,
    Hondo,
    Acento,
    Sobre,
    Claro,
    Papel,
    Sombra,
    Luz,
}

/// De qué paleta salen los tonos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Familia {
    Primario,
    Secundario,
    Terciario,
    Neutro,
    Error,
    /// La marca de la caja Amiga (S29): naranja, sea cual sea el acento.
    Amiga,
}

#[derive(Clone, Copy, Debug)]
struct Capa {
    papel: Papel,
    /// De 0 a 255.
    opacidad: u8,
    d: &'static str,
}

#[derive(Clone, Copy, Debug)]
struct Emblema {
    x: i32,
    y: i32,
    lado: i32,
    siempre: bool,
    /// Antes, el emblema en sombra translúcida, un poco más abajo (el estilo B).
    sombra: bool,
    papel: Papel,
}

/// El estilo de los iconos (Ajustes > Apariencia > Estilo de iconos): A tonal plano (de serie), B con volumen, C
/// biselado (guiño al Workbench).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Estilo {
    #[default]
    A,
    B,
    C,
}

impl Estilo {
    pub const TODOS: [Estilo; 3] = [Estilo::A, Estilo::B, Estilo::C];

    /// "a", "b" o "c" (como va en `Desktop/icons` y tras la `@` de un nombre).
    pub fn letra(self) -> &'static str {
        match self {
            Estilo::A => "a",
            Estilo::B => "b",
            Estilo::C => "c",
        }
    }

    pub fn de_letra(s: &str) -> Option<Estilo> {
        match s.trim() {
            "a" | "A" => Some(Estilo::A),
            "b" | "B" => Some(Estilo::B),
            "c" | "C" => Some(Estilo::C),
            _ => None,
        }
    }

    /// Cómo se llama en Ajustes.
    pub fn nombre(self) -> &'static str {
        match self {
            Estilo::A => "A (tonal)",
            Estilo::B => "B (volumen)",
            Estilo::C => "C (biselado)",
        }
    }

    pub fn siguiente(self) -> Estilo {
        match self {
            Estilo::A => Estilo::B,
            Estilo::B => Estilo::C,
            Estilo::C => Estilo::A,
        }
    }
}

/// "nombre@b" en ("nombre", B); sin `@`, A.
fn con_estilo(s: &'static str) -> Option<(&'static str, Estilo)> {
    match s.split_once('@') {
        None => Some((s, Estilo::A)),
        Some((n, e)) if !n.is_empty() && e != "a" => Some((n, Estilo::de_letra(e)?)),
        _ => None,
    }
}

#[derive(Debug)]
struct Forma {
    nombre: &'static str,
    estilo: Estilo,
    capas: Vec<Capa>,
    emblema: Option<Emblema>,
    /// Las formas que la sustituyen en los estilos B y C (las de su nombre con `@b` y `@c`).
    variantes: [Option<u16>; 3],
}

#[derive(Debug)]
struct Def {
    nombre: &'static str,
    estilo: Estilo,
    /// La categoría de una aplicación ("oficina", "diseno"...), vacía en lo demás.
    categoria: &'static str,
    forma: Option<usize>,
    familia: Familia,
    emblema: Option<Simbolo>,
    capas: Vec<Capa>,
    linux: Vec<&'static str>,
    /// Los iconos que lo sustituyen en los estilos B y C (los de su nombre con `@b` y `@c`).
    variantes: [Option<u16>; 3],
}

/// Un icono de la colección (de `Iconos::buscar`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Icono(u16);

/// La colección leída.
#[derive(Debug)]
pub struct Coleccion {
    formas: Vec<Forma>,
    iconos: Vec<Def>,
    /// Emblemas que no están en la lista de símbolos (los de B y C, descomprimidos), por nombre.
    extra: Vec<Simbolo>,
}

fn papel_de(s: &str) -> Option<Papel> {
    Some(match s {
        "fondo" => Papel::Fondo,
        "hondo" => Papel::Hondo,
        "acento" => Papel::Acento,
        "sobre" => Papel::Sobre,
        "claro" => Papel::Claro,
        "papel" => Papel::Papel,
        "sombra" => Papel::Sombra,
        "luz" => Papel::Luz,
        _ => return None,
    })
}

fn familia_de(s: &str) -> Option<Familia> {
    Some(match s {
        "primario" => Familia::Primario,
        "secundario" => Familia::Secundario,
        "terciario" => Familia::Terciario,
        "neutro" => Familia::Neutro,
        "error" => Familia::Error,
        "amiga" => Familia::Amiga,
        _ => return None,
    })
}

/// "fondo" o "sombra@20" y el trazado que sigue.
fn capa_de(linea: &'static str) -> Option<Capa> {
    let (cabeza, d) = linea.split_once(' ')?;
    let (papel, opacidad) = match cabeza.split_once('@') {
        Some((p, o)) => (p, o.parse::<u32>().ok().filter(|&o| o <= 100)?),
        None => (cabeza, 100),
    };
    Some(Capa { papel: papel_de(papel)?, opacidad: ((opacidad * 255 + 50) / 100) as u8, d: d.trim() })
}

/// "emblema 22 25 20 [siempre] [papel]".
fn emblema_de(resto: &str) -> Option<Emblema> {
    let mut p = resto.split_whitespace();
    let mut n = || p.next()?.parse::<i32>().ok().filter(|v| (0..=64).contains(v));
    let (x, y, lado) = (n()?, n()?, n()?);
    let mut e = Emblema { x, y, lado, siempre: false, sombra: false, papel: Papel::Sobre };
    for palabra in resto.split_whitespace().skip(3) {
        if palabra == "siempre" {
            e.siempre = true;
        } else if palabra == "sombra" {
            e.sombra = true;
        } else {
            e.papel = papel_de(palabra)?;
        }
    }
    (lado > 0).then_some(e)
}

fn simbolo_de(v: &str, extra: &[Simbolo]) -> Option<Simbolo> {
    Simbolo::por_nombre(v, true)
        .or(Simbolo::por_nombre(v, false))
        .or_else(|| extra.binary_search_by(|s| s.nombre.cmp(v)).ok().map(|i| extra[i]))
}

impl Coleccion {
    pub const fn vacia() -> Coleccion {
        Coleccion { formas: Vec::new(), iconos: Vec::new(), extra: Vec::new() }
    }

    /// Lee el texto de una colección (con sus estilos B y C). `Err` con la línea (desde 1) y el porqué.
    pub fn leer(texto: &'static str) -> Result<Coleccion, (usize, &'static str)> {
        let mut c = Coleccion::vacia();
        c.leer_en(texto, true)?;
        Ok(c)
    }

    /// Añade lo de `texto` a la colección (puede usar las formas que ya había). Sin `con_estilos`, las aplicaciones
    /// (`app`) solo dan su icono del estilo A: los de B y C no ocupan memoria hasta que se eligen.
    pub fn leer_en(&mut self, texto: &'static str, con_estilos: bool) -> Result<(), (usize, &'static str)> {
        let c = self;
        // A quién van las capas que vienen: a la última forma o al último icono.
        let mut en_forma = false;
        for (i, linea) in texto.lines().enumerate() {
            let n = i + 1;
            let linea = linea.trim();
            if linea.is_empty() || linea.starts_with('#') {
                continue;
            }
            let (cabeza, resto) = linea.split_once(' ').unwrap_or((linea, ""));
            match cabeza {
                "forma" => {
                    let entero = resto.trim();
                    let (nombre, estilo) = con_estilo(entero).ok_or((n, "estilo de forma desconocido"))?;
                    if nombre.is_empty() || c.formas.iter().any(|f| f.nombre == nombre && f.estilo == estilo) {
                        return Err((n, "forma sin nombre o repetida"));
                    }
                    c.formas.push(Forma { nombre, estilo, capas: Vec::new(), emblema: None, variantes: [None; 3] });
                    en_forma = true;
                }
                "emblema" => {
                    let e = emblema_de(resto).ok_or((n, "emblema mal escrito"))?;
                    match c.formas.last_mut() {
                        Some(f) if en_forma => f.emblema = Some(e),
                        _ => return Err((n, "emblema fuera de una forma")),
                    }
                }
                "icono" => {
                    let mut partes = resto.split_whitespace();
                    let entero = partes.next().ok_or((n, "icono sin nombre"))?;
                    let (nombre, estilo) = con_estilo(entero).ok_or((n, "estilo de icono desconocido"))?;
                    let mut d = Def {
                        nombre,
                        estilo,
                        categoria: "",
                        forma: None,
                        familia: Familia::Primario,
                        emblema: None,
                        capas: Vec::new(),
                        linux: Vec::new(),
                        variantes: [None; 3],
                    };
                    for p in partes {
                        let (k, v) = p.split_once('=').ok_or((n, "se esperaba clave=valor"))?;
                        match k {
                            "forma" => d.forma = Some(c.formas.iter().position(|f| f.nombre == v && f.estilo == Estilo::A).ok_or((n, "forma que no existe"))?),
                            "familia" => d.familia = familia_de(v).ok_or((n, "familia que no existe"))?,
                            "emblema" => d.emblema = Some(simbolo_de(v, &c.extra).ok_or((n, "emblema que no está en la lista"))?),
                            "linux" => d.linux = v.split(',').filter(|s| !s.is_empty()).collect(),
                            "categoria" => d.categoria = v,
                            _ => return Err((n, "clave desconocida")),
                        }
                    }
                    c.meter(d, n)?;
                    en_forma = false;
                }
                // Una aplicación: tres iconos (A, B y C) sobre la baldosa de cada estilo, cada uno con su emblema.
                "app" => {
                    let mut partes = resto.split_whitespace();
                    let nombre = partes.next().ok_or((n, "aplicación sin nombre"))?;
                    if nombre.contains('@') {
                        return Err((n, "el nombre de una aplicación no lleva estilo"));
                    }
                    let (mut categoria, mut familia, mut linux) = ("", Familia::Primario, Vec::new());
                    let mut emblemas: [Option<Simbolo>; 3] = [None; 3];
                    let mut dichos = [false; 3];
                    for p in partes {
                        let (k, v) = p.split_once('=').ok_or((n, "se esperaba clave=valor"))?;
                        match k {
                            "categoria" => categoria = v,
                            "familia" => familia = familia_de(v).ok_or((n, "familia que no existe"))?,
                            "linux" => linux = v.split(',').filter(|s| !s.is_empty()).collect(),
                            "a" | "b" | "c" => {
                                let e = Estilo::de_letra(k).unwrap_or_default() as usize;
                                dichos[e] = true;
                                // Los de B y C solo se buscan si se leen esos estilos (están comprimidos aparte).
                                if e == 0 || con_estilos {
                                    emblemas[e] = Some(simbolo_de(v, &c.extra).ok_or((n, "emblema que no está en la lista"))?);
                                }
                            }
                            _ => return Err((n, "clave desconocida")),
                        }
                    }
                    if dichos.iter().any(|d| !d) {
                        return Err((n, "una aplicación lleva a=, b= y c="));
                    }
                    for e in Estilo::TODOS {
                        if e != Estilo::A && !con_estilos {
                            continue;
                        }
                        let forma = c.formas.iter().position(|f| f.nombre == "baldosa" && f.estilo == e).ok_or((n, "falta la baldosa de ese estilo"))?;
                        let d = Def {
                            nombre,
                            estilo: e,
                            categoria,
                            forma: Some(forma),
                            familia,
                            emblema: emblemas[e as usize],
                            capas: Vec::new(),
                            linux: if e == Estilo::A { linux.clone() } else { Vec::new() },
                            variantes: [None; 3],
                        };
                        c.meter(d, n)?;
                    }
                    en_forma = false;
                }
                _ => {
                    let capa = capa_de(linea).ok_or((n, "línea que no se entiende"))?;
                    if en_forma {
                        c.formas.last_mut().ok_or((n, "capa fuera de una forma"))?.capas.push(capa);
                    } else {
                        c.iconos.last_mut().ok_or((n, "capa fuera de un icono"))?.capas.push(capa);
                    }
                }
            }
        }
        if c.iconos.len() > u16::MAX as usize || c.formas.len() > u16::MAX as usize {
            return Err((0, "demasiados iconos"));
        }
        c.enlazar();
        Ok(())
    }

    fn meter(&mut self, d: Def, n: usize) -> Result<(), (usize, &'static str)> {
        if self.iconos.iter().any(|o| o.nombre == d.nombre && o.estilo == d.estilo) {
            return Err((n, "icono repetido"));
        }
        if d.emblema.is_some() && !d.forma.is_some_and(|f| self.formas[f].emblema.is_some()) {
            return Err((n, "emblema en una forma sin sitio para él"));
        }
        self.iconos.push(d);
        Ok(())
    }

    /// Las variantes de estilo de cada forma y de cada icono.
    fn enlazar(&mut self) {
        for i in 0..self.formas.len() {
            if self.formas[i].estilo != Estilo::A {
                continue;
            }
            for e in [Estilo::B, Estilo::C] {
                let nombre = self.formas[i].nombre;
                self.formas[i].variantes[e as usize] = self.formas.iter().position(|f| f.nombre == nombre && f.estilo == e).map(|j| j as u16);
            }
        }
        for i in 0..self.iconos.len() {
            if self.iconos[i].estilo != Estilo::A {
                continue;
            }
            for e in [Estilo::B, Estilo::C] {
                let nombre = self.iconos[i].nombre;
                self.iconos[i].variantes[e as usize] = self.iconos.iter().position(|d| d.nombre == nombre && d.estilo == e).map(|j| j as u16);
            }
        }
    }

    /// Los iconos (los de estilo A, que son los que se nombran).
    pub fn cuantos(&self) -> usize {
        self.iconos.iter().filter(|d| d.estilo == Estilo::A).count()
    }
}

/// Los tonos de una familia en el tema `t`, por papel (en el orden de `Papel`).
pub fn tonos(familia: Familia, t: &Tema) -> [Color; 8] {
    const BLANCO: Color = 0xffff_ffff;
    const NEGRO: Color = 0xff00_0000;
    const NARANJA: Color = 0xffd9_6b1e;
    let oscuro = (t.superficie >> 8 & 0xff) < 0x80;
    let (acento, fondo, sobre) = match familia {
        Familia::Primario => (t.primario, t.contenedor_primario, t.sobre_contenedor_primario),
        Familia::Secundario => (t.secundario, mezcla(t.superficie, t.secundario, if oscuro { 70 } else { 50 }), t.sobre_superficie),
        Familia::Terciario => {
            (mezcla(t.contenedor_terciario, t.sobre_contenedor_terciario, if oscuro { 140 } else { 160 }), t.contenedor_terciario, t.sobre_contenedor_terciario)
        }
        Familia::Neutro => (t.contorno, t.variante_superficie, t.sobre_variante_superficie),
        Familia::Error => (
            t.error,
            mezcla(t.superficie, t.error, if oscuro { 70 } else { 45 }),
            if oscuro { mezcla(t.error, BLANCO, 150) } else { mezcla(t.error, NEGRO, 130) },
        ),
        Familia::Amiga => (
            if oscuro { mezcla(NARANJA, BLANCO, 90) } else { NARANJA },
            mezcla(t.superficie, NARANJA, if oscuro { 100 } else { 60 }),
            if oscuro { mezcla(NARANJA, BLANCO, 190) } else { mezcla(NARANJA, NEGRO, 150) },
        ),
    };
    let hondo = mezcla(fondo, acento, if oscuro { 100 } else { 130 });
    let claro = if oscuro { mezcla(fondo, sobre, 50) } else { mezcla(fondo, BLANCO, 150) };
    let papel = if oscuro { mezcla(t.superficie, t.sobre_superficie, 60) } else { mezcla(t.superficie, BLANCO, 200) };
    [fondo, hondo, acento, sobre, claro, papel, NEGRO, BLANCO]
}

/// El icono de la colección para un programa, por su nombre (los de DashOS y los más corrientes): el de su tipo de
/// aplicación; si no, el de programa.
pub fn de_programa(nombre: &str) -> &'static str {
    let n = nombre.to_lowercase();
    match n.as_str() {
        "shell" | "consola" | "terminal" | "foot" => "terminal-app",
        "explorador" | "workbench" | "archivos" => "gestor-ficheros",
        "centro" | "ajustes" | "prefs" => "ajustes-app",
        "monitor" | "procesos" => "monitor-sistema",
        "calculadora" | "calc" => "calculadora",
        "reloj" | "hora" => "reloj",
        "paq" => "paquetes-app",
        "hangar" => "tienda",
        "firefox" | "navegador" => "navegador",
        "ed" | "editor" | "notas" => "editor-texto",
        "dash" => "ide",
        "guardian" => "seguridad-app",
        "discos" | "particiones" => "discos-particiones",
        "copias" => "copias-seguridad",
        "imagen" | "visor" => "visor-imagenes",
        "sonido" | "musica" | "música" => "musica",
        _ => "programa",
    }
}

/// De quién es una máscara de la caché: una capa de una forma, de un icono, o un emblema (por su lado en píxeles).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Pieza {
    Forma(u16, u16),
    Icono(u16, u16),
    Emblema(usize),
    /// Una pieza de un objeto de la piel (`objetos`), por su dirección (es estática), y si es su raya.
    Objeto(usize, bool),
}

/// La colección de un programa, con su caché de máscaras.
pub struct Iconos {
    c: Coleccion,
    cache: Cache<(Pieza, i32)>,
    estilo: Estilo,
    /// Si ya se leyeron los estilos B y C de las aplicaciones (solo al elegir uno).
    con_estilos: bool,
}

impl Default for Iconos {
    fn default() -> Self {
        Self::new()
    }
}

/// La colección de DashOS: sus formas e iconos y las aplicaciones (con o sin sus estilos B y C).
fn la_de_dashos(con_estilos: bool) -> Coleccion {
    let mut c = Coleccion::vacia();
    if con_estilos {
        c.extra = emblemas_bc();
    }
    if c.leer_en(TEXTO, true).and_then(|_| c.leer_en(APLICACIONES, con_estilos)).is_err() {
        // Si faltaran los emblemas de B y C, las aplicaciones en A; si el texto estuviera mal (lo comprueban las
        // pruebas), vacía: todo sale de reserva.
        return if con_estilos { la_de_dashos(false) } else { Coleccion::vacia() };
    }
    c
}

impl Iconos {
    /// La colección de DashOS, en el estilo A (el de serie).
    pub fn new() -> Self {
        Iconos { c: la_de_dashos(false), cache: Cache::new(), estilo: Estilo::A, con_estilos: false }
    }

    pub fn de(c: Coleccion) -> Self {
        Iconos { c, cache: Cache::new(), estilo: Estilo::A, con_estilos: true }
    }

    /// El estilo en que se pintan. La primera vez que se pide B o C se leen los de las aplicaciones.
    pub fn poner_estilo(&mut self, e: Estilo) {
        if e != Estilo::A && !self.con_estilos {
            self.c = la_de_dashos(true);
            self.con_estilos = true;
            self.cache = Cache::new();
        }
        self.estilo = e;
    }

    pub fn estilo(&self) -> Estilo {
        self.estilo
    }

    /// El icono de nombre `nombre` (el de la colección, "carpeta-musica").
    pub fn buscar(&self, nombre: &str) -> Option<Icono> {
        self.c.iconos.iter().position(|d| d.nombre == nombre && d.estilo == Estilo::A).map(|i| Icono(i as u16))
    }

    /// El icono que la norma de freedesktop llama `nombre` ("folder-music"), si alguno lo dice.
    pub fn buscar_linux(&self, nombre: &str) -> Option<Icono> {
        self.c.iconos.iter().position(|d| d.linux.contains(&nombre)).map(|i| Icono(i as u16))
    }

    /// Los nombres de todos, en orden.
    pub fn nombres(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.c.iconos.iter().filter(|d| d.estilo == Estilo::A).map(|d| d.nombre)
    }

    /// La categoría de una aplicación ("oficina", "diseno"...); vacía si no es una aplicación.
    pub fn categoria(&self, i: Icono) -> &'static str {
        self.c.iconos.get(i.0 as usize).map_or("", |d| d.categoria)
    }

    /// Los nombres de freedesktop de un icono.
    pub fn nombres_linux(&self, i: Icono) -> &[&'static str] {
        self.c.iconos.get(i.0 as usize).map_or(&[], |d| &d.linux)
    }

    /// Pinta el icono `nombre` en el cuadro de `lado` con la esquina en (`x`, `y`); si no existe, el de reserva.
    pub fn pintar_nombre(&mut self, l: &mut Lienzo, x: i32, y: i32, lado: i32, nombre: &str, t: &Tema) {
        match self.buscar(nombre) {
            Some(i) => self.pintar(l, x, y, lado, i, t),
            None => reserva(l, x, y, lado, t),
        }
    }

    /// Pinta `i` en el estilo elegido, en el cuadro de `lado` con la esquina en (`x`, `y`), con los tonos de `t`.
    pub fn pintar(&mut self, l: &mut Lienzo, x: i32, y: i32, lado: i32, i: Icono, t: &Tema) {
        let Some(lado) = lado_valido(lado) else { return };
        let Some(base) = self.c.iconos.get(i.0 as usize) else {
            reserva(l, x, y, lado, t);
            return;
        };
        // S50: con un tema de relieves, el objeto de la piel (con los iconos de serie; quien elige B o C, los suyos).
        if let (Some(p), Estilo::A) = (t.piel, self.estilo) {
            let forma = base.forma.map_or("", |f| self.c.formas[f].nombre);
            if let Some((puntos, d)) = p.puntos.and_then(|q| q.buscar(base.nombre, forma, lado).map(|d| (q, d))) {
                let emblema = base.emblema;
                if let (Some((ex, ey, le)), Some(s)) = (puntos.pintar(l, x, y, lado, d, emblema.map(|s| s.nombre)), emblema) {
                    if le >= 10 {
                        if let Some(m) = self.cache.dar((Pieza::Emblema(s.llave()), le), || mascara_material(s.d, le)) {
                            m.pintar(l, ex, ey, puntos::SIN_MARCA);
                        }
                    }
                }
                return;
            }
            if let Some(o) = p.objetos.buscar(base.nombre, forma).map(|k| &p.objetos.0[k].1) {
                let (familia, emblema) = (base.familia, base.emblema);
                self.objeto(l, x, y, lado, o, familia, emblema);
                return;
            }
        }
        let e = self.estilo as usize;
        // El icono de este estilo, si lo tiene; si no, el de A con la forma de este estilo, si la hay.
        let di = base.variantes[e].map_or(i.0 as usize, |v| v as usize);
        let d = &self.c.iconos[di];
        let tonos = tonos(d.familia, t);
        let color = |c: &Capa| con_opacidad(tonos[c.papel as usize], c.opacidad as u32);
        let m = Matriz::escala(lado as f32 / 64.0, 0.0, 0.0);
        let mut roto = false;
        let forma = d.forma.map(|f| if d.estilo == Estilo::A { self.c.formas[f].variantes[e].map_or(f, |v| v as usize) } else { f });
        let forma = forma.and_then(|f| self.c.formas.get(f).map(|forma| (f, forma)));
        // Primero la forma, luego las capas propias.
        if let Some((f, forma)) = forma {
            for (k, capa) in forma.capas.iter().enumerate() {
                match self.cache.dar((Pieza::Forma(f as u16, k as u16), lado), || rasterizar(capa.d, &m, lado)) {
                    Some(mask) => mask.pintar(l, x, y, color(capa)),
                    None => roto = true,
                }
            }
        }
        for (k, capa) in d.capas.iter().enumerate() {
            match self.cache.dar((Pieza::Icono(di as u16, k as u16), lado), || rasterizar(capa.d, &m, lado)) {
                Some(mask) => mask.pintar(l, x, y, color(capa)),
                None => roto = true,
            }
        }
        // El emblema, en su caja (a menos de 24, solo si es el dibujo); con sombra, antes ella, algo más abajo.
        if let (Some(s), Some(em)) = (d.emblema, forma.and_then(|(_, f)| f.emblema)) {
            if em.siempre || lado >= 24 {
                let le = ((em.lado * lado + 32) / 64).max(1);
                let (ex, ey) = (x + (em.x * lado + 32) / 64, y + (em.y * lado + 32) / 64);
                match self.cache.dar((Pieza::Emblema(s.llave()), le), || mascara_material(s.d, le)) {
                    Some(mask) => {
                        if em.sombra {
                            let baja = (lado / 40).max(1);
                            mask.pintar(l, ex, ey + baja, con_opacidad(tonos[Papel::Sombra as usize], 70));
                        }
                        mask.pintar(l, ex, ey, tonos[em.papel as usize]);
                    }
                    None => roto = true,
                }
            }
        }
        if roto || (d.capas.is_empty() && forma.is_none()) {
            reserva(l, x, y, lado, t);
        }
    }

    /// Un objeto de la piel, con la marca del icono encima.
    #[allow(clippy::too_many_arguments)]
    fn objeto(&mut self, l: &mut Lienzo, x: i32, y: i32, lado: i32, o: &'static Objeto, familia: Familia, emblema: Option<Simbolo>) {
        for p in o.piezas {
            let llave = p as *const _ as usize;
            if !p.fondo.is_empty() {
                if let Some(m) = self.cache.dar((Pieza::Objeto(llave, false), lado), || objetos::mascara(o, p, false, lado)) {
                    m.degradado(l, x, y, p.fondo);
                }
            }
            if p.grueso > 0 {
                if let Some(m) = self.cache.dar((Pieza::Objeto(llave, true), lado), || objetos::mascara(o, p, true, lado)) {
                    m.pintar(l, x, y, p.borde);
                }
            }
        }
        let (Some(s), Some(m)) = (emblema, &o.marca) else { return };
        if !m.siempre && lado < 24 {
            return;
        }
        let a = |v: i32| (v * lado + o.caja as i32 / 2) / o.caja as i32;
        let tinta = m.familias.iter().find(|(f, _)| *f == familia).map_or(m.tinta, |(_, c)| *c);
        let le = a(m.lado).max(1);
        if let Some(mask) = self.cache.dar((Pieza::Emblema(s.llave()), le), || mascara_material(s.d, le)) {
            mask.pintar(l, x + a(m.x), y + a(m.y), tinta);
        }
    }

    /// Lo que ocupa la caché.
    pub fn bytes(&self) -> usize {
        self.cache.bytes()
    }
}

/// El icono de reserva (no existe, o su trazado está roto): una hoja en el contenedor de la variante con su contorno,
/// hecha con rectángulos (no puede fallar).
pub fn reserva(l: &mut Lienzo, x: i32, y: i32, lado: i32, t: &Tema) {
    let Some(lado) = lado_valido(lado) else { return };
    let k = |v: i32| v * lado / 64;
    let r = Rect::new(x + k(12), y + k(4), k(40).max(1), k(56).max(1));
    l.redondeado(r, k(6), t.variante_superficie);
    if lado >= 12 {
        l.borde(r, k(6), (lado / 32).max(1), t.contorno);
        // Un signo de interrogación de rectángulos: el punto y el palo.
        l.rellenar(Rect::new(x + k(30), y + k(40), k(4).max(1), k(4).max(1)), t.contorno);
        l.rellenar(Rect::new(x + k(30), y + k(22), k(4).max(1), k(14).max(1)), t.contorno);
    }
}
