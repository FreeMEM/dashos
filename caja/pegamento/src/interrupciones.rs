//! M6 (`docs/CHIPS_LOOP.md`): `SetIntVector`, `AddIntServer` y `RemIntServer` de exec para la caja nativa (el modo
//! mixto). Exec es nativo y no tiene vectores de nivel 1 a 6 en el 68k: estas funciones guardan aquí la
//! `struct Interrupt` de cada bit de `INTREQ`, y la caja llama a su código cuando los chips (`chips.rs`, `atender`)
//! piden esa interrupción.
//!
//! Del autodoc de exec (`SetIntVector`, `AddIntServer`, `RemIntServer`), `exec/interrupts.h` y
//! `hardware/intbits.h`, y del capítulo "Exec Interrupts" del ROM Kernel Reference Manual (Libraries): los bits con
//! cadena de servidores son `PORTS`, `COPER`, `VERTB`, `EXTER` y `NMI`; los demás tienen un solo manejador, que borra
//! su bit de `INTREQ`. Un servidor recibe A1 = `is_Data`, A5 = `is_Code`, A6 = ExecBase y A0 = `$DFF000`, y la cadena
//! sigue mientras vuelva con Z puesto (aquí: con D0 a 0, lo que dejan `moveq #0,d0` y la mayoría). Un manejador recibe
//! además D1 = `INTENAR` & `INTREQR`. `AddIntServer` habilita el bit en `INTENA`, como exec en el Amiga.
//!
//! Y `Cause`: la interrupción de software queda pendiente (su `ln_Type` pasa a `NT_SOFTINT`, y una que ya lo está no
//! se pone otra vez) y la caja la llama en cuanto puede: tras la interrupción que la pidió, o en la siguiente llamada
//! nativa (levanta su interrupción de nivel 6 para que sea pronto). Por prioridad (`ln_Pri`, de más a menos), con A1 =
//! `is_Data` y A5 = `is_Code`, y su `ln_Type` vuelve a `NT_INTERRUPT` antes de llamarla. ProTracker la pide desde la
//! interrupción de su temporizador del CIA-B.

use alloc::vec::Vec;
use caja_exec::{Exec, Fallo, Memoria, Registros};

use crate::memoria::MemoriaCaja;

/// `struct Interrupt`: `ln_Type`, `ln_Pri`, `is_Data` e `is_Code`.
const LN_TYPE: u32 = 8;
const LN_PRI: u32 = 9;
/// Los tipos de nodo de una interrupción (`exec/nodes.h`).
const NT_INTERRUPT: u8 = 2;
const NT_SOFTINT: u8 = 11;
const IS_DATA: u32 = 14;
const IS_CODE: u32 = 18;
/// Los bits de `INTREQ` (`hardware/intbits.h`).
pub const INTB_PORTS: u32 = 3;
pub const INTB_COPER: u32 = 4;
pub const INTB_VERTB: u32 = 5;
pub const INTB_EXTER: u32 = 13;
pub const INTB_NMI: u32 = 15;
/// Los bits con cadena de servidores.
const CADENAS: u16 = 1 << INTB_PORTS | 1 << INTB_COPER | 1 << INTB_VERTB | 1 << INTB_EXTER | 1 << INTB_NMI;
/// Donde empiezan los registros de los chips (A0 de los manejadores).
const CUSTOM: u32 = 0x00DF_F000;

/// Las funciones de exec que se atienden aquí (sus números, de `lvo.rs`).
pub const SET_INT_VECTOR: u16 = 27;
pub const ADD_INT_SERVER: u16 = 28;
pub const REM_INT_SERVER: u16 = 29;
pub const CAUSE: u16 = 30;

#[derive(Clone, Copy)]
struct Puesta {
    int: u32,
    pri: i8,
    tarea: u32,
}

#[derive(Default)]
pub struct Interrupciones {
    /// El manejador de cada bit sin cadena (`SetIntVector`).
    vectores: [Option<Puesta>; 16],
    /// Las cadenas de servidores, de más prioridad a menos.
    cadenas: [Vec<Puesta>; 16],
    /// La caja está llamando a una (no se atiende otra por debajo).
    pub atendiendo: bool,
    /// Llamadas hechas y bits que su manejador no borró (los borra la caja).
    pub dadas: u64,
    pub sin_borrar: u64,
    /// Llamadas mal hechas que se han dicho (las 8 primeras).
    pub avisos: u32,
    /// Las interrupciones de software pendientes (`Cause`), de más prioridad a menos.
    blandas: Vec<Puesta>,
}

/// Lo que pide una de estas funciones a la caja después: encender los chips y, si es un servidor nuevo, habilitar su
/// bit en `INTENA`.
pub struct Despues {
    pub habilitar: u16,
    /// `Cause`: hay una interrupción de software nueva; la caja levanta su interrupción para llamarla pronto.
    pub levantar: bool,
}

impl Interrupciones {
    pub fn es_mia(n: u16) -> bool {
        matches!(n, SET_INT_VECTOR | ADD_INT_SERVER | REM_INT_SERVER | CAUSE)
    }

    /// Si hay interrupciones de software pendientes.
    pub fn hay_blandas(&self) -> bool {
        !self.blandas.is_empty()
    }

    /// `Cause(interrupt)(a1)`: pendiente, si no lo estaba ya. Dice si hay que levantar la interrupción de la caja.
    fn cause(&mut self, ex: &mut Exec<MemoriaCaja>, int: u32) -> Result<bool, Fallo> {
        if int == 0 {
            return Err(Fallo::PunteroNulo);
        }
        ex.mem.leer32(int + IS_CODE)?;
        if ex.mem.leer8(int + LN_TYPE)? == NT_SOFTINT || self.blandas.iter().any(|p| p.int == int) {
            return Ok(false);
        }
        ex.mem.escribir8(int + LN_TYPE, NT_SOFTINT)?;
        let pri = ex.mem.leer8(int + LN_PRI)? as i8;
        let k = self.blandas.iter().position(|p| p.pri < pri).unwrap_or(self.blandas.len());
        self.blandas.insert(k, Puesta { int, pri, tarea: ex.tarea_actual() });
        Ok(true)
    }

    /// La siguiente interrupción de software pendiente (ya con `ln_Type` a `NT_INTERRUPT`): su código y sus registros.
    pub fn siguiente_blanda(&mut self, ex: &mut Exec<MemoriaCaja>) -> Option<(u32, Registros)> {
        while !self.blandas.is_empty() {
            let p = self.blandas.remove(0);
            let _ = ex.mem.escribir8(p.int + LN_TYPE, NT_INTERRUPT);
            let (Ok(datos), Ok(codigo)) = (ex.mem.leer32(p.int + IS_DATA), ex.mem.leer32(p.int + IS_CODE)) else {
                continue;
            };
            if codigo == 0 || codigo & 1 != 0 {
                continue;
            }
            let mut r = Registros::default();
            r.a[1] = datos;
            r.a[5] = codigo;
            r.a[6] = ex.base();
            self.dadas += 1;
            return Some((codigo, r));
        }
        None
    }

    /// `SetIntVector(intNumber, interrupt)(d0/a1)`, `AddIntServer(intNumber, interrupt)(d0/a1)` y
    /// `RemIntServer(intNumber, interrupt)(d0/a1)`.
    pub fn llamar(&mut self, ex: &mut Exec<MemoriaCaja>, n: u16, r: &mut Registros) -> Result<Despues, Fallo> {
        let num = r.d[0];
        let int = r.a[1];
        let nada = Despues { habilitar: 0, levantar: false };
        if n == CAUSE {
            let levantar = self.cause(ex, int)?;
            return Ok(Despues { habilitar: 0, levantar });
        }
        if num > 15 {
            r.d[0] = 0;
            return Err(Fallo::Sospechoso { dir: num });
        }
        let cadena = CADENAS & (1 << num) != 0;
        match n {
            SET_INT_VECTOR => {
                // Devuelve el de antes. En un bit con cadena, el Amiga cambiaría el manejador de la cadena: aquí no.
                let antes = self.vectores[num as usize].map_or(0, |p| p.int);
                r.d[0] = antes;
                if cadena {
                    return Err(Fallo::Sospechoso { dir: num });
                }
                self.vectores[num as usize] = if int == 0 {
                    None
                } else {
                    ex.mem.leer32(int + IS_CODE)?;
                    Some(Puesta { int, pri: 0, tarea: ex.tarea_actual() })
                };
                Ok(nada)
            }
            ADD_INT_SERVER => {
                if !cadena || int == 0 {
                    return Err(Fallo::Sospechoso { dir: num });
                }
                ex.mem.leer32(int + IS_CODE)?;
                let pri = ex.mem.leer8(int + LN_PRI)? as i8;
                let c = &mut self.cadenas[num as usize];
                c.retain(|p| p.int != int);
                // Como Enqueue: detrás de las de su misma prioridad.
                let k = c.iter().position(|p| p.pri < pri).unwrap_or(c.len());
                c.insert(k, Puesta { int, pri, tarea: ex.tarea_actual() });
                Ok(Despues { habilitar: if num < 14 { 1 << num } else { 0 }, levantar: false })
            }
            _ => {
                self.cadenas[num as usize].retain(|p| p.int != int);
                Ok(nada)
            }
        }
    }

    /// Una tarea acaba: lo que puso se quita (su código ya no estará).
    pub fn tarea_muerta(&mut self, t: u32) {
        for v in self.vectores.iter_mut() {
            if v.is_some_and(|p| p.tarea == t) {
                *v = None;
            }
        }
        for c in self.cadenas.iter_mut() {
            c.retain(|p| p.tarea != t);
        }
        self.blandas.retain(|p| p.tarea != t);
    }

    /// Si el bit `bit` tiene cadena de servidores.
    pub fn es_cadena(bit: u32) -> bool {
        bit < 16 && CADENAS & (1 << bit) != 0
    }

    /// Lo que hay que llamar para el bit `bit`: los servidores de su cadena, o su manejador. `activas` es
    /// `INTENAR` & `INTREQR` (D1 de un manejador).
    pub fn llamadas(&self, ex: &Exec<MemoriaCaja>, bit: u32, activas: u16) -> Vec<(u32, Registros)> {
        let mut v = Vec::new();
        let mut poner = |p: &Puesta, d1: u32| {
            let (Ok(datos), Ok(codigo)) = (ex.mem.leer32(p.int + IS_DATA), ex.mem.leer32(p.int + IS_CODE)) else {
                return;
            };
            if codigo == 0 || codigo & 1 != 0 {
                return;
            }
            let mut r = Registros::default();
            r.d[1] = d1;
            r.a[0] = CUSTOM;
            r.a[1] = datos;
            r.a[5] = codigo;
            r.a[6] = ex.base();
            v.push((codigo, r));
        };
        if bit >= 16 {
            return v;
        }
        if Self::es_cadena(bit) {
            for p in &self.cadenas[bit as usize] {
                poner(p, 0);
            }
        } else if let Some(p) = &self.vectores[bit as usize] {
            poner(p, u32::from(activas));
        }
        v
    }
}
