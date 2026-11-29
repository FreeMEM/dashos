//! N1: el disco ADF por DMA. El MFM de AmigaDOS contra valores hechos a mano, la unidad con disco por los CIA, y el
//! controlador de disco de Paula (`DSKLEN`, `WORDSYNC`, `DSKSYNC`, `DSKBYTR`, `DSKBLK`, `DSKSYN` y el índice).

use caja_chips::cia::{icr, reg};
use caja_chips::disco::CICLOS_POR_BYTE;
use caja_chips::disquetera::{Disco, Disquetera};
use caja_chips::mfm::{self, BYTES_PISTA, BYTES_SECTOR, BYTES_SECTOR_MFM, SECTORES, TAM_ADF};
use caja_chips::{Chips, MemoriaChip, int};

const CHNG: u8 = 0x04;
const WPRO: u8 = 0x08;
const TK0: u8 = 0x10;
const RDY: u8 = 0x20;

const NADA: u8 = 0xFF;
const STEP: u8 = 0x01;
const DIR: u8 = 0x02;
const SIDE: u8 = 0x04;
const SEL0: u8 = 0x08;
const MTR: u8 = 0x80;

const DSKBYTR: u32 = 0xDFF01A;
const INTREQR: u32 = 0xDFF01E;
const DSKPTH: u32 = 0xDFF020;
const DSKLEN: u32 = 0xDFF024;
const DSKSYNC: u32 = 0xDFF07E;
const DMACON: u32 = 0xDFF096;
const INTENA: u32 = 0xDFF09A;
const INTREQ: u32 = 0xDFF09C;
const ADKCON: u32 = 0xDFF09E;

/// Una vuelta del disco, en ciclos.
const VUELTA: u64 = BYTES_PISTA as u64 * CICLOS_POR_BYTE;

/// 512 KB de chip RAM, en el orden del 68k.
struct Ram(Vec<u8>);

impl Ram {
    fn nueva() -> Ram {
        Ram(vec![0; 512 << 10])
    }
    fn palabra(&self, dir: usize) -> u16 {
        u16::from_be_bytes([self.0[dir], self.0[dir + 1]])
    }
}

impl MemoriaChip for Ram {
    fn leer_palabra(&mut self, dir: u32) -> u16 {
        self.palabra(dir as usize)
    }
    fn escribir_palabra(&mut self, dir: u32, valor: u16) {
        let d = dir as usize;
        self.0[d..d + 2].copy_from_slice(&valor.to_be_bytes());
    }
}

fn a(r: u8) -> u32 {
    0xBFE001 + u32::from(r) * 0x100
}

fn b(r: u8) -> u32 {
    0xBFD000 + u32::from(r) * 0x100
}

/// Un ADF en el que cada sector lleva su número de bloque y un patrón que depende de él.
fn adf() -> Vec<u8> {
    let mut v = vec![0u8; TAM_ADF];
    for (bloque, s) in v.chunks_mut(BYTES_SECTOR).enumerate() {
        s[..4].copy_from_slice(&(bloque as u32).to_be_bytes());
        for (i, x) in s.iter_mut().enumerate().skip(4) {
            *x = (bloque as u32).wrapping_mul(31).wrapping_add(i as u32 * 7) as u8;
        }
    }
    v
}

/// Chips con DF0, el puerto B del CIA-B en salida (todo arriba) y un disco dentro.
fn con_disco(datos: &[u8]) -> Chips {
    let mut c = Chips::nuevo();
    c.poner_df0(Some(Disquetera::interna()));
    c.escribir(b(reg::PRB), u32::from(NADA), 1, 10);
    c.escribir(b(reg::DDRB), 0xFF, 1, 20);
    c.meter_disco(Disco::de_adf(datos).unwrap()).unwrap();
    c
}

fn prb(c: &mut Chips, ram: &mut Ram, v: u8) {
    let t = c.hora() + 10;
    c.escribir_con(b(reg::PRB), u32::from(v), 1, t, ram);
}

fn senales(c: &mut Chips) -> u8 {
    let t = c.hora() + 10;
    c.leer(a(reg::PRA), 1, t) as u8 & (CHNG | WPRO | TK0 | RDY)
}

fn escribe(c: &mut Chips, ram: &mut Ram, dir: u32, v: u32, tam: u8) {
    let t = c.hora() + 2;
    c.escribir_con(dir, v, tam, t, ram);
}

fn intreq(c: &mut Chips, ram: &mut Ram) -> u16 {
    let t = c.hora();
    c.leer_con(INTREQR, 2, t, ram) as u16
}

/// DF0 elegida, con el motor en marcha, en la cara `cara` (0 abajo).
fn en_marcha(c: &mut Chips, ram: &mut Ram, cara: u8) -> u8 {
    let v = NADA & !MTR & !SEL0 & if cara == 1 { !SIDE } else { 0xFF };
    prb(c, ram, v);
    v
}

/// El DMA del disco encendido, la palabra de sincronía de AmigaDOS, `WORDSYNC` si se pide y `DSKPT`.
fn preparar_dma(c: &mut Chips, ram: &mut Ram, wordsync: bool, dskpt: u32) {
    escribe(c, ram, DMACON, 0x8210, 2);
    escribe(c, ram, DSKSYNC, 0x4489, 2);
    escribe(c, ram, ADKCON, 0x7F00, 2);
    escribe(c, ram, ADKCON, if wordsync { 0x9500 } else { 0x9100 }, 2);
    escribe(c, ram, DSKPTH, dskpt, 4);
}

// --- El MFM ---

#[test]
fn los_bits_de_reloj() {
    // Un bit de reloj es 1 si los bits de datos de sus dos lados son 0; el primero mira el último del byte de antes.
    assert_eq!(mfm::con_reloj(0x00, 0x00), 0xAA);
    assert_eq!(mfm::con_reloj(0x00, 0x01), 0x2A);
    assert_eq!(mfm::con_reloj(0x55, 0x00), 0x55);
    assert_eq!(mfm::con_reloj(0x05, 0x00), 0xA5);
    assert_eq!(mfm::con_reloj(0x01, 0x00), 0xA9);
    assert_eq!(mfm::con_reloj(0x04, 0x00), 0xA4);
    // Los bits de reloj que trae el byte no cuentan.
    assert_eq!(mfm::con_reloj(0xFF, 0x00), 0x55);
}

#[test]
fn impares_y_pares() {
    let mut d = [0u8; 8];
    mfm::impares_pares(&mut d, &[0xFF, 0x00, 0x00, 0x0B]);
    assert_eq!(d, [0x55, 0x00, 0x00, 0x05, 0x55, 0x00, 0x00, 0x01]);
}

#[test]
fn el_primer_sector_de_un_disco_vacio_hecho_a_mano() {
    let mut d = Disco::de_adf(&vec![0; TAM_ADF]).unwrap();
    let p = d.pista_mfm(0);
    // Dos palabras de ceros y dos de sincronía.
    assert_eq!(p[0..8], [0xAA, 0xAA, 0xAA, 0xAA, 0x44, 0x89, 0x44, 0x89]);
    // La información $FF000000B (formato, pista 0, sector 0, 11 hasta el hueco): impares $55000005, pares $55000001,
    // con sus relojes (tras $89, que acaba en 1, el primer reloj es 0).
    assert_eq!(p[8..16], [0x55, 0x2A, 0xAA, 0xA5, 0x55, 0x2A, 0xAA, 0xA9]);
    // La etiqueta, a 0: tras $A9 (acaba en 1), $2A y después $AA.
    assert_eq!(p[16], 0x2A);
    assert!(p[17..48].iter().all(|&x| x == 0xAA));
    // La suma de la cabecera: $55000005 ^ $55000001 = $00000004; impares 0 y pares $00000004.
    assert_eq!(p[48..56], [0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xAA, 0xA4]);
    // La suma de los datos (todo ceros) y los datos.
    assert!(p[56..BYTES_SECTOR_MFM].iter().all(|&x| x == 0xAA));
    // El segundo sector: sector 1, 10 hasta el hueco ($FF00010A: impares $55000005 y pares $55000100, con relojes).
    let s1 = &p[BYTES_SECTOR_MFM..];
    assert_eq!(s1[4..8], [0x44, 0x89, 0x44, 0x89]);
    assert_eq!(s1[8..16], [0x55, 0x2A, 0xAA, 0xA5, 0x55, 0x2A, 0xA9, 0x2A]);
    // El hueco, ceros en MFM.
    assert!(p[SECTORES * BYTES_SECTOR_MFM..].iter().all(|&x| x == 0xAA));
}

/// Los bits de datos de `n` bytes partidos en impares y pares desde `m`.
fn juntar(m: &[u8], n: usize) -> Vec<u8> {
    (0..n).map(|i| ((m[i] & 0x55) << 1) | (m[n + i] & 0x55)).collect()
}

fn xor_largas(z: &[u8]) -> u32 {
    z.chunks(4).fold(0, |s, l| s ^ u32::from_be_bytes([l[0], l[1], l[2], l[3]]))
}

#[test]
fn cada_pista_se_lee_como_la_leeria_trackdisk() {
    let datos = adf();
    let mut d = Disco::de_adf(&datos).unwrap();
    for pista in [0u8, 1, 2, 79, 80, 158, 159] {
        let p = d.pista_mfm(pista).to_vec();
        // MFM bien formado: nunca dos unos seguidos ni más de tres ceros (fuera de la sincronía, que tiene cuatro).
        let mut vistos = [false; SECTORES];
        let mut i = 0;
        while i + BYTES_SECTOR_MFM - 4 <= BYTES_PISTA {
            if p[i..i + 4] != [0x44, 0x89, 0x44, 0x89] {
                i += 1;
                continue;
            }
            let s = &p[i + 4..];
            let info = juntar(&s[0..8], 4);
            assert_eq!(info[0], 0xFF);
            assert_eq!(info[1], pista);
            let sector = usize::from(info[2]);
            assert_eq!(usize::from(info[3]), SECTORES - sector);
            let cabecera = u32::from_be_bytes(juntar(&s[40..48], 4).try_into().unwrap());
            assert_eq!(cabecera, xor_largas(&s[0..40]) & 0x5555_5555, "pista {pista} sector {sector}");
            let suma = u32::from_be_bytes(juntar(&s[48..56], 4).try_into().unwrap());
            assert_eq!(suma, xor_largas(&s[56..56 + 1024]) & 0x5555_5555);
            let bloque = usize::from(pista) * SECTORES + sector;
            assert_eq!(juntar(&s[56..], 512), datos[bloque * 512..(bloque + 1) * 512]);
            vistos[sector] = true;
            i += BYTES_SECTOR_MFM;
        }
        assert!(vistos.iter().all(|&v| v), "pista {pista}: faltan sectores");
        let mut antes = p[BYTES_PISTA - 1] & 1;
        let mut ceros = 0;
        for (j, &x) in p.iter().enumerate() {
            let sincronia = (4..8).contains(&(j % BYTES_SECTOR_MFM)) && j < SECTORES * BYTES_SECTOR_MFM;
            for k in (0..8).rev() {
                let bit = x >> k & 1;
                assert!(sincronia || !(antes == 1 && bit == 1), "pista {pista}: dos unos en el byte {j}");
                ceros = if bit == 0 { ceros + 1 } else { 0 };
                assert!(sincronia || ceros <= 3, "pista {pista}: cuatro ceros en el byte {j}");
                antes = bit;
            }
        }
    }
}

#[test]
fn un_adf_que_no_mide_lo_que_un_disco_dd() {
    assert!(Disco::de_adf(&[0; 1000]).is_none());
    assert!(Disco::de_adf(&vec![0; TAM_ADF * 2]).is_none());
}

// --- La unidad con disco ---

#[test]
fn las_senales_con_disco() {
    let mut c = con_disco(&adf());
    let mut ram = Ram::nueva();
    prb(&mut c, &mut ram, NADA & !SEL0);
    // Recién metido: /CHNG abajo (hasta un paso), protegido, en la pista 0; /RDY arriba (motor parado: la
    // identificación de la interna).
    assert_eq!(senales(&mut c), RDY);
    // Un paso hacia fuera en el cilindro 0 no mueve el cabezal, pero sube /CHNG.
    prb(&mut c, &mut ram, NADA & !SEL0 & !STEP);
    prb(&mut c, &mut ram, NADA & !SEL0);
    assert_eq!(c.df0().unwrap().cilindro(), 0);
    assert_eq!(senales(&mut c), RDY | CHNG);
    // El motor en marcha (se toma al elegirla): /RDY abajo.
    prb(&mut c, &mut ram, NADA);
    prb(&mut c, &mut ram, NADA & !SEL0 & !MTR);
    assert_eq!(senales(&mut c), CHNG);
    // Un paso hacia dentro: fuera de la pista 0.
    prb(&mut c, &mut ram, NADA & !SEL0 & !MTR & !DIR);
    prb(&mut c, &mut ram, NADA & !SEL0 & !MTR & !DIR & !STEP);
    prb(&mut c, &mut ram, NADA & !SEL0 & !MTR & !DIR);
    assert_eq!(senales(&mut c), CHNG | TK0);
    // Se saca el disco: /CHNG abajo y /RDY arriba.
    assert!(c.sacar_disco().is_some());
    assert_eq!(senales(&mut c), TK0 | RDY);
}

// --- El controlador de disco ---

#[test]
fn dsklen_una_sola_vez_no_lee() {
    let mut c = con_disco(&adf());
    let mut ram = Ram::nueva();
    en_marcha(&mut c, &mut ram, 0);
    preparar_dma(&mut c, &mut ram, true, 0x1000);
    escribe(&mut c, &mut ram, DSKLEN, 0x8000 | 8, 2);
    let t = c.hora() + VUELTA;
    c.avanzar_con(t, &mut ram);
    assert_eq!(intreq(&mut c, &mut ram) & int::DSKBLK, 0);
    assert!(ram.0[0x1000..0x1010].iter().all(|&x| x == 0));
}

#[test]
fn lee_tras_la_sincronia_y_dskblk_llega_a_su_hora() {
    let datos = adf();
    let mut c = con_disco(&datos);
    let mut ram = Ram::nueva();
    en_marcha(&mut c, &mut ram, 0);
    preparar_dma(&mut c, &mut ram, true, 0x1000);
    let n = 600u32; // más de un sector: pasa por la sincronía del siguiente sin volver a empezar
    escribe(&mut c, &mut ram, DSKLEN, 0x8000 | n, 2);
    escribe(&mut c, &mut ram, DSKLEN, 0x8000 | n, 2);
    escribe(&mut c, &mut ram, INTREQ, 0x7FFF, 2);
    // El disco gira desde el byte 0 de la pista 0 cuando el motor arrancó: lo que se ve ahora es el byte de
    // `posicion`. La primera sincronía que se completa es la de un sector; la palabra siguiente es la segunda $4489.
    let pos = c.df0().unwrap().posicion();
    let mut d = Disco::de_adf(&datos).unwrap();
    let pista = d.pista_mfm(0).to_vec();
    let primera = (pos..).find(|&p| p % BYTES_SECTOR_MFM == 5).unwrap();
    // El plazo dice cuándo llega esa sincronía (el DMA la espera)...
    let h = c.hora();
    let p = c.plazo_con(h, &mut ram);
    let k0 = h / CICLOS_POR_BYTE + 1;
    let t_sincro = (k0 + (primera - pos) as u64) * CICLOS_POR_BYTE;
    assert_eq!(p.siguiente, t_sincro);
    c.avanzar_con(t_sincro, &mut ram);
    assert_ne!(intreq(&mut c, &mut ram) & int::DSKSYN, 0);
    // ...y después, cuándo acaba: 2 * n bytes tras la sincronía.
    let p = c.plazo_con(t_sincro, &mut ram);
    let t_fin = t_sincro + 2 * u64::from(n) * CICLOS_POR_BYTE;
    assert_eq!(p.siguiente, t_fin);
    c.avanzar_con(t_fin - 1, &mut ram);
    assert_eq!(intreq(&mut c, &mut ram) & int::DSKBLK, 0);
    c.avanzar_con(t_fin, &mut ram);
    assert_ne!(intreq(&mut c, &mut ram) & int::DSKBLK, 0);
    // En la chip RAM, la pista desde la segunda palabra de sincronía, n palabras; y nada más.
    for i in 0..n as usize {
        let o = (primera + 1 + 2 * i) % BYTES_PISTA;
        let esperada = u16::from_be_bytes([pista[o], pista[(o + 1) % BYTES_PISTA]]);
        assert_eq!(ram.palabra(0x1000 + 2 * i), esperada, "palabra {i}");
    }
    assert_eq!(ram.palabra(0x1000), 0x4489);
    assert_eq!(ram.palabra(0x1000 + 2 * n as usize), 0);
    assert_eq!(c.disco().bloques, 1);
    // El DMA se ha parado: otra vuelta no escribe nada más.
    let t = c.hora() + VUELTA;
    c.avanzar_con(t, &mut ram);
    assert_eq!(ram.palabra(0x1000 + 2 * n as usize), 0);
}

#[test]
fn sin_wordsync_lee_en_el_acto() {
    let mut c = con_disco(&adf());
    let mut ram = Ram::nueva();
    en_marcha(&mut c, &mut ram, 0);
    preparar_dma(&mut c, &mut ram, false, 0x2000);
    escribe(&mut c, &mut ram, DSKLEN, 0x8004, 2);
    escribe(&mut c, &mut ram, DSKLEN, 0x8004, 2);
    let h = c.hora();
    let p = c.plazo_con(h, &mut ram);
    // Cuatro palabras, ocho bytes desde el siguiente (los bits ya están alineados con los bytes: no hubo sincronía).
    assert_eq!(p.siguiente, (h / CICLOS_POR_BYTE + 8) * CICLOS_POR_BYTE);
    c.avanzar_con(p.siguiente, &mut ram);
    assert_ne!(intreq(&mut c, &mut ram) & int::DSKBLK, 0);
    assert_ne!(ram.palabra(0x2006), 0);
}

#[test]
fn la_cara_de_arriba_es_la_pista_impar() {
    let datos = adf();
    let mut c = con_disco(&datos);
    let mut ram = Ram::nueva();
    en_marcha(&mut c, &mut ram, 1);
    preparar_dma(&mut c, &mut ram, true, 0x3000);
    escribe(&mut c, &mut ram, DSKLEN, 0x8000 | 600, 2);
    escribe(&mut c, &mut ram, DSKLEN, 0x8000 | 600, 2);
    let t = c.hora() + VUELTA;
    c.avanzar_con(t, &mut ram);
    // Tras $4489, la información: impares y pares de $FF, pista 1, sector, 11 - sector.
    assert_eq!(ram.palabra(0x3000), 0x4489);
    let m: Vec<u8> = (0..4).flat_map(|i| ram.palabra(0x3002 + 2 * i).to_be_bytes()).collect();
    let info = juntar(&m, 4);
    assert_eq!((info[0], info[1]), (0xFF, 1));
    // Y los datos del sector son los del ADF (bloque 11 + sector).
    let sector = usize::from(info[2]);
    let datos_mfm: Vec<u8> = (0..512).flat_map(|i| ram.palabra(0x3000 + 2 + 56 + 2 * i).to_be_bytes()).collect();
    let bloque = 11 + sector;
    assert_eq!(juntar(&datos_mfm, 512), datos[bloque * 512..(bloque + 1) * 512]);
}

#[test]
fn sin_dma_las_palabras_se_pierden() {
    let mut c = con_disco(&adf());
    let mut ram = Ram::nueva();
    en_marcha(&mut c, &mut ram, 0);
    preparar_dma(&mut c, &mut ram, true, 0x1000);
    escribe(&mut c, &mut ram, DMACON, 0x0010, 2); // DSKEN a 0
    escribe(&mut c, &mut ram, DSKLEN, 0x8010, 2);
    escribe(&mut c, &mut ram, DSKLEN, 0x8010, 2);
    let t = c.hora() + VUELTA;
    c.avanzar_con(t, &mut ram);
    assert_eq!(intreq(&mut c, &mut ram) & int::DSKBLK, 0);
    assert!(ram.0[0x1000..0x1040].iter().all(|&x| x == 0));
    let t = c.hora();
    // DMAON a 0 aunque el DMA esté leyendo.
    assert_eq!(c.leer_con(DSKBYTR, 2, t, &mut ram) & 0x4000, 0);
}

#[test]
fn dsklen_con_cero_palabras_da_dskblk_en_el_acto() {
    let mut c = con_disco(&adf());
    let mut ram = Ram::nueva();
    preparar_dma(&mut c, &mut ram, true, 0x1000);
    escribe(&mut c, &mut ram, DSKLEN, 0x8000, 2);
    escribe(&mut c, &mut ram, DSKLEN, 0x8000, 2);
    assert_ne!(intreq(&mut c, &mut ram) & int::DSKBLK, 0);
}

#[test]
fn dsksyn_sube_sin_dma_y_su_plazo_si_esta_habilitada() {
    let mut c = con_disco(&adf());
    let mut ram = Ram::nueva();
    escribe(&mut c, &mut ram, DSKSYNC, 0x4489, 2);
    en_marcha(&mut c, &mut ram, 0);
    escribe(&mut c, &mut ram, INTREQ, 0x7FFF, 2);
    escribe(&mut c, &mut ram, INTENA, 0xC000 | u32::from(int::DSKSYN), 2);
    let h = c.hora();
    let pos = c.df0().unwrap().posicion();
    let primera = (pos..).find(|&p| p % BYTES_SECTOR_MFM == 5).unwrap();
    let t = (h / CICLOS_POR_BYTE + 1 + (primera - pos) as u64) * CICLOS_POR_BYTE;
    let p = c.plazo_con(h, &mut ram);
    assert_eq!(p.siguiente, t);
    c.avanzar_con(t - 1, &mut ram);
    assert_eq!(intreq(&mut c, &mut ram) & int::DSKSYN, 0);
    let p = c.plazo_con(t, &mut ram);
    assert_ne!(intreq(&mut c, &mut ram) & int::DSKSYN, 0);
    assert_eq!(p.ipl, 5);
    // WORDEQUAL durante 2 µs.
    assert_ne!(c.leer_con(DSKBYTR, 2, t + 2, &mut ram) & 0x1000, 0);
    assert_eq!(c.leer_con(DSKBYTR, 2, t + 40, &mut ram) & 0x1000, 0);
}

#[test]
fn dskbytr_da_el_ultimo_byte_y_se_borra_al_leerlo() {
    let datos = adf();
    let mut c = con_disco(&datos);
    let mut ram = Ram::nueva();
    en_marcha(&mut c, &mut ram, 0);
    let h = c.hora();
    let t = (h / CICLOS_POR_BYTE + 1) * CICLOS_POR_BYTE;
    let pos = c.df0().unwrap().posicion();
    let byte = Disco::de_adf(&datos).unwrap().pista_mfm(0)[pos];
    let v = c.leer_con(DSKBYTR, 2, t, &mut ram) as u16;
    assert_eq!(v & 0x80FF, 0x8000 | u16::from(byte));
    let v = c.leer_con(DSKBYTR, 2, t + 1, &mut ram) as u16;
    assert_eq!(v & 0x8000, 0);
}

#[test]
fn el_indice_llega_al_flag_del_cia_b_en_cada_vuelta() {
    let mut c = con_disco(&adf());
    let mut ram = Ram::nueva();
    en_marcha(&mut c, &mut ram, 0);
    let t = c.hora();
    c.leer_con(b(reg::ICR), 1, t, &mut ram);
    escribe(&mut c, &mut ram, b(reg::ICR), u32::from(icr::IR_SC | icr::FLG), 1);
    escribe(&mut c, &mut ram, INTENA, 0xC000 | u32::from(int::EXTER), 2);
    let h = c.hora();
    let pos = c.df0().unwrap().posicion();
    let k0 = h / CICLOS_POR_BYTE + 1;
    let t = (k0 + (BYTES_PISTA - 1 - pos) as u64) * CICLOS_POR_BYTE;
    // De plazo en plazo (los cuadros van antes), uno cae justo en el índice.
    let mut p = c.plazo_con(h, &mut ram);
    while p.siguiente < t {
        p = c.plazo_con(p.siguiente, &mut ram);
    }
    assert_eq!(p.siguiente, t);
    c.avanzar_con(t - 1, &mut ram);
    assert_eq!(intreq(&mut c, &mut ram) & int::EXTER, 0);
    let p = c.plazo_con(t, &mut ram);
    assert_eq!(p.ipl, 6);
    assert_ne!(c.leer_con(b(reg::ICR), 1, t, &mut ram) as u8 & icr::FLG, 0);
    // Sin elegirla no llega (aunque gire).
    prb(&mut c, &mut ram, NADA);
    let t = c.hora() + 2 * VUELTA;
    c.avanzar_con(t, &mut ram);
    assert_eq!(c.leer_con(b(reg::ICR), 1, t, &mut ram) as u8 & icr::FLG, 0);
    assert!(c.df0().unwrap().vueltas >= 2);
}

#[test]
fn escribir_lee_la_chip_ram_y_no_graba() {
    let datos = adf();
    let mut c = con_disco(&datos);
    let mut ram = Ram::nueva();
    en_marcha(&mut c, &mut ram, 0);
    preparar_dma(&mut c, &mut ram, false, 0x1000);
    escribe(&mut c, &mut ram, DSKLEN, 0xC000 | 100, 2);
    escribe(&mut c, &mut ram, DSKLEN, 0xC000 | 100, 2);
    let h = c.hora();
    assert_ne!(c.leer_con(DSKBYTR, 2, h, &mut ram) & 0x2000, 0, "DISKWRITE");
    let p = c.plazo_con(h, &mut ram);
    assert_eq!(p.siguiente, (h / CICLOS_POR_BYTE + 200) * CICLOS_POR_BYTE);
    c.avanzar_con(p.siguiente, &mut ram);
    assert_ne!(intreq(&mut c, &mut ram) & int::DSKBLK, 0);
    assert_eq!(*c.df0().unwrap().disco().unwrap(), Disco::de_adf(&datos).unwrap());
}

#[test]
fn sin_unidad_elegida_llegan_ceros() {
    let mut c = con_disco(&adf());
    let mut ram = Ram::nueva();
    ram.0[0x1000..0x1008].fill(0x77);
    preparar_dma(&mut c, &mut ram, false, 0x1000);
    escribe(&mut c, &mut ram, DSKLEN, 0x8004, 2);
    escribe(&mut c, &mut ram, DSKLEN, 0x8004, 2);
    let t = c.hora() + 20 * CICLOS_POR_BYTE;
    c.avanzar_con(t, &mut ram);
    assert_ne!(intreq(&mut c, &mut ram) & int::DSKBLK, 0);
    assert!(ram.0[0x1000..0x1008].iter().all(|&x| x == 0));
}
