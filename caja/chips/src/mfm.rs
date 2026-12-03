//! N1 (`docs/CHIPS_LOOP.md`, fase 3): un disco de AmigaDOS en MFM a partir de un ADF, pista a pista, como lo lee la
//! unidad de disco.
//!
//! Un ADF son los 80 cilindros de un disco DD por orden, cada uno con sus dos caras (la de abajo, cabezal 0, primero):
//! 160 pistas de 11 sectores de 512 bytes (901 120 bytes). La pista `p` es el cilindro `p / 2` y el cabezal `p % 2`.
//!
//! Cada pista en MFM mide [`BYTES_PISTA`] bytes: 0,2 s de giro a 300 rpm y 2 µs por bit. Los 11 sectores van seguidos
//! desde el principio y el hueco ([`BYTES_HUECO`] bytes de ceros en MFM) al final. Cada sector, 1088 bytes en MFM:
//!
//! | desde | bytes | qué |
//! |-------|-------|-----|
//! | 0     | 4     | dos palabras de ceros (`$AAAA $AAAA` en MFM) |
//! | 4     | 4     | dos palabras de sincronía, `$4489 $4489` (`$A1` sin un bit de reloj) |
//! | 8     | 8     | la palabra larga de información: formato `$FF`, pista, sector, sectores hasta el hueco (`11 - sector`) |
//! | 16    | 32    | la etiqueta del sector, 16 bytes a 0 |
//! | 48    | 8     | la suma de la cabecera |
//! | 56    | 8     | la suma de los datos |
//! | 64    | 1024  | los 512 bytes de datos |
//!
//! Cada campo va partido en dos mitades: primero los bits impares de todos sus bytes (`(x >> 1) & $55`) y después los
//! pares (`x & $55`). Las sumas son el O exclusivo de las palabras largas de su zona así partidas (los bits de datos,
//! sin los de reloj): la de la cabecera, de la información y la etiqueta (bytes 8 a 47); la de los datos, de los datos.
//! Después se ponen los bits de reloj de toda la pista (MFM: un bit de reloj es 1 si los dos bits de datos de sus lados
//! son 0), menos en las palabras de sincronía, que llevan un reloj que falta a propósito.
//!
//! Fuentes: el Hardware Reference Manual (capítulo 8, el disco y el MFM) y el formato de disco de AmigaDOS del manual de
//! dispositivos de las ROM Kernel (`trackdisk.device`); y, para el orden de los sectores, el hueco al final y los bits
//! de reloj en los bordes, `AmigaEncoder.cpp` y `MFM.cpp` de vAmiga (RetroVault, MPL-2.0, Dirk W. Hoffmann; cabeceras
//! revisadas). Escrito de nuevo en Rust; este fichero es MPL-2.0 como el resto del crate.

/// Sectores por pista (DD).
pub const SECTORES: usize = 11;
/// Bytes de datos por sector.
pub const BYTES_SECTOR: usize = 512;
/// Pistas de un ADF (80 cilindros por 2 caras).
pub const PISTAS: usize = 160;
/// Bytes de datos de una pista.
pub const BYTES_PISTA_ADF: usize = SECTORES * BYTES_SECTOR;
/// Lo que mide un ADF de un disco DD.
pub const TAM_ADF: usize = PISTAS * BYTES_PISTA_ADF;
/// Bytes en MFM de un sector.
pub const BYTES_SECTOR_MFM: usize = 1088;
/// Bytes en MFM de una pista: los 11 sectores y el hueco.
pub const BYTES_PISTA: usize = 12_668;
/// El hueco del final de la pista, en bytes de MFM.
pub const BYTES_HUECO: usize = BYTES_PISTA - SECTORES * BYTES_SECTOR_MFM;
/// La palabra de sincronía de AmigaDOS.
pub const SINCRO: u16 = 0x4489;

/// Pone los bits de reloj a un byte de MFM con sus bits de datos (los de la máscara `$55`), sabiendo el byte de antes:
/// cada bit de reloj (`$AA`) es 1 si los bits de datos de sus dos lados son 0.
pub fn con_reloj(byte: u8, antes: u8) -> u8 {
    let datos = byte & 0x55;
    // El vecino de la derecha (el siguiente en el tiempo) y el de la izquierda (el anterior; para el bit 7, el último
    // bit de datos del byte de antes).
    let derecha = datos << 1;
    let izquierda = (datos >> 1) | (antes << 7);
    datos | (!(derecha | izquierda) & 0xAA)
}

/// Parte `src` en sus bits impares y pares y lo deja en `dst` (el doble de largo): primero `(x >> 1) & $55` de cada
/// byte y después `x & $55`.
pub fn impares_pares(dst: &mut [u8], src: &[u8]) {
    let n = src.len();
    for (i, &x) in src.iter().enumerate() {
        dst[i] = (x >> 1) & 0x55;
        dst[n + i] = x & 0x55;
    }
}

/// El O exclusivo de las palabras largas de `zona` (su largo, múltiplo de 4), como bytes en el orden del 68k.
fn suma(zona: &[u8]) -> [u8; 4] {
    let mut s = [0u8; 4];
    for l in zona.chunks_exact(4) {
        for (a, b) in s.iter_mut().zip(l) {
            *a ^= b;
        }
    }
    s
}

/// La pista `pista` (0 a 159) en MFM, a partir de sus 11 sectores de datos (`datos`, [`BYTES_PISTA_ADF`] bytes).
pub fn pista(datos: &[u8], pista: u8, mfm: &mut [u8]) {
    debug_assert_eq!(datos.len(), BYTES_PISTA_ADF);
    debug_assert_eq!(mfm.len(), BYTES_PISTA);
    // Primero solo los bits de datos (los de reloj, a 0); las palabras de sincronía, tal cual.
    mfm.fill(0);
    for s in 0..SECTORES {
        let m = &mut mfm[s * BYTES_SECTOR_MFM..(s + 1) * BYTES_SECTOR_MFM];
        m[4..8].copy_from_slice(&[0x44, 0x89, 0x44, 0x89]);
        let info = [0xFF, pista, s as u8, (SECTORES - s) as u8];
        impares_pares(&mut m[8..16], &info);
        // La etiqueta (16..48) queda a 0.
        impares_pares(&mut m[64..1088], &datos[s * BYTES_SECTOR..(s + 1) * BYTES_SECTOR]);
        let cabecera = suma(&m[8..48]);
        impares_pares(&mut m[48..56], &cabecera);
        let sd = suma(&m[64..1088]);
        impares_pares(&mut m[56..64], &sd);
    }
    // Los bits de reloj, en orden. El del primer byte mira el último de la pista (es un círculo): solo cuenta su bit 0,
    // que es de datos y no cambia al poner los relojes.
    let mut antes = mfm[BYTES_PISTA - 1];
    for (i, b) in mfm.iter_mut().enumerate() {
        let sincronia = (4..8).contains(&(i % BYTES_SECTOR_MFM)) && i < SECTORES * BYTES_SECTOR_MFM;
        if !sincronia {
            *b = con_reloj(*b, antes);
        }
        antes = *b;
    }
}
