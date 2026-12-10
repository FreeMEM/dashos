//! S53, fase 3: el catálogo de un programa del sistema en el idioma de quien está delante, por `sesiones`
//! (`CATALOGO_DELANTE`). Es para los que no leen `LOCALE:` ni el `ENV:` de la persona: `guardian` (la entrada y el
//! bloqueo), la barra y el dock. Cada uno lo incluye (`#[path = "../catalogo_delante.rs"]`) y lo pide al arrancar y
//! cuando puede haber cambiado quien está delante; si el idioma es el que ya tiene, `sesiones` no lee nada.
//!
//! Pide dos catálogos: el del kit (los textos comunes de la interfaz) y el del programa, cada uno en su `Puesto`. Sin
//! catálogo (el idioma de serie, o no hay), el texto de siempre, en inglés.

use alloc::string::String;
use dashos::protocolo::sesiones as s;
use kit::idioma::{Catalogo, Pedido, Puesto};

/// Lo que se pidió la última vez: el idioma de cada catálogo (vacío, aún nada).
#[derive(Default)]
pub struct Delante {
    pub idioma: String,
    pub idioma_kit: String,
}

impl Delante {
    /// Pone el catálogo del kit y el del programa (`catalogo`, en `puesto`) en el idioma de quien está delante. `va`: una
    /// dirección libre del programa donde proyectar el catálogo un momento. Si cambió el idioma del programa.
    pub fn poner(&mut self, sesiones: u32, va: usize, catalogo: (&str, u32), puesto: &Puesto) -> bool {
        if let Some(c) = pedir(sesiones, va, kit::textos::CATALOGO, &mut self.idioma_kit) {
            kit::textos::poner_catalogo(c);
        }
        match pedir(sesiones, va, catalogo, &mut self.idioma) {
            Some(c) => {
                puesto.poner(c);
                true
            }
            None => false,
        }
    }
}

impl Delante {
    /// Solo el catálogo del kit (un programa sin catálogo propio: el panel). Si cambió.
    pub fn poner_kit(&mut self, sesiones: u32, va: usize) -> bool {
        match pedir(sesiones, va, kit::textos::CATALOGO, &mut self.idioma_kit) {
            Some(c) => {
                kit::textos::poner_catalogo(c);
                true
            }
            None => false,
        }
    }
}

/// `Some(catálogo o ninguno)` si cambió el idioma (y lo deja en `idioma`); `None` si es el mismo o `sesiones` no contesta.
fn pedir(sesiones: u32, va: usize, (nombre, version): (&str, u32), idioma: &mut String) -> Option<Option<Catalogo>> {
    if nombre.len() > s::MAX_NOMBRE_CATALOGO || idioma.len() > s::MAX_IDIOMA_CATALOGO {
        return None;
    }
    let mut m = [0u8; s::LARGO_PEDIR_CATALOGO];
    m[0..4].copy_from_slice(&s::CATALOGO_DELANTE.to_le_bytes());
    m[4..8].copy_from_slice(&(nombre.len() as u32).to_le_bytes());
    m[8..8 + nombre.len()].copy_from_slice(nombre.as_bytes());
    let o = 8 + s::MAX_NOMBRE_CATALOGO;
    m[o..o + 4].copy_from_slice(&(idioma.len() as u32).to_le_bytes());
    m[o + 4..o + 4 + idioma.len()].copy_from_slice(idioma.as_bytes());
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; s::LARGO_CATALOGO_DELANTE];
    let mut ll = [0u32; 1];
    let (n, k, _) = if dashos::canal_escribir(sesiones, &m, &[suyo]) == 0 { dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 3_000_000) } else { (-1, 0, 0) };
    dashos::cerrar(lectura);
    let suelta = |k: usize| {
        if k == 1 {
            dashos::cerrar(ll[0]);
        }
    };
    if n != s::LARGO_CATALOGO_DELANTE as i64 {
        suelta(k);
        return None;
    }
    let palabra = |i: usize| u32::from_le_bytes(r[i..i + 4].try_into().unwrap());
    let estado = palabra(0) as i32;
    let largo = (palabra(8) as usize).min(s::MAX_IDIOMA_CATALOGO);
    let nuevo = core::str::from_utf8(&r[12..12 + largo]).unwrap_or("");
    if estado != 0 {
        suelta(k);
        return None;
    }
    *idioma = String::from(nuevo);
    let tam = palabra(4) as usize;
    if k != 1 || tam == 0 || tam > s::MAX_CATALOGO_DELANTE {
        suelta(k);
        return Some(None);
    }
    if dashos::memoria_proyectar(ll[0], va, false) != 0 {
        dashos::cerrar(ll[0]);
        return Some(None);
    }
    // SAFETY: recién proyectado aquí, de solo lectura, con al menos `tam` bytes (lo creó `sesiones` de ese tamaño); se
    // quita antes de soltar la llave.
    let bytes = unsafe { core::slice::from_raw_parts(va as *const u8, tam) };
    let c = Catalogo::leer(bytes, Pedido { programa: nombre, version }).ok();
    dashos::memoria_quitar(va);
    dashos::cerrar(ll[0]);
    Some(c)
}
