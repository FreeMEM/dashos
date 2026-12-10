//! Los textos del Shell y de las órdenes de `SYS:C` (S53, fase 3): escritos en inglés, el idioma de serie, y con un
//! catálogo puesto (`LOCALE:Catalogs/<idioma>/shell.catalog`), en el de la persona. Un solo catálogo para el crate
//! `shell` y el de las órdenes (`ordenes/src`): cada orden lo pone al arrancar (`ordenes::Orden::arrancar`).
//!
//! Cada texto va como `tr(número, "texto")` o, con huecos (`{}`), `trf(número, "texto", &[&valor])`.
//! `tools/catalogo.py` los saca de ahí a `locale/shell.cd`; el castellano, en `locale/español/shell.ct`.

use alloc::string::String;
use core::fmt::Display;
use idioma::{Catalogo, Puesto};

/// El nombre del catálogo y su versión, que sube cuando cambia lo que significa un número.
pub const CATALOGO: (&str, u32) = ("shell", 1);

static TEXTOS: Puesto = Puesto::nuevo();

/// Pone el catálogo (o lo quita: inglés).
pub fn poner(catalogo: Option<Catalogo>) {
    TEXTOS.poner(catalogo);
}

/// El catálogo puesto, si hay (para compartirlo con `paq::textos`).
pub fn catalogo() -> Option<&'static Catalogo> {
    TEXTOS.catalogo()
}

/// El texto número `numero` en el idioma de la persona, o el de siempre.
pub fn tr(numero: u32, de_siempre: &'static str) -> &'static str {
    TEXTOS.texto(numero, de_siempre)
}

/// Un texto con huecos, en el idioma de la persona.
pub fn trf(numero: u32, de_siempre: &'static str, valores: &[&dyn Display]) -> String {
    TEXTOS.con(numero, de_siempre, valores)
}
