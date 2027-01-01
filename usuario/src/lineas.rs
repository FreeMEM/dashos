//! lineas-enteras: `lineas-a` y `lineas-b` escriben a la misma hora líneas de más de 256 letras, cada uno las suyas. Ninguna
//! puede salir partida por la del otro. Lo mira `tools/lineas_enteras.py` en la salida del arranque.

use dashos::{ahora_us, dormir_us, println};

const VUELTAS: u64 = 40;
/// Las dos escriben en los múltiplos de esto: así coinciden sin hablarse.
const CADA_US: u64 = 50_000;
/// Más de dos trozos de 256, como la más larga del explorador.
const LETRAS: usize = 600;

struct Letras(&'static str);

impl core::fmt::Display for Letras {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        (0..LETRAS).try_for_each(|_| f.write_str(self.0))
    }
}

pub fn escribir(cual: &'static str) -> u64 {
    for i in 1..=VUELTAS {
        let hora = (ahora_us() / CADA_US + 1) * CADA_US;
        // Lo último, girando: dormir no acaba a la hora justa.
        dormir_us(hora.saturating_sub(ahora_us() + 1000));
        while ahora_us() < hora {
            core::hint::spin_loop();
        }
        println!("  [lineas-{}] {} {} fin", cual, i, Letras(cual));
    }
    0
}
