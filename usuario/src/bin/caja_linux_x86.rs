//! La caja Linux de x86-64 (L1 de `docs/CAJA_LINUX_X86_LOOP.md`): Arch Linux de x86-64 en una máquina del hipervisor de
//! x86 (`base/x86_64/hiper.rs`), con sus ventanas en el escritorio de DashOS por el puente de Wayland, como la de ARM
//! (`caja_linux.rs`, H9).
//!
//! La máquina es la del dominio de x86 (`dominio_x86.rs` y `caja_vmm::x86`: el bzImage por el protocolo de 32 bits, la
//! tabla MP, el APIC local y el IOAPIC emulados, COM1 para `earlyprintk`), con los aparatos virtio-mmio de la caja de
//! ARM, que Linux encuentra por su línea de órdenes (`virtio_mmio.device=`):
//! - la consola (virtio-console, hvc0): cada línea, al registro con "linux: " delante;
//! - el disco (virtio-blk): la partición de la caja Linux en el disco, por el servicio "disco" (`disco_caja.rs`);
//! - vsock: el puente de Wayland (`puente_caja.rs`): los programas gráficos de Linux, en ventanas de DashOS.
//!
//! Una vCPU de momento (L3: varias). Acaba cuando Linux se apaga ("reboot: Power down") o la máquina muere.
//!
//! Llaves, por su nombre (`dashos::llaves`): "sistema" (la RAM y si hay hipervisor), "linux" (el bzImage, de solo
//! lectura) y los canales "ventanas", "disco", "sesiones" (el permiso de máquinas virtuales) y "red".

#![no_std]
#![no_main]

extern crate alloc;

#[allow(dead_code)]
#[path = "../ventana_cliente.rs"]
mod ventana_cliente;
#[allow(dead_code)]
#[path = "../puente_caja.rs"]
mod puente_caja;
#[allow(dead_code)]
#[path = "../disco_caja.rs"]
mod disco_caja;
#[path = "../dominio_x86.rs"]
mod dominio_x86;
#[path = "../red_caja.rs"]
mod red_caja;

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use caja_vmm::virtio::bloque::Bloque;
use caja_vmm::virtio::consola::{Consola, ExtremoConsola};
use caja_vmm::virtio::mmio::TransporteMmio;
use caja_vmm::virtio::vsock::Vsock;
use caja_vmm::x86::apic::Lapic;
use core::cell::{RefCell, UnsafeCell};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use dashos::println;
use disco_caja::{CuentasDisco, DiscoNvme};
use dominio_x86::{Dominio, Extra};

dashos::programa!(principal);
dashos::monton!();

/// Un dato que comparten los hilos de la caja, con su cerrojo (como en `caja_linux.rs`; lo usa `puente_caja`).
struct Compartida<T> {
    cerrojo: dashos::hilos::Cerrojo,
    dato: UnsafeCell<T>,
}

// SAFETY: `dato` solo se toca con el cerrojo tomado (`con`), y `con` no se anida.
unsafe impl<T> Sync for Compartida<T> {}

impl<T> Compartida<T> {
    const fn nueva(t: T) -> Self {
        Self { cerrojo: dashos::hilos::Cerrojo::nuevo(), dato: UnsafeCell::new(t) }
    }

    fn con<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        self.cerrojo.tomar();
        // SAFETY: con el cerrojo tomado nadie más lo toca.
        let r = f(unsafe { &mut *self.dato.get() });
        self.cerrojo.soltar();
        r
    }
}

/// Lo que comparten la vCPU y los hilos que dejan algo para el invitado (el del puente de Wayland).
struct Compartido {
    /// Hay algo nuevo para el invitado: los aparatos tienen que mirar (`MaquinaX86::sondear`).
    aviso: AtomicBool,
    /// La llave de la vCPU (0 si no hay máquina): quien deja algo la patea, y ella lo mira.
    vcpu0: AtomicU32,
}

static COMPARTIDO: Compartido = Compartido { aviso: AtomicBool::new(false), vcpu0: AtomicU32::new(0) };

impl Compartido {
    fn avisar(&self) {
        self.aviso.store(true, Ordering::Release);
        let v = self.vcpu0.load(Ordering::Acquire);
        if v != 0 {
            dashos::maquina_patear(v);
        }
    }
}

/// Dónde se leen el bzImage y lo del sistema.
const VA_SISTEMA: usize = 0x1800_0000;
const VA_LINUX: usize = 0x2000_0000;
/// Los aparatos virtio-mmio: de 4 KB, seguidos desde aquí, cada uno con su pin del IOAPIC (de los de ISA que la tabla MP
/// lleva a sus pines, sin el 4 de COM1 ni el 8 del reloj del CMOS).
const VIRTIO: u64 = 0xD000_0000;
const PINES: [usize; 6] = [5, 6, 7, 9, 10, 11];
/// La línea de órdenes del kernel: la consola temprana por COM1 y la de verdad por hvc0, el disco como raíz, la frecuencia
/// del TSC (no la calibra) y los aparatos.
fn linea(aparatos: usize) -> String {
    let mut l = alloc::format!(
        "earlyprintk=serial,0x3f8,115200 console=hvc0 root=/dev/vda rw rootwait panic=-1 tsc_early_khz={} tsc=reliable printk.devkmsg=on",
        dashos::frecuencia() / 1000
    );
    for (k, pin) in PINES.iter().enumerate().take(aparatos) {
        l.push_str(&alloc::format!(" virtio_mmio.device=4K@{:#x}:{}", VIRTIO + 0x1000 * k as u64, pin));
    }
    l
}

/// Un objeto de memoria de datos, proyectado de solo lectura en `va`.
fn datos(llave: u32, va: usize) -> Option<&'static [u8]> {
    let tam = dashos::memoria_tamano(llave);
    if tam <= 0 || dashos::memoria_proyectar(llave, va, false) != 0 {
        return None;
    }
    // SAFETY: recién proyectado aquí, solo de lectura, `tam` bytes.
    Some(unsafe { core::slice::from_raw_parts(va as *const u8, tam as usize) })
}

/// Pide a `sesiones` el permiso de máquinas virtuales (como la caja de ARM): se reintenta hasta 60 s, porque `sesiones`
/// puede estar arrancando. La llave, o el estado.
fn pedir_permiso(sesiones: u32) -> Result<u32, i64> {
    let nombre = b"maquinas";
    let mut m = [0u8; 20];
    m[0..4].copy_from_slice(&dashos::protocolo::sesiones::SERVICIO.to_le_bytes());
    m[4..8].copy_from_slice(&(nombre.len() as u32).to_le_bytes());
    m[12..20].copy_from_slice(nombre);
    let hasta = dashos::ahora_us() + 60_000_000;
    let mut ultimo = -1;
    while dashos::ahora_us() < hasta {
        let (lectura, suyo) = dashos::canal_crear();
        if dashos::canal_escribir(sesiones, &m, &[suyo]) != 0 {
            dashos::cerrar(lectura);
            dashos::cerrar(suyo);
            dashos::dormir_us(200_000);
            continue;
        }
        let mut r = [0u8; 4];
        let mut ll = [0u32; 1];
        let (n, k, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut ll, 5_000_000);
        dashos::cerrar(lectura);
        if n == 4 && k == 1 && i32::from_le_bytes(r) == 0 {
            return Ok(ll[0]);
        }
        if k == 1 {
            dashos::cerrar(ll[0]);
        }
        ultimo = if n == 4 { i32::from_le_bytes(r) as i64 } else { n };
        if ultimo == -2 {
            break;
        }
    }
    Err(ultimo)
}

/// La consola del invitado (hvc0): cada línea, al registro. Sin entrada de momento (la terminal, después).
struct Registro {
    linea: Vec<u8>,
}

impl ExtremoConsola for Registro {
    fn salida(&mut self, datos: &[u8]) {
        for &b in datos {
            if b == b'\n' {
                let l = String::from_utf8_lossy(&self.linea).into_owned();
                println!("  [caja-linux] linux: {}", l.trim_end_matches('\r'));
                self.linea.clear();
            } else if self.linea.len() < 512 {
                self.linea.push(b);
            }
        }
    }
    fn hay_entrada(&self) -> bool {
        false
    }
    fn entrada(&mut self, _buf: &mut [u8]) -> usize {
        0
    }
}

// --- L5: los programas de Linux que pide DashOS (el dock), al agente del invitado ---
//
// La caja se apunta en `sesiones` (`ESCUCHAR_LANZAR`) con un canal que solo ella lee; por él le llegan los
// `LANZAR_LINUX` (el nombre de un .desktop). Un hilo los pasa a "abrir <id>" en la cola de la segunda consola (hvc1),
// que lee el agente del invitado (`dashos-agente`, de `caja_linux_invitado.py`), y avisa a la vCPU.

static ORDENES: Compartida<alloc::collections::VecDeque<u8>> = Compartida::nueva(alloc::collections::VecDeque::new());

struct PilaHilo(UnsafeCell<[u8; 32 << 10]>);
// SAFETY: solo la usa el hilo de las órdenes, que se crea una vez.
unsafe impl Sync for PilaHilo {}
static PILA_ORDENES: PilaHilo = PilaHilo(UnsafeCell::new([0; 32 << 10]));

/// Se apunta en `sesiones` y escucha en un hilo. Verdadero si escucha.
fn escuchar_programas(sesiones: u32) -> bool {
    use dashos::protocolo::sesiones as ps;
    let (lectura, escritura) = dashos::canal_crear();
    let (resp, vuelta) = dashos::canal_crear();
    if dashos::canal_escribir(sesiones, &ps::ESCUCHAR_LANZAR.to_le_bytes(), &[vuelta, escritura]) != 0 {
        for k in [lectura, escritura, resp, vuelta] {
            dashos::cerrar(k);
        }
        return false;
    }
    let mut b = [0u8; 4];
    let (n, _, _) = dashos::canal_leer_plazo(resp, &mut b, &mut [], 10_000_000);
    dashos::cerrar(resp);
    if n != 4 || i32::from_le_bytes(b) != 0 {
        dashos::cerrar(lectura);
        return false;
    }
    // SAFETY: solo se llama una vez; la pila es del hilo desde ahora.
    let pila = unsafe { &mut *PILA_ORDENES.0.get() };
    dashos::hilos::crear(hilo_ordenes, lectura as u64, pila, 0) >= 0
}

fn hilo_ordenes(lectura: u64) -> u64 {
    use dashos::protocolo::sesiones as ps;
    let mut b = [0u8; 8 + ps::MAX_PROGRAMA_LINUX];
    loop {
        let (n, _) = dashos::canal_leer(lectura as u32, &mut b, &mut []);
        if n == dashos::E_CERRADO {
            return 0;
        }
        if n < 8 || u32::from_le_bytes(b[0..4].try_into().unwrap()) != ps::LANZAR_LINUX {
            continue;
        }
        let nl = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
        let Some(id) = b.get(8..8 + nl).filter(|id| nl <= ps::MAX_PROGRAMA_LINUX && 8 + nl <= n as usize && !id.is_empty())
        else {
            continue;
        };
        if !id.iter().all(|&c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-')) {
            continue;
        }
        println!("  [caja-linux] DashOS pide {}", core::str::from_utf8(id).unwrap_or("?"));
        ORDENES.con(|q| {
            if q.len() < 4096 {
                q.extend(b"abrir ");
                q.extend(id.iter());
                q.push_back(b'\n');
            }
        });
        COMPARTIDO.avisar();
    }
}

/// La segunda consola (hvc1): lo que lee el agente del invitado. Lo que escribe él, al registro.
struct Agente;

impl ExtremoConsola for Agente {
    /// Lo que escribe el agente por hvc1 no se usa (lo suyo lo dice por hvc0).
    fn salida(&mut self, _datos: &[u8]) {}
    fn hay_entrada(&self) -> bool {
        ORDENES.con(|q| !q.is_empty())
    }
    fn entrada(&mut self, buf: &mut [u8]) -> usize {
        ORDENES.con(|q| {
            let n = buf.len().min(q.len());
            for (d, s) in buf.iter_mut().zip(q.drain(..n)) {
                *d = s;
            }
            n
        })
    }
}

/// Lo que añade la caja a la máquina del dominio: el reloj del CMOS (puertos 0x70 y 0x71), con la hora de DashOS: sin
/// él, el invitado leería ceros (el año 2000) y Firefox no se fiaría de ningún certificado. Solo leer: en BCD y de 24
/// horas (registro B a 0x02), sin la marca de "actualizando" (A) y con la pila buena (D).
struct Cmos {
    indice: u8,
}

/// (año, mes, día, hora, minuto, segundo, día de la semana 1-7 con el domingo 1) de unos segundos desde 1970 (UTC).
fn fecha(seg: u64) -> (u64, u64, u64, u64, u64, u64, u64) {
    let dias = seg / 86400;
    let (h, m, s_) = ((seg % 86400) / 3600, (seg % 3600) / 60, seg % 60);
    // Días a fecha civil (el algoritmo de los ciclos de 400 años).
    let z = dias as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = yoe + era * 400 + if mes <= 2 { 1 } else { 0 };
    let semana = (dias + 4) % 7 + 1;
    (ano as u64, mes as u64, d as u64, h, m, s_, semana)
}

fn bcd(v: u64) -> u64 {
    (v / 10 % 10) << 4 | v % 10
}

impl Extra for Cmos {
    fn puerto(&mut self, puerto: u16, _tam: u8, escribir: Option<u64>) -> Option<u64> {
        match (puerto, escribir) {
            (0x70, Some(v)) => {
                self.indice = (v & 0x7F) as u8;
                Some(0)
            }
            (0x70, None) => Some(self.indice as u64),
            (0x71, Some(_)) => Some(0),
            (0x71, None) => {
                let (a, me, d, h, mi, se, sem) = fecha(dashos::hora_ns() / 1_000_000_000);
                Some(match self.indice {
                    0x00 => bcd(se),
                    0x02 => bcd(mi),
                    0x04 => bcd(h),
                    0x06 => sem,
                    0x07 => bcd(d),
                    0x08 => bcd(me),
                    0x09 => bcd(a % 100),
                    0x32 => bcd(a / 100),
                    0x0A => 0x26,
                    0x0B => 0x02,
                    0x0D => 0x80,
                    _ => 0,
                })
            }
            _ => None,
        }
    }
    fn mmio(&mut self, _: u64, _: u8, _: Option<u64>) -> Option<u64> {
        None
    }
    fn antes(&mut self, _: &mut Lapic) {}
}

fn principal() -> u64 {
    let llave = |n: &str| dashos::llaves::buscar(n);
    let (Some(sistema), Some(sesiones)) = (llave("sistema"), llave("sesiones")) else {
        println!("  [caja-linux] x86: sin las llaves de sistema y de sesiones; no hay caja");
        return 1;
    };
    let Some(s) = datos(sistema, VA_SISTEMA) else { return 1 };
    let total = u64::from_le_bytes(s[0..8].try_into().unwrap());
    let pedida = s.get(16..24).map_or(0, |b| u64::from_le_bytes(b.try_into().unwrap()));
    if s[8] == 0 {
        println!("  [caja-linux] x86: este ordenador no tiene hipervisor (VT-x o AMD-V): no hay caja Linux");
        return 0;
    }
    let Some(bz) = llave("linux").and_then(|k| datos(k, VA_LINUX)).filter(|b| !b.is_empty()) else {
        println!("  [caja-linux] x86: sin el kernel de Linux (la imagen no lo lleva): no hay caja Linux");
        return 0;
    };
    let cuentas = Rc::new(RefCell::new(CuentasDisco::default()));
    let disco = match llave("disco").map(|d| DiscoNvme::abrir(d, &cuentas)) {
        Some(Ok(d)) => d,
        Some(Err(e)) => {
            println!("  [caja-linux] x86: sin disco para Arch: {}", e);
            return 0;
        }
        None => {
            println!("  [caja-linux] x86: sin el servicio de disco");
            return 0;
        }
    };
    let permiso = match pedir_permiso(sesiones) {
        Ok(p) => p,
        Err(e) => {
            println!("  [caja-linux] x86: sesiones no da el permiso de máquinas virtuales ({})", e);
            return 1;
        }
    };
    // La regla de la caja de ARM (la misma con que `inicio` le da el cupo): 256 MB con 2 GB, 512 con 4, 1 GB con 8 o más;
    // o lo pedido al compilar (`DASHOS_CAJA_LINUX_MB`). Firefox necesita 512 (caja-linux.md).
    let mb = dashos::maquina::memoria_invitado_con(total, pedida) >> 20;
    let n_aparatos = 5;
    let l = linea(n_aparatos);
    let mut d = match Dominio::sin_disco(permiso, mb, bz, &[], &l) {
        Ok(d) => d,
        Err(e) => {
            println!("  [caja-linux] x86: {}", e);
            return 1;
        }
    };
    let sectores = {
        use caja_vmm::virtio::bloque::Bloques;
        disco.sectores()
    };
    let mut consola = Consola::nueva(Box::new(Registro { linea: Vec::new() }));
    consola.tamaño(80, 25);
    d.mq.poner(VIRTIO, Box::new(TransporteMmio::nuevo(consola)), PINES[0]);
    d.mq.poner(VIRTIO + 0x1000, Box::new(TransporteMmio::nuevo(Bloque::nuevo(Box::new(disco)))), PINES[1]);
    // El puente de Wayland: con la RAM del invitado (desde 0), el compositor lee sus búferes sin copia.
    let wayland = llave("ventanas").is_some_and(|v| puente_caja::abrir(v, d.trozos(), 0));
    if wayland {
        d.mq.poner(VIRTIO + 0x2000, Box::new(TransporteMmio::nuevo(Vsock::nuevo(Box::new(puente_caja::ExtremoPuente)))), PINES[2]);
    }
    // La red: una virtio-net con su MAC (local, al azar: 02:da:...), por un puerto del servicio de red (`red_caja.rs`).
    let perdidas = Rc::new(RefCell::new((0u64, 0u64, 0u64, 0u64)));
    let mut mac = [0x02, 0xda, 0x86, 0, 0, 0];
    let mut azar = [0u8; 3];
    let _ = dashos::azar(&mut azar);
    mac[3..].copy_from_slice(&azar);
    let red = llave("red").and_then(|r| red_caja::abrir_red(r, mac, &perdidas));
    let con_red = red.is_some();
    if let Some(r) = red {
        d.mq.poner(VIRTIO + 0x4000, Box::new(TransporteMmio::nuevo(caja_vmm::virtio::red::Red::nueva(Box::new(r), mac))), PINES[4]);
    }
    // L5: la segunda consola, la del agente (los programas que pide el dock).
    d.mq.poner(VIRTIO + 0x3000, Box::new(TransporteMmio::nuevo(Consola::nueva(Box::new(Agente)))), PINES[3]);
    let escucha = escuchar_programas(sesiones);
    println!("  [caja-linux] x86: los programas que pida DashOS, al agente del invitado: {}", if escucha { "sí" } else { "no" });
    println!(
        "  [caja-linux] x86: bzImage de {} KB, {} MB de RAM, 1 vCPU, virtio-console, virtio-blk de {} MB{}{}; arranca",
        bz.len() / 1024,
        mb,
        sectores >> 11,
        if con_red { ", virtio-net por el servicio de red" } else { "" },
        if wayland { " y vsock para el puente de Wayland" } else { "" }
    );
    COMPARTIDO.vcpu0.store(d.vcpu(), Ordering::Release);
    let t0 = dashos::ahora_us();
    let r = d.correr_hasta(
        u64::MAX,
        &COMPARTIDO.aviso,
        &mut |l| {
            println!("  [caja-linux] com1: {}", l);
            l.contains("reboot: Power down") || l.contains("System halted")
        },
        &mut Cmos { indice: 0 },
    );
    COMPARTIDO.vcpu0.store(0, Ordering::Release);
    let c = *cuentas.borrow();
    println!(
        "  [caja-linux] x86: se para a los {} s ({:?}), {} salidas; disco: {} lecturas ({} KB), {} escrituras ({} KB), {} errores",
        (dashos::ahora_us() - t0) / 1_000_000,
        r,
        d.salidas(),
        c.lecturas,
        c.kb_leidos,
        c.escrituras,
        c.kb_escritos,
        c.errores
    );
    0
}
