//! M1 (`docs/CHIPS_LOOP.md`, fase 2): una unidad de disco del Amiga vista desde los CIA. Lo que hace con las líneas
//! de mando del CIA-B (puerto B: `/STEP`, `DIR`, `/SIDE`, `/SEL0`-`/SEL3`, `/MTR`) y lo que devuelve al CIA-A (puerto
//! A: `/CHNG`, `/WPRO`, `/TK0`, `/RDY`). Para la máquina entera: DF0 existe; DF1-DF3 no existen (nadie baja sus líneas,
//! que se leen a 1). N1 (fase 3): con disco ([`Disco`], un ADF), el disco gira con el motor en marcha y da sus bytes en
//! MFM ([`crate::mfm`]) al controlador de disco de Paula ([`crate::disco`]), uno cada [`crate::disco::CICLOS_POR_BYTE`],
//! y el pulso del índice al dar la vuelta.
//!
//! Fuentes: el Hardware Reference Manual (capítulo 8 y apéndice de los CIA: las líneas, activas a 0, y "/CHNG baja
//! al sacar el disco y sigue abajo hasta que hay disco y llega un pulso de paso") y, para lo que el manual no
//! detalla, `Peripherals/Drive/FloppyDrive.cpp` del núcleo de vAmiga (MPL-2.0, Dirk W. Hoffmann; cabecera revisada):
//! el registro de identificación (un bit por cada flanco de bajada de `/SELx`, en `/RDY`, que vuelve a empezar al
//! cambiar el motor; la unidad interna da `$00000000`), el paso con el flanco de subida de `/STEP` si la unidad ya
//! estaba elegida, los cilindros 0 a 83, el motor que se toma al bajar `/SELx` y `/RDY` solo con disco y el motor en
//! marcha. N1, del mismo fichero: `/CHNG` sube con cualquier pulso de paso si hay disco (aunque el cabezal no se mueva);
//! sin disco, la unidad da `$FF`; el disco gira byte a byte, y al pasar del último byte de la pista al primero, si la
//! unidad está elegida, el pulso del índice va al pin `FLAG` del CIA-B. Escrito de nuevo en Rust; este fichero es
//! MPL-2.0 como el resto del crate.
//!
//! Simplificaciones: el motor arranca y para en el acto (vAmiga tarda unos cientos de milisegundos; mientras, `/RDY`
//! da el bit de identificación), y los pasos no tienen tiempo mínimo entre ellos ni el cabezal tarda en asentarse. Los
//! cilindros 80 a 83 no tienen nada grabado: dan ceros.

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use crate::mfm::{self, BYTES_PISTA, BYTES_PISTA_ADF, PISTAS, TAM_ADF};

/// El último cilindro al que llega el cabezal (como vAmiga).
pub const ULTIMO_CILINDRO: u8 = 83;

/// Los bits del puerto B del CIA-B (las líneas de mando, activas a 0 salvo `DIR`).
mod prb {
    pub const STEP: u8 = 0x01;
    pub const DIR: u8 = 0x02;
    pub const SIDE: u8 = 0x04;
    pub const SEL0: u8 = 0x08;
    pub const MTR: u8 = 0x80;
}

/// Los bits del puerto A del CIA-A que da la unidad elegida (activos a 0).
pub mod pra {
    pub const CHNG: u8 = 0x04;
    pub const WPRO: u8 = 0x08;
    pub const TK0: u8 = 0x10;
    pub const RDY: u8 = 0x20;
    /// Los cuatro.
    pub const TODAS: u8 = CHNG | WPRO | TK0 | RDY;
}

/// Un disco de 3,5" DD de AmigaDOS, de un ADF: sus 160 pistas, que se pasan a MFM cuando el cabezal llega a ellas.
#[derive(Clone)]
pub struct Disco {
    adf: Vec<u8>,
    /// Protegido contra escritura (de momento, siempre: la unidad solo lee).
    protegido: bool,
    /// La pista ya en MFM (`hecha`), y dónde acaba una palabra igual a `sincro` en ella: el desplazamiento del byte
    /// con el que se completa (ver [`Disco::sincronias`]).
    hecha: Option<u8>,
    mfm: Vec<u8>,
    sincro: Option<u16>,
    sincronias: Vec<u16>,
}

impl fmt::Debug for Disco {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Disco").field("protegido", &self.protegido).field("hecha", &self.hecha).finish()
    }
}

/// Dos discos son iguales si lo son sus datos (lo que está en MFM es una caché).
impl PartialEq for Disco {
    fn eq(&self, otro: &Disco) -> bool {
        self.protegido == otro.protegido && self.adf == otro.adf
    }
}

impl Eq for Disco {}

impl Disco {
    /// El disco de un ADF de [`TAM_ADF`] bytes (un disco DD); si no mide eso, nada.
    pub fn de_adf(adf: &[u8]) -> Option<Disco> {
        if adf.len() != TAM_ADF {
            return None;
        }
        Some(Disco {
            adf: adf.to_vec(),
            protegido: true,
            hecha: None,
            mfm: vec![0; BYTES_PISTA],
            sincro: None,
            sincronias: Vec::new(),
        })
    }

    /// Protegido contra escritura.
    pub fn protegido(&self) -> bool {
        self.protegido
    }

    /// Deja en MFM la pista `pista` (si es del ADF; si no, a cero) y busca en ella dónde acaba la palabra `sincro`.
    fn preparar(&mut self, pista: u8, sincro: u16) {
        if self.hecha != Some(pista) {
            let p = usize::from(pista);
            if p < PISTAS {
                mfm::pista(&self.adf[p * BYTES_PISTA_ADF..(p + 1) * BYTES_PISTA_ADF], pista, &mut self.mfm);
            } else {
                self.mfm.fill(0);
            }
            self.hecha = Some(pista);
            self.sincro = None;
        }
        if self.sincro != Some(sincro) {
            self.sincronias = sincronias(&self.mfm, sincro);
            self.sincro = Some(sincro);
        }
    }

    /// El byte `pos` de la pista ya preparada.
    fn byte(&self, pos: usize) -> u8 {
        self.mfm[pos]
    }

    /// La pista `pista` entera en MFM (para las pruebas).
    pub fn pista_mfm(&mut self, pista: u8) -> &[u8] {
        let s = self.sincro.unwrap_or(mfm::SINCRO);
        self.preparar(pista, s);
        &self.mfm
    }
}

/// Dónde se completa una palabra de 16 bits igual a `sincro` al leer la pista `mfm` de un bit en un bit, dando
/// vueltas: el desplazamiento del byte en el que entra su último bit. En orden.
fn sincronias(mfm: &[u8], sincro: u16) -> Vec<u16> {
    let n = mfm.len();
    let mut v = Vec::new();
    // La palabra que hay al empezar: los dos últimos bytes de la pista.
    let mut d = u16::from_be_bytes([mfm[n - 2], mfm[n - 1]]);
    for (i, &b) in mfm.iter().enumerate() {
        let mut esta = false;
        for k in (0..8).rev() {
            d = (d << 1) | u16::from(b >> k & 1);
            esta |= d == sincro;
        }
        if esta {
            v.push(i as u16);
        }
    }
    v
}

/// Una unidad de disco de 3,5" (con disco dentro o sin él).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disquetera {
    /// 0 a 3: la línea `/SELx` que la elige.
    numero: u8,
    /// La identificación que da por `/RDY`, el bit más alto primero.
    id: u32,
    /// Cuántos bits de la identificación ha dado y el último.
    id_cuenta: u8,
    id_bit: bool,
    /// El motor en marcha.
    motor: bool,
    /// El cilindro bajo el cabezal (0 a [`ULTIMO_CILINDRO`]).
    cilindro: u8,
    /// `/CHNG` arriba: hay disco y ha llegado un paso desde que se metió. Sin disco, siempre `false`.
    cambio_visto: bool,
    /// Las líneas del puerto B del CIA-B la última vez.
    prb: u8,
    /// Cuántos pasos ha dado el cabezal (para la traza).
    pub pasos: u64,
    /// N1: el disco, si hay.
    disco: Option<Disco>,
    /// N1: el byte de la pista que pasa ahora bajo el cabezal (0 a [`BYTES_PISTA`] - 1). Es el mismo para todas: el
    /// disco gira y el cabezal solo cambia de pista.
    posicion: u16,
    /// N1: cuántas vueltas ha dado el disco (para la traza).
    pub vueltas: u64,
}

impl Disquetera {
    /// La unidad interna (DF0): identificación `$00000000`, el cabezal en el cilindro 0 y sin disco.
    ///
    /// Duda: dónde está el cabezal al encender. Aquí en el 0 (vAmiga también); el Kickstart lo lleva al 0 de todos
    /// modos.
    pub fn interna() -> Self {
        Disquetera {
            numero: 0,
            id: 0,
            id_cuenta: 0,
            id_bit: false,
            motor: false,
            cilindro: 0,
            cambio_visto: false,
            prb: 0xFF,
            pasos: 0,
            disco: None,
            posicion: 0,
            vueltas: 0,
        }
    }

    /// N1: mete un disco (sacando el que hubiera). `/CHNG` sigue abajo hasta el primer pulso de paso.
    pub fn meter(&mut self, disco: Disco) {
        self.disco = Some(disco);
        self.cambio_visto = false;
        self.posicion = 0;
    }

    /// N1: saca el disco, si hay. `/CHNG` baja.
    pub fn sacar(&mut self) -> Option<Disco> {
        self.cambio_visto = false;
        self.disco.take()
    }

    /// N1: hay disco.
    pub fn con_disco(&self) -> bool {
        self.disco.is_some()
    }

    /// N1: el disco, si hay.
    pub fn disco(&self) -> Option<&Disco> {
        self.disco.as_ref()
    }

    /// N1: la unidad está elegida (`/SELx` abajo).
    pub fn elegida(&self) -> bool {
        self.elegida_en(self.prb)
    }

    /// N1: el cabezal que lee: el de arriba (1) con `/SIDE` abajo, el de abajo (0) si no.
    pub fn cabezal(&self) -> u8 {
        u8::from(self.prb & prb::SIDE == 0)
    }

    /// N1: la pista bajo el cabezal (cilindro por 2 más el cabezal).
    pub fn pista(&self) -> u8 {
        self.cilindro * 2 + self.cabezal()
    }

    /// N1: el byte de la pista que pasa bajo el cabezal.
    pub fn posicion(&self) -> usize {
        usize::from(self.posicion)
    }

    /// N1: deja lista la pista de debajo del cabezal (en MFM, y dónde acaba en ella la palabra `sincro`). Hay que
    /// llamarla antes de [`Disquetera::byte`] y [`Disquetera::sincronias`] cada vez que pueden haber cambiado la pista
    /// o la palabra.
    pub fn preparar(&mut self, sincro: u16) {
        let p = self.pista();
        if let Some(d) = self.disco.as_mut() {
            d.preparar(p, sincro);
        }
    }

    /// N1: el byte que da la unidad ahora (con la pista preparada): sin disco, `$FF`.
    pub fn byte(&self) -> u8 {
        match &self.disco {
            Some(d) if d.hecha == Some(self.pista()) => d.byte(self.posicion()),
            Some(_) => 0,
            None => 0xFF,
        }
    }

    /// N1: los bytes de la pista preparada en los que se completa la palabra de sincronía (ver
    /// [`Disquetera::preparar`]); vacío sin disco.
    pub fn sincronias(&self) -> &[u16] {
        match &self.disco {
            Some(d) if d.hecha == Some(self.pista()) => &d.sincronias,
            _ => &[],
        }
    }

    /// N1: el disco gira `n` bytes (si el motor está en marcha). Dice cuántas veces ha pasado por el índice (del último
    /// byte al primero).
    pub fn girar(&mut self, n: u64) -> u64 {
        if !self.motor || n == 0 {
            return 0;
        }
        let total = u64::from(self.posicion) + n;
        let largo = BYTES_PISTA as u64;
        self.posicion = (total % largo) as u16;
        let v = total / largo;
        self.vueltas += v;
        v
    }

    /// El cilindro bajo el cabezal.
    pub fn cilindro(&self) -> u8 {
        self.cilindro
    }

    /// El motor en marcha.
    pub fn motor(&self) -> bool {
        self.motor
    }

    fn elegida_en(&self, prb: u8) -> bool {
        prb & (prb::SEL0 << self.numero) == 0
    }

    /// Las líneas del puerto B del CIA-B ahora, sin mirar sus flancos (al conectarla, o tras un `RESET`).
    pub fn sincronizar(&mut self, prb: u8) {
        self.prb = prb;
    }

    /// Las líneas del puerto B del CIA-B cambian a `nuevo`.
    pub fn lineas(&mut self, nuevo: u8) {
        let antes = self.prb;
        self.prb = nuevo;
        let elegida_antes = self.elegida_en(antes);
        if !elegida_antes && self.elegida_en(nuevo) {
            // Flanco de bajada de /SELx: un bit más de la identificación y el motor toma /MTR.
            self.id_cuenta = (self.id_cuenta + 1) % 32;
            self.id_bit = self.id >> (31 - self.id_cuenta) & 1 != 0;
            let motor = nuevo & prb::MTR == 0;
            if motor != self.motor {
                self.motor = motor;
                self.id_cuenta = 0;
            }
        }
        // El paso: flanco de subida de /STEP con la unidad ya elegida.
        if antes & prb::STEP == 0 && nuevo & prb::STEP != 0 && elegida_antes {
            // N1: con disco, cualquier pulso de paso sube /CHNG (vAmiga, `FloppyDrive::step`).
            if self.disco.is_some() {
                self.cambio_visto = true;
            }
            if nuevo & prb::DIR != 0 {
                if self.cilindro > 0 {
                    self.cilindro -= 1;
                    self.pasos += 1;
                }
            } else if self.cilindro < ULTIMO_CILINDRO {
                self.cilindro += 1;
                self.pasos += 1;
            }
        }
    }

    /// Lo que pone en los bits 2-5 del puerto A del CIA-A (activos a 0); los demás, a 1. Sin elegir, todo a 1.
    pub fn senales(&self) -> u8 {
        let mut v = 0xFF;
        if !self.elegida_en(self.prb) {
            return v;
        }
        // /RDY: con el motor parado, el bit de identificación (la interna da 0: arriba); en marcha, abajo si hay disco.
        let listo = if self.motor { self.disco.is_some() } else { self.id_bit };
        if listo {
            v &= !pra::RDY;
        }
        if self.cilindro == 0 {
            v &= !pra::TK0;
        }
        // Sin disco o con el disco protegido, /WPRO abajo; /CHNG, abajo hasta que hay disco y llega un paso.
        if self.disco.as_ref().is_none_or(Disco::protegido) {
            v &= !pra::WPRO;
        }
        if !self.cambio_visto {
            v &= !pra::CHNG;
        }
        v
    }
}
