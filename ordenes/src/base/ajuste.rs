//! `Setting`: lee y pone un ajuste suelto (S36, regla 1; S27, apartado 7; `docs/bitacoras/ajustes-texto.md`).
//!
//! - `setting --list` (`-l`, o sin nada): los ajustes que conoce, con su valor y su fichero.
//! - `setting <nombre>`: su valor (el de `ENV:`, el que está en uso; si no está, el guardado de `ENVARC:`).
//! - `setting <nombre> <valor>`: lo pone en `ENV:` (se ve ya; se pierde al salir). Con `--save` (`-s`), también en
//!   `ENVARC:` (la capa del usuario, `Home:Prefs/Env-Archive`), para siempre. Un valor con espacios, entre comillas.
//!
//! Cada ajuste es una clave de un fichero de texto de `ENV:`/`ENVARC:` (el formato de `idioma::texto`): la orden, la
//! ventana de Ajustes y una persona con un editor escriben el mismo fichero, y solo cambia su línea. Además de los que
//! conoce, vale cualquier `fichero.clave` (`Setting Desktop/bar.seconds yes`), sin más comprobación que la del
//! formato.
//!
//! - El cursor (el de Ajustes > Apariencia, PR #166): `setting cursor amiga` (el rojo, el de serie), `theme` (con el
//!   color del tema) o el nombre de un tema Xcursor instalado (su cajón de `Home:Icons` o `SYS:Icons`, con `cursors`
//!   dentro): pone las claves `cursor` y `cursor-theme` de `Desktop/appearance` como las pone Ajustes. `setting
//!   cursor-size normal`, `large` o `huge`. Lo de serie (amiga, normal) quita su línea, como Ajustes.
//! - `setting --dms <settings.json>`: importa las barras de DankMaterialShell (`barConfigs`) a `ENV:Desktop/bar`
//!   (con `--save`, también a `ENVARC:`), sobre lo que hubiera, y dice lo que DashOS no tiene y se dejó fuera
//!   (`docs/bitacoras/dms-barra.md`). `SYS:Prefs/Presets/DMS/shiva.json` es la barra del escritorio del usuario.
//!
//! Lo que es de la máquina (la zona horaria) no se cambia sin la confirmación de un administrador: `Setting zone
//! Europe/Madrid` se la pide a `guardian` (la acción `set-zone` de una tanda, S56 paso 1a) y `sesiones` escribe
//! `SYS:Prefs/timezone`. Lo de seguridad (permisos, cuentas) no se cambia por aquí.
//!
//! Opciones al estilo GNU (S54): `-s`/`--save`, `-l`/`--list`, `--dms FILE` y `-h`/`--help`. Las palabras de antes
//! (`SAVE`, `LIST`, `DMS <fichero>`) siguen valiendo, para los guiones que las usan.

use alloc::string::String;
use alloc::vec::Vec;
use crate::{di, Orden};
use dashos::protocolo::archivos as a;
use kit::idioma::prefs::{self, Prefs};
use kit::idioma::texto::{self, Ajustes};
use kit::idioma::Pais;

// Las barras de DMS: el modelo y el importador, los mismos que usan la barra y el centro.
#[path = "../../../usuario/src/barra_config.rs"]
#[allow(dead_code)]
mod barra_config;

/// Lo que se comprueba de un valor.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Clase {
    /// Una lista de idiomas (`prefs::lista_de_idiomas`).
    Idiomas,
    /// Un país con su `LOCALE:Countries/<país>.country`.
    Pais,
    /// Uno de estos.
    Uno(&'static [&'static str]),
    /// Un color de acento del tema (su nombre en inglés, S53) o `wallpaper` (la paleta del fondo de escritorio).
    Acento,
    /// De la máquina, en ese fichero (una línea): se lee, no se pone.
    Maquina(&'static str),
    /// El cursor: `amiga`, `theme` o un tema Xcursor instalado (con la clave `cursor-theme`).
    Cursor,
    /// Uno de estos; el primero (el de serie) quita la línea, como Ajustes.
    SinLineaElPrimero(&'static [&'static str]),
}

struct Conocido {
    nombre: &'static str,
    /// El fichero, desde `ENV:` o `ENVARC:`.
    fichero: &'static str,
    clave: &'static str,
    explica: crate::opciones::Texto,
    clase: Clase,
}

const CONOCIDOS: &[Conocido] = &[
    Conocido { nombre: "language", fichero: "Sys/locale", clave: prefs::CLAVE_IDIOMAS, explica: crate::opciones::tr(164, "the languages, in order (english, español)"), clase: Clase::Idiomas },
    Conocido { nombre: "country", fichero: "Sys/locale", clave: prefs::CLAVE_PAIS, explica: crate::opciones::tr(165, "the country: dates, numbers and money"), clase: Clase::Pais },
    Conocido { nombre: "theme", fichero: "Desktop/appearance", clave: "mode", explica: crate::opciones::tr(166, "light or dark"), clase: Clase::Uno(&["light", "dark"]) },
    Conocido { nombre: "accent", fichero: "Desktop/appearance", clave: "accent", explica: crate::opciones::tr(167, "the color: violet, blue, green, orange, mono, sapphire, amber, eight-colors, terminal or wallpaper"), clase: Clase::Acento },
    // S10: dónde van los menús de los programas (`docs/bitacoras/menus.md`); lo aplica el centro en marcha.
    Conocido { nombre: "menus", fichero: "Desktop/menus", clave: "place", explica: crate::opciones::tr(168, "where menus go: window (in each window) or bar (at the top, like the Amiga)"), clase: Clase::Uno(&["window", "bar"]) },
    // El cursor de Ajustes > Apariencia (PR #166): las mismas claves y valores que escribe el centro de control.
    Conocido { nombre: "cursor", fichero: "Desktop/appearance", clave: "cursor", explica: crate::opciones::tr(435, "the pointer: amiga, theme (with the accent) or an installed Xcursor theme (in Icons/)"), clase: Clase::Cursor },
    Conocido { nombre: "cursor-size", fichero: "Desktop/appearance", clave: "cursor-size", explica: crate::opciones::tr(436, "the size of the pointer: normal, large or huge"), clase: Clase::SinLineaElPrimero(&TAMANOS_CURSOR) },
    Conocido { nombre: "zone", fichero: "", clave: "", explica: crate::opciones::tr(169, "the time zone (of the machine)"), clase: Clase::Maquina(crate::ZONA) },
];

/// Los estilos del cursor que no son un tema instalado, y los tamaños (`ID_ESTILOS_CURSOR` y `ID_TAMANOS_CURSOR` del
/// centro de control; el de serie, el primero).
const ESTILOS_CURSOR: [&str; 2] = ["amiga", "theme"];
const TAMANOS_CURSOR: [&str; 3] = ["normal", "large", "huge"];
/// El estilo de un tema instalado, y la clave con su nombre.
const INSTALADO: &str = "installed";
const CLAVE_TEMA_CURSOR: &str = "cursor-theme";
/// Lo más largo del nombre de un tema de cursores (`MAX_TEMA_CURSOR` del centro de control).
const MAX_TEMA_CURSOR: usize = 48;
/// Dónde están los temas de cursores, por orden (los mismos que mira el centro de control).
const CAJONES_ICONOS: [&str; 2] = ["Home:Icons", "SYS:Icons"];

/// Lo que lleva encima un `Desktop/appearance` nuevo (lo mismo que escribe el centro de control).
const CABECERA_TEMA: &str = "The theme (Settings > Appearance; the commands `Setting theme` and `Setting accent`). This file rules.\nmode: light or dark. accent: violet, blue, green, orange, mono, sapphire, amber, eight-colors, terminal or wallpaper (the palette of the desktop wallpaper).\nseed and schemes: the wallpaper colors, worked out by the control center; they can be deleted.\ncursor: amiga (no line), theme or installed (with cursor-theme, its drawer in Icons/). cursor-size: normal (no line), large or huge.";

/// Lo que lleva encima un `Desktop/menus` nuevo (lo mismo que escribe el centro de control).
const CABECERA_MENUS: &str = "Where the menus of the programs go (Settings > Desktop; the command `Setting menus`). This file rules.\nplace: window (a row in each window) or bar (those of the active program in the top bar, as on the Amiga).";

/// Lo más que se lee de un fichero de ajustes (más, no se toca).
const MAX: usize = texto::MAX_FICHERO;

/// El ajuste `nombre`: uno conocido, o `fichero.clave`. `Err` con el porqué.
fn buscar(nombre: &str) -> Result<(String, String, Option<&'static Conocido>), String> {
    if let Some(c) = CONOCIDOS.iter().find(|c| c.nombre.eq_ignore_ascii_case(nombre)) {
        return Ok((c.fichero.into(), c.clave.into(), Some(c)));
    }
    let Some((fichero, clave)) = nombre.rsplit_once('.') else {
        return Err(crate::trf(170, "{}: there is no setting with that name (setting --list shows them; or file.key)", &[&nombre]));
    };
    // El fichero, dentro de `ENV:`: sin volumen, sin subir y sin partes vacías.
    let parte_vale = |p: &str| !p.is_empty() && p != "." && p != ".." && !p.contains(':') && !p.chars().any(char::is_control);
    if !fichero.split('/').all(parte_vale) || !texto::clave_valida(clave) {
        return Err(crate::trf(171, "{}: not valid as file.key (the file, inside ENV:; the key, letters, digits, _ and -)", &[&nombre]));
    }
    Ok((fichero.into(), clave.into(), None))
}

/// El fichero `camino` entero (por sus capas): `Ok(None)` si no está.
pub(crate) fn leer(o: &mut Orden, camino: &str) -> Result<Option<Vec<u8>>, i32> {
    match o.s.leer_entero(camino, MAX) {
        Ok(b) => Ok(Some(b)),
        Err(a::NO_EXISTE) => Ok(None),
        Err(e) => Err(e),
    }
}

/// El valor de `clave` en `asignacion:fichero`, y lo que se dice si no se entiende. `Ok(None)`: no está.
fn valor_en(o: &mut Orden, asignacion: &str, fichero: &str, clave: &str) -> Result<Option<String>, String> {
    let camino = alloc::format!("{}:{}", asignacion, fichero);
    match leer(o, &camino) {
        Ok(None) => Ok(None),
        Ok(Some(b)) => match Ajustes::leer(&b) {
            Ok(x) => Ok(x.valor(clave).map(String::from)),
            Err(texto::Error::NoEsTexto) => Err(crate::trf(172, "{}: not text", &[&camino])),
            Err(texto::Error::Enorme) => Err(crate::trf(173, "{}: too big", &[&camino])),
        },
        Err(a::SIN_SITIO) => Err(crate::trf(173, "{}: too big", &[&camino])),
        Err(e) => Err(alloc::format!("{}: {}", camino, crate::texto_error(e))),
    }
}

/// La primera capa de una asignación (donde se escribe lo del usuario): `RAM:Env`, `Home:Prefs/Env-Archive`.
fn capa(o: &Orden, asignacion: &str) -> Option<String> {
    let l = o.s.tabla.buscar(asignacion.as_bytes())?;
    let primera = l.capas().next()?;
    core::str::from_utf8(primera).ok().map(String::from)
}

/// Escribe `bytes` en el fichero `fichero` de la primera capa de `asignacion`, creando los cajones que falten. El
/// camino escrito.
pub(crate) fn escribir(o: &mut Orden, asignacion: &str, fichero: &str, bytes: &[u8]) -> Result<String, String> {
    let base = capa(o, asignacion).ok_or_else(|| crate::trf(174, "{}: not in the name table", &[&asignacion]))?;
    let camino = alloc::format!("{}/{}", base, fichero);
    // Los cajones de delante.
    let partes: Vec<&str> = fichero.split('/').collect();
    let mut cajon = base.clone();
    for p in &partes[..partes.len() - 1] {
        cajon = alloc::format!("{}/{}", cajon, p);
        match o.s.mirar(&cajon) {
            Ok(d) if d.cajon() => {}
            Ok(_) => return Err(alloc::format!("{}: {}", cajon, crate::texto_error(a::NO_ES_CAJON))),
            Err(a::NO_EXISTE) => {
                let asa = o.s.crear(&cajon, a::CAJON).map_err(|e| alloc::format!("{}: {}", cajon, crate::texto_error(e)))?;
                o.s.cerrar(asa);
            }
            Err(e) => return Err(alloc::format!("{}: {}", cajon, crate::texto_error(e))),
        }
    }
    let (asa, _) = o.s.abrir_para_escribir(&camino, false).map_err(|e| alloc::format!("{}: {}", camino, crate::texto_error(e)))?;
    let r = o.s.escribir(asa, 0, bytes);
    let cerrado = o.s.cerrar(asa);
    r.map_err(|e| alloc::format!("{}: {}", camino, crate::texto_error(e)))?;
    if cerrado != a::BIEN {
        return Err(alloc::format!("{}: {}", camino, crate::texto_error(cerrado)));
    }
    Ok(camino)
}

/// Comprueba `valor` para el ajuste conocido `c`; devuelve el valor tal como se guarda.
fn comprobar(o: &mut Orden, c: &Conocido, valor: &str) -> Result<String, String> {
    match c.clase {
        Clase::Idiomas => {
            let v = prefs::lista_de_idiomas(valor).map_err(|x| crate::trf(175, "{} is not a valid language (or there are more than {})", &[&alloc::format!("{:?}", x), &prefs::MAX_IDIOMAS]))?;
            // Uno que no tiene sus textos en `LOCALE:Languages` se pone igual (los catálogos de cada programa pueden
            // estar), pero se avisa.
            for i in v.iter().filter(|i| !i.eq_ignore_ascii_case(kit::idioma::IDIOMA_DE_SERIE)) {
                if o.s.mirar(&alloc::format!("LOCALE:Languages/{}.language", i)).is_err() {
                    di!(o, "{}\n", crate::trf(176, "Warning: there is no LOCALE:Languages/{}.language: days and months will use the next language", &[&i]));
                }
            }
            Ok(v.join(", "))
        }
        Clase::Pais => {
            let p = valor.trim();
            if p.is_empty() || !kit::idioma::letras::nombre_valido(p) {
                return Err(crate::trf(177, "{} is not a valid country", &[&alloc::format!("{:?}", p)]));
            }
            let hay = [String::from(p), p.to_lowercase()].iter().any(|n| o.s.mirar(&alloc::format!("LOCALE:Countries/{}.country", n)).is_ok());
            if !hay {
                return Err(crate::trf(178, "{}: there is no LOCALE:Countries/{}.country (List LOCALE:Countries shows the ones there are)", &[&p, &p]));
            }
            Ok(p.into())
        }
        Clase::Uno(validos) => {
            let v = valor.trim();
            validos.iter().find(|x| x.eq_ignore_ascii_case(v)).map(|x| String::from(*x)).ok_or_else(|| crate::trf(179, "{} is not valid: {}", &[&alloc::format!("{:?}", v), &validos.join(", ")]))
        }
        Clase::Acento => {
            // Los nombres de `Desktop/appearance` (S53), los mismos que escribe el centro de control.
            const ACENTOS: [&str; 10] = ["violet", "blue", "green", "orange", "mono", "sapphire", "amber", "eight-colors", "terminal", "wallpaper"];
            let v = valor.trim();
            ACENTOS
                .iter()
                .find(|x| x.eq_ignore_ascii_case(v))
                .map(|x| String::from(*x))
                .ok_or_else(|| crate::trf(179, "{} is not valid: {}", &[&alloc::format!("{:?}", v), &ACENTOS.join(", ")]))
        }
        Clase::SinLineaElPrimero(validos) => comprobar(o, &Conocido { clase: Clase::Uno(validos), ..*c }, valor),
        Clase::Cursor => {
            let v = valor.trim();
            if let Some(x) = ESTILOS_CURSOR.iter().find(|x| x.eq_ignore_ascii_case(v)) {
                return Ok(String::from(*x));
            }
            let instalados = temas_cursores(o);
            if v.eq_ignore_ascii_case(INSTALADO) {
                return Err(crate::trf(437, "installed goes with the name of the theme: setting cursor <theme> (installed: {})", &[&lista_o_ninguno(&instalados)]));
            }
            instalados.iter().find(|t| t.eq_ignore_ascii_case(v)).cloned().ok_or_else(|| {
                crate::trf(438, "{} is not valid: amiga, theme or an installed cursor theme (installed: {})", &[&alloc::format!("{:?}", v), &lista_o_ninguno(&instalados)])
            })
        }
        Clase::Maquina(_) => Err(String::new()),
    }
}

/// `a, b` o "none".
fn lista_o_ninguno(v: &[String]) -> String {
    if v.is_empty() { String::from(crate::tr(217, "(none)")) } else { v.join(", ") }
}

/// Los temas de cursores instalados, como los ve Ajustes > Apariencia: los cajones de `Home:Icons` y `SYS:Icons` con
/// un cajón `cursors` dentro, sin repetir y por orden.
fn temas_cursores(o: &mut Orden) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for cajon in CAJONES_ICONOS {
        let Ok(entradas) = o.s.listar(cajon) else { continue };
        for e in entradas.into_iter().take(64) {
            if !e.datos.cajon() || !nombre_de_tema(&e.nombre) || v.iter().any(|x| x.eq_ignore_ascii_case(&e.nombre)) {
                continue;
            }
            if o.s.mirar(&alloc::format!("{}/{}/cursors", cajon, e.nombre)).is_ok_and(|d| d.cajon()) {
                v.push(e.nombre);
            }
        }
    }
    v.sort_by_key(|x| x.to_lowercase());
    v
}

/// Lo que vale como nombre de un tema de cursores (lo mismo que mira el centro de control: un nombre de cajón, sin
/// subir, sin `|` y no muy largo).
fn nombre_de_tema(n: &str) -> bool {
    !n.is_empty() && n.len() <= MAX_TEMA_CURSOR && n != "." && n != ".." && !n.starts_with('.') && !n.contains(['/', '\\', ':', '\0', '|'])
}

/// Las claves que cambia el valor `valor` (ya comprobado) del ajuste conocido `c`: `Some`, se pone; `None`, se quita.
fn cambios(c: &Conocido, valor: &str) -> Vec<(&'static str, Option<String>)> {
    match c.clase {
        Clase::Cursor if valor == ESTILOS_CURSOR[0] => alloc::vec![(c.clave, None), (CLAVE_TEMA_CURSOR, None)],
        Clase::Cursor if valor == ESTILOS_CURSOR[1] => alloc::vec![(c.clave, Some(String::from(valor))), (CLAVE_TEMA_CURSOR, None)],
        Clase::Cursor => alloc::vec![(c.clave, Some(String::from(INSTALADO))), (CLAVE_TEMA_CURSOR, Some(String::from(valor)))],
        Clase::SinLineaElPrimero(v) if valor == v[0] => alloc::vec![(c.clave, None)],
        _ => alloc::vec![(c.clave, Some(String::from(valor)))],
    }
}

/// El valor del ajuste conocido `c` como lo escribe una persona: el de su clave o, para el cursor instalado, el nombre
/// de su tema (`Adwaita`). `Ok(None)`: no está.
fn valor_conocido(o: &mut Orden, asignacion: &str, c: &Conocido) -> Result<Option<String>, String> {
    let v = valor_en(o, asignacion, c.fichero, c.clave)?;
    if c.clase == Clase::Cursor && v.as_deref() == Some(INSTALADO) {
        return Ok(valor_en(o, asignacion, c.fichero, CLAVE_TEMA_CURSOR)?.or(v));
    }
    Ok(v)
}

/// El IFF del Amiga que va con `Sys/locale` (S36: el texto manda y el `.prefs` se genera de él): los idiomas y el
/// país del texto, los datos del país de su `.country` y la diferencia con Greenwich de la zona del sistema (el Amiga
/// no sabe de cambio de hora: la de ahora).
fn locale_prefs(o: &mut Orden, texto: &[u8]) -> Option<Vec<u8>> {
    let mut p = Prefs::de_texto(texto).ok().flatten()?;
    if !p.pais.is_empty() {
        for n in [p.pais.clone(), p.pais.to_lowercase()] {
            if let Ok(b) = o.s.leer_entero(&alloc::format!("LOCALE:Countries/{}.country", n), 4096) {
                p.datos = Pais::leer(&b);
                break;
            }
        }
    }
    let ahora = dashos::hora_ns() / 1_000_000_000;
    p.gmt = o.s.zona().map_or(0, |z| -(dashos::zona::desfase_s(z, ahora) / 60) as i32);
    Some(p.escribir())
}

fn listar(o: &mut Orden) {
    di!(o, "{}\n", crate::tr(180, "Settings (setting <name> <value> puts it in ENV:; with --save, also in ENVARC:):"));
    for c in CONOCIDOS {
        let (valor, donde) = match c.clase {
            Clase::Maquina(camino) => (o.s.leer_entero(camino, 256).ok().and_then(|b| String::from_utf8(b).ok()).map(|t| String::from(t.lines().next().unwrap_or("").trim())), String::from(camino)),
            _ => {
                let v = valor_conocido(o, "ENV", c).ok().flatten();
                (v, alloc::format!("ENV:{} {}", c.fichero, c.clave))
            }
        };
        let valor = valor.filter(|v| !v.is_empty()).unwrap_or_else(|| String::from(crate::tr(181, "(default)")));
        di!(o, "  {:<11} {:<20} {} ({})\n", c.nombre, valor, crate::traducir(c.explica), donde);
    }
    di!(o, "{}\n", crate::tr(182, "And any other one as file.key, with the file inside ENV: (Desktop/bar.seconds)."));
}

/// S54: lo que sabe `Setting` de sí misma, para `--help`.
pub const TABLA: crate::opciones::Tabla = shell::ordenes::AJUSTE;

/// S56, paso 1a: pone la zona horaria de la máquina con la confirmación de un administrador (la acción `set-zone`).
fn poner_zona(o: &mut Orden, valor: &str) -> u64 {
    let Some(z) = dashos::zona::buscar(valor) else {
        o.error(format_args!("{}", crate::trf(333, "zone: {} is not a time zone DashOS knows (Setting zone shows the one in use). Nothing was changed", &[&valor])));
        return o.fin(shell::RC_FALLO);
    };
    di!(o, "{}\n", crate::trf(334, "Asking an administrator to confirm the time zone {} ...", &[&z.nombre]));
    match crate::base::administrar::pedir_tanda(alloc::format!("set-zone {}\n", z.nombre).as_bytes()) {
        Some(r) if r.estado == 0 && r.de_cada[0].0 == 0 => {
            di!(o, "{}\n", crate::trf(335, "zone: {} ({})", &[&z.nombre, &crate::ZONA]));
            o.fin(shell::RC_BIEN)
        }
        Some(r) => {
            let e = if r.estado != 0 { r.estado } else { r.de_cada[0].0 };
            o.error(format_args!("{}", crate::trf(336, "zone: not changed ({})", &[&e])));
            o.fin(shell::RC_FALLO)
        }
        None => {
            o.error(format_args!("{}", crate::tr(337, "zone: sesiones is not answering. Nothing was changed")));
            o.fin(shell::RC_FALLO)
        }
    }
}

pub fn principal(o: &mut Orden) -> u64 {
    let l = o.opciones(&TABLA);
    // Las palabras de antes (como en AmigaDOS: SAVE, LIST, DMS <fichero>), donde vayan, para los guiones que las usan;
    // lo demás, el nombre y el valor.
    let (mut guardar, mut lista, mut dms) = (l.si("save"), l.si("list"), l.valor("dms").map(String::from));
    let mut sueltos: Vec<String> = Vec::new();
    let mut i = 0;
    while i < l.args.len() {
        let a = &l.args[i];
        if a.eq_ignore_ascii_case("SAVE") {
            guardar = true;
        } else if a.eq_ignore_ascii_case("LIST") {
            lista = true;
        } else if a.eq_ignore_ascii_case("DMS") && i + 1 < l.args.len() {
            dms = Some(l.args[i + 1].clone());
            i += 1;
        } else {
            sueltos.push(a.clone());
        }
        i += 1;
    }
    if sueltos.len() > 2 {
        o.mal_uso(&TABLA, format_args!("{}", crate::trf(338, "too many words: {} (a value with spaces goes in quotes)", &[&sueltos[2]])));
    }
    let nombre = sueltos.first().cloned();
    let valor = sueltos.get(1).cloned();
    if let Some(desde) = dms {
        return importar_dms(o, &desde, guardar);
    }
    let Some(nombre) = nombre.filter(|_| !lista) else {
        listar(o);
        return o.fin(shell::RC_BIEN);
    };
    let (fichero, clave, conocido) = match buscar(&nombre) {
        Ok(x) => x,
        Err(porque) => {
            o.error(format_args!("{}", porque));
            return o.fin(shell::RC_FALLO);
        }
    };
    // De la máquina: se lee de su fichero; ponerlo pide `guardian`.
    if let Some(Conocido { clase: Clase::Maquina(camino), .. }) = conocido {
        if let Some(v) = &valor {
            return poner_zona(o, v.trim());
        }
        return match o.s.leer_entero(camino, 256) {
            Ok(b) => {
                let t = String::from_utf8_lossy(&b).into_owned();
                di!(o, "{}: {} ({})\n", nombre, t.lines().next().unwrap_or("").trim(), camino);
                o.fin(shell::RC_BIEN)
            }
            Err(e) => {
                o.error_de(e, camino);
                o.fin(shell::RC_AVISO)
            }
        };
    }
    let Some(valor) = valor else {
        // Leer: el de `ENV:` y, si no está, el guardado.
        for asignacion in ["ENV", "ENVARC"] {
            let leido = match conocido {
                Some(c) => valor_conocido(o, asignacion, c),
                None => valor_en(o, asignacion, &fichero, &clave),
            };
            match leido {
                Ok(Some(v)) => {
                    di!(o, "{}: {} ({}:{} {})\n", nombre, v, asignacion, fichero, clave);
                    return o.fin(shell::RC_BIEN);
                }
                Ok(None) => {}
                Err(porque) => {
                    o.error(format_args!("{}", crate::trf(184, "{}; using the default", &[&porque])));
                    return o.fin(shell::RC_AVISO);
                }
            }
        }
        di!(o, "{}\n", crate::trf(185, "{}: (default; not in ENV:{} or ENVARC:{})", &[&nombre, &fichero, &fichero]));
        return o.fin(shell::RC_BIEN);
    };
    let valor = match conocido {
        Some(c) => match comprobar(o, c, &valor) {
            Ok(v) => v,
            Err(porque) => {
                o.error(format_args!("{}", crate::trf(186, "{}: {}. Nothing was changed", &[&nombre, &porque])));
                return o.fin(shell::RC_FALLO);
            }
        },
        None => valor.trim().into(),
    };
    let claves: Vec<(&str, Option<String>)> = match conocido {
        Some(c) => cambios(c, &valor),
        None => alloc::vec![(clave.as_str(), Some(valor.clone()))],
    };
    // Primero se prepara todo (en `ENV:` y, con GUARDAR, en `ENVARC:`); si algo no vale, no se escribe nada.
    let mut por_escribir: Vec<(&str, Vec<u8>)> = Vec::new();
    for asignacion in if guardar { &["ENV", "ENVARC"][..] } else { &["ENV"][..] } {
        // Sobre lo que hay en esa asignación (en `ENV:`, la copia de cuando entró; en `ENVARC:`, la capa que se ve):
        // así sus comentarios y lo demás se quedan.
        let camino = alloc::format!("{}:{}", asignacion, fichero);
        let antes = match leer(o, &camino) {
            Ok(b) => b,
            Err(a::SIN_SITIO) => {
                o.error(format_args!("{}", crate::trf(187, "{} is too big: left untouched (fix it by hand or delete it). Nothing was changed", &[&camino])));
                return o.fin(shell::RC_FALLO);
            }
            Err(e) => {
                o.error(format_args!("{}", crate::trf(186, "{}: {}. Nothing was changed", &[&camino, &(crate::texto_error(e))])));
                return o.fin(shell::RC_FALLO);
            }
        };
        let mut x = match antes.as_deref().map(Ajustes::leer) {
            None => {
                let mut x = Ajustes::nuevo();
                if fichero == "Sys/locale" {
                    x.comentar(prefs::CABECERA_TEXTO);
                } else if fichero == "Desktop/appearance" {
                    x.comentar(CABECERA_TEMA);
                } else if fichero == "Desktop/menus" {
                    x.comentar(CABECERA_MENUS);
                }
                x
            }
            Some(Ok(x)) => x,
            // Uno roto no se pisa: lo escribió alguien, y no se sabe qué quería.
            Some(Err(e)) => {
                let porque = if e == texto::Error::NoEsTexto { crate::tr(188, "is not text") } else { crate::tr(189, "is too big") };
                o.error(format_args!("{}", crate::trf(190, "{} {}: left untouched (fix it by hand or delete it). Nothing was changed", &[&camino, &porque])));
                return o.fin(shell::RC_FALLO);
            }
        };
        if let Err(e) = claves.iter().try_for_each(|(k, v)| match v {
            Some(v) => x.poner(k, v),
            None => {
                x.quitar(k);
                Ok(())
            }
        }) {
            let porque = match e {
                texto::MalValor::Clave => crate::tr(191, "the key is not valid"),
                texto::MalValor::Valor => crate::tr(192, "the value has line breaks or other control bytes, or is too long"),
                texto::MalValor::Enorme => crate::tr(193, "the file would get too big"),
            };
            o.error(format_args!("{}", crate::trf(186, "{}: {}. Nothing was changed", &[&nombre, &porque])));
            return o.fin(shell::RC_FALLO);
        }
        por_escribir.push((asignacion, x.texto().into_bytes()));
    }
    let mut escritos = Vec::new();
    for (asignacion, bytes) in &por_escribir {
        match escribir(o, asignacion, &fichero, bytes) {
            Ok(c) => escritos.push(c),
            Err(porque) => {
                o.error(format_args!("{}", porque));
                return o.fin(shell::RC_FALLO);
            }
        }
        // El idioma y el país: el IFF del Amiga, generado del texto, al lado.
        if fichero == "Sys/locale"
            && let Some(iff) = locale_prefs(o, bytes)
            && let Err(porque) = escribir(o, asignacion, "Sys/locale.prefs", &iff)
        {
            o.error(format_args!("{}", crate::trf(194, "{} (the text was written)", &[&porque])));
        }
    }
    // El idioma guardado: que `sesiones` lo mire otra vez, y la barra, el dock y los demás cambien ya.
    if fichero == "Sys/locale" && guardar {
        avisar_idioma();
    }
    di!(o, "{}\n", crate::trf(195, "{}: {} (in {})", &[&nombre, &valor, &escritos.join(crate::tr(134, " and "))]));
    o.fin(shell::RC_BIEN)
}

/// Dice a `sesiones` que cambió un `Sys/locale` (`IDIOMA_CAMBIADO`). Si no contesta, nada: lo verá en un rato.
fn avisar_idioma() {
    let (lectura, suyo) = dashos::canal_crear();
    if dashos::canal_pedir(crate::SESIONES, &dashos::protocolo::sesiones::IDIOMA_CAMBIADO.to_le_bytes(), &[suyo]) == 0 {
        let mut r = [0u8; 4];
        dashos::canal_leer_plazo(lectura, &mut r, &mut [], 1_000_000);
    } else {
        dashos::cerrar(suyo);
    }
    dashos::cerrar(lectura);
}

/// `setting --dms <settings.json> [--save]`: las barras de DMS a `ENV:Desktop/bar` (y a `ENVARC:`), sobre lo que hubiera
/// (sus comentarios se quedan). Si algo no vale, no se escribe nada.
fn importar_dms(o: &mut Orden, desde: &str, guardar: bool) -> u64 {
    let bytes = match o.s.leer_entero(desde, 4 << 20) {
        Ok(b) => b,
        Err(e) => {
            o.error_de(e, desde);
            return o.fin(shell::RC_FALLO);
        }
    };
    let (cfg, dice) = match barra_config::importar_dms(&bytes) {
        Ok(x) => x,
        Err(porque) => {
            o.error(format_args!("{}", crate::trf(186, "{}: {}. Nothing was changed", &[&desde, &porque])));
            return o.fin(shell::RC_FALLO);
        }
    };
    let fichero = barra_config::FICHERO;
    let mut por_escribir: Vec<(&str, Vec<u8>)> = Vec::new();
    for asignacion in if guardar { &["ENV", "ENVARC"][..] } else { &["ENV"][..] } {
        let camino = alloc::format!("{}:{}", asignacion, fichero);
        let antes = match leer(o, &camino) {
            Ok(b) => b.filter(|b| Ajustes::leer(b).is_ok()),
            Err(e) => {
                o.error(format_args!("{}", crate::trf(186, "{}: {}. Nothing was changed", &[&camino, &(crate::texto_error(e))])));
                return o.fin(shell::RC_FALLO);
            }
        };
        match cfg.escribir(antes.as_deref()) {
            Ok(b) => por_escribir.push((asignacion, b)),
            Err(porque) => {
                o.error(format_args!("{}", crate::trf(186, "{}: {}. Nothing was changed", &[&camino, &porque])));
                return o.fin(shell::RC_FALLO);
            }
        }
    }
    let mut escritos = Vec::new();
    for (asignacion, bytes) in &por_escribir {
        match escribir(o, asignacion, fichero, bytes) {
            Ok(c) => escritos.push(c),
            Err(porque) => {
                o.error(format_args!("{}", porque));
                return o.fin(shell::RC_FALLO);
            }
        }
    }
    // El color (DMS dinámico con scheme-monochrome: el monocromo), en `Desktop/appearance`, solo su clave.
    let mut dice = dice;
    if let Some((acento, que)) = barra_config::acento_dms(&bytes) {
        dice.push(que);
        if !acento.is_empty() {
            for asignacion in if guardar { &["ENV", "ENVARC"][..] } else { &["ENV"][..] } {
                let camino = alloc::format!("{}:Desktop/appearance", asignacion);
                let mut x = match leer(o, &camino) {
                    Ok(Some(b)) => match Ajustes::leer(&b) {
                        Ok(x) => x,
                        Err(_) => {
                            dice.push(crate::trf(196, "{} cannot be read: the color is left as it is", &[&camino]));
                            continue;
                        }
                    },
                    Ok(None) => {
                        let mut x = Ajustes::nuevo();
                        x.comentar(CABECERA_TEMA);
                        x
                    }
                    Err(e) => {
                        dice.push(crate::trf(197, "{}: {}: the color is left as it is", &[&camino, &(crate::texto_error(e))]));
                        continue;
                    }
                };
                if x.poner("accent", acento).is_ok()
                    && let Err(porque) = escribir(o, asignacion, "Desktop/appearance", x.texto().as_bytes())
                {
                    dice.push(porque);
                }
            }
        }
    }
    let barras: Vec<String> = cfg.barras.iter().map(|b| alloc::format!("{} ({}, {} widgets)", b.id, b.posicion.nombre(), b.zonas.iter().map(Vec::len).sum::<usize>())).collect();
    di!(o, "{}\n", crate::trf(198, "DMS bars imported from {}: {} (in {})", &[&desde, &barras.join(", "), &escritos.join(crate::tr(134, " and "))]));
    if !dice.is_empty() {
        di!(o, "{}\n", crate::tr(199, "What DashOS does not have or changed:"));
        for d in &dice {
            di!(o, "  {}\n", d);
        }
    }
    o.fin(shell::RC_BIEN)
}
