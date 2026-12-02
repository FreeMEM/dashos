//! La letra del anfitrión para los textos nítidos de la caja de Linux (`caja_intuition::nitido`): a 2x o más, los
//! textos de las ventanas Amiga se ven con la letra del sistema, no con topaz ampliada (pedido del usuario: "que las
//! fuentes se integren mejor con el sistema anfitrión").
//!
//! La caja no tiene libc ni lanza procesos (no puede preguntar a fontconfig): busca en los sitios de siempre, primero
//! Noto Sans (la de serie en muchos escritorios), luego DejaVu y Liberation. Se elige a mano con `CAJA_AMIGA_LETRA`,
//! `CAJA_AMIGA_LETRA_GRUESA` y `CAJA_AMIGA_LETRA_FIJA` (caminos de ficheros .ttf u .otf). `CAJA_AMIGA_LETRA=topaz`
//! deja la topaz ampliada, como antes. Sin ninguna, la de DashOS (Roboto, dentro de la caja).

use alloc::boxed::Box;
use alloc::vec::Vec;

use kit::texto::Fuente;

use crate::sys::{self, Camino};

const NORMALES: &[&str] = &[
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
];
const GRUESAS: &[&str] = &[
    "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/google-noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
];
const FIJAS: &[&str] = &[
    "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
    "/usr/share/fonts/google-noto/NotoSansMono-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "/usr/share/fonts/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
];
/// Lo más que se lee de una fuente (las de verdad caben de sobra; una con todo el CJK, no).
const MAX_FUENTE: usize = 16 << 20;

/// Si los textos se ven con la letra del sistema al ampliar (todo menos `CAJA_AMIGA_LETRA=topaz`).
pub fn nitida() -> bool {
    sys::entorno(b"CAJA_AMIGA_LETRA\0") != Some(b"topaz")
}

/// Si las pantallas propias van sueltas (`Compositor::pantallas_sueltas`): sí, salvo `CAJA_AMIGA_PANTALLAS=propias`.
pub fn pantallas_sueltas() -> bool {
    sys::entorno(b"CAJA_AMIGA_PANTALLAS\0") != Some(b"propias")
}

/// El `app_id` de las ventanas (`xdg_toplevel.set_app_id`), para que el escritorio las junte con su lanzador (su
/// icono en el dock): `CAJA_AMIGA_APP_ID` (letras, números, `.`, `-` y `_`; como mucho 64), o "caja-amiga".
pub fn app_id() -> &'static str {
    match sys::entorno(b"CAJA_AMIGA_APP_ID\0").and_then(|v| core::str::from_utf8(v).ok()) {
        Some(s) if !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) => s,
        _ => "caja-amiga",
    }
}

/// Un fichero entero, en memoria para siempre (la fuente vive lo que la caja).
fn leer(camino: &str) -> Option<&'static [u8]> {
    let fd = sys::openat(sys::AT_FDCWD, &Camino::de(camino)?, sys::O_RDONLY, 0).ok()?;
    let mut v = Vec::new();
    let mut buf = [0u8; 65536];
    loop {
        match sys::pread(fd, &mut buf, v.len() as u64) {
            Ok(0) => break,
            Ok(n) if v.len() + n <= MAX_FUENTE => v.extend_from_slice(&buf[..n]),
            _ => {
                sys::close(fd);
                return None;
            }
        }
    }
    sys::close(fd);
    Some(Box::leak(v.into_boxed_slice()))
}

/// La fuente de la variable `var` (un camino) o la primera de `sitios` que se lea.
fn buscar(var: &[u8], sitios: &[&'static str]) -> Option<(Fuente, &'static str)> {
    if let Some(c) = sys::entorno(var).and_then(|c| core::str::from_utf8(c).ok()).filter(|c| c.starts_with('/'))
        && let Some(f) = leer(c).and_then(Fuente::de_bytes)
    {
        return Some((f, "la elegida"));
    }
    sitios.iter().find_map(|c| Some((Fuente::de_bytes(leer(c)?)?, *c)))
}

/// Las tres letras del anfitrión (normal, gruesa y de ancho fijo; la que falte, la de DashOS) y qué se usó, para
/// decirlo.
pub fn del_anfitrion() -> (Fuente, Fuente, Fuente, alloc::string::String) {
    let n = buscar(b"CAJA_AMIGA_LETRA\0", NORMALES);
    let g = buscar(b"CAJA_AMIGA_LETRA_GRUESA\0", GRUESAS);
    let m = buscar(b"CAJA_AMIGA_LETRA_FIJA\0", FIJAS);
    let dicho = alloc::format!(
        "letra del anfitrión: {}; gruesa: {}; fija: {}",
        n.as_ref().map_or("Roboto (de DashOS)", |x| x.1),
        g.as_ref().map_or("Roboto Medium (de DashOS)", |x| x.1),
        m.as_ref().map_or("Roboto Mono (de DashOS)", |x| x.1)
    );
    (
        n.map_or_else(Fuente::regular, |x| x.0),
        g.map_or_else(Fuente::medium, |x| x.0),
        m.map_or_else(Fuente::mono, |x| x.0),
        dicho,
    )
}
