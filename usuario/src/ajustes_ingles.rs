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
    /// Si las claves pueden llevar un nombre libre delante (`principal-posicion`, las de cada barra): una clave que no
    /// está entera en `claves` y cuyo resto tras el primer `-` sí está se traduce por partes, el nombre con esta tabla
    /// (si no está, se queda) y el resto con `claves`. Esto va antes que lo de `fondo-HDMI-1`.
    pub nombres: Option<&'static [(&'static str, &'static str)]>,
    /// Las claves (nuevas) cuyo valor es una lista separada por comas (`barras = principal, otra`): cada elemento se
    /// traduce con su lista de `valores`.
    pub listas: &'static [&'static str],
    /// Las claves (nuevas) cuyo valor es una lista de piezas (`lanzador, -espacios(numeros cuantos=5)`), que se traducen
    /// con `piezas`.
    pub zonas: &'static [&'static str],
    pub piezas: &'static [Pieza],
}

/// Una pieza de una lista (un widget de la barra): su nombre de antes y el de ahora, sus opciones (antes, ahora) y, por
/// opción nueva, sus valores. Va escrita `nombre`, `-nombre` (apagada) o `nombre(opción opción=valor ...)`.
pub struct Pieza {
    pub viejo: &'static str,
    pub nuevo: &'static str,
    pub opciones: &'static [(&'static str, &'static str)],
    pub valores: &'static [(&'static str, &'static [(&'static str, &'static str)])],
}

/// Lo que no tiene casi ningún fichero, para no repetirlo.
const SIMPLE: Fichero = Fichero { viejo: "", nuevo: "", claves: &[], valores: &[], nombres: None, listas: &[], zonas: &[], piezas: &[] };

const fn pieza(viejo: &'static str, nuevo: &'static str) -> Pieza {
    Pieza { viejo, nuevo, opciones: &[], valores: &[] }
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

// La barra (`Escritorio/barra` → `Desktop/bar`, S53 paso 3): la de serie se llamaba `principal`; las demás tienen el
// nombre que les puso la persona, y se quedan.
const NOMBRE_BARRA: &[(&str, &str)] = &[("principal", "main")];
const TITULO_BARRA: &[(&str, &str)] = &[("Barra principal", "Main Bar")];
const ESTILO_BARRA: &[(&str, &str)] = &[
    ("expresivo", "expressive"),
    ("clasico", "classic"),
    ("clásico", "classic"),
    ("pildoras", "pills"),
    ("píldoras", "pills"),
    ("plano", "flat"),
];
const MENU_BARRA: &[(&str, &str)] = &[("centro", "center"), ("secciones", "sections")];
const PAPEL: &[(&str, &str)] = &[
    ("texto", "text"),
    ("texto_suave", "text_variant"),
    ("primario", "primary"),
    ("secundario", "secondary"),
    ("terciario", "tertiary"),
    ("contorno", "outline"),
];
const MINIMO: (&str, &str) = ("minimo", "min_width");
const PIEZAS_BARRA: &[Pieza] = &[
    Pieza { opciones: &[("logo", "logo")], valores: &[("logo", &[("sistema", "os")])], ..pieza("lanzador", "launcher") },
    Pieza {
        opciones: &[
            ("estilo", "style"),
            ("numeros", "index"),
            ("relleno", "padding"),
            ("cuantos", "padding_count"),
            ("ocupados", "occupied_only"),
            ("compacto", "compact"),
            ("borde", "focused_border"),
        ],
        valores: &[("style", &[("pildoras", "pills"), ("píldoras", "pills"), ("puntos", "dots"), ("lineas", "lines"), ("líneas", "lines"), ("tarjetas", "cards")])],
        ..pieza("espacios", "workspaces")
    },
    Pieza { opciones: &[("compacto", "compact")], ..pieza("ventana", "window") },
    pieza("programas", "running_apps"),
    pieza("isla", "island"),
    Pieza { opciones: &[("compacto", "compact"), ("orden", "order")], valores: &[("order", &[("hora", "time"), ("fecha", "date")])], ..pieza("reloj", "clock") },
    pieza("tiempo", "weather"),
    pieza("musica", "music"),
    pieza("portapapeles", "clipboard"),
    Pieza { opciones: &[MINIMO], ..pieza("cpu", "cpu") },
    Pieza { opciones: &[MINIMO], ..pieza("memoria", "memory") },
    Pieza { opciones: &[MINIMO], ..pieza("disco", "disk") },
    Pieza { opciones: &[MINIMO], ..pieza("temperatura", "cpu_temp") },
    Pieza { opciones: &[MINIMO], ..pieza("temperatura_gpu", "gpu_temp") },
    pieza("bandeja", "tray"),
    pieza("privacidad", "privacy"),
    Pieza { opciones: &[("red", "network"), ("sonido", "audio"), ("porcentaje", "percent")], ..pieza("estado", "control_center") },
    pieza("avisos", "notifications"),
    pieza("bateria", "battery"),
    pieza("despierto", "idle_inhibitor"),
    pieza("mayusculas", "caps_lock"),
    Pieza { opciones: &[("tam", "size")], ..pieza("espaciador", "spacer") },
    pieza("separador", "separator"),
    pieza("red_velocidad", "net_speed"),
    pieza("teclado", "keyboard_layout"),
    pieza("notas", "notepad"),
    pieza("color", "color_picker"),
    pieza("actualizaciones", "updates"),
    pieza("apagado", "power"),
];

pub const FICHEROS: &[Fichero] = &[
    Fichero {
        viejo: "Escritorio/apariencia",
        nuevo: "Desktop/appearance",
        claves: &[("modo", "mode"), ("acento", "accent"), ("semilla", "seed"), ("esquemas", "schemes")],
        valores: &[("mode", MODO), ("accent", ACENTO)],
        ..SIMPLE
    },
    Fichero {
        viejo: "Escritorio/menus",
        nuevo: "Desktop/menus",
        claves: &[("sitio", "place")],
        valores: &[("place", SITIO)],
        ..SIMPLE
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
        ..SIMPLE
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
        ..SIMPLE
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
        ..SIMPLE
    },
    Fichero {
        viejo: "Escritorio/barra",
        nuevo: "Desktop/bar",
        claves: &[
            // Las globales.
            ("barras", "bars"),
            ("radios", "radius_strength"),
            ("radio_ventanas", "window_radius"),
            ("estilo", "style"),
            ("formato_fecha", "date_format"),
            ("menu", "menu"),
            ("menú", "menu"),
            ("favoritos", "favorites"),
            // Las de cada barra (tras `<nombre>-`). Las que no cambian también están: si no, el nombre de delante no
            // se traduciría.
            ("nombre", "name"),
            ("activa", "enabled"),
            ("visible", "visible"),
            ("posicion", "position"),
            ("posición", "position"),
            ("monitores", "monitors"),
            ("ultimo_monitor", "last_monitor"),
            ("espaciado", "spacing"),
            ("relleno", "padding"),
            ("hueco", "gap"),
            ("opacidad", "opacity"),
            ("opacidad_widgets", "widget_opacity"),
            ("sin_fondo", "no_background"),
            ("esquinas_rectas", "square_corners"),
            ("pegada", "attach_to_edge"),
            ("borde", "border"),
            ("borde_color", "border_color"),
            ("borde_opacidad", "border_opacity"),
            ("borde_grosor", "border_width"),
            ("contorno", "outline"),
            ("contorno_color", "outline_color"),
            ("contorno_opacidad", "outline_opacity"),
            ("contorno_grosor", "outline_width"),
            ("letra", "font_scale"),
            ("iconos", "icon_scale"),
            ("autoocultar", "autohide"),
            ("retardo", "autohide_delay"),
            ("sombra", "shadow"),
            ("izquierda", "left"),
            ("centro", "center"),
            ("derecha", "right"),
        ],
        valores: &[
            ("bars", NOMBRE_BARRA),
            ("style", ESTILO_BARRA),
            ("menu", MENU_BARRA),
            ("name", TITULO_BARRA),
            ("position", BORDE),
            ("monitors", MONITORES),
            ("border_color", PAPEL),
            ("outline_color", PAPEL),
        ],
        nombres: Some(NOMBRE_BARRA),
        listas: &["bars"],
        zonas: &["left", "center", "right"],
        piezas: PIEZAS_BARRA,
    },
    Fichero { viejo: "Sys/locale", nuevo: "Sys/locale", claves: &[("idiomas", "languages"), ("pais", "country"), ("país", "country")], ..SIMPLE },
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

/// Dónde acaba el trozo que empieza en `t`: en el primer `sep` fuera de paréntesis y de comillas (como parte la barra
/// sus zonas), o al final.
fn fin_de_trozo(t: &[u8], sep: u8) -> usize {
    let (mut hondo, mut comillas) = (0u32, false);
    for (i, &c) in t.iter().enumerate() {
        match c {
            b'"' => comillas = !comillas,
            b'(' if !comillas => hondo += 1,
            b')' if !comillas => hondo = hondo.saturating_sub(1),
            c if c == sep && hondo == 0 && !comillas => return i,
            _ => {}
        }
    }
    t.len()
}

/// `t` sin los espacios de los lados: (lo de antes, lo de dentro, lo de después).
fn recortar(t: &[u8]) -> (&[u8], &[u8], &[u8]) {
    let a = t.iter().position(|&c| !es_espacio(c)).unwrap_or(t.len());
    let b = t.iter().rposition(|&c| !es_espacio(c)).map_or(a, |p| p + 1).max(a);
    (&t[..a], &t[a..b], &t[b..])
}

/// Una lista separada por comas: cada elemento, con `lista`; las comas y los espacios, como estaban.
fn en_lista(lista: &[(&'static str, &'static str)], v: &[u8], salida: &mut [u8], n: &mut usize) -> Option<()> {
    let mut resto = v;
    loop {
        let fin = resto.iter().position(|&c| c == b',').unwrap_or(resto.len());
        let (antes, dentro, despues) = recortar(&resto[..fin]);
        poner(salida, n, antes)?;
        valor(lista, dentro, salida, n)?;
        poner(salida, n, despues)?;
        if fin == resto.len() {
            return Some(());
        }
        poner(salida, n, b",")?;
        resto = &resto[fin + 1..];
    }
}

/// Las opciones de una pieza (lo de dentro de sus paréntesis), separadas por espacios: `clave` o `clave=valor`, con el
/// valor quizá entre comillas. Lo que no se conoce, tal cual.
fn opciones(p: &Pieza, t: &[u8], salida: &mut [u8], n: &mut usize) -> Option<()> {
    let mut resto = t;
    loop {
        let fin = fin_de_trozo(resto, b' ');
        let op = &resto[..fin];
        let (clave, val) = match op.iter().position(|&c| c == b'=') {
            Some(i) => (&op[..i], Some(&op[i + 1..])),
            None => (op, None),
        };
        match buscar(p.opciones, clave) {
            Some(nueva) => {
                poner(salida, n, nueva.as_bytes())?;
                if let Some(val) = val {
                    poner(salida, n, b"=")?;
                    let (comilla, dentro) = match val {
                        [b'"', d @ .., b'"'] => (true, d),
                        _ => (false, val),
                    };
                    if comilla {
                        poner(salida, n, b"\"")?;
                    }
                    match p.valores.iter().find(|(c, _)| *c == nueva) {
                        Some((_, lista)) => valor(lista, dentro, salida, n)?,
                        None => poner(salida, n, dentro)?,
                    }
                    if comilla {
                        poner(salida, n, b"\"")?;
                    }
                }
            }
            None => poner(salida, n, op)?,
        }
        if fin == resto.len() {
            return Some(());
        }
        poner(salida, n, b" ")?;
        resto = &resto[fin + 1..];
    }
}

/// Una pieza de una zona (`-espacios(numeros cuantos=5)`, con sus espacios alrededor). Una que no se conoce, o mal
/// escrita, tal cual.
fn pieza_de_zona(f: &Fichero, t: &[u8], salida: &mut [u8], n: &mut usize) -> Option<()> {
    let (antes, dentro, despues) = recortar(t);
    poner(salida, n, antes)?;
    // El `-` de apagada, y sus espacios.
    let menos = match dentro.first() {
        Some(b'-') => 1 + dentro[1..].iter().position(|&c| !es_espacio(c)).unwrap_or(dentro.len() - 1),
        _ => 0,
    };
    let cuerpo = &dentro[menos..];
    let par = cuerpo.iter().position(|&c| c == b'(');
    let (_, nombre, tras_nombre) = recortar(&cuerpo[..par.unwrap_or(cuerpo.len())]);
    let Some(p) = f.piezas.iter().find(|p| igual(nombre, p.viejo)) else {
        poner(salida, n, dentro)?;
        return poner(salida, n, despues);
    };
    poner(salida, n, &dentro[..menos])?;
    poner(salida, n, p.nuevo.as_bytes())?;
    poner(salida, n, tras_nombre)?;
    if let Some(par) = par {
        let opc = &cuerpo[par + 1..];
        match opc.iter().rposition(|&c| c == b')') {
            Some(cierra) => {
                poner(salida, n, b"(")?;
                opciones(p, &opc[..cierra], salida, n)?;
                poner(salida, n, &opc[cierra..])?;
            }
            // Sin cerrar: la barra no la entiende; se queda como estaba.
            None => poner(salida, n, &cuerpo[par..])?,
        }
    }
    poner(salida, n, despues)
}

/// Una zona: piezas separadas por comas (fuera de paréntesis y comillas).
fn zona(f: &Fichero, v: &[u8], salida: &mut [u8], n: &mut usize) -> Option<()> {
    let mut resto = v;
    loop {
        let fin = fin_de_trozo(resto, b',');
        pieza_de_zona(f, &resto[..fin], salida, n)?;
        if fin == resto.len() {
            return Some(());
        }
        poner(salida, n, b",")?;
        resto = &resto[fin + 1..];
    }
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
    let guion = clave.iter().position(|&c| c == b'-');
    poner(salida, n, &l[..empieza])?;
    // La clave nueva: entera; o, con un nombre delante, el nombre y lo de detrás; o por lo que va antes del primer `-`.
    // `campo` es la clave por la que se buscan sus valores (la nueva; si no se conoce, la que está, que puede ser ya la
    // nueva con un valor de antes).
    let entera = buscar(f.claves, clave);
    let con_nombre = match (entera, f.nombres, guion) {
        (None, Some(nombres), Some(p)) => buscar(f.claves, &clave[p + 1..]).map(|c| (nombres, p, c)),
        _ => None,
    };
    let campo: Option<&str> = if let Some(c) = entera {
        poner(salida, n, c.as_bytes())?;
        Some(c)
    } else if let Some((nombres, p, c)) = con_nombre {
        valor(nombres, &clave[..p], salida, n)?;
        poner(salida, n, b"-")?;
        poner(salida, n, c.as_bytes())?;
        Some(c)
    } else if let Some(c) = guion.and_then(|p| buscar(f.claves, &clave[..p])) {
        poner(salida, n, c.as_bytes())?;
        poner(salida, n, &clave[guion.unwrap_or(0)..])?;
        Some(c)
    } else {
        poner(salida, n, clave)?;
        None
    };
    poner(salida, n, &l[clave_fin.max(empieza)..ig + 1])?;
    // El valor, entre sus espacios.
    let tras = &l[ig + 1..];
    let v0 = tras.iter().position(|&c| !es_espacio(c)).unwrap_or(tras.len());
    let v1 = tras.iter().rposition(|&c| !es_espacio(c) && c != b'\r').map_or(v0, |p| p + 1).max(v0);
    poner(salida, n, &tras[..v0])?;
    let v = &tras[v0..v1];
    let campo = campo.map_or(clave, str::as_bytes);
    let lista = f.valores.iter().find(|(x, _)| igual(campo, x)).map(|x| x.1);
    if f.zonas.iter().any(|z| igual(campo, z)) {
        zona(f, v, salida, n)?;
    } else if f.listas.iter().any(|z| igual(campo, z)) {
        en_lista(lista.unwrap_or(&[]), v, salida, n)?;
    } else {
        match lista {
            Some(lista) => valor(lista, v, salida, n)?,
            None => poner(salida, n, v)?,
        }
    }
    poner(salida, n, &tras[v1..])
}

/// Traduce `texto` (un fichero de ajustes de `f`) a `salida`. Da cuántos bytes escribió; `None` si no cabe (con
/// `salida` del triple de `texto`, cabe siempre: ningún nombre nuevo pasa del triple del viejo).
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
        // Del triple, como `archivos`.
        let mut b = vec![0u8; texto.len() * 3];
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

    /// El perfil de la barra de shiva (`usuario/pruebas/perfil-barra-shiva.txt`) tal como lo escribía DashOS antes del
    /// paso 3.
    const SHIVA_ANTES: &str = "# Las barras del escritorio (Ajustes > Barra; la orden `ImportarDMS`). Este fichero manda.\n\
# El modelo es el de DankMaterialShell (barConfigs). Cada zona: widgets separados por comas; -nombre, apagado;\n\
# nombre(opción=valor ...), con sus opciones. Lo que falta vale lo de serie.\n\
barras = principal\n\
radios = 38\n\
radio_ventanas = 3\n\
estilo = expresivo\n\
formato_fecha = dddd, MMMM d\n\
menu = centro\n\
principal-nombre = Main Bar\n\
principal-activa = sí\n\
principal-visible = sí\n\
principal-posicion = arriba\n\
principal-monitores = todos\n\
principal-ultimo_monitor = sí\n\
principal-espaciado = 4\n\
principal-relleno = 4\n\
principal-hueco = 0\n\
principal-opacidad = 100\n\
principal-opacidad_widgets = 100\n\
principal-sin_fondo = no\n\
principal-esquinas_rectas = no\n\
principal-pegada = no\n\
principal-borde = no\n\
principal-borde_color = texto\n\
principal-borde_opacidad = 100\n\
principal-borde_grosor = 1\n\
principal-contorno = no\n\
principal-contorno_color = primario\n\
principal-contorno_opacidad = 100\n\
principal-contorno_grosor = 1\n\
principal-letra = 100\n\
principal-iconos = 100\n\
principal-estilo = pildoras\n\
principal-autoocultar = no\n\
principal-retardo = 250\n\
principal-sombra = 0\n\
principal-izquierda = lanzador(logo=sistema), espacios(numeros ocupados borde), ventana, menus\n\
principal-centro = musica, reloj, tiempo, avisos\n\
principal-derecha = bandeja, portapapeles, cpu, memoria, temperatura, temperatura_gpu, bateria, estado, actualizaciones, apagado\n\
";

    #[test]
    fn barra_de_shiva() {
        // Traducido, da lo que escribe ahora la barra con la misma configuración, salvo la cabecera (los comentarios
        // se quedan como estaban) y los sí (que se siguen leyendo; la barra escribe yes).
        let ahora = include_str!("../pruebas/perfil-barra-shiva.txt");
        let traducido = t("Escritorio/barra", SHIVA_ANTES);
        let sin_comentarios = |s: &str| s.lines().filter(|l| !l.starts_with('#')).map(|l| l.replace("= sí", "= yes")).collect::<Vec<_>>();
        assert_eq!(sin_comentarios(&traducido), sin_comentarios(ahora));
        assert!(traducido.starts_with("# Las barras del escritorio"));
        // Y el de secciones.
        assert_eq!(
            t("Escritorio/barra", "menu = secciones\nprincipal-izquierda = lanzador, espacios, programas, menus\n"),
            include_str!("../pruebas/perfil-barra-secciones.txt")
        );
    }

    #[test]
    fn barra_a_mano() {
        // Otra barra con su nombre, que se queda; la de serie, que pasa a main; los colores, el estilo y los monitores.
        let s = "barras = principal,  otra\notra-posicion = abajo\notra-monitores = todos\nprincipal-borde_color = texto_suave\notra-estilo = plano\nestilo = clásico\nprincipal-nombre = Barra principal\notra-nombre = Mi barra\nprincipal-visible = no\n";
        assert_eq!(
            t("Escritorio/barra", s),
            "bars = main,  otra\notra-position = bottom\notra-monitors = all\nmain-border_color = text_variant\notra-style = flat\nstyle = classic\nmain-name = Main Bar\notra-name = Mi barra\nmain-visible = no\n"
        );
        // Una barra que se llama como una clave: manda el nombre delante.
        assert_eq!(t("Escritorio/barra", "borde-posicion = derecha"), "borde-position = right");
        // Lo que no se conoce, tal cual: la clave de una barra que no existe, una clave suelta, un nombre sin clave.
        assert_eq!(t("Escritorio/barra", "principal-zzz = 1\nzzz = arriba\nprincipal- = x\n-posicion = abajo\n"), "principal-zzz = 1\nzzz = arriba\nprincipal- = x\n-position = bottom\n");
        // Lo ya traducido no cambia.
        let nuevo = include_str!("../pruebas/perfil-barra-shiva.txt");
        assert_eq!(t("Escritorio/barra", nuevo), nuevo);
    }

    #[test]
    fn zonas() {
        let z = |v: &str| t("Escritorio/barra", &format!("principal-derecha = {}", v)).trim_start_matches("main-right = ").to_string();
        // Apagadas, con opciones (sueltas, con valor y entre comillas) y con los espacios que tuvieran.
        assert_eq!(z("lanzador(logo=sistema),-espacios(numeros cuantos=5 estilo=\"puntos\"),  - disco ,reloj( orden=fecha )"),
            "launcher(logo=os),-workspaces(index padding_count=5 style=\"dots\"),  - disk ,clock( order=date )");
        assert_eq!(z("estado(red porcentaje sonido=no), memoria(gb minimo), espaciador(tam=40), cpu"), "control_center(network percent audio=no), memory(gb min_width), spacer(size=40), cpu");
        // Lo que no se entiende se queda: una pieza que no existe (con sus opciones), una opción que no existe, un
        // valor que no está, un paréntesis sin cerrar (y lo de después, que la barra tampoco entiende), trozos vacíos.
        assert_eq!(z("fantasma(estilo=puntos), reloj(color=rojo orden=luego), , menus"), "fantasma(estilo=puntos), clock(color=rojo order=luego), , menus");
        assert_eq!(z("reloj(orden=fecha, disco"), "clock(orden=fecha, disco");
        assert_eq!(z(""), "");
        assert_eq!(z("-"), "-");
        assert_eq!(z("RELOJ(Orden=Fecha)"), "clock(order=date)");
        // Con un nombre de barra cualquiera, también.
        assert_eq!(t("Escritorio/barra", "b2-centro = reloj, tiempo"), "b2-center = clock, weather");
    }

    #[test]
    fn caben_en_el_triple() {
        // `archivos` da a la traducción el triple de lo que mide el fichero: ningún nombre nuevo puede medir más.
        let par = |(a, b): &(&str, &str)| assert!(b.len() <= 3 * a.len(), "{} → {}", a, b);
        for f in FICHEROS {
            f.claves.iter().for_each(par);
            f.valores.iter().flat_map(|v| v.1.iter()).for_each(par);
            f.nombres.unwrap_or(&[]).iter().for_each(par);
            for p in f.piezas {
                par(&(p.viejo, p.nuevo));
                p.opciones.iter().for_each(par);
                p.valores.iter().flat_map(|v| v.1.iter()).for_each(par);
            }
        }
        // Y con bytes al azar, nunca un pánico ni se pasa.
        let mut x = 7u32;
        let trozos: &[&str] = &["principal-", "izquierda", "=", "reloj", "(", ")", "orden=fecha", ",", " ", "-", "\"", "\n", "barras", "otra", "#", "temperatura_gpu", "red", "\u{f1}"];
        for _ in 0..3000 {
            let mut s = String::new();
            for _ in 0..(x % 40) {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                s.push_str(trozos[(x as usize) % trozos.len()]);
            }
            let mut b = vec![0u8; s.len() * 3];
            assert!(traducir(de_viejo("Escritorio/barra").unwrap(), s.as_bytes(), &mut b).is_some(), "{:?}", s);
        }
    }

    #[test]
    fn no_cabe() {
        let mut b = [0u8; 4];
        assert_eq!(traducir(de_viejo("Escritorio/menus").unwrap(), b"sitio = barra", &mut b), None);
    }
}
