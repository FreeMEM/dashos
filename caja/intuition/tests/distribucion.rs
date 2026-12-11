//! La distribución del teclado de DashOS en la caja (pruebas de uso, 2026-12-11): con la española, Mayúsculas+. da ":"
//! y Mayúsculas+7 da "/" (antes, ">" y "&", los de EE. UU.), AltGr+2 da "@", la ñ va con Bloq Mayús, y lo que no está
//! en la tabla (Retroceso, el teclado numérico) sigue como siempre. En su propio binario: la distribución es global.

use caja_intuition::estructuras::ie;
use caja_intuition::teclado::{Calificadores, caracter_por_defecto, poner_distribucion};

fn con(bits: u16) -> Calificadores {
    Calificadores { bits }
}

#[test]
fn la_espanola_escribe_sus_signos() {
    // Sin poner nada, la de EE. UU.
    assert_eq!(caracter_por_defecto(52, con(ie::LSHIFT)), Some(b'>'));
    let latin1 = |ch: char| if (ch as u32) <= 0xFF { ch as u8 } else { 0 };
    poner_distribucion(kit::teclado::ES.teclas().map(|(e, s, _)| (e, s.map(latin1))));
    assert_eq!(caracter_por_defecto(52, con(ie::LSHIFT)), Some(b':'));
    assert_eq!(caracter_por_defecto(8, con(ie::LSHIFT)), Some(b'/'));
    assert_eq!(caracter_por_defecto(3, con(ie::RALT)), Some(b'@'));
    assert_eq!(caracter_por_defecto(39, con(0)), Some(0xF1)); // ñ
    assert_eq!(caracter_por_defecto(39, con(ie::CAPSLOCK)), Some(0xD1)); // Ñ
    assert_eq!(caracter_por_defecto(86, con(0)), Some(b'<'));
    assert_eq!(caracter_por_defecto(16, con(0)), Some(b'q'));
    assert_eq!(caracter_por_defecto(16, con(ie::CONTROL)), Some(0x11));
    assert_eq!(caracter_por_defecto(14, con(0)), Some(0x08));
    assert_eq!(caracter_por_defecto(79, con(0)), Some(b'1'));
    // El euro no está en Latin-1: no da nada.
    assert_eq!(caracter_por_defecto(18, con(ie::RALT)), None);
}
