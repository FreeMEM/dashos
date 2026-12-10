//! S56, paso 1a (lo pidió el usuario, 2026-12-09): la primera pantalla del pendrive en vivo, antes de todo: el idioma y
//! el teclado, con una línea para probarlo. Vale para usar DashOS en vivo y es lo que se instala después (la ventana
//! "Instalar DashOS" lo lee de `sesiones`, `IDIOMA_SISTEMA`). La enseña `guardian` una vez por arranque, antes de la
//! pantalla de entrada, con una superficie de bloqueo propia: lo elegido se lo pide a `sesiones`
//! (`PONER_IDIOMA_SISTEMA`), que lo escribe en `SYS:Prefs/Env-Archive/Sys` y le dice el teclado al compositor.
//!
//! Los pasos son los de `asistente.rs` (la Bienvenida de mañana los reutiliza). Sus textos van en inglés, el idioma de
//! serie: `guardian` no lee catálogos (no tiene el servicio de archivos); los nombres de los idiomas y de los teclados
//! van en el suyo.

use crate::ajustes;
use crate::asistente::{Letras, PasoIdioma, Toque};
use crate::ventana_cliente::*;
use alloc::string::String;
use alloc::vec::Vec;
use dashos::println;
use kit::lienzo::{Lienzo, Rect};
use kit::tema::Tema;
use kit::teclado::{Tecla, Teclado};
use kit::texto::Fuente;
use wayland::tablas::{ext_session_lock_manager_v1, ext_session_lock_surface_v1, ext_session_lock_v1, wl_callback, wl_compositor, wl_display, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface};
use wayland::Escritor;

/// Lo que dice `sesiones` del idioma del sistema: (en vivo, ya elegido, idioma, teclado, idiomas con catálogo).
pub fn idioma_sistema(sesiones: u32) -> Option<(bool, bool, String, String, Vec<String>)> {
    use dashos::protocolo::sesiones::{IDIOMA_SISTEMA, MAX_IDIOMA_SISTEMA};
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 16 + MAX_IDIOMA_SISTEMA];
    let n = if dashos::canal_escribir(sesiones, &IDIOMA_SISTEMA.to_le_bytes(), &[suyo]) == 0 { dashos::canal_leer_plazo(lectura, &mut r, &mut [], 3_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    if n < 16 || r[0..4] != [0; 4] {
        return None;
    }
    let palabra = |i: usize| u32::from_le_bytes(r[i..i + 4].try_into().unwrap());
    let largo = (palabra(12) as usize).min(n as usize - 16);
    let t = core::str::from_utf8(&r[16..16 + largo]).ok()?;
    let (mut idioma, mut teclado, mut idiomas) = (String::from(ajustes::IDIOMA_DE_SERIE), String::from("es"), Vec::new());
    for l in t.lines() {
        match l.split_once(' ') {
            Some(("idioma", v)) => idioma = String::from(v),
            Some(("teclado", v)) => teclado = String::from(v),
            Some(("idiomas", v)) => idiomas = v.split(',').filter(|x| !x.is_empty()).map(String::from).collect(),
            _ => {}
        }
    }
    Some((palabra(4) == 1, palabra(8) == 1, idioma, teclado, idiomas))
}

/// `PONER_IDIOMA_SISTEMA` a `sesiones`: el estado.
fn poner(sesiones: u32, idioma: &str, teclado: &str) -> i32 {
    use dashos::protocolo::sesiones::PONER_IDIOMA_SISTEMA;
    let t = alloc::format!("idioma {}\nteclado {}\n", idioma, teclado);
    let mut m = Vec::with_capacity(8 + t.len());
    m.extend_from_slice(&PONER_IDIOMA_SISTEMA.to_le_bytes());
    m.extend_from_slice(&(t.len() as u32).to_le_bytes());
    m.extend_from_slice(t.as_bytes());
    let (lectura, suyo) = dashos::canal_crear();
    let mut r = [0u8; 4];
    let n = if dashos::canal_escribir(sesiones, &m, &[suyo]) == 0 { dashos::canal_leer_plazo(lectura, &mut r, &mut [], 5_000_000).0 } else { -1 };
    dashos::cerrar(lectura);
    if n == 4 { i32::from_le_bytes(r) } else { i32::MIN }
}

/// Lo que se puede tocar en la pantalla: lo de los pasos y el botón de seguir.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Zona {
    Paso(Toque),
    Seguir,
}

/// Dibuja la pantalla entera: el fondo, la tarjeta con el título, el paso y el botón. Lo que se puede tocar.
fn dibujar(px: &mut [u32], ancho: i32, alto: i32, paso: &mut PasoIdioma, f: &mut Letras, t: &Tema, encima: Option<Zona>) -> Vec<(Rect, Zona)> {
    let mut l = Lienzo::new(px, ancho, alto, ancho as usize);
    let todo = Rect::new(0, 0, ancho, alto);
    l.borrar(todo, t.variante_superficie);
    let (w, h) = ((ancho - 64).min(820), (alto - 64).min(600));
    let tarjeta = Rect::new((ancho - w) / 2, (alto - h) / 2, w, h);
    l.sombra(tarjeta, 28, 4, 0, 24, 60);
    l.redondeado(tarjeta, 28, t.superficie);
    let (x, mut y) = (tarjeta.x + 40, tarjeta.y + 56);
    f.medium.dibujar(&mut l, x, y, "DashOS", 15, t.primario);
    y += 40;
    f.regular.dibujar(&mut l, x, y, PasoIdioma::titulo(), 30, t.sobre_superficie);
    y += 30;
    f.regular.dibujar(&mut l, x, y, PasoIdioma::subtitulo(), 15, t.sobre_variante_superficie);
    y += 24;
    let boton = Rect::new(tarjeta.x + w - 40 - 160, tarjeta.y + h - 40 - 44, 160, 44);
    let zona_paso = Rect::new(x, y, w - 80, boton.y - 16 - y);
    let sobre = match encima {
        Some(Zona::Paso(t)) => Some(t),
        _ => None,
    };
    let mut zonas: Vec<(Rect, Zona)> = paso.dibujar(&mut l, f, t, zona_paso, sobre).into_iter().map(|(r, z)| (r, Zona::Paso(z))).collect();
    let color = if encima == Some(Zona::Seguir) { kit::tema::con_opacidad(t.primario, 0xe0) } else { t.primario };
    l.redondeado(boton, boton.h / 2, color);
    let texto = kit::textos::tr(63, "Continue");
    let m = f.medium.medir(texto, 15).ancho;
    f.medium.dibujar(&mut l, boton.x + (boton.w - m) / 2, boton.y + 28, texto, 15, t.sobre_primario);
    zonas.push((boton, Zona::Seguir));
    zonas
}

/// La primera pantalla, si toca: en el pendrive en vivo y sin elegir aún en este arranque. Devuelve si se enseñó.
pub fn si_toca(sesiones: u32) -> bool {
    let Some((vivo, elegido, idioma, teclado, idiomas)) = idioma_sistema(sesiones) else {
        println!("  [guardian] primera pantalla: sesiones no dice el idioma del sistema: no se enseña");
        return false;
    };
    if !vivo || elegido {
        return false;
    }
    let mut paso = PasoIdioma::nuevo(ajustes::idiomas(&idiomas.iter().map(|s| s.as_str()).collect::<Vec<_>>()), &idioma, Some(&teclado));
    println!("  [guardian] primera pantalla: idioma {} y teclado {}; idiomas: {}", idioma, teclado, paso.idiomas.join(", "));
    match pantalla(&mut paso) {
        Some(()) => {
            let r = poner(sesiones, paso.idioma(), paso.teclado());
            println!("  [guardian] primera pantalla: elegidos idioma {} y teclado {} ({})", paso.idioma(), paso.teclado(), r);
        }
        None => println!("  [guardian] primera pantalla: no se pudo enseñar"),
    }
    paso.prueba.borrar();
    dashos::canal_escribir(VENTANAS, &[wayland::canal::TROZO_ADIOS], &[]);
    true
}

fn pantalla(paso: &mut PasoIdioma) -> Option<()> {
    const SALIDA: u32 = 20;
    const GESTOR: u32 = 21;
    const CERROJO: u32 = 22;
    const SUP_BLOQUEO: u32 = 23;
    let mut c = Cliente::conectar()?;
    let globales = c.globales()?;
    let global = |n: &str| globales.iter().find(|g| g.1 == n).map(|g| g.0);
    let (Some(gc), Some(gs), Some(ga), Some(go), Some(gl)) = (global("wl_compositor"), global("wl_shm"), global("wl_seat"), global("wl_output"), global("ext_session_lock_manager_v1")) else {
        return None;
    };
    let mut e = Escritor::new();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gc).texto(Some("wl_compositor")).uint(6).uint(COMPOSITOR).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gs).texto(Some("wl_shm")).uint(1).uint(SHM).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(ga).texto(Some("wl_seat")).uint(7).uint(ASIENTO).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(go).texto(Some("wl_output")).uint(4).uint(SALIDA).fin();
    e.empezar(REGISTRO, wl_registry::req::BIND).uint(gl).texto(Some("ext_session_lock_manager_v1")).uint(1).uint(GESTOR).fin();
    e.empezar(ASIENTO, wl_seat::req::GET_KEYBOARD).uint(TECLADO).fin();
    e.empezar(ASIENTO, wl_seat::req::GET_POINTER).uint(PUNTERO).fin();
    e.empezar(GESTOR, ext_session_lock_manager_v1::req::LOCK).uint(CERROJO).fin();
    e.empezar(COMPOSITOR, wl_compositor::req::CREATE_SURFACE).uint(SUPERFICIE).fin();
    e.empezar(CERROJO, ext_session_lock_v1::req::GET_LOCK_SURFACE).uint(SUP_BLOQUEO).uint(SUPERFICIE).uint(SALIDA).fin();
    c.mandar(&e);
    let tema = Tema::OSCURO;
    let (mut regular, mut medium) = (Fuente::regular(), Fuente::medium());
    let mut teclado = Teclado::con(kit::teclado::mapa(paso.teclado()).unwrap_or(kit::teclado::MAPAS[0]));
    let (mut ancho, mut alto, mut memoria) = (0i32, 0i32, 0u32);
    let (mut rx, mut ry) = (-1i32, -1i32);
    let mut zonas: Vec<(Rect, Zona)> = Vec::new();
    let mut encima: Option<Zona> = None;
    let mut dicho = String::new();
    let mut hecho = false;
    let zona_en = |zonas: &[(Rect, Zona)], x: i32, y: i32| zonas.iter().find(|(r, _)| r.contiene(x, y)).map(|(_, z)| *z);
    while !hecho {
        let Some((o, orden, cuerpo)) = c.evento() else { break };
        let palabra = |k: usize| cuerpo.get(4 * k..4 * k + 4).map_or(0, |x| u32::from_le_bytes(x.try_into().unwrap()));
        let mut repintar = false;
        let mut pulsado: Option<Zona> = None;
        match (o, orden) {
            (SUP_BLOQUEO, ext_session_lock_surface_v1::ev::CONFIGURE) => {
                let mut e = Escritor::new();
                e.empezar(SUP_BLOQUEO, ext_session_lock_surface_v1::req::ACK_CONFIGURE).uint(palabra(0)).fin();
                if memoria == 0 {
                    (ancho, alto) = (palabra(1) as i32, palabra(2) as i32);
                    let tamano = (ancho * alto * 4) as usize;
                    let m = dashos::memoria_crear(tamano);
                    if (m as i32) <= 0 || dashos::memoria_proyectar(m as u32, VA, true) != 0 {
                        return None;
                    }
                    memoria = m as u32;
                    let copia = dashos::llave_duplicar(memoria, dashos::LEER | dashos::TRANSFERIR, 0);
                    e.empezar(SHM, wl_shm::req::CREATE_POOL).uint(POOL).llave(copia as u32).int(tamano as i32).fin();
                    e.empezar(POOL, wl_shm_pool::req::CREATE_BUFFER).uint(BUFER).int(0).int(ancho).int(alto).int(ancho * 4).uint(0).fin();
                }
                c.mandar(&e);
                repintar = true;
            }
            (TECLADO, wl_keyboard::ev::KEYMAP) => {
                if let Some(l) = c.juntador.tomar_llave() {
                    if let Some(Some(m)) = con_mapa_de_teclado(l, palabra(1), kit::teclado::mapa_de_xkb) {
                        // El del compositor solo manda hasta que se elige otro aquí.
                        if m.nombre == paso.teclado() {
                            teclado.cambiar(m);
                        }
                    }
                }
            }
            (TECLADO, wl_keyboard::ev::KEY) => {
                if let Some(t) = teclado.tecla(palabra(2), palabra(3) == 1) {
                    if t == Tecla::Intro {
                        pulsado = Some(Zona::Seguir);
                    } else {
                        let (_, tec, _) = paso.tecla(t);
                        if tec {
                            if let Some(m) = kit::teclado::mapa(paso.teclado()) {
                                teclado.cambiar(m);
                            }
                        }
                        repintar = true;
                    }
                }
            }
            (PUNTERO, wl_pointer::ev::ENTER) => (rx, ry) = ((palabra(2) as i32) >> 8, (palabra(3) as i32) >> 8),
            (PUNTERO, wl_pointer::ev::MOTION) => (rx, ry) = ((palabra(1) as i32) >> 8, (palabra(2) as i32) >> 8),
            (PUNTERO, wl_pointer::ev::BUTTON) if palabra(2) == 0x110 && palabra(3) == 1 => pulsado = zona_en(&zonas, rx, ry),
            (1, wl_display::ev::ERROR) => return None,
            _ => {}
        }
        match pulsado {
            Some(Zona::Seguir) => hecho = true,
            Some(Zona::Paso(t)) => {
                let (_, tec) = paso.tocar(t);
                if tec {
                    if let Some(m) = kit::teclado::mapa(paso.teclado()) {
                        teclado.cambiar(m);
                    }
                }
                println!("  [guardian] primera pantalla: {} (idioma {}, teclado {})", t.nombre(), paso.idioma(), paso.teclado());
                repintar = true;
            }
            None => {}
        }
        let sobre = zona_en(&zonas, rx, ry);
        if sobre != encima {
            encima = sobre;
            repintar = true;
        }
        if repintar && memoria != 0 && !hecho {
            // SAFETY: la memoria de la pantalla, proyectada en `VA` con `ancho` × `alto` píxeles.
            let px = unsafe { core::slice::from_raw_parts_mut(VA as *mut u32, (ancho * alto) as usize) };
            let mut f = Letras { regular: &mut regular, medium: &mut medium };
            zonas = dibujar(px, ancho, alto, paso, &mut f, &tema, encima);
            let mut e = Escritor::new();
            e.empezar(SUPERFICIE, wl_surface::req::ATTACH).uint(BUFER).int(0).int(0).fin();
            e.empezar(SUPERFICIE, wl_surface::req::DAMAGE).int(0).int(0).int(ancho).int(alto).fin();
            e.empezar(SUPERFICIE, wl_surface::req::COMMIT).fin();
            c.mandar(&e);
            // Para las pruebas: dónde está lo que se puede tocar (la pantalla entera, desde su esquina), cuando cambia.
            let lista: Vec<String> = zonas
                .iter()
                .map(|(r, z)| {
                    let n = match z {
                        Zona::Seguir => String::from("seguir"),
                        Zona::Paso(t) => t.nombre(),
                    };
                    alloc::format!("{} en ({}, {})", n, r.x + r.w / 2, r.y + r.h / 2)
                })
                .collect();
            let ahora = lista.join(", ");
            if ahora != dicho {
                println!("  [guardian] primera pantalla pintada: {}", ahora);
                dicho = ahora;
            }
        }
    }
    let mut e = Escritor::new();
    e.empezar(SUP_BLOQUEO, ext_session_lock_surface_v1::req::DESTROY).fin();
    e.empezar(SUPERFICIE, wl_surface::req::DESTROY).fin();
    e.empezar(CERROJO, ext_session_lock_v1::req::UNLOCK_AND_DESTROY).fin();
    e.empezar(1, wl_display::req::SYNC).uint(SYNC).fin();
    c.mandar(&e);
    while let Some((o, orden, _)) = c.evento() {
        if o == SYNC && orden == wl_callback::ev::DONE {
            break;
        }
    }
    dashos::memoria_quitar(VA);
    if memoria != 0 {
        dashos::cerrar(memoria);
    }
    hecho.then_some(())
}
