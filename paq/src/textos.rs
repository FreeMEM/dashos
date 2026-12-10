//! Los textos de Paq para la persona (S53, fase 3): escritos en inglés, el idioma de serie, y en el de la persona con
//! el catálogo del Shell (`shell`; `locale/programas.txt` lo saca también de `paq/src`). Este crate no lo lee: la orden
//! `Paq` lo pone al arrancar (`ordenes::poner_idioma`) y aquí se comparte, sin copiarlo. El servicio `paq` no tiene
//! persona: lo que apunta en el registro sale en inglés. Las pruebas del PC, igual.

use alloc::string::String;
use core::fmt::Display;
use idioma::{Catalogo, Puesto};

static TEXTOS: Puesto = Puesto::nuevo();

/// Usa el catálogo que ya puso el Shell (el mismo, que no se libera nunca).
pub fn compartir(catalogo: &'static Catalogo) {
    TEXTOS.compartir(catalogo);
}

/// El texto número `numero` en el idioma de la persona, o el de siempre.
pub fn tr(numero: u32, de_siempre: &'static str) -> &'static str {
    TEXTOS.texto(numero, de_siempre)
}

/// Un texto con huecos (`{}`), en el idioma de la persona.
pub fn trf(numero: u32, de_siempre: &'static str, valores: &[&dyn Display]) -> String {
    TEXTOS.con(numero, de_siempre, valores)
}
