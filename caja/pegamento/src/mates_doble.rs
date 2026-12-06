//! mathieeedoubbas.library y mathieeedoubtrans.library nativas: la coma flotante de doble precisión IEEE del Amiga
//! (la primera en la ROM, la segunda en LIBS: de un AmigaOS). Las abre la libnix de los programas de gcc que usan
//! `double` aunque vayan con FPU (Titán Kaizark, de Dash: "mathieeedoubtrans.library failed to load" y no arrancaba).
//!
//! Escritas de los autodocs (`mathieeedoubbas.doc`, `mathieeedoubtrans.doc`, NDK 3.2) y sus `.fd`. Un `double` va en
//! dos registros, la parte alta primero: el primero en D0/D1, el segundo en D2/D3, y el resultado vuelve en D0/D1.
//! `IEEEDPCmp` e `IEEEDPTst` devuelven 1, 0 o -1 y dejan los códigos de condición (`crear_biblioteca_nativa_con_cc`).
//! `IEEEDPFix` redondea hacia cero y, si no cabe, da el entero más grande con su signo, como `IEEESPFix`.
//! `IEEEDPPow(exp, arg)` va con exp en D2/D3 y arg en D0/D1, y da arg elevado a exp. `IEEEDPSincos` deja el coseno en
//! la dirección de A0 y devuelve el seno. `IEEEDPTieee` da un `float` en D0 y `IEEEDPFieee` lo toma de D0.

use caja_exec::{Exec, Fallo, Memoria, Registros};

pub(crate) const BAS: [&str; 12] = [
    "IEEEDPFix",
    "IEEEDPFlt",
    "IEEEDPCmp",
    "IEEEDPTst",
    "IEEEDPAbs",
    "IEEEDPNeg",
    "IEEEDPAdd",
    "IEEEDPSub",
    "IEEEDPMul",
    "IEEEDPDiv",
    "IEEEDPFloor",
    "IEEEDPCeil",
];

pub(crate) const TRANS: [&str; 17] = [
    "IEEEDPAtan",
    "IEEEDPSin",
    "IEEEDPCos",
    "IEEEDPTan",
    "IEEEDPSincos",
    "IEEEDPSinh",
    "IEEEDPCosh",
    "IEEEDPTanh",
    "IEEEDPExp",
    "IEEEDPLog",
    "IEEEDPPow",
    "IEEEDPSqrt",
    "IEEEDPTieee",
    "IEEEDPFieee",
    "IEEEDPAsin",
    "IEEEDPAcos",
    "IEEEDPLog10",
];

/// Cuántos números nativos ocupan las dos, desde `n0`: primero las de bas y detrás las de trans.
pub(crate) const TOTAL: u16 = (BAS.len() + TRANS.len()) as u16;

/// Crea las dos bibliotecas con los números nativos desde `n0`.
pub(crate) fn instalar<M: Memoria>(ex: &mut Exec<M>, n0: u16) -> Result<(u32, u32), Fallo> {
    let bas: alloc::vec::Vec<u16> = (0..BAS.len() as u16).map(|i| n0 + i).collect();
    let b = ex.crear_biblioteca_nativa_con_cc("mathieeedoubbas.library", 40, 1, &bas, 34, &[n0 + 2, n0 + 3])?;
    let t0 = n0 + BAS.len() as u16;
    let trans: alloc::vec::Vec<u16> = (0..TRANS.len() as u16).map(|i| t0 + i).collect();
    let t = ex.crear_biblioteca_nativa("mathieeedoubtrans.library", 40, 1, &trans, 34)?;
    Ok((b, t))
}

fn doble(alta: u32, baja: u32) -> f64 {
    f64::from_bits((alta as u64) << 32 | baja as u64)
}

fn poner(r: &mut Registros, x: f64) {
    let b = x.to_bits();
    r.d[0] = (b >> 32) as u32;
    r.d[1] = b as u32;
}

fn signo(o: Option<core::cmp::Ordering>) -> u32 {
    match o {
        Some(core::cmp::Ordering::Greater) => 1,
        Some(core::cmp::Ordering::Less) => u32::MAX,
        _ => 0,
    }
}

/// La función `i` (0..TOTAL, las de bas y luego las de trans) con los registros `r`: deja el resultado en D0 (y D1
/// si es un `double`). `Err` si `IEEEDPSincos` no puede escribir el coseno.
pub(crate) fn llamar<M: Memoria>(ex: &mut Exec<M>, i: usize, r: &mut Registros) -> Result<(), Fallo> {
    let a = doble(r.d[0], r.d[1]);
    let b = doble(r.d[2], r.d[3]);
    match i {
        0 => {
            r.d[0] = if a.is_nan() {
                0
            } else if a >= 2_147_483_648.0 {
                i32::MAX as u32
            } else if a < -2_147_483_648.0 {
                i32::MIN as u32
            } else {
                a as i32 as u32
            };
        }
        1 => poner(r, r.d[0] as i32 as f64),
        2 => r.d[0] = signo(a.partial_cmp(&b)),
        3 => r.d[0] = signo(a.partial_cmp(&0.0)),
        4 => poner(r, libm::fabs(a)),
        5 => poner(r, -a),
        6 => poner(r, a + b),
        7 => poner(r, a - b),
        8 => poner(r, a * b),
        9 => poner(r, a / b),
        10 => poner(r, libm::floor(a)),
        11 => poner(r, libm::ceil(a)),
        12 => poner(r, libm::atan(a)),
        13 => poner(r, libm::sin(a)),
        14 => poner(r, libm::cos(a)),
        15 => poner(r, libm::tan(a)),
        16 => {
            let (s, c) = libm::sincos(a);
            let cb = c.to_bits();
            let p = r.a[0];
            ex.mem.escribir32(p, (cb >> 32) as u32)?;
            ex.mem.escribir32(p + 4, cb as u32)?;
            poner(r, s);
        }
        17 => poner(r, libm::sinh(a)),
        18 => poner(r, libm::cosh(a)),
        19 => poner(r, libm::tanh(a)),
        20 => poner(r, libm::exp(a)),
        21 => poner(r, libm::log(a)),
        // IEEEDPPow(exp, arg)(d2/d3, d0/d1): arg elevado a exp.
        22 => poner(r, libm::pow(a, b)),
        23 => poner(r, libm::sqrt(a)),
        24 => r.d[0] = (a as f32).to_bits(),
        25 => poner(r, f32::from_bits(r.d[0]) as f64),
        26 => poner(r, libm::asin(a)),
        27 => poner(r, libm::acos(a)),
        28 => poner(r, libm::log10(a)),
        _ => r.d[0] = 0,
    }
    Ok(())
}
