//! M3 (`docs/CHIPS_LOOP.md`): el puerto serie de Paula (la UART), solo lo que sale. La ROM de AROS escribe su registro
//! por aquí y espera a que cada byte salga (`TBE` en `SERDATR`); sin la UART se quedaba dando vueltas.
//!
//! This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was not
//! distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//!
//! Fuentes: el Amiga Hardware Reference Manual (capítulo 8, el puerto serie: `SERPER`, `SERDAT`, `SERDATR`) y el núcleo
//! de vAmiga (<https://github.com/dirkwhoffmann/vAmiga>, de Dirk W. Hoffmann, MPL-2.0), del que sale, reescrito en
//! Rust, el paso de cada bit (`Core/Components/Paula/UART/UART.cpp`, `UARTEvents.cpp` y `UART.h`: `pokeSERDAT`,
//! `setSERDAT`, `copyToTransmitShiftRegister`, `serviceTxdEvent`, `spypeekSERDATR` y `pulseWidth`). No se ha leído
//! código de UAE, WinUAE, FS-UAE, Amiberry ni AROS.
//!
//! - `SERPER` (`$032`): los bits 0-14, los ciclos de color de cada bit menos 1. El 15 (`LONG`, 9 bits al recibir) no
//!   cuenta al enviar.
//! - `SERDAT` (`$030`): la palabra a enviar, con sus bits de parada (a 1) encima de los datos. Va al registro de
//!   salida (el "buffer"); si el de desplazamiento está vacío, empieza a salir 1 ciclo de color después (vAmiga: la
//!   escritura llega a la UART un ciclo de color tarde). Al pasar al de desplazamiento (con un bit de arranque a 0
//!   debajo), el buffer queda vacío y `TBE` (bit 0 de `INTREQ`, nivel 1) sube 2 ciclos de color después.
//! - Cada bit dura `SERPER + 1` ciclos de color. En cada uno el registro de desplazamiento corre un bit; cuando queda
//!   a 0 (ya salieron los de parada) se carga el buffer si hay algo. Si no hay nada, al bit siguiente se para.
//! - `SERDATR` (`$018`): `TBE` (13) con el buffer vacío, `TSRE` (12) con el registro de desplazamiento vacío, `RXD`
//!   (11) a 1 (nada conectado: la línea en reposo está alta), `RBF` (14) el bit 11 de `INTREQ`. Sin recepción: `OVRUN`
//!   y los datos, a 0.
//!
//! Lo que sale se guarda, byte a byte, en un anillo ([`Uart::sacar`]); lo que no cabe se cuenta y se pierde. Sin
//! recepción ni `UARTBRK` (`ADKCON` bit 11): nadie está conectado al otro lado.

use crate::CICLOS_POR_COLOR;

/// Los registros del puerto serie, por su desplazamiento desde `$DFF000`.
pub mod reg {
    pub const SERDATR: u32 = 0x018;
    pub const SERDAT: u32 = 0x030;
    pub const SERPER: u32 = 0x032;
}

/// Los bits de `SERDATR`.
pub mod serdatr {
    pub const RBF: u16 = 0x4000;
    pub const TBE: u16 = 0x2000;
    pub const TSRE: u16 = 0x1000;
    pub const RXD: u16 = 0x0800;
}

/// Los bytes que caben en el anillo de lo que sale.
pub const ANILLO: usize = 4096;

/// La UART de Paula, solo la salida.
#[derive(Clone, Debug)]
pub struct Uart {
    serper: u16,
    /// El registro de salida (lo último escrito en `SERDAT` que aún no ha pasado al de desplazamiento); 0, vacío.
    buffer: u16,
    /// El registro de desplazamiento, con el bit que está en la línea en el bit 0; 0, vacío.
    registro: u16,
    /// La hora del siguiente bit, con la salida en marcha.
    bit: Option<u64>,
    /// La hora en que sube `TBE` en `INTREQ`.
    tbe: Option<u64>,
    anillo: [u8; ANILLO],
    primero: usize,
    cuantos: usize,
    perdidos: u64,
}

impl Default for Uart {
    fn default() -> Self {
        Uart {
            serper: 0,
            buffer: 0,
            registro: 0,
            bit: None,
            tbe: None,
            anillo: [0; ANILLO],
            primero: 0,
            cuantos: 0,
            perdidos: 0,
        }
    }
}

impl Uart {
    /// Los ciclos de CPU de cada bit.
    fn pulso(&self) -> u64 {
        (u64::from(self.serper & 0x7FFF) + 1) * CICLOS_POR_COLOR
    }

    /// Escribe `SERDAT` o `SERPER` a la hora `ahora`. Dice si `off` es uno de ellos.
    pub fn escribir_registro(&mut self, off: u32, v: u16, ahora: u64) -> bool {
        match off {
            reg::SERPER => self.serper = v,
            reg::SERDAT => {
                self.buffer = v;
                if self.registro == 0 && self.buffer != 0 && self.bit.is_none() {
                    self.bit = Some(ahora + CICLOS_POR_COLOR);
                }
            }
            _ => return false,
        }
        true
    }

    /// `SERDATR`, con el bit `RBF` de `intreq`.
    pub fn serdatr(&self, intreq: u16) -> u16 {
        let mut v = serdatr::RXD;
        if intreq & crate::int::RBF != 0 {
            v |= serdatr::RBF;
        }
        if self.buffer == 0 {
            v |= serdatr::TBE;
        }
        if self.registro == 0 {
            v |= serdatr::TSRE;
        }
        v
    }

    /// El buffer pasa al registro de desplazamiento a la hora `t`: el byte sale y `TBE` sube después.
    fn cargar(&mut self, t: u64) {
        let byte = self.buffer as u8;
        if self.cuantos == ANILLO {
            self.perdidos += 1;
        } else {
            self.anillo[(self.primero + self.cuantos) % ANILLO] = byte;
            self.cuantos += 1;
        }
        self.registro = self.buffer << 1;
        self.buffer = 0;
        self.tbe = Some(t + 2 * CICLOS_POR_COLOR);
    }

    /// Pone la salida al día hasta `hora` (incluida) y sube `TBE` en `intreq` cuando toca.
    pub fn avanzar(&mut self, hora: u64, intreq: &mut u16) {
        loop {
            let t = match (self.bit, self.tbe) {
                (Some(b), Some(i)) => b.min(i),
                (Some(b), None) => b,
                (None, Some(i)) => i,
                (None, None) => return,
            };
            if t > hora {
                return;
            }
            if self.tbe == Some(t) {
                self.tbe = None;
                *intreq |= crate::int::TBE;
                continue;
            }
            // El bit de la hora t.
            if self.registro == 0 {
                if self.buffer == 0 {
                    self.bit = None;
                    continue;
                }
                self.cargar(t);
            } else {
                self.registro >>= 1;
                if self.registro == 0 && self.buffer != 0 {
                    self.cargar(t);
                }
            }
            self.bit = Some(t + self.pulso());
        }
    }

    /// La hora en que sube `TBE`, si va a subir. Los bits no cambian `INTREQ` por sí solos: no hacen falta como suceso,
    /// porque se ponen al día en cada acceso.
    pub fn siguiente_suceso(&self) -> Option<u64> {
        if self.tbe.is_some() {
            return self.tbe;
        }
        // Sin TBE pendiente: el próximo que puede subirlo es la carga del buffer, en un bit.
        if self.buffer != 0 { self.bit } else { None }
    }

    /// Saca en `buf` los bytes que han salido. Dice cuántos.
    pub fn sacar(&mut self, buf: &mut [u8]) -> usize {
        let n = self.cuantos.min(buf.len());
        for b in buf.iter_mut().take(n) {
            *b = self.anillo[self.primero];
            self.primero = (self.primero + 1) % ANILLO;
        }
        self.cuantos -= n;
        n
    }

    /// Los bytes perdidos porque nadie los sacó a tiempo.
    pub fn perdidos(&self) -> u64 {
        self.perdidos
    }
}
