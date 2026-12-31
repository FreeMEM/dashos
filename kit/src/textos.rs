//! Los textos del kit, por catálogo (`LOCALE:Catalogs/<idioma>/kit.catalog`): el kit está escrito en castellano y, con
//! un catálogo puesto, dice lo suyo en el idioma del usuario. El kit no abre ficheros: los lee el `Lector` del programa
//! (`arrancar`, al empezar).
//!
//! Cada texto va como `tr(número, "texto de siempre")`. `tools/catalogo.py` los saca de ahí a `locale/kit.cd`.

use idioma::{Catalogo, Idiomas, Lector, Puesto};

/// El nombre de su catálogo y su versión, que sube cuando cambia lo que significa un número. `tools/catalogo.py` lo
/// lee de aquí.
pub const CATALOGO: (&str, u32) = ("kit", 1);
/// El idioma en que está escrito.
pub const IDIOMA: &str = idioma::IDIOMA_DE_SERIE;

static TEXTOS: Puesto = Puesto::nuevo();

/// Pone el catálogo del kit (o lo quita: castellano).
pub fn poner_catalogo(catalogo: Option<Catalogo>) {
    TEXTOS.poner(catalogo);
}

/// El texto número `numero` del kit en el idioma del usuario, o el de siempre.
pub fn tr(numero: u32, respaldo: &'static str) -> &'static str {
    TEXTOS.texto(numero, respaldo)
}

/// Cómo se ve un programa o una salida del servicio de sonido, en el idioma de quien está delante: los de serie del
/// sistema, traducidos; los demás, tal cual (pruebas de uso, vuelta 19: el panel decía "Caja Linux" y "Altavoces" con el
/// sistema en inglés).
pub fn nombre_de_sonido(nombre: &str) -> &str {
    match nombre {
        "caja-amiga" => tr(95, "Amiga box"),
        "caja-linux" => tr(96, "Linux box"),
        "sistema" => tr(98, "System sounds"),
        "Speakers" => tr(99, "Speakers"),
        "tono-a" => "Tone A",
        "tono-b" => "Tone B",
        "melodia" => "Melody",
        "paula-prueba" => "Paula",
        _ => nombre,
    }
}

/// Cómo se ve un programa del sistema, en el idioma de quien está delante (pruebas de uso, vuelta 21: el Monitor del
/// sistema decía "centro", "fondo" y "explorador"). Los que no son de serie, como en `nombre_de_sonido`.
pub fn nombre_de_programa(nombre: &str) -> &str {
    match nombre {
        "centro" => tr(100, "Settings"),
        "explorador" => tr(101, "Files"),
        "fondo" => tr(102, "Desktop wallpaper"),
        "wallpapers" => tr(103, "Wallpapers"),
        "barra" => tr(104, "Bar"),
        "panel" => tr(105, "Control center"),
        "selector" => tr(106, "File chooser"),
        "imagen" => tr(107, "Disk image"),
        "dock" => "Dock",
        "workbench" => "Workbench",
        _ => nombre_de_sonido(nombre),
    }
}

/// El separador decimal del idioma de quien está delante: "." en inglés, "," en castellano (pruebas de uso,
/// 2026-12-11: el monitor ponía "12,3 %" con el sistema en inglés).
pub fn decimal() -> &'static str {
    tr(97, ".")
}

/// Lo que hace un programa al arrancar: lee el idioma del usuario, pone el catálogo del kit y deja en `puesto` el del
/// programa (su nombre y su versión, como `CATALOGO`; escrito en castellano). Lo que no se pueda leer se queda como de
/// serie.
pub fn arrancar<L: Lector>(lector: &mut L, puesto: &Puesto, (programa, version): (&str, u32)) -> Idiomas {
    let idiomas = Idiomas::cargar(lector);
    poner_catalogo(idiomas.catalogo(lector, CATALOGO.0, CATALOGO.1, IDIOMA));
    idiomas.poner(lector, puesto, programa, version);
    idiomas
}
