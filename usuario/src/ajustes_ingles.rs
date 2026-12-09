//! S53, fase 2 (lo pidió el usuario, 2026-12-09: todo en inglés): los ficheros de ajustes de `ENV:` cambian de nombre,
//! de claves y de valores. Lo guardado con los de antes (`Home:Prefs/Env-Archive`) no se toca: al entrar, `archivos`
//! copia `ENVARC:` a `ENV:` y, de cada fichero de esta tabla que está con el nombre viejo y no con el nuevo, pone en
//! `ENV:` el nuevo, traducido. Cuando la persona guarda ese ajuste, se guarda con el nombre nuevo y desde entonces
//! manda ese. Un fichero que no cambia de nombre (`Sys/locale`) se traduce siempre: traducir lo ya traducido no cambia
//! nada.
//!
//! La traducción va línea a línea y no pierde nada: los comentarios, las líneas en blanco, las que no se entienden, los
//! espacios y los saltos de línea se quedan como estaban. Una clave que no está en la tabla, también; y su valor.
//!
//! Sin dependencias (ni `alloc`): se prueba en el PC con `rustc --edition 2024 --test usuario/src/ajustes_ingles.rs`.

/// Un fichero de ajustes: su nombre de antes y el de ahora (desde `ENV:`), las claves (antes, ahora) y, por clave
/// nueva, sus valores (antes, ahora). Un valor que acaba en `:` es un prefijo (`animado:aurora`): lo que va detrás se
/// traduce con la misma lista. Una clave con `-` que no está entera en la tabla se traduce por lo que va antes del
/// primer `-` (`fondo-HDMI-1` → `image-HDMI-1`).
pub struct Fichero {
    pub viejo: &'static str,
    pub nuevo: &'static str,
    pub claves: &'static [(&'static str, &'static str)],
    pub valores: &'static [(&'static str, &'static [(&'static str, &'static str)])],
}

const MODO: &[(&str, &str)] = &[("claro", "light"), ("oscuro", "dark")];
const ACENTO: &[(&str, &str)] = &[
    ("violeta", "violet"),
    ("azul", "blue"),
    ("verde", "green"),
    ("naranja", "orange"),
    ("monocromo", "mono"),
    ("zafiro", "sapphire"),
    ("fondo", "wallpaper"),
];
const SITIO: &[(&str, &str)] = &[("dentro", "window"), ("barra", "bar")];
const IMAGEN: &[(&str, &str)] = &[
    ("ninguno", "none"),
    ("animado:", "animated:"),
    ("luciernagas", "fireflies"),
    ("luciérnagas", "fireflies"),
    ("nieve", "snow"),
    ("respira", "breathe"),
];
const AJUSTE: &[(&str, &str)] =
    &[("llenar", "fill"), ("encajar", "fit"), ("centrar", "center"), ("mosaico", "tile"), ("estirar", "stretch")];
const TRANSICION: &[(&str, &str)] = &[
    ("ninguna", "none"),
    ("fundido", "fade"),
    ("barrido", "wipe"),
    ("circulo", "circle"),
    ("círculo", "circle"),
    ("disolver", "dissolve"),
    ("azar", "random"),
];
const EFECTO: &[(&str, &str)] =
    &[("ninguno", "none"), ("luciernagas", "fireflies"), ("luciérnagas", "fireflies"), ("nieve", "snow")];

const BORDE: &[(&str, &str)] = &[("arriba", "top"), ("abajo", "bottom"), ("izquierda", "left"), ("derecha", "right")];
const MONITORES: &[(&str, &str)] = &[("todos", "all")];
const MODO_DOCK: &[(&str, &str)] = &[("compacto", "compact"), ("barra", "bar")];
const ALINEAR: &[(&str, &str)] = &[("inicio", "start"), ("centro", "center"), ("fin", "end")];
const INDICADOR: &[(&str, &str)] =
    &[("circulo", "circle"), ("círculo", "circle"), ("linea", "line"), ("línea", "line"), ("ninguno", "none")];
const COLOR_BORDE: &[(&str, &str)] = &[("texto", "text"), ("primario", "primary"), ("secundario", "secondary")];
const PERFIL: &[(&str, &str)] = &[("parabolico", "parabolic"), ("parabólico", "parabolic"), ("coseno", "cosine")];
const AL_ABRIR: &[(&str, &str)] = &[("latido", "pulse"), ("rebote", "bounce"), ("nada", "none")];
const CLIC_CENTRAL: &[(&str, &str)] = &[("cerrar", "close"), ("abrir", "open")];
const COLOR_ACTIVO: &[(&str, &str)] = &[
    ("primario", "primary"),
    ("secundario", "secondary"),
    ("contenedor_primario", "primary_container"),
    ("exito", "success"),
    ("éxito", "success"),
];
const POS_OSD: &[(&str, &str)] = &[
    ("arriba-derecha", "top-right"),
    ("abajo-izquierda", "bottom-left"),
    ("arriba-izquierda", "top-left"),
    ("abajo-derecha", "bottom-right"),
    ("arriba-centro", "top-center"),
    ("abajo-centro", "bottom-center"),
    ("izquierda-centro", "left-center"),
    ("derecha-centro", "right-center"),
];

pub const FICHEROS: &[Fichero] = &[
    Fichero {
        viejo: "Escritorio/apariencia",
        nuevo: "Desktop/appearance",
        claves: &[("modo", "mode"), ("acento", "accent"), ("semilla", "seed"), ("esquemas", "schemes")],
        valores: &[("mode", MODO), ("accent", ACENTO)],
    },
    Fichero {
        viejo: "Escritorio/menus",
        nuevo: "Desktop/menus",
        claves: &[("sitio", "place")],
        valores: &[("place", SITIO)],
    },
    Fichero {
        viejo: "Escritorio/fondo",
        nuevo: "Desktop/wallpaper",
        claves: &[
            ("fondo", "image"),
            ("oscuro", "dark"),
            ("ajuste", "fit"),
            ("transicion", "transition"),
            ("transición", "transition"),
            ("efecto", "effect"),
            ("duracion", "duration"),
            ("duración", "duration"),
            ("pase", "interval"),
            ("carpeta", "folder"),
        ],
        valores: &[("image", IMAGEN), ("dark", IMAGEN), ("fit", AJUSTE), ("transition", TRANSICION), ("effect", EFECTO)],
    },
    Fichero {
        viejo: "Escritorio/dock",
        nuevo: "Desktop/dock",
        claves: &[
            ("activo", "enabled"),
            ("posicion", "position"),
            ("posición", "position"),
            ("monitores", "monitors"),
            ("ultimo_monitor", "last_monitor"),
            ("modo", "mode"),
            ("alinear", "align"),
            ("iconos", "icons"),
            ("relleno", "padding"),
            ("separacion", "spacing"),
            ("margen", "margin"),
            ("hueco", "gap"),
            ("opacidad", "opacity"),
            ("radio", "radius"),
            ("autoocultar", "autohide"),
            ("ocultar_con_ventanas", "hide_with_windows"),
            ("agrupar", "group"),
            ("separar_fijados", "separate_pinned"),
            ("indicador", "indicator"),
            ("borde", "border"),
            ("color_borde", "border_color"),
            ("opacidad_borde", "border_opacity"),
            ("grosor_borde", "border_width"),
            ("lanzador", "launcher"),
            ("max_fijados", "max_pinned"),
            ("max_abiertos", "max_running"),
            ("insignia_desbordado", "overflow_badge"),
            ("aumento", "magnify"),
            ("escala_aumento", "magnify_scale"),
            ("perfil_aumento", "magnify_curve"),
            ("aumento_expandir", "magnify_expand"),
            ("al_abrir", "on_open"),
            ("clic_central", "middle_click"),
            ("pantalla_completa", "fullscreen"),
            ("mostrar_abiertos", "show_running"),
            ("colorear_activo", "color_active"),
            ("color_activo", "active_color"),
            ("capa_encima", "on_top"),
            ("aislar_monitores", "isolate_monitors"),
            ("fijados", "pinned"),
        ],
        valores: &[
            ("position", BORDE),
            ("monitors", MONITORES),
            ("mode", MODO_DOCK),
            ("align", ALINEAR),
            ("indicator", INDICADOR),
            ("border_color", COLOR_BORDE),
            ("magnify_curve", PERFIL),
            ("on_open", AL_ABRIR),
            ("middle_click", CLIC_CENTRAL),
            ("active_color", COLOR_ACTIVO),
        ],
    },
    Fichero {
        viejo: "Escritorio/osd",
        nuevo: "Desktop/osd",
        claves: &[
            ("posicion", "position"),
            ("posición", "position"),
            ("siempre_valor", "always_value"),
            ("volumen", "volume"),
            ("brillo", "brightness"),
            ("mayusculas", "caps_lock"),
            ("espacio", "workspace"),
            ("redondez", "roundness"),
        ],
        valores: &[("position", POS_OSD)],
    },
    Fichero { viejo: "Sys/locale", nuevo: "Sys/locale", claves: &[("idiomas", "languages"), ("pais", "country"), ("país", "country")], valores: &[] },
];

/// El fichero de la tabla con el nombre de antes `viejo`.
pub fn de_viejo(viejo: &str) -> Option<&'static Fichero> {
    FICHEROS.iter().find(|f| f.viejo == viejo)
}

fn igual(a: &[u8], b: &str) -> bool {
    // Sin distinguir mayúsculas en ASCII, como los nombres del Amiga; las letras con tilde, tal cual.
    a.eq_ignore_ascii_case(b.as_bytes())
}

fn buscar(lista: &[(&'static str, &'static str)], que: &[u8]) -> Option<&'static str> {
    lista.iter().find(|(a, _)| igual(que, a)).map(|(_, b)| *b)
}

/// Escribe `b` en `salida` desde `*n`. `None` si no cabe.
fn poner(salida: &mut [u8], n: &mut usize, b: &[u8]) -> Option<()> {
    let hasta = n.checked_add(b.len())?;
    salida.get_mut(*n..hasta)?.copy_from_slice(b);
    *n = hasta;
    Some(())
}

fn valor(lista: &[(&'static str, &'static str)], v: &[u8], salida: &mut [u8], n: &mut usize) -> Option<()> {
    if let Some(nuevo) = buscar(lista, v) {
        return poner(salida, n, nuevo.as_bytes());
    }
    for (a, b) in lista.iter().filter(|(a, _)| a.ends_with(':')) {
        if v.len() > a.len() && igual(&v[..a.len()], a) {
            poner(salida, n, b.as_bytes())?;
            return valor(lista, &v[a.len()..], salida, n);
        }
    }
    poner(salida, n, v)
}

fn es_espacio(c: u8) -> bool {
    c == b' ' || c == b'\t'
}

/// Una línea (sin su salto), traducida.
fn linea(f: &Fichero, l: &[u8], salida: &mut [u8], n: &mut usize) -> Option<()> {
    let empieza = l.iter().position(|&c| !es_espacio(c)).unwrap_or(l.len());
    let igual_en = l.iter().position(|&c| c == b'=');
    let comentario = matches!(l.get(empieza), None | Some(b'#') | Some(b';'));
    let Some(ig) = igual_en.filter(|_| !comentario) else {
        return poner(salida, n, l);
    };
    let clave_fin = l[..ig].iter().rposition(|&c| !es_espacio(c)).map_or(empieza, |p| p + 1);
    let clave = &l[empieza..clave_fin.max(empieza)];
    // La clave nueva: entera, o por lo que va antes del primer `-`.
    let (base, resto): (Option<&str>, &[u8]) = match buscar(f.claves, clave) {
        Some(c) => (Some(c), b""),
        None => match clave.iter().position(|&c| c == b'-') {
            Some(p) => (buscar(f.claves, &clave[..p]), &clave[p..]),
            None => (None, b""),
        },
    };
    poner(salida, n, &l[..empieza])?;
    match base {
        Some(c) => {
            poner(salida, n, c.as_bytes())?;
            poner(salida, n, resto)?;
        }
        None => poner(salida, n, clave)?,
    }
    poner(salida, n, &l[clave_fin.max(empieza)..ig + 1])?;
    // El valor, entre sus espacios.
    let tras = &l[ig + 1..];
    let v0 = tras.iter().position(|&c| !es_espacio(c)).unwrap_or(tras.len());
    let v1 = tras.iter().rposition(|&c| !es_espacio(c) && c != b'\r').map_or(v0, |p| p + 1).max(v0);
    poner(salida, n, &tras[..v0])?;
    let nombre = base.map(|b| b.as_bytes()).unwrap_or(clave);
    match f.valores.iter().find(|(c, _)| igual(nombre, c)) {
        Some((_, lista)) => valor(lista, &tras[v0..v1], salida, n)?,
        None => poner(salida, n, &tras[v0..v1])?,
    }
    poner(salida, n, &tras[v1..])
}

/// Traduce `texto` (un fichero de ajustes de `f`) a `salida`. Da cuántos bytes escribió; `None` si no cabe (con
/// `salida` del doble de `texto`, cabe siempre).
pub fn traducir(f: &Fichero, texto: &[u8], salida: &mut [u8]) -> Option<usize> {
    let mut n = 0;
    let mut resto = texto;
    while !resto.is_empty() {
        let fin = resto.iter().position(|&c| c == b'\n');
        let (l, salto) = match fin {
            Some(p) => (&resto[..p], true),
            None => (resto, false),
        };
        linea(f, l, salida, &mut n)?;
        if salto {
            poner(salida, &mut n, b"\n")?;
        }
        resto = &resto[fin.map_or(resto.len(), |p| p + 1)..];
    }
    Some(n)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn t(viejo: &str, texto: &str) -> String {
        let mut b = [0u8; 2048];
        let n = traducir(de_viejo(viejo).unwrap(), texto.as_bytes(), &mut b).unwrap();
        String::from_utf8(b[..n].to_vec()).unwrap()
    }

    #[test]
    fn dock_y_osd() {
        assert_eq!(
            t("Escritorio/dock", "# El dock\nposicion = izquierda\nautoocultar = no\nfijados = Shell, linux:firefox\nmonitores = todos\nal_abrir = latido\ncolor_activo = contenedor_primario\n"),
            "# El dock\nposition = left\nautohide = no\npinned = Shell, linux:firefox\nmonitors = all\non_open = pulse\nactive_color = primary_container\n"
        );
        assert_eq!(t("Escritorio/osd", "posicion = arriba-centro\nmayusculas = sí\n"), "position = top-center\ncaps_lock = sí\n");
    }

    #[test]
    fn apariencia() {
        assert_eq!(t("Escritorio/apariencia", "# mío\nmodo = oscuro\nAcento=Zafiro\nsemilla = #3d6f88\n"), "# mío\nmode = dark\naccent=sapphire\nseed = #3d6f88\n");
    }

    #[test]
    fn sin_tocar_lo_demas() {
        let s = "\n; nota\nrota sin igual\notra = cosa\r\nmodo =  claro  \r\n";
        assert_eq!(t("Escritorio/apariencia", s), "\n; nota\nrota sin igual\notra = cosa\r\nmode =  light  \r\n");
        assert_eq!(t("Escritorio/apariencia", "modo = morado"), "mode = morado");
    }

    #[test]
    fn fondo() {
        let s = "fondo = SYS:Fondos/mar.png\noscuro-HDMI-1 = animado:luciernagas\ntransicion = circulo\najuste=llenar\npase = 30\n";
        assert_eq!(t("Escritorio/fondo", s), "image = SYS:Fondos/mar.png\ndark-HDMI-1 = animated:fireflies\ntransition = circle\nfit=fill\ninterval = 30\n");
    }

    #[test]
    fn menus_y_locale() {
        assert_eq!(t("Escritorio/menus", "sitio = barra"), "place = bar");
        assert_eq!(t("Sys/locale", "idiomas = english, español\npais = españa\n"), "languages = english, español\ncountry = españa\n");
        // Lo ya traducido no cambia.
        assert_eq!(t("Sys/locale", "languages = english\ncountry = españa\n"), "languages = english\ncountry = españa\n");
    }

    #[test]
    fn no_cabe() {
        let mut b = [0u8; 4];
        assert_eq!(traducir(de_viejo("Escritorio/menus").unwrap(), b"sitio = barra", &mut b), None);
    }
}
