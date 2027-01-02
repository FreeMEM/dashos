// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was not
// distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! El controlador de la red con cable de la Raspberry Pi 5: el GEM de Cadence del RP1, con un PHY BCM54213PE en la
//! dirección 1 del MDIO, en RGMII (lo pidió el usuario, 2026-12-12). Los registros y los descriptores salen de
//! `sys/dev/cadence/if_cgem_hw.h` y del arranque de `if_cgem.c` de FreeBSD (BSD-2-Clause, Thomas Skibo), y el PHY, de
//! los registros normales de la cláusula 22 (IEEE 802.3). Nada de Linux.
//!
//! El kernel (`rp1.rs`) saca al PHY de su reinicio (la GPIO 32 del RP1) y deja en la dirección 1 del GEM la MAC que
//! pone el firmware en el árbol. Llaves: la 1, el permiso DMA (con el desplazamiento de bus del PCIe del RP1); la 2,
//! los registros del GEM; la 3, si está, el canal "red" (el servicio). Sin interrupción: mira los anillos cada 2 ms.
//!
//! Hacia el servicio, lo mismo que `rtl-red` y `virtio-red`: `TARJETA` con la MAC, la memoria de las tramas y un canal
//! suyo; `TRAMAS` cuando mueve algo. Sin el canal "red" (el diagnóstico de la Pi 5), se prueba solo: espera al enlace,
//! pide una dirección por DHCP y dice si contestan.
//!
//! Descriptores de 16 bytes (direcciones de 64 bits): una cola de recibir de 64 búferes de 2 KB y una de enviar de 32.
//! Sin sumas de comprobación por el aparato. Toda la multidifusión (filtra el servicio). El GEM quita el CRC al recibir
//! y lo pone al enviar.

#![no_std]
#![no_main]

use core::ptr::{read_volatile, write_volatile};
use dashos::println;
use dashos::protocolo::red as p;

dashos::programa!(principal);

const VA: usize = 0x10_0000_0000;
const VA_DMA: usize = 0x30_0000_0000;
const VA_TRAMAS: usize = 0x40_0000_0000;

// La memoria DMA: los dos anillos y los búferes.
const N_RX: usize = 64;
const N_TX: usize = 32;
const DESC: usize = 16;
const BUFER: usize = 2048;
const M_RX: usize = 0;
const M_TX: usize = M_RX + N_RX * DESC;
const M_RX_BUF: usize = 0x1000;
const M_TX_BUF: usize = M_RX_BUF + N_RX * BUFER;
const TAM_DMA: usize = M_TX_BUF + N_TX * BUFER;

const RANURAS_RX: usize = 64;
const RANURAS_TX: usize = 32;
const TAM_TRAMAS: usize = 64 + (RANURAS_RX + RANURAS_TX) * p::RANURA;

// Registros (if_cgem_hw.h).
const NET_CTRL: usize = 0x000;
const NET_CFG: usize = 0x004;
const NET_STAT: usize = 0x008;
const DMA_CFG: usize = 0x010;
const TX_STAT: usize = 0x014;
const RX_QBAR: usize = 0x018;
const TX_QBAR: usize = 0x01C;
const RX_STAT: usize = 0x020;
const INTR_DIS: usize = 0x02C;
const PHY_MAINT: usize = 0x034;
const HASH_BOT: usize = 0x080;
const HASH_TOP: usize = 0x084;
const SPEC_ADDR_BAJA: usize = 0x088;
const SPEC_ADDR_ALTA: usize = 0x08C;
const MODULE_ID: usize = 0x0FC;
const TX_QBAR_HI: usize = 0x4C8;
const RX_QBAR_HI: usize = 0x4D4;

const CTRL_START_TX: u32 = 1 << 9;
const CTRL_CLR_STATS: u32 = 1 << 5;
const CTRL_MGMT: u32 = 1 << 4;
const CTRL_TX_EN: u32 = 1 << 3;
const CTRL_RX_EN: u32 = 1 << 2;

const CFG_DBUS_MASCARA: u32 = 3 << 21;
const CFG_MDC_MASCARA: u32 = 7 << 18;
const CFG_FCS_REMOVE: u32 = 1 << 17;
const CFG_GIGE: u32 = 1 << 10;
const CFG_1536: u32 = 1 << 8;
const CFG_MULTI_HASH: u32 = 1 << 6;
const CFG_FULL_DUPLEX: u32 = 1 << 1;
const CFG_SPEED100: u32 = 1 << 0;

const DMA_ADDR64: u32 = 1 << 30;
const DMA_DISC_NO_AHB: u32 = 1 << 24;
const DMA_TX_PKTBUF: u32 = 1 << 10;
const DMA_RX_PKTBUF_8K: u32 = 3 << 8;
const DMA_BURST16: u32 = 16;

const STAT_PHY_IDLE: u32 = 1 << 2;

// Descriptores: recibir, en la palabra 0 la dirección con `OWN` (lleno por el aparato) y `WRAP`; enviar, en la 1
// `USED` (del programa), `WRAP`, `LAST` y el largo. La palabra 2, la parte alta de la dirección.
const RX_OWN: u32 = 1 << 0;
const RX_WRAP: u32 = 1 << 1;
const RX_SOF: u32 = 1 << 14;
const RX_EOF: u32 = 1 << 15;
const RX_LARGO: u32 = 0x1FFF;
const TX_USED: u32 = 1 << 31;
const TX_WRAP: u32 = 1 << 30;
const TX_ERRORES: u32 = (1 << 29) | (1 << 27) | (1 << 26);
const TX_LAST: u32 = 1 << 15;

const PHY: u32 = 1;

const M_SERVICIO: u64 = 2;

fn r32(off: usize) -> u32 {
    unsafe { read_volatile((VA + off) as *const u32) }
}
fn w32(off: usize, v: u32) {
    unsafe { write_volatile((VA + off) as *mut u32, v) }
}
fn dma32(off: usize) -> u32 {
    u32::from_le(unsafe { read_volatile((VA_DMA + off) as *const u32) })
}
fn poner32(off: usize, v: u32) {
    unsafe { write_volatile((VA_DMA + off) as *mut u32, v.to_le()) }
}
fn tramas(i: usize) -> u32 {
    unsafe { read_volatile((VA_TRAMAS + 4 * i) as *const u32) }
}
fn poner_tramas(i: usize, v: u32) {
    unsafe { write_volatile((VA_TRAMAS + 4 * i) as *mut u32, v) }
}
fn sumar(i: usize) {
    poner_tramas(i, tramas(i).wrapping_add(1));
}

/// Un registro del PHY por el MDIO (cláusula 22): leer (`v` None) o escribir. `None` si no acaba en 10 ms.
fn mdio(reg: u32, v: Option<u16>) -> Option<u16> {
    let op = if v.is_some() { 1 << 28 } else { 2 << 28 };
    w32(PHY_MAINT, 1 << 30 | op | PHY << 23 | reg << 18 | 2 << 16 | v.unwrap_or(0) as u32);
    let fin = dashos::ahora_us() + 10_000;
    // Que deje de estar libre y vuelva a estarlo.
    for _ in 0..8 {
        let _ = r32(NET_STAT);
    }
    while dashos::ahora_us() < fin {
        if r32(NET_STAT) & STAT_PHY_IDLE != 0 {
            return Some((r32(PHY_MAINT) & 0xFFFF) as u16);
        }
    }
    None
}

/// El enlace según el PHY: (Mb/s, dúplex), o None si no hay.
fn enlace() -> Option<(u32, bool)> {
    let _ = mdio(1, None);
    let bmsr = mdio(1, None)?;
    if bmsr & (1 << 2) == 0 || bmsr & (1 << 5) == 0 {
        return None;
    }
    // 1000BASE-T: lo que anunciamos (reg 9) y lo que anuncia el otro (reg 10, dos bits más arriba).
    let (anuncio1000, otro1000) = (mdio(9, None).unwrap_or(0), mdio(10, None).unwrap_or(0));
    let comun1000 = anuncio1000 & (otro1000 >> 2);
    if comun1000 & (1 << 9) != 0 {
        return Some((1000, true));
    }
    if comun1000 & (1 << 8) != 0 {
        return Some((1000, false));
    }
    let comun = mdio(4, None).unwrap_or(0) & mdio(5, None).unwrap_or(0);
    Some(if comun & (1 << 8) != 0 {
        (100, true)
    } else if comun & (1 << 7) != 0 {
        (100, false)
    } else if comun & (1 << 6) != 0 {
        (10, true)
    } else {
        (10, false)
    })
}

/// La configuración de la red con la velocidad del enlace (lo demás, como lo dejó `arrancar`).
fn poner_velocidad(cfg: u32, mbs: u32, duplex: bool) {
    let mut c = cfg & !(CFG_GIGE | CFG_SPEED100 | CFG_FULL_DUPLEX);
    if mbs == 1000 {
        c |= CFG_GIGE;
    } else if mbs == 100 {
        c |= CFG_SPEED100;
    }
    if duplex {
        c |= CFG_FULL_DUPLEX;
    }
    w32(NET_CFG, c);
}

/// Los anillos vacíos: los de recibir, del aparato; los de enviar, del programa.
fn preparar_anillos(bus: u64) {
    for i in 0..N_RX {
        let d = M_RX + i * DESC;
        let b = bus + (M_RX_BUF + i * BUFER) as u64;
        let wrap = if i == N_RX - 1 { RX_WRAP } else { 0 };
        poner32(d + 4, 0);
        poner32(d + 8, (b >> 32) as u32);
        poner32(d + 12, 0);
        dashos::barrera::total();
        poner32(d, b as u32 & !3 | wrap);
    }
    for i in 0..N_TX {
        let d = M_TX + i * DESC;
        let b = bus + (M_TX_BUF + i * BUFER) as u64;
        let wrap = if i == N_TX - 1 { TX_WRAP } else { 0 };
        poner32(d, b as u32);
        poner32(d + 8, (b >> 32) as u32);
        poner32(d + 12, 0);
        poner32(d + 4, TX_USED | wrap);
    }
    dashos::barrera::total();
}

/// Devolver el descriptor de recibir `i` al aparato: la dirección sin `OWN`.
fn devolver_rx(i: usize) {
    let d = M_RX + i * DESC;
    poner32(d + 4, 0);
    dashos::barrera::total();
    poner32(d, dma32(d) & !RX_OWN);
}

/// El arranque (cgem_reset y cgem_config de FreeBSD): todo parado y borrado, la configuración, la DMA, los anillos y la
/// MAC; luego recibir y enviar. Devuelve la configuración de la red, sin la velocidad.
fn arrancar(bus: u64, mac: &[u8; 6]) -> u32 {
    let anterior = r32(NET_CFG);
    w32(NET_CTRL, 0);
    w32(NET_CTRL, CTRL_CLR_STATS);
    w32(TX_STAT, 0x1FF);
    w32(RX_STAT, 0xF);
    w32(INTR_DIS, 0x7FF_FEFF);
    w32(TX_QBAR, 0);
    w32(RX_QBAR, 0);
    // El ancho del bus y el divisor del MDC, los del firmware (el MDIO ya contestaba así); todo el multicast por la tabla.
    let cfg = anterior & (CFG_DBUS_MASCARA | CFG_MDC_MASCARA) | CFG_FCS_REMOVE | CFG_1536 | CFG_MULTI_HASH;
    w32(NET_CFG, cfg);
    w32(HASH_BOT, u32::MAX);
    w32(HASH_TOP, u32::MAX);
    w32(DMA_CFG, (BUFER as u32 / 64) << 16 | DMA_RX_PKTBUF_8K | DMA_TX_PKTBUF | DMA_BURST16 | DMA_ADDR64 | DMA_DISC_NO_AHB);
    preparar_anillos(bus);
    let (rx, tx) = (bus + M_RX as u64, bus + M_TX as u64);
    w32(RX_QBAR_HI, (rx >> 32) as u32);
    w32(TX_QBAR_HI, (tx >> 32) as u32);
    w32(RX_QBAR, rx as u32);
    w32(TX_QBAR, tx as u32);
    w32(SPEC_ADDR_BAJA, u32::from_le_bytes([mac[0], mac[1], mac[2], mac[3]]));
    w32(SPEC_ADDR_ALTA, u32::from_le_bytes([mac[4], mac[5], 0, 0]));
    w32(NET_CTRL, CTRL_MGMT | CTRL_TX_EN | CTRL_RX_EN);
    cfg
}

fn mac_valida(m: &[u8; 6]) -> bool {
    m[0] & 1 == 0 && m.iter().any(|&b| b != 0)
}

/// Lo que va y viene por los anillos.
struct Anillos {
    bus: u64,
    rx_sig: usize,
    tx_cola: usize,
    tx_limpio: usize,
    partida: bool,
    tx_errores: u64,
}

impl Anillos {
    /// Las tramas recibidas, a `dar` (con sus bytes), y los descriptores de vuelta al aparato.
    fn recibir(&mut self, dar: &mut dyn FnMut(&[u8])) {
        for _ in 0..N_RX {
            let d = M_RX + self.rx_sig * DESC;
            let w0 = dma32(d);
            if w0 & RX_OWN == 0 {
                break;
            }
            dashos::barrera::lecturas();
            let w1 = dma32(d + 4);
            let entera = w1 & RX_SOF != 0 && w1 & RX_EOF != 0;
            if self.partida || !entera {
                self.partida = w1 & RX_EOF == 0;
            } else {
                let largo = ((w1 & RX_LARGO) as usize).min(BUFER);
                let datos = unsafe { core::slice::from_raw_parts((VA_DMA + M_RX_BUF + self.rx_sig * BUFER) as *const u8, largo) };
                dar(datos);
            }
            devolver_rx(self.rx_sig);
            self.rx_sig = (self.rx_sig + 1) % N_RX;
        }
    }

    /// Libera los de enviar que el aparato ya devolvió.
    fn limpiar(&mut self) {
        while self.tx_limpio != self.tx_cola {
            let w1 = dma32(M_TX + self.tx_limpio * DESC + 4);
            if w1 & TX_USED == 0 {
                break;
            }
            if w1 & TX_ERRORES != 0 {
                self.tx_errores += 1;
                if self.tx_errores == 1 {
                    println!("  [gem-red] error al enviar una trama ({:#010x})", w1);
                }
            }
            self.tx_limpio = (self.tx_limpio + 1) % N_TX;
        }
    }

    /// Pone una trama en el anillo de enviar (sin el timbre). Falso si no cabe.
    fn poner(&mut self, trama: &[u8]) -> bool {
        if (self.tx_cola + 1) % N_TX == self.tx_limpio || trama.len() > p::MAX_TRAMA {
            return false;
        }
        let i = self.tx_cola;
        let dest = VA_DMA + M_TX_BUF + i * BUFER;
        unsafe { core::ptr::copy_nonoverlapping(trama.as_ptr(), dest as *mut u8, trama.len()) };
        let largo = trama.len().max(60);
        if trama.len() < largo {
            unsafe { core::ptr::write_bytes((dest + trama.len()) as *mut u8, 0, largo - trama.len()) };
        }
        let d = M_TX + i * DESC;
        let b = self.bus + (M_TX_BUF + i * BUFER) as u64;
        poner32(d, b as u32);
        poner32(d + 8, (b >> 32) as u32);
        dashos::barrera::total();
        let wrap = if i == N_TX - 1 { TX_WRAP } else { 0 };
        poner32(d + 4, wrap | TX_LAST | largo as u32);
        self.tx_cola = (i + 1) % N_TX;
        true
    }

    fn timbre(&self) {
        dashos::barrera::total();
        w32(NET_CTRL, CTRL_MGMT | CTRL_TX_EN | CTRL_RX_EN | CTRL_START_TX);
    }
}

/// Mira el enlace y, si cambió, lo dice y pone la velocidad. Devuelve si hay enlace.
fn mirar_enlace(cfg: u32, actual: &mut Option<(u32, bool)>) -> bool {
    let e = enlace();
    if e != *actual {
        *actual = e;
        match e {
            Some((mbs, duplex)) => {
                poner_velocidad(cfg, mbs, duplex);
                println!("  [gem-red] enlace arriba: {} Mb/s, {}", mbs, if duplex { "dúplex" } else { "semidúplex" });
            }
            None => println!("  [gem-red] enlace abajo"),
        }
    }
    e.is_some()
}

fn principal() -> u64 {
    println!("  [gem-red] arranca");
    if dashos::registros_proyectar(2, VA) != 0 {
        println!("  [gem-red] sin registros");
        return 1;
    }
    let modulo = r32(MODULE_ID);
    if modulo == u32::MAX || modulo == 0 {
        println!("  [gem-red] el GEM no contesta (MODULE_ID {:#x})", modulo);
        return 2;
    }
    let (baja, alta) = (r32(SPEC_ADDR_BAJA).to_le_bytes(), r32(SPEC_ADDR_ALTA).to_le_bytes());
    let mut mac = [baja[0], baja[1], baja[2], baja[3], alta[0], alta[1]];
    if !mac_valida(&mac) {
        let mut a = [0u8; 6];
        dashos::azar(&mut a);
        mac = [(a[0] & 0xFC) | 0x02, a[1], a[2], a[3], a[4], a[5]];
        println!("  [gem-red] sin dirección MAC del firmware; se usa una local");
    }
    // El MDIO necesita el puerto de gestión encendido.
    w32(NET_CTRL, r32(NET_CTRL) | CTRL_MGMT);
    let (id1, id2) = (mdio(2, None), mdio(3, None));
    let (Some(id1), Some(id2)) = (id1, id2) else {
        println!("  [gem-red] el MDIO no contesta");
        return 2;
    };
    println!("  [gem-red] el MDIO contesta: PHY {:04x}:{:04x}", id1, id2);
    let (mem_dma, bus) = dashos::memoria_dma(1, TAM_DMA);
    if mem_dma <= 0 || dashos::memoria_proyectar(mem_dma as u32, VA_DMA, true) != 0 {
        println!("  [gem-red] sin memoria DMA");
        return 3;
    }
    for i in (0..TAM_DMA).step_by(4) {
        poner32(i, 0);
    }
    let cfg = arrancar(bus, &mac);
    println!(
        "  [gem-red] GEM {:#x}, PHY {:04x}:{:04x}; MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}; DMA en el bus {:#x}",
        modulo, id1, id2, mac[0], mac[1], mac[2], mac[3], mac[4], mac[5], bus
    );
    let mut a = Anillos { bus, rx_sig: 0, tx_cola: 0, tx_limpio: 0, partida: false, tx_errores: 0 };
    let mut estado = None;

    // Sin el servicio (llave 3), la prueba sola.
    let existe = |k: u32| {
        let copia = dashos::llave_duplicar(k, dashos::LEER, 0);
        if copia > 0 {
            dashos::cerrar(copia as u32);
        }
        copia > 0
    };
    if !existe(3) {
        return prueba(&mut a, cfg, &mac, &mut estado);
    }
    let servicio = 3u32;

    let mem = dashos::memoria_crear(TAM_TRAMAS);
    if (mem as i32) <= 0 || dashos::memoria_proyectar(mem, VA_TRAMAS, true) != 0 {
        println!("  [gem-red] sin memoria para las tramas");
        return 4;
    }
    poner_tramas(p::T_RANURAS_RX, RANURAS_RX as u32);
    poner_tramas(p::T_RANURAS_TX, RANURAS_TX as u32);
    let (lee, escribe) = dashos::canal_crear();
    let para_servicio = dashos::llave_duplicar(escribe, dashos::ESCRIBIR | dashos::TRANSFERIR, M_SERVICIO);
    let copia = dashos::llave_duplicar(mem, dashos::LEER | dashos::ESCRIBIR | dashos::TRANSFERIR, 0);
    let mut hola = [0u8; 12];
    hola[..4].copy_from_slice(&p::TARJETA.to_le_bytes());
    hola[4..10].copy_from_slice(&mac);
    if para_servicio <= 0 || copia <= 0 || dashos::canal_pedir(servicio, &hola, &[copia as u32, para_servicio as u32]) != 0 {
        // Sin servicio que la reciba (el diagnóstico de la Pi 5 no lo tiene): la prueba sola.
        println!("  [gem-red] el servicio no recibe la tarjeta: la prueba sola");
        return prueba(&mut a, cfg, &mac, &mut estado);
    }
    let mut proxima_mirada = 0u64;
    let mut buf = [0u8; 16];
    let mut ll = [0u32; 8];
    loop {
        let (n, k, _) = dashos::canal_leer_plazo(lee, &mut buf, &mut ll, 2_000);
        let k = if n >= 0 { k.min(ll.len()) } else { 0 };
        ll[..k].iter().for_each(|&l| {
            dashos::cerrar(l);
        });
        let ahora = dashos::ahora_us();
        if ahora >= proxima_mirada {
            proxima_mirada = ahora + 1_000_000;
            mirar_enlace(cfg, &mut estado);
        }
        let mut movido = false;
        a.recibir(&mut |datos| {
            sumar(p::T_RECIBIDAS);
            if datos.len() < p::MIN_TRAMA {
                sumar(p::T_CORTAS);
                return;
            }
            if datos.len() > p::MAX_TRAMA {
                sumar(p::T_LARGAS);
                return;
            }
            let (escritas, leidas) = (tramas(p::T_RX_ESCRITAS), tramas(p::T_RX_LEIDAS));
            if escritas.wrapping_sub(leidas) as usize >= RANURAS_RX {
                sumar(p::T_SIN_SITIO);
                return;
            }
            let r = VA_TRAMAS + 64 + (escritas as usize % RANURAS_RX) * p::RANURA;
            unsafe { core::ptr::copy_nonoverlapping(datos.as_ptr(), (r + p::RANURA_DATOS) as *mut u8, datos.len()) };
            unsafe { write_volatile(r as *mut u32, datos.len() as u32) };
            dashos::barrera::total();
            poner_tramas(p::T_RX_ESCRITAS, escritas.wrapping_add(1));
            movido = true;
        });
        a.limpiar();
        let mut puestos = false;
        loop {
            let (escritas, leidas) = (tramas(p::T_TX_ESCRITAS), tramas(p::T_TX_LEIDAS));
            if escritas == leidas {
                break;
            }
            if escritas.wrapping_sub(leidas) as usize > RANURAS_TX {
                sumar(p::T_TX_MALAS);
                poner_tramas(p::T_TX_LEIDAS, escritas);
                movido = true;
                break;
            }
            dashos::barrera::total();
            let r = VA_TRAMAS + 64 + (RANURAS_RX + leidas as usize % RANURAS_TX) * p::RANURA;
            let largo = unsafe { read_volatile(r as *const u32) } as usize;
            if (p::MIN_TRAMA..=p::MAX_TRAMA).contains(&largo) {
                let trama = unsafe { core::slice::from_raw_parts((r + p::RANURA_DATOS) as *const u8, largo) };
                if !a.poner(trama) {
                    break;
                }
                sumar(p::T_ENVIADAS);
                puestos = true;
            } else {
                sumar(p::T_TX_MALAS);
            }
            poner_tramas(p::T_TX_LEIDAS, leidas.wrapping_add(1));
            movido = true;
        }
        if puestos || a.tx_limpio != a.tx_cola {
            a.timbre();
        }
        if movido {
            // Si la cola del servicio está llena, se pierde: el servicio mira las ranuras en cada vuelta.
            if dashos::canal_escribir(servicio, &p::TRAMAS.to_le_bytes(), &[]) == dashos::E_CERRADO {
                println!("  [gem-red] el servicio de red se fue; se para la tarjeta");
                w32(NET_CTRL, CTRL_MGMT);
                return 0;
            }
        }
    }
}

/// La prueba sola (sin el servicio): hasta 10 s de espera al enlace; luego un DHCPDISCOVER cada 2 s durante 12 s, y lo
/// que llega: cuántas tramas y si alguna es una oferta de DHCP para nosotros (con la dirección ofrecida).
fn prueba(a: &mut Anillos, cfg: u32, mac: &[u8; 6], estado: &mut Option<(u32, bool)>) -> u64 {
    let fin = dashos::ahora_us() + 10_000_000;
    while !mirar_enlace(cfg, estado) {
        if dashos::ahora_us() > fin {
            println!("  [gem-red] prueba: sin enlace en 10 s (¿cable?)");
            return 6;
        }
        dashos::dormir_us(500_000);
    }
    let xid: u32 = 0x4441_5348;
    let descubrir = dhcp_discover(mac, xid);
    let (mut recibidas, mut oferta) = (0u32, None);
    let fin = dashos::ahora_us() + 12_000_000;
    let mut proximo = 0u64;
    let mut enviadas = 0u32;
    while dashos::ahora_us() < fin && oferta.is_none() {
        let ahora = dashos::ahora_us();
        if ahora >= proximo {
            proximo = ahora + 2_000_000;
            a.limpiar();
            if a.poner(&descubrir) {
                a.timbre();
                enviadas += 1;
            }
        }
        a.recibir(&mut |d| {
            recibidas += 1;
            if let Some(ip) = oferta_dhcp(d, xid) {
                oferta = Some(ip);
            }
        });
        dashos::dormir_us(2_000);
    }
    a.limpiar();
    let tx = r32(TX_STAT);
    match oferta {
        Some(ip) => println!(
            "  [gem-red] prueba BIEN: DHCP ofrece {}.{}.{}.{} ({} enviadas, {} tramas recibidas)",
            ip[0], ip[1], ip[2], ip[3], enviadas, recibidas
        ),
        None => println!(
            "  [gem-red] prueba MAL: sin oferta de DHCP en 12 s ({} enviadas, {} errores al enviar, {} tramas recibidas; TX_STAT {:#x}, RX_STAT {:#x})",
            enviadas, a.tx_errores, recibidas, tx, r32(RX_STAT)
        ),
    }
    0
}

/// Un DHCPDISCOVER (RFC 2131) de difusión desde 0.0.0.0:68 a 255.255.255.255:67.
fn dhcp_discover(mac: &[u8; 6], xid: u32) -> [u8; 342] {
    let mut t = [0u8; 342];
    t[0..6].fill(0xFF);
    t[6..12].copy_from_slice(mac);
    t[12..14].copy_from_slice(&[0x08, 0x00]);
    // IPv4: 20 bytes, UDP, TTL 64, de 0.0.0.0 a 255.255.255.255.
    let ip = &mut t[14..34];
    ip[0] = 0x45;
    let total = (342 - 14) as u16;
    ip[2..4].copy_from_slice(&total.to_be_bytes());
    ip[8] = 64;
    ip[9] = 17;
    ip[16..20].fill(0xFF);
    let mut suma = 0u32;
    for k in (0..20).step_by(2) {
        suma += u16::from_be_bytes([ip[k], ip[k + 1]]) as u32;
    }
    while suma > 0xFFFF {
        suma = (suma & 0xFFFF) + (suma >> 16);
    }
    ip[10..12].copy_from_slice(&(!(suma as u16)).to_be_bytes());
    // UDP sin suma (vale 0 en IPv4).
    let udp = &mut t[34..42];
    udp[0..2].copy_from_slice(&68u16.to_be_bytes());
    udp[2..4].copy_from_slice(&67u16.to_be_bytes());
    udp[4..6].copy_from_slice(&((342 - 34) as u16).to_be_bytes());
    let b = &mut t[42..];
    b[0] = 1;
    b[1] = 1;
    b[2] = 6;
    b[4..8].copy_from_slice(&xid.to_be_bytes());
    b[10] = 0x80;
    b[28..34].copy_from_slice(mac);
    b[236..240].copy_from_slice(&[99, 130, 83, 99]);
    b[240..243].copy_from_slice(&[53, 1, 1]);
    b[243..249].copy_from_slice(&[55, 4, 1, 3, 6, 15]);
    b[249] = 255;
    t
}

/// Si `d` es una respuesta de DHCP (UDP de 67 a 68, op 2) con nuestro `xid`: la dirección que ofrece.
fn oferta_dhcp(d: &[u8], xid: u32) -> Option<[u8; 4]> {
    if d.len() < 42 + 240 || d[12..14] != [0x08, 0x00] || d[14] >> 4 != 4 || d[23] != 17 {
        return None;
    }
    let ihl = ((d[14] & 0xF) as usize) * 4;
    let u = 14 + ihl;
    if d.len() < u + 8 + 240 || d[u..u + 2] != 67u16.to_be_bytes() || d[u + 2..u + 4] != 68u16.to_be_bytes() {
        return None;
    }
    let b = &d[u + 8..];
    (b[0] == 2 && b[4..8] == xid.to_be_bytes()).then(|| [b[16], b[17], b[18], b[19]])
}
