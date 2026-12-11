//! S48: lo que dicen la caja Linux y su agente de los dos mundos de Linux (Arch, con `pacman`, y Flathub, con
//! Flatpak), para `Paq` y Hangar: los resultados de una búsqueda, la lista de lo instalado y cómo va la puesta al día.
//! Lo escribe y lo comprueba la caja (`caja_linux_x86.rs`); lo leen `Paq` y Hangar.
//!
//! - Un resultado de buscar (`PREGUNTA_LINUX` con `PREGUNTA_BUSCAR`), una línea: el mundo (`arch` o `flathub`), el
//!   nombre (de Flathub, su identificador: `org.gnome.Calculator`), la versión, lo que se ve, la descripción y si está
//!   instalado (`1` o `0`), separados por tabuladores.
//! - Un paquete instalado (`PAQUETES_LINUX`), una línea: nombre, versión y, si es de Flathub, `flathub` (sin nada,
//!   de Arch: así eran las listas de antes).
//! - Cómo va (`PREGUNTA_ESTADO`): líneas de palabras separadas por espacios, [`Estado`].
//!
//! Sin `alloc` ni nada del sistema: se prueba en el PC con `rustc --edition 2024 --test usuario/src/mundos_linux.rs`.

#[cfg(test)]
#[path = "tanda.rs"]
#[allow(dead_code)]
mod tanda;
#[cfg(not(test))]
use crate::tanda;

/// De dónde es un paquete de Linux.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mundo {
    Arch,
    Flathub,
}

impl Mundo {
    /// Como se escribe en las líneas.
    pub fn palabra(self) -> &'static str {
        match self {
            Mundo::Arch => "arch",
            Mundo::Flathub => "flathub",
        }
    }
    /// Como se enseña.
    pub fn nombre(self) -> &'static str {
        match self {
            Mundo::Arch => "Arch",
            Mundo::Flathub => "Flathub",
        }
    }
    fn de(p: &str) -> Option<Mundo> {
        match p {
            "arch" => Some(Mundo::Arch),
            "flathub" => Some(Mundo::Flathub),
            _ => None,
        }
    }
}

/// Lo más que miden la versión, lo que se ve y la descripción.
pub const MAX_VERSION: usize = 64;
pub const MAX_NOMBRE: usize = 80;
pub const MAX_DESCRIPCION: usize = 200;
/// Resultados como mucho en una búsqueda (40 de cada mundo, como el agente).
pub const MAX_RESULTADOS: usize = 80;

/// Un resultado de buscar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resultado<'a> {
    pub mundo: Mundo,
    pub id: &'a str,
    pub version: &'a str,
    pub nombre: &'a str,
    pub descripcion: &'a str,
    pub instalado: bool,
}

fn texto_limpio(t: &str, tope: usize) -> bool {
    t.len() <= tope && !t.chars().any(char::is_control)
}

fn version_limpia(v: &str) -> bool {
    !v.is_empty() && v.len() <= MAX_VERSION && v.bytes().all(|c| c.is_ascii_graphic())
}

/// Si `id` vale como nombre de un paquete del mundo `m`.
pub fn nombre_vale(m: Mundo, id: &str) -> bool {
    match m {
        Mundo::Arch => tanda::palabra_de_pacman(id),
        Mundo::Flathub => tanda::id_de_flathub(id),
    }
}

/// Lee una línea de resultado. `None` si no vale (la caja no la pasa).
pub fn resultado(l: &str) -> Option<Resultado<'_>> {
    let mut p = l.split('\t');
    let r = Resultado {
        mundo: Mundo::de(p.next()?)?,
        id: p.next()?,
        version: p.next()?,
        nombre: p.next()?,
        descripcion: p.next()?,
        instalado: match p.next()? {
            "1" => true,
            "0" => false,
            _ => return None,
        },
    };
    (p.next().is_none()
        && nombre_vale(r.mundo, r.id)
        && version_limpia(r.version)
        && texto_limpio(r.nombre, MAX_NOMBRE)
        && texto_limpio(r.descripcion, MAX_DESCRIPCION))
    .then_some(r)
}

/// Un paquete instalado en la caja.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paquete<'a> {
    pub nombre: &'a str,
    pub version: &'a str,
    pub mundo: Mundo,
}

/// Lee una línea de la lista de lo instalado. `None` si no vale.
pub fn paquete(l: &str) -> Option<Paquete<'_>> {
    let mut p = l.split('\t');
    let (nombre, version) = (p.next()?, p.next()?);
    let mundo = match p.next() {
        None => Mundo::Arch,
        Some(m) => Mundo::de(m)?,
    };
    (p.next().is_none() && !nombre.is_empty() && nombre.len() <= 128 && nombre.bytes().all(|c| c.is_ascii_graphic()) && version_limpia(version))
        .then_some(Paquete { nombre, version, mundo })
}

/// Si un programa de Flathub se llama justo `t` (en minúsculas): su identificador, su última parte o lo que se ve
/// (`gimp` es `org.gimp.GIMP`; `calculator`, `org.gnome.Calculator`).
pub fn casa_flathub(t: &str, id: &str, nombre: &str) -> bool {
    id.eq_ignore_ascii_case(t) || id.rsplit('.').next().is_some_and(|u| u.eq_ignore_ascii_case(t)) || nombre.eq_ignore_ascii_case(t)
}

/// La instantánea de la caja, como la dice la caja.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Instantanea {
    /// No se sabe (la caja no lo dijo).
    #[default]
    NoSe,
    /// El disco no tiene sitio para instantáneas.
    SinSitio,
    Ninguna,
    /// La hay, de esa fecha (segundos desde 1970).
    Tomada(u64),
    /// La hubo, pero la zona de copias se llenó.
    Llena,
}

/// Lo último que se pidió volver.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Vuelta {
    #[default]
    Nada,
    /// Hecho, con cuántos trozos volvieron.
    Hecha(u64),
    /// Se hará al arrancar DashOS otra vez (Linux estaba en marcha).
    AlArrancar,
    Fallo,
}

/// Cómo va: la puesta al día (cuántas se pidieron, cuál acabó la última y lo que dio cada gestor: -1 si no se sabe o
/// no hay Flatpak) y la instantánea. Líneas: `upgrade <pedidas> <acabada> <pacman> <flatpak>`, `snapshot <none|nospace|
/// full|unknown|taken> [fecha]` y `rollback <none|done N|pending|failed>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Estado {
    pub pedidas: u64,
    pub acabada: u64,
    pub pacman: i32,
    pub flatpak: i32,
    pub instantanea: Instantanea,
    pub vuelta: Vuelta,
}

impl Estado {
    pub fn escribir(&self, f: &mut impl core::fmt::Write) -> core::fmt::Result {
        writeln!(f, "upgrade {} {} {} {}", self.pedidas, self.acabada, self.pacman, self.flatpak)?;
        match self.instantanea {
            Instantanea::NoSe => writeln!(f, "snapshot unknown")?,
            Instantanea::SinSitio => writeln!(f, "snapshot nospace")?,
            Instantanea::Ninguna => writeln!(f, "snapshot none")?,
            Instantanea::Llena => writeln!(f, "snapshot full")?,
            Instantanea::Tomada(t) => writeln!(f, "snapshot taken {}", t)?,
        }
        match self.vuelta {
            Vuelta::Nada => writeln!(f, "rollback none"),
            Vuelta::Hecha(n) => writeln!(f, "rollback done {}", n),
            Vuelta::AlArrancar => writeln!(f, "rollback pending"),
            Vuelta::Fallo => writeln!(f, "rollback failed"),
        }
    }

    /// Lo lee; lo que no entienda se queda como de serie.
    pub fn de_texto(t: &str) -> Estado {
        let mut e = Estado { pacman: -1, flatpak: -1, ..Estado::default() };
        for l in t.lines() {
            let p: [Option<&str>; 5] = {
                let mut it = l.split(' ');
                core::array::from_fn(|_| it.next())
            };
            let n = |x: Option<&str>| x.and_then(|x| x.parse::<u64>().ok());
            let c = |x: Option<&str>| x.and_then(|x| x.parse::<i32>().ok()).unwrap_or(-1);
            match p {
                [Some("upgrade"), a, b, x, y] => {
                    e.pedidas = n(a).unwrap_or(0);
                    e.acabada = n(b).unwrap_or(0);
                    e.pacman = c(x);
                    e.flatpak = c(y);
                }
                [Some("snapshot"), Some(q), f, ..] => {
                    e.instantanea = match q {
                        "nospace" => Instantanea::SinSitio,
                        "none" => Instantanea::Ninguna,
                        "full" => Instantanea::Llena,
                        "taken" => Instantanea::Tomada(n(f).unwrap_or(0)),
                        _ => Instantanea::NoSe,
                    }
                }
                [Some("rollback"), Some(q), x, ..] => {
                    e.vuelta = match q {
                        "done" => Vuelta::Hecha(n(x).unwrap_or(0)),
                        "pending" => Vuelta::AlArrancar,
                        "failed" => Vuelta::Fallo,
                        _ => Vuelta::Nada,
                    }
                }
                _ => {}
            }
        }
        e
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn resultados() {
        let r = resultado("flathub\torg.gimp.GIMP\t3.2.8\tGNU Image Manipulation Program\tHigh-end image creation\t0").unwrap();
        assert_eq!((r.mundo, r.id, r.instalado), (Mundo::Flathub, "org.gimp.GIMP", false));
        let r = resultado("arch\tgimp\t3.2.8-2\tgimp\t\t1").unwrap();
        assert!(r.instalado && r.descripcion.is_empty());
        for malo in [
            "",
            "debian\tgimp\t1\tgimp\tx\t0",
            "arch\tGimp\t1\tgimp\tx\t0",
            "arch\tgimp\t\tgimp\tx\t0",
            "arch\tgimp\t1 2\tgimp\tx\t0",
            "arch\tgimp\t1\tgimp\tx\t2",
            "arch\tgimp\t1\tgimp\tx\t0\textra",
            "arch\tgimp\t1\tgimp\tx\u{1b}[31m\t0",
            "flathub\tgimp\t1\tgimp\tx\t0",
            "flathub\torg.gimp.GIMP;rm\t1\tgimp\tx\t0",
        ] {
            assert!(resultado(malo).is_none(), "{malo:?}");
        }
    }

    #[test]
    fn paquetes() {
        assert_eq!(paquete("firefox\t162.0-1"), Some(Paquete { nombre: "firefox", version: "162.0-1", mundo: Mundo::Arch }));
        assert_eq!(paquete("org.gnome.Calculator\t51.1\tflathub").unwrap().mundo, Mundo::Flathub);
        assert!(paquete("x\t1\tdebian").is_none() && paquete("x").is_none() && paquete("x\t1\tflathub\ty").is_none());
    }

    #[test]
    fn casar_flathub() {
        assert!(casa_flathub("gimp", "org.gimp.GIMP", "GNU Image Manipulation Program"));
        assert!(casa_flathub("calculadora", "org.gnome.Calculator", "Calculadora"));
        assert!(casa_flathub("org.gnome.calculator", "org.gnome.Calculator", "x"));
        assert!(!casa_flathub("gim", "org.gimp.GIMP", "GIMP Manual"));
    }

    #[test]
    fn estado_de_ida_y_vuelta() {
        let e = Estado { pedidas: 3, acabada: 2, pacman: 0, flatpak: -1, instantanea: Instantanea::Tomada(1_765_000_000), vuelta: Vuelta::Hecha(17) };
        let mut t = std::string::String::new();
        e.escribir(&mut t).unwrap();
        assert_eq!(Estado::de_texto(&t), e);
        for v in [Vuelta::Nada, Vuelta::AlArrancar, Vuelta::Fallo] {
            for i in [Instantanea::NoSe, Instantanea::SinSitio, Instantanea::Ninguna, Instantanea::Llena] {
                let e = Estado { vuelta: v, instantanea: i, ..e };
                let mut t = std::string::String::new();
                e.escribir(&mut t).unwrap();
                assert_eq!(Estado::de_texto(&t), e);
            }
        }
        // Basura: lo de serie.
        let d = Estado::de_texto("upgrade x y\nsnapshot\n\u{0}\nrollback done\n");
        assert_eq!((d.pedidas, d.pacman, d.instantanea, d.vuelta), (0, -1, Instantanea::NoSe, Vuelta::Hecha(0)));
    }
}
