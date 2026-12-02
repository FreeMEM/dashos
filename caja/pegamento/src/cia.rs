//! `ciaa.resource` y `ciab.resource` nativos (de la rama amiga-apps; M6, `docs/CHIPS_LOOP.md`: sobre los CIA de
//! verdad).
//!
//! Los reproductores de módulos (ProTracker, OctaMED) piden un temporizador de la CIA-B con `AddICRVector` y lo
//! programan escribiendo en sus registros: el periodo en `TALO`/`TAHI` (`$BFD400`, `$BFD500`) y la marcha en `CRA`
//! (`$BFDE00`). Desde M6, lo que hay en esas direcciones son los CIA de `caja/chips` (el modo mixto, `chips.rs`):
//! `AddICRVector` los enciende si no lo estaban, y la máscara del recurso (`AbleICR`) es la del `ICR` del CIA. Cuando
//! el CIA pide su interrupción (`PORTS` el A, `EXTER` el B), la caja lee el `ICR` (`chips.rs`, `atender`) y llama a la
//! interrupción de cada bit que tenga vector y esté en la máscara, como el servidor del recurso en el Amiga.
//!
//! Escrito del autodoc de cia.resource (`AddICRVector`, `RemICRVector`, `AbleICR`, `SetICR`), `hardware/cia.h` y el
//! Hardware Reference Manual (los registros y sus direcciones). Sin código de nadie.

use alloc::vec::Vec;
use caja_exec::{Exec, Fallo, Memoria, Registros};

use crate::memoria::MemoriaCaja;

pub const FUNCIONES: [&str; 4] = ["AddICRVector", "RemICRVector", "AbleICR", "SetICR"];
/// `struct Interrupt`: `is_Data` e `is_Code`.
const IS_DATA: u32 = 14;
const IS_CODE: u32 = 18;

/// Lo que pide una función del recurso a la caja después (`lib.rs`): encender los chips y poner la máscara del `ICR`
/// en el CIA, o pedir la interrupción de un bit puesto con `SetICR`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Despues {
    Nada,
    /// La máscara del recurso cambió (o hay un vector nuevo): los chips, encendidos, y la máscara en el CIA.
    Mascara,
    /// `SetICR` marcó bits como pendientes en el CIA `0` (A) o `1` (B): su interrupción.
    Pedir(usize),
}

pub struct Cias {
    pub bases: [u32; 2],
    n0: u16,
    /// La `struct Interrupt` de cada bit del ICR (0 TA, 1 TB, 2 ALRM, 3 SP, 4 FLG) y la tarea que la puso.
    vect: [[u32; 5]; 2],
    tareas: [[u32; 5]; 2],
    /// La máscara de cada CIA (la de `AbleICR`, que se pone también en el `ICR` del CIA).
    pub mascara: [u8; 2],
    /// Los bits que `SetICR` puso como pendientes, para la siguiente interrupción.
    pendiente: [u8; 2],
    /// Interrupciones dadas (para las medidas).
    pub dadas: u64,
}

impl Cias {
    pub fn instalar(ex: &mut Exec<MemoriaCaja>, n0: u16) -> Result<Cias, Fallo> {
        let a: Vec<u16> = (0..4).map(|i| n0 + i).collect();
        let b: Vec<u16> = (4..8).map(|i| n0 + i).collect();
        let ba = ex.crear_recurso_nativo("ciaa.resource", 40, &a)?;
        let bb = ex.crear_recurso_nativo("ciab.resource", 40, &b)?;
        Ok(Cias { bases: [ba, bb], n0, vect: [[0; 5]; 2], tareas: [[0; 5]; 2], mascara: [0; 2], pendiente: [0; 2], dadas: 0 })
    }

    pub fn es_mio(&self, n: u16) -> bool {
        (self.n0..self.n0 + 8).contains(&n)
    }

    /// La función `n` con los registros `r` (D0 el resultado). Un error de memoria, `Err`.
    pub fn llamar(&mut self, ex: &mut Exec<MemoriaCaja>, n: u16, r: &mut Registros) -> Result<Despues, Fallo> {
        let i = (n - self.n0) as usize;
        let (cia, f) = (i / 4, i % 4);
        match f {
            // AddICRVector(resource, iCRBit, interrupt)(a6/d0/a1): 0 si es suyo; si ya era de otro, esa interrupción.
            // Como en el Amiga, el bit queda habilitado.
            0 => {
                let bit = r.d[0] as usize;
                if bit > 4 || r.a[1] == 0 {
                    r.d[0] = r.a[1].max(1);
                    return Err(Fallo::PunteroNulo);
                }
                ex.mem.leer32(r.a[1] + IS_CODE)?;
                if self.vect[cia][bit] != 0 {
                    r.d[0] = self.vect[cia][bit];
                    return Ok(Despues::Nada);
                }
                self.vect[cia][bit] = r.a[1];
                self.tareas[cia][bit] = ex.tarea_actual();
                self.mascara[cia] |= 1 << bit;
                r.d[0] = 0;
                Ok(Despues::Mascara)
            }
            // RemICRVector(resource, iCRBit, interrupt)(a6/d0/a1): el bit queda deshabilitado.
            1 => {
                let bit = r.d[0] as usize;
                if bit <= 4 && self.vect[cia][bit] == r.a[1] {
                    self.vect[cia][bit] = 0;
                    self.tareas[cia][bit] = 0;
                    self.mascara[cia] &= !(1 << bit);
                    return Ok(Despues::Mascara);
                }
                Ok(Despues::Nada)
            }
            // AbleICR(resource, mask)(a6/d0): con el bit 7, enciende los bits de la máscara; sin él, los apaga.
            // Devuelve la máscara de antes.
            2 => {
                let antes = self.mascara[cia];
                let m = r.d[0] as u8;
                if m & 0x80 != 0 {
                    self.mascara[cia] |= m & 0x1F;
                } else {
                    self.mascara[cia] &= !(m & 0x1F);
                }
                r.d[0] = antes as u32;
                Ok(if m & 0x1F != 0 { Despues::Mascara } else { Despues::Nada })
            }
            // SetICR(resource, mask)(a6/d0): lo pendiente de antes; con el bit 7, se marca como pendiente (y llega su
            // interrupción); sin él, se borra.
            _ => {
                let antes = self.pendiente[cia];
                let m = r.d[0] as u8;
                r.d[0] = antes as u32;
                if m & 0x80 != 0 {
                    self.pendiente[cia] |= m & 0x1F;
                    return Ok(if m & 0x1F != 0 { Despues::Pedir(cia) } else { Despues::Nada });
                }
                self.pendiente[cia] &= !(m & 0x1F);
                Ok(Despues::Nada)
            }
        }
    }

    /// Una tarea acaba: sus interrupciones se quitan (su código ya no estará). Dice si cambió alguna máscara.
    pub fn tarea_muerta(&mut self, t: u32) -> bool {
        let mut cambio = false;
        for cia in 0..2 {
            for bit in 0..5 {
                if self.tareas[cia][bit] == t && self.vect[cia][bit] != 0 {
                    self.vect[cia][bit] = 0;
                    self.tareas[cia][bit] = 0;
                    self.mascara[cia] &= !(1 << bit);
                    cambio = true;
                }
            }
        }
        cambio
    }

    /// La interrupción del CIA `cia` con los bits `icr` leídos de su `ICR` (y los pendientes de `SetICR`): las
    /// interrupciones que hay que llamar, en orden de bit (su código y sus registros: A1 = `is_Data`, A5 = `is_Code`,
    /// A6 = ExecBase, D1 = el bit).
    pub fn vencidas(&mut self, ex: &Exec<MemoriaCaja>, cia: usize, icr: u8) -> Vec<(u32, Registros)> {
        let bits = (icr | self.pendiente[cia]) & self.mascara[cia] & 0x1F;
        self.pendiente[cia] &= !bits;
        let mut v = Vec::new();
        for bit in 0..5 {
            let i = self.vect[cia][bit];
            if bits & (1 << bit) == 0 || i == 0 {
                continue;
            }
            let (Ok(datos), Ok(codigo)) = (ex.mem.leer32(i + IS_DATA), ex.mem.leer32(i + IS_CODE)) else { continue };
            if codigo == 0 || codigo & 1 != 0 {
                continue;
            }
            let mut r = Registros::default();
            r.a[1] = datos;
            r.a[5] = codigo;
            r.a[6] = ex.base();
            r.d[1] = 1 << bit;
            self.dadas += 1;
            v.push((codigo, r));
        }
        v
    }
}
