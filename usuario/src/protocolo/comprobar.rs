//! El protocolo del comprobador aparte (A15 de `docs/REVISION_LOOP.md`): el canal "comprobar", que sirve `comprobador`
//! y del que solo tiene llave `sesiones` (las acciones de administrador). Cada petición trae una llave: por dónde
//! contestar.
//!
//! Petición: `COMPROBAR` (u32) y opciones (u32; bit 0, leer también los datos). El comprobador sujeta el disco en el
//! servicio de archivos, recorre la foto con RedoxFS y la suelta: el servicio no se para mientras tanto.
//! Respuesta, 24 bytes: estado (i32, los de `archivos`), 4 de relleno, problemas hallados (u64) y KB ocupados (u64).
//! `LLENO`: el servicio soltó el disco por falta de sitio a medias; no se sabe nada, hay que repetirlo.

//!
//! Petición `REPARAR` (u32) y el número de un plan (u32): lo de `dashfs::bad`, para un sector que el disco no devuelve
//! nunca. Con 0, el comprobador busca los que fallan (sin parar el servicio) y le pide a `archivos` qué se perdería;
//! con un número, los busca otra vez y se lo manda hacer, si el plan sigue siendo ese. Respuesta, los mismos 24 bytes:
//! estado, 4 de relleno, el número del plan (0, el disco está bien) o, al reparar, los problemas que quedan (u64), y las
//! pérdidas (u64). Con ella, si la hay, una memoria solo para leer con la lista de `archivos::REPARAR`: su largo (u32) y
//! el texto.

pub const COMPROBAR: u32 = 1;
pub const REPARAR: u32 = 2;
/// Lo que cabe en la memoria de la lista, con su largo.
pub const MAX_LISTA: usize = 64 * 1024;
pub const CON_DATOS: u32 = 1;
