//! DashOS: lo mínimo para escribir programas de usuario en Rust (C19).
//!
//! Las llamadas al sistema son las provisionales de `kernel/src/llamadas.rs`. En S11 se decidió que los programas
//! llamarán al kernel a través de una biblioteca: esta es su primera forma.
//!
//! Compila para AArch64 (`svc #0`) y, desde X4 (S30), para x86-64 (`syscall`, destino `x86_64-unknown-none`): las
//! mismas llamadas con los mismos números y argumentos; solo cambian los registros (`docs/referencia/kernel.md`).

#![no_std]

use core::arch::asm;
use core::fmt;

pub mod barrera;
pub mod graficos;
pub mod hid;
pub mod hid_teclas;
/// guion-firme: si un proceso sigue, leyendo `PROCESOS` por páginas sin saltarse a nadie aunque la lista cambie.
pub mod procesos_paginas;
pub mod hid_informe;
pub mod particiones;
/// El canal "disco" para los controladores de discos que no son el NVMe (X5c: AHCI).
pub mod disco_servidor;
pub mod servicio;
pub mod avisos_cliente;
/// Avisos de cambio del servicio de archivos: pedir una vigilancia (con su puerta).
pub mod vigilar;
/// Los protocolos de los servicios, compartidos con sus clientes (E7).
pub mod protocolo {
    pub mod archivos;
    pub mod avisos;
    /// X13: la ventana compartida sin copia entre los programas y el dominio de gráficos.
    pub mod compartida;
    pub mod comprobar;
    pub mod pantallas;
    pub mod red;
    pub mod selector;
    pub mod sesiones;
    pub mod sonido;
    /// S35: virtio por mensajes, entre un conductor de DashOS y el servicio de un dominio de controladores.
    pub mod virtio_msg;
    /// S35: prestar un aparato USB, entre el xHCI de DashOS y el servicio de un dominio de controladores.
    pub mod usb_prestado;
}
#[cfg(feature = "monton")]
pub mod monton;
pub mod prestados;
/// Volúmenes y asignaciones con nombre (S4b): la tabla de cada proceso y cómo se resuelve (sin dependencias: se prueba
/// en el PC).
pub mod asignaciones;
/// La tabla de llaves: qué es cada llave con que nace el programa (sin dependencias: se prueba en el PC).
pub mod llaves;
pub mod hilos;
/// K5: el hilo trata sus propios fallos (llamadas 61 y 62).
pub mod fallos;
/// La cola fija de `hilos::Cola` (rama `centro-vivo`; sin dependencias: se prueba en el PC).
pub mod anillo;
pub mod red_cliente;
/// S29: el cortafuegos de la caja Linux en el servicio de red (sin dependencias: se prueba en el PC).
pub mod cortafuegos_caja;
/// X5c: el intérprete del firmware del PHY de la RTL8125 (sin dependencias: se prueba en el PC).
pub mod rtl8125_fw;
/// S13: el cortafuegos de entrada del servicio de red, DNS, SNTP y las zonas horarias (sin dependencias: se prueban en
/// el PC).
pub mod cortafuegos;
pub mod dns;
pub mod sntp;
pub mod syslog;
pub mod zona;
/// S6, S36: el registro común en `State:Logs/` (el formato de la línea, quién ve qué, el ritmo) y los permisos
/// concedidos en texto con su frase en llano (sin dependencias: se prueban en el PC).
pub mod registro;
pub mod permisos_texto;
/// S53, fase 3: los textos de los módulos compartidos, que traduce quien los enseña (sin dependencias: se prueba en el
/// PC).
pub mod traducible;
/// S6, S36 (decisión 1 del 2026-11-16): la tanda de acciones de administrador (la lista, su frase en llano y la
/// respuesta), sin dependencias: se prueba en el PC.
pub mod tanda;
/// S48: lo que dicen la caja Linux y su agente de Arch y de Flathub, para Paq y Hangar (sin dependencias: se prueba en
/// el PC).
pub mod mundos_linux;
/// S6b, rama `cuentas`: las cuentas de usuario en `State:Accounts/` (leer, comprobar, cambiar y escribir), sin
/// dependencias: se prueba en el PC.
pub mod cuentas;
/// S53, fase 2: los ficheros de ajustes de `ENV:` con los nombres de antes, traducidos al pasar a `ENV:` (sin
/// dependencias: se prueba en el PC).
pub mod ajustes_ingles;
/// S53, fase 2, paso 6a: los cajones del `Home:` de la persona con los nombres de antes, que `sesiones` pasa al entrar
/// ella (sin dependencias: se prueba en el PC).
pub mod cajones_ingles;
#[cfg(all(target_arch = "aarch64", not(feature = "posix")))]
mod copiar;
/// X7a, X8: la memoria de código de un JIT en x86-64 (dos proyecciones del mismo objeto, escribir y ejecutar).
#[cfg(target_arch = "x86_64")]
pub mod codigo_doble;

/// Llamada al sistema en crudo: número y cinco argumentos; devuelve x0 y x1. Para pruebas y para la biblioteca.
#[cfg(target_arch = "aarch64")]
pub fn llamada(n: u64, a: [u64; 5]) -> (u64, u64) {
    let (r0, r1);
    unsafe {
        asm!("svc #0",
            in("x8") n,
            inlateout("x0") a[0] => r0,
            inlateout("x1") a[1] => r1,
            in("x2") a[2], in("x3") a[3], in("x4") a[4],
            options(nostack));
    }
    (r0, r1)
}

/// x86-64: el número en rax, los argumentos en rdi, rsi, rdx, r10 y r8; el resultado en rax y rdx (y r8, la marca de
/// `canal_leer`). `syscall` pisa rcx y r11; el kernel deja todo lo demás como estaba.
#[cfg(target_arch = "x86_64")]
pub fn llamada(n: u64, a: [u64; 5]) -> (u64, u64) {
    let (r0, r1);
    unsafe {
        asm!("syscall",
            inlateout("rax") n => r0,
            in("rdi") a[0], in("rsi") a[1],
            inlateout("rdx") a[2] => r1,
            in("r10") a[3], in("r8") a[4],
            out("rcx") _, out("r11") _,
            options(nostack));
    }
    (r0, r1)
}

/// x86-64: como `llamada`, con los tres resultados (rax, rdx y r8).
#[cfg(target_arch = "x86_64")]
fn llamada3(n: u64, a: [u64; 5]) -> (u64, u64, u64) {
    let (r0, r1, r2);
    unsafe {
        asm!("syscall",
            inlateout("rax") n => r0,
            in("rdi") a[0], in("rsi") a[1],
            inlateout("rdx") a[2] => r1,
            in("r10") a[3],
            inlateout("r8") a[4] => r2,
            out("rcx") _, out("r11") _,
            options(nostack));
    }
    (r0, r1, r2)
}

/// Escribe en la consola del sistema (provisional).
/// El kernel toma como mucho `MAX_LINEA` bytes por llamada y dice cuántos tomó (C35): se repite con el resto.
pub fn escribir(texto: &str) {
    let mut resto = texto.as_bytes();
    while !resto.is_empty() {
        let n = llamada(1, [resto.as_ptr() as u64, resto.len() as u64, 0, 0, 0]).0 as i64;
        if n <= 0 {
            return;
        }
        resto = &resto[(n as usize).min(resto.len())..];
    }
}

pub fn salir(codigo: u64) -> ! {
    llamada(2, [codigo, 0, 0, 0, 0]);
    loop {}
}

/// Un canal nuevo: devuelve sus dos llaves.
pub fn canal_crear() -> (u32, u32) {
    let (a, b) = llamada(3, [0; 5]);
    (a as u32, b as u32)
}

pub fn canal_escribir(llave: u32, datos: &[u8], llaves: &[u32]) -> i64 {
    llamada(4, [llave as u64, datos.as_ptr() as u64, datos.len() as u64, llaves.as_ptr() as u64, llaves.len() as u64]).0 as i64
}

/// Lo que `canal_pedir` espera a que haya sitio en la cola del servicio.
pub const PLAZO_COLA_US: u64 = 2_000_000;

/// Como `canal_escribir`, para pedir algo a un servicio: con su cola llena (16 mensajes de todos sus clientes), espera a
/// que haya sitio, `PLAZO_COLA_US` como mucho, y entonces `E_LIMITE`. Al arrancar piden todos a la vez, y quien se rendía
/// a la primera se quedaba sin el servicio (docs/bitacoras/cola-llena.md).
///
/// Solo hacia abajo (un programa a `sesiones` o a `archivos`, `sesiones` a `archivos`, `archivos` al disco): un servicio no
/// la usa para contestar ni para avisar a sus clientes. Así no hay dos esperándose el uno al otro: lo comprueba
/// tools/pedir_espera.py, con la lista de quién espera a quién.
pub fn canal_pedir(llave: u32, datos: &[u8], llaves: &[u32]) -> i64 {
    canal_pedir_plazo(llave, datos, llaves, PLAZO_COLA_US)
}

/// Lo que espera como mucho quien atiende a muchos (`guardian`, `sesiones`): mientras espera, no atiende a nadie.
pub const PLAZO_CORTO_US: u64 = 250_000;

/// Como `canal_pedir`, con otro plazo.
pub fn canal_pedir_plazo(llave: u32, datos: &[u8], llaves: &[u32], plazo_us: u64) -> i64 {
    let mut fin = 0;
    loop {
        // Con la cola llena, las llaves vuelven a sus números: se manda lo mismo otra vez.
        let e = canal_escribir(llave, datos, llaves);
        if e != E_LIMITE {
            return e;
        }
        let ahora = ahora_us();
        if fin == 0 {
            fin = ahora + plazo_us;
        } else if ahora >= fin {
            return e;
        }
        dormir_us(1_000);
    }
}

/// Lee un mensaje; devuelve (bytes, llaves recibidas), o un error negativo en los bytes.
pub fn canal_leer(llave: u32, bufer: &mut [u8], llaves: &mut [u32]) -> (i64, usize) {
    let (n, k) = llamada(5, [llave as u64, bufer.as_mut_ptr() as u64, bufer.len() as u64, llaves.as_mut_ptr() as u64, llaves.len() as u64]);
    (n as i64, k as usize)
}

pub fn memoria_crear(tamano: usize) -> u32 {
    llamada(7, [tamano as u64, 0, 0, 0, 0]).0 as u32
}

pub fn memoria_proyectar(llave: u32, direccion: usize, escribir: bool) -> i64 {
    llamada(8, [llave as u64, direccion as u64, if escribir { 3 } else { 1 }, 0, 0]).0 as i64
}

/// Proyecta el objeto de memoria `llave` para leer y ejecutar, nunca para escribir (H4, un JIT). Para escribir el
/// código, el mismo objeto se proyecta con `memoria_proyectar` en otra dirección; tras escribir, se limpia la caché de
/// datos (`dc cvau` por la dirección de escribir) y se invalida la de instrucciones (`ic ivau` por la de ejecutar).
pub fn memoria_proyectar_codigo(llave: u32, direccion: usize) -> i64 {
    llamada(8, [llave as u64, direccion as u64, 5, 0, 0]).0 as i64
}

/// Lo que mide el objeto de memoria `llave`, en bytes, o un error negativo (W7).
pub fn memoria_tamano(llave: u32) -> i64 {
    llamada(27, [llave as u64, 0, 0, 0, 0]).0 as i64
}

/// Pasa el hilo a la clase de plazo: `capacidad_us` de CPU cada `periodo_us` (A6, S19), o a la justa con 0. 0 si se
/// admite; E_LIMITE (-8) si su núcleo ya tiene prometido demasiado.
/// Llena `bufer` (hasta 256 bytes) con bytes al azar del kernel (R10). Devuelve si son de calidad: si el kernel tuvo
/// semilla del firmware. Sin ella, no sirven para llaves.
pub fn azar(bufer: &mut [u8]) -> Option<bool> {
    let (n, calidad) = llamada(34, [bufer.as_mut_ptr() as u64, bufer.len() as u64, 0, 0, 0]);
    (n as i64 == bufer.len() as i64).then_some(calidad == 1)
}

pub fn plazo(permiso: u32, capacidad_us: u64, periodo_us: u64) -> i64 {
    llamada(28, [permiso as u64, capacidad_us, periodo_us, 0, 0]).0 as i64
}

/// Memoria DMA (C46) con la llave de permiso `permiso`: (llave de memoria, dirección de bus), o un error negativo.
pub fn memoria_dma(permiso: u32, tamano: usize) -> (i64, u64) {
    let (a, b) = llamada(22, [permiso as u64, tamano as u64, 0, 0, 0]);
    (a as i64, b)
}

/// Un objeto de memoria disperso (llamada 57): mide `tamano` bytes (hasta 1 GB) y nace sin ninguna página puesta. Se
/// cobra al grupo de la llave `grupo` (con escribir; 0, el propio), y solo lo que tenga puesto. Devuelve la llave o un
/// error negativo. Las páginas se ponen y se sueltan con `memoria_paginas`; tocar una que no está puesta es un fallo.
pub fn memoria_dispersa(tamano: usize, grupo: u32) -> i64 {
    llamada(57, [tamano as u64, grupo as u64, 0, 0, 0]).0 as i64
}

/// Pone (`poner`) o suelta `cuantas` páginas (de 1 a 256) del objeto de memoria `llave` (con escribir) desde la
/// `primera` (llamada 58). Poner da páginas nuevas a cero, cobradas al grupo del objeto; soltar las devuelve al
/// sistema. Devuelve cuántas quedaron como se pedía, en orden desde la primera (menos de `cuantas` si al poner no cupo
/// más en el tope del grupo o no queda memoria), o un error negativo: -5 si el tramo se sale, -3 si el objeto lo tiene
/// alguien más (otro proceso, un mensaje, una vista) o la llave no deja escribir, -7 si no se pudo poner ninguna.
pub fn memoria_paginas(llave: u32, poner: bool, primera: usize, cuantas: usize) -> i64 {
    llamada(58, [llave as u64, poner as u64, primera as u64, cuantas as u64, 0]).0 as i64
}

/// Memoria para el ELF de un programa que se va a lanzar (`proceso_crear`), de `tamano` bytes a cero, cobrada al grupo
/// propio. Hasta 16 MB, un objeto normal; de ahí en adelante, uno disperso con todas sus páginas puestas (R7 de
/// docs/RUST_STD_LOOP.md: los programas grandes de Rust, estáticos, pasan de 16 MB). `None` si no cabe.
pub fn memoria_programa(tamano: usize) -> Option<u32> {
    const NORMAL: usize = 16 << 20;
    const DE_UNA_VEZ: usize = 256;
    if tamano <= NORMAL {
        let m = memoria_crear(tamano);
        return (m as i32 > 0).then_some(m);
    }
    let m = u32::try_from(memoria_dispersa(tamano, 0)).ok().filter(|&m| m != 0)?;
    let paginas = tamano.div_ceil(4096);
    let mut puestas = 0;
    while puestas < paginas {
        let n = memoria_paginas(m, true, puestas, DE_UNA_VEZ.min(paginas - puestas));
        if n <= 0 {
            cerrar(m);
            return None;
        }
        puestas += n as usize;
    }
    Some(m)
}

/// Quita la proyección de un objeto de memoria que empieza en `direccion` (C45).
pub fn memoria_quitar(direccion: usize) -> i64 {
    llamada(21, [direccion as u64, 0, 0, 0, 0]).0 as i64
}

/// Una vista (llamada 50): un objeto de memoria con páginas de otros, sin copiarlas. `paginas` son números de página
/// que cuentan seguidas las de `origenes` (llaves de memoria con derecho de leer) en su orden. La llave nueva solo lee
/// y transfiere, y mantiene vivos los orígenes. Devuelve la llave o un error negativo.
pub fn memoria_vista(origenes: &[u32], paginas: &[u32]) -> i64 {
    llamada(50, [origenes.as_ptr() as u64, origenes.len() as u64, paginas.as_ptr() as u64, paginas.len() as u64, 0]).0 as i64
}

/// Apaga (`reiniciar` falso) o reinicia la máquina (llamada 51), con el permiso de apagar (solo lo tiene `sesiones`).
/// Si se puede, no vuelve; si no, un error negativo (-6 si la llave no es el permiso, -10 si la placa no sabe).
pub fn apagar(permiso: u32, reiniciar: bool) -> i64 {
    llamada(51, [permiso as u64, reiniciar as u64, 0, 0, 0]).0 as i64
}

/// Proyecta los registros de un aparato (llave de registros) en `direccion` (C20).
pub fn registros_proyectar(llave: u32, direccion: usize) -> i64 {
    llamada(9, [llave as u64, direccion as u64, 0, 0, 0]).0 as i64
}

/// En x86 (X6): el proceso puede usar con `in` y `out` los puertos de E/S de `llave` (una llave de puertos). En ARM
/// no hay llaves de puertos.
pub fn puertos_permitir(llave: u32) -> i64 {
    llamada(59, [llave as u64, 0, 0, 0, 0]).0 as i64
}

/// La interrupción de `llave` llegará como mensaje (su número, 4 bytes) al otro lado de `canal`.
pub fn interrupcion_asociar(llave: u32, canal: u32) -> i64 {
    llamada(10, [llave as u64, canal as u64, 0, 0, 0]).0 as i64
}

/// Un temporizador (C49): avisa al otro lado de `canal` dentro de `primero_us` y, si `periodo_us` no es 0, cada
/// `periodo_us` después. El aviso son 8 bytes: cuántas veces ha vencido desde el último que se pudo entregar. La
/// resolución es de 10 ms. Se para al cerrar su llave. Devuelve la llave o un error negativo.
pub fn temporizador_crear(canal: u32, primero_us: u64, periodo_us: u64) -> i64 {
    llamada(24, [canal as u64, primero_us, periodo_us, 0, 0]).0 as i64
}

/// Devuelve al sistema la memoria DMA en cuarentena de un permiso (auditoría de la fase 4, M5). Se llama cuando el
/// aparato ya está reiniciado. Devuelve cuántas páginas, o un error negativo.
pub fn dma_liberar(permiso: u32) -> i64 {
    llamada(26, [permiso as u64, 0, 0, 0, 0]).0 as i64
}

/// Una llave de registros o de memoria del firmware que solo cubre `tamano` bytes desde `desde` (páginas enteras).
/// Devuelve la llave nueva o un error negativo (M4).
pub fn registros_recortar(llave: u32, desde: u64, tamano: u64) -> i64 {
    llamada(25, [llave as u64, desde, tamano, 0, 0]).0 as i64
}

/// Suelta una llave.
pub fn cerrar(llave: u32) -> i64 {
    llamada(6, [llave as u64, 0, 0, 0, 0]).0 as i64
}

/// Espera `us` microsegundos sin gastar CPU, con un temporizador de un solo disparo en un canal propio.
pub fn dormir_us(us: u64) {
    // Llamada 30 (M2b): una sola llamada, y despierta el reloj del propio núcleo. Con un kernel que no la tenga, por
    // un temporizador y un canal, como antes.
    if llamada(30, [us.max(1), 0, 0, 0, 0]).0 == 0 {
        return;
    }
    let (a, b) = canal_crear();
    let t = temporizador_crear(b, us.max(1), 0);
    if t > 0 {
        let mut buf = [0u8; 8];
        let mut ll = [0u32; 1];
        canal_leer(a, &mut buf, &mut ll);
        cerrar(t as u32);
    }
    cerrar(a);
    cerrar(b);
}

/// Microsegundos desde que arrancó la máquina, con el contador de la CPU.
pub fn ahora_us() -> u64 {
    (contador() as u128 * 1_000_000 / frecuencia().max(1) as u128) as u64
}

/// El contador de la CPU: el virtual en ARM (CNTVCT_EL0), el TSC en x86-64.
#[cfg(target_arch = "aarch64")]
pub fn contador() -> u64 {
    let t: u64;
    unsafe { asm!("isb", "mrs {}, cntvct_el0", out(reg) t) };
    t
}

#[cfg(target_arch = "x86_64")]
pub fn contador() -> u64 {
    let (bajo, alto): (u32, u32);
    unsafe { asm!("lfence", "rdtsc", out("eax") bajo, out("edx") alto, options(nostack, nomem)) };
    (alto as u64) << 32 | bajo as u64
}

/// Cuentas por segundo de `contador`: CNTFRQ_EL0 en ARM; en x86-64, la que dejó el kernel en rdi al arrancar el
/// programa (`programa!`).
#[cfg(target_arch = "aarch64")]
pub fn frecuencia() -> u64 {
    let f: u64;
    unsafe { asm!("mrs {}, cntfrq_el0", out(reg) f) };
    f
}

#[cfg(target_arch = "x86_64")]
pub fn frecuencia() -> u64 {
    FRECUENCIA.load(core::sync::atomic::Ordering::Relaxed)
}

/// x86-64: la frecuencia del TSC, que el kernel da en rdi al arrancar. La guarda `_start` (`programa!`).
#[cfg(target_arch = "x86_64")]
pub static FRECUENCIA: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Nanosegundos desde que arrancó la máquina, con el contador de la CPU (para medir cosas de pocos µs).
#[cfg(target_arch = "aarch64")]
pub fn ahora_ns() -> u64 {
    let (t, f): (u64, u64);
    unsafe { asm!("isb", "mrs {}, cntvct_el0", "mrs {}, cntfrq_el0", out(reg) t, out(reg) f) };
    (t as u128 * 1_000_000_000 / f.max(1) as u128) as u64
}

#[cfg(target_arch = "x86_64")]
pub fn ahora_ns() -> u64 {
    (contador() as u128 * 1_000_000_000 / frecuencia().max(1) as u128) as u64
}

/// A14: la hora del calendario, en nanosegundos desde 1970 (UTC); 0 si el sistema no la sabe (la Pi 4 no tiene reloj).
pub fn hora_ns() -> u64 {
    llamada(39, [0; 5]).0
}

/// S13: pone la hora del calendario (nanosegundos desde 1970, UTC), con el permiso del reloj (solo lo tiene `hora`). 0
/// si se puso; `E_ARGUMENTO` si no es creíble (anterior a 2024), y otro error si la llave no es el permiso.
pub fn hora_poner(permiso: u32, ns: u64) -> i64 {
    llamada(39, [1, permiso as u64, ns, 0, 0]).0 as i64
}

/// Sin hipervisor (H9): el kernel no arrancó en EL2.
pub const E_NO_HAY: i64 = -10;

/// Una máquina virtual (caja Linux, H9) con el permiso `permiso` y el objeto de memoria `memoria` como su RAM, que el
/// invitado ve desde la dirección física `ipa`; empieza en `entrada`, en EL1, con la MMU apagada y `x0` en su x0.
/// Devuelve su llave o un error negativo (`E_NO_HAY` sin hipervisor). Se para y se suelta al cerrar la llave.
pub fn maquina_crear(permiso: u32, memoria: u32, ipa: u64, entrada: u64, x0: u64) -> i64 {
    llamada(45, [permiso as u64, memoria as u64, ipa, entrada, x0]).0 as i64
}

/// Más RAM para el invitado de la máquina `llave`: el objeto de memoria `memoria`, desde `ipa`. 0 o un error negativo.
pub fn maquina_memoria(llave: u32, memoria: u32, ipa: u64) -> i64 {
    llamada(47, [llave as u64, memoria as u64, ipa, 0, 0]).0 as i64
}

/// El globo de la máquina `llave` (llamada 55): suelta (`soltar`) o repone las páginas del invitado en las direcciones
/// `dirs` (alineadas a 4 KB, dentro de su RAM; hasta `MAX_GLOBO`). Soltar, solo con memoria que no tiene nadie más que
/// la máquina y quien llama (las demás se saltan): cuántas se soltaron. Reponer: cuántas de las primeras de `dirs` están
/// ya (las que estaban también cuentan; se para en la primera que no se pudo poner, sin memoria o fuera del cupo). O un
/// error negativo.
pub fn maquina_globo(llave: u32, soltar: bool, dirs: &[u64]) -> i64 {
    maquina_globo_cuenta(llave, soltar, dirs).0
}

/// Como `maquina_globo`, y además cuántas se soltaron o se pusieron nuevas de verdad (al reponer, sin las que ya
/// estaban).
pub fn maquina_globo_cuenta(llave: u32, soltar: bool, dirs: &[u64]) -> (i64, u64) {
    let (r, nuevas) = llamada(55, [llave as u64, !soltar as u64, dirs.as_ptr() as u64, dirs.len() as u64, 0]);
    (r as i64, if (r as i64) < 0 { 0 } else { nuevas })
}

/// Páginas como mucho en una llamada a `maquina_globo`.
pub const MAX_GLOBO: usize = 256;

/// Lo que dice `maquina_correr` de por qué volvió el invitado (`kernel/src/maquinas.rs`).
pub mod maquina {
    /// X11, lo que dice `maquina_aparato`: las interrupciones del aparato pasan por el remapeo de la IOMMU (si no, el
    /// aparato podría mandar cualquier MSI); se le hizo FLR.
    pub const APARATO_REMAPEADAS: u64 = 1;
    pub const APARATO_FLR: u64 = 2;
    /// X12: en las banderas de `maquina_aparato`, los bits 15:8 dicen cuántas interrupciones tiene el aparato (una por
    /// entrada de su MSI-X, de las primeras; 1 con MSI).
    pub const APARATO_VECTORES_DESDE: u32 = 8;
    /// X11, las banderas de una BAR (`maquina_aparato_info`): de 64 bits, prefetchable, de E/S.
    pub const BAR_64: u64 = 1;
    pub const BAR_PREFETCH: u64 = 2;
    pub const BAR_ES: u64 = 4;
    pub const HVC: i64 = 1;
    pub const LECTURA: i64 = 2;
    pub const ESCRITURA: i64 = 3;
    pub const WFI: i64 = 4;
    pub const INTERRUMPIDO: i64 = 5;
    pub const FALLO: i64 = 6;
    /// Un registro del sistema atrapado: en `direccion`, su codificación; `x1` = 1 si lee. En x86 (X10), RDMSR o WRMSR:
    /// `direccion` es la MSR y el valor, edx:eax.
    pub const REGISTRO: i64 = 7;
    /// Solo x86 (X10): IN u OUT. `direccion` es el puerto, `tamano` 1, 2 o 4, `x1` = 1 si es IN (el `valor` de la
    /// siguiente vuelta va a al, ax o eax); en OUT, `valor`.
    pub const PUERTO: i64 = 8;
    /// El invitado tocó una página de su RAM que no está (la soltó el globo, llamada 55, y no se ha repuesto): en
    /// `direccion`, la física del invitado; `x1` = 1 si escribía. La máquina sigue: el servicio la repone
    /// (`maquina_globo`) y, al volver a entrar, el invitado repite el acceso. Si no hay memoria, puede esperar y
    /// volver a entrar sin reponerla: saldrá otra vez igual.
    pub const SIN_PAGINA: i64 = 9;

    /// x86 (X10), en `Interrupciones::lr`: el vector (bits 7:0) se entrega en cuanto el invitado pueda; el kernel deja
    /// a 0 el hueco al entregarlo.
    pub const HUECO_PENDIENTE: u64 = 1 << 8;
    /// x86, en `Interrupciones::temporizador`, de vuelta: se entregó la interrupción del temporizador (el plazo del TSC
    /// del invitado). El servicio pone el bit 0 (encendido) y el vector en los bits 15:8.
    pub const TEMPORIZADOR_ENTREGADO: u64 = 1 << 18;
    /// x86: los modos en que empieza una vCPU con `maquina_reiniciar_modo`: protegido de 32 bits plano (el de
    /// `maquina_crear`) o real (como tras una SIPI: CS = entrada / 16).
    pub const MODO_PROTEGIDO: u64 = 0;
    pub const MODO_REAL: u64 = 1;

    /// El informe de una salida: motivo, PC, dirección física del invitado, valor, tamaño (o número del HVC), ESR,
    /// x1 y x2 (en un HVC), las cuentas del contador que pasó fuera del kernel, x3 (en un HVC), el plazo del
    /// temporizador virtual del invitado (en cuentas del contador; `u64::MAX` si está apagado o enmascarado), señales
    /// (`PENDIENTE`) y los microsegundos que durmió en el kernel en sus WFI (con `ESPERAR_WFI`).
    #[derive(Clone, Copy)]
    #[repr(C)]
    pub struct Informe {
        pub motivo: u64,
        pub pc: u64,
        pub direccion: u64,
        pub valor: u64,
        pub tamano: u64,
        pub esr: u64,
        pub x1: u64,
        pub x2: u64,
        pub cuentas: u64,
        pub x3: u64,
        pub plazo: u64,
        pub senales: u64,
        pub dormido_us: u64,
    }

    impl Default for Informe {
        fn default() -> Self {
            Self { motivo: 0, pc: 0, direccion: 0, valor: 0, tamano: 0, esr: 0, x1: 0, x2: 0, cuentas: 0, x3: 0, plazo: u64::MAX, senales: 0, dormido_us: 0 }
        }
    }

    /// En `Informe::senales`: hay una interrupción pendiente en los registros de lista (un WFI no tiene que esperar).
    pub const PENDIENTE: u64 = 1;

    /// En `Interrupciones::temporizador`: un WFI sin nada pendiente duerme el hilo en el kernel hasta el plazo del
    /// temporizador del invitado (y entonces vuelve a entrar él solo), una patada (`maquina_patear`) o 100 ms, en vez de
    /// volver al servicio.
    pub const ESPERAR_WFI: u64 = 1 << 17;

    /// Cuántas vCPU puede tener una máquina (las interfaces de CPU del GICv2).
    pub const MAX_VCPUS: usize = 8;

    /// Registros de lista del servicio en el bloque de interrupciones.
    pub const LRS: usize = 8;

    /// El bloque de interrupciones de `maquina_correr_irq` (`kernel/src/maquinas.rs`): `lrs` lo pone el kernel (cuántos
    /// registros de lista puede llenar el servicio; 0 sin GIC virtual); `temporizador` lo pone el servicio (bit 0
    /// habilitado, [15:8] prioridad, bit 16 grupo 1: como tiene el invitado la PPI 27 en su distribuidor; bit 17,
    /// `ESPERAR_WFI`); `lr`, los
    /// registros de lista del GICv2 (sin el bit HW): los pone el servicio y vuelven como los dejó el invitado.
    #[derive(Default, Clone, Copy)]
    #[repr(C)]
    pub struct Interrupciones {
        pub lrs: u64,
        pub temporizador: u64,
        pub lr: [u64; LRS],
    }

    /// x0..x30, PC y PSTATE de una vCPU. En x86 (X10), el mismo tamaño: rax, rcx, rdx, rbx, rsp, rbp, rsi, rdi, r8 a
    /// r15, rip, rflags, cr0, cr2, cr3, cr4 y EFER (de cr0 en adelante solo se leen) y el resto a 0.
    pub const REGISTROS: usize = 33;

    /// Lo que necesita el servicio de la caja Linux además de la RAM de su invitado: las tablas de la etapa 2, su
    /// montón (el disco del invitado, la ventana de la terminal), las pilas de sus hilos y las memorias del puente de
    /// Wayland (los búferes de los programas gráficos de Linux, hasta `wayland::puente::MAX_MEMORIA_TOTAL`, 64 MB) y
    /// la virtio-gpu de la caja (S25: 8 MB de recursos y 1,2 MB de la ventana de su pantalla).
    pub const MARGEN_SERVICIO: u64 = 106 << 20;

    /// La RAM de serie del invitado de la caja Linux con `ram` bytes en la máquina (decisiones del usuario del
    /// 2026-11-12 y del 2026-11-13): 1 GB con 8 GB o más, 512 MB con 4 GB o más, 256 MB con 2 GB o más y 128 MB con
    /// menos (con 1 GB, Firefox abre en unos 23 s en QEMU; con 512 MB, en 33 a 44). La caja pide eso más
    /// `MARGEN_SERVICIO`. Con algo de holgura por debajo de cada umbral: el kernel no cuenta lo que se queda el
    /// firmware.
    pub fn memoria_invitado(ram: u64) -> u64 {
        const HOLGURA: u64 = 128 << 20;
        if ram + HOLGURA >= 8 << 30 {
            1 << 30
        } else if ram + HOLGURA >= 4 << 30 {
            512 << 20
        } else if ram + HOLGURA >= 2 << 30 {
            256 << 20
        } else {
            128 << 20
        }
    }

    /// La RAM del invitado con `pedida` bytes pedidos al compilar el kernel (`DASHOS_CAJA_LINUX_MB`, en el objeto
    /// "sistema"; caja-linux-grandes): sin pedir (0), la regla de serie (`memoria_invitado`). Lo pedido va en MB
    /// enteros, con 64 MB como poco y, como mucho, la mitad de la RAM de la máquina.
    pub fn memoria_invitado_con(ram: u64, pedida: u64) -> u64 {
        if pedida == 0 {
            return memoria_invitado(ram);
        }
        let tope = (ram / 2).max(64 << 20);
        (pedida.clamp(64 << 20, tope) >> 20) << 20
    }

    /// Lo pedido para el invitado de la caja Linux en el objeto "sistema" (bytes 16 a 23), o 0 (la regla de serie).
    pub fn memoria_pedida(datos: &[u8]) -> u64 {
        datos.get(16..24).map_or(0, |b| u64::from_le_bytes(b.try_into().unwrap_or([0; 8])))
    }

    /// Lo que dice el objeto "sistema" del paquete de arranque: la RAM de la máquina en bytes y si hay hipervisor.
    pub fn sistema(datos: &[u8]) -> Option<(u64, bool)> {
        let ram = u64::from_le_bytes(datos.get(0..8)?.try_into().ok()?);
        let hiper = u64::from_le_bytes(datos.get(8..16)?.try_into().ok()?);
        Some((ram, hiper != 0))
    }
}

/// Entra en el invitado de la máquina `llave` hasta que sale; `valor` contesta a una lectura pendiente. Devuelve el
/// motivo (`maquina::*`) o un error negativo.
pub fn maquina_correr(llave: u32, informe: &mut maquina::Informe, valor: u64) -> i64 {
    llamada(46, [llave as u64, informe as *mut maquina::Informe as u64, valor, 0, 0]).0 as i64
}

/// Como `maquina_correr`, con el bloque de interrupciones (el GIC virtual del invitado).
pub fn maquina_correr_irq(llave: u32, informe: &mut maquina::Informe, valor: u64, irq: &mut maquina::Interrupciones) -> i64 {
    llamada(46, [llave as u64, informe as *mut maquina::Informe as u64, valor, irq as *mut maquina::Interrupciones as u64, 0]).0 as i64
}

/// x0..x30, PC y PSTATE de la vCPU parada de la máquina `llave`. 0 o un error negativo.
pub fn maquina_registros(llave: u32, r: &mut [u64; maquina::REGISTROS]) -> i64 {
    llamada(48, [llave as u64, 0, r.as_mut_ptr() as u64, 0, 0]).0 as i64
}

/// Cambia x0..x30, PC y PSTATE de la vCPU parada (PSTATE: AArch64, EL0 o EL1; el kernel lo sanea).
pub fn maquina_poner_registros(llave: u32, r: &[u64; maquina::REGISTROS]) -> i64 {
    llamada(48, [llave as u64, 1, r.as_ptr() as u64, 0, 0]).0 as i64
}

/// Un aborto externo para el invitado en lugar de su último acceso a un aparato (no hay nada en esa dirección).
pub fn maquina_aborto(llave: u32) -> i64 {
    llamada(48, [llave as u64, 2, 0, 0, 0]).0 as i64
}

/// Proyecta la GICV del GIC virtual en la dirección física del invitado `ipa` (donde espera la interfaz de CPU de su
/// GIC). `E_NO_HAY` sin GIC virtual.
pub fn maquina_gicv(llave: u32, ipa: u64) -> i64 {
    llamada(48, [llave as u64, 3, ipa, 0, 0]).0 as i64
}

/// Otra vCPU de la máquina de la vCPU `llave`: la número `numero` (su MPIDR; menos de `maquina::MAX_VCPUS` y que no
/// esté ya), que empieza en `entrada` con `x0`. Comparte la memoria del invitado. Su llave o un error negativo.
pub fn maquina_vcpu(llave: u32, numero: u64, entrada: u64, x0: u64) -> i64 {
    llamada(48, [llave as u64, 4, numero, entrada, x0]).0 as i64
}

/// La vCPU parada `llave`, como recién encendida (PSCI CPU_ON): en `entrada`, con `x0`, la MMU apagada y lo demás a 0.
pub fn maquina_reiniciar(llave: u32, entrada: u64, x0: u64) -> i64 {
    llamada(48, [llave as u64, 5, entrada, x0, 0]).0 as i64
}

/// x86 (X10): como `maquina_reiniciar`, en el modo `modo` (`maquina::MODO_PROTEGIDO` o `maquina::MODO_REAL`).
pub fn maquina_reiniciar_modo(llave: u32, entrada: u64, x0: u64, modo: u64) -> i64 {
    llamada(48, [llave as u64, 5, entrada, x0, modo]).0 as i64
}

/// Saca a la vCPU `llave` de su invitado en cuanto pueda (corra en otro núcleo o duerma en un WFI); si no corre, la
/// próxima vez vuelve sin entrar. Para cuando se deja algo para ella.
pub fn maquina_patear(llave: u32) -> i64 {
    llamada(48, [llave as u64, 6, 0, 0, 0]).0 as i64
}

/// Para la máquina entera de la vCPU `llave`: todas sus vCPU salen y ya no vuelven a entrar (`E_CERRADO`).
pub fn maquina_parar(llave: u32) -> i64 {
    llamada(48, [llave as u64, 7, 0, 0, 0]).0 as i64
}

/// X11 (solo x86, llamada 60): pasa el aparato del PCIe `aparato` (una llave de aparato) a la máquina de la vCPU
/// `llave`. Devuelve (la llave de su interrupción, 0 si no tiene MSI, o un error negativo; las banderas:
/// `maquina::APARATO_REMAPEADAS`, `maquina::APARATO_FLR`). `E_NO_HAY` sin IOMMU o sin hipervisor; `E_LIMITE` si ya está
/// en una máquina.
pub fn maquina_aparato(llave: u32, aparato: u32) -> (i64, u64) {
    let (r, b) = llamada(60, [llave as u64, aparato as u64, 0, 0, 0]);
    (r as i64, b)
}

/// X12: una llave nueva de la interrupción `k` del aparato (ya en la máquina): la de la entrada `k` de su MSI-X. Devuelve
/// (la llave o un error negativo, su número: el que llega en el mensaje de `interrupcion_asociar`).
pub fn maquina_aparato_interrupcion(llave: u32, aparato: u32, k: u64) -> (i64, u32) {
    let (r, n) = llamada(60, [llave as u64, aparato as u64, 5, k, 0]);
    (r as i64, n as u32)
}

/// X11: proyecta la BAR `bar` del aparato (ya en la máquina) en la dirección física del invitado `gpa` (sin caché, sin
/// las páginas de la tabla de MSI-X). 0 o un error negativo.
pub fn maquina_aparato_bar(llave: u32, aparato: u32, bar: u64, gpa: u64) -> i64 {
    llamada(60, [llave as u64, aparato as u64, 1, bar, gpa]).0 as i64
}

/// X11: (tamaño, banderas `maquina::BAR_*`) de la BAR `bar` del aparato; tamaño 0 si no hay. O un error negativo.
pub fn maquina_aparato_info(llave: u32, aparato: u32, bar: u64) -> (i64, u64) {
    let (r, b) = llamada(60, [llave as u64, aparato as u64, 2, bar, 0]);
    (r as i64, b)
}

/// X11: lee `bytes` (1, 2 o 4) de la configuración del aparato en `off`. Las BAR y la ROM dan 0.
pub fn maquina_aparato_leer(llave: u32, aparato: u32, off: u64, bytes: u64) -> i64 {
    llamada(60, [llave as u64, aparato as u64, 3, off, bytes]).0 as i64
}

/// X11: escribe `bytes` (1, 2 o 4) de `valor` en la configuración del aparato en `off`. `E_DERECHOS` si es algo que el
/// invitado no puede cambiar (las BAR, la MSI, las capacidades: los emula el monitor).
pub fn maquina_aparato_escribir(llave: u32, aparato: u32, off: u64, bytes: u64, valor: u64) -> i64 {
    llamada(60, [llave as u64, aparato as u64, 4, off | bytes << 16, valor]).0 as i64
}

/// S35, paso 2: presta al invitado de la máquina `llave` los registros de la llave `registros`, en su misma dirección
/// física (sus accesos van al aparato, sin salir al servicio). 0 o un error negativo.
pub fn maquina_prestar_registros(llave: u32, registros: u32) -> i64 {
    llamada(48, [llave as u64, 40, registros as u64, 0, 0]).0 as i64
}

/// S35, paso 2: el objeto de memoria DMA `memoria`, visto por el invitado en su dirección de bus (la zona de DMA del
/// aparato prestado; sin IOMMU, solo en QEMU). 0 o un error negativo.
pub fn maquina_dma_identidad(llave: u32, memoria: u32) -> i64 {
    llamada(48, [llave as u64, 41, memoria as u64, 0, 0]).0 as i64
}

/// Barrera de memoria entre núcleos (`dmb ish`): lo escrito antes lo ven los demás antes que lo escrito después. Para
/// la memoria que se comparte con un invitado (sus colas de virtio).
pub fn barrera() {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        asm!("dmb ish", options(nostack, preserves_flags))
    };
    #[cfg(target_arch = "x86_64")]
    barrera::total();
}

/// Interrupción atendida: el kernel la vuelve a habilitar.
pub fn interrupcion_terminar(llave: u32) -> i64 {
    llamada(11, [llave as u64, 0, 0, 0, 0]).0 as i64
}

/// Lanza un proceso con el ELF que hay en el objeto de memoria `memoria` (sus primeros `tamano` bytes). `llaves` pasan
/// a ser sus llaves 1, 2... Devuelve la llave del proceso o un error negativo (C39).
pub fn proceso_crear(memoria: u32, tamano: usize, llaves: &[u32]) -> i64 {
    proceso_crear_en(0, memoria, tamano, llaves)
}

/// Como `proceso_crear`, en el grupo de la llave `grupo` (0: el propio). C42.
pub fn proceso_crear_en(grupo: u32, memoria: u32, tamano: usize, llaves: &[u32]) -> i64 {
    llamada(12, [memoria as u64, tamano as u64, llaves.as_ptr() as u64, llaves.len() as u64, grupo as u64]).0 as i64
}

/// Como `proceso_crear_en`, diciendo qué es cada llave: `nombres[i]` es el de `llaves[i]` (`llaves::nombre16`). El
/// programa los lee con `llaves::Tabla::leer`. `E_ARGUMENTO` si no hay un nombre por llave o son más de 8.
pub fn proceso_crear_con_nombres(grupo: u32, memoria: u32, tamano: usize, llaves: &[u32], nombres: &[[u8; llaves::NOMBRE]]) -> i64 {
    if llaves.len() > llaves::MAX || nombres.len() != llaves.len() {
        return E_ARGUMENTO;
    }
    // Un solo bloque: los números de llave y, detrás, sus nombres.
    let mut b = [0u8; (4 + llaves::NOMBRE) * llaves::MAX];
    for (i, l) in llaves.iter().enumerate() {
        b[4 * i..4 * i + 4].copy_from_slice(&l.to_ne_bytes());
    }
    let o = 4 * llaves.len();
    for (i, n) in nombres.iter().enumerate() {
        b[o + llaves::NOMBRE * i..o + llaves::NOMBRE * (i + 1)].copy_from_slice(n);
    }
    llamada(12, [memoria as u64, tamano as u64, b.as_ptr() as u64, llaves.len() as u64 | llaves::CON_NOMBRES, grupo as u64]).0 as i64
}

/// Un subgrupo del propio con un tope de `tope` bytes (C42). Desde S3 es un tope y no una reserva: no se aparta nada
/// del propio (solo los 512 bytes del grupo), y los topes de los hijos pueden sumar más que la máquina.
pub fn grupo_crear(tope: u64) -> i64 {
    llamada(18, [tope, 0, 0, 0, 0]).0 as i64
}

pub fn grupo_matar(grupo: u32) -> i64 {
    llamada(19, [grupo as u64, 0, 0, 0, 0]).0 as i64
}

/// (tope, usado) en bytes, o un error negativo en el tope. Lo usado cuenta lo de sus subgrupos.
pub fn grupo_uso(grupo: u32) -> (i64, u64) {
    let (a, b) = llamada(20, [grupo as u64, 0, 0, 0, 0]);
    (a as i64, b)
}

/// S3 (topar con el cupo deja rastro): las veces que un cobro al grupo no cupo por un tope (el suyo o uno de encima,
/// no el de la máquina entera); negativo si la llave no vale. Solo sube: quien lo vigila compara con lo de antes.
pub fn grupo_topado(grupo: u32) -> i64 {
    let (r0, r3): (u64, u64);
    // x86-64: el cuarto resultado vuelve en r10 (`Marco::poner_x3`).
    #[cfg(target_arch = "x86_64")]
    unsafe {
        asm!("syscall",
            inlateout("rax") 20u64 => r0,
            in("rdi") grupo as u64, in("rsi") 0u64,
            inlateout("rdx") 0u64 => _,
            inlateout("r10") 0u64 => r3,
            inlateout("r8") 0u64 => _,
            out("rcx") _, out("r11") _,
            options(nostack));
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        asm!("svc #0",
            in("x8") 20u64,
            inlateout("x0") grupo as u64 => r0,
            inlateout("x1") 0u64 => _,
            inlateout("x2") 0u64 => _,
            inlateout("x3") 0u64 => r3,
            in("x4") 0u64,
            options(nostack));
    }
    if (r0 as i64) < 0 { r0 as i64 } else { r3 as i64 }
}

/// (tope, usado con sus subgrupos, usado sin ellos) en bytes, o un error negativo en el tope (S3).
pub fn grupo_uso_propio(grupo: u32) -> (i64, u64, u64) {
    let (r0, r1, r2): (u64, u64, u64);
    #[cfg(target_arch = "x86_64")]
    {
        (r0, r1, r2) = llamada3(20, [grupo as u64, 0, 0, 0, 0]);
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        asm!("svc #0",
            in("x8") 20u64,
            inlateout("x0") grupo as u64 => r0,
            inlateout("x1") 0u64 => r1,
            inlateout("x2") 0u64 => r2,
            in("x3") 0u64, in("x4") 0u64,
            options(nostack));
    }
    (r0 as i64, r1, r2)
}

/// S3: que el kernel avise de la memoria baja al otro lado de `canal` (con escribir), con el permiso de memoria (solo lo
/// tiene `sesiones`). Mensajes de 24 bytes: nivel (u32: 0 normal, 1 baja), 0 (u32), bytes libres para procesos (u64) y
/// los que había al arrancar (u64). 0 o un error negativo.
pub fn memoria_aviso(permiso: u32, canal: u32) -> i64 {
    llamada(53, [permiso as u64, canal as u64, 0, 0, 0]).0 as i64
}

/// S3: pone `tope` bytes de tope al grupo de la llave `grupo` (con escribir). El propio grupo y los de encima no se
/// pueden (-3). Uno por debajo de lo usado vale: no se quita nada, y no se cobra más hasta que baje. 0 o un error.
pub fn grupo_tope(grupo: u32, tope: u64) -> i64 {
    llamada(54, [grupo as u64, tope, 0, 0, 0]).0 as i64
}


/// Trasfondo (llamada 52): microsegundos de CPU del grupo `grupo` (su llave, con leer) y sus subgrupos, vivos y
/// muertos; con 0, los del grupo propio. Negativo si no se puede.
pub fn cpu_tiempo(grupo: u32) -> i64 {
    llamada(52, [grupo as u64, 0, 0, 0, 0]).0 as i64
}

/// Trasfondo: un contador del kernel (llamada 29, `medir`). 3 = µs ociosos del núcleo `n`; 5 y 6 = páginas de RAM y
/// libres; 14 = los núcleos en marcha (un bit por núcleo). Negativo si no existe.
pub fn medir(que: u64, n: u64) -> i64 {
    llamada(29, [que, n, 0, 0, 0]).0 as i64
}

pub fn proceso_matar(proceso: u32) -> i64 {
    llamada(13, [proceso as u64, 0, 0, 0, 0]).0 as i64
}

/// Espera a que acabe: (clase, código). Clase 0 salió con ese código, 1 lo mataron, 2 murió por un fallo.
pub fn proceso_esperar(proceso: u32) -> (i64, u64) {
    let (a, b) = llamada(14, [proceso as u64, 0, 0, 0, 0]);
    (a as i64, b)
}

/// Venció el plazo de `canal_leer_plazo` (K7).
pub const E_PLAZO: i64 = -9;
/// Un argumento que no vale.
pub const E_ARGUMENTO: i64 = -1;
/// El otro lado del canal ya no está.
pub const E_CERRADO: i64 = -4;
/// La llave no tiene los derechos que hacen falta, o es algo que no se deja cambiar.
pub const E_DERECHOS: i64 = -3;
/// Un límite: la tabla de llaves o la cola del canal llenas (`canal_escribir`).
pub const E_LIMITE: i64 = -8;

/// Como `canal_leer_marca`, pero esperando como mucho `plazo_us` microsegundos (0 es sin plazo): al vencer, `E_PLAZO`
/// (K7). Caben hasta 65535 llaves.
pub fn canal_leer_plazo(llave: u32, bufer: &mut [u8], llaves: &mut [u32], plazo_us: u64) -> (i64, usize, u64) {
    let (n, k, m): (u64, u64, u64);
    #[cfg(target_arch = "x86_64")]
    {
        (n, k, m) = llamada3(35, [llave as u64, bufer.as_mut_ptr() as u64, bufer.len() as u64, llaves.as_mut_ptr() as u64, (llaves.len() as u64).min(0xffff) | plazo_us << 16]);
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        core::arch::asm!("svc #0",
            in("x8") 35u64,
            inlateout("x0") llave as u64 => n,
            inlateout("x1") bufer.as_mut_ptr() as u64 => k,
            inlateout("x2") bufer.len() as u64 => m,
            in("x3") llaves.as_mut_ptr() as u64, in("x4") (llaves.len() as u64).min(0xffff) | plazo_us << 16,
            options(nostack));
    }
    (n as i64, k as usize, m)
}

/// Cuando acabe el proceso de la llave `proceso`, el kernel escribe por `canal` 16 bytes: clase y código como en
/// `proceso_esperar` (u64 little-endian), con la marca de esa llave (K7). Si ya acabó, al momento.
/// El número del proceso de la llave `proceso` en el kernel (U6): no se repite.
pub fn proceso_numero(proceso: u32) -> i64 {
    llamada(37, [proceso as u64, 0, 0, 0, 0]).0 as i64
}

/// Los números de los procesos vivos del grupo `grupo` en `sal` (hasta 64); devuelve cuántos hay.
pub fn grupo_procesos(grupo: u32, sal: &mut [u64]) -> i64 {
    llamada(38, [grupo as u64, sal.as_mut_ptr() as u64, sal.len() as u64, 0, 0]).0 as i64
}

pub fn proceso_avisar(proceso: u32, canal: u32) -> i64 {
    llamada(36, [proceso as u64, canal as u64, 0, 0, 0]).0 as i64
}

/// Como `canal_leer`, y además la marca de la llave por la que se escribió el mensaje (C41): (bytes, llaves, marca).
#[cfg(target_arch = "aarch64")]
pub fn canal_leer_marca(llave: u32, bufer: &mut [u8], llaves: &mut [u32]) -> (i64, usize, u64) {
    let (n, k, m): (u64, u64, u64);
    unsafe {
        core::arch::asm!("svc #0",
            in("x8") 5u64,
            inlateout("x0") llave as u64 => n,
            inlateout("x1") bufer.as_mut_ptr() as u64 => k,
            inlateout("x2") bufer.len() as u64 => m,
            in("x3") llaves.as_mut_ptr() as u64, in("x4") llaves.len() as u64,
            options(nostack));
    }
    (n as i64, k as usize, m)
}

#[cfg(target_arch = "x86_64")]
pub fn canal_leer_marca(llave: u32, bufer: &mut [u8], llaves: &mut [u32]) -> (i64, usize, u64) {
    let (n, k, m): (u64, u64, u64);
    unsafe {
        core::arch::asm!("syscall",
            inlateout("rax") 5u64 => n,
            in("rdi") llave as u64,
            in("rsi") bufer.as_mut_ptr() as u64,
            inlateout("rdx") bufer.len() as u64 => k,
            in("r10") llaves.as_mut_ptr() as u64,
            inlateout("r8") llaves.len() as u64 => m,
            out("rcx") _, out("r11") _,
            options(nostack));
    }
    (n as i64, k as usize, m)
}

pub const LEER: u64 = 1;
pub const ESCRIBIR: u64 = 2;
pub const TRANSFERIR: u64 = 4;
/// Restricción, no derecho: la llave se transfiere una vez y llega sin el derecho de transferir (S4).
pub const UNA_VEZ: u64 = 8;

/// Una copia de la llave con esos derechos o menos, y con `marca` si no tenía (0: la que tenga). C41.
pub fn llave_duplicar(llave: u32, derechos: u64, marca: u64) -> i64 {
    llamada(15, [llave as u64, derechos, marca, 0, 0]).0 as i64
}

/// Una copia revocable de la llave y su revocador: (copia, revocador), o un error negativo en la copia. C41.
pub fn llave_revocable(llave: u32) -> (i64, u32) {
    let (a, b) = llamada(16, [llave as u64, 0, 0, 0, 0]);
    (a as i64, b as u32)
}

pub fn revocar(revocador: u32) -> i64 {
    llamada(17, [revocador as u64, 0, 0, 0, 0]).0 as i64
}

/// Escritura con formato a la consola, por trozos.
pub struct Consola;

impl fmt::Write for Consola {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        escribir(s);
        Ok(())
    }
}

/// Lo que el kernel toma de una vez en `escribir` (llamada 1), y lo que mide una línea sin partirse.
pub const MAX_LINEA: usize = 1024;

/// Junta lo escrito en un búfer y lo manda de una vez (C50): así las líneas de dos procesos no se mezclan a medias.
/// Si no cabe, se manda por trozos de `MAX_LINEA` bytes. Con trozos de 256, una línea larga del explorador salía a veces
/// con la de otro programa en medio (docs/bitacoras/lineas-enteras.md).
pub struct Linea {
    buf: [u8; MAX_LINEA],
    n: usize,
}

impl Linea {
    pub const fn nueva() -> Self {
        Self { buf: [0; MAX_LINEA], n: 0 }
    }

    fn vaciar(&mut self) {
        if self.n > 0 {
            // Los trozos se cortan por bytes: `escribir` toma bytes, aunque no sean UTF-8 completo.
            let mut resto = &self.buf[..self.n];
            while !resto.is_empty() {
                let n = llamada(1, [resto.as_ptr() as u64, resto.len() as u64, 0, 0, 0]).0 as i64;
                if n <= 0 {
                    break;
                }
                resto = &resto[(n as usize).min(resto.len())..];
            }
            self.n = 0;
        }
    }

    pub fn acabar(&mut self) {
        self.vaciar();
    }
}

impl fmt::Write for Linea {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for &b in s.as_bytes() {
            if self.n == self.buf.len() {
                self.vaciar();
            }
            self.buf[self.n] = b;
            self.n += 1;
        }
        Ok(())
    }
}

#[macro_export]
macro_rules! println {
    ($($arg:tt)*) => { $crate::imprimir_linea(format_args!($($arg)*)) };
}

/// Lo de `println!`. Aparte y sin meterse en quien la llama: su búfer solo ocupa pila mientras escribe.
#[inline(never)]
pub fn imprimir_linea(args: fmt::Arguments) {
    let mut l = Linea::nueva();
    let _ = fmt::Write::write_fmt(&mut l, args);
    let _ = fmt::Write::write_str(&mut l, "\n");
    l.acabar();
}

/// Punto de entrada: cada programa define `fn principal() -> u64`.
///
/// En x86-64 `_start` es de ensamblador: el kernel deja la pila alineada a 16 (como pide el System V para la entrada de
/// un proceso), y una función de Rust la espera a 16 más 8, tras un `call`. De paso guarda la frecuencia del contador,
/// que llega en rdi.
#[cfg(target_arch = "aarch64")]
#[macro_export]
macro_rules! programa {
    ($principal:ident) => {
        #[unsafe(no_mangle)]
        #[unsafe(link_section = ".text._start")]
        pub extern "C" fn _start() -> ! {
            $crate::salir($principal())
        }

        #[panic_handler]
        fn panico(info: &core::panic::PanicInfo) -> ! {
            $crate::println!("  pánico en un programa: {}", info);
            $crate::salir(101)
        }
    };
}

#[cfg(target_arch = "x86_64")]
#[macro_export]
macro_rules! programa {
    ($principal:ident) => {
        #[unsafe(naked)]
        #[unsafe(no_mangle)]
        #[unsafe(link_section = ".text._start")]
        pub extern "C" fn _start() -> ! {
            core::arch::naked_asm!(
                "mov [rip + {f}], rdi",
                "xor ebp, ebp",
                "call {inicio}",
                "ud2",
                f = sym $crate::FRECUENCIA,
                inicio = sym __dashos_inicio,
            )
        }

        extern "C" fn __dashos_inicio() -> ! {
            $crate::salir($principal())
        }

        #[panic_handler]
        fn panico(info: &core::panic::PanicInfo) -> ! {
            $crate::println!("  pánico en un programa: {}", info);
            $crate::salir(101)
        }
    };
}
