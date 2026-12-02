//! M1: la unidad DF0 sin disco, por el bus de los CIA: lo que ve el CIA-A según las líneas del CIA-B.

use caja_chips::Chips;
use caja_chips::cia::reg;
use caja_chips::disquetera::{Disquetera, ULTIMO_CILINDRO};

const CHNG: u8 = 0x04;
const WPRO: u8 = 0x08;
const TK0: u8 = 0x10;
const RDY: u8 = 0x20;

/// /STEP, DIR, /SIDE, /SEL0-/SEL3, /MTR: todas arriba.
const NADA: u8 = 0xFF;
const STEP: u8 = 0x01;
const DIR: u8 = 0x02;
const SEL0: u8 = 0x08;
const SEL1: u8 = 0x10;
const MTR: u8 = 0x80;

fn a(r: u8) -> u32 {
    0xBFE001 + u32::from(r) * 0x100
}

fn b(r: u8) -> u32 {
    0xBFD000 + u32::from(r) * 0x100
}

/// Chips con DF0 y el puerto B del CIA-B en salida, todo arriba.
fn con_df0() -> Chips {
    let mut c = Chips::nuevo();
    c.poner_df0(Some(Disquetera::interna()));
    c.escribir(b(reg::PRB), u32::from(NADA), 1, 10);
    c.escribir(b(reg::DDRB), 0xFF, 1, 20);
    c
}

fn prb(c: &mut Chips, v: u8) {
    let t = c.hora() + 10;
    c.escribir(b(reg::PRB), u32::from(v), 1, t);
}

/// Los bits del disco en el puerto A del CIA-A (PA2-PA5; el resto son entradas a 1).
fn senales(c: &mut Chips) -> u8 {
    let t = c.hora() + 10;
    c.leer(a(reg::PRA), 1, t) as u8 & (CHNG | WPRO | TK0 | RDY)
}

/// Un paso con DF0 elegida: `/STEP` abajo y arriba, hacia fuera (`DIR` a 1) o hacia dentro.
fn paso(c: &mut Chips, fuera: bool) {
    let base = NADA & !SEL0 & !MTR & if fuera { 0xFF } else { !DIR };
    prb(c, base);
    prb(c, base & !STEP);
    prb(c, base);
}

#[test]
fn sin_unidad_las_lineas_quedan_arriba() {
    let mut c = Chips::nuevo();
    c.escribir(b(reg::DDRB), 0xFF, 1, 10);
    c.escribir(b(reg::PRB), u32::from(NADA & !SEL0), 1, 20);
    assert_eq!(senales(&mut c), CHNG | WPRO | TK0 | RDY);
}

#[test]
fn df0_sin_elegir_no_dice_nada() {
    let mut c = con_df0();
    assert_eq!(senales(&mut c), CHNG | WPRO | TK0 | RDY);
}

#[test]
fn df0_elegida_sin_disco() {
    let mut c = con_df0();
    prb(&mut c, NADA & !SEL0);
    // /CHNG, /WPRO y /TK0 abajo; /RDY arriba (sin disco, y la interna da la identificación 0).
    assert_eq!(senales(&mut c), RDY);
    prb(&mut c, NADA);
    assert_eq!(senales(&mut c), CHNG | WPRO | TK0 | RDY);
}

#[test]
fn df1_no_existe() {
    let mut c = con_df0();
    prb(&mut c, NADA & !SEL1);
    assert_eq!(senales(&mut c), CHNG | WPRO | TK0 | RDY);
}

#[test]
fn el_cabezal_se_mueve_y_tk0_lo_dice() {
    let mut c = con_df0();
    paso(&mut c, false);
    assert_eq!(c.df0().unwrap().cilindro(), 1);
    assert_eq!(senales(&mut c), TK0 | RDY);
    paso(&mut c, false);
    paso(&mut c, true);
    paso(&mut c, true);
    assert_eq!(c.df0().unwrap().cilindro(), 0);
    assert_eq!(senales(&mut c), RDY);
    // Hacia fuera desde el 0 no se mueve.
    paso(&mut c, true);
    assert_eq!(c.df0().unwrap().cilindro(), 0);
    assert_eq!(c.df0().unwrap().pasos, 4);
    // Sin disco, /CHNG sigue abajo tras los pasos.
    assert_eq!(senales(&mut c) & CHNG, 0);
}

#[test]
fn no_pasa_del_ultimo_cilindro() {
    let mut c = con_df0();
    for _ in 0..100 {
        paso(&mut c, false);
    }
    assert_eq!(c.df0().unwrap().cilindro(), ULTIMO_CILINDRO);
}

#[test]
fn el_paso_solo_con_la_unidad_ya_elegida() {
    let mut c = con_df0();
    // /STEP abajo sin elegir, y arriba a la vez que se elige: no hay paso.
    prb(&mut c, NADA & !DIR & !STEP);
    prb(&mut c, NADA & !DIR & !SEL0);
    assert_eq!(c.df0().unwrap().cilindro(), 0);
}

#[test]
fn el_motor_se_toma_al_elegirla() {
    let mut c = con_df0();
    prb(&mut c, NADA & !MTR);
    assert!(!c.df0().unwrap().motor(), "sin elegirla, /MTR no le llega");
    prb(&mut c, NADA & !MTR & !SEL0);
    assert!(c.df0().unwrap().motor());
    prb(&mut c, NADA);
    assert!(c.df0().unwrap().motor(), "sigue en marcha al soltarla");
    prb(&mut c, NADA & !SEL0);
    assert!(!c.df0().unwrap().motor());
}

#[test]
fn la_identificacion_de_la_interna_es_0() {
    let mut c = con_df0();
    // El motor en marcha y parado (vuelve a empezar la cuenta) y 32 bits por /RDY: todos arriba.
    prb(&mut c, NADA & !MTR & !SEL0);
    prb(&mut c, NADA);
    prb(&mut c, NADA & !SEL0);
    prb(&mut c, NADA);
    for _ in 0..32 {
        prb(&mut c, NADA & !SEL0);
        assert_eq!(senales(&mut c) & RDY, RDY);
        prb(&mut c, NADA);
    }
}

#[test]
fn pasa_a_otros_chips_tras_un_reset() {
    let mut c = con_df0();
    paso(&mut c, false);
    paso(&mut c, false);
    let d = c.quitar_df0();
    assert_eq!(senales(&mut c) & TK0, TK0);
    let mut n = Chips::nuevo();
    n.poner_df0(d);
    // Los chips nuevos tienen el puerto B en entrada (todo a 1): DF0 sin elegir.
    assert_eq!(senales(&mut n), CHNG | WPRO | TK0 | RDY);
    n.escribir(b(reg::PRB), u32::from(NADA & !SEL0), 1, 10);
    n.escribir(b(reg::DDRB), 0xFF, 1, 20);
    assert_eq!(n.df0().unwrap().cilindro(), 2);
    assert_eq!(senales(&mut n), RDY | TK0);
}
