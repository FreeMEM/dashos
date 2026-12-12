//! La caja Linux de x86-64 (L1 de `docs/CAJA_LINUX_X86_LOOP.md`): Arch Linux de x86-64 en una máquina del hipervisor de
//! x86 (`base/x86_64/hiper.rs`), con sus ventanas en el escritorio de DashOS por el puente de Wayland, como la de ARM
//! (`caja_linux.rs`, H9).
//!
//! La máquina es la del dominio de x86 (`dominio_x86.rs` y `caja_vmm::x86`: el bzImage por el protocolo de 32 bits, la
//! tabla MP, el APIC local y el IOAPIC emulados, COM1 para `earlyprintk`), con los aparatos virtio-mmio de la caja de
//! ARM, que Linux encuentra por su línea de órdenes (`virtio_mmio.device=`):
//! - la consola (virtio-console, hvc0): cada línea, al registro con "linux: " delante;
//! - el disco (virtio-blk): la partición de la caja Linux en el disco, por el servicio "disco" (`disco_caja.rs`), con
//!   su instantánea (S29 y S48, `caja_vmm::instantanea`), que pide el gancho de pacman antes de poner Arch al día;
//! - vsock: el puente de Wayland (`puente_caja.rs`): los programas gráficos de Linux, en ventanas de DashOS.
//!
//! Con `VCPUS` vCPU (L3), cada una en su hilo: la máquina (los aparatos, los APIC y el IOAPIC) la comparten con un
//! cerrojo; las secundarias esperan su SIPI (Linux las arranca con INIT y SIPI por el APIC) y arrancan en modo real.
//! Acaba cuando Linux se apaga ("reboot: Power down") o la máquina muere.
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
// El globo (virtio-balloon) y el aviso de memoria baja, como en ARM.
// La prueba a mano solo la usa x86, y la de `presion` solo ARM.
#[allow(dead_code)]
#[path = "../globo_caja.rs"]
mod globo;
#[path = "../sonido_cliente.rs"]
mod sonido_cliente;
#[path = "../sonido_caja.rs"]
mod sonido_caja;
#[path = "../ficheros_caja.rs"]
mod ficheros_caja;
#[path = "../compartidas_linux.rs"]
mod compartidas_linux;

/// Lo que necesita `globo_caja.rs`: la RAM del invitado empieza en 0 y tiene, como mucho, 8 GB (lo de más no entra en
/// el globo).
const GLOBO_RAM: u64 = 0;
const GLOBO_PAGINAS: usize = (8 << 30) / 4096;

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use caja_vmm::instantanea::{Estado as EstadoInstantanea, Fallo as FalloInstantanea, Instantaneas};
use caja_vmm::virtio::bloque::{Bloque, Bloques, ErrorBloques};
use caja_vmm::virtio::fuse::{Atributos, Entrada};
use caja_vmm::virtio::consola::{Consola, ExtremoConsola};
use caja_vmm::virtio::globo::Globo;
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

/// Deja el aviso para los aparatos y patea a la vCPU (lo usan los hilos de `sonido_caja`).
fn avisar_invitado() {
    COMPARTIDO.avisar();
}

impl Compartido {
    fn avisar(&self) {
        self.aviso.store(true, Ordering::Release);
        let v = self.vcpu0.load(Ordering::Acquire);
        if v != 0 {
            dashos::maquina_patear(v);
        }
    }
}

/// Las vCPU del invitado (L3).
const VCPUS: usize = 4;

/// La máquina, compartida por los hilos de las vCPU.
static CAJA: Compartida<Option<(Dominio, Cmos)>> = Compartida::nueva(None);
/// La llave de cada vCPU (0: aún no).
static LLAVES: [AtomicU32; VCPUS] = [const { AtomicU32::new(0) }; VCPUS];
/// La SIPI que espera cada vCPU secundaria: su vector + 1 (0: ninguna).
static SIPI: [AtomicU32; VCPUS] = [const { AtomicU32::new(0) }; VCPUS];
/// Se acabó la máquina (Linux se apagó o algo fue mal): los hilos salen.
static FIN: AtomicBool = AtomicBool::new(false);
/// Salidas, entre todas.
static SALIDAS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Dónde se leen el bzImage y lo del sistema.
const VA_SISTEMA: usize = 0x1800_0000;
const VA_LINUX: usize = 0x2000_0000;
/// Donde se proyecta un momento la memoria de la lista de programas que se da (`PROGRAMAS_LINUX`).
const VA_PROGRAMAS: usize = 0x35_0000_0000;
/// Los aparatos virtio-mmio: de 4 KB, seguidos desde aquí, cada uno con su pin del IOAPIC (de los de ISA que la tabla MP
/// lleva a sus pines, sin el 4 de COM1 ni el 8 del reloj del CMOS).
const VIRTIO: u64 = 0xD000_0000;
const PINES: [usize; 8] = [5, 6, 7, 9, 10, 11, 12, 14];
/// La ventana del servicio de archivos de las carpetas compartidas (virtio-fs).
const VA_FICHEROS: usize = 0x37_0000_0000;
/// La etiqueta con que el invitado monta las carpetas compartidas (`mount -t virtiofs dashos /mnt/Home`, S47).
const ETIQUETA_FICHEROS: &str = "dashos";
/// El usuario `caja` del invitado (`caja_linux_invitado.py`): dueño de lo compartido hasta que se sabe de quién es la
/// caja (`DUENO`).
const UID_CAJA: u32 = 1100;
/// Las personas en la caja Linux (lo contó el usuario, 2026-12-09): la persona de quien es la caja (su `Home:` es el de
/// las carpetas compartidas), que dice `sesiones` con cada programa (`LANZAR_LINUX`). En el invitado es su usuario de
/// Linux, con el mismo número: dueño de todo lo compartido. 0 hasta que se sabe.
static DUENO: AtomicU32 = AtomicU32::new(0);
/// Donde se escribe un momento la tanda de `sudo` (`pedir_sudo`).
const VA_TANDA: usize = 0x38_0000_0000;
/// Lo que espera la caja a que alguien conteste en DashOS a un `sudo` (lo que espera `Paq`, y algo menos que el guion
/// del invitado, `sudo-pregunta`).
const PLAZO_SUDO_US: u64 = 160_000_000;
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

/// Cuántas veces se pide escuchar al encender, y cada cuánto: hasta unos 10 s.
const ESCUCHAR_INTENTOS: u32 = 40;
const ESCUCHAR_PAUSA_US: u64 = 250_000;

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
    let mut b = [0u8; 8 + ps::MAX_PROGRAMA_LINUX + 6 + 16];
    let mut ll = [0u32; 1];
    loop {
        let (n, k) = dashos::canal_leer(lectura as u32, &mut b, &mut ll);
        if n == dashos::E_CERRADO {
            return 0;
        }
        if n >= 4 && k == 1 && u32::from_le_bytes(b[0..4].try_into().unwrap()) == ps::PROGRAMAS_LINUX {
            dar_programas(ll[0]);
            dashos::cerrar(ll[0]);
            continue;
        }
        // S48, paso 5: instalar o quitar con `pacman` o con Flatpak, poner la caja al día y volver a su instantánea
        // (solo lo manda `sesiones`, tras la contraseña de un administrador): al agente, con el nombre comprobado otra
        // vez. Si Linux está apagado, la orden lo enciende (menos volver, que se hace aquí mismo).
        if n >= 8 && k == 0 && u32::from_le_bytes(b[0..4].try_into().unwrap()) == ps::PACMAN_LINUX {
            let nl = b[5] as usize;
            let Some(id) = b.get(8..8 + nl).filter(|_| 8 + nl <= n as usize).and_then(|x| core::str::from_utf8(x).ok()) else { continue };
            let orden = match b[4] {
                ps::PACMAN_INSTALAR | ps::PACMAN_QUITAR if dashos::tanda::palabra_de_pacman(id) => {
                    let que = if b[4] == ps::PACMAN_INSTALAR { "instalar" } else { "quitar" };
                    println!("  [caja-linux] DashOS pide {} {} con pacman", que, id);
                    alloc::format!("{} {}", que, id)
                }
                ps::FLATHUB_INSTALAR | ps::FLATHUB_QUITAR if dashos::tanda::id_de_flathub(id) => {
                    let que = if b[4] == ps::FLATHUB_INSTALAR { "flatpak-instalar" } else { "flatpak-quitar" };
                    println!("  [caja-linux] DashOS pide {} {} con Flatpak", que, id);
                    alloc::format!("{} {}", que, id)
                }
                ps::LINUX_ACTUALIZAR if id.is_empty() => {
                    let n = ESTADO.con(|e| {
                        e.pedidas += 1;
                        e.pedidas
                    });
                    println!("  [caja-linux] DashOS pide poner la caja al día ({})", n);
                    alloc::format!("actualizar {}", n)
                }
                ps::LINUX_VOLVER if id.is_empty() => {
                    volver_a_la_instantanea();
                    continue;
                }
                _ => continue,
            };
            ORDENES.con(|q| {
                if q.len() < 4096 {
                    q.extend(orden.bytes());
                    q.push_back(b'\n');
                }
            });
            COMPARTIDO.avisar();
            continue;
        }
        if n >= 12 && k == 1 && u32::from_le_bytes(b[0..4].try_into().unwrap()) == ps::PREGUNTA_LINUX {
            if !preguntar(&b[..n as usize], ll[0]) {
                dashos::cerrar(ll[0]);
            }
            continue;
        }
        if n >= 4 && k == 1 && u32::from_le_bytes(b[0..4].try_into().unwrap()) == ps::PAQUETES_LINUX {
            let texto = PAQUETES.con(|p| p.clone());
            dar_memoria(ll[0], texto.map(String::into_bytes));
            dashos::cerrar(ll[0]);
            continue;
        }
        for &l in &ll[..k.max(0) as usize] {
            dashos::cerrar(l);
        }
        if n < 8 || u32::from_le_bytes(b[0..4].try_into().unwrap()) != ps::LANZAR_LINUX {
            continue;
        }
        let nl = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
        if nl > ps::MAX_PROGRAMA_LINUX || 8 + nl > n as usize {
            continue;
        }
        // La persona, detrás del nombre (la de delante, o la que entra): " <uid> <usuario de Linux> <0|1>" para el
        // agente. Si la caja tiene su `Home:`, es su dueña: la de lo compartido.
        let persona = persona_de(&b[8 + nl..n as usize]);
        if let Some((uid, _, true)) = persona.as_ref()
            && DUENO.swap(*uid, Ordering::AcqRel) != *uid
        {
            println!("  [caja-linux] la caja es del usuario {}: lo compartido, suyo en Linux", uid);
        }
        let detras = persona.map_or_else(String::new, |(uid, u, casa)| alloc::format!(" {} {} {}", uid, u, casa as u8));
        if nl == 0 {
            // Sin nombre: alguien entró en DashOS; la caja se enciende ya (sin abrir nada), y el agente le prepara su
            // usuario de Linux.
            if !ENCENDER.swap(true, Ordering::AcqRel) {
                println!("  [caja-linux] alguien entró: la caja se enciende");
            }
            if !detras.is_empty() {
                ORDENES.con(|q| {
                    if q.len() < 4096 {
                        q.extend(b"person");
                        q.extend(detras.bytes());
                        q.push_back(b'\n');
                    }
                });
                COMPARTIDO.avisar();
            }
            continue;
        }
        let id = &b[8..8 + nl];
        if !id.iter().all(|&c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-')) {
            continue;
        }
        println!("  [caja-linux] DashOS pide {}{}", core::str::from_utf8(id).unwrap_or("?"), detras);
        ORDENES.con(|q| {
            if q.len() < 4096 {
                q.extend(b"abrir ");
                q.extend(id.iter());
                q.extend(detras.bytes());
                q.push_back(b'\n');
            }
        });
        COMPARTIDO.avisar();
    }
}

/// La persona que pone `sesiones` tras un `LANZAR_LINUX`: número, lo que mide su nombre de cuenta, el nombre y si la
/// caja tiene su `Home:`. Da su número, su usuario de Linux (el nombre en minúsculas) y eso último. `None` si no está o
/// no vale.
fn persona_de(t: &[u8]) -> Option<(u32, String, bool)> {
    let uid = u32::from_le_bytes(t.get(0..4)?.try_into().ok()?);
    let (casa, largo) = (*t.get(4)?, *t.get(5)? as usize);
    let n = t.get(6..6 + largo)?;
    // Lo de las cuentas de DashOS (una letra delante; letras, cifras, '-' y '_'; hasta 16), que en minúsculas vale en
    // Linux; y un número de persona (ni root ni los del sistema).
    let vale = !n.is_empty() && n.len() <= 16 && n[0].is_ascii_alphabetic() && n.iter().all(|&c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_');
    if !vale || !(1000..65534).contains(&uid) || casa > 1 {
        return None;
    }
    Some((uid, n.iter().map(|c| c.to_ascii_lowercase() as char).collect(), casa == 1))
}

// --- `sudo` en la terminal de la caja (lo contó el usuario, 2026-12-09) ---
//
// En el invitado, `sudo` no pide una contraseña de Linux: su PAM (`sudo-pregunta`, de `caja_linux_invitado.py`) le dice
// al agente quién lo pide, y el agente a la caja, por hvc1: "sudo <número> <usuario>". La caja lo pide a `sesiones` como
// una tanda de una acción (`linux-sudo <usuario>`): `guardian` pide la contraseña de un administrador de DashOS. La
// respuesta va al agente: "sudo-yes <número>" o "sudo-no <número>". La contraseña no pasa por Linux ni por la caja.

/// El `sudo` que espera respuesta: (número, usuario). Uno a la vez: los que llegan mientras, no.
static SUDO: Compartida<Option<(String, String)>> = Compartida::nueva(None);
static PILA_SUDO: PilaHilo = PilaHilo(UnsafeCell::new([0; 32 << 10]));
/// Si está el hilo que pregunta (`hilo_sudo`); sin él, `sudo` dice que no enseguida.
static SUDO_VIVO: AtomicBool = AtomicBool::new(false);

/// Contesta al agente el `sudo` número `n`.
fn contestar_sudo(n: &str, si: bool) {
    ORDENES.con(|q| {
        if q.len() < 4096 {
            q.extend(if si { b"sudo-yes ".as_slice() } else { b"sudo-no ".as_slice() });
            q.extend(n.bytes());
            q.push_back(b'\n');
        }
    });
    COMPARTIDO.avisar();
}

/// Pide a `sesiones` la tanda `linux-sudo <usuario>` y espera a que se conteste. Verdadero si se confirmó con la
/// contraseña de un administrador.
fn pedir_sudo(sesiones: u32, usuario: &str) -> bool {
    use dashos::protocolo::sesiones as ps;
    let texto = alloc::format!("linux-sudo {}", usuario);
    let mem = dashos::memoria_crear(texto.len());
    if (mem as i32) <= 0 {
        return false;
    }
    if dashos::memoria_proyectar(mem, VA_TANDA, true) != 0 {
        dashos::cerrar(mem);
        return false;
    }
    // SAFETY: recién proyectada aquí con al menos `texto.len()` bytes; se quita en la línea siguiente.
    unsafe { core::slice::from_raw_parts_mut(VA_TANDA as *mut u8, texto.len()) }.copy_from_slice(texto.as_bytes());
    dashos::memoria_quitar(VA_TANDA);
    let (lectura, suyo) = dashos::canal_crear();
    let mut m = [0u8; 8];
    m[0..4].copy_from_slice(&ps::TANDA.to_le_bytes());
    m[4..8].copy_from_slice(&(texto.len() as u32).to_le_bytes());
    if dashos::canal_escribir(sesiones, &m, &[suyo, mem]) != 0 {
        for k in [lectura, suyo, mem] {
            dashos::cerrar(k);
        }
        return false;
    }
    let mut r = [0u8; 256];
    let (n, _, _) = dashos::canal_leer_plazo(lectura, &mut r, &mut [], PLAZO_SUDO_US);
    dashos::cerrar(lectura);
    n > 0 && dashos::tanda::Resultado::de_bytes(&r[..n as usize]).is_some_and(|r| r.estado == 0 && r.total == 1 && r.hechas == 1)
}

/// El hilo de `sudo`: mira cada 200 ms si hay uno que preguntar.
fn hilo_sudo(sesiones: u64) -> u64 {
    loop {
        dashos::dormir_us(200_000);
        let Some((n, u)) = SUDO.con(|s| s.clone()) else { continue };
        println!("  [caja-linux] {} pide sudo en Linux: se pregunta en DashOS", u);
        let si = pedir_sudo(sesiones as u32, &u);
        println!("  [caja-linux] sudo de {}: {}", u, if si { "sí (con la contraseña de un administrador)" } else { "no" });
        SUDO.con(|s| *s = None);
        contestar_sudo(&n, si);
    }
}

// --- S48: los mundos de Linux para Paq (buscar, poner al día) y la instantánea del disco (S29) ---
//
// Paq pregunta por `sesiones` (`PREGUNTA_LINUX`): buscar en Arch y en Flathub ("buscar <n> <texto>" al agente, que
// contesta "busqueda <n>", las líneas "r" y "fin"), o cómo va la puesta al día. La puesta al día la pide una tanda
// (`linux-upgrade`): "actualizar <n>" al agente, que acaba con "actualizado <n> <pacman> <flatpak>". Antes de tocar
// Arch, el gancho de pacman pide la instantánea ("instantanea <número>"), que se toma aquí, sobre el disco, con Linux
// en marcha (sus escrituras pasan por el mismo cerrojo): el agente recibe "instantanea-yes <número>" o
// "instantanea-no <número> <por qué>". Volver (`linux-rollback`) se hace enseguida si Linux no ha arrancado; si no, al
// arrancar DashOS otra vez (la cabecera lo apunta).

/// El disco de Arch con su instantánea: lo usan el aparato virtio-blk (por `DiscoCompartido`) y el agente.
static DISCO: Compartida<Option<Instantaneas<DiscoNvme>>> = Compartida::nueva(None);
/// Linux arrancó: volver ya no se puede hacer en marcha.
static LINUX_EN_MARCHA: AtomicBool = AtomicBool::new(false);
/// Las búsquedas que esperan al agente: (su número, la llave por donde contestar).
static BUSQUEDAS: Compartida<Vec<(u32, u32)>> = Compartida::nueva(Vec::new());
static SIGUIENTE_BUSQUEDA: AtomicU32 = AtomicU32::new(1);
const MAX_BUSQUEDAS: usize = 4;
/// Cómo va la puesta al día y la última vuelta (la instantánea se mira en el disco al preguntar).
static ESTADO: Compartida<dashos::mundos_linux::Estado> = Compartida::nueva(dashos::mundos_linux::Estado {
    pedidas: 0,
    acabada: 0,
    pacman: -1,
    flatpak: -1,
    instantanea: dashos::mundos_linux::Instantanea::NoSe,
    vuelta: dashos::mundos_linux::Vuelta::Nada,
});

/// El disco que ve el invitado: el de `DISCO`, con su cerrojo.
struct DiscoCompartido {
    sectores: u64,
}

impl Bloques for DiscoCompartido {
    fn sectores(&self) -> u64 {
        self.sectores
    }
    fn leer(&mut self, sector: u64, buf: &mut [u8]) -> Result<(), ErrorBloques> {
        DISCO.con(|d| d.as_mut().ok_or(ErrorBloques)?.leer(sector, buf))
    }
    fn escribir(&mut self, sector: u64, datos: &[u8]) -> Result<(), ErrorBloques> {
        DISCO.con(|d| d.as_mut().ok_or(ErrorBloques)?.escribir(sector, datos))
    }
    fn vaciar(&mut self) -> Result<(), ErrorBloques> {
        DISCO.con(|d| d.as_mut().ok_or(ErrorBloques)?.vaciar())
    }
    fn id(&self) -> [u8; 20] {
        *b"dashos-caja-arch\0\0\0\0"
    }
}

/// La instantánea, como la dice `PREGUNTA_ESTADO`.
fn como_esta_la_instantanea() -> dashos::mundos_linux::Instantanea {
    use dashos::mundos_linux::Instantanea as I;
    DISCO.con(|d| match d.as_ref() {
        None => I::NoSe,
        Some(d) if !d.con_sitio() => I::SinSitio,
        Some(d) => match d.cabecera().estado {
            EstadoInstantanea::Ninguna => I::Ninguna,
            EstadoInstantanea::Tomada => I::Tomada(d.cabecera().fecha),
            EstadoInstantanea::Llena => I::Llena,
        },
    })
}

fn por_que(f: FalloInstantanea) -> &'static str {
    match f {
        FalloInstantanea::SinSitio => "the disk of the box has no room for snapshots",
        FalloInstantanea::SinInstantanea => "there is no snapshot",
        FalloInstantanea::Disco => "disk error",
    }
}

/// `linux-rollback`: con Linux sin arrancar, ya; si no, apuntado para el arranque siguiente de DashOS.
fn volver_a_la_instantanea() {
    use dashos::mundos_linux::Vuelta;
    let ahora = !LINUX_EN_MARCHA.load(Ordering::Acquire);
    let r = DISCO.con(|d| {
        let d = d.as_mut().ok_or(FalloInstantanea::Disco)?;
        if ahora { d.volver().map(Vuelta::Hecha) } else { d.pedir_volver().map(|_| Vuelta::AlArrancar) }
    });
    let v = match r {
        Ok(Vuelta::Hecha(n)) => {
            println!("  [caja-linux] la caja vuelve a su instantánea: {} trozos de 64 KB a su sitio", n);
            Vuelta::Hecha(n)
        }
        Ok(v) => {
            println!("  [caja-linux] la caja volverá a su instantánea al arrancar DashOS otra vez (Linux está en marcha)");
            v
        }
        Err(f) => {
            println!("  [caja-linux] no se puede volver a la instantánea: {}", por_que(f));
            Vuelta::Fallo
        }
    };
    ESTADO.con(|e| e.vuelta = v);
}

/// Una `PREGUNTA_LINUX` (con la llave de contestar `llave`). Falso si ya no hace falta la llave (contestada o mala).
fn preguntar(b: &[u8], llave: u32) -> bool {
    use dashos::protocolo::sesiones as ps;
    let u32_en = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    match u32_en(4) {
        ps::PREGUNTA_ESTADO => {
            let i = como_esta_la_instantanea();
            let e = ESTADO.con(|e| {
                e.instantanea = i;
                *e
            });
            let mut t = String::new();
            let _ = e.escribir(&mut t);
            dar_memoria(llave, Some(t.into_bytes()));
            false
        }
        ps::PREGUNTA_BUSCAR => {
            let nl = u32_en(8) as usize;
            let texto = b.get(12..12 + nl.min(ps::MAX_BUSCAR_LINUX)).filter(|_| nl <= ps::MAX_BUSCAR_LINUX).and_then(|x| core::str::from_utf8(x).ok());
            let Some(texto) = texto.filter(|t| dashos::tanda::texto_de_busqueda_linux(t)) else {
                dashos::canal_escribir(llave, &ps::PROTEGIDO.to_le_bytes(), &[]);
                return false;
            };
            let n = SIGUIENTE_BUSQUEDA.fetch_add(1, Ordering::AcqRel);
            let cabe = BUSQUEDAS.con(|v| {
                let cabe = v.len() < MAX_BUSQUEDAS;
                if cabe {
                    v.push((n, llave));
                }
                cabe
            });
            if !cabe {
                dashos::canal_escribir(llave, &ps::OCUPADO.to_le_bytes(), &[]);
                return false;
            }
            println!("  [caja-linux] Paq busca \"{}\" en Arch y en Flathub ({})", texto, n);
            ORDENES.con(|q| {
                if q.len() < 4096 {
                    q.extend(alloc::format!("buscar {} {}\n", n, texto).bytes());
                }
            });
            COMPARTIDO.avisar();
            true
        }
        _ => {
            dashos::canal_escribir(llave, &ps::NO_EXISTE.to_le_bytes(), &[]);
            false
        }
    }
}

/// Lo que pidió el gancho de pacman: la instantánea, ya. Contesta al agente.
fn tomar_instantanea(n: &str) {
    let ahora = dashos::hora_ns() / 1_000_000_000;
    let r = DISCO.con(|d| d.as_mut().ok_or(FalloInstantanea::Disco)?.tomar(ahora));
    let respuesta = match r {
        Ok(()) => {
            let (_, huecos) = DISCO.con(|d| d.as_ref().map_or((0, 0), |d| d.ocupacion()));
            println!("  [caja-linux] instantánea de la caja tomada antes de poner Arch al día (sitio para {} MB de cambios)", huecos / 16);
            alloc::format!("instantanea-yes {}\n", n)
        }
        Err(f) => {
            println!("  [caja-linux] el gancho de pacman pide una instantánea y no se puede: {}", por_que(f));
            alloc::format!("instantanea-no {} {}\n", n, por_que(f))
        }
    };
    ORDENES.con(|q| q.extend(respuesta.bytes()));
    COMPARTIDO.avisar();
}

// --- Todo es una caja, tarea 3: los programas instalados en el invitado, para el menú de la barra ---
//
// El agente manda por hvc1, al empezar y cada vez que cambian sus `.desktop` (`dashos-programas`, de
// `caja_linux_invitado.py`): "programas", una línea "p\t<nombre>\t<lo que se ve>\t<comentario>" por programa, "icono
// <nombre> <PNG en base64>" y "fin". La caja se queda con la última lista entera y se la da a quien la pida por
// `sesiones` (`PROGRAMAS_LINUX`).

/// Una lista del agente: las líneas, en el formato de `SYS:Prefs/Menu/Linux`, y los iconos.
#[derive(Default)]
struct Programas {
    lista: String,
    iconos: Vec<(String, Vec<u8>)>,
}

/// La última lista entera que mandó el agente.
static PROGRAMAS: Compartida<Option<Programas>> = Compartida::nueva(None);
/// S48, paso 3: los paquetes de Arch instalados a petición, "nombre\tversión" por línea (lo último que mandó el agente,
/// o lo guardado), y dónde se guardan.
static PAQUETES: Compartida<Option<String>> = Compartida::nueva(None);
const PAQUETES_GUARDADOS: &str = "paquetes";
const MAX_PAQUETES: usize = 4096;
/// L8: dónde se guarda (en el cajón de la caja) y lo más que mide.
const LISTA_GUARDADA: &str = "programas";
const MAX_LISTA_GUARDADA: usize = 8 << 20;
/// La sesión de archivos de la caja: la usan el aparato de las carpetas compartidas (virtio-fs, desde las vCPU) y el
/// agente (para guardar la lista), cada uno con el cerrojo.
static CARPETAS: Compartida<Option<ficheros_caja::CarpetasCaja>> = Compartida::nueva(None);

/// Las carpetas compartidas para virtio-fs: las de `CARPETAS`, con su cerrojo.
struct CarpetasCompartidas;

impl CarpetasCompartidas {
    fn con<R>(f: impl FnOnce(&mut ficheros_caja::CarpetasCaja) -> Result<R, i32>) -> Result<R, i32> {
        CARPETAS.con(|v| v.as_mut().map_or(Err(5), f))
    }
}

impl caja_vmm::virtio::fuse::Ficheros for CarpetasCompartidas {
    fn atributos(&mut self, camino: &[&str]) -> Result<Atributos, i32> {
        Self::con(|c| c.atributos(camino))
    }
    fn listar(&mut self, camino: &[&str]) -> Result<Vec<Entrada>, i32> {
        Self::con(|c| c.listar(camino))
    }
    fn abrir(&mut self, camino: &[&str], escribir: bool) -> Result<u64, i32> {
        Self::con(|c| c.abrir(camino, escribir))
    }
    fn leer(&mut self, asa: u64, desde: u64, buf: &mut [u8]) -> Result<usize, i32> {
        Self::con(|c| c.leer(asa, desde, buf))
    }
    fn escribir(&mut self, asa: u64, desde: u64, datos: &[u8]) -> Result<usize, i32> {
        Self::con(|c| c.escribir(asa, desde, datos))
    }
    fn cerrar(&mut self, asa: u64) {
        let _ = Self::con(|c| Ok(c.cerrar(asa)));
    }
    fn vaciar(&mut self) -> Result<(), i32> {
        Self::con(|c| c.vaciar())
    }
    fn crear(&mut self, dir: &[&str], nombre: &str, cajon: bool, modo: u32) -> Result<Atributos, i32> {
        Self::con(|c| c.crear(dir, nombre, cajon, modo))
    }
    fn borrar(&mut self, dir: &[&str], nombre: &str) -> Result<(), i32> {
        Self::con(|c| c.borrar(dir, nombre))
    }
    fn renombrar(&mut self, dir: &[&str], viejo: &str, dir2: &[&str], nuevo: &str) -> Result<(), i32> {
        Self::con(|c| c.renombrar(dir, viejo, dir2, nuevo))
    }
    fn recortar(&mut self, camino: &[&str], tam: u64) -> Result<(), i32> {
        Self::con(|c| c.recortar(camino, tam))
    }
    fn fechar(&mut self, camino: &[&str], cuando: Option<(u64, u32)>) -> Result<(), i32> {
        Self::con(|c| c.fechar(camino, cuando))
    }
    fn proteger(&mut self, camino: &[&str], modo: u32) -> Result<(), i32> {
        Self::con(|c| c.proteger(camino, modo))
    }
    fn info(&mut self) -> Result<(u64, u64, u32), i32> {
        Self::con(|c| c.info())
    }
    fn clave(&self, nombre: &str) -> String {
        CARPETAS.con(|v| v.as_ref().map_or_else(|| String::from(nombre), |c| c.clave(nombre)))
    }
    fn nombre_max(&self) -> usize {
        CARPETAS.con(|v| v.as_ref().map_or(255, |c| c.nombre_max()))
    }
    /// La persona de quien es la caja (`DUENO`), con su grupo (en el invitado, del mismo número); antes de saberlo, el
    /// usuario `caja`.
    fn dueno(&self) -> Option<(u32, u32)> {
        match DUENO.load(Ordering::Acquire) {
            0 => None,
            u => Some((u, u)),
        }
    }
}
/// Como mucho: programas, bytes de un icono y de una línea de hvc1.
const MAX_PROGRAMAS: usize = 512;
const MAX_ICONO: usize = 48 * 1024;
const MAX_LINEA_AGENTE: usize = 80 * 1024;

/// Los bytes de un texto en base64 (sin saltos), o nada si no lo es.
fn de_base64(t: &[u8]) -> Option<Vec<u8>> {
    let valor = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let t = t.strip_suffix(b"==").or_else(|| t.strip_suffix(b"=")).unwrap_or(t);
    let mut v = Vec::with_capacity(t.len() * 3 / 4);
    for trozo in t.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in trozo.iter().enumerate() {
            n |= valor(c)? << (18 - 6 * i);
        }
        let bytes = n.to_be_bytes();
        v.extend_from_slice(&bytes[1..trozo.len()]);
    }
    Some(v)
}

/// La lista en el formato de `lista_programas_linux`: el largo y el texto, cuántos iconos y, de cada uno, el largo y el
/// nombre, el largo y el PNG (todo u32 little-endian).
fn en_bytes(p: &Programas) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&(p.lista.len() as u32).to_le_bytes());
    b.extend_from_slice(p.lista.as_bytes());
    b.extend_from_slice(&(p.iconos.len() as u32).to_le_bytes());
    for (id, png) in &p.iconos {
        b.extend_from_slice(&(id.len() as u32).to_le_bytes());
        b.extend_from_slice(id.as_bytes());
        b.extend_from_slice(&(png.len() as u32).to_le_bytes());
        b.extend_from_slice(png);
    }
    b
}

/// L8: lo contrario de `en_bytes`, para la lista guardada. Lo que no cuadra (cortado, de más, demasiado) no vale entero.
fn de_bytes(b: &[u8]) -> Option<Programas> {
    struct Cursor<'a>(&'a [u8]);
    impl<'a> Cursor<'a> {
        fn trozo(&mut self, n: usize) -> Option<&'a [u8]> {
            let (t, resto) = (self.0.get(..n)?, self.0.get(n..)?);
            self.0 = resto;
            Some(t)
        }
        fn numero(&mut self) -> Option<usize> {
            self.trozo(4).map(|x| u32::from_le_bytes(x.try_into().unwrap()) as usize)
        }
        fn texto(&mut self) -> Option<String> {
            let n = self.numero()?;
            core::str::from_utf8(self.trozo(n)?).ok().map(String::from)
        }
    }
    let mut c = Cursor(b);
    let lista = c.texto()?;
    let k = c.numero()?;
    if lista.lines().count() > MAX_PROGRAMAS || k > MAX_PROGRAMAS {
        return None;
    }
    let mut iconos = Vec::with_capacity(k);
    for _ in 0..k {
        let id = c.texto()?;
        let n = c.numero()?;
        if n > MAX_ICONO {
            return None;
        }
        iconos.push((id, c.trozo(n)?.to_vec()));
    }
    c.0.is_empty().then_some(Programas { lista, iconos })
}

/// Contesta un `PROGRAMAS_LINUX` por `respuesta`: la lista en una memoria solo de leer (`lista_programas_linux`).
fn dar_programas(respuesta: u32) {
    dar_memoria(respuesta, PROGRAMAS.con(|p| p.as_ref().map(en_bytes)));
}

/// Que no proyecten dos a la vez en `VA_PROGRAMAS` (contestan el hilo de las órdenes y el de la vCPU, con lo que busca
/// el agente).
static PROYECTAR: Compartida<()> = Compartida::nueva(());

/// Contesta por `respuesta` con `blob` en una memoria solo de leer (0 y lo que mide); sin él, `NO_EXISTE`.
fn dar_memoria(respuesta: u32, blob: Option<Vec<u8>>) {
    PROYECTAR.con(|_| dar_memoria_ya(respuesta, blob))
}

fn dar_memoria_ya(respuesta: u32, blob: Option<Vec<u8>>) {
    let Some(blob) = blob else {
        dashos::canal_escribir(respuesta, &dashos::protocolo::archivos::NO_EXISTE.to_le_bytes(), &[]);
        return;
    };
    let m = dashos::memoria_crear(blob.len());
    if (m as i32) <= 0 || dashos::memoria_proyectar(m as u32, VA_PROGRAMAS, true) != 0 {
        if (m as i32) > 0 {
            dashos::cerrar(m as u32);
        }
        dashos::canal_escribir(respuesta, &(-1i32).to_le_bytes(), &[]);
        return;
    }
    // SAFETY: la memoria recién creada, proyectada aquí y de al menos `blob.len()` bytes.
    unsafe { core::ptr::copy_nonoverlapping(blob.as_ptr(), VA_PROGRAMAS as *mut u8, blob.len()) };
    dashos::memoria_quitar(VA_PROGRAMAS);
    let copia = dashos::llave_duplicar(m as u32, dashos::LEER | dashos::TRANSFERIR, 0);
    dashos::cerrar(m as u32);
    let mut r = [0u8; 8];
    r[4..8].copy_from_slice(&(blob.len() as u32).to_le_bytes());
    if copia > 0 {
        if dashos::canal_escribir(respuesta, &r, &[copia as u32]) != 0 {
            dashos::cerrar(copia as u32);
        }
    } else {
        dashos::canal_escribir(respuesta, &(-1i32).to_le_bytes(), &[]);
    }
}

/// La segunda consola (hvc1): lo que lee el agente del invitado. Las órdenes se guardan hasta que él dice "listo" (con
/// la caja bajo demanda, la primera llega antes de que Linux arranque; antes de que el agente abra hvc1 se perderían).
#[derive(Default)]
struct Agente {
    /// Lo que va llegando de la línea de ahora.
    linea: Vec<u8>,
    /// La lista que se está recibiendo (entre "programas" y "fin").
    nueva: Option<Programas>,
    /// S48, paso 3: la lista de paquetes que se está recibiendo (entre "paquetes" y "fin").
    paquetes: Option<String>,
    /// S48: la búsqueda que se está recibiendo (entre "busqueda <n>" y "fin"): su número y las líneas.
    busqueda: Option<(u32, String)>,
}

impl Agente {
    /// Una línea entera del agente.
    fn linea(&mut self, l: &[u8]) {
        if let Some(resto) = l.strip_prefix(b"sudo ") {
            // "sudo <número> <usuario>": el número, hasta 32 cifras de hexadecimal; el usuario, uno de Linux.
            let mut partes = resto.split(|&c| c == b' ');
            let (n, u) = (partes.next().unwrap_or(b""), partes.next().unwrap_or(b""));
            let n = core::str::from_utf8(n).ok().filter(|n| !n.is_empty() && n.len() <= 32 && n.bytes().all(|c| c.is_ascii_hexdigit()));
            let u = core::str::from_utf8(u).ok().filter(|u| dashos::tanda::usuario_de_linux(u));
            if let (Some(n), Some(u), None) = (n, u, partes.next()) {
                let libre = SUDO_VIVO.load(Ordering::Acquire) && SUDO.con(|s| {
                    let libre = s.is_none();
                    if libre {
                        *s = Some((String::from(n), String::from(u)));
                    }
                    libre
                });
                if !libre {
                    println!("  [caja-linux] sudo de {}: ya hay otro esperando (o no hay a quién preguntar); no", u);
                    contestar_sudo(n, false);
                }
            }
            return;
        }
        if let Some(resto) = l.strip_prefix(b"instantanea ") {
            if let Ok(n) = core::str::from_utf8(resto)
                && !n.is_empty()
                && n.len() <= 32
                && n.bytes().all(|c| c.is_ascii_hexdigit())
            {
                tomar_instantanea(n);
            }
            return;
        }
        if let Some(resto) = l.strip_prefix(b"actualizado ") {
            // "actualizado <n> <lo que dio pacman> <lo que dio flatpak, o ->".
            let t = core::str::from_utf8(resto).unwrap_or("");
            let mut p = t.split(' ');
            let (n, a, f) = (p.next().and_then(|x| x.parse::<u64>().ok()), p.next().and_then(|x| x.parse::<i32>().ok()), p.next().map(|x| x.parse::<i32>().unwrap_or(-1)));
            if let (Some(n), Some(a), Some(f), None) = (n, a, f, p.next()) {
                println!("  [caja-linux] la caja está al día ({}): pacman {}, flatpak {}", n, a, f);
                ESTADO.con(|e| {
                    e.acabada = n;
                    e.pacman = a;
                    e.flatpak = f;
                });
            }
            return;
        }
        if let Some(resto) = l.strip_prefix(b"busqueda ") {
            self.busqueda = core::str::from_utf8(resto).ok().and_then(|n| n.parse::<u32>().ok()).map(|n| (n, String::new()));
            return;
        }
        if let (Some((_, t)), Some(resto)) = (self.busqueda.as_mut(), l.strip_prefix(b"r\t")) {
            if let Ok(x) = core::str::from_utf8(resto)
                && dashos::mundos_linux::resultado(x).is_some()
                && t.lines().count() < dashos::mundos_linux::MAX_RESULTADOS
            {
                t.push_str(x);
                t.push('\n');
            }
            return;
        }
        if l == b"fin" && self.busqueda.is_some() {
            let (n, t) = self.busqueda.take().unwrap_or_default();
            let llave = BUSQUEDAS.con(|v| v.iter().position(|x| x.0 == n).map(|i| v.remove(i).1));
            println!("  [caja-linux] lo que buscó Paq ({}): {} resultados", n, t.lines().count());
            if let Some(ll) = llave {
                dar_memoria(ll, Some(t.into_bytes()));
                dashos::cerrar(ll);
            }
            return;
        }
        if l == b"listo" {
            if !AGENTE_LISTO.swap(true, Ordering::AcqRel) {
                println!("  [caja-linux] el agente del invitado está listo");
                COMPARTIDO.aviso.store(true, Ordering::Release);
            }
        } else if l == b"programas" {
            self.nueva = Some(Programas::default());
        } else if l == b"paquetes" {
            self.paquetes = Some(String::new());
        } else if let (Some(t), Some(resto), flathub) = (
            self.paquetes.as_mut(),
            l.strip_prefix(b"q\t").or_else(|| l.strip_prefix(b"f\t")),
            l.starts_with(b"f\t"),
        ) {
            // "q\t<nombre>\t<versión>": un nombre y una versión de pacman, sin nada raro. "f\t<identificador>\t<versión>":
            // un programa de Flathub, que se guarda con "flathub" detrás (`mundos_linux::paquete`).
            let vale = |x: &[u8]| !x.is_empty() && x.len() <= 128 && x.iter().all(|&c| c.is_ascii_graphic());
            let mut partes = resto.split(|&c| c == b'\t');
            if let (Some(n), Some(v), None) = (partes.next(), partes.next(), partes.next())
                && vale(n)
                && vale(v)
                && (!flathub || core::str::from_utf8(n).is_ok_and(dashos::tanda::id_de_flathub))
                && t.lines().count() < MAX_PAQUETES
            {
                t.push_str(core::str::from_utf8(n).unwrap_or("?"));
                t.push('\t');
                t.push_str(core::str::from_utf8(v).unwrap_or("?"));
                if flathub {
                    t.push_str("\tflathub");
                }
                t.push('\n');
            }
        } else if l == b"fin" && self.paquetes.is_some() {
            let t = self.paquetes.take().unwrap_or_default();
            let de_flathub = t.lines().filter(|l| l.ends_with("\tflathub")).count();
            println!("  [caja-linux] Arch tiene {} paquetes instalados a petición, y Flathub {} programas", t.lines().count() - de_flathub, de_flathub);
            let cambia = PAQUETES.con(|v| {
                let cambia = v.as_deref() != Some(t.as_str());
                *v = Some(t.clone());
                cambia
            });
            if cambia {
                let bien = CARPETAS.con(|v| v.as_mut().is_some_and(|c| c.guardar_propio(PAQUETES_GUARDADOS, t.as_bytes())));
                println!("  [caja-linux] la lista de paquetes, guardada para Paq: {}", if bien { "sí" } else { "no" });
            }
        } else if l == b"fin" {
            if let Some(p) = self.nueva.take() {
                let n = p.lista.lines().count();
                println!("  [caja-linux] el invitado tiene {} programas en su menú ({} con icono)", n, p.iconos.len());
                // L8: guardada, si cambió, para cuando la caja esté apagada (lo que se instala sale en el lanzador
                // también tras reiniciar DashOS).
                let bytes = en_bytes(&p);
                let cambia = PROGRAMAS.con(|v| {
                    let cambia = v.as_ref().is_none_or(|viejo| en_bytes(viejo) != bytes);
                    *v = Some(p);
                    cambia
                });
                if cambia && bytes.len() <= MAX_LISTA_GUARDADA {
                    let bien = CARPETAS.con(|v| v.as_mut().is_some_and(|c| c.guardar_propio(LISTA_GUARDADA, &bytes)));
                    println!("  [caja-linux] la lista de programas, guardada para la próxima vez: {}", if bien { "sí" } else { "no" });
                }
            }
        } else if let (Some(p), Some(resto)) = (self.nueva.as_mut(), l.strip_prefix(b"p\t")) {
            if let Ok(t) = core::str::from_utf8(resto)
                && p.lista.lines().count() < MAX_PROGRAMAS
                && !t.contains('\n')
            {
                p.lista.push_str(t);
                p.lista.push('\n');
            }
        } else if let (Some(p), Some(resto)) = (self.nueva.as_mut(), l.strip_prefix(b"icono ")) {
            let mut partes = resto.splitn(2, |&c| c == b' ');
            let (id, datos) = (partes.next().unwrap_or(b""), partes.next().unwrap_or(b""));
            if let (Ok(id), Some(png)) = (core::str::from_utf8(id), de_base64(datos))
                && !id.is_empty()
                && png.len() <= MAX_ICONO
                && png.starts_with(b"\x89PNG")
                && p.iconos.len() < MAX_PROGRAMAS
            {
                p.iconos.push((String::from(id), png));
            }
        }
    }
}

static AGENTE_LISTO: AtomicBool = AtomicBool::new(false);
/// Alguien entró en DashOS (`LANZAR_LINUX` sin nombre): la caja arranca Linux sin esperar a su primer programa.
static ENCENDER: AtomicBool = AtomicBool::new(false);

impl ExtremoConsola for Agente {
    /// Lo que escribe el agente por hvc1, por líneas: "listo" y la lista de programas (lo demás lo dice por hvc0).
    fn salida(&mut self, datos: &[u8]) {
        for &c in datos {
            if c == b'\n' {
                let l = core::mem::take(&mut self.linea);
                self.linea(l.strip_suffix(b"\r").unwrap_or(&l));
            } else if self.linea.len() < MAX_LINEA_AGENTE {
                self.linea.push(c);
            }
        }
    }
    fn hay_entrada(&self) -> bool {
        AGENTE_LISTO.load(Ordering::Acquire) && ORDENES.con(|q| !q.is_empty())
    }
    fn entrada(&mut self, buf: &mut [u8]) -> usize {
        if !AGENTE_LISTO.load(Ordering::Acquire) {
            return 0;
        }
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

/// La vCPU `k`: espera su SIPI (las secundarias), y corre: lo que hay que entregar, al kernel (sus huecos y su
/// temporizador) con el cerrojo; el invitado, sin él; y la salida, con él otra vez.
fn hilo_vcpu(k: u64) -> u64 {
    use dashos::maquina as m;
    let k = k as usize;
    if k > 0 {
        loop {
            if FIN.load(Ordering::Acquire) {
                return 0;
            }
            let s = SIPI[k].swap(0, Ordering::AcqRel);
            if s != 0 {
                let r = dashos::maquina_reiniciar_modo(LLAVES[k].load(Ordering::Acquire), ((s - 1) as u64) << 12, 0, m::MODO_REAL);
                println!("  [caja-linux] x86: la vCPU {} arranca por su SIPI en {:#x}: {}", k, (s - 1) << 12, r);
                break;
            }
            dashos::dormir_us(1_000);
        }
    }
    let llave = LLAVES[k].load(Ordering::Acquire);
    let mut inf = m::Informe::default();
    let mut irq = m::Interrupciones::default();
    let mut en_huecos = [0u8; m::LRS];
    let mut valor = 0u64;
    while !FIN.load(Ordering::Acquire) {
        CAJA.con(|c| {
            let Some((d, _)) = c.as_mut() else { return };
            let (mq, mem) = d.partes();
            if k == 0 && COMPARTIDO.aviso.swap(false, Ordering::AcqRel) {
                mq.sondear(mem);
            }
            let l = &mut mq.lapics[k];
            for h in 0..m::LRS {
                if en_huecos[h] != 0 && irq.lr[h] == 0 {
                    l.entregado(en_huecos[h]);
                    en_huecos[h] = 0;
                }
            }
            if irq.temporizador & m::TEMPORIZADOR_ENTREGADO != 0 {
                l.entregado((irq.temporizador >> 8) as u8);
            }
            for v in l.sacar_pendientes() {
                match (0..m::LRS).find(|&h| en_huecos[h] == 0 && irq.lr[h] == 0) {
                    Some(h) => {
                        irq.lr[h] = v as u64 | m::HUECO_PENDIENTE;
                        en_huecos[h] = v;
                    }
                    None => l.poner_pendiente(v),
                }
            }
            irq.temporizador = l.temporizador() | m::ESPERAR_WFI;
        });
        let r = dashos::maquina_correr_irq(llave, &mut inf, valor, &mut irq);
        valor = 0;
        SALIDAS.fetch_add(1, Ordering::Relaxed);
        let i = inf;
        let mut esperar = false;
        CAJA.con(|c| {
            let Some((d, cmos)) = c.as_mut() else { return };
            let (mq, mem) = d.partes();
            match r {
                m::LECTURA => match mq.leer_de(k, i.direccion, i.tamano as u8, mem) {
                    Some(v) => valor = v,
                    None => {
                        dashos::maquina_aborto(llave);
                    }
                },
                m::ESCRITURA => {
                    mq.escribir_de(k, i.direccion, i.tamano as u8, i.valor, mem);
                }
                m::PUERTO => {
                    let puerto = i.direccion as u16;
                    if i.x1 == 1 {
                        valor = cmos.puerto(puerto, i.tamano as u8, None).unwrap_or_else(|| mq.puerto_leer(puerto, i.tamano as u8));
                    } else if cmos.puerto(puerto, i.tamano as u8, Some(i.valor)).is_none() {
                        mq.puerto_escribir(puerto, i.valor);
                    }
                }
                m::REGISTRO => match mq.msr_de(k, i.direccion as u32, if i.x1 == 1 { None } else { Some(i.valor) }) {
                    caja_vmm::x86::maquina::Msr::Vale(v) => valor = if i.x1 == 1 { v } else { 0 },
                    caja_vmm::x86::maquina::Msr::NoExiste => {
                        dashos::maquina_aborto(llave);
                    }
                },
                m::WFI | m::INTERRUMPIDO | m::HVC => {}
                // Una página de su RAM que soltó el globo: se repone y el invitado repite el acceso. Sin memoria, se
                // espera un poco (fuera del cerrojo) y se vuelve a entrar: saldrá otra vez hasta que la haya.
                m::SIN_PAGINA => esperar = !globo::falta(i.direccion),
                r => {
                    println!("  [caja-linux] x86: la vCPU {} paró: motivo {} en {:#x} (dirección {:#x}, código {:#x})", k, r, i.pc, i.direccion, i.esr);
                    FIN.store(true, Ordering::Release);
                }
            }
            for l in mq.sacar_lineas() {
                println!("  [caja-linux] com1: {}", l);
                if l.contains("reboot: Power down") || l.contains("System halted") {
                    FIN.store(true, Ordering::Release);
                }
            }
            for p in mq.sacar_patadas() {
                let v = LLAVES.get(p).map_or(0, |x| x.load(Ordering::Acquire));
                if p != k && v != 0 {
                    dashos::maquina_patear(v);
                }
            }
            for (c, a) in mq.sacar_arranques() {
                if let (caja_vmm::x86::maquina::Arranque::Sipi(v), Some(s)) = (a, SIPI.get(c)) {
                    s.store(v as u32 + 1, Ordering::Release);
                }
            }
        });
        if esperar {
            dashos::dormir_us(10_000);
        }
    }
    // Que salgan las demás (las que duermen en su HLT).
    for l in LLAVES.iter() {
        let v = l.load(Ordering::Acquire);
        if v != 0 {
            dashos::maquina_patear(v);
        }
    }
    0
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
    let disco = match llave("disco").map(|d| DiscoNvme::abrir(d, &cuentas)).map(|r| r.and_then(|d| Instantaneas::abrir(d).map_err(|_| String::from("su cabecera no se lee")))) {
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
    // S29 y S48: la instantánea del disco. Si se pidió volver a ella con Linux en marcha, se vuelve ahora, antes de nada.
    let mut disco = disco;
    if !disco.con_sitio() {
        println!("  [caja-linux] x86: el disco de Arch no tiene sitio para instantáneas");
    } else {
        let c = disco.cabecera();
        let (usados, huecos) = disco.ocupacion();
        println!(
            "  [caja-linux] x86: el disco de Arch tiene sitio para una instantánea ({} MB); {}",
            huecos / 16,
            match c.estado {
                EstadoInstantanea::Ninguna => alloc::format!("no hay ninguna"),
                EstadoInstantanea::Tomada => alloc::format!("la hay, con {} MB de cambios guardados", usados / 16),
                EstadoInstantanea::Llena => alloc::format!("la última se llenó y ya no vale"),
            }
        );
        if c.volver {
            match disco.volver() {
                Ok(n) => {
                    println!("  [caja-linux] x86: la caja vuelve a su instantánea, como se pidió: {} trozos de 64 KB a su sitio", n);
                    ESTADO.con(|e| e.vuelta = dashos::mundos_linux::Vuelta::Hecha(n));
                }
                Err(f) => {
                    println!("  [caja-linux] x86: no se pudo volver a la instantánea: {}", por_que(f));
                    ESTADO.con(|e| e.vuelta = dashos::mundos_linux::Vuelta::Fallo);
                }
            }
        }
    }
    let sectores = disco.sectores();
    DISCO.con(|d| *d = Some(disco));
    // S7 ("arranque bajo demanda"): la caja escucha los programas que pida DashOS y no arranca Linux hasta el primero
    // (sin él, no gasta la RAM del invitado). `DASHOS_CAJA_LINUX_YA` al compilar la arranca enseguida (pruebas).
    // Al encender, `sesiones` puede no tener aún el alta de la caja (se la da `inicio` justo después de lanzarla) y
    // contesta que no. Se prueba otra vez un rato (pruebas de uso, 2026-12-12: si perdía la carrera, la caja no escuchaba
    // nunca: ni los programas del dock ni las búsquedas de Paq y Hangar llegaban a Linux).
    let mut escucha = false;
    for intento in 0..ESCUCHAR_INTENTOS {
        if escuchar_programas(sesiones) {
            escucha = true;
            if intento > 0 {
                println!("  [caja-linux] x86: sesiones la deja escuchar al intento {}", intento + 1);
            }
            break;
        }
        dashos::dormir_us(ESCUCHAR_PAUSA_US);
    }
    // `sudo` en la terminal de la caja: lo pregunta este hilo a `sesiones` (sin parar los demás).
    // SAFETY: solo se llama una vez; la pila es del hilo desde ahora.
    if dashos::hilos::crear(hilo_sudo, sesiones as u64, unsafe { &mut *PILA_SUDO.0.get() }, 0) >= 0 {
        SUDO_VIVO.store(true, Ordering::Release);
    } else {
        println!("  [caja-linux] x86: sin el hilo de sudo: sudo dirá que no");
    }
    // L8: la sesión de archivos, ya (antes de arrancar Linux): con ella, la lista de programas que mandó el invitado la
    // última vez, para el lanzador hasta que vuelva a mandarla.
    if let Some(c) = llave("archivos").and_then(|a| ficheros_caja::CarpetasCaja::abrir(a, VA_FICHEROS)) {
        CARPETAS.con(|v| *v = Some(c));
        let guardada = CARPETAS.con(|v| v.as_mut().and_then(|c| c.leer_propio(LISTA_GUARDADA, MAX_LISTA_GUARDADA)));
        match guardada.as_deref().map(de_bytes) {
            Some(Some(p)) => {
                println!("  [caja-linux] x86: la lista de programas de la última vez: {} programas", p.lista.lines().count());
                PROGRAMAS.con(|v| {
                    if v.is_none() {
                        *v = Some(p);
                    }
                });
            }
            Some(None) => println!("  [caja-linux] x86: la lista de programas guardada no vale; se espera la del invitado"),
            None => {}
        }
        // S48, paso 3: y la de los paquetes, para `paq list`.
        let paq = CARPETAS.con(|v| v.as_mut().and_then(|c| c.leer_propio(PAQUETES_GUARDADOS, MAX_PAQUETES * 260)));
        if let Some(t) = paq.and_then(|b| String::from_utf8(b).ok()) {
            println!("  [caja-linux] x86: los paquetes de Arch de la última vez: {}", t.lines().count());
            PAQUETES.con(|v| {
                if v.is_none() {
                    *v = Some(t);
                }
            });
        }
    }
    println!("  [caja-linux] x86: los programas que pida DashOS, al agente del invitado: {}", if escucha { "sí" } else { "no" });
    if escucha && option_env!("DASHOS_CAJA_LINUX_YA").is_none() {
        println!("  [caja-linux] x86: espera al primer programa de Linux para arrancar");
        while ORDENES.con(|q| q.is_empty()) && !ENCENDER.load(Ordering::Acquire) {
            dashos::dormir_us(100_000);
        }
        println!("  [caja-linux] x86: se pide un programa o entró alguien: arranca Linux");
    }
    LINUX_EN_MARCHA.store(true, Ordering::Release);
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
    let n_aparatos = 8;
    let l = linea(n_aparatos);
    let mut d = match Dominio::con_cpus(permiso, mb, bz, &[], &l, VCPUS) {
        Ok(d) => d,
        Err(e) => {
            println!("  [caja-linux] x86: {}", e);
            return 1;
        }
    };
    let mut consola = Consola::nueva(Box::new(Registro { linea: Vec::new() }));
    consola.tamaño(80, 25);
    d.mq.poner(VIRTIO, Box::new(TransporteMmio::nuevo(consola)), PINES[0]);
    d.mq.poner(VIRTIO + 0x1000, Box::new(TransporteMmio::nuevo(Bloque::nuevo(Box::new(DiscoCompartido { sectores })))), PINES[1]);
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
    d.mq.poner(VIRTIO + 0x3000, Box::new(TransporteMmio::nuevo(Consola::nueva(Box::new(Agente::default())))), PINES[3]);
    // Todo es una caja, tarea 2: el globo, como en ARM (aviso-cajas). Con memoria baja en DashOS, el invitado devuelve
    // RAM; con memoria normal, se le da otra vez. Los aparatos no tocan lo que esté en el globo.
    // Y arranca con la mitad de su RAM (con 1 GB o más; `DASHOS_CAJA_GLOBO_INICIAL_MB` al compilar la cambia): el globo
    // le da más cuando sus cifras dicen que le falta, y la devuelve cuando le sobra.
    let inicial_mb = option_env!("DASHOS_CAJA_GLOBO_INICIAL_MB").and_then(|t| t.parse::<u64>().ok()).unwrap_or(if mb >= 1024 { mb / 2 } else { 0 });
    globo::preparar_creciendo(mb << 20, inicial_mb << 20);
    d.guardar_ram(globo::libre);
    d.mq.poner(VIRTIO + 0x5000, Box::new(TransporteMmio::nuevo(Globo::con_estadisticas(Box::new(globo::GloboCaja)))), PINES[5]);
    // Tarea 4: el sonido (virtio-sound, S19), un flujo del servicio de sonido.
    let con_sonido = match llave("sonido").and_then(sonido_caja::SonidoCaja::nuevo) {
        Some(s) => {
            d.mq.poner(VIRTIO + 0x6000, Box::new(TransporteMmio::nuevo(caja_vmm::virtio::sonido::Sonido::nuevo(Box::new(s)))), PINES[6]);
            true
        }
        None => false,
    };
    // Tarea 4: las carpetas compartidas (virtio-fs), como en ChromeOS: las de `Home:Prefs/Linux/compartidas`.
    let con_ficheros = match CARPETAS.con(|v| v.is_some()) {
        true => {
            let fs = caja_vmm::virtio::ficheros::AparatoFicheros::nuevo(Box::new(CarpetasCompartidas), ETIQUETA_FICHEROS, UID_CAJA, UID_CAJA);
            d.mq.poner(VIRTIO + 0x7000, Box::new(TransporteMmio::nuevo(fs)), PINES[7]);
            true
        }
        false => false,
    };
    println!(
        "  [caja-linux] x86: bzImage de {} KB, {} MB de RAM, {} vCPU, virtio-console, virtio-blk de {} MB{}{}; arranca",
        bz.len() / 1024,
        mb,
        VCPUS,
        sectores >> 11,
        if con_red { ", virtio-net por el servicio de red" } else { "" },
        if wayland { " y vsock para el puente de Wayland" } else { "" }
    );
    println!(
        "  [caja-linux] x86: virtio-balloon para devolver RAM con memoria baja{}{}",
        if con_sonido { "; virtio-sound por el servicio de sonido" } else { "" },
        if con_ficheros { "; virtio-fs con las carpetas compartidas" } else { "" }
    );
    COMPARTIDO.vcpu0.store(d.vcpu(), Ordering::Release);
    LLAVES[0].store(d.vcpu(), Ordering::Release);
    // El aviso de memoria baja de `sesiones`, para el globo (con la vCPU 0 ya puesta: el hilo la patea).
    globo::escuchar(sesiones);
    if option_env!("DASHOS_CAJA_GLOBO_PRUEBA").is_some() {
        globo::probar();
    }
    // Las secundarias: creadas ya, paradas hasta su SIPI.
    for (j, ll) in LLAVES.iter().enumerate().skip(1) {
        let r = dashos::maquina_vcpu(d.vcpu(), j as u64, 0, 0);
        if r > 0 {
            ll.store(r as u32, Ordering::Release);
        } else {
            println!("  [caja-linux] x86: la vCPU {} no se crea ({})", j, r);
        }
    }
    let vm = d.vcpu();
    CAJA.con(|c| *c = Some((d, Cmos { indice: 0 })));
    let t0 = dashos::ahora_us();
    // Un hilo por vCPU secundaria (su pila, del montón: vive lo que la caja); la 0, en este.
    let mut hilos = Vec::new();
    for j in 1..VCPUS {
        if LLAVES[j].load(Ordering::Acquire) == 0 {
            continue;
        }
        let pila: &'static mut [u8] = Box::leak(alloc::vec![0u8; 256 << 10].into_boxed_slice());
        let h = dashos::hilos::crear(hilo_vcpu, j as u64, pila, 0);
        if h >= 0 {
            hilos.push(h);
        }
    }
    hilo_vcpu(0);
    for h in hilos {
        dashos::hilos::unir(h as u64);
    }
    COMPARTIDO.vcpu0.store(0, Ordering::Release);
    let r = "fin";
    let _ = vm;
    let _d = CAJA.con(|c| c.take()).map(|(d, _)| d);
    let salidas = SALIDAS.load(Ordering::Relaxed);
    let c = *cuentas.borrow();
    println!(
        "  [caja-linux] x86: se para a los {} s ({}), {} salidas; disco: {} lecturas ({} KB), {} escrituras ({} KB), {} errores",
        (dashos::ahora_us() - t0) / 1_000_000,
        r,
        salidas,
        c.lecturas,
        c.kb_leidos,
        c.escrituras,
        c.kb_escritos,
        c.errores
    );
    0
}
