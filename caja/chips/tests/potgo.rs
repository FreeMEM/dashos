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

const PRA_A: u32 = 0xBFE001;
const DDRA_A: u32 = 0xBFE201;

#[test]
fn los_botones_del_raton_del_puerto_0() {
    // M6c: el izquierdo en /FIR0 (CIA-A, PA6), el derecho en DATLY (bit 10) y el central en DATLX (bit 8); 0 = pulsado.
    let mut c = Chips::tras_el_arranque();
    assert_eq!(c.leer(PRA_A, 1, 10) & 0xC0, 0xC0);
    c.raton(true, false, false);
    assert_eq!(c.leer(PRA_A, 1, 20) & 0xC0, 0x80);
    assert_eq!(c.leer(POTGOR, 2, 30), 0x5500);
    c.raton(false, true, false);
    assert_eq!(c.leer(PRA_A, 1, 40) & 0xC0, 0xC0);
    assert_eq!(c.leer(POTGOR, 2, 50), 0x5100);
    c.raton(false, false, true);
    assert_eq!(c.leer(POTGOR, 2, 60), 0x5400);
    c.raton(true, true, true);
    assert_eq!(c.leer(PRA_A, 1, 70) & 0xC0, 0x80);
    assert_eq!(c.leer(POTGOR, 2, 80), 0x5000);
    // Una palabra en $BFE000: el CIA-A va en el byte bajo (las impares).
    assert_eq!(c.leer(PRA_A - 1, 2, 85) & 0xC0, 0x80);
    c.raton(false, false, false);
    assert_eq!(c.leer(PRA_A, 1, 90) & 0xC0, 0xC0);
    assert_eq!(c.leer(POTGOR, 2, 100), 0x5500);
    assert_eq!(c.accesos_a_nadie, 0);
}

#[test]
fn un_boton_pulsado_baja_el_pin_aunque_este_en_salida() {
    // POTGO $FF00 (los cuatro pines en salida, a 1), como dejan muchos programas para leer el derecho: pulsado, a 0.
    let mut c = Chips::nuevo();
    c.escribir(POTGO, 0xFF00, 2, 10);
    assert_eq!(c.leer(POTGOR, 2, 20), 0x5500);
    c.raton(false, true, false);
    assert_eq!(c.leer(POTGOR, 2, 30), 0x5100);
    c.raton(false, false, false);
    assert_eq!(c.leer(POTGOR, 2, 40), 0x5500);
}

#[test]
fn el_izquierdo_no_se_ve_con_pa6_en_salida() {
    // Con el pin PA6 en salida (DDRA), el CIA da lo escrito en PRA, no el botón.
    let mut c = Chips::tras_el_arranque();
    c.escribir(DDRA_A, 0x43, 1, 10);
    c.escribir(PRA_A, 0x40, 1, 20);
    c.raton(true, false, false);
    assert_eq!(c.leer(PRA_A, 1, 30) & 0x40, 0x40);
}
