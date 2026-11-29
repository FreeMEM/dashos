//! La cadena de entrada de input.device (`entrada.rs`): con `retener_entrada`, los eventos del compositor esperan en
//! `tomar_entrada`; `como_input_event` da los `InputEvent` (el ratón como lo que se movió desde el (0, 0) de la
//! superficie o desde la última vez, los botones y las teclas con su código del Amiga) y `botones_raton` los botones
//! tal como están.

mod comun;

use caja_intuition::compositor::{BTN_LEFT, Evento};
use caja_intuition::entrada::{EventoEntrada, IECLASS_RAWKEY, IECLASS_RAWMOUSE, RELATIVEMOUSE};
use caja_intuition::estructuras::{ie, wa};
use comun::*;

#[test]
fn eventos_para_la_cadena() {
    let mut c = caja();
    let t = reservar(&mut c, 40);
    for (k, (a, b)) in [(wa::WIDTH, 200u32), (wa::HEIGHT, 100)].iter().enumerate() {
        e32(&mut c, t + 8 * k as u32, *a);
        e32(&mut c, t + 8 * k as u32 + 4, *b);
    }
    let w = i(&mut c, "OpenWindowTagList", &[], &[0, t]);
    assert_ne!(w, 0, "{:?}", c.1.avisos());
    let s = c.1.superficie(w).unwrap();
    c.1.retener_entrada(&mut c.0, true);
    c.1.comp.meter(s, Evento::Raton { x: 10, y: 20 });
    c.1.comp.meter(s, Evento::Raton { x: 13, y: 18 });
    c.1.comp.meter(s, Evento::Boton { boton: BTN_LEFT, pulsado: true });
    c.1.comp.meter(s, Evento::Tecla { codigo: 30, pulsada: true, repeticion: false, caracter: Some('a') });
    c.1.comp.meter(s, Evento::Foco(true));
    c.1.atender(&mut c.0);
    assert!(c.1.entrada_pendiente());
    assert_eq!(c.1.botones_raton(), ie::LEFTBUTTON);
    let ev = c.1.tomar_entrada();
    assert_eq!(ev.len(), 5);
    assert!(!c.1.entrada_pendiente());
    let d = c.1.como_input_event(&ev);
    let raton = |codigo, calif, x, y| Some(EventoEntrada { clase: IECLASS_RAWMOUSE, codigo, calif, x, y });
    assert_eq!(d[0], raton(ie::IECODE_NOBUTTON, RELATIVEMOUSE, 10, 20), "desde el (0, 0) de la superficie");
    assert_eq!(d[1], raton(ie::IECODE_NOBUTTON, RELATIVEMOUSE, 3, -2), "lo que se movió");
    assert_eq!(d[2], raton(ie::IECODE_LBUTTON, RELATIVEMOUSE | ie::LEFTBUTTON, 0, 0));
    assert_eq!(d[3], Some(EventoEntrada { clase: IECLASS_RAWKEY, codigo: 0x20, calif: ie::LEFTBUTTON, x: 0, y: 0 }), "A");
    assert_eq!(d[4], None, "el foco no va por la cadena");
    // Sin retener, se atienden en el acto: el clic llega a intuition.
    c.1.retener_entrada(&mut c.0, false);
    c.1.comp.meter(s, Evento::Boton { boton: BTN_LEFT, pulsado: false });
    c.1.atender(&mut c.0);
    assert!(!c.1.entrada_pendiente());
    assert_eq!(c.1.botones_raton(), 0);
}
