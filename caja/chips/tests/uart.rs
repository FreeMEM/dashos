//! M3: la salida del puerto serie de Paula (`SERPER`, `SERDAT`, `SERDATR` y `TBE`). Ver `src/uart.rs`: del manual
//! (capítulo 8) y de vAmiga (`UART.cpp`).

use caja_chips::Chips;

const SERDATR: u32 = 0xDFF018;
const INTREQR: u32 = 0xDFF01E;
const SERDAT: u32 = 0xDFF030;
const SERPER: u32 = 0xDFF032;
const INTENA: u32 = 0xDFF09A;
const INTREQ: u32 = 0xDFF09C;

const TBE: u32 = 0x2000;
const TSRE: u32 = 0x1000;
const RXD: u32 = 0x0800;

#[test]
fn en_reposo_todo_vacio_y_la_linea_alta() {
    let mut c = Chips::nuevo();
    assert_eq!(c.leer(SERDATR, 2, 10), TBE | TSRE | RXD);
    assert_eq!(c.accesos_a_nadie, 0);
}

#[test]
fn un_byte_sale_con_su_tbe_y_su_tsre() {
    let mut c = Chips::nuevo();
    // 30 ciclos de color por bit: 60 de CPU.
    c.escribir(SERPER, 29, 2, 0);
    let w = 100;
    c.escribir(SERDAT, 0x141, 2, w); // 'A' con un bit de parada
    // Recién escrito: el buffer lleno, el registro de desplazamiento aún vacío.
    assert_eq!(c.leer(SERDATR, 2, w + 1), TSRE | RXD);
    // Un ciclo de color después pasa al de desplazamiento; TBE sube dos ciclos de color más tarde.
    assert_eq!(c.leer(SERDATR, 2, w + 2), TBE | RXD);
    assert_eq!(c.leer(INTREQR, 2, w + 5) & 1, 0);
    assert_eq!(c.leer(INTREQR, 2, w + 6) & 1, 1);
    let mut b = [0u8; 8];
    assert_eq!(c.serie(&mut b), 1);
    assert_eq!(b[0], b'A');
    // Arranque, 8 datos y la parada: 10 bits. Al décimo, el registro queda vacío.
    let carga = w + 2;
    assert_eq!(c.leer(SERDATR, 2, carga + 10 * 60 - 1), TBE | RXD);
    assert_eq!(c.leer(SERDATR, 2, carga + 10 * 60), TBE | TSRE | RXD);
    assert_eq!(c.accesos_a_nadie, 0);
}

#[test]
fn el_segundo_byte_espera_al_primero() {
    let mut c = Chips::nuevo();
    c.escribir(SERPER, 9, 2, 0); // 20 ciclos de CPU por bit
    c.escribir(SERDAT, 0x131, 2, 100); // '1'
    c.escribir(SERDAT, 0x132, 2, 110); // '2', con el primero ya en el de desplazamiento
    assert_eq!(c.leer(SERDATR, 2, 111) & TBE, 0);
    c.escribir(INTREQ, 0x0001, 2, 112); // borra TBE
    // El segundo pasa al de desplazamiento cuando sale la parada del primero (10 bits tras la carga en 102).
    let carga2 = 102 + 10 * 20;
    assert_eq!(c.leer(SERDATR, 2, carga2 - 1) & TBE, 0);
    assert_eq!(c.leer(SERDATR, 2, carga2) & (TBE | TSRE), TBE);
    assert_eq!(c.leer(INTREQR, 2, carga2 + 4) & 1, 1);
    let mut b = [0u8; 8];
    assert_eq!(c.serie(&mut b), 2);
    assert_eq!(&b[..2], b"12");
}

#[test]
fn tbe_pide_el_nivel_1_y_es_un_suceso() {
    let mut c = Chips::nuevo();
    c.escribir(INTENA, 0xC001, 2, 0); // INTEN y TBE
    c.escribir(SERPER, 100, 2, 0);
    c.escribir(SERDAT, 0x100, 2, 50); // un 0 con su parada
    let p = c.plazo(50);
    assert_eq!(p.ipl, 0);
    // El motor vuelve, a más tardar, cuando sube TBE.
    assert!(p.siguiente <= 56, "plazo {}", p.siguiente);
    assert_eq!(c.plazo(56).ipl, 1);
}
