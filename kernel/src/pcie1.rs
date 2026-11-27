//! El conector PCIe externo de la Raspberry Pi 5 (el `pcie1` de la BCM2712, x1) y el NVMe de detrás: levantar el
//! controlador y el enlace, enumerar el bus 1, colocar la BAR 0 del NVMe y leer sus registros. Solo lee del disco: nada
//! de lo de aquí manda una orden al NVMe (eso lo hace el servicio `nvme`, en solo lectura en la Pi 5).
//!
//! Escrito solo con `docs/spec/hw/pcie-bcm2712.md` (sala limpia: nada de Linux ni de U-Boot); "§" son sus secciones y
//! "paso N" los de su §4.4 (el arranque) y su §9.2 (el diagnóstico). Cada uno de los 13 pasos de §9.2 tiene su línea en
//! el panel, con BIEN o MAL y lo leído: con una foto de la pantalla se sabe dónde se paró. Los pasos 10 a 13 los escribe
//! el servicio `nvme` ("[nvme] paso N", `pantalla.rs` los pone en su sitio).
//!
//! Sin dependencias: lo prueba el PC con un modelo falso (`make prueba`, `rustc --test`; las pruebas al final). El kernel
//! le da un `Bus` con los registros de verdad y una espera (`diagnostico::nvme_pi5`).
//!
//! Los cuidados de la especificación: no leer nada del pcie1 con su puente en reinicio (§9.2, paso 2); no relanzar la
//! calibración compartida (rescal) si ya está hecha (§4.2); el paso 14 (lo propio de la 2712: la PLL a 54 MHz y que una
//! lectura fallida dé todo unos en lugar de un error que mate la CPU) antes de cualquier acceso al bus 1; nunca el bus 1
//! con el enlace caído (§6.1); no tocar las líneas del puente de los otros dos controladores (el RP1 va por el pcie2);
//! no tocar la corriente del conector (§5); no dejar el puente en reinicio al acabar (§4.2).

use core::fmt::{self, Arguments, Write};

/// Leer y escribir registros de 32 bits por su dirección física, y esperar. `leer` da `None` si el bus da error.
pub trait Bus {
    fn leer(&mut self, fisica: u64) -> Option<u32>;
    fn escribir(&mut self, fisica: u64, v: u32);
    fn esperar_us(&mut self, us: u64);
}

/// Lo que sale: las líneas del panel (el paso, de 1 a 13; BIEN, MAL o solo un dato; el texto) y las del registro.
pub trait Salida {
    fn panel(&mut self, paso: usize, bien: Option<bool>, args: Arguments);
    fn registro(&mut self, args: Arguments);
}

/// El modo de CLKREQ# del árbol (`brcm,clkreq-mode`).
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub enum Clkreq {
    #[default]
    Ninguno,
    Seguro,
    PorOmision,
    SinL1ss,
    Otro,
}

impl Clkreq {
    fn nombre(self) -> &'static str {
        match self {
            Clkreq::Ninguno => "sin modo",
            Clkreq::Seguro => "safe",
            Clkreq::PorOmision => "default",
            Clkreq::SinL1ss => "no-l1ss",
            Clkreq::Otro => "otro",
        }
    }
}

/// Lo que dice el árbol del nodo `pcie@1000110000` y de lo que lo rodea (§2).
#[derive(Clone, Copy, Debug)]
pub struct Datos {
    /// Los registros del controlador (`reg`).
    pub rc: u64,
    /// `status` es "okay" (o no está). Con "disabled" se sigue igualmente (§9.2, paso 1).
    pub encendido: bool,
    /// `max-link-speed` (2 si no está).
    pub generacion: u32,
    pub clkreq: Clkreq,
    /// `brcm,tperst-clk-ms` (0 si no está).
    pub tperst_ms: u32,
    /// `aspm-no-l0s`.
    pub sin_l0s: bool,
    /// La ventana de salida de memoria de 32 bits (`ranges`): (PCI, CPU, tamaño).
    pub salida: Option<(u64, u64, u64)>,
    /// Si el principio de esa ventana (donde van las BAR) está en el mapa del kernel como aparato.
    pub salida_en_mapa: bool,
    /// La ventana de entrada que lleva a la RAM desde la física 0 (`dma-ranges`): (PCI, CPU, tamaño).
    pub entrada: Option<(u64, u64, u64)>,
    /// Cuántas entradas trae `dma-ranges`.
    pub entradas: u32,
    /// Tiene `msi-parent`.
    pub msi: bool,
    /// Tiene `vpcie3v3-supply` (la corriente del conector).
    pub corriente: bool,
    /// `brcm,fifo-qos-map`: cuatro bytes en una celda.
    pub qos: Option<u32>,
    /// El bloque rescal (`resets`, "rescal"): sus registros.
    pub rescal: Option<u64>,
    /// El controlador de reinicios del puente (`resets`, "bridge"): sus registros y la línea.
    pub reinicio: Option<(u64, u32)>,
}

/// Lo que se puede usar: la física de la BAR 0 del NVMe (la ve la CPU por la ventana de salida), su tamaño en páginas
/// enteras, y el desplazamiento de bus del DMA (bus = física + `dma`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resultado {
    pub bar0: u64,
    pub tam: u64,
    pub dma: u64,
}

/// Los títulos de los 13 pasos de §9.2, en el orden del panel.
pub const TITULOS: [&str; 13] = [
    "Árbol",
    "Firmware",
    "Corriente",
    "Controlador",
    "Enlace",
    "Puerto raíz",
    "Aparato",
    "BAR",
    "Registros NVMe",
    "DMA e Identify",
    "Espacio de nombres",
    "Sectores 0 y 1",
    "Fin",
];

// Registros del controlador (§4.1), desde su base.
const MISC_CTRL: u64 = 0x4008;
const RETRY_TIMEOUT: u64 = 0x405C;
const PCIE_CTRL: u64 = 0x4064;
const PCIE_STATUS: u64 = 0x4068;
const REVISION: u64 = 0x406C;
const CTRL_1: u64 = 0x40A0;
const UBUS_CTRL: u64 = 0x40A4;
const UBUS_TIMEOUT: u64 = 0x40A8;
const AXI_INTF_CTRL: u64 = 0x416C;
const AXI_READ_ERROR_DATA: u64 = 0x4170;
const HARD_DEBUG: u64 = 0x4304;
const MDIO_ADDR: u64 = 0x1100;
const MDIO_WR: u64 = 0x1104;
const PHY_CTL_1: u64 = 0x1804;
const PHY_CTL_15: u64 = 0x184C;
const LTSSM_HIST3: u64 = 0x1CF8;
const VENDOR_REG1: u64 = 0x188;
const ID_VAL3: u64 = 0x43C;
const LINK_CAPABILITY: u64 = 0x4DC;
const ROOT_CAP: u64 = 0x4F8;
const EXT_CFG_DATA: u64 = 0x8000;
const EXT_CFG_INDEX: u64 = 0x9000;
/// La capacidad PCI Express del puerto raíz (§4.4, pasos 15, 21 y 22): `LNKSTA` en +0x12, `RTCTL` en +0x1C, `RTCAP`
/// en +0x1E, `LNKCTL2` en +0x30.
const CAP_PCIE: u64 = 0xAC;
const LNKCTL_LNKSTA: u64 = CAP_PCIE + 0x10;
const RTCTL_RTCAP: u64 = CAP_PCIE + 0x1C;
const LNKCTL2: u64 = CAP_PCIE + 0x30;

// Bits.
const PERSTB: u32 = 1 << 2;
const ESTADO_RC: u32 = 1 << 7;
const ENLACE: u32 = (1 << 5) | (1 << 4);
const SERDES_IDDQ: u32 = 1 << 27;
const PERST_ASSERT: u32 = 1 << 3;
const CLKREQ_BITS: u32 = (1 << 1) | (1 << 16) | (1 << 20) | (1 << 21);
const CLKREQ_SEGURO: u32 = (1 << 16) | (1 << 20);

/// El índice de configuración del bus 1, aparato 0, función 0 (§6.1).
const INDICE_BUS1: u32 = 1 << 20;
/// La clase de un NVMe: almacenamiento, NVM, NVMe.
pub const CLASE_NVME: u32 = 0x01_0802;

/// La PLL a 54 MHz por MDIO (§4.5.4, punto 1): (registro, valor), tras el bloque 0x1600 en el registro 0x1F.
const PLL_54MHZ: [(u32, u32); 7] =
    [(0x16, 0x50B9), (0x17, 0xBDA1), (0x18, 0x0094), (0x19, 0x97B4), (0x1B, 0x5030), (0x1C, 0x5030), (0x1E, 0x0007)];

/// `RC_BARn_CONFIG_LO` de la ventana de entrada `n` (1 a 10; §4.1): HI va 4 bytes después.
fn bar_rc(n: u64) -> u64 {
    if n <= 3 { 0x402C + 8 * (n - 1) } else { 0x40D4 + 8 * (n - 4) }
}

/// `UBUS_BARn_CONFIG_REMAP` LO de la ventana de entrada `n` (§4.1): HI va 4 bytes después.
fn bar_remap(n: u64) -> u64 {
    if n <= 3 { 0x40AC + 8 * (n - 1) } else { 0x410C + 8 * (n - 4) }
}

/// Los registros de la ventana de salida `n` (§4.5.3): LO, HI, BASE_LIMIT, BASE_HI, LIMIT_HI.
fn ventana_salida(n: u64) -> [u64; 5] {
    [0x400C + 8 * n, 0x4010 + 8 * n, 0x4070 + 4 * n, 0x4080 + 8 * n, 0x4084 + 8 * n]
}

/// El código de tamaño de una ventana de entrada (`docs/spec/hw/pcie.md` §5): potencia de dos de 4 KB a 64 GB; 0 si no
/// vale.
pub fn codificar_tamano(bytes: u64) -> u32 {
    if bytes == 0 || !bytes.is_power_of_two() {
        return 0;
    }
    match bytes.trailing_zeros() {
        k @ 12..=15 => k - 12 + 0x1C,
        k @ 16..=36 => k - 15,
        _ => 0,
    }
}

/// Un tamaño para leerlo: "64 GB", "16 KB"...
struct Tam(u64);

impl fmt::Display for Tam {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let t = self.0;
        if t >= 1 << 30 && t % (1 << 30) == 0 {
            write!(f, "{} GB", t >> 30)
        } else if t >= 1 << 20 && t % (1 << 20) == 0 {
            write!(f, "{} MB", t >> 20)
        } else if t >= 1 << 10 {
            write!(f, "{} KB", t >> 10)
        } else {
            write!(f, "{} bytes", t)
        }
    }
}

/// Un `Option<u32>` en hexadecimal, o "fallo".
struct Hex(Option<u32>);

impl fmt::Display for Hex {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.0 {
            Some(v) => write!(f, "{:#x}", v),
            None => write!(f, "fallo"),
        }
    }
}

fn bm(b: bool) -> &'static str {
    if b { "BIEN" } else { "MAL" }
}

/// Un texto corto sin memoria dinámica.
struct Linea {
    b: [u8; 200],
    n: usize,
}

impl Linea {
    fn new() -> Self {
        Self { b: [0; 200], n: 0 }
    }
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

impl Write for Linea {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for c in s.chars() {
            let mut t = [0u8; 4];
            let e = c.encode_utf8(&mut t).as_bytes();
            if self.n + e.len() > self.b.len() {
                break;
            }
            self.b[self.n..self.n + e.len()].copy_from_slice(e);
            self.n += e.len();
        }
        Ok(())
    }
}

/// Lo que se dice de la historia del enlace (§9.2, paso 5): cada byte, un estado (0xFF, vacío).
fn estado_ltssm(b: u8) -> &'static str {
    match b {
        0x80..=0x83 => "Detect",
        0x09..=0x0C => "Polling",
        0x10..=0x15 => "Configuration",
        0x20..=0x27 | 0x70 => "Recovery",
        0x01 => "L0",
        0xFF => "-",
        _ => "?",
    }
}

/// Qué quiere decir la historia, en llano, por lo más lejos que llegó.
fn pista_ltssm(h: u32) -> &'static str {
    let estados = h.to_le_bytes().map(estado_ltssm);
    let hay = |e: &str| estados.contains(&e);
    if hay("L0") {
        "llegó a L0 y cayó"
    } else if hay("Recovery") {
        "Recovery: señal o velocidad, prueba Gen1"
    } else if hay("Configuration") {
        "Configuration: alguien hay, no acaba de entrenar"
    } else if hay("Polling") {
        "Polling: alguien hay, no entrena (reloj, PLL)"
    } else if hay("Detect") {
        "Detect: nadie al otro lado (corriente, cable, HAT)"
    } else {
        "sin historia"
    }
}

/// El controlador: su base y las lecturas que fallaron (la primera, para decirla).
struct Rc<'a> {
    bus: &'a mut dyn Bus,
    rc: u64,
    fallos: u32,
    primer_fallo: u64,
}

impl Rc<'_> {
    fn leer(&mut self, off: u64) -> Option<u32> {
        let v = self.bus.leer(self.rc + off);
        if v.is_none() {
            if self.fallos == 0 {
                self.primer_fallo = off;
            }
            self.fallos += 1;
        }
        v
    }
    fn escribir(&mut self, off: u64, v: u32) {
        self.bus.escribir(self.rc + off, v);
    }
    /// Leer, cambiar y escribir. Si la lectura falla no se escribe nada (y queda apuntado).
    fn cambiar(&mut self, off: u64, f: impl Fn(u32) -> u32) {
        if let Some(v) = self.leer(off) {
            self.escribir(off, f(v));
        }
    }
    fn esperar(&mut self, us: u64) {
        self.bus.esperar_us(us);
    }
    fn enlace_arriba(&mut self) -> bool {
        self.bus.leer(self.rc + PCIE_STATUS).is_some_and(|e| e & ENLACE == ENLACE)
    }
    /// Escribe un registro de la fase física por MDIO (puerto 0; §4.5.4). Falso si no contesta en 100 µs.
    fn mdio(&mut self, registro: u32, dato: u32) -> bool {
        self.escribir(MDIO_ADDR, registro & 0xFFFF);
        let _ = self.leer(MDIO_ADDR);
        self.escribir(MDIO_WR, 0x8000_0000 | dato);
        for _ in 0..10 {
            self.esperar(10);
            if self.leer(MDIO_WR).is_some_and(|v| v & 0x8000_0000 == 0) {
                return true;
            }
        }
        false
    }
    /// Una lectura de la configuración del aparato del bus 1 (§6.1): solo con el enlace arriba. `None` si está caído o
    /// la lectura falla.
    fn cfg(&mut self, off: u64) -> Option<u32> {
        if !self.enlace_arriba() {
            return None;
        }
        self.escribir(EXT_CFG_INDEX, INDICE_BUS1);
        self.bus.leer(self.rc + EXT_CFG_DATA + off)
    }
    /// Una escritura en la configuración del aparato del bus 1, solo con el enlace arriba.
    fn cfg_escribir(&mut self, off: u64, v: u32) -> bool {
        if !self.enlace_arriba() {
            return false;
        }
        self.escribir(EXT_CFG_INDEX, INDICE_BUS1);
        self.escribir(EXT_CFG_DATA + off, v);
        true
    }
    /// Arranca el enlace a la generación `generacion` (§4.4, pasos 15 a 18): PERST# tiene que estar activo. Si sube.
    fn arrancar_enlace(&mut self, generacion: u32, tperst_ms: u32) -> bool {
        self.cambiar(LINK_CAPABILITY, |v| (v & !0xF) | generacion);
        // LNKCTL2 es la mitad baja; la alta (LNKSTA2) solo tiene bits que se borran con un 1: se escribe a 0.
        self.cambiar(LNKCTL2, |v| (v & 0xFFF0) | generacion);
        self.cambiar(HARD_DEBUG, |v| v & !CLKREQ_BITS);
        if tperst_ms > 0 {
            self.cambiar(HARD_DEBUG, |v| v | PERST_ASSERT);
        }
        self.cambiar(PCIE_CTRL, |v| v | PERSTB);
        if tperst_ms > 0 {
            self.esperar(tperst_ms as u64 * 1000);
            self.cambiar(HARD_DEBUG, |v| v & !PERST_ASSERT);
        }
        self.esperar(100_000);
        for _ in 0..=20 {
            if self.enlace_arriba() {
                return true;
            }
            self.esperar(5_000);
        }
        false
    }
}

/// Levanta el pcie1 y mira el NVMe de detrás, contándolo todo (§9.2, pasos 1 a 9). `None` si algo no cuadra (y lo dice
/// en su línea, que se queda en MAL).
pub fn levantar(bus: &mut dyn Bus, d: &Datos, s: &mut dyn Salida) -> Option<Resultado> {
    for (i, t) in TITULOS.iter().enumerate() {
        let quien = if i >= 9 { " (lo hace el servicio nvme)" } else { "" };
        s.panel(i + 1, None, format_args!("{} {}: pendiente{}", i + 1, t, quien));
    }

    // Paso 1: el árbol.
    s.registro(format_args!("pcie1: el árbol dice {:x?}", d));
    let (Some(salida), Some(entrada), Some((reinicio, linea))) = (d.salida, d.entrada, d.reinicio) else {
        s.panel(
            1,
            Some(false),
            format_args!(
                "1 Árbol MAL: falta {} en el nodo pcie1",
                if d.salida.is_none() {
                    "la ventana de salida de 32 bits (ranges)"
                } else if d.entrada.is_none() {
                    "la entrada a la RAM (dma-ranges)"
                } else {
                    "el reinicio del puente (resets)"
                }
            ),
        );
        return None;
    };
    let (spci, scpu, stam) = salida;
    let (epci, ecpu, etam) = entrada;
    if !d.salida_en_mapa {
        s.panel(1, Some(false), format_args!("1 Árbol MAL: la ventana de salida (CPU {:#x}) no está en el mapa del kernel", scpu));
        return None;
    }
    if d.encendido {
        s.panel(
            1,
            Some(true),
            format_args!(
                "1 Árbol BIEN: pcie1 okay, Gen{}, clkreq {}; salida {:#x} {}; DMA +{:#x} {}",
                d.generacion,
                d.clkreq.nombre(),
                scpu,
                Tam(stam),
                epci.wrapping_sub(ecpu),
                Tam(etam)
            ),
        );
    } else {
        s.panel(1, Some(false), format_args!("1 Árbol MAL: pcie1 apagado en el árbol (¿falta dtparam=pciex1? ¿no se detectó el HAT?); se sigue"));
    }

    // Paso 2: lo que dejó el firmware, sin escribir nada.
    let banco = reinicio + 0x18 * (linea / 32) as u64;
    let (r_set, r_clear, r_estado) = (banco, banco + 4, banco + 8);
    let bit = 1u32 << (linea % 32);
    let Some(est_reinicio) = bus.leer(r_estado) else {
        s.panel(2, Some(false), format_args!("2 Firmware MAL: el controlador de reinicios ({:#x}) no contesta", r_estado));
        return None;
    };
    let en_reinicio = est_reinicio & bit != 0;
    let mut rc = Rc { bus, rc: d.rc, fallos: 0, primer_fallo: 0 };
    if en_reinicio {
        s.registro(format_args!("pcie1: firmware: bcm_reset {:#x} = {:#x}: puente en reinicio, no se lee nada más", r_estado, est_reinicio));
        s.panel(
            2,
            Some(true),
            format_args!("2 Firmware BIEN: puente del pcie1 en reinicio (reinicios {:#x}): no se lee nada del pcie1", est_reinicio),
        );
    } else {
        let mut v = [None; 6];
        for (i, off) in [REVISION, PCIE_STATUS, PCIE_CTRL, HARD_DEBUG, MISC_CTRL, UBUS_CTRL].iter().enumerate() {
            v[i] = rc.bus.leer(d.rc + off);
        }
        let lnksta = rc.bus.leer(d.rc + LNKCTL_LNKSTA).map(|x| x >> 16);
        s.registro(format_args!(
            "pcie1: firmware: bcm_reset {:#x}; REVISION {}, PCIE_STATUS {}, PCIE_CTRL {}, HARD_DEBUG {}, MISC_CTRL {}, UBUS_CTRL {}, LNKSTA {}",
            est_reinicio, Hex(v[0]), Hex(v[1]), Hex(v[2]), Hex(v[3]), Hex(v[4]), Hex(v[5]), Hex(lnksta)
        ));
        for n in 1..=10 {
            let (lo, hi, rlo, rhi) = (
                rc.bus.leer(d.rc + bar_rc(n)),
                rc.bus.leer(d.rc + bar_rc(n) + 4),
                rc.bus.leer(d.rc + bar_remap(n)),
                rc.bus.leer(d.rc + bar_remap(n) + 4),
            );
            s.registro(format_args!("pcie1: firmware: entrada {}: {} {} remap {} {}", n, Hex(hi), Hex(lo), Hex(rhi), Hex(rlo)));
        }
        for n in 0..4 {
            let r = ventana_salida(n).map(|o| rc.bus.leer(d.rc + o));
            s.registro(format_args!(
                "pcie1: firmware: salida {}: {} {} base/límite {} {} {}",
                n,
                Hex(r[1]),
                Hex(r[0]),
                Hex(r[2]),
                Hex(r[3]),
                Hex(r[4])
            ));
        }
        let rescal = d.rescal.map(|r| rc.bus.leer(r + 8));
        s.registro(format_args!("pcie1: firmware: rescal STATUS {}", Hex(rescal.flatten())));
        let est = v[1].unwrap_or(0);
        let bar1 = rc.bus.leer(d.rc + bar_rc(1));
        let win0 = rc.bus.leer(d.rc + ventana_salida(0)[2]);
        s.panel(
            2,
            Some(v[0].is_some()),
            format_args!(
                "2 Firmware {}: puente suelto, enlace {} (estado {}), PERST {}, BAR1 {}, WIN0 {}, rescal {}",
                bm(v[0].is_some()),
                if est & ENLACE == ENLACE { "arriba" } else { "caído" },
                Hex(v[1]),
                match v[2] {
                    Some(c) if c & PERSTB != 0 => "suelto",
                    Some(_) => "activo",
                    None => "?",
                },
                Hex(bar1),
                Hex(win0),
                Hex(rescal.flatten())
            ),
        );
    }

    // Paso 3: la corriente no se mide desde aquí (§5); se dice después del enlace.
    s.panel(3, None, format_args!("3 Corriente: no se mide desde aquí (si el enlace no sube, mira el LED del HAT)"));

    // Paso 4: el controlador (§4.4, pasos 2 a 14).
    // 2: PERST# activo, si el puente está fuera de reinicio (si no, no se toca nada del pcie1 todavía).
    if !en_reinicio {
        rc.cambiar(PCIE_CTRL, |v| v & !PERSTB);
    }
    // 3: el puente fuera del reinicio.
    rc.bus.escribir(r_clear, bit);
    rc.esperar(150);
    let revision = match rc.bus.leer(d.rc + REVISION) {
        Some(r) if r != u32::MAX => r,
        otro => {
            s.panel(4, Some(false), format_args!("4 Controlador MAL: el pcie1 no contesta tras sacar el puente del reinicio (revisión {})", Hex(otro)));
            return None;
        }
    };
    // 4: el rescal, solo si no está hecho (§4.2).
    let rescal = match d.rescal {
        None => "rescal no está en el árbol",
        Some(r) => match rc.bus.leer(r + 8) {
            None => {
                s.panel(4, Some(false), format_args!("4 Controlador MAL: rev {:#x}; el rescal ({:#x}) no contesta", revision, r));
                return None;
            }
            Some(e) if e & 1 != 0 => "rescal hecha antes",
            Some(_) => {
                let inicio = rc.bus.leer(r).unwrap_or(0);
                rc.bus.escribir(r, inicio | 1);
                if !rc.bus.leer(r).is_some_and(|v| v & 1 != 0) {
                    s.panel(4, Some(false), format_args!("4 Controlador MAL: rev {:#x}; el rescal no arranca", revision));
                    return None;
                }
                let mut hecha = false;
                for _ in 0..10 {
                    rc.esperar(100);
                    if rc.bus.leer(r + 8).is_some_and(|e| e & 1 != 0) {
                        hecha = true;
                        break;
                    }
                }
                let v = rc.bus.leer(r).unwrap_or(inicio | 1);
                rc.bus.escribir(r, v & !1);
                if !hecha {
                    s.panel(4, Some(false), format_args!("4 Controlador MAL: rev {:#x}; rescal: plazo agotado (1 ms)", revision));
                    return None;
                }
                "rescal hecha ahora"
            }
        },
    };
    s.registro(format_args!("pcie1: rev {:#x}, {}", revision, rescal));
    // 5: el puente en reinicio y fuera otra vez: el bloque, a sus valores de reposo.
    rc.bus.escribir(r_set, bit);
    rc.esperar(150);
    rc.bus.escribir(r_clear, bit);
    rc.esperar(150);
    if rc.bus.leer(r_estado).is_none_or(|e| e & bit != 0) {
        s.panel(4, Some(false), format_args!("4 Controlador MAL: rev {:#x}; el puente sigue en reinicio", revision));
        return None;
    }
    // Hueco 6 de la especificación: cómo deja PERSTB el reinicio del puente. Se apunta y se pone a 0 (activo) a mano.
    let ctrl = rc.leer(PCIE_CTRL);
    s.registro(format_args!("pcie1: tras el reinicio del puente, PCIE_CTRL {} (PERSTB, bit 2)", Hex(ctrl)));
    rc.cambiar(PCIE_CTRL, |v| v & !PERSTB);
    // 6: el SerDes encendido.
    rc.cambiar(HARD_DEBUG, |v| v & !SERDES_IDDQ);
    rc.esperar(150);
    // 7: MISC_CTRL (§4.5.1).
    rc.cambiar(MISC_CTRL, |v| (v & !(3 << 20)) | (2 << 20) | (1 << 12) | (1 << 13) | (1 << 10) | (1 << 7));
    // 8: las ventanas de entrada (§4.5.2): la BAR1 a la RAM, como Linux; las demás, apagadas (sin MSI no hace falta la
    // del MIP, y así el NVMe no puede escribir en sus registros).
    let codigo = codificar_tamano(etam);
    if codigo == 0 || epci % etam != 0 {
        s.panel(4, Some(false), format_args!("4 Controlador MAL: la entrada del árbol (PCI {:#x}, {:#x} bytes) no vale", epci, etam));
        return None;
    }
    let esperado = [(epci as u32) | codigo, (epci >> 32) as u32, (ecpu as u32 & 0xFFFF_F000) | 1, (ecpu >> 32) as u32 & 0xFF];
    rc.escribir(bar_rc(1), esperado[0]);
    rc.escribir(bar_rc(1) + 4, esperado[1]);
    rc.escribir(bar_remap(1), esperado[2]);
    rc.escribir(bar_remap(1) + 4, esperado[3]);
    for n in 2..=10 {
        if let Some(lo) = rc.leer(bar_rc(n))
            && lo & 0x1F != 0
        {
            s.registro(format_args!("pcie1: entrada {} estaba abierta ({:#x}): se apaga", n, lo));
            rc.escribir(bar_rc(n), 0);
            rc.cambiar(bar_remap(n), |v| v & !1);
        }
    }
    // 9: tiene que ser complejo raíz.
    let estado = rc.leer(PCIE_STATUS).unwrap_or(0);
    if estado & ESTADO_RC == 0 {
        s.panel(4, Some(false), format_args!("4 Controlador MAL: rev {:#x}; ¡no es complejo raíz! (estado {:#x})", revision, estado));
        return None;
    }
    // 10: L0s si el árbol lo quita; una sola línea.
    let sin_l0s = d.sin_l0s;
    if let Some(lc) = rc.leer(LINK_CAPABILITY) {
        let mut v = if sin_l0s { lc & !(1 << 10) } else { lc };
        if (v >> 4) & 0x1F != 1 {
            v = (v & !(0x1F << 4)) | (1 << 4);
            rc.cambiar(PHY_CTL_1, |x| x | (1 << 3));
        }
        if v != lc {
            rc.escribir(LINK_CAPABILITY, v);
        }
    }
    // 11: la clase del puerto raíz, puente PCI a PCI.
    rc.cambiar(ID_VAL3, |v| (v & 0xFF00_0000) | 0x06_0400);
    // 12: la ventana de salida 0 (§4.5.3).
    let w = ventana_salida(0);
    let (base_mb, limite_mb) = (scpu >> 20, (scpu + stam - 1) >> 20);
    rc.escribir(w[0], spci as u32);
    rc.escribir(w[1], (spci >> 32) as u32);
    rc.cambiar(w[2], |v| (v & !0xFFF0_FFF0) | ((limite_mb as u32 & 0xFFF) << 20) | ((base_mb as u32 & 0xFFF) << 4));
    rc.cambiar(w[3], |v| (v & !0xFF) | ((base_mb >> 12) as u32 & 0xFF));
    rc.cambiar(w[4], |v| (v & !0xFF) | ((limite_mb >> 12) as u32 & 0xFF));
    // 13: little-endian.
    rc.cambiar(VENDOR_REG1, |v| v & !(3 << 2));
    // 14: lo propio de la 2712 (§4.5.4). La PLL a 54 MHz por MDIO.
    let mut mdio_mal = None;
    if !rc.mdio(0x1F, 0x1600) {
        mdio_mal = Some(0x1F);
    } else {
        for (r, v) in PLL_54MHZ {
            if !rc.mdio(r, v) {
                mdio_mal = Some(r);
                break;
            }
        }
    }
    if let Some(r) = mdio_mal {
        s.panel(4, Some(false), format_args!("4 Controlador MAL: rev {:#x}, {}, modo RC; MDIO: el registro {:#x} no contesta", revision, rescal, r));
        return None;
    }
    rc.esperar(150);
    rc.cambiar(PHY_CTL_15, |v| (v & !0xFF) | 0x12);
    // Que una lectura fallida dé todo unos y no un error que mate la CPU.
    rc.cambiar(UBUS_CTRL, |v| v | (1 << 13) | (1 << 19));
    rc.escribir(AXI_READ_ERROR_DATA, 0xFFFF_FFFF);
    rc.escribir(UBUS_TIMEOUT, 0x0B2D_0000);
    rc.escribir(RETRY_TIMEOUT, 0x0ABA_0000);
    rc.cambiar(AXI_INTF_CTRL, |v| (v & !(1 << 7)) | (1 << 13) | (1 << 12) | (1 << 11));
    if rc.leer(AXI_INTF_CTRL).is_some_and(|v| v & (1 << 12) == 0) {
        rc.cambiar(AXI_INTF_CTRL, |v| (v & !0x3F) | 15);
    }
    rc.cambiar(CTRL_1, |v| v & !(1 << 5));
    if let Some(q) = d.qos {
        // Un byte del árbol por cuarto de llenado, 4 bits cada uno (con <3 3 3 3>, 0x3333).
        let b = q.to_be_bytes();
        let valor = b.iter().enumerate().fold(0u32, |a, (i, x)| a | ((*x as u32 & 0xF) << (4 * i)));
        for x in 0..8 {
            rc.escribir(0x4160 - 4 * x, valor);
        }
    }
    // Releer las ventanas: ¿quedaron como se escribieron?
    let leido = [rc.leer(bar_rc(1)), rc.leer(bar_rc(1) + 4), rc.leer(bar_remap(1)), rc.leer(bar_remap(1) + 4)];
    let entrada_bien = leido.iter().zip(esperado).all(|(l, e)| *l == Some(e));
    let ws = w.map(|o| rc.leer(o));
    let salida_bien = ws[0] == Some(spci as u32)
        && ws[1] == Some((spci >> 32) as u32)
        && ws[2].is_some_and(|v| v & 0xFFF0_FFF0 == ((limite_mb as u32 & 0xFFF) << 20) | ((base_mb as u32 & 0xFFF) << 4))
        && ws[3].is_some_and(|v| v & 0xFF == (base_mb >> 12) as u32 & 0xFF)
        && ws[4].is_some_and(|v| v & 0xFF == (limite_mb >> 12) as u32 & 0xFF);
    s.registro(format_args!(
        "pcie1: entrada 1 releída {} {} remap {} {}; salida 0 releída {} {} {} {} {}",
        Hex(leido[1]),
        Hex(leido[0]),
        Hex(leido[3]),
        Hex(leido[2]),
        Hex(ws[1]),
        Hex(ws[0]),
        Hex(ws[2]),
        Hex(ws[3]),
        Hex(ws[4])
    ));
    let bien = entrada_bien && salida_bien && rc.fallos == 0;
    let mut l = Linea::new();
    if rc.fallos > 0 {
        let _ = write!(l, "; {} lecturas fallan ({:#x})", rc.fallos, rc.primer_fallo);
    }
    s.panel(
        4,
        Some(bien),
        format_args!(
            "4 Controlador {}: rev {:#x}, {}, RC, MDIO bien, entrada {}, salida {}{}",
            bm(bien),
            revision,
            rescal,
            if entrada_bien { "bien" } else { "MAL" },
            if salida_bien { "bien" } else { "MAL" },
            l.as_str()
        ),
    );
    if !bien {
        return None;
    }

    // Paso 5: el enlace (§4.4, pasos 15 a 22). Si no sube a la generación del árbol, una vez a Gen1.
    let generacion = d.generacion.clamp(1, 3);
    let mut pedido = generacion;
    let mut arriba = rc.arrancar_enlace(generacion, d.tperst_ms);
    let mut historia = None;
    if !arriba {
        historia = rc.leer(LTSSM_HIST3);
        s.registro(format_args!(
            "pcie1: el enlace no sube a Gen{}: estado {}, historia {}",
            generacion,
            Hex(rc.leer(PCIE_STATUS)),
            Hex(historia)
        ));
        if generacion > 1 {
            rc.cambiar(PCIE_CTRL, |v| v & !PERSTB);
            rc.esperar(10_000);
            pedido = 1;
            arriba = rc.arrancar_enlace(1, d.tperst_ms);
        }
    }
    if !arriba {
        let h = rc.leer(LTSSM_HIST3).or(historia);
        let estado = rc.leer(PCIE_STATUS);
        let b = h.unwrap_or(u32::MAX).to_le_bytes();
        s.registro(format_args!(
            "pcie1: enlace caído también a Gen1: estado {}, historia {} = {} {} {} {}",
            Hex(estado),
            Hex(h),
            estado_ltssm(b[0]),
            estado_ltssm(b[1]),
            estado_ltssm(b[2]),
            estado_ltssm(b[3])
        ));
        s.panel(
            5,
            Some(false),
            format_args!("5 Enlace MAL: caído a Gen{} y Gen1, estado {}, historia {}: {}", generacion, Hex(estado), Hex(h), pista_ltssm(h.unwrap_or(u32::MAX))),
        );
        let nadie = pista_ltssm(h.unwrap_or(u32::MAX)).starts_with("Detect");
        if nadie {
            s.panel(3, Some(false), format_args!("3 Corriente MAL?: el enlace no ve a nadie: mira el LED del HAT, el cable y el SSD"));
        }
        return None;
    }
    s.panel(3, Some(true), format_args!("3 Corriente BIEN: la hay (el enlace subió)"));
    // 19: CLKREQ# en modo "safe" (el único que describe la especificación) y sin anunciar L1SS.
    rc.cambiar(HARD_DEBUG, |v| (v & !CLKREQ_BITS) | CLKREQ_SEGURO);
    rc.cambiar(ROOT_CAP, |v| (v & !(0x1F << 3)) | (2 << 3));
    // 21: lo que dice el enlace.
    let cap = rc.leer(CAP_PCIE).unwrap_or(0);
    let lnksta = rc.leer(LNKCTL_LNKSTA).unwrap_or(0) >> 16;
    let (velocidad, anchura) = (lnksta & 0xF, (lnksta >> 4) & 0x3F);
    // 22: CRS visible, si el puerto lo admite.
    let rt = rc.leer(RTCTL_RTCAP).unwrap_or(0);
    let crs = (rt >> 16) & 1 != 0;
    if crs {
        rc.escribir(RTCTL_RTCAP, (rt & 0xFFFF) | (1 << 4));
    }
    s.registro(format_args!(
        "pcie1: enlace arriba; capacidad en 0xac {:#x}, LNKSTA {:#x}, RTCTL/RTCAP {:#x}, HARD_DEBUG {}",
        cap,
        lnksta,
        rt,
        Hex(rc.leer(HARD_DEBUG))
    ));
    let mut l = Linea::new();
    if pedido != generacion {
        let _ = write!(l, " (a Gen{} no subió: historia {})", generacion, Hex(historia));
    }
    if cap & 0xFF != 0x10 {
        let _ = write!(l, "; en 0xac no hay capacidad PCIe ({:#x})", cap);
    }
    s.panel(
        5,
        Some(true),
        format_args!("5 Enlace BIEN: arriba, Gen{} x{} (pedido Gen{}), CRS visible {}{}", velocidad, anchura, pedido, if crs { "sí" } else { "no" }, l.as_str()),
    );

    // Paso 6: el puerto raíz (bus 0, §6.2).
    let id = rc.leer(0x00).unwrap_or(0);
    let clase = rc.leer(0x08).unwrap_or(0) >> 8;
    let tipo = (rc.leer(0x0C).unwrap_or(0) >> 16) & 0x7F;
    rc.cambiar(0x18, |v| (v & 0xFF00_0000) | 0x0001_0100);
    rc.escribir(0x1C, 0x0000_00F0); // E/S apagada (la mitad alta es estado: con 0 no se borra nada)
    rc.escribir(0x24, 0x0000_FFF0); // memoria prefetch apagada
    rc.escribir(0x28, 0);
    rc.escribir(0x2C, 0);
    rc.cambiar(0x04, |v| (v & 0xFFFF) | 6);
    let buses = rc.leer(0x18).unwrap_or(0);
    let puerto_bien = buses & 0xFF_FFFF == 0x01_0100;
    s.panel(
        6,
        Some(puerto_bien),
        format_args!(
            "6 Puerto raíz {}: {:04x}:{:04x}, cabecera tipo {}, clase {:06x}, buses {}/{}/{}",
            bm(puerto_bien),
            id & 0xFFFF,
            id >> 16,
            tipo,
            clase,
            buses & 0xFF,
            (buses >> 8) & 0xFF,
            (buses >> 16) & 0xFF
        ),
    );
    if !puerto_bien {
        return None;
    }

    // Paso 7: el aparato del bus 1 (§6.1, §6.3). Mientras conteste "reintentar" (0x0001), hasta 1 s.
    let mut id = rc.cfg(0x00);
    for _ in 0..100 {
        if !id.is_some_and(|v| v & 0xFFFF == 0x0001) {
            break;
        }
        rc.esperar(10_000);
        id = rc.cfg(0x00);
    }
    let id = match id {
        None => {
            s.panel(7, Some(false), format_args!("7 Aparato MAL: el enlace cayó o la lectura del bus 1 falló"));
            return None;
        }
        Some(u32::MAX) => {
            s.panel(7, Some(false), format_args!("7 Aparato MAL: nadie contesta en el bus 1 (0xffffffff)"));
            return None;
        }
        Some(v) if v & 0xFFFF == 0x0001 => {
            s.panel(7, Some(false), format_args!("7 Aparato MAL: contesta \"reintentar\" más de 1 s ({:#x})", v));
            return None;
        }
        Some(v) => v,
    };
    let clase = rc.cfg(0x08).unwrap_or(0);
    let tipo = (rc.cfg(0x0C).unwrap_or(0) >> 16) & 0x7F;
    s.registro(format_args!("pcie1: bus 1: {:#010x}, clase y revisión {:#010x}, cabecera tipo {}", id, clase, tipo));
    let es_nvme = clase >> 8 == CLASE_NVME && tipo == 0;
    s.panel(
        7,
        Some(es_nvme),
        format_args!(
            "7 Aparato {}: {:04x}:{:04x} rev {:02x}, clase {:06x}{}, cabecera {}",
            bm(es_nvme),
            id & 0xFFFF,
            id >> 16,
            clase & 0xFF,
            clase >> 8,
            if clase >> 8 == CLASE_NVME { " (NVMe)" } else { ": no es NVMe (010802)" },
            tipo
        ),
    );
    if !es_nvme {
        return None;
    }

    // Paso 8: las BAR (§6.3): medirlas con memoria y bus maestro apagados, la BAR 0 al principio de la ventana de
    // salida y las demás de memoria detrás, alineadas.
    let orden = rc.cfg(0x04).unwrap_or(0);
    rc.cfg_escribir(0x04, orden & 0xFFFF & !7);
    let mut bars: [(u64, u64, bool, bool); 6] = [(0, 0, false, false); 6]; // (tamaño, desplazamiento, 64 bits, E/S)
    let mut medidas = [false; 6];
    let mut raras = Linea::new();
    let mut i = 0;
    while i < 6 {
        let off = 0x10 + 4 * i as u64;
        let Some(orig) = rc.cfg(off) else { break };
        if orig & 1 != 0 {
            rc.cfg_escribir(off, u32::MAX);
            let m = rc.cfg(off).unwrap_or(0);
            rc.cfg_escribir(off, orig);
            bars[i] = ((!(m & !3) & 0xFFFF).wrapping_add(1) as u64, off, false, true);
            medidas[i] = m & !3 != 0;
            i += 1;
            continue;
        }
        let es64 = (orig >> 1) & 3 == 2;
        if es64 && i == 5 {
            let _ = write!(raras, " BAR5 de 64 bits sin pareja;");
            break;
        }
        let orig_hi = if es64 { rc.cfg(off + 4).unwrap_or(0) } else { 0 };
        rc.cfg_escribir(off, u32::MAX);
        if es64 {
            rc.cfg_escribir(off + 4, u32::MAX);
        }
        let lo = rc.cfg(off).unwrap_or(0);
        let hi = if es64 { rc.cfg(off + 4).unwrap_or(0) } else { u32::MAX };
        rc.cfg_escribir(off, orig);
        if es64 {
            rc.cfg_escribir(off + 4, orig_hi);
        }
        let mascara = ((hi as u64) << 32) | (lo & !0xF) as u64;
        let tam = if lo & !0xF == 0 && (!es64 || hi == 0) { 0 } else { (!mascara).wrapping_add(1) };
        bars[i] = (tam, off, es64, false);
        medidas[i] = tam != 0;
        s.registro(format_args!("pcie1: BAR{}: {:#x} (alto {:#x}), máscara {:#x}:{:#x}, {} bytes", i, orig, orig_hi, hi, lo, tam));
        i += if es64 { 2 } else { 1 };
    }
    let (tam0, _, es64_0, es_io0) = bars[0];
    if es_io0 || tam0 == 0 || !medidas[0] {
        s.panel(
            8,
            Some(false),
            format_args!("8 BAR MAL: la BAR0 {} (registro {:#x})", if es_io0 { "es de E/S" } else { "no existe" }, rc.cfg(0x10).unwrap_or(0)),
        );
        return None;
    }
    let mut cursor = spci;
    let mut puestas = [0u64; 6];
    for k in 0..6 {
        let (tam, off, es64, io) = bars[k];
        if io || tam == 0 {
            if io && tam != 0 {
                let _ = write!(raras, " BAR{} de E/S sin poner;", k);
            }
            continue;
        }
        let alin = tam.max(4096);
        let dir = cursor.div_ceil(alin) * alin;
        if tam > stam || dir + tam > spci + stam || (!es64 && dir + tam > 1 << 32) {
            s.panel(8, Some(false), format_args!("8 BAR MAL: la BAR{} ({}) no cabe en la ventana de salida ({})", k, Tam(tam), Tam(stam)));
            return None;
        }
        rc.cfg_escribir(off, dir as u32);
        if es64 {
            rc.cfg_escribir(off + 4, (dir >> 32) as u32);
        }
        puestas[k] = dir;
        cursor = dir + tam;
        if k > 0 {
            let _ = write!(raras, " BAR{} {} en {:#x};", k, Tam(tam), dir);
        }
    }
    rc.cfg_escribir(0x04, 0x0406);
    // La ventana de memoria del puerto raíz (§6.2), en MB enteros: de la primera BAR a la última.
    let limite = cursor - 1;
    rc.escribir(0x20, ((((limite >> 16) as u32) & 0xFFF0) << 16) | (((spci >> 16) as u32) & 0xFFF0));
    let lo0 = rc.cfg(0x10).unwrap_or(0);
    let hi0 = if es64_0 { rc.cfg(0x14).unwrap_or(0) } else { 0 };
    let leida = ((hi0 as u64) << 32) | (lo0 & !0xF) as u64;
    let orden = rc.cfg(0x04).unwrap_or(0) & 0xFFFF;
    s.registro(format_args!(
        "pcie1: BAR0 releída {:#x}:{:#x}, orden {:#x}, ventana del puerto {:#x}",
        hi0,
        lo0,
        orden,
        rc.leer(0x20).unwrap_or(0)
    ));
    let bar_bien = leida == puestas[0] && orden & 6 == 6;
    let bar0 = scpu + (puestas[0] - spci);
    s.panel(
        8,
        Some(bar_bien),
        format_args!(
            "8 BAR {}: BAR0 {} bits {} en PCI {:#x} (CPU {:#x}), orden {:#x};{}",
            bm(bar_bien),
            if es64_0 { 64 } else { 32 },
            Tam(tam0),
            leida,
            bar0,
            orden,
            if raras.n == 0 { " ninguna más" } else { raras.as_str().trim_end_matches(';') }
        ),
    );
    if !bar_bien {
        return None;
    }

    // Paso 9: los registros del NVMe por la CPU (norma NVMe, 3.1): CAP, VS, CC y CSTS.
    let r = |rc: &mut Rc, off: u64| rc.bus.leer(bar0 + off);
    let (cap_lo, cap_hi, vs, cc, csts) = (r(&mut rc, 0), r(&mut rc, 4), r(&mut rc, 8), r(&mut rc, 0x14), r(&mut rc, 0x1C));
    s.registro(format_args!(
        "pcie1: NVMe en {:#x}: CAP {}:{}, VS {}, CC {}, CSTS {}",
        bar0,
        Hex(cap_hi),
        Hex(cap_lo),
        Hex(vs),
        Hex(cc),
        Hex(csts)
    ));
    let llega = |v: Option<u32>| v.is_some_and(|x| x != u32::MAX);
    if !llega(cap_lo) && !llega(vs) && !llega(csts) {
        s.panel(9, Some(false), format_args!("9 Registros NVMe MAL: todo {:#x}: la ventana de salida no llega", cap_lo.unwrap_or(u32::MAX)));
        return None;
    }
    let cap = ((cap_hi.unwrap_or(0) as u64) << 32) | cap_lo.unwrap_or(0) as u64;
    let (vs, csts) = (vs.unwrap_or(0), csts.unwrap_or(0));
    let (mqes, to, dstrd, mpsmin) = ((cap & 0xFFFF) + 1, (cap >> 24) & 0xFF, (cap >> 32) & 0xF, (cap >> 48) & 0xF);
    let bien = mpsmin == 0 && vs >> 16 >= 1;
    s.panel(
        9,
        Some(bien),
        format_args!(
            "9 Registros NVMe {}: versión {}.{}, colas de {}, TO {} s, DSTRD {}, págs. {} KB; CSTS {:#x} ({})",
            bm(bien),
            vs >> 16,
            (vs >> 8) & 0xFF,
            mqes,
            to / 2,
            dstrd,
            4u64 << mpsmin,
            csts,
            if csts & 1 != 0 { "encendido por el cargador" } else { "apagado" }
        ),
    );
    if !bien {
        return None;
    }
    Some(Resultado { bar0, tam: tam0.div_ceil(4096) * 4096, dma: epci.wrapping_sub(ecpu) })
}

#[cfg(test)]
mod pruebas {
    //! Un modelo falso del controlador, del rescal, del controlador de reinicios y de un NVMe en el bus 1, con los
    //! valores del árbol del firmware (§2.1). Lleva la cuenta de lo que no se puede hacer: leer el pcie1 con el puente en
    //! reinicio, tocar el bus 1 con el enlace caído, tocar las líneas de los otros puentes.
    use super::*;
    use std::collections::HashMap;
    use std::string::String;
    use std::vec::Vec;

    const RC: u64 = 0x10_0011_0000;
    const RESCAL: u64 = 0x10_0011_9500;
    const REINICIO: u64 = 0x10_0150_4318;
    const ESTADO_REINICIO: u64 = REINICIO + 0x18 + 8;
    const VENTANA: u64 = 0x1B_8000_0000;

    struct Modelo {
        regs: HashMap<u64, u32>,
        /// El estado del banco 1 del controlador de reinicios.
        reinicio: u32,
        rescal_hecha: bool,
        rescal_lanzada: bool,
        rescal_responde: bool,
        reloj: u64,
        /// Cuándo se soltó PERST#, para el enlace.
        soltado: Option<u64>,
        /// Hay alguien al otro lado con corriente.
        aparato: bool,
        /// Solo sube a Gen1.
        solo_gen1: bool,
        /// El MDIO contesta.
        mdio: bool,
        /// La PLL se escribió como dice §4.5.4.
        pll: Vec<(u32, u32)>,
        mdio_dir: u32,
        /// El aparato: su configuración y las máscaras de sus BAR.
        cfg: HashMap<u64, u32>,
        mascaras: HashMap<u64, u32>,
        /// Cuántas veces contesta "reintentar" antes de contestar de verdad.
        crs: u32,
        /// La BAR0 decodifica (si no, por la ventana sale todo unos).
        decodifica: bool,
        nvme: HashMap<u64, u32>,
        /// Direcciones del controlador que dan fallo de bus.
        fallan: Vec<u64>,
        no_rc: bool,
        // Lo que no se puede hacer.
        leido_en_reinicio: u32,
        bus1_caido: u32,
        otras_lineas: u32,
        escrituras: Vec<(u64, u32)>,
    }

    impl Modelo {
        fn nuevo() -> Self {
            let mut m = Modelo {
                regs: HashMap::new(),
                reinicio: 0,
                rescal_hecha: true,
                rescal_lanzada: false,
                rescal_responde: true,
                reloj: 0,
                soltado: None,
                aparato: true,
                solo_gen1: false,
                mdio: true,
                pll: Vec::new(),
                mdio_dir: 0,
                cfg: HashMap::new(),
                mascaras: HashMap::new(),
                crs: 0,
                decodifica: true,
                nvme: HashMap::new(),
                fallan: Vec::new(),
                no_rc: false,
                leido_en_reinicio: 0,
                bus1_caido: 0,
                otras_lineas: 0,
                escrituras: Vec::new(),
            };
            // El firmware: el puente del pcie1 en reinicio (bit 11), el del RP1 fuera (bit 12).
            m.reinicio = 1 << 11;
            m.reposo();
            // Un NVMe: 144d:a80a, BAR0 de 64 bits y 16 KB; BAR4 de 32 bits y 8 KB (su tabla MSI-X, por ejemplo).
            m.cfg.insert(0x00, 0xA80A_144D);
            m.cfg.insert(0x04, 0x0010_0000);
            m.cfg.insert(0x08, 0x0108_0200);
            m.cfg.insert(0x0C, 0x0000_0000);
            m.cfg.insert(0x10, 0x0000_0004);
            m.cfg.insert(0x14, 0);
            m.mascaras.insert(0x10, !(16 * 1024 - 1) as u32);
            m.mascaras.insert(0x14, u32::MAX);
            m.cfg.insert(0x20, 0);
            m.mascaras.insert(0x20, !(8 * 1024 - 1) as u32);
            m.nvme.insert(0x00, 0x2814_03FF); // MQES 1023, TO 0x14 (10 s)
            m.nvme.insert(0x04, 0x0000_0020); // CSS NVM, DSTRD 0, MPSMIN 0
            m.nvme.insert(0x08, 0x0001_0400); // 1.4
            m
        }

        /// Los registros del controlador tras el reinicio del puente.
        fn reposo(&mut self) {
            self.regs.clear();
            self.regs.insert(REVISION, 0x0304);
            self.regs.insert(PCIE_STATUS, if self.no_rc { 0 } else { ESTADO_RC });
            self.regs.insert(HARD_DEBUG, SERDES_IDDQ);
            self.regs.insert(0x00, 0x2712_14E4);
            self.regs.insert(0x0C, 0x0001_0000);
            self.regs.insert(CAP_PCIE, 0x0042_0010);
            self.regs.insert(RTCTL_RTCAP, 0x0001_0000);
            self.regs.insert(LINK_CAPABILITY, 0x0000_0442); // Gen2 x4 de serie
            self.regs.insert(LTSSM_HIST3, 0xFFFF_FFFF);
            self.soltado = None;
        }

        fn enlace(&self) -> bool {
            let generacion = self.regs.get(&LINK_CAPABILITY).copied().unwrap_or(0) & 0xF;
            let pll = PLL_54MHZ.iter().all(|p| self.pll.contains(p));
            self.aparato && pll && (!self.solo_gen1 || generacion == 1) && self.soltado.is_some_and(|t| self.reloj >= t + 50_000)
        }

        fn en_reinicio(&self) -> bool {
            self.reinicio & (1 << 11) != 0
        }
    }

    impl Bus for Modelo {
        fn leer(&mut self, f: u64) -> Option<u32> {
            if f == ESTADO_REINICIO {
                return Some(self.reinicio);
            }
            if (RESCAL..RESCAL + 0x10).contains(&f) {
                if self.en_reinicio() {
                    self.leido_en_reinicio += 1;
                }
                if !self.rescal_responde {
                    return None;
                }
                return Some(match f - RESCAL {
                    0 => self.rescal_lanzada as u32,
                    8 => self.rescal_hecha as u32,
                    _ => 0,
                });
            }
            if (VENTANA..VENTANA + 0x4000_0000).contains(&f) {
                let bar0 = (self.cfg[&0x10] & !0xF) as u64 | (self.cfg[&0x14] as u64) << 32;
                let orden = self.cfg[&0x04];
                let pci = 0x8000_0000 + (f - VENTANA);
                if self.decodifica && orden & 2 != 0 && pci >= bar0 && pci < bar0 + 16 * 1024 {
                    return Some(*self.nvme.get(&(pci - bar0)).unwrap_or(&0));
                }
                return Some(u32::MAX);
            }
            if !(RC..RC + 0x9310).contains(&f) {
                return None;
            }
            let off = f - RC;
            if self.en_reinicio() {
                self.leido_en_reinicio += 1;
                return None;
            }
            if self.fallan.contains(&off) {
                return None;
            }
            if off == PCIE_STATUS {
                let base = if self.no_rc { 0 } else { ESTADO_RC };
                return Some(base | if self.enlace() { ENLACE } else { 0 });
            }
            if off == LTSSM_HIST3 && !self.enlace() && self.soltado.is_some() {
                return Some(if self.aparato { 0x0A0B_0A09 } else { 0x8180_8180 });
            }
            if off == LNKCTL_LNKSTA && self.enlace() {
                let generacion = self.regs[&LINK_CAPABILITY] & 0xF;
                return Some((0x10 | generacion) << 16);
            }
            if (EXT_CFG_DATA..EXT_CFG_DATA + 0x1000).contains(&off) {
                if !self.enlace() {
                    self.bus1_caido += 1;
                    return Some(u32::MAX);
                }
                if self.regs.get(&EXT_CFG_INDEX).copied() != Some(INDICE_BUS1) {
                    return Some(u32::MAX);
                }
                let o = off - EXT_CFG_DATA;
                if o == 0 && self.crs > 0 {
                    self.crs -= 1;
                    return Some(0xFFFF_0001);
                }
                return Some(*self.cfg.get(&o).unwrap_or(&0));
            }
            if off == MDIO_WR {
                return Some(if self.mdio { 0 } else { 0x8000_0000 });
            }
            Some(*self.regs.get(&off).unwrap_or(&0))
        }

        fn escribir(&mut self, f: u64, v: u32) {
            self.escrituras.push((f, v));
            if f == REINICIO + 0x18 || f == REINICIO + 0x18 + 4 {
                if v != 1 << 11 {
                    self.otras_lineas += 1;
                }
                if f == REINICIO + 0x18 {
                    self.reinicio |= v;
                } else {
                    if self.reinicio & v & (1 << 11) != 0 {
                        self.reposo();
                    }
                    self.reinicio &= !v;
                }
                return;
            }
            if (REINICIO..REINICIO + 0x30).contains(&f) {
                self.otras_lineas += 1;
                return;
            }
            if f == RESCAL {
                self.rescal_lanzada = v & 1 != 0;
                if self.rescal_lanzada && self.rescal_responde {
                    self.rescal_hecha = true;
                }
                return;
            }
            if !(RC..RC + 0x9310).contains(&f) {
                return;
            }
            let off = f - RC;
            if self.en_reinicio() {
                return;
            }
            if (EXT_CFG_DATA..EXT_CFG_DATA + 0x1000).contains(&off) {
                if !self.enlace() {
                    self.bus1_caido += 1;
                    return;
                }
                let o = off - EXT_CFG_DATA;
                let v = match self.mascaras.get(&o) {
                    Some(m) => (v & m) | (self.cfg[&o] & !m & 0xF),
                    None if (0x10..0x28).contains(&o) => 0,
                    None => v,
                };
                self.cfg.insert(o, v);
                return;
            }
            if off == MDIO_ADDR {
                self.mdio_dir = v;
            } else if off == MDIO_WR && self.mdio {
                self.pll.push((self.mdio_dir, v & 0x7FFF_FFFF));
            } else if off == PCIE_CTRL {
                if v & PERSTB != 0 && self.soltado.is_none() {
                    self.soltado = Some(self.reloj);
                } else if v & PERSTB == 0 {
                    self.soltado = None;
                }
            }
            self.regs.insert(off, v);
        }

        fn esperar_us(&mut self, us: u64) {
            self.reloj += us;
        }
    }

    #[derive(Default)]
    struct Pantalla {
        panel: HashMap<usize, (Option<bool>, String)>,
        registro: Vec<String>,
    }

    impl Salida for Pantalla {
        fn panel(&mut self, l: usize, b: Option<bool>, a: Arguments) {
            self.panel.insert(l, (b, std::format!("{}", a)));
        }
        fn registro(&mut self, a: Arguments) {
            self.registro.push(std::format!("{}", a));
        }
    }

    fn datos() -> Datos {
        Datos {
            rc: RC,
            encendido: true,
            generacion: 2,
            clkreq: Clkreq::Seguro,
            tperst_ms: 0,
            sin_l0s: false,
            salida: Some((0x8000_0000, VENTANA, 0x8000_0000)),
            salida_en_mapa: true,
            entrada: Some((0x10_0000_0000, 0, 0x10_0000_0000)),
            entradas: 2,
            msi: true,
            corriente: false,
            qos: Some(0x0303_0303),
            rescal: Some(RESCAL),
            reinicio: Some((REINICIO, 43)),
        }
    }

    fn correr(m: &mut Modelo, d: &Datos) -> (Option<Resultado>, Pantalla) {
        let mut p = Pantalla::default();
        let r = levantar(m, d, &mut p);
        assert_eq!(m.leido_en_reinicio, 0, "leyó el pcie1 con el puente en reinicio");
        assert_eq!(m.bus1_caido, 0, "tocó el bus 1 con el enlace caído");
        assert_eq!(m.otras_lineas, 0, "tocó otra línea del controlador de reinicios");
        for (l, t) in p.panel.values() {
            assert!(t.chars().count() <= 120, "línea larga para el panel ({}): {}", t.chars().count(), t);
            let _ = l;
        }
        (r, p)
    }

    fn linea(p: &Pantalla, n: usize) -> &(Option<bool>, String) {
        &p.panel[&n]
    }

    fn escrito(m: &Modelo, off: u64) -> Option<u32> {
        m.escrituras.iter().rev().find(|(f, _)| *f == RC + off).map(|(_, v)| *v)
    }

    #[test]
    fn todo_bien() {
        let mut m = Modelo::nuevo();
        let (r, p) = correr(&mut m, &datos());
        for n in 1..=9 {
            assert_eq!(linea(&p, n).0, Some(true), "paso {}: {}", n, linea(&p, n).1);
            assert!(linea(&p, n).1.starts_with(&std::format!("{} ", n)), "{}", linea(&p, n).1);
        }
        for n in 10..=13 {
            assert!(linea(&p, n).1.contains("pendiente"), "{}", linea(&p, n).1);
        }
        for n in 1..=13 {
            std::println!("{}", linea(&p, n).1);
        }
        assert_eq!(r, Some(Resultado { bar0: VENTANA, tam: 16 * 1024, dma: 0x10_0000_0000 }));
        // Lo de la especificación, §4.5.2 y §4.5.3.
        assert_eq!(escrito(&m, 0x402C), Some(0x0000_0015));
        assert_eq!(escrito(&m, 0x4030), Some(0x0000_0010));
        assert_eq!(escrito(&m, 0x40AC), Some(0x0000_0001));
        assert_eq!(escrito(&m, 0x40B0), Some(0));
        assert_eq!(m.regs[&0x4070] & 0xFFF0_FFF0, 0xFFF0_8000);
        assert_eq!(m.regs[&0x4080] & 0xFF, 0x1B);
        assert_eq!(m.regs[&0x4084] & 0xFF, 0x1B);
        assert_eq!(m.regs[&0x400C], 0x8000_0000);
        // §4.5.4.
        assert_eq!(m.pll[0], (0x1F, 0x1600));
        assert_eq!(m.regs[&UBUS_CTRL] & ((1 << 13) | (1 << 19)), (1 << 13) | (1 << 19));
        assert_eq!(m.regs[&AXI_READ_ERROR_DATA], u32::MAX);
        assert_eq!(m.regs[&0x4160], 0x3333);
        assert_eq!(m.regs[&0x4144], 0x3333);
        assert_eq!(m.regs[&HARD_DEBUG] & SERDES_IDDQ, 0);
        assert_eq!(m.regs[&HARD_DEBUG] & CLKREQ_BITS, CLKREQ_SEGURO);
        assert_eq!(m.regs[&MISC_CTRL] & (3 << 20), 2 << 20);
        assert_eq!(m.regs[&RTCTL_RTCAP] & 0x10, 0x10);
        // El aparato: la BAR0 en 0x8000_0000, la BAR4 detrás, alineada; orden 0x406; el puerto con sus buses.
        assert_eq!(m.cfg[&0x10] & !0xF, 0x8000_0000);
        assert_eq!(m.cfg[&0x14], 0);
        assert_eq!(m.cfg[&0x20], 0x8000_4000);
        assert_eq!(m.cfg[&0x04], 0x0406);
        assert_eq!(m.regs[&0x18], 0x0001_0100);
        assert_eq!(m.regs[&0x20], 0x8000_8000);
        // El rescal ya estaba hecho: no se lanza.
        assert!(!m.escrituras.iter().any(|(f, _)| *f == RESCAL));
        assert!(linea(&p, 4).1.contains("rescal hecha antes"));
        assert!(linea(&p, 5).1.contains("Gen2 x1"), "{}", linea(&p, 5).1);
        assert!(linea(&p, 7).1.contains("144d:a80a"), "{}", linea(&p, 7).1);
        assert!(linea(&p, 9).1.contains("versión 1.4") && linea(&p, 9).1.contains("apagado"), "{}", linea(&p, 9).1);
        // El puente no se deja en reinicio.
        assert_eq!(m.reinicio & (1 << 11), 0);
    }

    #[test]
    fn el_firmware_lo_dejo_suelto() {
        let mut m = Modelo::nuevo();
        m.reinicio = 0;
        m.regs.insert(PCIE_CTRL, PERSTB);
        m.regs.insert(0x402C, 0x1C);
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_some());
        assert!(linea(&p, 2).1.contains("puente suelto") && linea(&p, 2).1.contains("PERST suelto"), "{}", linea(&p, 2).1);
        // PERST# activo antes del reinicio del puente.
        let i_perst = m.escrituras.iter().position(|(f, v)| *f == RC + PCIE_CTRL && v & PERSTB == 0).unwrap();
        let i_reinicio = m.escrituras.iter().position(|(f, _)| *f == REINICIO + 0x18).unwrap();
        assert!(i_perst < i_reinicio);
    }

    #[test]
    fn rescal_sin_hacer_se_lanza() {
        let mut m = Modelo::nuevo();
        m.rescal_hecha = false;
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_some());
        assert!(linea(&p, 4).1.contains("rescal hecha ahora"), "{}", linea(&p, 4).1);
        assert!(!m.rescal_lanzada, "START se deja a 0");
    }

    #[test]
    fn rescal_que_no_acaba() {
        let mut m = Modelo::nuevo();
        m.rescal_hecha = false;
        m.rescal_responde = true;
        // Lanzarlo no lo acaba: el modelo no cambia STATUS.
        let mut d = datos();
        d.rescal = Some(RESCAL);
        struct NoAcaba(Modelo);
        impl Bus for NoAcaba {
            fn leer(&mut self, f: u64) -> Option<u32> {
                if f == RESCAL + 8 {
                    return Some(0);
                }
                self.0.leer(f)
            }
            fn escribir(&mut self, f: u64, v: u32) {
                self.0.escribir(f, v)
            }
            fn esperar_us(&mut self, us: u64) {
                self.0.esperar_us(us)
            }
        }
        let mut b = NoAcaba(m);
        let mut p = Pantalla::default();
        assert!(levantar(&mut b, &d, &mut p).is_none());
        assert_eq!(linea(&p, 4).0, Some(false));
        assert!(linea(&p, 4).1.contains("plazo agotado"), "{}", linea(&p, 4).1);
        assert!(!b.0.rescal_lanzada, "START se deja a 0 también si falla");
        assert_eq!(b.0.leido_en_reinicio, 0);
    }

    #[test]
    fn enlace_solo_a_gen1() {
        let mut m = Modelo::nuevo();
        m.solo_gen1 = true;
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_some());
        assert!(linea(&p, 5).1.contains("Gen1 x1 (pedido Gen1)") && linea(&p, 5).1.contains("a Gen2 no subió"), "{}", linea(&p, 5).1);
    }

    #[test]
    fn sin_corriente_el_enlace_no_sube() {
        let mut m = Modelo::nuevo();
        m.aparato = false;
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_none());
        assert_eq!(linea(&p, 5).0, Some(false));
        assert!(linea(&p, 5).1.contains("Detect"), "{}", linea(&p, 5).1);
        assert_eq!(linea(&p, 3).0, Some(false));
        assert!(linea(&p, 3).1.contains("LED"));
        // Ni una lectura ni escritura del bus 1.
        assert!(!m.escrituras.iter().any(|(f, _)| *f == RC + EXT_CFG_INDEX));
    }

    #[test]
    fn enlace_en_polling() {
        let mut m = Modelo::nuevo();
        m.mdio = true;
        // Alguien hay, pero sin la PLL no entrena: el modelo no la ve escrita.
        struct SinPll(Modelo);
        impl Bus for SinPll {
            fn leer(&mut self, f: u64) -> Option<u32> {
                self.0.pll.clear();
                self.0.leer(f)
            }
            fn escribir(&mut self, f: u64, v: u32) {
                self.0.escribir(f, v)
            }
            fn esperar_us(&mut self, us: u64) {
                self.0.esperar_us(us)
            }
        }
        let mut b = SinPll(m);
        let mut p = Pantalla::default();
        assert!(levantar(&mut b, &datos(), &mut p).is_none());
        assert!(linea(&p, 5).1.contains("Polling"), "{}", linea(&p, 5).1);
        assert_eq!(b.0.bus1_caido, 0);
    }

    #[test]
    fn aparato_que_no_es_nvme() {
        let mut m = Modelo::nuevo();
        m.cfg.insert(0x08, 0x0200_0001); // una tarjeta de red
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_none());
        assert_eq!(linea(&p, 7).0, Some(false));
        assert!(linea(&p, 7).1.contains("no es NVMe"), "{}", linea(&p, 7).1);
        // No se tocaron sus BAR ni su orden.
        assert_eq!(m.cfg[&0x04], 0x0010_0000);
        assert_eq!(m.cfg[&0x10], 4);
    }

    #[test]
    fn nadie_en_el_bus_1() {
        let mut m = Modelo::nuevo();
        m.cfg.insert(0x00, u32::MAX);
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_none());
        assert!(linea(&p, 7).1.contains("nadie contesta"), "{}", linea(&p, 7).1);
    }

    #[test]
    fn reintentar_un_rato() {
        let mut m = Modelo::nuevo();
        m.crs = 20;
        let (r, _) = correr(&mut m, &datos());
        assert!(r.is_some());
        let mut m = Modelo::nuevo();
        m.crs = 1000;
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_none());
        assert!(linea(&p, 7).1.contains("reintentar"), "{}", linea(&p, 7).1);
    }

    #[test]
    fn bar_raras() {
        // La BAR0 de E/S.
        let mut m = Modelo::nuevo();
        m.cfg.insert(0x10, 0x1);
        m.mascaras.insert(0x10, 0xFFFF_FF01);
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_none());
        assert!(linea(&p, 8).1.contains("E/S"), "{}", linea(&p, 8).1);
        // Sin BAR0.
        let mut m = Modelo::nuevo();
        m.mascaras.insert(0x10, 0);
        m.mascaras.insert(0x14, 0);
        m.cfg.insert(0x10, 0);
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_none());
        assert!(linea(&p, 8).1.contains("no existe"), "{}", linea(&p, 8).1);
        // Una BAR0 de 4 GB: no cabe en la ventana de 2 GB.
        let mut m = Modelo::nuevo();
        m.mascaras.insert(0x10, 0);
        m.mascaras.insert(0x14, 0xFFFF_FFFF);
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_none());
        assert!(linea(&p, 8).1.contains("no cabe"), "{}", linea(&p, 8).1);
        // Una BAR0 de 32 bits y una BAR2 de 64 bits de 64 KB: la segunda, detrás y alineada.
        let mut m = Modelo::nuevo();
        m.cfg.insert(0x10, 0);
        m.mascaras.insert(0x10, !(16 * 1024 - 1) as u32);
        m.mascaras.remove(&0x14);
        m.cfg.insert(0x18, 0x4);
        m.cfg.insert(0x1C, 0);
        m.mascaras.insert(0x18, !(64 * 1024 - 1) as u32);
        m.mascaras.insert(0x1C, u32::MAX);
        m.mascaras.remove(&0x20);
        let (r, p) = correr(&mut m, &datos());
        assert_eq!(r.map(|r| r.bar0), Some(VENTANA), "{}", linea(&p, 8).1);
        assert_eq!(m.cfg[&0x18] & !0xF, 0x8001_0000);
        assert!(linea(&p, 8).1.contains("BAR0 32 bits 16 KB"), "{}", linea(&p, 8).1);
    }

    #[test]
    fn el_controlador_no_contesta() {
        let mut m = Modelo::nuevo();
        m.fallan.push(REVISION);
        let n = m.escrituras.len();
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_none());
        assert!(linea(&p, 4).1.contains("no contesta"), "{}", linea(&p, 4).1);
        // Solo se sacó el puente del reinicio.
        assert_eq!(&m.escrituras[n..], &[(REINICIO + 0x18 + 4, 1 << 11)]);
    }

    #[test]
    fn el_controlador_de_reinicios_no_contesta() {
        let mut m = Modelo::nuevo();
        let mut d = datos();
        d.reinicio = Some((0x10_0999_0000, 43));
        let (r, p) = correr(&mut m, &d);
        assert!(r.is_none());
        assert_eq!(linea(&p, 2).0, Some(false));
        assert!(m.escrituras.is_empty(), "no se escribe nada");
    }

    #[test]
    fn lecturas_que_fallan_a_medias() {
        let mut m = Modelo::nuevo();
        m.fallan.push(UBUS_CTRL);
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_none());
        assert_eq!(linea(&p, 4).0, Some(false));
        assert!(linea(&p, 4).1.contains("lecturas fallan"), "{}", linea(&p, 4).1);
        // No se soltó PERST#: el enlace ni se intentó.
        assert!(m.soltado.is_none());
    }

    #[test]
    fn mdio_que_no_contesta() {
        let mut m = Modelo::nuevo();
        m.mdio = false;
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_none());
        assert!(linea(&p, 4).1.contains("MDIO: el registro 0x1f no contesta"), "{}", linea(&p, 4).1);
    }

    #[test]
    fn no_es_complejo_raiz() {
        let mut m = Modelo::nuevo();
        m.no_rc = true;
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_none());
        assert!(linea(&p, 4).1.contains("no es complejo raíz"), "{}", linea(&p, 4).1);
    }

    #[test]
    fn apagado_en_el_arbol_se_sigue() {
        let mut m = Modelo::nuevo();
        let mut d = datos();
        d.encendido = false;
        let (r, p) = correr(&mut m, &d);
        assert!(r.is_some());
        assert_eq!(linea(&p, 1).0, Some(false));
        assert!(linea(&p, 1).1.contains("dtparam=pciex1"));
    }

    #[test]
    fn arbol_sin_ventanas() {
        let mut m = Modelo::nuevo();
        let mut d = datos();
        d.entrada = None;
        let (r, p) = correr(&mut m, &d);
        assert!(r.is_none());
        assert!(linea(&p, 1).1.contains("dma-ranges"));
        assert!(m.escrituras.is_empty());
        let mut d = datos();
        d.salida_en_mapa = false;
        let (r, p) = correr(&mut Modelo::nuevo(), &d);
        assert!(r.is_none());
        assert!(linea(&p, 1).1.contains("mapa del kernel"));
    }

    #[test]
    fn la_ventana_de_salida_no_llega() {
        let mut m = Modelo::nuevo();
        m.decodifica = false;
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_none());
        assert!(linea(&p, 9).1.contains("la ventana de salida no llega"), "{}", linea(&p, 9).1);
    }

    #[test]
    fn nvme_encendido_por_el_cargador() {
        let mut m = Modelo::nuevo();
        m.nvme.insert(0x1C, 1);
        let (r, p) = correr(&mut m, &datos());
        assert!(r.is_some());
        assert!(linea(&p, 9).1.contains("encendido por el cargador"), "{}", linea(&p, 9).1);
    }

    #[test]
    fn tperst_alarga_perst() {
        let mut m = Modelo::nuevo();
        let mut d = datos();
        d.tperst_ms = 5;
        let (r, _) = correr(&mut m, &d);
        assert!(r.is_some());
        let i_on = m.escrituras.iter().position(|(f, v)| *f == RC + HARD_DEBUG && v & PERST_ASSERT != 0).unwrap();
        let i_suelto = m.escrituras.iter().position(|(f, v)| *f == RC + PCIE_CTRL && v & PERSTB != 0).unwrap();
        let i_off = m.escrituras.iter().rposition(|(f, v)| *f == RC + HARD_DEBUG && v & PERST_ASSERT == 0).unwrap();
        assert!(i_on < i_suelto && i_suelto < i_off);
    }

    #[test]
    fn tamanos() {
        assert_eq!(codificar_tamano(64 << 30), 0x15);
        assert_eq!(codificar_tamano(1 << 30), 0x0F);
        assert_eq!(codificar_tamano(4096), 0x1C);
        assert_eq!(codificar_tamano(3 << 20), 0);
        assert_eq!(codificar_tamano(128 << 30), 0);
    }
}
