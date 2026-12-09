//! Las órdenes de base de `SYS:C`: cada una en su módulo, con su `principal`. Se reparten de dos formas
//! (`docs/bitacoras/shell-nativa.md`, "Dónde están las órdenes"): juntas en un programa (`SYS:C/Commands`, que hace la
//! que le diga quien lo lanza) o cada una en el suyo (`src/bin/sueltas/`).

use crate::Orden;

pub mod abrir;
pub mod administrar;
pub mod ajuste;
pub mod ask;
pub mod assign;
pub mod cd;
pub mod copy;
pub mod date;
pub mod delete;
pub mod dir;
pub mod echo;
pub mod filenote;
pub mod fondo;
pub mod info;
/// S32: el instalador (solo en vivo).
pub mod instalar;
pub mod list;
pub mod makedir;
pub mod permiso;
pub mod protect;
pub mod registro;
pub mod rename;
pub mod type_;
pub mod usuario;
pub mod version;
pub mod wait;

/// Las órdenes por su nombre (sin distinguir mayúsculas al buscar).
pub const BASE: &[(&str, fn(&mut Orden) -> u64)] = &[
    ("Admin", administrar::principal),
    ("Ask", ask::principal),
    ("Assign", assign::principal),
    ("Cd", cd::principal),
    ("Copy", copy::principal),
    ("Date", date::principal),
    ("Delete", delete::principal),
    ("Dir", dir::principal),
    ("Echo", echo::principal),
    ("Filenote", filenote::principal),
    ("Info", info::principal),
    ("Install", instalar::principal),
    ("List", list::principal),
    ("Log", registro::principal),
    ("MakeDir", makedir::principal),
    ("Open", abrir::principal),
    ("Permission", permiso::principal),
    ("Protect", protect::principal),
    ("Rename", rename::principal),
    ("Setting", ajuste::principal),
    ("Type", type_::principal),
    ("User", usuario::principal),
    ("Version", version::principal),
    ("Wait", wait::principal),
    ("Wallpaper", fondo::principal),
];

/// Sus nombres, sin las funciones: para quien solo quiere saber si una orden es de base (el Shell, que no las lleva
/// dentro).
pub const NOMBRES: &[&str] = &["Admin", "Ask", "Assign", "Cd", "Copy", "Date", "Delete", "Dir", "Echo", "Filenote", "Info", "Install", "List", "Log", "MakeDir", "Open", "Permission", "Protect", "Rename", "Setting", "Type", "User", "Version", "Wait", "Wallpaper"];

/// Si `nombre` es una orden de base.
pub fn es_de_base(nombre: &str) -> bool {
    NOMBRES.iter().any(|n| n.eq_ignore_ascii_case(nombre))
}

/// La orden de base que se llama `nombre`: su nombre bien escrito y su función.
pub fn buscar(nombre: &str) -> Option<(&'static str, fn(&mut Orden) -> u64)> {
    BASE.iter().find(|(n, _)| n.eq_ignore_ascii_case(nombre)).copied()
}
