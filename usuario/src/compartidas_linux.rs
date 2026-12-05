//! La lista de las carpetas que se comparten con la caja Linux (todo es una caja, tarea 4; como en ChromeOS, decisión
//! del usuario del 2026-12-05): `Home:Prefs/Linux/compartidas`, un camino de `Home:` por línea ("Documentos",
//! "Proyectos/web"). La leen la caja (`ficheros_caja.rs`, para el invitado) y la cambian el explorador ("Compartir con
//! Linux") y Ajustes.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// La lista, en `Home:`.
pub const LISTA: &str = "Prefs/Linux/compartidas";
/// Su cajón, y el de encima.
pub const CAJON: &str = "Prefs/Linux";

/// Si un camino de la lista vale: sin ':' ni trozos vacíos, "." o "..".
pub fn camino_valido(camino: &str) -> bool {
    !camino.is_empty() && !camino.contains(':') && !camino.split('/').any(|t| t.is_empty() || t == "." || t == "..")
}

/// Las carpetas de la lista: (nombre en la raíz del montaje, camino en `Home:`). Los nombres son distintos: si dos
/// acaban igual, la segunda lleva " (2)", y así. Hasta 64.
pub fn leer(texto: &str) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    for l in texto.lines() {
        let camino = l.trim().trim_matches('/');
        if !camino_valido(camino) || v.len() >= 64 || v.iter().any(|(_, c)| c.to_lowercase() == camino.to_lowercase()) {
            continue;
        }
        let base = camino.rsplit('/').next().unwrap_or(camino);
        let mut nombre = base.to_string();
        let mut n = 2;
        while v.iter().any(|(m, _)| m.to_lowercase() == nombre.to_lowercase()) {
            nombre = alloc::format!("{base} ({n})");
            n += 1;
        }
        v.push((nombre, camino.to_string()));
    }
    v
}

/// Si `camino` está en la lista.
pub fn esta(texto: &str, camino: &str) -> bool {
    let camino = camino.trim_matches('/').to_lowercase();
    texto.lines().any(|l| l.trim().trim_matches('/').to_lowercase() == camino)
}

/// La lista con `camino` puesto (al final) o quitado.
pub fn con(texto: &str, camino: &str, compartir: bool) -> String {
    let camino = camino.trim_matches('/');
    let mut s = String::new();
    for l in texto.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if l.trim_matches('/').to_lowercase() != camino.to_lowercase() {
            s.push_str(l);
            s.push('\n');
        }
    }
    if compartir && camino_valido(camino) {
        s.push_str(camino);
        s.push('\n');
    }
    s
}
