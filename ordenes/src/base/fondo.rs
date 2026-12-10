//! `Wallpaper`: el fondo de escritorio desde el Shell (rama `fondos`). Escribe `ENV:Desktop/wallpaper` (y, con `SAVE`,
//! `ENVARC:`), el mismo fichero que la herramienta de fondos y que se puede editar a mano: el programa `fondo` lo vigila
//! y lo pone en marcha, con su transición.
//!
//! - `Wallpaper` o `Wallpaper OPEN`: abre la herramienta de fondos (la pide por `ENV:Desktop/wallpaper-request`).
//! - `Wallpaper LIST`: los fondos que hay (`Home:Wallpapers`, `SYS:Wallpapers` y los animados) y los ajustes de ahora.
//! - `Wallpaper <imagen>`: ese fondo (`atardecer.png` es de `Home:Wallpapers`; `SYS:Wallpapers/mar.png`; `animated:aurora`). Con
//!   `DARK`, solo el del modo oscuro (con `LIGHT`, solo el del claro; sin ninguno, el de los dos); con
//!   `SCREEN DASHOS-2`, el de esa pantalla.
//! - `Wallpaper NEXT`: el siguiente de la carpeta del pase. S57: `Wallpaper RANDOM`, uno al azar de los del pase;
//!   `Wallpaper SELECTOR`, el selector de fondos (el de Amiga+W, otro programa: `wallpapers`).
//! - `Wallpaper FIT mosaico`, `Wallpaper TRANSITION disolver`, `Wallpaper INTERVAL 5`, `Wallpaper EFFECT nieve`,
//!   `Wallpaper CPU 2`, `Wallpaper DURATION 400`. En inglés, como las demás órdenes (lo pidió el usuario, 2026-12-09);
//!   los valores, los del fichero (fase 2 de S53).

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

pub fn principal(o: &mut Orden) -> u64 {
    let args = o.repartir(shell::ordenes::FONDO);
    let que = args.texto("ACTION").map(String::from);
    let valor = args.texto("VALUE").map(String::from);
    let pantalla = args.texto("SCREEN").map(String::from);
    let (oscuro, claro, guardar) = (args.si("DARK"), args.si("LIGHT"), args.si("SAVE"));
    let que = match que {
        None => return pedir(o, "open"),
        Some(q) => q,
    };
    let (mut c, antes) = leer_config(o);
    match que.to_ascii_uppercase().as_str() {
        "OPEN" => return pedir(o, "open"),
        "CLOSE" => return pedir(o, "close"),
        "NEXT" => return pedir(o, "next"),
        "RANDOM" => return pedir(o, "random"),
        "SELECTOR" => return pedir(o, "selector"),
        "LIST" => {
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
        palabra @ ("FIT" | "TRANSITION" | "INTERVAL" | "EFFECT" | "CPU" | "DURATION") => {
            // La palabra es la clave del fichero (`kit::fondos::ajustes`).
            let clave = palabra;
            let Some(v) = valor else {
                o.error(format_args!("{}", crate::trf(22, "{} needs a value", &[&palabra])));
                return o.fin(shell::RC_FALLO);
            };
            // Se comprueba como lo leerá `fondo`: un texto de una línea con esa clave.
            let linea = alloc::format!("{} = {}\n", clave.to_ascii_lowercase(), v);
            let (prueba, avisos) = ajustes::de_texto(linea.as_bytes());
            if let Some(a) = avisos.first() {
                o.error(format_args!("{}", a));
                return o.fin(shell::RC_FALLO);
            }
            match clave {
                "FIT" => c.ajuste = Ajuste::de_nombre(&v).unwrap_or(prueba.ajuste),
                "TRANSITION" => c.transicion = prueba.transicion,
                "INTERVAL" => c.pase = prueba.pase,
                "EFFECT" => c.efecto = prueba.efecto,
                "CPU" => c.cpu = prueba.cpu,
                _ => c.duracion = prueba.duracion,
            }
        }
        _ => {
            if !ajustes::nombre_vale(&que) {
                o.error(format_args!("{}", crate::trf(225, "{} is not a valid wallpaper (Wallpaper LIST shows the ones there are)", &[&alloc::format!("{:?}", que)])));
                return o.fin(shell::RC_FALLO);
            }
            let camino = ajustes::camino(&que);
            // Desde el Shell, `Home:` es el de la persona; el fondo de escritorio lee el suyo (hoy, el cajón `C` del
            // disco, como el Workbench): si aquí no se ve, se avisa y se pone igual (si no está, `fondo` lo dice y se
            // queda el de antes).
            if !camino.starts_with("animated:") && o.s.mirar(&camino).is_err() {
                di!(o, "{}\n", crate::trf(226, "Warning: {} cannot be seen from here; setting it anyway", &[&camino]));
            }
            // Sin LIGHT ni DARK, para los dos modos; con uno, solo para ese.
            if oscuro || claro {
                c.poner(pantalla.as_deref(), oscuro, &camino);
            } else {
                c.poner_los_dos(pantalla.as_deref(), &camino);
            }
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
