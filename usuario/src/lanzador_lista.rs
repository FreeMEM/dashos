//! S27: la lista del lanzador de la barra, sin dibujo: los programas, lo que se busca, los que casan (primero los que
//! empiezan así, luego los que lo contienen, sin distinguir mayúsculas), cuál está elegido y qué trozo se ve.
//!
//! S43 (`docs/diseño/S43-menu.md`; lo pidió el usuario): los programas de los tres mundos en la misma lista, cada uno
//! con el suyo (`Mundo`): los de DashOS de `Programs/`, los de Amiga de `SYS:Prefs/Menu/Amiga` (`de_amiga`) y los de
//! la caja Linux de `SYS:Prefs/Menu/Linux` (`de_linux`). Las dos listas las escribe `tools/disco_archivos.py`.
//!
//! Se prueba en el PC con `rustc --edition 2024 --test usuario/src/lanzador_lista.rs`.

#[cfg(test)]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

/// Lo más que se lista de `Programs/` (más, y el lanzador no los enseña: se dice en el registro).
pub const MAX_PROGRAMAS: usize = 1000;
/// Lo que se escribe en el buscador, como mucho (en letras).
pub const MAX_BUSCA: usize = 30;

/// Lo más largo de una línea de las listas de Amiga y de Linux que se tiene en cuenta (en bytes).
pub const MAX_LINEA: usize = 512;
/// Las de Linux, más: llevan también su nombre y su comentario en otro idioma.
pub const MAX_LINEA_LINUX: usize = 1024;

/// De qué mundo es un programa: dónde se abre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mundo {
    /// `Programs/<nombre>`, por `sesiones` (`LANZAR`).
    DashOS,
    /// La caja Amiga, con su ruta de dos (`LANZAR_AMIGA`).
    Amiga,
    /// La caja Linux, con el nombre de su `.desktop` (`LANZAR_LINUX`).
    Linux,
    /// S43: la última fila, mientras se escribe: buscar lo escrito en los archivos (`BUSCAR_ARCHIVOS`, por el
    /// explorador). No es un programa: no sale en `nombres` ni casa con la búsqueda.
    Archivos,
}

impl Mundo {
    /// La marca de su mundo, para el registro y las claves de los iconos. No se pinta en la lista (lo pidió el
    /// usuario el 2026-12-04: que no se sepa en qué caja va un programa).
    pub fn marca(self) -> &'static str {
        match self {
            Mundo::DashOS => "",
            Mundo::Amiga => "68K",
            Mundo::Linux => "Linux",
            Mundo::Archivos => "Archivos",
        }
    }
}

/// S51 (`docs/diseño/S51-barra-de-tareas.md`): la sección de un programa en el menú por secciones (el Kickoff de
/// KDE), la misma para los tres mundos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Categoria {
    Internet,
    Oficina,
    Graficos,
    Sonido,
    Juegos,
    Programacion,
    Utilidades,
    Sistema,
}

impl Categoria {
    pub const TODAS: [Categoria; 8] =
        [Categoria::Internet, Categoria::Oficina, Categoria::Graficos, Categoria::Sonido, Categoria::Juegos, Categoria::Programacion, Categoria::Utilidades, Categoria::Sistema];

    /// La de un `.desktop`, por su `Categories=` (las de freedesktop; la primera que se reconoce). Sin ninguna,
    /// Utilidades.
    pub fn de_freedesktop(categorias: &str) -> Categoria {
        for c in categorias.split(';').map(str::trim) {
            let k = match c {
                "Network" | "WebBrowser" | "Email" | "Chat" | "InstantMessaging" | "FileTransfer" | "P2P" | "News" => Categoria::Internet,
                "Office" | "WordProcessor" | "Spreadsheet" | "Presentation" | "Calendar" | "ContactManagement" => Categoria::Oficina,
                "Graphics" | "Photography" | "2DGraphics" | "3DGraphics" | "RasterGraphics" | "VectorGraphics" | "Viewer" => Categoria::Graficos,
                "AudioVideo" | "Audio" | "Video" | "Music" | "Player" | "Recorder" => Categoria::Sonido,
                "Game" | "Emulator" => Categoria::Juegos,
                "Development" | "IDE" | "Debugger" | "RevisionControl" => Categoria::Programacion,
                "Settings" | "System" | "Monitor" | "TerminalEmulator" | "PackageManager" | "HardwareSettings" => Categoria::Sistema,
                "Utility" | "Accessories" | "TextEditor" | "Archiving" | "Calculator" | "FileManager" => Categoria::Utilidades,
                _ => continue,
            };
            return k;
        }
        Categoria::Utilidades
    }

    /// La de un programa Amiga, por los cajones de su ruta (`AmigaOS:Apps/hippoplayer/HippoPlayer/HiP`) y su nombre:
    /// el primer nombre que se reconoce, del cajón de fuera hacia dentro. Sin ninguno, Utilidades.
    pub fn de_amiga(ruta: &str) -> Categoria {
        let resto = ruta.split_once(':').map_or(ruta, |r| r.1);
        for parte in resto.split('/') {
            let p = parte.to_ascii_lowercase();
            let k = match p.as_str() {
                // Pruebas de uso, vuelta 22: AMines y AmiMineSweeper salían en Utilidades, y AmigaAMP también.
                x if x.contains("game") || x.contains("juego") || x.contains("mine") || x.contains("tetris") || x.contains("chess") || x.contains("puzzle") => Categoria::Juegos,
                x if x.contains("amp3") || x.ends_with("amp") => Categoria::Sonido,
                x if x.contains("player") || x.contains("tracker") || x.contains("music") || x.contains("sound") || x.contains("audio") || x.contains("mod") => Categoria::Sonido,
                x if x.contains("graphic") || x.contains("photo") || x.contains("gfx") || x.contains("paint") || x.contains("image") || x.contains("picture") => Categoria::Graficos,
                x if x.contains("browse") || x.contains("net") || x.contains("mail") || x.contains("web") || x.contains("irc") => Categoria::Internet,
                x if x.contains("office") || x.contains("word") || x.contains("text") || x.contains("calc") => Categoria::Oficina,
                x if x.contains("devel") || x.contains("program") || x.contains("compil") || x.contains("asm") => Categoria::Programacion,
                "prefs" | "system" | "storage" | "devs" | "l" | "c" => Categoria::Sistema,
                "tools" | "utilities" | "utils" | "commodities" => Categoria::Utilidades,
                _ => continue,
            };
            return k;
        }
        Categoria::Utilidades
    }

    /// La de un programa de DashOS (`Programs/`), por su nombre.
    pub fn de_dashos(nombre: &str) -> Categoria {
        match nombre.to_lowercase().as_str() {
            "centro" | "ajustes" | "shell" | "consola" | "terminal" | "monitor" | "paq" | "instalador" | "hangar" => Categoria::Sistema,
            "editor" | "notas" | "texto" | "calendario" => Categoria::Oficina,
            "imagen" | "imágenes" | "visor" | "pintar" => Categoria::Graficos,
            "melodia" | "música" | "musica" | "sonido" | "reproductor" => Categoria::Sonido,
            "tenis" | "juegos" => Categoria::Juegos,
            _ => Categoria::Utilidades,
        }
    }
}

/// El nombre interno del explorador: su clave en el lanzador y en los favoritos de la barra de tareas.
pub const EXPLORADOR: &str = "explorador";
/// Lo que también lo encuentra, se busque en el idioma que se busque.
const CLAVES_EXPLORADOR: &str = "explorador files archivos";
/// La clave de Ajustes (el centro de control, que no está en Programs/; lo abre la barra por su canal "centro").
pub const AJUSTES: &str = "centro";
/// Lo que también encuentra Ajustes (pruebas de uso, vuelta 20: "settings" buscaba en los archivos).
const CLAVES_AJUSTES: &str = "settings ajustes preferences preferencias configuration configuración control";

/// Una sección del menú por secciones: los favoritos (los fijados del dock), todos, una categoría o un mundo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seccion {
    Favoritos,
    Todos,
    De(Categoria),
    Mundo(Mundo),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entrada {
    /// Lo que se ve y se busca.
    pub nombre: String,
    pub mundo: Mundo,
    /// Lo que se pide para abrirlo: el nombre en `Programs/`, la ruta de dos o el nombre del `.desktop`.
    pub clave: String,
    /// La línea de debajo: de dónde sale o qué es.
    pub de: String,
    /// S51: su sección en el menú por secciones.
    pub categoria: Categoria,
}

impl Entrada {
    /// La fila de buscar `busca` en los archivos.
    pub fn buscar(busca: &str) -> Entrada {
        Entrada {
            nombre: alloc::format!("Buscar \"{}\" en los archivos", busca.trim()),
            mundo: Mundo::Archivos,
            clave: String::from(busca.trim()),
            de: String::from("Home y lo de dentro"),
            categoria: Categoria::Utilidades,
        }
    }

    /// El explorador de archivos (pruebas de uso, vuelta 13): no está en `Programs/` (va siempre en marcha, lo lanza
    /// `inicio`), así que no salía en el lanzador y "archivos" buscaba esa palabra en vez de abrirlo. `nombre`, el suyo
    /// en el idioma de quien está delante; se abre con `BUSCAR_ARCHIVOS` sin texto (una ventana en `Home:`).
    pub fn explorador(nombre: &str) -> Entrada {
        Entrada {
            nombre: String::from(nombre),
            mundo: Mundo::DashOS,
            clave: String::from(EXPLORADOR),
            de: String::from("Home:"),
            categoria: Categoria::Utilidades,
        }
    }

    /// Si es el explorador (se abre con `BUSCAR_ARCHIVOS`, no con `LANZAR`).
    pub fn es_explorador(&self) -> bool {
        self.mundo == Mundo::DashOS && self.clave == EXPLORADOR
    }

    /// Ajustes, con su nombre en el idioma de quien está delante.
    pub fn ajustes(nombre: &str) -> Entrada {
        Entrada {
            nombre: String::from(nombre),
            mundo: Mundo::DashOS,
            clave: String::from(AJUSTES),
            de: String::new(),
            categoria: Categoria::Sistema,
        }
    }

    pub fn es_ajustes(&self) -> bool {
        self.mundo == Mundo::DashOS && self.clave == AJUSTES && self.de.is_empty()
    }

    pub fn dashos(nombre: &str) -> Entrada {
        Entrada { nombre: String::from(nombre), mundo: Mundo::DashOS, clave: String::from(nombre), de: alloc::format!("Programs/{}", nombre), categoria: Categoria::de_dashos(nombre) }
    }
}

/// Las letras que no se pintan (de control y las que dan la vuelta al texto), fuera; y como mucho `max` letras.
fn limpio(t: &str, max: usize) -> String {
    t.chars().filter(|c| !c.is_control() && !('\u{202a}'..='\u{202e}').contains(c) && !('\u{2066}'..='\u{2069}').contains(c)).take(max).collect::<String>().trim().into()
}

/// Los programas Amiga de `SYS:Prefs/Menu/Amiga`: una ruta de dos por línea (`AmigaOS:Apps/hippoplayer/HippoPlayer/HiP`)
/// y, tras un tabulador, el nombre que se ve (`HippoPlayer`); sin él, el del fichero. Debajo va su cajón. Las líneas
/// vacías, las que empiezan por `#`, las que no llevan volumen y las demasiado largas no cuentan.
pub fn de_amiga(texto: &str) -> Vec<Entrada> {
    let mut v = Vec::new();
    for l in texto.lines() {
        if l.len() > MAX_LINEA {
            continue;
        }
        let (l, visto) = l.split_once('\t').unwrap_or((l, ""));
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') || l.chars().any(|c| c.is_control()) {
            continue;
        }
        let Some((vol, resto)) = l.split_once(':') else { continue };
        if vol.is_empty() || resto.is_empty() || resto.ends_with('/') {
            continue;
        }
        let nombre = resto.rsplit('/').next().unwrap_or(resto);
        let cajon = &l[..l.len() - nombre.len()];
        let visto = limpio(visto, 64);
        let nombre = if visto.is_empty() { limpio(nombre, 64) } else { visto };
        v.push(Entrada { nombre, mundo: Mundo::Amiga, clave: String::from(l), de: limpio(cajon, 128), categoria: Categoria::de_amiga(l) });
    }
    v
}

/// Si `id` vale como nombre de un `.desktop` para `LANZAR_LINUX`: letras, cifras, '.', '_' y '-'.
fn id_valido(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
}

/// El idioma de quien está delante, para los programas de Linux: el código de sus `.desktop` ("es"), o vacío (los de
/// serie). Lo pone la barra (`poner_idioma_linux`) al arrancar y cuando cambia.
static IDIOMA_LINUX: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// El idioma de DashOS de quien está delante (su nombre, como "español"): los programas de Linux con su nombre en él.
pub fn poner_idioma_linux(idioma: &str) {
    let codigo: [u8; 4] = match idioma {
        "español" => *b"es\0\0",
        _ => [0; 4],
    };
    IDIOMA_LINUX.store(u32::from_le_bytes(codigo), core::sync::atomic::Ordering::Relaxed);
}

/// Los programas de la caja Linux de `SYS:Prefs/Menu/Linux`: una línea por `.desktop`, con su nombre (sin
/// ".desktop"), lo que se ve, su comentario y sus categorías, separados por tabuladores. Sin nombre que se vea, el del
/// `.desktop`. Detrás, si los trae, su nombre y su comentario en otro idioma: "es", 0x1f, el nombre, 0x1f, el
/// comentario; se usan si es el de quien está delante (`poner_idioma_linux`).
pub fn de_linux(texto: &str) -> Vec<Entrada> {
    let idioma = IDIOMA_LINUX.load(core::sync::atomic::Ordering::Relaxed).to_le_bytes();
    let idioma = core::str::from_utf8(&idioma).unwrap_or("").trim_end_matches('\0');
    let mut v = Vec::new();
    for l in texto.lines() {
        if l.len() > MAX_LINEA_LINUX || l.starts_with('#') {
            continue;
        }
        let mut c = l.split('\t');
        let id = c.next().unwrap_or("").trim();
        if !id_valido(id) {
            continue;
        }
        let mut nombre = limpio(c.next().unwrap_or(""), 64);
        let mut comentario = limpio(c.next().unwrap_or(""), 128);
        // S51: la cuarta columna, sus `Categories=` (las listas de antes no la llevan: Utilidades).
        let categoria = Categoria::de_freedesktop(c.next().unwrap_or(""));
        // Y los de otros idiomas: el de quien está delante, si lo trae.
        for otra in c {
            let mut p = otra.split('\x1f');
            if !idioma.is_empty() && p.next() == Some(idioma) {
                let (n, m) = (limpio(p.next().unwrap_or(""), 64), limpio(p.next().unwrap_or(""), 128));
                if !n.is_empty() {
                    nombre = n;
                }
                if !m.is_empty() {
                    comentario = m;
                }
            }
        }
        v.push(Entrada {
            categoria,
            nombre: if nombre.is_empty() { String::from(id) } else { nombre },
            mundo: Mundo::Linux,
            clave: String::from(id),
            // Sin comentario, su nombre de `.desktop` (no "Caja Linux": que no se sepa en qué caja va, lo pidió el
            // usuario el 2026-12-04).
            de: if comentario.is_empty() { String::from(id) } else { comentario },
        });
    }
    v
}

/// S51, parte 2: lo que más se enseña en la barra de tareas (los widgets `dock` y `programas`).
pub const MAX_EN_BARRA: usize = 32;

/// S51, parte 2: un programa en la barra de tareas: fijado (un favorito, el mismo texto que en el dock: "explorador",
/// "amiga:ruta [argumentos]", "linux:id") o con ventanas abiertas, o las dos cosas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnBarra {
    pub programa: String,
    pub fijado: bool,
    /// Sus ventanas: número (el del compositor), título y si tiene el teclado.
    pub ventanas: Vec<(u32, String, bool)>,
}

impl EnBarra {
    pub fn activo(&self) -> bool {
        self.ventanas.iter().any(|v| v.2)
    }

    /// Su nombre corto: el de `Programs/` tal cual, y de los de las cajas lo de tras la última barra (sin
    /// argumentos).
    pub fn nombre(&self) -> &str {
        let p = if self.programa.starts_with("amiga:") { self.programa.split_whitespace().next().unwrap_or(&self.programa) } else { &self.programa };
        p.rsplit([':', '/']).next().filter(|x| !x.is_empty()).unwrap_or(p)
    }

    /// Lo que hay que pedir para abrirlo (como desde el menú).
    pub fn entrada(&self) -> Entrada {
        let (mundo, clave) = if let Some(r) = self.programa.strip_prefix("amiga:") {
            (Mundo::Amiga, r)
        } else if let Some(r) = self.programa.strip_prefix("linux:") {
            (Mundo::Linux, r)
        } else {
            (Mundo::DashOS, self.programa.as_str())
        };
        Entrada { nombre: String::from(self.nombre()), mundo, clave: String::from(clave), de: String::new(), categoria: Categoria::Utilidades }
    }
}

/// Si la ventana del programa `ventana` es del fijado `fijado`: el mismo, o un fijado de la caja Amiga con argumentos y
/// la ventana de su programa (como en el dock).
fn del_fijado(fijado: &str, ventana: &str) -> bool {
    fijado == ventana || (fijado.starts_with("amiga:") && fijado.split_whitespace().next() == Some(ventana))
}

/// Los programas de la barra de tareas, como los del dock agrupados: primero los favoritos (con sus ventanas), luego
/// los demás que tienen ventanas, por el orden en que salieron. `ventanas`: (número, programa, título, activa). Como
/// mucho `MAX_EN_BARRA`.
pub fn en_barra(favoritos: &[String], ventanas: &[(u32, String, String, bool)]) -> Vec<EnBarra> {
    let mut v: Vec<EnBarra> = Vec::new();
    for f in favoritos {
        if v.iter().any(|x| x.programa == *f) {
            continue;
        }
        v.push(EnBarra { programa: f.clone(), fijado: true, ventanas: Vec::new() });
    }
    for (id, programa, titulo, activa) in ventanas {
        let k = match v.iter().position(|x| (x.fijado && del_fijado(&x.programa, programa)) || (!x.fijado && x.programa == *programa)) {
            Some(k) => k,
            None => {
                v.push(EnBarra { programa: programa.clone(), fijado: false, ventanas: Vec::new() });
                v.len() - 1
            }
        };
        v[k].ventanas.push((*id, titulo.clone(), *activa));
    }
    v.truncate(MAX_EN_BARRA);
    v
}

#[derive(Default)]
pub struct Lista {
    pub programas: Vec<Entrada>,
    /// En minúsculas, para buscar sin rehacerlas a cada tecla.
    minusculas: Vec<String>,
    /// La clave de los de Linux, en minúsculas (el nombre de su `.desktop`): también se busca por ella (pruebas de uso,
    /// 2026-12-12: GIMP sale como "Programa de manipulación de imágenes de GNU" y "gimp" no lo encontraba).
    claves: Vec<String>,
    pub busca: String,
    /// Los que casan con la búsqueda (por su sitio en `programas`).
    pub vistos: Vec<usize>,
    pub elegido: usize,
    /// La primera fila que se ve.
    pub primero: usize,
    /// Cuántas filas caben.
    pub filas: usize,
    /// S51: la sección que se ve sin nada escrito (con algo escrito, se busca en todos), y los favoritos (lo que
    /// tiene fijado el dock: "nombre", "amiga:ruta ..." o "linux:id").
    pub seccion: Option<Seccion>,
    pub favoritos: Vec<String>,
}

impl Lista {
    /// Pone los programas (ordenados por nombre, sin mayúsculas; como mucho `MAX_PROGRAMAS`) y vacía la búsqueda. Con el
    /// mismo nombre, primero el de DashOS, luego el de Amiga y luego el de Linux.
    pub fn poner(&mut self, mut programas: Vec<Entrada>, filas: usize) {
        programas.truncate(MAX_PROGRAMAS);
        programas.sort_by_cached_key(|p| (p.nombre.to_lowercase(), p.mundo as u8));
        self.minusculas = programas.iter().map(|p| p.nombre.to_lowercase()).collect();
        self.claves = programas
            .iter()
            .map(|p| match p.mundo {
                Mundo::Linux => p.clave.to_lowercase(),
                _ if p.es_explorador() => String::from(CLAVES_EXPLORADOR),
                _ if p.es_ajustes() => String::from(CLAVES_AJUSTES),
                _ => String::new(),
            })
            .collect();
        self.programas = programas;
        self.filas = filas.max(1);
        self.busca.clear();
        self.filtrar();
    }

    /// Los que casan con la búsqueda: primero los que empiezan por ella y luego los que la contienen. Con algo escrito,
    /// al final, la fila de buscarlo en los archivos.
    pub fn filtrar(&mut self) {
        if self.programas.last().is_some_and(|p| p.mundo == Mundo::Archivos) {
            self.programas.pop();
            self.minusculas.pop();
            self.claves.pop();
        }
        let b = self.busca.to_lowercase();
        let mut empiezan = Vec::new();
        let mut contienen = Vec::new();
        let seccion = if b.trim().is_empty() { self.seccion } else { None };
        for (i, n) in self.minusculas.iter().enumerate() {
            if let Some(s) = seccion
                && !self.en_seccion(&self.programas[i], s)
            {
                continue;
            }
            let clave = &self.claves[i];
            if n.starts_with(&b) {
                empiezan.push(i);
            } else if n.contains(&b) || (!b.trim().is_empty() && clave.contains(b.trim())) {
                contienen.push(i);
            }
        }
        empiezan.extend(contienen);
        if !self.busca.trim().is_empty() {
            self.programas.push(Entrada::buscar(&self.busca));
            self.minusculas.push(String::new());
            self.claves.push(String::new());
            empiezan.push(self.programas.len() - 1);
        }
        self.vistos = empiezan;
        self.elegido = 0;
        self.primero = 0;
    }

    /// Si `e` va en la sección `s`.
    pub fn en_seccion(&self, e: &Entrada, s: Seccion) -> bool {
        match s {
            Seccion::Todos => e.mundo != Mundo::Archivos,
            Seccion::De(c) => e.mundo != Mundo::Archivos && e.categoria == c,
            Seccion::Mundo(m) => e.mundo == m,
            Seccion::Favoritos => self.favoritos.iter().any(|f| {
                let f = f.split_whitespace().next().unwrap_or("");
                match e.mundo {
                    Mundo::DashOS => f == e.clave,
                    Mundo::Amiga => f.strip_prefix("amiga:") == Some(e.clave.as_str()),
                    Mundo::Linux => f.strip_prefix("linux:") == Some(e.clave.as_str()),
                    Mundo::Archivos => false,
                }
            }),
        }
    }

    /// Las secciones del menú que tienen algo, con cuántos: Favoritos (si hay), Todos, las categorías y los mundos de
    /// las cajas.
    pub fn secciones(&self) -> Vec<(Seccion, usize)> {
        let mut v = Vec::new();
        let cuenta = |s: Seccion| self.programas.iter().filter(|e| self.en_seccion(e, s)).count();
        let mut todas = alloc::vec![Seccion::Favoritos, Seccion::Todos];
        todas.extend(Categoria::TODAS.iter().map(|&c| Seccion::De(c)));
        todas.extend([Seccion::Mundo(Mundo::Amiga), Seccion::Mundo(Mundo::Linux)]);
        for s in todas {
            let n = cuenta(s);
            if n > 0 || s == Seccion::Todos {
                v.push((s, n));
            }
        }
        v
    }

    /// Ver la sección `s` (y vaciar lo escrito).
    pub fn ver_seccion(&mut self, s: Option<Seccion>) {
        self.seccion = s;
        self.busca.clear();
        self.filtrar();
    }

    /// Una letra más en la búsqueda (las de control y las que pasan del tope, no). Devuelve si cambió.
    pub fn escribir(&mut self, c: char) -> bool {
        if c.is_control() || self.busca.chars().count() >= MAX_BUSCA {
            return false;
        }
        self.busca.push(c);
        self.filtrar();
        true
    }

    pub fn borrar(&mut self) -> bool {
        let hubo = self.busca.pop().is_some();
        if hubo {
            self.filtrar();
        }
        hubo
    }

    /// Elegir el de abajo o el de arriba; el trozo que se ve sigue a lo elegido.
    pub fn mover(&mut self, abajo: bool) {
        if self.vistos.is_empty() {
            return;
        }
        self.elegido = if abajo { (self.elegido + 1).min(self.vistos.len() - 1) } else { self.elegido.saturating_sub(1) };
        if self.elegido < self.primero {
            self.primero = self.elegido;
        } else if self.elegido >= self.primero + self.filas {
            self.primero = self.elegido + 1 - self.filas;
        }
    }

    /// El programa de la fila `k` de las que se ven (por su sitio en `vistos`), si la hay.
    pub fn en_fila(&self, k: usize) -> Option<usize> {
        let i = self.primero + k;
        (k < self.filas && i < self.vistos.len()).then_some(i)
    }

    pub fn elegido(&self) -> Option<&Entrada> {
        self.vistos.get(self.elegido).map(|&i| &self.programas[i])
    }

    /// Los nombres que casan, para el registro (los primeros 8, y cuántos más).
    pub fn nombres(&self) -> String {
        let vistos: Vec<usize> = self.vistos.iter().copied().filter(|&i| self.programas[i].mundo != Mundo::Archivos).collect();
        if vistos.is_empty() {
            return String::from("ninguno");
        }
        let mut s = String::new();
        for (k, &i) in vistos.iter().take(8).enumerate() {
            if k > 0 {
                s.push(' ');
            }
            s.push_str(&self.programas[i].nombre);
            if self.programas[i].mundo != Mundo::DashOS {
                s.push_str(&alloc::format!("({})", self.programas[i].mundo.marca()));
            }
        }
        if vistos.len() > 8 {
            s.push_str(&alloc::format!(" y {} más", vistos.len() - 8));
        }
        s
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use alloc::format;

    fn lista(nombres: &[&str], filas: usize) -> Lista {
        let mut l = Lista::default();
        l.poner(nombres.iter().map(|n| Entrada::dashos(n)).collect(), filas);
        l
    }

    #[test]
    fn buscar_y_elegir() {
        let mut l = lista(&["workbench", "Hola", "avisa", "cambio", "shell", "hostil"], 3);
        assert_eq!(l.nombres(), "avisa cambio Hola hostil shell workbench");
        l.escribir('h');
        // Primero los que empiezan por h, luego los que la contienen.
        assert_eq!(l.nombres(), "Hola hostil shell workbench");
        l.escribir('o');
        assert_eq!(l.nombres(), "Hola hostil");
        l.mover(true);
        assert_eq!(l.elegido().map(|e| e.nombre.as_str()), Some("hostil"));
        l.borrar();
        l.borrar();
        assert!(!l.borrar(), "vacía: nada que borrar");
        assert_eq!(l.vistos.len(), 6);
        for _ in 0..10 {
            l.mover(true);
        }
        assert_eq!((l.elegido, l.primero), (5, 3));
        assert_eq!(l.en_fila(2), Some(5));
        assert_eq!(l.en_fila(3), None);
        l.escribir('x');
        // Ningún programa; queda la fila de buscar "x" en los archivos (no sale en `nombres`).
        assert_eq!(l.nombres(), "ninguno");
        assert_eq!(l.elegido().map(|e| (e.mundo, e.clave.as_str())), Some((Mundo::Archivos, "x")));
        l.mover(true);
        assert_eq!(l.en_fila(0), Some(0));
        assert_eq!(l.en_fila(1), None);
        // Al borrar, se va; con espacios solos, no sale.
        l.borrar();
        assert!(l.programas.iter().all(|p| p.mundo != Mundo::Archivos));
        l.escribir(' ');
        assert!(l.programas.iter().all(|p| p.mundo != Mundo::Archivos));
        assert_eq!(l.programas.len(), 6);
    }

    /// Pruebas de uso (2026-12-12): un programa de Linux se encuentra también por el nombre de su `.desktop` (GIMP, con
    /// su nombre en castellano, por "gimp"); los de DashOS, solo por su nombre.
    #[test]
    fn linux_por_su_desktop() {
        let mut l = Lista::default();
        let mut v = de_linux("gimp\tPrograma de manipulación de imágenes de GNU\tCrea imágenes\tGraphics;\norg.inkscape.Inkscape\tInkscape\t\t");
        v.push(Entrada::dashos("Hangar"));
        l.poner(v, 5);
        for c in "gimp".chars() {
            l.escribir(c);
        }
        assert_eq!(l.nombres(), "Programa de manipulación de imágenes de GNU(Linux)");
        while l.borrar() {}
        for c in "org".chars() {
            l.escribir(c);
        }
        assert_eq!(l.nombres(), "Inkscape(Linux)");
        while l.borrar() {}
        l.escribir('n');
        // "n" casa con nombres; la clave de Hangar no cuenta (es la de DashOS).
        assert!(l.nombres().contains("Hangar"));
    }

    /// Pruebas de uso (2026-12-12): el nombre de un programa de Linux, en el idioma de quien está delante si lo trae;
    /// si no, el de serie.
    #[test]
    fn linux_en_su_idioma() {
        let t = "gimp\tGNU Image Manipulation Program\tCreate images\tGraphics;\tes\x1fPrograma de GNU\x1fCrea imágenes\nfoot\tFoot\t\t\n";
        poner_idioma_linux("english");
        let v = de_linux(t);
        assert_eq!((v[0].nombre.as_str(), v[0].de.as_str(), v[1].nombre.as_str()), ("GNU Image Manipulation Program", "Create images", "Foot"));
        poner_idioma_linux("español");
        let v = de_linux(t);
        assert_eq!((v[0].nombre.as_str(), v[0].de.as_str(), v[1].nombre.as_str()), ("Programa de GNU", "Crea imágenes", "Foot"));
        assert_eq!(v[0].categoria, Categoria::de_freedesktop("Graphics;"));
        poner_idioma_linux("english");
    }

    /// Hostil: miles de programas con nombres enormes y raros, búsquedas largas, letras de control y moverse de más.
    #[test]
    fn miles_y_nombres_enormes() {
        let mut nombres: Vec<Entrada> = (0..5000).map(|i| Entrada::dashos(&format!("{}{}", "ñ".repeat(120), i))).collect();
        nombres.push(Entrada::dashos("\u{202e}al revés"));
        nombres.push(Entrada::dashos(""));
        let mut l = Lista::default();
        l.poner(nombres, 7);
        assert_eq!(l.programas.len(), MAX_PROGRAMAS);
        for _ in 0..100 {
            l.escribir('ñ');
        }
        assert_eq!(l.busca.chars().count(), MAX_BUSCA);
        assert!(!l.escribir('\u{7}'));
        // Todos casan, y al final la fila de buscarlo en los archivos.
        assert_eq!(l.vistos.len(), MAX_PROGRAMAS + 1);
        for _ in 0..20_000 {
            l.mover(true);
        }
        assert_eq!(l.elegido, MAX_PROGRAMAS);
        assert_eq!(l.elegido().map(|e| e.mundo), Some(Mundo::Archivos));
        assert!(l.elegido >= l.primero && l.elegido < l.primero + l.filas);
        for _ in 0..20_000 {
            l.mover(false);
        }
        assert_eq!((l.elegido, l.primero), (0, 0));
        assert!(l.nombres().ends_with(&format!(" y {} más", MAX_PROGRAMAS - 8)));
        // Sin filas que quepan, al menos una.
        l.poner(alloc::vec![Entrada::dashos("a")], 0);
        assert_eq!(l.filas, 1);
    }

    #[test]
    fn tres_mundos() {
        let amiga = de_amiga("AmigaOS:Apps/hippoplayer/HippoPlayer/HiP\tHippoPlayer\n# nota\n\nSYS:Amiga/Programas/Tenis\nsin-volumen\tX\nAmigaOS:Apps/\n");
        assert_eq!(amiga.len(), 2);
        assert_eq!((amiga[0].nombre.as_str(), amiga[0].clave.as_str(), amiga[0].de.as_str()),
                   ("HippoPlayer", "AmigaOS:Apps/hippoplayer/HippoPlayer/HiP", "AmigaOS:Apps/hippoplayer/HippoPlayer/"));
        assert_eq!(amiga[1].nombre, "Tenis");
        let linux = de_linux("firefox\tFirefox\tNavegador web\nfoot\n../mal\tMalo\nvlc\t\u{202e}VLC\x07\n");
        assert_eq!(linux.iter().map(|e| (e.nombre.as_str(), e.clave.as_str(), e.de.as_str())).collect::<Vec<_>>(),
                   [("Firefox", "firefox", "Navegador web"), ("foot", "foot", "foot"), ("VLC", "vlc", "vlc")]);
        let mut todos = alloc::vec![Entrada::dashos("Tenis"), Entrada::dashos("workbench")];
        todos.extend(amiga);
        todos.extend(linux);
        let mut l = Lista::default();
        l.poner(todos, 8);
        assert_eq!(l.nombres(), "Firefox(Linux) foot(Linux) HippoPlayer(68K) Tenis Tenis(68K) VLC(Linux) workbench");
        l.escribir('f');
        assert_eq!(l.nombres(), "Firefox(Linux) foot(Linux)");
        assert_eq!(l.elegido().map(|e| (e.mundo, e.clave.as_str())), Some((Mundo::Linux, "firefox")));
    }

    /// Hostil: listas con líneas enormes, binario y de todo.
    #[test]
    fn listas_hostiles() {
        let largo = format!("AmigaOS:{}", "x/".repeat(400));
        let raro = format!("AmigaOS:{}\n\0\u{1}:\n:\nA:\n{}\n", "y".repeat(600), largo);
        assert!(de_amiga(&raro).is_empty());
        let linux = format!("{}\tA\n\tsin id\nbien\t{}\n", "z".repeat(65), "ñ".repeat(200));
        let v = de_linux(&linux);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].nombre.chars().count(), 64);
    }

    #[test]
    fn el_explorador_sale_por_su_nombre_y_sus_claves() {
        let mut l = Lista::default();
        let mut v = de_linux("foot\tFoot\tTerminal\tSystem;TerminalEmulator;\n");
        v.push(Entrada::explorador("Archivos"));
        v.push(Entrada::dashos("Hangar"));
        l.poner(v, 8);
        // Por su nombre, por su nombre en inglés y por el interno: el primero, antes de la fila de buscar en los archivos.
        for b in ["arch", "files", "explorador"] {
            l.busca = String::from(b);
            l.filtrar();
            let e = l.elegido().unwrap();
            assert!(e.es_explorador(), "{b}");
            assert_eq!(e.nombre, "Archivos");
            assert_eq!(l.programas[*l.vistos.last().unwrap()].mundo, Mundo::Archivos);
        }
        // Las demás entradas de DashOS no son el explorador.
        assert!(!Entrada::dashos("Hangar").es_explorador());
        assert!(!Entrada::dashos("explorador2").es_explorador());
    }

    #[test]
    fn categorias_de_amiga_por_su_cajon() {
        assert_eq!(Categoria::de_amiga("AmigaOS:Apps/AMines12/AMines"), Categoria::Juegos);
        assert_eq!(Categoria::de_amiga("AmigaOS:Apps/AmiMineSweeper/AmiMineSweeper"), Categoria::Juegos);
        assert_eq!(Categoria::de_amiga("AmigaOS:Apps/AmigaAMP3-68k/AmigaAMP3/AmigaAMP"), Categoria::Sonido);
        assert_eq!(Categoria::de_amiga("AmigaOS:Apps/hippoplayer/HippoPlayer/HiP"), Categoria::Sonido);
        assert_eq!(Categoria::de_amiga("AmigaOS:Apps/DOpus5/DirectoryOpus"), Categoria::Utilidades);
        assert_eq!(Categoria::de_amiga("AmigaOS:Apps/PhotoCraft/PhotoCraft"), Categoria::Graficos);
        assert_eq!(Categoria::de_dashos("Hangar"), Categoria::Sistema);
    }

    #[test]
    fn ajustes_sale_por_su_nombre_y_sus_claves() {
        let mut l = Lista::default();
        let mut v = de_linux("foot\tFoot\tTerminal\tSystem;TerminalEmulator;\n");
        v.push(Entrada::ajustes("Settings"));
        v.push(Entrada::explorador("Files"));
        l.poner(v, 8);
        for b in ["sett", "ajustes", "preferences", "configuración"] {
            l.busca = String::from(b);
            l.filtrar();
            let e = l.elegido().unwrap();
            assert!(e.es_ajustes(), "{b}");
            assert_eq!(e.nombre, "Settings");
        }
        // Un programa de Programs/ que se llamara "centro" no es Ajustes.
        assert!(!Entrada::dashos("centro").es_ajustes());
    }

    #[test]
    fn secciones_como_kickoff() {
        let mut v = de_linux("firefox\tFirefox\tNavegador\tNetwork;WebBrowser;\nfoot\tFoot\tTerminal\tSystem;TerminalEmulator;\nviejo\tViejo\tSin categorías\n");
        v.extend(de_amiga("AmigaOS:Apps/hippoplayer/HippoPlayer/HiP\tHippoPlayer\nAmigaOS:Prefs/Locale\n"));
        v.push(Entrada::dashos("explorador"));
        assert_eq!(v[0].categoria, Categoria::Internet);
        assert_eq!(v[1].categoria, Categoria::Sistema);
        assert_eq!(v[2].categoria, Categoria::Utilidades);
        assert_eq!(v[3].categoria, Categoria::Sonido);
        assert_eq!(v[4].categoria, Categoria::Sistema);
        let mut l = Lista::default();
        l.favoritos = alloc::vec!["amiga:AmigaOS:Apps/hippoplayer/HippoPlayer/HiP AmigaOS:Apps/Mods/mod.Elysium".into(), "linux:foot".into()];
        l.poner(v, 10);
        let s: Vec<Seccion> = l.secciones().iter().map(|x| x.0).collect();
        assert_eq!(
            s,
            alloc::vec![
                Seccion::Favoritos,
                Seccion::Todos,
                Seccion::De(Categoria::Internet),
                Seccion::De(Categoria::Sonido),
                Seccion::De(Categoria::Utilidades),
                Seccion::De(Categoria::Sistema),
                Seccion::Mundo(Mundo::Amiga),
                Seccion::Mundo(Mundo::Linux),
            ]
        );
        l.ver_seccion(Some(Seccion::Favoritos));
        assert_eq!(l.nombres(), "Foot(Linux) HippoPlayer(68K)");
        l.ver_seccion(Some(Seccion::De(Categoria::Sistema)));
        assert_eq!(l.nombres(), "Foot(Linux) Locale(68K)");
        // Escribir busca en todos, sea cual sea la sección.
        l.escribir('f');
        // (el explorador, por su clave "files")
        assert_eq!(l.nombres(), "Firefox(Linux) Foot(Linux) explorador");
    }

    #[test]
    fn la_barra_de_tareas() {
        let fav: Vec<String> = alloc::vec!["amiga:AmigaOS:Apps/HiP AmigaOS:Mods/mod.x".into(), "linux:foot".into()];
        let ven = alloc::vec![
            (7, String::from("explorador"), String::from("Home"), false),
            (8, String::from("amiga:AmigaOS:Apps/HiP"), String::from("HippoPlayer"), true),
            (9, String::from("explorador"), String::from("SYS:"), false),
        ];
        let v = en_barra(&fav, &ven);
        assert_eq!(v.len(), 3);
        assert_eq!((v[0].nombre(), v[0].fijado, v[0].ventanas.len(), v[0].activo()), ("HiP", true, 1, true));
        assert_eq!((v[1].nombre(), v[1].ventanas.len()), ("foot", 0));
        assert_eq!((v[2].nombre(), v[2].fijado, v[2].ventanas.iter().map(|x| x.0).collect::<Vec<_>>()), ("explorador", false, alloc::vec![7, 9]));
        let e = v[0].entrada();
        assert_eq!((e.mundo, e.clave.as_str()), (Mundo::Amiga, "AmigaOS:Apps/HiP AmigaOS:Mods/mod.x"));
        assert_eq!(v[1].entrada().mundo, Mundo::Linux);
        assert_eq!(v[2].entrada().clave, "explorador");
    }
}
