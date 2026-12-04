//! S27: la lista del lanzador de la barra, sin dibujo: los programas, lo que se busca, los que casan (primero los que
//! empiezan así, luego los que lo contienen, sin distinguir mayúsculas), cuál está elegido y qué trozo se ve.
//!
//! S43 (`docs/diseño/S43-menu.md`; lo pidió el usuario): los programas de los tres mundos en la misma lista, cada uno
//! con el suyo (`Mundo`): los de DashOS de `Programas/`, los de Amiga de `SYS:Prefs/Menu/Amiga` (`de_amiga`) y los de
//! la caja Linux de `SYS:Prefs/Menu/Linux` (`de_linux`). Las dos listas las escribe `tools/disco_archivos.py`.
//!
//! Se prueba en el PC con `rustc --edition 2024 --test usuario/src/lanzador_lista.rs`.

#[cfg(test)]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

/// Lo más que se lista de `Programas/` (más, y el lanzador no los enseña: se dice en el registro).
pub const MAX_PROGRAMAS: usize = 1000;
/// Lo que se escribe en el buscador, como mucho (en letras).
pub const MAX_BUSCA: usize = 30;

/// Lo más largo de una línea de las listas de Amiga y de Linux que se tiene en cuenta (en bytes).
pub const MAX_LINEA: usize = 512;

/// De qué mundo es un programa: dónde se abre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mundo {
    /// `Programas/<nombre>`, por `sesiones` (`LANZAR`).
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entrada {
    /// Lo que se ve y se busca.
    pub nombre: String,
    pub mundo: Mundo,
    /// Lo que se pide para abrirlo: el nombre en `Programas/`, la ruta de dos o el nombre del `.desktop`.
    pub clave: String,
    /// La línea de debajo: de dónde sale o qué es.
    pub de: String,
}

impl Entrada {
    /// La fila de buscar `busca` en los archivos.
    pub fn buscar(busca: &str) -> Entrada {
        Entrada {
            nombre: alloc::format!("Buscar \"{}\" en los archivos", busca.trim()),
            mundo: Mundo::Archivos,
            clave: String::from(busca.trim()),
            de: String::from("Carpeta personal y lo de dentro"),
        }
    }

    pub fn dashos(nombre: &str) -> Entrada {
        Entrada { nombre: String::from(nombre), mundo: Mundo::DashOS, clave: String::from(nombre), de: alloc::format!("Programas/{}", nombre) }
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
        v.push(Entrada { nombre, mundo: Mundo::Amiga, clave: String::from(l), de: limpio(cajon, 128) });
    }
    v
}

/// Si `id` vale como nombre de un `.desktop` para `LANZAR_LINUX`: letras, cifras, '.', '_' y '-'.
fn id_valido(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
}

/// Los programas de la caja Linux de `SYS:Prefs/Menu/Linux`: una línea por `.desktop`, con su nombre (sin
/// ".desktop"), lo que se ve y su comentario, separados por tabuladores. Sin nombre que se vea, el del `.desktop`.
pub fn de_linux(texto: &str) -> Vec<Entrada> {
    let mut v = Vec::new();
    for l in texto.lines() {
        if l.len() > MAX_LINEA || l.starts_with('#') {
            continue;
        }
        let mut c = l.split('\t');
        let id = c.next().unwrap_or("").trim();
        if !id_valido(id) {
            continue;
        }
        let nombre = limpio(c.next().unwrap_or(""), 64);
        let comentario = limpio(c.next().unwrap_or(""), 128);
        v.push(Entrada {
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

#[derive(Default)]
pub struct Lista {
    pub programas: Vec<Entrada>,
    /// En minúsculas, para buscar sin rehacerlas a cada tecla.
    minusculas: Vec<String>,
    pub busca: String,
    /// Los que casan con la búsqueda (por su sitio en `programas`).
    pub vistos: Vec<usize>,
    pub elegido: usize,
    /// La primera fila que se ve.
    pub primero: usize,
    /// Cuántas filas caben.
    pub filas: usize,
}

impl Lista {
    /// Pone los programas (ordenados por nombre, sin mayúsculas; como mucho `MAX_PROGRAMAS`) y vacía la búsqueda. Con el
    /// mismo nombre, primero el de DashOS, luego el de Amiga y luego el de Linux.
    pub fn poner(&mut self, mut programas: Vec<Entrada>, filas: usize) {
        programas.truncate(MAX_PROGRAMAS);
        programas.sort_by_cached_key(|p| (p.nombre.to_lowercase(), p.mundo as u8));
        self.minusculas = programas.iter().map(|p| p.nombre.to_lowercase()).collect();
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
        }
        let b = self.busca.to_lowercase();
        let mut empiezan = Vec::new();
        let mut contienen = Vec::new();
        for (i, n) in self.minusculas.iter().enumerate() {
            if n.starts_with(&b) {
                empiezan.push(i);
            } else if n.contains(&b) {
                contienen.push(i);
            }
        }
        empiezan.extend(contienen);
        if !self.busca.trim().is_empty() {
            self.programas.push(Entrada::buscar(&self.busca));
            self.minusculas.push(String::new());
            empiezan.push(self.programas.len() - 1);
        }
        self.vistos = empiezan;
        self.elegido = 0;
        self.primero = 0;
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
}
