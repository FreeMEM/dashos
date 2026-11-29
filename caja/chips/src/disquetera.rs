//! M1 (`docs/CHIPS_LOOP.md`, fase 2): una unidad de disco del Amiga vista desde los CIA, sin disco dentro. Lo que
//! hace con las líneas de mando del CIA-B (puerto B: `/STEP`, `DIR`, `/SIDE`, `/SEL0`-`/SEL3`, `/MTR`) y lo que
//! devuelve al CIA-A (puerto A: `/CHNG`, `/WPRO`, `/TK0`, `/RDY`). Para la máquina entera: DF0 existe y no tiene
//! disco; DF1-DF3 no existen (nadie baja sus líneas, que se leen a 1).
//!
//! Fuentes: el Hardware Reference Manual (capítulo 8 y apéndice de los CIA: las líneas, activas a 0, y "/CHNG baja
//! al sacar el disco y sigue abajo hasta que hay disco y llega un pulso de paso") y, para lo que el manual no
//! detalla, `Peripherals/Drive/FloppyDrive.cpp` del núcleo de vAmiga (MPL-2.0, Dirk W. Hoffmann; cabecera revisada):
//! el registro de identificación (un bit por cada flanco de bajada de `/SELx`, en `/RDY`, que vuelve a empezar al
//! cambiar el motor; la unidad interna da `$00000000`), el paso con el flanco de subida de `/STEP` si la unidad ya
//! estaba elegida, los cilindros 0 a 83, el motor que se toma al bajar `/SELx` y `/RDY` solo con disco y el motor en
//! marcha. Escrito de nuevo en Rust; este fichero es MPL-2.0 como el resto del crate.
//!
//! Simplificaciones (sin disco no se notan): el motor arranca y para en el acto (vAmiga tarda unos cientos de
//! milisegundos; mientras, `/RDY` da el bit de identificación), y los pasos no tienen tiempo mínimo entre ellos.

/// El último cilindro al que llega el cabezal (como vAmiga).
pub const ULTIMO_CILINDRO: u8 = 83;

/// Los bits del puerto B del CIA-B (las líneas de mando, activas a 0 salvo `DIR`).
mod prb {
    pub const STEP: u8 = 0x01;
    pub const DIR: u8 = 0x02;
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

/// Una unidad de disco de 3,5" sin disco dentro.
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
        }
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
        // /RDY: sin disco, solo el bit de identificación con el motor parado (la interna da 0: arriba).
        if !self.motor && self.id_bit {
            v &= !pra::RDY;
        }
        if self.cilindro == 0 {
            v &= !pra::TK0;
        }
        // Sin disco: protegida y "se sacó el disco".
        v &= !pra::WPRO;
        if !self.cambio_visto {
            v &= !pra::CHNG;
        }
        v
    }
}
