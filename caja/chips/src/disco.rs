//! N1 (`docs/CHIPS_LOOP.md`, fase 3): el controlador de disco de Paula y el DMA de disco de Agnus. Solo lectura: lo
//! que el DMA escribiría en el disco se lee de la chip RAM y se pierde (el disco está protegido).
//!
//! # Los registros
//!
//! - `DSKPTH`/`DSKPTL` (`$020`/`$022`): dónde lee o escribe el DMA en la chip RAM (Agnus).
//! - `DSKLEN` (`$024`): el bit 15 (`DMAEN`) enciende el DMA y el 14 (`WRITE`) lo pone a escribir; los bits 0-13, las
//!   palabras. El DMA empieza al escribir `DSKLEN` dos veces seguidas con `DMAEN` (y con `WRITE`, para escribir), para
//!   que un programa perdido no borre el disco. Escribirlo con `DMAEN` a 0 lo para. Con 0 palabras, `DSKBLK` en el acto.
//! - `DSKSYNC` (`$07E`): la palabra de sincronía (la de AmigaDOS, `$4489`).
//! - `ADKCON` (de Paula, `$09E`): con `WORDSYNC` (bit 10), el DMA de lectura espera a ver la palabra de `DSKSYNC` y
//!   empieza con lo que viene después; sin él, en el acto. `MFMPREC` (12), `FAST` (8) y la precompensación (13-14) son
//!   de la escritura y del separador de datos: aquí la unidad da siempre MFM a 2 µs por bit, y no se miran.
//! - `DSKBYTR` (`$01A`, solo lectura): el bit 15 (`DSKBYT`) dice que ha llegado un byte desde la última lectura (y se
//!   borra al leerlo), el 14 (`DMAON`) que el DMA está en marcha, el 13 (`DISKWRITE`) el bit `WRITE` de `DSKLEN`, el 12
//!   (`WORDEQUAL`) que la palabra de sincronía acaba de pasar (durante 2 µs), y los bits 0-7 el último byte.
//! - `DSKDAT` (`$026`): lo escribe el DMA; el 68k no hace nada con él.
//! - El DMA va con `DMAEN` y `DSKEN` (bit 4) de `DMACON`. Sin ellos, las palabras se pierden (no cuentan).
//!
//! # El tiempo
//!
//! La unidad elegida da un byte cada [`CICLOS_POR_BYTE`] ciclos (0,2 s por vuelta de [`crate::mfm::BYTES_PISTA`]
//! bytes, a 300 rpm), a la hora `k * CICLOS_POR_BYTE` de los chips; sus 8 bits entran a la vez en el registro de
//! desplazamiento. Cada vez que los últimos 16 bits son la palabra de `DSKSYNC` sube `DSKSYN` en `INTREQ` (haya DMA o
//! no). Cada 16 bits desde que empezó (o desde la sincronía que lo hizo empezar), una palabra va a la chip RAM en
//! `DSKPT`, que avanza, y al acabar las palabras de `DSKLEN` sube `DSKBLK` y el DMA se para. Sin unidad elegida llegan
//! ceros; con la unidad elegida sin disco, `$FF`; con disco y el motor parado, siempre el mismo byte.
//!
//! Fuentes: el Hardware Reference Manual (capítulo 8: los registros, `DSKLEN` dos veces, `WORDSYNC`, las interrupciones
//! y el ritmo de 2 µs por bit) y `Components/Paula/DiskController/DiskController.cpp`, `DiskControllerRegs.cpp` y
//! `DiskControllerEvents.cpp` de vAmiga (MPL-2.0, Dirk W. Hoffmann; cabeceras revisadas): los estados del DMA (parado,
//! esperando la sincronía, leyendo, escribiendo), que la sincronía vuelve a contar los bits de la palabra solo al pasar
//! de esperar a leer, `DSKBYTR` (`WORDEQUAL` durante 2 µs), lo que llega sin unidad o sin disco, y un byte cada 1/12668
//! de vuelta. Escrito de nuevo en Rust; este fichero es MPL-2.0 como el resto del crate.
//!
//! Simplificaciones: no hay FIFO ni huecos de DMA: cada palabra va a la chip RAM en cuanto se completa, sin robar ciclos
//! a nadie. La escritura no graba nada (solo lectura).

use crate::cia::Cia;
use crate::disquetera::Disquetera;
use crate::memoria::MemoriaChip;

/// Ciclos del 68000 entre dos bytes del disco: 0,2 s por vuelta (300 rpm) entre los 12 668 bytes de una pista
/// (7 093 790 / 5 / 12 668 = 112,0).
pub const CICLOS_POR_BYTE: u64 = 112;
/// Lo que dura `WORDEQUAL` en `DSKBYTR` tras la sincronía: 2 µs (un bit).
const CICLOS_WORDEQUAL: u64 = 14;
/// `ADKCON`: esperar la palabra de sincronía.
pub const WORDSYNC: u16 = 0x0400;

/// Los registros del disco, por su desplazamiento desde `$DFF000`.
pub mod reg {
    pub const DSKBYTR: u32 = 0x01A;
    pub const DSKPTH: u32 = 0x020;
    pub const DSKPTL: u32 = 0x022;
    pub const DSKLEN: u32 = 0x024;
    pub const DSKDAT: u32 = 0x026;
    pub const DSKSYNC: u32 = 0x07E;
}

/// En qué está el DMA del disco.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estado {
    Parado,
    /// Leer, cuando pase la palabra de sincronía.
    Esperando,
    Leyendo,
    /// Escribir: se leen las palabras de la chip RAM y se pierden (el disco está protegido).
    Escribiendo,
}

/// El controlador de disco de Paula y el puntero del DMA de Agnus.
#[derive(Clone, Debug)]
pub struct Controlador {
    estado: Estado,
    dsklen: u16,
    dskpt: u32,
    dsksync: u16,
    /// Los últimos 16 bits que han llegado.
    desplazamiento: u16,
    /// Los bits de la palabra en curso (leyendo) o los bytes (escribiendo).
    bits: u32,
    /// `DSKBYTR`: el último byte, con el bit 15 si no se ha leído.
    entrante: u16,
    /// La hora de la última sincronía.
    sincronia: Option<u64>,
    /// La máscara de `DSKPT` (OCS: 512 KB).
    mascara: u32,
    /// Cuántos DMA han acabado (`DSKBLK`) y cuántas palabras han ido a la chip RAM (para la traza).
    pub bloques: u64,
    pub palabras: u64,
}

impl Default for Controlador {
    fn default() -> Self {
        Controlador {
            estado: Estado::Parado,
            dsklen: 0,
            dskpt: 0,
            dsksync: crate::mfm::SINCRO,
            desplazamiento: 0,
            bits: 0,
            entrante: 0,
            sincronia: None,
            mascara: 0x0007_FFFE,
            bloques: 0,
            palabras: 0,
        }
    }
}

/// Lo que da cada vez la unidad elegida: siempre lo mismo (sin disco, sin unidad, con el motor parado) o los bytes del
/// disco que gira.
enum Fuente {
    Fija(u8),
    Disco,
}

impl Controlador {
    /// En qué está el DMA.
    pub fn estado(&self) -> Estado {
        self.estado
    }

    /// `DSKSYNC`.
    pub fn dsksync(&self) -> u16 {
        self.dsksync
    }

    /// M6: una chip RAM mayor que la de OCS (la máscara de `DSKPT`).
    pub fn poner_mascara_chip(&mut self, m: u32) {
        self.mascara = (m | 0x0007_FFFE) & 0x00FF_FFFE;
    }

    /// `DSKBYTR` a la hora `hora`. Leerlo borra `DSKBYT`.
    pub fn dskbytr(&mut self, hora: u64, dma: bool) -> u16 {
        let mut v = self.entrante;
        if dma && self.estado != Estado::Parado {
            v |= 0x4000;
        }
        if self.dsklen & 0x4000 != 0 {
            v |= 0x2000;
        }
        if self.sincronia.is_some_and(|s| hora.saturating_sub(s) <= CICLOS_WORDEQUAL) {
            v |= 0x1000;
        }
        self.entrante &= 0x7FFF;
        v
    }

    /// Escribe un registro del disco. Dice si `off` es uno de ellos. `adkcon`: el de Paula; `intreq`, para `DSKBLK`.
    pub fn escribir_registro(&mut self, off: u32, v: u16, adkcon: u16, intreq: &mut u16) -> bool {
        match off {
            reg::DSKPTH => self.dskpt = (self.dskpt & 0xFFFF) | (u32::from(v) << 16),
            reg::DSKPTL => self.dskpt = (self.dskpt & !0xFFFF) | u32::from(v & 0xFFFE),
            reg::DSKSYNC => self.dsksync = v,
            reg::DSKDAT => {}
            reg::DSKLEN => self.escribir_dsklen(v, adkcon, intreq),
            _ => return false,
        }
        true
    }

    fn escribir_dsklen(&mut self, v: u16, adkcon: u16, intreq: &mut u16) {
        let antes = self.dsklen;
        self.dsklen = v;
        if v & 0x8000 == 0 {
            self.parar();
        }
        if antes & v & 0x8000 == 0 {
            return;
        }
        if v & 0x3FFF == 0 {
            *intreq |= crate::int::DSKBLK;
            self.bloques += 1;
            return;
        }
        if antes & v & 0x4000 != 0 {
            self.estado = Estado::Escribiendo;
            self.bits = 0;
        } else if adkcon & WORDSYNC != 0 {
            self.estado = Estado::Esperando;
        } else {
            // Sin FIFO: la primera palabra se completa con el byte que falta del que está entrando.
            self.estado = Estado::Leyendo;
            self.bits %= 8;
        }
    }

    fn parar(&mut self) {
        self.estado = Estado::Parado;
        self.dsklen = 0;
    }

    /// Lo que da ahora la unidad elegida.
    fn fuente(df0: Option<&Disquetera>) -> Fuente {
        match df0 {
            Some(d) if d.elegida() => {
                if !d.con_disco() {
                    Fuente::Fija(0xFF)
                } else if !d.motor() {
                    Fuente::Fija(d.byte())
                } else {
                    Fuente::Disco
                }
            }
            _ => Fuente::Fija(0),
        }
    }

    /// Pone al día el disco de `desde` a `hasta` (las horas de los chips): los bytes que llegan en (`desde`, `hasta`],
    /// el giro de DF0 (con el pulso del índice al `FLAG` del CIA-B, si está elegida) y el DMA en `mem` (si `dma`, con
    /// `DMAEN` y `DSKEN`).
    #[allow(clippy::too_many_arguments)]
    pub fn avanzar(
        &mut self,
        desde: u64,
        hasta: u64,
        df0: Option<&mut Disquetera>,
        mem: &mut dyn MemoriaChip,
        dma: bool,
        intreq: &mut u16,
        cia_b: &mut Cia,
    ) {
        let mut df0 = df0;
        if let Some(d) = df0.as_deref_mut() {
            d.preparar(self.dsksync);
        }
        let mut k = desde / CICLOS_POR_BYTE + 1;
        let fin = hasta / CICLOS_POR_BYTE;
        while k <= fin {
            let fuente = Self::fuente(df0.as_deref());
            let girando_elegida = df0.as_deref().is_some_and(|d| d.motor() && d.elegida());
            if let (Fuente::Fija(b), Estado::Parado, false) = (&fuente, self.estado, girando_elegida) {
                // Nada cambia de byte a byte: el giro de golpe (sin índice: no está elegida o no gira) y, de los bytes,
                // los últimos (bastan tres para llenar el registro y ver la sincronía).
                let b = *b;
                let n = fin - k + 1;
                if let Some(d) = df0.as_deref_mut() {
                    d.girar(n);
                }
                for j in fin.saturating_sub(2).max(k)..=fin {
                    self.byte(b, j * CICLOS_POR_BYTE, mem, dma, intreq);
                }
                break;
            }
            let b = match fuente {
                Fuente::Fija(b) => b,
                Fuente::Disco => df0.as_deref().map_or(0, Disquetera::byte),
            };
            self.byte(b, k * CICLOS_POR_BYTE, mem, dma, intreq);
            if let Some(d) = df0.as_deref_mut()
                && d.girar(1) > 0
                && d.elegida()
            {
                cia_b.flag();
            }
            k += 1;
        }
    }

    /// Llega el byte `b` a la hora `hora`.
    fn byte(&mut self, b: u8, hora: u64, mem: &mut dyn MemoriaChip, dma: bool, intreq: &mut u16) {
        self.entrante = 0x8000 | u16::from(b);
        if self.estado == Estado::Escribiendo {
            // Una palabra de la chip RAM cada dos bytes; no se graba.
            self.bits += 1;
            if self.bits == 2 {
                self.bits = 0;
                if dma {
                    let _ = mem.leer_palabra(self.dskpt & self.mascara);
                    self.dskpt = self.dskpt.wrapping_add(2);
                    self.una_palabra_menos(intreq);
                }
            }
            return;
        }
        for i in (0..8).rev() {
            self.desplazamiento = (self.desplazamiento << 1) | u16::from(b >> i & 1);
            self.bits += 1;
            if self.desplazamiento == self.dsksync {
                self.sincronia = Some(hora);
                *intreq |= crate::int::DSKSYN;
                if self.estado == Estado::Esperando {
                    self.estado = Estado::Leyendo;
                    self.bits = 0;
                }
            }
            if self.bits >= 16 {
                self.bits = 0;
                if self.estado == Estado::Leyendo && dma {
                    mem.escribir_palabra(self.dskpt & self.mascara, self.desplazamiento);
                    mem.escrito_por_dma(self.dskpt & self.mascara, 2);
                    self.dskpt = self.dskpt.wrapping_add(2);
                    self.palabras += 1;
                    self.una_palabra_menos(intreq);
                }
            }
        }
    }

    fn una_palabra_menos(&mut self, intreq: &mut u16) {
        let n = (self.dsklen & 0x3FFF).wrapping_sub(1) & 0x3FFF;
        self.dsklen = (self.dsklen & 0xC000) | n;
        if n == 0 {
            *intreq |= crate::int::DSKBLK;
            self.bloques += 1;
            self.parar();
        }
    }

    /// La hora (de los chips) del próximo suceso del disco después de `hora`: el fin del DMA (`DSKBLK`), la próxima
    /// sincronía si el DMA la espera o si `DSKSYN` está habilitada (`sincronia_habilitada`), y el próximo índice si el
    /// CIA-B tiene habilitado `FLAG` (`indice_habilitado`). Necesita la pista preparada (tras [`Controlador::avanzar`]).
    pub fn siguiente_suceso(
        &self,
        hora: u64,
        df0: Option<&Disquetera>,
        dma: bool,
        sincronia_habilitada: bool,
        indice_habilitado: bool,
    ) -> Option<u64> {
        let k0 = hora / CICLOS_POR_BYTE + 1;
        let en = |bytes: u64| (k0 + bytes) * CICLOS_POR_BYTE;
        let n = u64::from(self.dsklen & 0x3FFF);
        let mut t: Option<u64> = None;
        let mut min = |x: u64| t = Some(t.map_or(x, |y| y.min(x)));
        match self.estado {
            Estado::Leyendo if dma && n > 0 => {
                let bits = 16 * n - u64::from(self.bits.min(15));
                min(en(bits.div_ceil(8) - 1));
            }
            Estado::Escribiendo if dma && n > 0 => min(en(2 * n - u64::from(self.bits.min(1)) - 1)),
            _ => {}
        }
        let Some(d) = df0 else { return t };
        if !(d.elegida() && d.motor()) {
            return t;
        }
        let largo = crate::mfm::BYTES_PISTA as u64;
        let pos = d.posicion() as u64;
        if self.estado == Estado::Esperando || sincronia_habilitada {
            let s = d.sincronias();
            let siguiente = s.iter().map(|&p| u64::from(p)).find(|&p| p >= pos);
            if let Some(p) = siguiente.or_else(|| s.first().map(|&p| u64::from(p) + largo)) {
                min(en(p - pos));
            }
        }
        if indice_habilitado {
            min(en(largo - 1 - pos));
        }
        t
    }
}
