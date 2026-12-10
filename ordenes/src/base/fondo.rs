//! `wallpaper`: el fondo de escritorio desde el Shell (rama `fondos`). Escribe `ENV:Desktop/wallpaper` (y, con
//! `--save`, `ENVARC:`), el mismo fichero que la herramienta de fondos y que se puede editar a mano: el programa `fondo`
//! lo vigila y lo pone en marcha, con su transición. Subórdenes y opciones al estilo GNU (S54; `wallpaper --help`); las
//! subórdenes no distinguen mayúsculas.
//!
//! - `wallpaper` o `wallpaper open`: abre la herramienta de fondos (la pide por `ENV:Desktop/wallpaper-request`);
//!   `wallpaper close`, la cierra.
//! - `wallpaper list`: los fondos que hay (`Home:Wallpapers`, `SYS:Wallpapers` y los animados) y los ajustes de ahora.
//! - `wallpaper <imagen>`: ese fondo (`atardecer.png` es de `Home:Wallpapers`; `SYS:Wallpapers/mar.png`;
//!   `animated:aurora`). Con `--dark`, solo el del modo oscuro (con `--light`, solo el del claro; sin ninguno, el de los
//!   dos); con `--screen DASHOS-2`, el de esa pantalla.
//! - `wallpaper next`: el siguiente de la carpeta del pase. S57: `wallpaper random`, uno al azar de los del pase;
//!   `wallpaper selector`, el selector de fondos (el de Amiga+W, otro programa: `wallpapers`).
//! - `--fit tile`, `--transition dissolve`, `--interval 5`, `--effect snow`, `--cpu 2`, `--duration 400`: los ajustes
//!   del fichero (sus claves, fase 2 de S53), solos o con una imagen (`wallpaper mar.png --fit center`).

use crate::{di, Orden};
use alloc::string::String;
use alloc::vec::Vec;
use kit::fondos::ajustes::{self, Config};
use kit::fondos::{animado, Ajuste};

const PIDE: &str = "Desktop/wallpaper-request";

fn leer_config(o: &mut Orden) -> (Config, Option<Vec<u8>>) {
    for asignacion in ["ENV", "ENVARC"] {
        if let Ok(Some(b)) = super::ajuste::leer(o, &alloc::format!("{}:{}", asignacion, ajustes::FICHERO)) {
            let (c, avisos) = ajustes::de_texto(&b);
            for a in avisos {
                di!(o, "{}\n", crate::trf(216, "Warning: {}: {}", &[&ajustes::FICHERO, &a]));
            }
            return (c, Some(b));
        }
    }
    // Sin fichero aún: lo de antes (`Home:Prefs/fondo`, el nombre de un PNG de `Home:Wallpapers`), que es lo que se ve.
    let mut c = Config::default();
    if let Ok(Some(b)) = super::ajuste::leer(o, "Home:Prefs/fondo")
        && let Ok(t) = core::str::from_utf8(&b)
        && let Some(n) = t.lines().next().map(str::trim).filter(|n| ajustes::nombre_vale(n) && !n.contains(':'))
    {
        c.fondo = ajustes::camino(n);
    }
    (c, None)
}

/// Pide algo al programa `fondo` por `ENV:Desktop/wallpaper-request` (con la hora, para que cada vez cambie).
fn pedir(o: &mut Orden, que: &str) -> u64 {
    let texto = alloc::format!("# Lo que pide la orden Wallpaper al fondo de escritorio (se escribe y se lee, no se guarda).\nrequest = {} {}\n", que, dashos::ahora_us());
    match super::ajuste::escribir(o, "ENV", PIDE, texto.as_bytes()) {
        Ok(_) => o.fin(shell::RC_BIEN),
        Err(porque) => {
            o.error(format_args!("{}", porque));
            o.fin(shell::RC_FALLO)
        }
    }
}

/// Los ajustes del fichero que se cambian con una opción del mismo nombre (`--fit` es la clave `fit`).
const CLAVES: [&str; 6] = ["fit", "transition", "interval", "effect", "cpu", "duration"];

pub fn principal(o: &mut Orden) -> u64 {
    let t = &shell::ordenes::FONDO;
    let l = o.opciones(t);
    if let Some(x) = l.args.get(1) {
        o.mal_uso(t, format_args!("{}", crate::trf(338, "too many words: {} (a value with spaces goes in quotes)", &[x])));
    }
    let pantalla = l.valor("screen").map(String::from);
    let (oscuro, claro, guardar) = (l.si("dark"), l.si("light"), l.si("save"));
    let cambia_ajustes = CLAVES.iter().any(|c| l.si(c));
    let sub = l.args.first().and_then(|x| crate::opciones::suborden(t, x)).map(|s| s.nombre);
    let de_imagen = oscuro || claro || pantalla.is_some();
    // Las opciones son de poner una imagen o un ajuste: con `open`, `list`... no hacen nada, y se dice.
    if sub.is_some() && (de_imagen || guardar || cambia_ajustes) {
        o.mal_uso(t, format_args!("{}", crate::tr(439, "the options go with an image or a setting, not with a command")));
    }
    if l.args.is_empty() && (de_imagen || guardar && !cambia_ajustes) {
        o.mal_uso(t, format_args!("{}", crate::tr(440, "--dark, --light and --screen go with an image; --save, with an image or a setting")));
    }
    let imagen = match (sub, l.args.first()) {
        (Some("list"), _) => None,
        (Some(s), _) => return pedir(o, s),
        (None, None) if !cambia_ajustes => return pedir(o, "open"),
        (None, x) => x.cloned(),
    };
    let (mut c, antes) = leer_config(o);
    if sub == Some("list") {
        for carpeta in [ajustes::CAJON_HOME, ajustes::CAJON_SYS] {
            match o.s.listar(carpeta) {
                Ok(v) => {
                    let pngs: Vec<String> = v.into_iter().filter(|e| e.nombre.to_ascii_lowercase().ends_with(".png")).map(|e| e.nombre).collect();
                    di!(o, "{}: {}\n", carpeta, if pngs.is_empty() { String::from(crate::tr(217, "(none)")) } else { pngs.join(", ") });
                }
                Err(e) => di!(o, "{}: {}\n", carpeta, crate::texto_error(e)),
            }
        }
        let animados: Vec<String> = animado::NOMBRES.iter().map(|n| alloc::format!("animated:{}", n)).collect();
        di!(o, "{}\n", crate::trf(218, "Animated: {}", &[&(animados.join(", "))]));
        di!(o, "{}\n", crate::trf(219, "In use: {} (dark: {}); fit {}, transition {} of {} ms, interval {}, effect {}, CPU {} %", &[&c.fondo, &c.oscuro.as_deref().unwrap_or(crate::tr(220, "the same")), &c.ajuste.nombre(), &c.transicion, &c.duracion, &if c.pase == 0 { String::from(crate::tr(221, "no")) } else { crate::trf(222, "every {} min", &[&c.pase]) }, &c.efecto.as_deref().unwrap_or("none"), &(c.cpu / 10)]));
        for (s, claro, osc) in &c.pantallas {
            di!(o, "  {}\n", crate::trf(223, "{}: {} (dark: {})", &[&s, &claro.as_deref().unwrap_or(crate::tr(224, "the one for all")), &osc.as_deref().unwrap_or(crate::tr(220, "the same"))]));
        }
        return o.fin(shell::RC_BIEN);
    }
    // Los ajustes, en el orden de `CLAVES`; si uno no vale, no se escribe nada.
    for clave in CLAVES {
        let Some(v) = l.valor(clave) else { continue };
        // Se comprueba como lo leerá `fondo`: un texto de una línea con esa clave.
        let linea = alloc::format!("{} = {}\n", clave, v);
        let (prueba, avisos) = ajustes::de_texto(linea.as_bytes());
        if let Some(a) = avisos.first() {
            o.error(format_args!("{}", a));
            return o.fin(shell::RC_FALLO);
        }
        match clave {
            "fit" => c.ajuste = Ajuste::de_nombre(v).unwrap_or(prueba.ajuste),
            "transition" => c.transicion = prueba.transicion,
            "interval" => c.pase = prueba.pase,
            "effect" => c.efecto = prueba.efecto,
            "cpu" => c.cpu = prueba.cpu,
            _ => c.duracion = prueba.duracion,
        }
    }
    if let Some(que) = imagen {
        if !ajustes::nombre_vale(&que) {
            o.error(format_args!("{}", crate::trf(225, "{} is not a valid wallpaper (wallpaper list shows the ones there are)", &[&alloc::format!("{:?}", que)])));
            return o.fin(shell::RC_FALLO);
        }
        let camino = ajustes::camino(&que);
        // Desde el Shell, `Home:` es el de la persona; el fondo de escritorio lee el suyo (hoy, el cajón `C` del
        // disco, como el Workbench): si aquí no se ve, se avisa y se pone igual (si no está, `fondo` lo dice y se
        // queda el de antes).
        if !camino.starts_with("animated:") && o.s.mirar(&camino).is_err() {
            di!(o, "{}\n", crate::trf(226, "Warning: {} cannot be seen from here; setting it anyway", &[&camino]));
        }
        // Sin --light ni --dark, para los dos modos; con uno, solo para ese.
        if oscuro || claro {
            c.poner(pantalla.as_deref(), oscuro, &camino);
        } else {
            c.poner_los_dos(pantalla.as_deref(), &camino);
        }
    }
    let texto = c.a_texto(antes.as_deref());
    for asignacion in if guardar { &["ENV", "ENVARC"][..] } else { &["ENV"][..] } {
        if let Err(porque) = super::ajuste::escribir(o, asignacion, ajustes::FICHERO, &texto) {
            o.error(format_args!("{}", porque));
            return o.fin(shell::RC_FALLO);
        }
    }
    di!(o, "{}\n", crate::trf(227, "Wallpaper: {}{}", &[&c.elegir(pantalla.as_deref().unwrap_or(""), oscuro), &if guardar { crate::tr(228, " (saved)") } else { "" }]));
    o.fin(shell::RC_BIEN)
}
