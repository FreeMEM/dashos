//! El RP1 de la Raspberry Pi 5, visto desde la BCM2712: el controlador del PCIe que lleva a él, el RP1 en el bus y sus
//! dos xHCI (el USB). Con `pciex4_reset=0` en `config.txt` el firmware no reinicia este PCIe y deja el enlace levantado
//! (documentación pública de `config.txt`), pero no lo deja listo: en la placa (2026-12-12) el puerto raíz no tenía
//! buses, las ventanas no eran las del árbol y la ventana de entrada era la suya (`pcie-bcm2712.md` §3.1, punto 5).
//! Lo que falte lo pone DashOS, como Linux con el árbol: los buses del puerto raíz (norma PCI), la ventana de salida 0
//! y las de entrada (`pcie-bcm2712.md` §4.5.2 y §4.5.3: una por entrada de `dma-ranges`, en orden, desde la BAR1; la del
//! MIP se queda cerrada, sin MSI no hace falta), y las BAR del RP1 (la de periféricos donde dice el árbol). Lo que ya
//! esté bien no se toca. Nunca toca el enlace ni el reinicio del puente.
//!
//! Sin dependencias: lo prueba el PC con un modelo falso (`make prueba`, `rustc --test`; las pruebas al final). El kernel
//! le da un `Bus` con los registros de verdad (`inicio.rs`, opción `usb`).
//!
//! Fuentes (sala limpia: nada de código de Linux, U-Boot ni Circle):
//! - el árbol oficial `bcm2712-rpi-5-b.dtb` (un dato): el controlador `pcie@1000120000`, su `ranges` (PCI 0 → CPU
//!   0x1F_0000_0000) y su `dma-ranges` (PCI 0x10_0000_0000 → RAM 0), el nodo `rp1` y sus `usb@200000`, `usb@300000`;
//! - "RP1 Peripherals" (Raspberry Pi, pública): los periféricos en la BAR 1, el USB (dos xHCI DWC3 v3.30b), el mapa;
//! - `docs/spec/hw/pcie.md` (el controlador de la BCM2711, de la misma familia): los registros MISC_*. **Supuesto**: que
//!   la BCM2712 los tiene en los mismos sitios. El tamaño de `reg` (0x9310) es el mismo en las dos;
//! - la norma PCI (cabecera, capacidades, orden) y PCI Express (enlace), la de xHCI 1.2 (registros de capacidad);
//! - la referencia de registros pública de un DWC3 de otra casa (la de AMD-Xilinx para la Zynq UltraScale+, UG1087):
//!   GSNPSID en 0xC120 y GCTL en 0xC110. Solo se leen, para la foto.
//!
//! Lo que no se sabe y la Pi 5 dirá: el valor de `EXT_CFG_INDEX` que deja el firmware, el número de aparato del RP1, si
//! el firmware deja abierta la ventana de entrada y si enciende el bus maestro.
//!
//! Desde `docs/spec/hw/pcie-bcm2712.md` (§4.1): los MISC_* están donde en la 2711, salvo `HARD_DEBUG`, que en la 2712
//! está en 0x4304 (no en 0x4204), y `RGR1_SW_INIT_1` (0x9210), que la 2712 no usa: el reinicio del puente va por el
//! controlador de reinicios `bcm_reset` (la línea de `resets` del árbol; la 44 para el RP1). Se lee su estado ahí.

use core::fmt::{self, Arguments};

/// Leer y escribir registros de 32 bits por su dirección física. `leer` da `None` si el bus da error.
pub trait Bus {
    fn leer(&mut self, fisica: u64) -> Option<u32>;
    fn escribir(&mut self, fisica: u64, v: u32);
}

/// Lo que dice el árbol.
#[derive(Clone, Copy, Default, Debug)]
pub struct Datos {
    /// Los registros del controlador PCIe del RP1 (`pcie@1000120000`, `reg`).
    pub rc: u64,
    /// La ventana de salida de memoria de 32 bits (`ranges`): (PCI, CPU, tamaño).
    pub salida: Option<(u64, u64, u64)>,
    /// La ventana de entrada que lleva a la RAM desde la física 0 (`dma-ranges`): (PCI, CPU, tamaño).
    pub entrada: Option<(u64, u64, u64)>,
    /// Todas las entradas de `dma-ranges`, en orden: (PCI, CPU, tamaño). La de posición `i` va en la BAR `i + 1`.
    pub entradas: [Option<(u64, u64, u64)>; 4],
    /// Dónde ve el árbol la BAR de periféricos del RP1 en el PCI (`ranges` del nodo `rp1`): (dirección del RP1, PCI).
    pub rp1: Option<(u64, u64)>,
    /// Los dos xHCI (`snps,dwc3` bajo `rp1`), como direcciones del RP1 (0xC0_4020_0000...).
    pub usb: [Option<u64>; 2],
    /// El reinicio del puente (`resets`, "bridge"): los registros del controlador de reinicios y la línea. Solo se lee.
    pub puente: Option<(u64, u32)>,
    /// La red: el GEM de Cadence bajo `rp1` (`raspberrypi,rp1-gem` o `cdns,macb`), como dirección del RP1, y la MAC
    /// que pone el firmware en el árbol (`local-mac-address`).
    pub gem: Option<u64>,
    pub mac: Option<[u8; 6]>,
}

/// Las líneas del panel que pinta `examinar` (su número; quien llama las pone donde quiera).
pub const P_PCIE: usize = 0;
pub const P_VENTANAS: usize = 1;
pub const P_RP1: usize = 2;
pub const P_USB0: usize = 3;
pub const P_USB1: usize = 4;
/// La red (la 5 es la del teclado, `L_TECLA`): el GEM y su PHY.
pub const P_RED: usize = 6;
pub const P_PHY: usize = 7;

/// Lo que sale: líneas del panel (número, si fue bien o mal o es solo un dato, texto) y líneas del registro.
pub trait Salida {
    fn panel(&mut self, linea: usize, bien: Option<bool>, args: Arguments);
    fn registro(&mut self, args: Arguments);
}

/// Lo que se puede usar: la física de cada xHCI que contesta como tal, y el desplazamiento de bus del DMA (bus =
/// física + desplazamiento).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resultado {
    pub usb: [Option<u64>; 2],
    pub dma: u64,
    /// La física del GEM, si contesta.
    pub gem: Option<u64>,
    /// La física del UART0 del RP1 (un PL011, "RP1 Peripherals", mapa: 0x4003_0000), el de las patillas 8 y 10 del
    /// conector de 40. Si el firmware no lo dejó encendido (`enable_rp1_uart=1` en config.txt), no sirve.
    pub serie: u64,
}

// Registros del controlador (docs/spec/hw/pcie.md §3; supuestos iguales en la 2712).
const MISC_CTRL: u64 = 0x4008;
const WIN0_LO: u64 = 0x400C;
const WIN0_HI: u64 = 0x4010;
const PCIE_STATUS: u64 = 0x4068;
const REVISION: u64 = 0x406C;
const WIN0_BASE_LIMIT: u64 = 0x4070;
const WIN0_BASE_HI: u64 = 0x4080;
const WIN0_LIMIT_HI: u64 = 0x4084;
const HARD_DEBUG: u64 = 0x4304;
const EXT_CFG_DATA: u64 = 0x8000;
const EXT_CFG_INDEX: u64 = 0x9000;

/// `RC_BARn_CONFIG_LO` de la ventana de entrada `n` (1 a 10; `pcie-bcm2712.md` §4.1): HI va 4 bytes después.
fn bar_rc(n: u64) -> u64 {
    if n <= 3 { 0x402C + 8 * (n - 1) } else { 0x40D4 + 8 * (n - 4) }
}

/// `UBUS_BARn_CONFIG_REMAP` LO de la ventana de entrada `n` (§4.1): HI va 4 bytes después.
fn bar_remap(n: u64) -> u64 {
    if n <= 3 { 0x40AC + 8 * (n - 1) } else { 0x410C + 8 * (n - 4) }
}

/// El código de tamaño de una ventana de entrada (`pcie.md` §5): potencia de dos de 4 KB a 64 GB; 0 si no vale.
fn codificar_tamano(bytes: u64) -> u32 {
    if bytes == 0 || !bytes.is_power_of_two() {
        return 0;
    }
    match bytes.trailing_zeros() {
        k @ 12..=15 => k - 12 + 0x1C,
        k @ 16..=36 => k - 15,
        _ => 0,
    }
}

/// Las ventanas de entrada como las quiere el árbol: por cada BAR de 1 a 10, `Some([LO, HI, REMAP LO, REMAP HI])` si
/// va abierta, `None` si va cerrada. Se abren la de la RAM (CPU 0) y las que dan a la ventana de salida (los periféricos
/// del RP1); la del MIP no. `Err(i)` si la entrada `i` no se puede codificar.
fn entradas_esperadas(d: &Datos) -> Result<[Option<[u32; 4]>; 10], usize> {
    let mut e = [None; 10];
    let salida = d.salida.map(|(_, cpu, tam)| cpu..cpu + tam);
    for (i, ent) in d.entradas.iter().enumerate() {
        let Some((pci, cpu, tam)) = *ent else { continue };
        if !(cpu == 0 || salida.as_ref().is_some_and(|s| s.contains(&cpu))) {
            continue;
        }
        let codigo = codificar_tamano(tam);
        if codigo == 0 || pci % tam != 0 {
            return Err(i);
        }
        e[i] = Some([(pci as u32) | codigo, (pci >> 32) as u32, (cpu as u32 & 0xFFFF_F000) | 1, (cpu >> 32) as u32 & 0xFF]);
    }
    Ok(e)
}

/// La ventana de salida 0 como la quiere el árbol: [LO, HI, BASE_LIMIT, BASE_HI, LIMIT_HI] (BASE_LIMIT, BASE_HI y
/// LIMIT_HI, solo sus campos: `pcie-bcm2712.md` §4.5.3).
fn salida_esperada(pci: u64, cpu: u64, tam: u64) -> [u32; 5] {
    let (base, limite) = (cpu >> 20, (cpu + tam - 1) >> 20);
    [pci as u32, (pci >> 32) as u32, ((limite as u32 & 0xFFF) << 20) | ((base as u32 & 0xFFF) << 4), (base >> 12) as u32 & 0xFF, (limite >> 12) as u32 & 0xFF]
}

/// Los campos de la ventana de salida 0 que cuentan, tal como se leen.
fn salida_leida(bus: &mut dyn Bus, rc: u64) -> [u32; 5] {
    let mut r = |o| bus.leer(rc + o).unwrap_or(0);
    [r(WIN0_LO), r(WIN0_HI), r(WIN0_BASE_LIMIT) & 0xFFF0_FFF0, r(WIN0_BASE_HI) & 0xFF, r(WIN0_LIMIT_HI) & 0xFF]
}

/// ¿Están las ventanas de entrada como `e`? Las cerradas, con tamaño 0.
fn entradas_bien(bus: &mut dyn Bus, rc: u64, e: &[Option<[u32; 4]>; 10]) -> bool {
    (1..=10u64).all(|n| {
        let lo = bus.leer(rc + bar_rc(n)).unwrap_or(0);
        match e[n as usize - 1] {
            Some(v) => [lo, bus.leer(rc + bar_rc(n) + 4).unwrap_or(0), bus.leer(rc + bar_remap(n)).unwrap_or(0), bus.leer(rc + bar_remap(n) + 4).unwrap_or(0)] == v,
            None => lo & 0x1F == 0,
        }
    })
}

/// El fabricante de PCI de Raspberry Pi Ltd (lista pública de la PCI-SIG).
pub const FABRICANTE_RPI: u32 = 0x1DE4;

/// Tamaño de una ventana de entrada por su código (§5, al revés): 0 = apagada.
pub fn tamano_ventana(codigo: u32) -> u64 {
    match codigo {
        1..=21 => 1 << (codigo + 15),
        0x1C..=0x1F => 1 << (codigo - 0x1C + 12),
        _ => 0,
    }
}

/// Un tamaño para leerlo: "64 GB", "4 MB"...
pub struct Tam(pub u64);

impl fmt::Display for Tam {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let t = self.0;
        if t >= 1 << 30 && t % (1 << 30) == 0 {
            write!(f, "{} GB", t >> 30)
        } else if t >= 1 << 20 && t % (1 << 20) == 0 {
            write!(f, "{} MB", t >> 20)
        } else {
            write!(f, "{} KB", t >> 10)
        }
    }
}

/// Mira el PCIe del RP1, el RP1 y sus xHCI, y lo cuenta. `None` si algo de lo de antes del USB no cuadra (y lo dice).
pub fn examinar(bus: &mut dyn Bus, d: &Datos, s: &mut dyn Salida) -> Option<Resultado> {
    let rc = d.rc;
    let r = |bus: &mut dyn Bus, off: u64| bus.leer(rc + off);
    // 1. El controlador y el enlace.
    let Some(revision) = r(bus, REVISION) else {
        s.panel(P_PCIE, Some(false), format_args!("PCIe del RP1 ({:#x}): el controlador no contesta (fallo de bus)", rc));
        return None;
    };
    let estado = r(bus, PCIE_STATUS).unwrap_or(0);
    // El estado del reinicio del puente, en su banco del controlador de reinicios (registro de estado en +8; un banco
    // cada 0x18 por cada 32 líneas): "sí" si sigue en reinicio.
    let init = d.puente.and_then(|(base, linea)| bus.leer(base + 0x18 * (linea / 32) as u64 + 8).map(|v| v & (1 << (linea % 32)) != 0));
    let init = match init {
        Some(true) => "sí",
        Some(false) => "no",
        None => "?",
    };
    let depurar = r(bus, HARD_DEBUG).unwrap_or(0);
    let ctrl = r(bus, MISC_CTRL).unwrap_or(0);
    s.registro(format_args!(
        "rp1: PCIe {:#x}: revisión {:#x}, MISC_PCIE_STATUS {:#x}, puente en reinicio {}, HARD_DEBUG {:#x}, MISC_CTRL {:#x}",
        rc, revision, estado, init, depurar, ctrl
    ));
    let (modo_rc, dl, phy) = (estado & (1 << 7) != 0, estado & (1 << 5) != 0, estado & (1 << 4) != 0);
    if !(dl && phy) {
        s.panel(
            P_PCIE,
            Some(false),
            format_args!(
                "PCIe del RP1: enlace CAÍDO (estado {:#x}, rev {:#x}, puente en reinicio {}): ¿falta pciex4_reset=0 en config.txt?",
                estado, revision, init
            ),
        );
        return None;
    }
    // 2. El puerto raíz (bus 0, en los primeros 4 KB del controlador): su número, sus buses y su enlace (norma PCI y
    // PCI Express: lista de capacidades desde 0x34, la de PCI Express es la 0x10, estado del enlace en +0x12).
    let id_rc = r(bus, 0).unwrap_or(0);
    let mut buses = r(bus, 0x18).unwrap_or(0);
    // Sin bus secundario (lo deja así el firmware): primario 0, secundario 1, subordinado 1 (norma PCI, puente).
    let buses_dashos = (buses >> 8) & 0xff == 0;
    if buses_dashos {
        s.registro(format_args!("rp1: el puerto raíz no tiene buses ({:#x}): se ponen 0/1/1", buses));
        bus.escribir(rc + 0x18, (buses & 0xFF00_0000) | 0x0001_0100);
        buses = r(bus, 0x18).unwrap_or(0);
    }
    let secundario = (buses >> 8) & 0xff;
    let mut cap = r(bus, 0x34).unwrap_or(0) & 0xfc;
    let mut enlace = None;
    for _ in 0..16 {
        if cap < 0x40 {
            break;
        }
        let cab = r(bus, cap as u64).unwrap_or(0);
        if cab & 0xff == 0x10 {
            let estado_enlace = r(bus, cap as u64 + 0x10).unwrap_or(0) >> 16;
            let capacidad = r(bus, cap as u64 + 0x0C).unwrap_or(0);
            enlace = Some((estado_enlace & 0xf, (estado_enlace >> 4) & 0x3f, capacidad & 0xf, (capacidad >> 4) & 0x3f));
            break;
        }
        cap = (cab >> 8) & 0xfc;
    }
    let mut texto_enlace = Texto::new();
    match enlace {
        Some((v, a, vm, am)) => {
            let _ = fmt::write(&mut texto_enlace, format_args!("Gen{} x{} (máx. Gen{} x{})", v, a, vm, am));
        }
        None => {
            let _ = fmt::write(&mut texto_enlace, format_args!("sin capacidad PCIe"));
        }
    }
    s.panel(
        P_PCIE,
        Some(modo_rc),
        format_args!(
            "PCIe del RP1: ARRIBA {}; rev {:#x}; raíz {:04x}:{:04x}; bus {}{}; estado {:#x}{}",
            texto_enlace.as_str(),
            revision,
            id_rc & 0xffff,
            id_rc >> 16,
            secundario,
            if buses_dashos { " (DashOS)" } else { "" },
            estado,
            if modo_rc { "" } else { " (¡NO es complejo raíz!)" }
        ),
    );
    s.registro(format_args!("rp1: puerto raíz {:#010x}, buses {:#x}, enlace {}", id_rc, buses, texto_enlace.as_str()));

    // 3. Las ventanas: la de salida 0 (CPU → PCI) y las de entrada (PCI → RAM y a los periféricos), contra el árbol. Si
    // no cuadran, se ponen como él (`pcie-bcm2712.md` §4.5.2 y §4.5.3) y se vuelven a leer.
    let esperadas = entradas_esperadas(d);
    let (Some((s_pci, s_cpu, s_tam)), Ok(esperadas)) = (d.salida, esperadas) else {
        s.panel(P_VENTANAS, Some(false), format_args!("Ventanas: el árbol no trae la de salida o una de entrada no vale ({:?})", esperadas.err()));
        return None;
    };
    let w_esperada = salida_esperada(s_pci, s_cpu, s_tam);
    let mut salida_bien = salida_leida(bus, rc) == w_esperada;
    let mut entrada_bien = entradas_bien(bus, rc, &esperadas);
    let ventanas_dashos = !(salida_bien && entrada_bien);
    if ventanas_dashos {
        let w = salida_leida(bus, rc);
        let e: [u32; 6] = core::array::from_fn(|k| bus.leer(rc + bar_rc(1 + k as u64 / 2) + 4 * (k as u64 % 2)).unwrap_or(0));
        s.registro(format_args!(
            "rp1: ventanas del firmware: salida 0 {:#x?}; entrada 1-3 (LO, HI) {:#x?}; se ponen como el árbol",
            w, e
        ));
        bus.escribir(rc + WIN0_LO, w_esperada[0]);
        bus.escribir(rc + WIN0_HI, w_esperada[1]);
        for (o, m, v) in [(WIN0_BASE_LIMIT, 0xFFF0_FFF0, w_esperada[2]), (WIN0_BASE_HI, 0xFF, w_esperada[3]), (WIN0_LIMIT_HI, 0xFF, w_esperada[4])] {
            let x = r(bus, o).unwrap_or(0);
            bus.escribir(rc + o, (x & !m) | v);
        }
        for n in 1..=10u64 {
            match esperadas[n as usize - 1] {
                Some(v) => {
                    bus.escribir(rc + bar_rc(n), v[0]);
                    bus.escribir(rc + bar_rc(n) + 4, v[1]);
                    bus.escribir(rc + bar_remap(n), v[2]);
                    bus.escribir(rc + bar_remap(n) + 4, v[3]);
                }
                None => {
                    if r(bus, bar_rc(n)).is_some_and(|lo| lo & 0x1F != 0) {
                        bus.escribir(rc + bar_rc(n), 0);
                        let x = r(bus, bar_remap(n)).unwrap_or(0);
                        bus.escribir(rc + bar_remap(n), x & !1);
                    }
                }
            }
        }
        salida_bien = salida_leida(bus, rc) == w_esperada;
        entrada_bien = entradas_bien(bus, rc, &esperadas);
    }
    let dma = d.entrada.map(|(pci, cpu, _)| pci.wrapping_sub(cpu));
    s.panel(
        P_VENTANAS,
        Some(salida_bien && entrada_bien),
        format_args!(
            "Ventanas{}: salida CPU {:#x}->PCI {:#x} {}; entradas {}; DMA +{:#x}",
            if ventanas_dashos { " (DashOS)" } else { "" },
            s_cpu,
            s_pci,
            if salida_bien { "bien" } else { "MAL" },
            if entrada_bien { "bien" } else { "MAL" },
            dma.unwrap_or(0)
        ),
    );
    if !(salida_bien && entrada_bien) {
        let w = salida_leida(bus, rc);
        s.registro(format_args!("rp1: las ventanas no quedaron: salida 0 {:#x?}, esperada {:#x?}", w, w_esperada));
    }
    let (Some(salida), Some(dma), Some((rp1_dir, rp1_pci))) = (d.salida, dma, d.rp1) else {
        s.panel(P_RP1, Some(false), format_args!("RP1: el árbol no trae la ventana de salida, la de entrada o el nodo rp1"));
        return None;
    };

    // 4. La cabecera del RP1 por la ventana de configuración: índice = bus << 20 (aparato 0, función 0).
    if secundario == 0 {
        s.panel(P_RP1, Some(false), format_args!("RP1: el puerto raíz no tiene bus secundario (buses {:#x}): no se mira", buses));
        return None;
    }
    let indice = r(bus, EXT_CFG_INDEX).unwrap_or(u32::MAX);
    if indice & !0x0FFF_F000 != 0 {
        s.panel(P_RP1, Some(false), format_args!("RP1: EXT_CFG_INDEX vale {:#x}, no parece un índice: no se toca", indice));
        return None;
    }
    bus.escribir(rc + EXT_CFG_INDEX, secundario << 20);
    let id = r(bus, EXT_CFG_DATA).unwrap_or(u32::MAX);
    if id & 0xffff != FABRICANTE_RPI {
        s.panel(
            P_RP1,
            Some(false),
            format_args!("RP1: en el bus {} contesta {:#010x}, no Raspberry Pi (índice antes {:#x})", secundario, id, indice),
        );
        return None;
    }
    let (s_pci, s_cpu, s_tam) = salida;
    let clase = r(bus, EXT_CFG_DATA + 8).unwrap_or(0);
    let leer_bars = |bus: &mut dyn Bus| [0x10, 0x14, 0x18].map(|o| bus.leer(rc + EXT_CFG_DATA + o).unwrap_or(0));
    let mut bars = leer_bars(bus);
    // Las BAR: si el firmware no dejó el puente listo, o la de periféricos no cae en la ventana de salida, las coloca
    // DashOS (la de periféricos donde dice el árbol).
    let bar1 = (bars[1] & !0xf) as u64;
    let bars_dashos = buses_dashos || ventanas_dashos || !(bar1 >= s_pci && bar1 < s_pci + s_tam);
    if bars_dashos {
        if let Err(e) = colocar_bars(bus, rc, rp1_pci, (s_pci, s_tam), s) {
            s.panel(P_RP1, Some(false), format_args!("RP1: {:04x}:{:04x}, bus {}; las BAR no se pudieron colocar: {}", id & 0xffff, id >> 16, secundario, e));
            return None;
        }
        bars = leer_bars(bus);
    }
    let orden = r(bus, EXT_CFG_DATA + 4).unwrap_or(0);
    // Memoria (bit 1) y bus maestro (bit 2): sin el primero no se leen sus registros; sin el segundo, su DMA (el USB)
    // no sale.
    let encendida = orden & 6 != 6;
    if encendida {
        bus.escribir(rc + EXT_CFG_DATA + 4, (orden & 0xffff) | 6);
    }
    let orden2 = r(bus, EXT_CFG_DATA + 4).unwrap_or(0);
    s.registro(format_args!(
        "rp1: {:04x}:{:04x} rev {:#x}, clase {:#x}, orden {:#x} -> {:#x}, BAR0 {:#x} BAR1 {:#x} BAR2 {:#x} (índice antes {:#x})",
        id & 0xffff, id >> 16, clase & 0xff, clase >> 8, orden, orden2, bars[0], bars[1], bars[2], indice
    ));
    // Los periféricos, en la BAR 1 (hoja del RP1, 2.3.1). Si el firmware la puso en otro sitio que el árbol, se usa la
    // suya.
    let bar1 = (bars[1] & !0xf) as u64;
    let base_rp1 = if bar1 >= s_pci && bar1 < s_pci + s_tam { s_cpu + (bar1 - s_pci) } else { s_cpu + rp1_pci.wrapping_sub(s_pci) };
    let sysinfo = bus.leer(base_rp1);
    let lee = sysinfo.is_some_and(|v| v != u32::MAX);
    s.panel(
        P_RP1,
        Some(lee && orden2 & 6 == 6),
        format_args!(
            "RP1: {:04x}:{:04x}, bus {}, orden {:#x} ({}); BAR1 {:#x} ({}) = CPU {:#x}; sysinfo {}",
            id & 0xffff,
            id >> 16,
            secundario,
            orden2 & 0xffff,
            if encendida { "DashOS" } else { "firmware" },
            bar1,
            if bars_dashos { "DashOS" } else { "firmware" },
            base_rp1,
            Hex(sysinfo)
        ),
    );
    if !lee {
        return None;
    }

    // 5. Los xHCI: sus registros de capacidad (xHCI 1.2, 5.3), el estado y los puertos (5.4), y el núcleo DWC3.
    let mut usb = [None; 2];
    for (i, dir) in d.usb.iter().enumerate() {
        let Some(dir) = *dir else { continue };
        let fisica = base_rp1 + dir.wrapping_sub(rp1_dir);
        let linea = if i == 0 { P_USB0 } else { P_USB1 };
        let c0 = bus.leer(fisica).unwrap_or(u32::MAX);
        let (largo, version) = ((c0 & 0xff) as u64, c0 >> 16);
        if !(0x10..=0x80).contains(&largo) || !(0x0090..=0x0200).contains(&version) {
            s.panel(linea, Some(false), format_args!("USB{}: en {:#x} no hay un xHCI (lee {:#x})", i, fisica, c0));
            continue;
        }
        let hcs1 = bus.leer(fisica + 4).unwrap_or(0);
        let hcs2 = bus.leer(fisica + 8).unwrap_or(0);
        let hcc1 = bus.leer(fisica + 0x10).unwrap_or(0);
        let snps = bus.leer(fisica + 0xC120).unwrap_or(0);
        let gctl = bus.leer(fisica + 0xC110).unwrap_or(0);
        let sts = bus.leer(fisica + largo + 4).unwrap_or(0);
        let puertos = (hcs1 >> 24).min(8) as u64;
        let scratch = ((hcs2 >> 21) & 0x1f) << 5 | hcs2 >> 27;
        let mut p = Texto::new();
        for k in 0..puertos {
            let sc = bus.leer(fisica + largo + 0x400 + 0x10 * k).unwrap_or(0);
            let que = if sc & 1 != 0 {
                "algo"
            } else if sc & (1 << 9) == 0 {
                "sin corriente"
            } else {
                "vacío"
            };
            let _ = fmt::write(&mut p, format_args!(" p{} {}", k + 1, que));
            s.registro(format_args!("rp1: USB{} puerto {}: PORTSC {:#x}", i, k + 1, sc));
        }
        s.registro(format_args!(
            "rp1: USB{} en {:#x}: CAPLENGTH {:#x}, HCIVERSION {:#x}, HCSPARAMS1 {:#x}, HCSPARAMS2 {:#x}, HCCPARAMS1 {:#x}, USBSTS {:#x}, GSNPSID {:#x}, GCTL {:#x}",
            i, fisica, largo, version, hcs1, hcs2, hcc1, sts, snps, gctl
        ));
        let ac64 = hcc1 & 1 != 0;
        s.panel(
            linea,
            Some(ac64),
            format_args!(
                "USB{}: xHCI {:x}.{:02x}, {} puertos, {} bits, scratch {}, DWC3 {:#x}, USBSTS {:#x};{}",
                i,
                version >> 8,
                version & 0xff,
                puertos,
                if ac64 { 64 } else { 32 },
                scratch,
                snps,
                sts,
                p.as_str()
            ),
        );
        usb[i] = Some(fisica);
    }
    // 6. La red: el GEM y, por su MDIO, el PHY.
    let mut gem = None;
    if let Some(dir) = d.gem {
        let fisica = base_rp1 + dir.wrapping_sub(rp1_dir);
        soltar_phy(bus, base_rp1);
        if examinar_red(bus, fisica, d.mac, s) {
            gem = Some(fisica);
        }
    } else {
        s.panel(P_RED, Some(false), format_args!("Red: el árbol no trae el GEM del RP1"));
    }
    Some(Resultado { usb, dma, gem, serie: base_rp1 + RP1_UART0 })
}

// El GEM de Cadence (los registros de `if_cgem_hw.h` de FreeBSD, BSD-2-Clause, y del manual público de la Zynq).
const GEM_CTRL: u64 = 0x000;
const GEM_CFG: u64 = 0x004;
const GEM_ESTADO: u64 = 0x008;
const GEM_PHY: u64 = 0x034;
const GEM_DIR_BAJA: u64 = 0x088;
const GEM_DIR_ALTA: u64 = 0x08C;
const GEM_MODULO: u64 = 0x0FC;
const GEM_DISENO1: u64 = 0x280;

// La patilla ETH_RST_N del PHY: la GPIO 32 del RP1 (`phy-reset-gpios` del árbol: <&gpio 32 activa en bajo>,
// `phy-reset-duration` 5 ms), la 4 del banco 1. Tras reiniciarse el RP1 queda de entrada con resistencia a masa: el PHY,
// en reinicio y sin contestar por el MDIO. Lo que deja Linux en la placa (medido el 2026-12-12 con /dev/mem): el control
// de la patilla (io_bank1 +0x24) a 0x85, función 5 (sys_rio); el pad (pads_bank1 +0x14) a 0x56; y en sys_rio1 la salida
// y su habilitación con el bit 4. sys_rio tiene alias atómicos: +0x2000 pone bits, +0x3000 los quita.
const RP1_IO_BANK1: u64 = 0x0D_4000;
const RP1_SYS_RIO1: u64 = 0x0E_4000;
const RP1_PADS_BANK1: u64 = 0x0F_4000;
const RP1_UART0: u64 = 0x03_0000;
const RIO_PONER: u64 = 0x2000;
const RIO_QUITAR: u64 = 0x3000;
const PATILLA_PHY: u32 = 4;

/// Espera unos `us` microsegundos leyendo un registro del RP1 (cada lectura por el PCIe tarda alrededor de uno).
fn esperar_leyendo(bus: &mut dyn Bus, f: u64, us: u32) {
    for _ in 0..us {
        let _ = bus.leer(f);
    }
}

/// Saca al PHY de su reinicio: la patilla como salida de sys_rio, a 0 durante 5 ms y luego a 1, y un rato para que
/// arranque (unos 20 ms).
fn soltar_phy(bus: &mut dyn Bus, rp1: u64) {
    let rio = rp1 + RP1_SYS_RIO1;
    let bit = 1 << PATILLA_PHY;
    bus.escribir(rio + RIO_QUITAR, bit);
    bus.escribir(rio + 4 + RIO_PONER, bit);
    bus.escribir(rp1 + RP1_PADS_BANK1 + 4 + 4 * PATILLA_PHY as u64, 0x56);
    bus.escribir(rp1 + RP1_IO_BANK1 + 8 * PATILLA_PHY as u64 + 4, 0x85);
    esperar_leyendo(bus, rio, 5_000);
    bus.escribir(rio + RIO_PONER, bit);
    esperar_leyendo(bus, rio, 20_000);
}

/// Lee el registro `reg` del PHY `dir` por el MDIO del GEM (cláusula 22). `None` si no acaba.
fn leer_phy(bus: &mut dyn Bus, f: u64, dir: u32, reg: u32) -> Option<u16> {
    bus.escribir(f + GEM_PHY, 1 << 30 | 2 << 28 | dir << 23 | reg << 18 | 2 << 16);
    // Que deje de estar libre (si no, el bit de libre puede ser aún el de antes) y que vuelva a estarlo.
    for _ in 0..8 {
        let _ = bus.leer(f + GEM_ESTADO);
    }
    for _ in 0..100_000 {
        if bus.leer(f + GEM_ESTADO).unwrap_or(0) & 4 != 0 {
            return Some((bus.leer(f + GEM_PHY).unwrap_or(0) & 0xffff) as u16);
        }
    }
    None
}

/// El GEM en `f`: si contesta, lo que dejó el firmware y su PHY. Deja sus registros como estaban.
fn examinar_red(bus: &mut dyn Bus, f: u64, mac: Option<[u8; 6]>, s: &mut dyn Salida) -> bool {
    let modulo = bus.leer(f + GEM_MODULO).unwrap_or(u32::MAX);
    let (ctrl, cfg) = (bus.leer(f + GEM_CTRL).unwrap_or(0), bus.leer(f + GEM_CFG).unwrap_or(0));
    let diseno = bus.leer(f + GEM_DISENO1).unwrap_or(0);
    let (baja, alta) = (bus.leer(f + GEM_DIR_BAJA).unwrap_or(0), bus.leer(f + GEM_DIR_ALTA).unwrap_or(0));
    s.registro(format_args!(
        "rp1: GEM en {:#x}: MODULE_ID {:#x}, NET_CTRL {:#x}, NET_CFG {:#x}, DESIGN_CFG1 {:#x}, SPEC_ADDR1 {:#x} {:#x}",
        f, modulo, ctrl, cfg, diseno, baja, alta
    ));
    if modulo == u32::MAX || modulo == 0 {
        s.panel(P_RED, Some(false), format_args!("Red: en {:#x} no contesta un GEM (MODULE_ID {:#x})", f, modulo));
        return false;
    }
    let mut m = Texto::new();
    match mac {
        Some(b) => {
            let _ = fmt::write(&mut m, format_args!("{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", b[0], b[1], b[2], b[3], b[4], b[5]));
        }
        None => {
            let _ = fmt::write(&mut m, format_args!("sin MAC en el árbol"));
        }
    }
    s.panel(
        P_RED,
        Some(mac.is_some()),
        format_args!("Red: GEM {:#x} en {:#x}; {}; NET_CTRL {:#x}, NET_CFG {:#x}, DESIGN_CFG1 {:#x}, dir {:#x} {:#x}", modulo, f, m.as_str(), ctrl, cfg, diseno, baja, alta),
    );
    // El MDIO: con el reloj del MDC más lento si el divisor es pequeño (no se sabe el del bus) y el puerto encendido.
    if (cfg >> 18) & 7 < 6 {
        bus.escribir(f + GEM_CFG, cfg & !(7 << 18) | 6 << 18);
    }
    bus.escribir(f + GEM_CTRL, ctrl | 1 << 4);
    let mut hallado = None;
    for dir in 0..32 {
        let (Some(i1), Some(i2)) = (leer_phy(bus, f, dir, 2), leer_phy(bus, f, dir, 3)) else {
            s.panel(P_PHY, Some(false), format_args!("PHY: el MDIO del GEM no acaba (dirección {})", dir));
            break;
        };
        if (i1, i2) != (0xffff, 0xffff) && (i1, i2) != (0, 0) {
            hallado = Some((dir, i1, i2));
            break;
        }
    }
    if let Some((dir, i1, i2)) = hallado {
        let _ = leer_phy(bus, f, dir, 1);
        let bmsr = leer_phy(bus, f, dir, 1).unwrap_or(0);
        let bmcr = leer_phy(bus, f, dir, 0).unwrap_or(0);
        let lpa = leer_phy(bus, f, dir, 5).unwrap_or(0);
        let gbsr = leer_phy(bus, f, dir, 10).unwrap_or(0);
        let enlace = bmsr & 4 != 0;
        s.panel(
            P_PHY,
            Some(enlace),
            format_args!(
                "PHY: en {}, id {:04x}:{:04x}; enlace {}, autonegociación {}; BMCR {:#x}, BMSR {:#x}, LPA {:#x}, 1000BASE-T {:#x}",
                dir,
                i1,
                i2,
                if enlace { "sí" } else { "no" },
                if bmsr & 0x20 != 0 { "hecha" } else { "sin hacer" },
                bmcr,
                bmsr,
                lpa,
                gbsr
            ),
        );
    } else {
        s.panel(P_PHY, Some(false), format_args!("PHY: ninguno contesta por el MDIO del GEM"));
    }
    bus.escribir(f + GEM_CTRL, ctrl);
    bus.escribir(f + GEM_CFG, cfg);
    // La MAC del árbol, en la dirección 1 del GEM: de ahí la lee `gem-red`.
    if let Some(b) = mac {
        bus.escribir(f + GEM_DIR_BAJA, u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        bus.escribir(f + GEM_DIR_ALTA, u32::from_le_bytes([b[4], b[5], 0, 0]));
    }
    true
}

/// Coloca las BAR de memoria del aparato del bus secundario (el índice de configuración ya apunta a él), con la memoria
/// y el bus maestro apagados mientras tanto (norma PCI: el tamaño, escribiendo todo unos y leyendo). La BAR1 (los
/// periféricos del RP1) va en `bar1`, donde dice el árbol; las demás detrás, de mayor a menor, alineadas a su tamaño,
/// dentro de la ventana de salida `(PCI, tamaño)`. Las de E/S no se tocan.
fn colocar_bars(bus: &mut dyn Bus, rc: u64, bar1: u64, ventana: (u64, u64), s: &mut dyn Salida) -> Result<(), &'static str> {
    let cfg = |o: u64| rc + EXT_CFG_DATA + o;
    let orden = bus.leer(cfg(4)).unwrap_or(0);
    bus.escribir(cfg(4), orden & 0xffff & !6);
    // (desplazamiento, tamaño, de 64 bits)
    let mut lista = [(0u64, 0u64, false); 6];
    let mut n = 0;
    let mut k = 0;
    while k < 6 {
        let o = 0x10 + 4 * k as u64;
        let v = bus.leer(cfg(o)).unwrap_or(0);
        if v & 1 != 0 {
            k += 1;
            continue;
        }
        let es64 = (v >> 1) & 3 == 2;
        bus.escribir(cfg(o), 0xFFFF_FFFF);
        let m = bus.leer(cfg(o)).unwrap_or(0) & !0xF;
        bus.escribir(cfg(o), v);
        let mut mascara = 0xFFFF_FFFF_0000_0000 | m as u64;
        if es64 {
            let vh = bus.leer(cfg(o + 4)).unwrap_or(0);
            bus.escribir(cfg(o + 4), 0xFFFF_FFFF);
            let mh = bus.leer(cfg(o + 4)).unwrap_or(0);
            bus.escribir(cfg(o + 4), vh);
            mascara = (mh as u64) << 32 | m as u64;
        }
        if m != 0 {
            lista[n] = (o, (!mascara).wrapping_add(1), es64);
            n += 1;
        }
        k += if es64 { 2 } else { 1 };
    }
    let lista = &mut lista[..n];
    // La BAR1 primero; las demás, de mayor a menor.
    lista.sort_unstable_by_key(|&(o, t, _)| (o != 0x14, u64::MAX - t));
    if lista.first().is_none_or(|b| b.0 != 0x14) {
        return Err("el RP1 no tiene BAR1 de memoria");
    }
    let (vpci, vtam) = ventana;
    let mut cursor = bar1;
    for &(o, t, es64) in lista.iter() {
        let dir = (cursor + t - 1) & !(t - 1);
        if o == 0x14 && dir != bar1 {
            return Err("la BAR1 no cabe alineada donde dice el árbol");
        }
        if dir < vpci || dir + t > vpci + vtam {
            return Err("una BAR no cabe en la ventana de salida");
        }
        bus.escribir(cfg(o), dir as u32);
        if es64 {
            bus.escribir(cfg(o + 4), (dir >> 32) as u32);
        }
        s.registro(format_args!("rp1: BAR{} ({}) en PCI {:#x}", (o - 0x10) / 4, Tam(t), dir));
        cursor = dir + t;
    }
    Ok(())
}

/// Un `Option<u32>` en hexadecimal, o "fallo de bus".
struct Hex(Option<u32>);

impl fmt::Display for Hex {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.0 {
            Some(v) => write!(f, "{:#x}", v),
            None => write!(f, "fallo de bus"),
        }
    }
}

/// Un texto corto sin memoria dinámica.
pub struct Texto {
    b: [u8; 128],
    n: usize,
}

impl Texto {
    pub fn new() -> Self {
        Self { b: [0; 128], n: 0 }
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

impl fmt::Write for Texto {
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

#[cfg(test)]
mod pruebas {
    //! Un modelo falso del controlador, del RP1 y de dos xHCI, con los valores que dejaría el firmware según el árbol.
    use super::*;
    use std::collections::HashMap;
    use std::string::String;
    use std::vec::Vec;

    const RC: u64 = 0x10_0012_0000;
    const VENTANA: u64 = 0x1F_0000_0000;

    struct Modelo {
        regs: HashMap<u64, u32>,
        indice: u32,
        rp1: HashMap<u64, u32>,
        mascaras: HashMap<u64, u32>,
        escrituras: Vec<(u64, u32)>,
    }

    impl Modelo {
        fn nuevo() -> Self {
            let mut regs = HashMap::new();
            regs.insert(RC + REVISION, 0x0304);
            regs.insert(RC + PCIE_STATUS, 0xB0); // RC, DL activo, PHY arriba
            regs.insert(RC + 0, 0x2712_14E4);
            regs.insert(RC + 0x18, 0x0001_0100);
            regs.insert(RC + 0x34, 0x48);
            regs.insert(RC + 0x48, 0x0000_AC01); // capacidad de energía, sigue en 0xAC
            regs.insert(RC + 0xAC, 0x0042_0010); // PCI Express
            regs.insert(RC + 0xAC + 0x0C, 0x42); // hasta Gen2 x4
            regs.insert(RC + 0xAC + 0x10, 0x0042_0000); // Gen2 x4
            regs.insert(RC + WIN0_LO, 0);
            regs.insert(RC + WIN0_HI, 0);
            regs.insert(RC + WIN0_BASE_LIMIT, 0xFFF0_0000); // base 0 MB, límite 0xFFF MB (bajos)
            regs.insert(RC + WIN0_BASE_HI, 0x1F);
            regs.insert(RC + WIN0_LIMIT_HI, 0x1F);
            // Entrada 1: los periféricos (PCI 0, 4 MB → CPU 0x1F_0000_0000); entrada 2: la RAM (PCI 64 GB, 64 GB → 0).
            regs.insert(RC + bar_rc(1), 7);
            regs.insert(RC + bar_remap(1), 1);
            regs.insert(RC + bar_remap(1) + 4, 0x1F);
            regs.insert(RC + bar_rc(2), 21);
            regs.insert(RC + bar_rc(2) + 4, 0x10);
            regs.insert(RC + bar_remap(2), 1);
            let mut rp1 = HashMap::new();
            rp1.insert(0x00, 0x0001_1DE4);
            rp1.insert(0x04, 0x0010_0002); // solo memoria: falta el bus maestro
            rp1.insert(0x08, 0x0200_0000);
            rp1.insert(0x14, 0x0000_0000); // BAR1 en PCI 0
            rp1.insert(0x18, 0x0040_0000);
            // Los tamaños de las BAR: 16 KB, 4 MB y 64 KB.
            let mascaras = HashMap::from([(0x10, 0xFFFF_C000), (0x14, 0xFFC0_0000), (0x18, 0xFFFF_0000)]);
            let mut m = Self { regs, indice: 0, rp1, mascaras, escrituras: Vec::new() };
            // sysinfo y los dos xHCI.
            m.regs.insert(VENTANA, 0x2000_1927);
            for base in [VENTANA + 0x20_0000, VENTANA + 0x30_0000] {
                m.regs.insert(base, 0x0110_0020);
                m.regs.insert(base + 4, 0x0200_0040);
                m.regs.insert(base + 8, 0x0400_0000); // sin scratch
                m.regs.insert(base + 0x10, 0x0000_0001);
                m.regs.insert(base + 0xC120, 0x5533_330B);
                m.regs.insert(base + 0x20 + 4, 1);
                m.regs.insert(base + 0x20 + 0x400, 0x2A0);
                m.regs.insert(base + 0x20 + 0x410, 0x2A1);
            }
            m
        }
    }

    impl Bus for Modelo {
        fn leer(&mut self, f: u64) -> Option<u32> {
            if f == RC + EXT_CFG_INDEX {
                return Some(self.indice);
            }
            if (RC + EXT_CFG_DATA..RC + EXT_CFG_DATA + 0x1000).contains(&f) {
                return Some(if self.indice == 1 << 20 { *self.rp1.get(&(f - RC - EXT_CFG_DATA)).unwrap_or(&0) } else { u32::MAX });
            }
            if (VENTANA..VENTANA + 0x4000_0000).contains(&f) && !self.regs.contains_key(&f) {
                return Some(0);
            }
            if !(RC..RC + 0x9310).contains(&f) && !(VENTANA..VENTANA + 0x4000_0000).contains(&f) {
                return None;
            }
            Some(*self.regs.get(&f).unwrap_or(&0))
        }

        fn escribir(&mut self, f: u64, v: u32) {
            self.escrituras.push((f, v));
            if f == RC + EXT_CFG_INDEX {
                self.indice = v;
            } else if (RC + EXT_CFG_DATA..RC + EXT_CFG_DATA + 0x1000).contains(&f) && self.indice == 1 << 20 {
                let o = f - RC - EXT_CFG_DATA;
                let v = self.mascaras.get(&o).map_or(v, |m| v & m);
                self.rp1.insert(o, v);
            } else {
                self.regs.insert(f, v);
            }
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
            salida: Some((0, VENTANA, 0xFFFF_FFFC)),
            entrada: Some((0x10_0000_0000, 0, 0x10_0000_0000)),
            entradas: [Some((0, VENTANA, 0x40_0000)), Some((0x10_0000_0000, 0, 0x10_0000_0000)), Some((0xFF_FFFF_F000, 0x10_0013_0000, 0x1000)), None],
            rp1: Some((0xC0_4000_0000, 0)),
            usb: [Some(0xC0_4020_0000), Some(0xC0_4030_0000)],
            puente: None,
            gem: None,
            mac: None,
        }
    }

    #[test]
    fn todo_bien() {
        let mut m = Modelo::nuevo();
        let mut p = Pantalla::default();
        let r = examinar(&mut m, &datos(), &mut p).expect("debería llegar al USB");
        assert_eq!(r, Resultado { usb: [Some(VENTANA + 0x20_0000), Some(VENTANA + 0x30_0000)], dma: 0x10_0000_0000, gem: None, serie: VENTANA + 0x3_0000 });
        for l in [P_PCIE, P_VENTANAS, P_RP1, P_USB0, P_USB1] {
            assert_eq!(p.panel[&l].0, Some(true), "línea {}: {}", l, p.panel[&l].1);
        }
        assert!(p.panel[&P_PCIE].1.contains("Gen2 x4"), "{}", p.panel[&P_PCIE].1);
        assert!(p.panel[&P_RP1].1.contains("1de4:0001"), "{}", p.panel[&P_RP1].1);
        assert!(p.panel[&P_RP1].1.contains("orden 0x6 (DashOS)") && p.panel[&P_RP1].1.contains("BAR1 0x0 (firmware)"), "{}", p.panel[&P_RP1].1);
        for l in p.panel.values() {
            assert!(l.1.chars().count() <= 104, "línea larga para el panel: {}", l.1);
        }
        assert!(p.panel[&P_USB0].1.contains("xHCI 1.10, 2 puertos, 64 bits, scratch 0"), "{}", p.panel[&P_USB0].1);
        assert!(p.panel[&P_USB0].1.contains("p1 vacío p2 algo"), "{}", p.panel[&P_USB0].1);
        // Solo se escribió el índice y la orden del RP1 (memoria y bus maestro).
        assert_eq!(m.escrituras, [(RC + EXT_CFG_INDEX, 1 << 20), (RC + EXT_CFG_DATA + 4, 6)]);
    }

    #[test]
    fn enlace_caido_no_toca_nada() {
        let mut m = Modelo::nuevo();
        m.regs.insert(RC + PCIE_STATUS, 0x80);
        let mut p = Pantalla::default();
        assert!(examinar(&mut m, &datos(), &mut p).is_none());
        assert!(p.panel[&P_PCIE].1.contains("CAÍDO") && p.panel[&P_PCIE].1.contains("pciex4_reset=0"));
        assert!(m.escrituras.is_empty());
    }

    #[test]
    fn sin_controlador() {
        let mut m = Modelo::nuevo();
        let mut d = datos();
        d.rc = 0x10_0099_0000;
        let mut p = Pantalla::default();
        assert!(examinar(&mut m, &d, &mut p).is_none());
        assert_eq!(p.panel[&P_PCIE].0, Some(false));
        assert!(m.escrituras.is_empty());
    }

    #[test]
    fn indice_raro_no_se_escribe() {
        let mut m = Modelo::nuevo();
        m.indice = 0xDEAD_BEEF;
        let mut p = Pantalla::default();
        assert!(examinar(&mut m, &datos(), &mut p).is_none());
        assert!(p.panel[&P_RP1].1.contains("no se toca"));
        assert!(m.escrituras.is_empty());
    }

    #[test]
    fn otro_aparato_no_se_toca() {
        let mut m = Modelo::nuevo();
        m.rp1.insert(0, 0x1234_8086);
        let mut p = Pantalla::default();
        assert!(examinar(&mut m, &datos(), &mut p).is_none());
        assert_eq!(m.escrituras, [(RC + EXT_CFG_INDEX, 1 << 20)]);
    }

    #[test]
    fn ventana_de_entrada_cerrada_se_abre() {
        let mut m = Modelo::nuevo();
        m.regs.insert(RC + bar_rc(2), 0);
        let mut p = Pantalla::default();
        assert!(examinar(&mut m, &datos(), &mut p).is_some());
        assert_eq!(p.panel[&P_VENTANAS].0, Some(true), "{}", p.panel[&P_VENTANAS].1);
        assert!(p.panel[&P_VENTANAS].1.contains("(DashOS)"));
        assert_eq!(m.regs[&(RC + bar_rc(2))], 21);
    }

    /// Como lo dejó el firmware en la placa (2026-12-12): sin buses, la salida 0 en CPU 0x1C_0000_0000 → PCI
    /// 0x8000_0000, la entrada 2 en PCI 0 y 64 GB, la entrada 3 abierta (otra) y el RP1 sin colocar ni encender.
    #[test]
    fn como_lo_deja_el_firmware() {
        let mut m = Modelo::nuevo();
        m.regs.insert(RC + 0x18, 0);
        m.regs.insert(RC + WIN0_LO, 0x8000_0000);
        m.regs.insert(RC + WIN0_BASE_LIMIT, 0x7FF0_0000);
        m.regs.insert(RC + WIN0_BASE_HI, 0x1C);
        m.regs.insert(RC + WIN0_LIMIT_HI, 0x1C);
        m.regs.insert(RC + bar_rc(1), 0);
        m.regs.insert(RC + bar_remap(1), 0);
        m.regs.insert(RC + bar_remap(1) + 4, 0);
        m.regs.insert(RC + bar_rc(2), 21);
        m.regs.insert(RC + bar_rc(2) + 4, 0);
        m.regs.insert(RC + bar_rc(3), 0x1C);
        m.regs.insert(RC + bar_remap(3), 0x1001);
        m.rp1.insert(0x04, 0);
        m.rp1.insert(0x14, 0);
        m.rp1.insert(0x18, 0);
        let mut p = Pantalla::default();
        let r = examinar(&mut m, &datos(), &mut p).expect("DashOS lo pone todo y llega al USB");
        assert_eq!(r.usb, [Some(VENTANA + 0x20_0000), Some(VENTANA + 0x30_0000)]);
        for l in [P_PCIE, P_VENTANAS, P_RP1, P_USB0, P_USB1] {
            assert_eq!(p.panel[&l].0, Some(true), "línea {}: {}", l, p.panel[&l].1);
            assert!(p.panel[&l].1.chars().count() <= 104, "línea larga para el panel: {}", p.panel[&l].1);
        }
        assert_eq!(m.regs[&(RC + 0x18)], 0x0001_0100);
        assert_eq!(m.regs[&(RC + bar_rc(3))] & 0x1F, 0, "la entrada 3 (la del MIP, o lo que haya) se cierra");
        assert_eq!(m.regs[&(RC + bar_remap(3))] & 1, 0);
        // Las BAR: la de periféricos en 0, la de 64 KB detrás, la de 16 KB después; memoria y bus maestro, encendidos.
        assert_eq!((m.rp1[&0x14], m.rp1[&0x18], m.rp1[&0x10], m.rp1[&0x04] & 6), (0, 0x40_0000, 0x41_0000, 6));
        assert!(p.panel[&P_PCIE].1.contains("bus 1 (DashOS)"), "{}", p.panel[&P_PCIE].1);
        assert!(p.panel[&P_RP1].1.contains("BAR1 0x0 (DashOS)"), "{}", p.panel[&P_RP1].1);
        // Las BAR se movieron con la memoria apagada.
        let apagar = m.escrituras.iter().position(|e| *e == (RC + EXT_CFG_DATA + 4, 0)).expect("orden a 0");
        let mover = m.escrituras.iter().position(|e| e.0 == RC + EXT_CFG_DATA + 0x14).unwrap();
        assert!(apagar < mover);
    }

    #[test]
    fn entrada_del_arbol_que_no_vale() {
        let mut m = Modelo::nuevo();
        let mut d = datos();
        d.entradas[1] = Some((0x10_0000_0000, 0, 3 << 30));
        let mut p = Pantalla::default();
        assert!(examinar(&mut m, &d, &mut p).is_none());
        assert_eq!(p.panel[&P_VENTANAS].0, Some(false));
        assert!(m.escrituras.is_empty());
    }

    #[test]
    fn bar1_en_otro_sitio() {
        let mut m = Modelo::nuevo();
        m.rp1.insert(0x14, 0x0100_0000);
        m.regs.insert(VENTANA + 0x0100_0000, 0x1234);
        m.regs.insert(VENTANA + 0x0120_0000, 0x0110_0020);
        m.regs.insert(VENTANA + 0x0120_0004, 0x0200_0040);
        m.regs.insert(VENTANA + 0x0120_0010, 1);
        let mut p = Pantalla::default();
        let r = examinar(&mut m, &datos(), &mut p).unwrap();
        assert_eq!(r.usb[0], Some(VENTANA + 0x0120_0000));
        assert_eq!(r.usb[1], None);
        assert_eq!(p.panel[&P_USB1].0, Some(false));
    }

    #[test]
    fn hard_debug_y_puente_de_la_2712() {
        // HARD_DEBUG en 0x4304 y el reinicio del puente por su controlador (aquí, un banco falso dentro del modelo).
        let mut m = Modelo::nuevo();
        m.regs.insert(RC + 0x4304, 0xABC);
        m.regs.insert(RC + 0x100 + 0x18 + 8, 1 << 12);
        let mut d = datos();
        d.puente = Some((RC + 0x100, 44));
        let mut p = Pantalla::default();
        assert!(examinar(&mut m, &d, &mut p).is_some());
        assert!(p.registro[0].contains("puente en reinicio sí") && p.registro[0].contains("HARD_DEBUG 0xabc"), "{}", p.registro[0]);
    }

    #[test]
    fn tamanos() {
        assert_eq!(tamano_ventana(21), 64 << 30);
        assert_eq!(tamano_ventana(15), 1 << 30);
        assert_eq!(tamano_ventana(0x1C), 4096);
        assert_eq!(tamano_ventana(0), 0);
    }
}
