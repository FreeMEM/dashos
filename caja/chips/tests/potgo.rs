//! M1: `POTGO` y `POTGOR` (los botones derecho y central del ratón) y los contadores de `JOY0DAT` y `JOY1DAT`, sin
//! nada conectado.

use caja_chips::Chips;

const JOY0DAT: u32 = 0xDFF00A;
const JOY1DAT: u32 = 0xDFF00C;
const POTGOR: u32 = 0xDFF016;
const POTGO: u32 = 0xDFF034;

#[test]
fn al_encender_ningun_boton_pulsado() {
    let mut c = Chips::nuevo();
    // Los cuatro pines en entrada, arriba: DATLX, DATLY, DATRX y DATRY.
    assert_eq!(c.leer(POTGOR, 2, 10), 0x5500);
    assert_eq!(c.accesos_a_nadie, 0);
}

#[test]
fn un_pin_en_salida_da_lo_escrito() {
    let mut c = Chips::nuevo();
    // DATLY (10) en salida a 0, DATRY (14) en salida a 1.
    c.escribir(POTGO, 0x0800 | 0x8000 | 0x4000, 2, 10);
    assert_eq!(c.leer(POTGOR, 2, 20), 0x5100);
    // De vuelta a entrada: arriba.
    c.escribir(POTGO, 0, 2, 30);
    assert_eq!(c.leer(POTGOR, 2, 40), 0x5500);
    // Un byte: la mitad alta.
    assert_eq!(c.leer(POTGOR, 1, 50), 0x55);
}

#[test]
fn sin_raton_los_contadores_quedan_a_0() {
    let mut c = Chips::nuevo();
    assert_eq!(c.leer(JOY0DAT, 2, 10), 0);
    assert_eq!(c.leer(JOY1DAT, 2, 20), 0);
    assert_eq!(c.accesos_a_nadie, 0);
}

#[test]
fn deniseid_de_ocs_lee_ffff() {
    // La Denise de OCS no tiene DENISEID: se lee $FFFF (vAmiga, DeniseRegs.cpp). Con 0, el Kickstart 3.1 cree que
    // tiene otra Denise (M2).
    let mut c = Chips::nuevo();
    assert_eq!(c.leer(0xDFF07C, 2, 0), 0xFFFF);
    assert_eq!(c.accesos_a_nadie, 0);
}
