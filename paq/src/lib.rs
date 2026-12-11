//! Paq, el gestor de paquetes de DashOS (`docs/diseño/S8-paquetes.md`; bitácora en `docs/bitacoras/paq.md`).
//!
//! Lo que no toca el disco (huellas, firmas, gzip, tar, el índice, los ficheros de texto) va en sus módulos; lo que sí,
//! en `motor`, sobre el rasgo `Disco`: así lo mismo sirve para la orden `Paq` (lo de cada usuario, en `Home:Packages`),
//! para el servicio `paq` (lo de todos, en `Packages:`) y para las pruebas del PC, con un disco en memoria que se puede
//! cortar en cualquier paso.
//!
//! El formato de paquetes 2 (versiones, requisitos, manifiesto, resolutor y comprobador de planes) es `pkg2`, de Hangar.
//!
//! Las pruebas, en el PC: `cargo test` en `paq/` (antes, `tools/traer_pkg2.sh`).

#![no_std]
extern crate alloc;
#[cfg(test)]
extern crate std;

pub mod cambio;
pub mod config;
pub mod disco;
pub mod fallo;
pub mod ficha;
pub mod firma;
pub mod generacion;
pub mod gz;
pub mod http;
pub mod huella;
pub mod indice;
pub mod motor;
pub mod reconocer;
pub mod sistema;
pub mod tar;
pub mod texto;
pub mod textos;

pub use fallo::Fallo;

/// La arquitectura de los paquetes nativos (formato 2, sección 3): la de la máquina en que corre Paq. Las pruebas del
/// PC (`cargo test`, en x86-64) hacen como si fuera ARM, que es lo que traen sus repositorios de prueba.
pub const ARQUITECTURA: &str = if cfg!(all(target_arch = "x86_64", not(test))) { "x86_64-dashos" } else { "aarch64-dashos" };

/// S48, punto 7 (S8, "Programas Amiga"): la arquitectura de los programas Amiga. Cada repositorio puede tener también
/// su índice `<url>/m68k-amigaos/index.gz` (formato 2, sección 5: "DashOS lee también el índice `m68k-amigaos`"), y lo
/// suyo va a `Packages:Amiga/<cajón>`, para la caja Amiga.
pub const ARQ_AMIGA: &str = "m68k-amigaos";
