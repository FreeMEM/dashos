//! El programa de inicio (C47): lo primero que corre en EL0 en la imagen normal.
//!
//! El kernel lo lanza en el grupo raíz con las llaves de arranque, las únicas que da él:
//! - la 1, un objeto de memoria con el paquete de arranque (solo lectura);
//! - después, una por aparato: el permiso DMA y, para cada controlador, sus registros y su interrupción.
//!
//! El paquete dice qué es cada llave y trae los ELF de los servicios, para que `inicio` los lance. Formato
//! (little-endian; lo lee `usuario/src/bin/inicio.rs`):
//! - u32 cuántos aparatos; por cada uno, 24 bytes: nombre (16, relleno con 0), tipo (u32: 1 registros,
//!   2 interrupción, 3 permiso DMA, 4 registro, 5 memoria del firmware, 6 datos, 7 permiso de plazo, 8 permiso de
//!   máquinas virtuales, 9 permiso de página 0, 10 permiso de apagar, 11 permiso del aviso de memoria, 12 permiso del
//!   reloj) y número de
//!   llave (u32);
//! - u32 cuántos programas; por cada uno, 32 bytes: tamaño (u32), qué canales (u32: el bit i es el canal i; C50),
//!   qué aparatos le pasa `inicio` (8 bytes: el número de cada uno en la lista de arriba, en el orden en que los pide
//!   el programa, y 0xFF en los huecos) y nombre (16). Sus llaves serán la 1, la 2...: primero los aparatos, en ese
//!   orden, y después los canales. `inicio` le da una
//!   copia de cada llave de aparato (se queda la suya) y crea cada canal la primera vez que se nombra: el primer
//!   programa que lo nombra recibe un extremo y el segundo, el otro;
//! - u32 cuántos canales; por cada uno, su nombre (16, relleno con 0), en el orden de sus bits: con ellos `inicio`
//!   dice a cada programa qué es cada llave que le da (la tabla de llaves, `usuario/src/llaves.rs`);
//! - los ELF seguidos, cada uno desde un múltiplo de 8.

use crate::dtb::Dtb;
use crate::objetos::{Llave, Objeto, LEER};
use crate::{interrupciones, kprintln, memoria};
use alloc::vec::Vec;

/// Un programa del paquete de arranque, comprimido con LZ4 por `build.rs` (su tamaño, su huella y el bloque; ver
/// `crate::lz4`): la imagen del kernel no lleva los ELF enteros.
macro_rules! programa {
    ($n:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $n, ".lz4"))
    };
}

static INICIO: &[u8] = programa!("inicio");

/// U7: la caja Amiga en little-endian (`caja/build-le`): el JIT de Emu68 da la vuelta a los bytes del 68k, para las
/// CPU sin big-endian en EL0 (las de Apple). Va en la imagen de `virt` (UEFI, otros ordenadores ARM) junto a la de
/// big-endian, y en la de la Pi 5 para medir en una CPU de verdad lo que cuesta el giro (`CAJA_ORDEN=le`, la medida U7
/// de la caja). Las Pi 3 y 4 no la llevan.
#[cfg(any(feature = "virt", feature = "pi5"))]
static CAJA_LE: &[u8] = programa!("caja-amiga-le");

/// La caja Amiga que puede correr esta CPU: la de big-endian si la CPU lo admite en EL0; si no, la de little-endian.
/// Con `make CAJA_ORDEN=le` (cfg `caja_le`), la de little-endian siempre, para probarla en QEMU, que sí lo admite.
fn caja_de_esta_cpu(nombre: &str, elf: &'static [u8]) -> &'static [u8] {
    #[cfg(any(feature = "virt", feature = "pi5"))]
    if matches!(nombre, "caja-amiga" | "caja-maquina" | "caja-kickstart") && (cfg!(caja_le) || !crate::base::cpu::big_endian_el0()) {
        kprintln!("inicio: {} en little-endian (U7: {})", nombre,
            if cfg!(caja_le) { "pedida al compilar" } else { "la CPU no tiene big-endian en EL0" });
        return CAJA_LE;
    }
    let _ = nombre;
    elf
}

/// El diagnóstico de una placa nueva (opción `diagnostico`, la Pi 5): solo la consola por el puerto serie y la caja Amiga,
/// sin escritorio, ni USB, ni disco. La caja no tiene "ventanas" ni "archivos": se queda sin compositor y sin SYS:, y
/// prueba lo suyo (el JIT, exec y dos nativas, saludo.exe); ventana.exe y hostil.exe, que necesitan el compositor, salen
/// mal, como se espera.
#[cfg(all(feature = "diagnostico", not(feature = "escritorio"), not(feature = "usb"), not(feature = "nvme"), not(feature = "gpu")))]
static PROGRAMAS: &[(&str, &[u8], &[(&str, u32)], &[&str])] = &[
    ("consola", programa!("consola"), &[("registro", REGISTRO), ("serie", REGISTROS)], &[]),
    ("caja-amiga", programa!("caja-amiga"), &[("pagina0", PAGINA_CERO)], &[]),
];

/// Las gráficas nativas en la Pi 5 (opción `gpu`, G3 y G4 de docs/GPU_NATIVA_LOOP.md): la consola; `drm-v3d`, el proceso
/// del controlador de la V3D (drm/), que sirve el canal "drm"; y `prueba-drm` (posix/pruebas/drm.c), un programa de C que
/// usa la GPU por ese canal. Con `virt`, en QEMU, no hay V3D y `drm-v3d` lleva su aparato de mentira.
#[cfg(all(feature = "gpu", not(feature = "escritorio"), not(feature = "usb"), not(feature = "nvme")))]
static PROGRAMAS: &[(&str, &[u8], &[(&str, u32)], &[&str])] = &[
    ("consola", programa!("consola"), &[("registro", REGISTRO), ("serie", REGISTROS)], &[]),
    ("drm-v3d", programa!("drm-v3d"), DRM_APARATOS, &["drm"]),
    #[cfg(not(feature = "vulkan"))]
    ("prueba-drm", programa!("prueba-drm"), &[], &["drm"]),
    // G6 (opción `vulkan`): Vulkan con v3dv de Mesa (posix/mesa/pruebas/vulkan.c).
    #[cfg(feature = "vulkan")]
    ("prueba-vulkan", programa!("prueba-vulkan"), &[], &["drm"]),
];

/// Las llaves de `drm-v3d` en la Pi 5: los registros "hub" y "core0", las interrupciones del hub y del núcleo 0, el
/// permiso DMA y, en el banco, el de reiniciar (para acabar la prueba antes, si v3d arranca).
#[cfg(all(feature = "gpu", not(feature = "virt")))]
const DRM_APARATOS: &[(&str, u32)] = &[
    ("v3d-hub", REGISTROS),
    ("v3d-core0", REGISTROS),
    ("v3d-irq0", INTERRUPCION),
    ("v3d-irq1", INTERRUPCION),
    ("dma-v3d", PERMISO_DMA),
    ("apagar", APAGAR | OPCIONAL),
];
/// Y en QEMU `virt`: solo el permiso DMA de su aparato de mentira.
#[cfg(all(feature = "gpu", feature = "virt"))]
const DRM_APARATOS: &[(&str, u32)] = &[("dma-prueba", PERMISO_DMA)];

/// G7 (opción `vulkan-ventana`, `make pi5-ventana`): lo que pinta la GPU, en una ventana del escritorio: el compositor, el
/// controlador de la V3D y un programa con Vulkan y Wayland (posix/mesa/pruebas/ventana.c).
#[cfg(all(feature = "gpu", feature = "escritorio"))]
static PROGRAMAS: &[(&str, &[u8], &[(&str, u32)], &[&str])] = &[
    ("consola", programa!("consola"), &[("registro", REGISTRO), ("serie", REGISTROS)], &[]),
    ("compositor", programa!("compositor"), &[("pantalla", FIRMWARE), ("pantalla-info", DATOS)], &["ventanas"]),
    ("drm-v3d", programa!("drm-v3d"), DRM_APARATOS, &["drm"]),
    ("prueba-ventana", programa!("prueba-ventana"), &[], &["drm", "ventanas"]),
];

/// El NVMe del conector PCIe de la Pi 5 en solo lectura (opción `nvme` sin `escritorio` ni `usb`, `make pi5-nvme`;
/// `docs/spec/hw/pcie-bcm2712.md`): la consola y `nvme`, que reconoce el disco, lee su tabla de particiones, le avisa de
/// apagado y se queda quieto. Sus llaves: 1, el permiso DMA (con el desplazamiento de bus del pcie1); 2, sus registros
/// (la BAR 0); 3, "nvme-solo-leer" (con el modo, `NVME_SOLO_LEER`); y su canal "disco", que no lee nadie.
#[cfg(all(feature = "nvme", not(feature = "escritorio"), not(feature = "usb")))]
static PROGRAMAS: &[(&str, &[u8], &[(&str, u32)], &[&str])] = &[
    ("consola", programa!("consola"), &[("registro", REGISTRO), ("serie", REGISTROS)], &[]),
    ("nvme", programa!("nvme"), NVME_PI5, &["disco"]),
];

/// Las llaves de `nvme` en las imágenes de la Pi 5 (opción `nvme`): las de siempre y "nvme-solo-leer", que no es opcional:
/// sin ella, `nvme` no se lanza (así nunca corre sin el modo de solo lectura). En la Pi 5 no hay interrupción (sondea).
#[cfg(feature = "nvme")]
const NVME_PI5: &[(&str, u32)] = &[("dma-nvme", PERMISO_DMA), ("nvme", REGISTROS), ("nvme", INTERRUPCION | OPCIONAL), ("nvme-solo-leer", DATOS)];

/// El modo de `nvme` en la llave "nvme-solo-leer" (su primer byte; `docs/referencia/servicios.md`): 1, el diagnóstico de
/// `make pi5-nvme` (al acabar de leer, aviso de apagado al disco y quieto, sin servir); 0, sirve el disco (en vivo, al
/// instalador), sin escribir; 2, DashOS instalado (`instalado`): escriben `archivos` y el comprobador en la partición de
/// DashOS, y nadie más tiene tramo.
#[cfg(feature = "nvme")]
const NVME_MODO: u8 = if cfg!(feature = "instalado") {
    2
} else if cfg!(any(feature = "escritorio", feature = "usb")) {
    0
} else {
    1
};
#[cfg(all(feature = "instalado", feature = "vivo"))]
compile_error!("`instalado` y `vivo` no van juntas: una es DashOS en el disco, la otra en memoria desde el pendrive");

/// El USB de la Pi 5 (opción `usb` sin `escritorio`, `make pi5-usb`): la consola y los dos xHCI del RP1, sin
/// compositor: cada tecla y cada movimiento del ratón salen en el registro (y en el panel). Sus llaves: 1, el permiso
/// DMA (con el desplazamiento de bus del PCIe del RP1); 2, sus registros. Sin interrupción: miran sus eventos cada 10 ms.
#[cfg(all(feature = "usb", not(feature = "escritorio")))]
static PROGRAMAS: &[(&str, &[u8], &[(&str, u32)], &[&str])] = &[
    ("consola", programa!("consola"), &[("registro", REGISTRO), ("serie", REGISTROS)], &[]),
    ("xhci0", programa!("xhci0"), &[("dma-xhci0", PERMISO_DMA), ("xhci0", REGISTROS)], &[]),
    ("xhci1", programa!("xhci1"), &[("dma-xhci1", PERMISO_DMA), ("xhci1", REGISTROS)], &[]),
    // La red con cable (`gem-red`): sin el servicio, se prueba sola con un DHCPDISCOVER.
    ("gem-red", programa!("gem-red"), &[("dma-gem", PERMISO_DMA), ("gem", REGISTROS)], &[]),
    #[cfg(feature = "nvme")]
    ("nvme", programa!("nvme"), NVME_PI5, &["disco"]),
];

/// Con `escritorio` (la Pi 5, paso 4): el escritorio en la pantalla que tenía la consola del kernel (`pantalla_del_kernel`),
/// sin GPU, teclado ni ratón. El compositor, dos clientes de Wayland, Ajustes y la caja Amiga, ahora con "ventanas": su
/// ventana.exe abre una ventana Amiga en el escritorio (sin SYS:, que no hay servicio de archivos). Sin `sesiones` ni
/// `archivos`: nada de fondo, barra ni centro.
#[cfg(all(feature = "escritorio", not(feature = "gpu"), not(feature = "ventana_amiga"), not(feature = "pi5_entero")))]
static PROGRAMAS: &[(&str, &[u8], &[(&str, u32)], &[&str])] = &[
    ("consola", programa!("consola"), &[("registro", REGISTRO), ("serie", REGISTROS)], &[]),
    ("compositor", programa!("compositor"), &[("pantalla", FIRMWARE), ("pantalla-info", DATOS)], &["ventanas"]),
    ("ventana-a", programa!("ventana-a"), &[], &["ventanas"]),
    ("ventana-b", programa!("ventana-b"), &[], &["ventanas"]),
    ("ajustes", programa!("ajustes"), &[], &["ventanas"]),
    ("caja-amiga", programa!("caja-amiga"), &[("pagina0", PAGINA_CERO)], &["ventanas"]),
    // Con `usb`: el teclado y el ratón por los dos xHCI del RP1, al compositor (llave 3, "ventanas").
    #[cfg(feature = "usb")]
    ("xhci0", programa!("xhci0"), &[("dma-xhci0", PERMISO_DMA), ("xhci0", REGISTROS)], &["ventanas"]),
    #[cfg(feature = "usb")]
    ("xhci1", programa!("xhci1"), &[("dma-xhci1", PERMISO_DMA), ("xhci1", REGISTROS)], &["ventanas"]),
    // Con `nvme` (la Pi 5, `docs/spec/hw/pcie-bcm2712.md`): el NVMe del conector PCIe, en solo lectura. Antes que
    // `disco-vivo` y el instalador: en vivo su canal es "nvme" (`canal`, abajo) y el primero que lo nombra es quien lo lee.
    #[cfg(feature = "nvme")]
    ("nvme", programa!("nvme"), NVME_PI5, &["disco"]),
    // Con `vivo` (S32 en ARM, `docs/bitacoras/pi5-instalador.md`): el sistema en memoria que dejó el firmware, su disco
    // (`disco-vivo`), `archivos` encima y el instalador, que ve el NVMe por "nvme" (de solo lectura: lo lista con sus
    // particiones, y escribir le da -6). Sin la zona en vivo no se lanzan (les falta "vivo" o "vivo-original").
    #[cfg(feature = "vivo")]
    ("disco-vivo", programa!("disco-vivo"), &[("vivo", DATOS)], &["disco"]),
    #[cfg(feature = "vivo")]
    ("archivos", programa!("archivos"), &[], &["disco", "archivos"]),
    #[cfg(feature = "vivo")]
    ("instalador", programa!("instalador"), &[("vivo-original", DATOS), ("hipervisor", MAQUINAS | OPCIONAL)], &["instalador", "nvme"]),
    // Y la ventana "Instalar DashOS", sin "sesiones" (aquí no hay `guardian`): enseña los discos y los planes, sin instalar.
    #[cfg(feature = "vivo")]
    ("instalar", programa!("instalar"), &[("vivo-original", DATOS)], &["ventanas", "instalador"]),
    // Con `instalado` (DashOS instalado en la Pi 5): `archivos` sobre la partición de DashOS del NVMe, por su canal
    // "disco" (`nvme` en modo 2 solo le deja su tramo, y solo él y el comprobador escriben).
    #[cfg(feature = "instalado")]
    ("archivos", programa!("archivos"), &[], &["disco", "archivos"]),
];

/// M5 (`docs/CHIPS_LOOP.md`, `make arranque-virt-amiga`): la ventana de la máquina entera. Solo el compositor y la caja
/// de la máquina, con la ROM de AROS de la imagen ("rom-amiga") y el canal "ventanas": con él abre su ventana (sin él,
/// como en `arranque-virt`, no). Nada más en pantalla, para que la captura vea la ventana entera.
/// M7: y el disco NVMe con el servicio de archivos, por donde la máquina lee la ROM elegida en Ajustes
/// (`ENVARC:Amiga/machine`; sin ella, la de AROS de la imagen).
#[cfg(feature = "ventana_amiga")]
static PROGRAMAS: &[(&str, &[u8], &[(&str, u32)], &[&str])] = &[
    ("consola", programa!("consola"), &[("registro", REGISTRO), ("serie", REGISTROS)], &[]),
    ("compositor", programa!("compositor"), &[("pantalla", FIRMWARE), ("pantalla-info", DATOS)], &["ventanas"]),
    ("nvme", programa!("nvme"), &[("dma-nvme", PERMISO_DMA), ("nvme", REGISTROS), ("nvme", INTERRUPCION | OPCIONAL)], &["disco"]),
    ("archivos", programa!("archivos"), &[], &["disco", "archivos"]),
    ("caja-maquina", programa!("caja-amiga"), &[("rom-amiga", DATOS)], &["ventanas", "archivos"]),
];

/// Los servicios que lanza `inicio`, en orden, con los aparatos (por nombre y tipo) y los canales (por nombre) que le
/// pasa a cada uno. Lo que ve cada servicio de los demás está en `docs/referencia/servicios.md`.
#[cfg(any(not(feature = "diagnostico"), feature = "pi5_entero"))]
static PROGRAMAS: &[(&str, &[u8], &[(&str, u32)], &[&str])] = &[
    ("consola", programa!("consola"), &[("registro", REGISTRO), ("serie", REGISTROS)], &["consola"]),
    ("buzon", programa!("buzon"), &[("dma-buzon", PERMISO_DMA), ("buzon", REGISTROS), ("vc", FIRMWARE)], &["buzon"]),
    // El compositor nombra "ventanas" antes que los controladores de USB y que los clientes de Wayland: el primero que
    // nombra un canal es quien lee (el servidor), y los demás le escriben con copias marcadas (U6, W7). Un proceso solo
    // espera en un canal, así que por él le llega todo.
    #[cfg(not(entero))]
    ("compositor", programa!("compositor"), &[], &["buzon", "ventanas"]),
    // En QEMU `virt` (U4) no hay buzón: la pantalla es la del firmware de UEFI, que llega en el árbol.
    #[cfg(entero)]
    ("compositor", programa!("compositor"), &[("pantalla", FIRMWARE), ("pantalla-info", DATOS)], &["ventanas"]),
    ("usb", programa!("usb"), &[("dma", PERMISO_DMA), ("usb", REGISTROS), ("usb", INTERRUPCION)], &["ventanas"]),
    // El USB por xHCI (U6): el de los portátiles y el de QEMU `virt` (y, en la Pi 4, el VL805, por el PCIe).
    // Su interrupción (INTx) es opcional: con ACPI no se sabe cuál es (va en el AML) y mira los eventos con un
    // temporizador.
    #[cfg(not(feature = "dominio"))]
    ("xhci", programa!("xhci"), &[("dma-xhci", PERMISO_DMA), ("xhci", REGISTROS), ("xhci", INTERRUPCION | OPCIONAL)], &["ventanas"]),
    // S35, paso 2 con USB (`docs/bitacoras/dominio-usb.md`): el xHCI presta aparatos a un dominio de controladores por
    // "usb-dominio" (lo nombra él antes que nadie: lo lee él).
    #[cfg(feature = "dominio")]
    ("xhci", programa!("xhci"), &[("dma-xhci", PERMISO_DMA), ("xhci", REGISTROS), ("xhci", INTERRUPCION | OPCIONAL)], &["ventanas", "usb-dominio"]),
    // La Pi 5 con el escritorio entero: el teclado y el ratón por los dos xHCI del RP1 (`rp1.rs`), sin interrupción.
    #[cfg(feature = "pi5_entero")]
    ("xhci0", programa!("xhci0"), &[("dma-xhci0", PERMISO_DMA), ("xhci0", REGISTROS)], &["ventanas"]),
    #[cfg(feature = "pi5_entero")]
    ("xhci1", programa!("xhci1"), &[("dma-xhci1", PERMISO_DMA), ("xhci1", REGISTROS)], &["ventanas"]),
    // El disco NVMe (U6d), que sirve el disco por el canal "disco" (U6f).
    ("nvme", programa!("nvme"), &[("dma-nvme", PERMISO_DMA), ("nvme", REGISTROS), ("nvme", INTERRUPCION | OPCIONAL)], &["disco"]),
    // S32 en ARM (`docs/bitacoras/pi5-instalador.md`): en vivo (el sistema en memoria, del pendrive), `disco-vivo` sirve el
    // disco de `archivos` y el NVMe pasa a "nvme" (`canal`, abajo), que solo usa el instalador. Sin sistema en vivo no
    // se lanza (le falta "vivo") y nada cambia.
    #[cfg(entero)]
    ("disco-vivo", programa!("disco-vivo"), &[("vivo", DATOS)], &["disco"]),
    // Y el instalador, que ve el NVMe entero por "nvme" y encoge Linux en un dominio (el permiso de máquinas). Tampoco
    // se lanza sin sistema en vivo (le falta "vivo-original").
    #[cfg(entero)]
    ("instalador", programa!("instalador"), &[("vivo-original", DATOS), ("hipervisor", MAQUINAS | OPCIONAL)], &["instalador", "nvme"]),
    // Una prueba del servicio de disco (U6f), solo en `virt`: la Pi aún no tiene servicio de disco.
    #[cfg(all(entero, not(en_uso)))]
    ("disco", programa!("disco"), &[], &["disco"]),
    // El servicio de archivos (FS1, S5): sirve el RedoxFS del mismo disco por el canal "archivos" (FS3), con un
    // cliente de prueba. Solo en `virt`, como la prueba de arriba.
    #[cfg(entero)]
    ("archivos", programa!("archivos"), &[], &["disco", "archivos"]),
    // A15: el comprobador aparte: la partición de DashOS solo para leer, y archivos para sujetar el disco mientras la
    // recorre. Tras archivos, que es quien sirve ese canal.
    #[cfg(entero)]
    ("comprobador", programa!("comprobador"), &[], &["disco", "archivos", "comprobar"]),
    // Las fichas de los procesos (U2) y la entrada de los usuarios (U3), solo en `virt` por ahora. Va tras archivos,
    // del que es cliente (abre y cierra el volumen de cada usuario); `inicio` le da de alta también lo lanzado antes.
    // Sus llaves: 1 plazo, 2 archivos, 3 comprobar, 4 eco y 5 su canal "sesiones" (los canales van en el orden en que
    // aparecen por primera vez en esta lista, no en el de la lista de cada programa).
    // Un servicio de prueba que contesta lo que le llega (U4): solo se llega a él con la llave que reparte `sesiones`.
    #[cfg(entero)]
    ("eco", programa!("eco"), &[], &["eco"]),
    // El permiso de máquinas virtuales (caja Linux, H9) también lo reparte `sesiones` (decisión del usuario del
    // 2026-11-12): `inicio` solo se lo da a él. Sus llaves pasan a ser 1 plazo, 2 máquinas, 3 archivos, 4 comprobar, 5
    // eco y 6 su canal.
    #[cfg(entero)]
    ("sesiones", programa!("sesiones"), &[("plazo", PLAZO), ("hipervisor", MAQUINAS)], &["archivos", "eco", "sesiones", "comprobar"]),
    // Quien hace de `guardian` en la prueba de U3: pide entrar con una contraseña mala y con la buena, y salir.
    // Un programa con permiso para `eco` (U4): lo pide a `sesiones`, lo usa, renuncia y comprueba que ya no sirve.
    // Quien atiende las preguntas al usuario (U4): `sesiones` le pregunta si un programa puede usar un servicio.
    // La red (S13): el servicio con la pila, que nombra "red" antes que nadie (es quien lee), y el controlador de
    // virtio-net, si lo hay. La llave del canal "red" es el permiso de red: hoy la da `inicio`; más adelante, `sesiones`.
    // Trasfondo: va antes del fondo, que lee "red-estado" para su panel (el primero que nombra un canal lo sirve).
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga")))]
    // También "red-estado": solo el estado, para leer (decisión del usuario del 2026-11-13); lo atiende un hilo aparte.
    // S13, segunda parte: "red-escuchar" es el permiso de escuchar (S6b), aparte del de conectar: lo atiende otro hilo
    // del servicio. Y es cliente de "archivos": lee `Prefs/Network` (hosts y el servidor de hora). Sus llaves: 1 archivos, 2
    // red, 3 red-estado, 4 red-escuchar y 5 a 7 las copias para escribirse.
    ("red", programa!("red"), &[], &["archivos", "red", "red-estado", "red-escuchar"]),
    // S8 (rama `paq`): el servicio de paquetes, el único que escribe en `Packages:`. Nombra "paq" antes que nadie (lo
    // sirve); `sesiones` recibe de `inicio` una copia sin marca, y nadie más. Rama `paq-red`: va tras `red`, que sirve
    // "red", y lleva su llave (baja de los repositorios `http://`; lo pidió el usuario). Busca sus llaves por su nombre
    // ("archivos", "paq", "red"): los números van en el orden en que salen los canales en esta lista.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga")))]
    ("paq", programa!("paq"), &[], &["archivos", "paq", "red"]),
    #[cfg(all(entero, any(feature = "paula", feature = "carga")))]
    ("paq", programa!("paq"), &[], &["archivos", "paq"]),
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga")))]
    ("virtio-red", programa!("virtio-red"), &[("dma-vred", PERMISO_DMA), ("virtio-red", REGISTROS), ("vred-cfg", REGISTROS), ("virtio-red", INTERRUPCION | OPCIONAL)], &["red"]),
    // La red con cable de la Pi 5 (el GEM del RP1), hacia el servicio.
    #[cfg(feature = "pi5_entero")]
    ("gem-red", programa!("gem-red"), &[("dma-gem", PERMISO_DMA), ("gem", REGISTROS)], &["red"]),
    // C3: el fondo de escritorio, una capa de fondo con la imagen de `SYS:Wallpapers` o del `Home:` (poder de escritorio). Nombra "fondo" antes
    // que el centro, que le dice cuál poner: es su servidor.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga")))]
    // Trasfondo: también "sesiones" (los procesos, con la vista de la persona de delante) y "red-estado" (lo que entra y
    // sale), para el panel del monitor. Llaves: 1 ventanas, 2 archivos, 3 sesiones, 4 red-estado y 5 su canal "fondo".
    ("fondo", programa!("fondo"), &[], &["ventanas", "archivos", "sesiones", "red-estado", "fondo"]),
    // El centro de control (S10c, C1): la ventana de Ajustes, con la categoría Permisos. Por "centro" solo se le pide
    // que abra una categoría (en la prueba, `guardian`). Va antes que él: el
    // primero que nombra un canal es su servidor.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga")))]
    ("centro", programa!("centro"), &[], &["ventanas", "sesiones", "fondo", "centro", "archivos"]),
    // S27, oleada 6: `guardian` tiene también "fondo" (el de su pantalla de bloqueo, desenfocado): va tras el fondo, que
    // lo nombra antes (es su servidor). Busca sus llaves por el nombre.
    // Con `linux` (`make arranque-virt-linux`), sin `guardian` ni las pruebas que lo necesitan (pide, entrada, el hostil
    // y su presa, el selector): sus preguntas y sus pantallas de bloqueo se llevarían el teclado de la terminal de la
    // caja Linux.
    #[cfg(all(entero, not(feature = "linux"), not(en_uso)))]
    ("guardian", programa!("guardian"), &[], &["ventanas", "sesiones", "fondo", "centro"]),
    // Con `uso` (la imagen para usar a mano, `make virt-uso`), un canal más, "uso", que solo dice eso: `guardian`
    // pone la pantalla de entrada y atiende, sin el guion de las pruebas. Es el último suyo: no mueve los demás.
    #[cfg(all(en_uso, not(feature = "cuentas")))]
    ("guardian", programa!("guardian"), &[], &["ventanas", "sesiones", "fondo", "centro", "uso"]),
    // Rama cuentas-2: con `cuentas` (`make arranque-virt-cuentas`), otro más, "codigos": escribe los códigos de
    // recuperación en la consola, para su guion.
    #[cfg(feature = "cuentas")]
    ("guardian", programa!("guardian"), &[], &["ventanas", "sesiones", "fondo", "centro", "uso", "codigos"]),
    #[cfg(all(entero, not(feature = "linux"), not(en_uso)))]
    ("pide", programa!("pide"), &[], &["sesiones"]),
    #[cfg(all(entero, not(feature = "linux"), not(en_uso)))]
    ("entrada", programa!("entrada"), &[], &["sesiones"]),
    #[cfg(all(entero, not(en_uso)))]
    ("ficheros", programa!("ficheros"), &[], &["archivos"]),
    // Un ADF montado como volumen (S20, fase 1): el servicio lo lee por "archivos" y lo sirve por "imagen", con
    // un cliente de prueba.
    #[cfg(entero)]
    ("imagen", programa!("imagen"), &[], &["archivos", "imagen"]),
    #[cfg(all(entero, not(en_uso)))]
    ("adf-prueba", programa!("adf-prueba"), &[], &["imagen"]),
    ("gpu", programa!("gpu"), &[("dma-gpu", PERMISO_DMA), ("v3d", REGISTROS), ("v3d-puente", REGISTROS), ("pm", REGISTROS), ("cprman", REGISTROS)], &["buzon"]),
    // Dos clientes de Wayland de prueba (W7), cada uno con su ventana.
    #[cfg(not(en_uso))]
    ("ventana-a", programa!("ventana-a"), &[], &["ventanas"]),
    #[cfg(not(en_uso))]
    ("ventana-b", programa!("ventana-b"), &[], &["ventanas"]),
    // Una aplicación con el kit de interfaz (K7): Material 3, con el ratón.
    #[cfg(not(en_uso))]
    ("ajustes", programa!("ajustes"), &[], &["ventanas"]),
    // El sonido (S19): el servicio, que nombra "sonido" antes que nadie (A4), y el controlador de virtio-sound (A3),
    // si lo hay, que espera su interrupción (o, sin ella, mira sus colas con un temporizador).
    // Los dos, con el permiso de la clase de plazo (S3).
    ("sonido", programa!("sonido"), &[("plazo", PLAZO)], &["sonido"]),
    // S10: el servicio de avisos (las notificaciones), que nombra "avisos" antes que nadie. Sigue las sesiones (`inicio`
    // da a `sesiones` una copia sin marca de su canal). Antes que la barra, que se suscribe a él.
    #[cfg(entero)]
    ("avisos", programa!("avisos"), &[], &["avisos"]),
    // S10: la barra de la pantalla y su lanzador. El poder de escritorio (capas) por su nombre; "sesiones" para lanzar
    // (como quien está delante, solo de `Programs/`) y "archivos" para listar `Programs`. Tras el panel: su botón lo abre.
    // "avisos" para enseñar las notificaciones (S10).
    // Trasfondo: también "centro", para abrir el monitor del sistema desde su desplegable de procesos.
    // Rama sonido-pro: también "sonido": lo que suena (el widget de música, con su visualizador y sus botones). Su llave
    // va antes que la de "avisos" (el sonido se nombra antes): las dos se buscan por su nombre.
    // En la imagen de las pruebas, también el canal "barra-prueba" (de nadie más): con él, la barra prueba a apuntarse a los
    // avisos cuando no puede a la primera y con la cola del servicio llena.
    #[cfg(all(entero, not(en_uso)))]
    ("barra", programa!("barra"), &[], &["ventanas", "sesiones", "archivos", "centro", "sonido", "avisos", "barra-prueba"]),
    #[cfg(all(entero, en_uso))]
    ("barra", programa!("barra"), &[], &["ventanas", "sesiones", "archivos", "centro", "sonido", "avisos"]),
    // S27: el dock y los avisos en pantalla (OSD), como los de DMS. Las capas y la lista de ventanas por su nombre;
    // "sesiones" para lanzar lo fijado (como quien está delante, solo de `Programs/`) y la tabla de nombres, y
    // "archivos" para leer y vigilar sus ajustes de `ENV:`.
    // En la imagen de las pruebas, también el canal "dock-prueba" (de nadie más): con él, el dock hace su prueba hostil
    // de los ajustes (escribir y guardar los que no son suyos). Rama sonido-pro: también "sonido" (el OSD del volumen
    // dice por qué salida suena); el dock busca sus llaves por el nombre.
    #[cfg(all(entero, not(en_uso)))]
    ("dock", programa!("dock"), &[], &["ventanas", "sesiones", "archivos", "sonido", "dock-prueba"]),
    #[cfg(all(entero, en_uso))]
    ("dock", programa!("dock"), &[], &["ventanas", "sesiones", "archivos", "sonido"]),
    // S10: la prueba hostil de los avisos: un programa cualquiera con la llave.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(en_uso)))]
    ("avisador", programa!("avisador"), &[], &["avisos"]),
    ("virtio-sonido", programa!("virtio-sonido"), &[("dma-vsonido", PERMISO_DMA), ("virtio-sonido", REGISTROS), ("vsonido-cfg", REGISTROS), ("plazo", PLAZO), ("virtio-sonido", INTERRUPCION | OPCIONAL)], &["sonido"]),
    // Dos programas que suenan a la vez por el servicio (A4), solo en `virt`.
    #[cfg(all(entero, not(feature = "paula"), not(en_uso)))]
    ("tono-a", programa!("tono-a"), &[], &["sonido"]),
    #[cfg(all(entero, not(feature = "paula"), not(en_uso)))]
    ("tono-b", programa!("tono-b"), &[], &["sonido"]),
    // audio.device nativo (S19, fase 2), en lugar de los tonos: `make sonido-paula`.
    #[cfg(all(entero, feature = "paula"))]
    ("paula-prueba", programa!("paula-prueba"), &[], &["sonido"]),
    // Cuatro programas que esperan medio segundo y giran sin parar 6 s, detrás de los tonos: los cortes del sonido con los núcleos ocupados (A6).
    #[cfg(all(entero, feature = "carga"))]
    ("carga-1", programa!("carga"), &[], &[]),
    #[cfg(all(entero, feature = "carga"))]
    ("carga-2", programa!("carga"), &[], &[]),
    #[cfg(all(entero, feature = "carga"))]
    ("carga-3", programa!("carga"), &[], &[]),
    #[cfg(all(entero, feature = "carga"))]
    ("carga-4", programa!("carga"), &[], &[]),
    // El selector (U5): enseña al usuario una ventana para elegir un fichero y cede a quien se lo pidió la lectura de lo
    // elegido, aunque su ficha no le deje. Va tras el sonido: así, en el hostil, su canal es la llave 5 y las demás no
    // cambian.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(feature = "linux")))]
    ("selector", programa!("selector"), &[], &["ventanas", "archivos", "selector"]),
    // Un cliente hostil (R1, `docs/REVISION_LOOP.md`), solo en `virt`: ataca a archivos, al sonido y al compositor y
    // comprueba que siguen contestando.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(feature = "linux"), not(en_uso)))]
    ("hostil", programa!("hostil"), &[], &["sesiones", "ventanas", "archivos", "sonido", "selector", "disco", "centro"]),
    // Un programa del mismo usuario que `hostil`, que este mata por `sesiones` (U2).
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(feature = "linux"), not(en_uso)))]
    ("presa", programa!("presa"), &[], &["sesiones"]),
    // Las pruebas de la red (el servicio va antes del fondo): una con permiso (el eco del PC, caudal, basura), un glotón
    // de conexiones y uno sin la llave.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(en_uso), not(feature = "dominio")))]
    ("red-gloton", programa!("red-gloton"), &[], &["red"]),
    // S13, segunda parte: `red-prueba` tiene además el permiso de escuchar; el glotón, no (y lo intenta).
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(en_uso), not(feature = "dominio")))]
    ("red-prueba", programa!("red-prueba"), &[], &["red", "red-escuchar"]),
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(en_uso)))]
    ("sin-red", programa!("sin-red"), &[], &[]),
    // C2 de S10c: el panel rápido (Super+A), con el poder de escritorio para su capa, el canal del centro para el modo y
    // el del sonido para el volumen general. S27, oleada 2: también "sesiones" (quién está delante, para su cabecera) y
    // el estado de la red, para su mosaico y la barra: por "red-estado", que solo da eso (decisión del usuario del
    // 2026-11-13: sin la llave de "red", que es el permiso de red). Tras los servicios de sonido y de red, que son quienes
    // leen esos canales. Llaves: 1 ventanas, 2 sesiones, 3 red-estado (desde trasfondo, la red va antes del fondo), 4
    // centro y 5 sonido.
    #[cfg(entero)]
    // S27, oleada 3: también "avisos", para el "no molestar" de su mosaico (el servicio solo le deja eso y mirarlo).
    ("panel", programa!("panel"), &[], &["ventanas", "sesiones", "centro", "sonido", "red-estado", "avisos"]),
    // S57: el selector de fondos (Amiga+W), con el poder de las capas; lee los fondos y escribe sus miniaturas en su
    // `Home:Apps/wallpapers`. Llaves: 1 ventanas, 2 archivos y 3 sesiones (la tabla de nombres y `ENV:`).
    #[cfg(entero)]
    ("wallpapers", programa!("wallpapers"), &[], &["ventanas", "archivos", "sesiones"]),
    // Un servicio que se cae a propósito (E6), solo en `virt`: `inicio` lo relanza tres veces y lo deja.
    #[cfg(all(entero, not(en_uso)))]
    ("caida", programa!("caida"), &[], &["caida", "archivos"]),
    // Un cliente suyo (el programa de saludo, que acaba solo): al relanzar a `caida`, `inicio` le vuelve a dar su
    // entrada del directorio.
    #[cfg(all(entero, not(en_uso)))]
    ("caida-cliente", programa!("hola"), &[], &["caida"]),
    // S10: el Workbench, con los iconos de los volúmenes en el escritorio (capa de abajo, por su nombre) y las ventanas
    // de cajón. "archivos" para ver los cajones (como Ana) y "sesiones" para lanzar de `Programs/` y saber si su sesión
    // está abierta. Al final, para no cambiar el número de los de antes.
    // El explorador de archivos (como Nautilus): su canal "explorador" (lo nombra antes que el Workbench, que le pide
    // abrir los volúmenes), "archivos" como Ana con el derecho de repartir y "sesiones" para lanzar de `Programs/`.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga")))]
    ("explorador", programa!("explorador"), &[], &["ventanas", "archivos", "sesiones", "explorador"]),
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga")))]
    ("workbench", programa!("workbench"), &[], &["ventanas", "archivos", "sesiones", "explorador"]),
    #[cfg(not(en_uso))]
    ("hola", programa!("hola"), &[], &[]),
    // El multimonitor: el controlador de virtio-gpu, si lo hay, que da sus cabezas al compositor por "ventanas"
    // (`protocolo::pantallas`). Al final: así las marcas de los demás no cambian.
    ("virtio-gpu", programa!("virtio-gpu"), &[("dma-vgpu", PERMISO_DMA), ("virtio-gpu", REGISTROS), ("vgpu-cfg", REGISTROS), ("virtio-gpu", INTERRUPCION | OPCIONAL)], &["ventanas"]),
    // La caja Linux (H9): el servicio que crea y corre las máquinas virtuales y un programa sin el permiso que prueba a
    // crearlas. Al final, para no cambiar las marcas de los de antes. Los dos reciben "sistema" (la RAM de la máquina y
    // si hay hipervisor). El permiso se lo pide a `sesiones`, que se lo da sin preguntar por ser la caja del sistema
    // (decisión del usuario del 2026-11-12); `sin-maquina` también lo pide, y no se le da. La caja tiene además su
    // ventana de terminal ("ventanas"), la red del invitado ("red") y el disco de Arch Linux ARM ("disco": el servicio de
    // disco le da la partición de la caja Linux, si la hay).
    // aviso-cajas: provoca el aviso de memoria baja (llena la memoria) cuando una caja dice por el canal "presion" que
    // tiene algo que soltar, para ver que lo suelta. Va antes de las cajas: es quien lee el canal (y cambia las marcas
    // de los de después, que no se usan en ningún sitio). Solo en las imágenes de prueba.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(en_uso)))]
    ("presion", programa!("presion"), &[], &["presion"]),
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(en_uso), not(feature = "dominio")))]
    ("caja-linux", programa!("caja-linux"), &[("sistema", DATOS), ("linux", DATOS | OPCIONAL), ("initrd", DATOS | OPCIONAL)], &["ventanas", "sesiones", "red", "disco", "presion"]),
    #[cfg(all(entero, en_uso))]
    ("caja-linux", programa!("caja-linux"), &[("sistema", DATOS), ("linux", DATOS | OPCIONAL), ("initrd", DATOS | OPCIONAL)], &["ventanas", "sesiones", "red", "disco"]),
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(en_uso), not(feature = "dominio")))]
    ("sin-maquina", programa!("sin-maquina"), &[("sistema", DATOS)], &["sesiones"]),
    // cola-llena: más clientes a la vez que mensajes caben en la cola de un servicio. Solo en las imágenes de prueba.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(en_uso), not(feature = "dominio")))]
    ("cola-llena", programa!("cola-llena"), &[], &[]),
    // lineas-enteras: dos programas que escriben a la vez líneas de más de 256 letras. El canal no lo usan: a un programa
    // sin llaves `inicio` lo espera, y no coincidirían. Solo en las imágenes de prueba.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(en_uso), not(feature = "dominio")))]
    ("lineas-a", programa!("lineas-a"), &[], &["lineas"]),
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(en_uso), not(feature = "dominio")))]
    ("lineas-b", programa!("lineas-b"), &[], &["lineas"]),
    // disco-tardio: el disco de la caja Linux con un servicio que contesta tarde. Solo en las imágenes de prueba.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(en_uso), not(feature = "dominio")))]
    ("disco-tarde", programa!("disco-tarde"), &[], &[]),
    // clave-perdida: los clientes de archivos de `sesiones` con un servicio que contesta tarde. Solo en las de prueba.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(en_uso), not(feature = "dominio")))]
    ("sesiones-tarde", programa!("sesiones-tarde"), &[], &[]),
    // En la Pi 4 (decisión del usuario del 2026-11-12: no en la Pi 3, sin virtualización): la caja, que solo hace algo
    // si el firmware entró en EL2. Allí aún no hay `sesiones` (es solo de `virt`): hasta que lo haya, el permiso se lo
    // da `inicio`.
    #[cfg(all(not(entero), not(feature = "pi3")))]
    ("caja-linux", programa!("caja-linux"), &[("sistema", DATOS), ("hipervisor", MAQUINAS)], &[]),
    // H4 y H5: la caja Amiga (`caja/`): el JIT de Emu68 en un proceso big-endian, con exec, dos, graphics e intuition
    // nativas (en Rust); programas 68k que escriben, leen un fichero, abren una ventana en el escritorio y otros
    // hostiles; el último la mata. Sus llaves: 1 el permiso de página 0 (ExecBase en la dirección 4), 2 "ventanas" (el
    // compositor), 3 "archivos" (su ficha, en `FICHAS` de `inicio`) y 4 "sesiones" (S28: la guardia de ficheros pregunta
    // al usuario por ahí, con permisos sin llave). `inicio` la espera (`SE_ESPERAN`): va la última,
    // para que su ventana (abierta hasta 40 s si nadie la cierra) no retrase a nadie (antes iba delante de la caja
    // Linux, y `sin-maquina` llegaba tarde a su pregunta).
    // Con `uso`, esta no (corre sus programas de prueba): la de usar, sin pruebas, va al final de la lista (A3).
    // M4b (`docs/CHIPS_LOOP.md`): la máquina entera, un A500 que arranca la ROM de AROS de la imagen (llave "rom-amiga",
    // de `build.rs`; sin ella, la caja dice que se salta) y dice si llega a la espera del disco. Es la misma caja: con
    // esa llave no hace lo nativo. Sin canales y sin esperarla: corre mientras la otra caja hace sus pruebas. Con
    // `DASHOS_KICKSTART` al construir, otra con el Kickstart del usuario (llave "kickstart"; no va en las pruebas).
    // M7: con "archivos", para leer la ROM elegida en Ajustes (`ENVARC:Amiga/machine`); sin ella, la de AROS.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(en_uso)))]
    ("caja-maquina", programa!("caja-amiga"), &[("rom-amiga", DATOS)], &["archivos"]),
    #[cfg(all(entero, kickstart_usuario, not(feature = "paula"), not(feature = "carga"), not(en_uso)))]
    ("caja-kickstart", programa!("caja-amiga"), &[("kickstart", DATOS)], &[]),
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(en_uso)))]
    // Rama amiga-apps: y "red" (bsdsocket.library nativa, S13) y "sonido" (ahi.device y audio.device nativos, S19);
    // la caja las busca por su nombre en su tabla de llaves.
    ("caja-amiga", programa!("caja-amiga"), &[("pagina0", PAGINA_CERO)], &["ventanas", "archivos", "sesiones", "presion", "red", "sonido"]),
    // La demo (`make demo`): la caja Amiga en la imagen de usar, sin "presion" (es de una prueba: nadie lo sirve aquí).
    #[cfg(feature = "demo")]
    ("caja-amiga", programa!("caja-amiga"), &[("pagina0", PAGINA_CERO)], &["ventanas", "archivos", "sesiones", "red", "sonido"]),
    // S29: malware de laboratorio (`docs/diseño/S29-malware-linux-y-dashos.md`): un programa cualquiera con ventanas
    // que intenta llenar la memoria, capturar la pantalla, hacerse pasar por la caja Linux y escuchar las teclas y el
    // portapapeles de los demás mientras el guion teclea contraseñas. Al final, para no cambiar las marcas de los de antes.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(feature = "linux"), not(en_uso)))]
    ("espia", programa!("espia"), &[], &["ventanas"]),
    // Las ventanas de Dash (kit-c): un programa de Dash con ventana, botón y lista (`kit-c/pruebas/ventana.dash`, en
    // `build/dash-ventana` si estaba Dash al compilar). Sus llaves (en el orden de los canales de esta lista): 1
    // ventanas, 2 archivos, 3 sesiones (no la usa) y 4 el selector de ficheros, que `sesiones` aún no reparte. El
    // runtime de Dash sabe dónde está cada una por cuántas trae: 2 o 4, así; 3, lo que lanza `sesiones` (1 su canal, 2
    // archivos, 3 ventanas). Al final, para no cambiar las marcas de los de antes ni la cascada de sus ventanas (antes de
    // la caja Amiga, Ajustes salía encima del botón de cerrar de su ventana).
    // Con `linux`, fuera (como `espia`): a su ventana solo la lleva el guion de `arranque-virt`; en las pruebas de la
    // caja Linux nadie la cierra, sale encima de la terminal de la caja cuando acaba la caja Amiga y se queda con el
    // teclado y con los clics del guion (`arranque-virt-gpu` perdía así "terminal viva").
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(feature = "linux"), not(en_uso), dash_ventana))]
    ("dash-ventana", programa!("dash-ventana"), &[], &["ventanas", "archivos", "sesiones", "selector"]),
    // S10, los menús (`make arranque-virt-menus`): la misma prueba en la imagen de usar, para verla con sus menús.
    #[cfg(all(feature = "menus", dash_ventana))]
    ("dash-ventana", programa!("dash-ventana"), &[], &["ventanas", "archivos", "sesiones", "selector"]),
    // S10, los menús (rama `menus-pulido`): un programa del kit nativo con un submenú y menús que no caben; abre su
    // ventana cuando los menús han ido a la barra y han vuelto (`tools/guion_menus.py`). Llave: 1 ventanas.
    #[cfg(feature = "menus")]
    ("menus-prueba", programa!("menus-prueba"), &[], &["ventanas"]),
    // S13: la hora por la red (SNTP). El único con el permiso del reloj; de la red solo tiene la llave de conectar. Al
    // final, para no cambiar las marcas de los de antes.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga")))]
    ("hora", programa!("hora"), &[("reloj", RELOJ)], &["red"]),
    // S10, Commodities (`docs/bitacoras/commodities.md`): la prueba de punta a punta y hostil (sin permiso, reservados,
    // cien atajos, dos con la misma, Exchange, el atajo de verdad que pulsa el guion). Llaves: 1 ventanas, 2 sesiones.
    // Al final, para no cambiar las marcas de los de antes.
    #[cfg(all(entero, not(feature = "paula"), not(feature = "carga"), not(feature = "linux"), not(en_uso)))]
    ("commodity-prueba", programa!("commodity-prueba"), &[], &["ventanas", "sesiones"]),
    // S35, paso 2 (`docs/bitacoras/dominio-red.md`, `dominio-usb.md`): el dominio de red. El conductor de siempre,
    // `virtio-red`, sin aparato PCI: con "dominio-red" usa el transporte por mensajes (nombra ese canal antes que nadie:
    // lo lee él). Su prueba, que lee "dominio-control" (y con "sesiones" lee el registro común y mata al conductor para
    // ver que vuelve). Y el servicio del dominio, con la Image y el initramfs del dominio; el aparato se lo presta el
    // xHCI por "usb-dominio" (USB/IP: sin IOMMU, en cualquier máquina). Con "avisos", el aviso al usuario cuando el
    // dominio cae tres veces seguidas. El permiso de máquinas virtuales lo pide a `sesiones`, como la caja Linux
    // (decisión del usuario del 2026-11-12), que se lo da sin preguntar por ser del sistema; y por `sesiones` apunta en
    // el registro común cada vez que el dominio cae, y su consola en el fichero del dominio. Al final, para no cambiar
    // las marcas de los de antes.
    #[cfg(feature = "dominio")]
    ("virtio-red", programa!("virtio-red"), &[], &["red", "dominio-red"]),
    #[cfg(feature = "dominio")]
    ("dominio-prueba", programa!("dominio-prueba"), &[], &["red", "dominio-control", "sesiones"]),
    #[cfg(feature = "dominio")]
    ("dominio", programa!("dominio"), &[("dominio-linux", DATOS)], &["sesiones", "dominio-red", "dominio-control", "usb-dominio", "avisos"]),
    #[cfg(feature = "medir_fs")]
    ("medir-fs", programa!("medir-fs"), &[], &["archivos"]),
    // Rama sonido-pro: la ventana "Sonido" (el mezclador), que vive sin ventana hasta que se pide (el panel, Ajustes, la
    // barra: orden VENTANA del servicio). Con "sonido" mira el estado y mezcla. Al final, para no cambiar las marcas de
    // los de antes. Y en la imagen de las capturas del sonido, un reproductor de prueba que suena desde el arranque.
    #[cfg(entero)]
    ("mezclador", programa!("mezclador"), &[], &["ventanas", "sonido"]),
    // S32 en ARM (`docs/bitacoras/pi5-instalador.md`): la ventana "Instalar DashOS", como en x86. Solo en vivo (sin
    // "vivo-original" no se lanza). Al final, para no cambiar las marcas de los de antes.
    #[cfg(entero)]
    ("instalar", programa!("instalar"), &[("vivo-original", DATOS)], &["ventanas", "instalador", "sesiones", "archivos"]),
    // A3 (`docs/CAJA_LINUX_X86_LOOP.md`): la caja Amiga de usar (`make -C caja uso`), sin sus pruebas, con su servidor
    // de programas (los que se abren desde el explorador y el dock, por `sesiones`). Al final: las marcas de los demás no
    // cambian. La demo lleva la suya (la de las capturas), más arriba.
    #[cfg(all(entero, en_uso, not(feature = "demo")))]
    ("caja-amiga", programa!("caja-amiga"), &[("pagina0", PAGINA_CERO), ("caja-uso", DATOS)], &["ventanas", "archivos", "sesiones", "red", "sonido"]),
    #[cfg(feature = "sonido_demo")]
    ("melodia", programa!("melodia"), &[], &["sonido"]),
    #[cfg(feature = "medir")]
    ("medir", programa!("medir"), &[("medir", DATOS)], &[]),
];

const REGISTROS: u32 = 1;
const INTERRUPCION: u32 = 2;
const PERMISO_DMA: u32 = 3;
const REGISTRO: u32 = 4;
const FIRMWARE: u32 = 5;
/// Un objeto de memoria con datos, de solo lectura (U4: las medidas de la pantalla).
const DATOS: u32 = 6;
/// El permiso de la clase de plazo (S3).
const PLAZO: u32 = 7;
/// El permiso de máquinas virtuales (caja Linux, H9).
const MAQUINAS: u32 = 8;
/// El permiso de página 0 (H4, S3): solo para la caja Amiga.
const PAGINA_CERO: u32 = 9;
/// El permiso de apagar y reiniciar (llamada 51): no va en la lista de ningún programa; `inicio` lo busca por su nombre
/// ("apagar") y se lo manda a `sesiones` (`PERMISO_APAGAR` de su protocolo), que ya tiene sus 8 llaves.
const APAGAR: u32 = 10;
/// El permiso del aviso de memoria baja (llamada 53, S3): como el de apagar, `inicio` lo busca por su nombre
/// ("memoria") y se lo manda a `sesiones` (`PERMISO_MEMORIA`).
const AVISO_MEMORIA: u32 = 11;
/// El permiso de poner la hora del calendario (llamada 39 con 1, S13): solo para `hora`.
const RELOJ: u32 = 12;
/// Marca de un aparato que el servicio puede no tener: si falta, se lanza igual, sin esa llave (y las siguientes
/// corren un puesto).
const OPCIONAL: u32 = 0x100;
/// Las llaves de arranque llevan todos los derechos: `inicio` las reparte (transferir) a los servicios.
const DERECHOS: u32 = crate::objetos::TODOS;

/// La RAM pedida para el invitado de la caja Linux al compilar el kernel, en MB (`DASHOS_CAJA_LINUX_MB`), o 0: la regla
/// de serie (256 MB con 2 GB, 512 con 4 GB, 1 GB con 8 GB o más; `dashos::maquina::memoria_invitado`). caja-linux-grandes.
fn caja_linux_mb() -> u64 {
    let Some(t) = option_env!("DASHOS_CAJA_LINUX_MB") else { return 0 };
    let mut n = 0u64;
    for b in t.bytes() {
        if !b.is_ascii_digit() {
            return 0;
        }
        n = n.saturating_mul(10).saturating_add((b - b'0') as u64);
    }
    n.min(1 << 20)
}

fn nombre16(n: &str) -> [u8; 16] {
    let mut b = [0u8; 16];
    let l = n.len().min(16);
    b[..l].copy_from_slice(&n.as_bytes()[..l]);
    b
}

/// Los aparatos que se dan a `inicio`: nombre, compatible del árbol y si se da su interrupción.
const APARATOS: &[(&str, &str, bool)] = &[
    ("serie", "arm,pl011", true),
    ("sd", "brcm,bcm2711-emmc2", true),
    ("usb", "brcm,bcm2708-usb", true),
    ("buzon", "brcm,bcm2835-mbox", false),
];

/// Cómo se busca un aparato del PCIe: por su clase (clase, subclase e interfaz) o por fabricante y número de aparato.
#[derive(Clone, Copy)]
enum Pci {
    Clase(u32),
    Id(u16, u16),
}

/// El primer aparato que case con `quien` en el PCIe genérico de ECAM ("pci-host-ecam-generic", el de QEMU `virt` y
/// las máquinas con UEFI): (física y tamaño de la BAR del registro `bar` de su configuración, 0x10 para la 0, en
/// páginas enteras; su interrupción; y la física de su espacio de configuración, 4 KB). Mira el bus 0. Enciende la decodificación de memoria y el bus master, y
/// mide la BAR escribiendo unos (con la decodificación apagada mientras). Solo si el ECAM y la BAR caen en la ventana
/// de aparatos de la placa. Escrito con la especificación de PCI (espacio de configuración, cabecera de tipo 0). Las
/// clases: xHCI, 0x0C0330 (especificación de xHCI); NVMe, 0x010802 (especificación de NVMe).
fn aparato_pci(d: &Dtb, quien: Pci, bar: u64, nombre: &str) -> Option<(u64, u64, Option<u32>, u64)> {
    let n = d.compatible("pci-host-ecam-generic")?;
    let (ecam, _) = d.reg_cpu(&n, 0)?;
    if !crate::placa::es_periferico(ecam) {
        return None;
    }
    let r = |dispositivo: u64, off: u64| crate::mmio::RegLe32::new(crate::mmu::virt((ecam + (dispositivo << 15) + off) as usize));
    for dev in 0..32 {
        if r(dev, 0).leer() == 0xffff_ffff {
            continue;
        }
        let casa = match quien {
            Pci::Clase(clase) => r(dev, 8).leer() >> 8 == clase,
            Pci::Id(fabricante, aparato) => r(dev, 0).leer() == (aparato as u32) << 16 | fabricante as u32,
        };
        if !casa {
            continue;
        }
        let (bar0, bar1) = (r(dev, bar), r(dev, bar + 4));
        let bajo = bar0.leer();
        let es64 = bajo & 0x6 == 0x4;
        let alto = if es64 { bar1.leer() } else { 0 };
        let base = ((alto as u64) << 32) | (bajo & !0xf) as u64;
        // Medir: decodificación apagada, unos, leer, y volver a poner.
        let mando = r(dev, 4);
        let antes = mando.leer() & 0xffff;
        mando.escribir(antes & !0x7);
        bar0.escribir(0xffff_ffff);
        let mascara = bar0.leer() & !0xf;
        bar0.escribir(bajo);
        let tamano = (!mascara).wrapping_add(1) as u64;
        // Memoria y bus master encendidos (los bits 1 y 2 del registro de mando; el de estado no se toca), y la INTx
        // permitida (el bit 10 la apaga).
        mando.escribir((antes & !0x400) | 0x6);
        let paginas = tamano.max(memoria::PAGINA).div_ceil(memoria::PAGINA) * memoria::PAGINA;
        if base == 0 || !crate::placa::es_periferico(base) || !crate::placa::es_periferico(base + paginas - 1) {
            kprintln!("{}: BAR en {:#x} fuera de la ventana de aparatos", nombre, base);
            return None;
        }
        // Su interrupción: una MSI-X por el GICv2m si hay los dos (U6g); si no, la INTx de su patilla (1 a 4, INTA a
        // INTD, en el byte 0x3D; 0, sin INTx), por el `interrupt-map` (U6e).
        // La MSI-X solo con la tabla en la BAR 0 (la de `msix`).
        let msi = if bar == 0x10 { msix(d, &|off| r(dev, off), base, id_msi(d, &n, (dev as u32) << 3)) } else { None };
        let patilla = (r(dev, 0x3C).leer() >> 8) & 0xff;
        let irq = msi.or_else(|| if patilla != 0 { intx(d, &n, dev as u32, patilla) } else { None });
        match irq {
            Some(i) => kprintln!("{}: en el PCIe 0:{}.0, registros en {:#x} ({} KB), {} en la {}", nombre, dev, base, tamano / 1024, if msi.is_some() { "MSI-X" } else { "INTx" }, i),
            None => kprintln!("{}: en el PCIe 0:{}.0, registros en {:#x} ({} KB)", nombre, dev, base, tamano / 1024),
        }
        return Some((base, paginas, irq, ecam + (dev << 15)));
    }
    None
}

/// El número de aparato que ve el controlador de MSI (el DeviceID del ITS) para un RID del PCIe, por el `msi-map` del
/// nodo del PCIe (U6j; binding "pci-msi" de devicetree: entradas de RID base, phandle del controlador, número base y
/// cuántos). Sin `msi-map`, el mismo RID. Con ACPI, el cargador lo escribe desde el IORT.
fn id_msi(d: &Dtb, pcie: &crate::dtb::Nodo, rid: u32) -> u32 {
    let Some((mapa, largo)) = d.propiedad(pcie, "msi-map") else { return rid };
    for i in 0..largo / 16 {
        let (base, _, salida, cuantos) = (d.celda(mapa, 4 * i), d.celda(mapa, 4 * i + 1), d.celda(mapa, 4 * i + 2), d.celda(mapa, 4 * i + 3));
        if rid >= base && rid - base < cuantos {
            return salida + (rid - base);
        }
    }
    rid
}

/// Si el ITS está encendido (U6h): las MSI van por él.
static ITS_LISTO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// La siguiente SPI libre del GICv2m (U6g), 0 si aún no se ha leído su MSI_TYPER.
static MSI_SIGUIENTE: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// Una MSI-X para un aparato del PCIe por el ITS del GICv3 (U6h; `rid` es su número para el ITS, U6j) o por el marco GICv2m (el de QEMU `virt` con GICv2 y el de la MADT de ACPI; spec.
/// del GICv2m en la SBSA, apéndice E): el aparato escribe el número de una SPI en MSI_SETSPI_NS (0x40) del marco, y el
/// GIC la levanta, por flanco. Da al aparato la primera entrada de su tabla de MSI-X (spec. de PCI 3.0, 6.8.2: la
/// capacidad 0x11, con el control en los bits 31:16 de su primera palabra y la tabla en una BAR, aquí solo la 0) y
/// enciende la MSI-X, que apaga la INTx. `cfg` lee y escribe la configuración del aparato; `bar0`, su BAR 0 física.
fn msix(d: &Dtb, cfg: &dyn Fn(u64) -> crate::mmio::RegLe32, bar0: u64, rid: u32) -> Option<u32> {
    use core::sync::atomic::Ordering;
    // Con ITS (U6h) va por él; si no, por un marco GICv2m.
    let its = ITS_LISTO.load(Ordering::Relaxed);
    let marco = if its { None } else { Some(d.compatible("arm,gic-v2m-frame")?) };
    let (fisica, primera, cuantas) = match marco {
        Some(m) => {
            let (fisica, _) = d.reg_cpu(&m, 0)?;
            if !crate::placa::es_periferico(fisica) {
                return None;
            }
            // MSI_TYPER (0x08): la primera SPI en los bits 25:16 y cuántas en los 9:0.
            let typer = crate::mmio::RegLe32::new(crate::mmu::virt(fisica as usize + 0x08)).leer();
            (fisica, (typer >> 16) & 0x3ff, typer & 0x3ff)
        }
        None => (0, 0, 0),
    };
    if !its {
        let _ = MSI_SIGUIENTE.compare_exchange(0, primera, Ordering::Relaxed, Ordering::Relaxed);
    }
    // La lista de capacidades (bit 4 del estado), desde el puntero de 0x34.
    if (cfg(4).leer() >> 16) & (1 << 4) == 0 {
        return None;
    }
    let mut p = (cfg(0x34).leer() & 0xfc) as u64;
    let mut vueltas = 0;
    while p != 0 && vueltas < 48 {
        let palabra = cfg(p).leer();
        if palabra & 0xff == 0x11 {
            let tabla = cfg(p + 4).leer();
            if tabla & 7 != 0 {
                return None; // la tabla en otra BAR: aún no
            }
            let (destino, dato, intid) = if its {
                crate::its::msi(rid)?
            } else {
                let spi = MSI_SIGUIENTE.fetch_add(1, Ordering::Relaxed);
                if spi >= primera + cuantas {
                    return None;
                }
                crate::gic::por_flanco(spi);
                (fisica + 0x40, spi, spi)
            };
            let entrada = crate::mmu::virt((bar0 + (tabla & !7) as u64) as usize);
            crate::mmio::RegLe32::new(entrada).escribir(destino as u32);
            crate::mmio::RegLe32::new(entrada + 4).escribir((destino >> 32) as u32);
            crate::mmio::RegLe32::new(entrada + 8).escribir(dato);
            crate::mmio::RegLe32::new(entrada + 12).escribir(0); // sin máscara
            // Control: encendida (bit 15) y sin la máscara de función (bit 14).
            cfg(p).escribir((palabra & 0x3fff_ffff) | (1 << 31));
            return Some(intid);
        }
        p = ((palabra >> 8) & 0xfc) as u64;
        vueltas += 1;
    }
    None
}

/// La interrupción del GIC de la patilla `patilla` del aparato `dev` del bus 0, por el `interrupt-map` del nodo del
/// PCIe (especificación de devicetree, 2.4.3; "PCI Bus Binding to Open Firmware"): cada entrada es la dirección del
/// hijo (3 celdas: en la primera, el aparato en los bits 15:11), su patilla (1 celda), el phandle del padre, la
/// dirección del padre (sus #address-cells) y su interrupción (sus #interrupt-cells: tipo, número, flags), y se compara
/// con `interrupt-map-mask` aplicada. Solo vale con el GIC como padre.
fn intx(d: &Dtb, pcie: &crate::dtb::Nodo, dev: u32, patilla: u32) -> Option<u32> {
    let (mapa, largo) = d.propiedad(pcie, "interrupt-map")?;
    let (mascara, _) = d.propiedad(pcie, "interrupt-map-mask")?;
    let (m0, m3) = (d.celda(mascara, 0), d.celda(mascara, 3));
    let (hijo_dir, hijo_pat) = (dev << 11, patilla);
    let celdas = |phandle: u32| -> Option<(usize, usize)> {
        let mut r = None;
        d.cada_nodo(|n| {
            if r.is_none() && d.propiedad(n, "phandle").is_some_and(|(p, _)| d.celda(p, 0) == phandle) {
                let c = |nombre: &str, def: u32| d.propiedad(n, nombre).map_or(def, |(p, _)| d.celda(p, 0)) as usize;
                r = Some((c("#address-cells", 0), c("#interrupt-cells", 3)));
            }
        });
        r
    };
    let mut i = 0;
    while (i + 5) * 4 <= largo {
        let (dir, pat, phandle) = (d.celda(mapa, i), d.celda(mapa, i + 3), d.celda(mapa, i + 4));
        let (pdir, pirq) = celdas(phandle)?;
        if pirq < 2 || (i + 5 + pdir + pirq) * 4 > largo {
            return None;
        }
        if dir & m0 == hijo_dir & m0 && pat & m3 == hijo_pat & m3 {
            let (tipo, num) = (d.celda(mapa, i + 5 + pdir), d.celda(mapa, i + 6 + pdir));
            return Some(if tipo == 0 { 32 + num } else { 16 + num });
        }
        i += 5 + pdir + pirq;
    }
    None
}

/// La pantalla de un nodo `simple-framebuffer` con `status = "okay"`, si lo hay: (memoria, objeto con sus medidas).
fn pantalla_del_firmware(d: &Dtb) -> Option<(Objeto, Objeto)> {
    let n = d.compatible("simple-framebuffer")?;
    let (fisica, tamano) = d.reg_cpu(&n, 0)?;
    let celda = |nombre: &str| d.propiedad(&n, nombre).map(|(datos, _)| d.celda(datos, 0));
    let (ancho, alto, paso) = (celda("width")?, celda("height")?, celda("stride")?);
    let formato = match d.propiedad(&n, "format") {
        Some((datos, _)) if d.u8(datos + 1) == b'8' && d.u8(datos + 2) == b'b' => 1, // a8b8g8r8
        _ => 0,                                                                     // a8r8g8b8
    };
    let pagina = fisica & !(memoria::PAGINA - 1);
    let fin = (fisica + tamano).div_ceil(memoria::PAGINA) * memoria::PAGINA;
    kprintln!("pantalla del firmware: {}x{} en {:#x} ({} KB)", ancho, alto, fisica, tamano / 1024);
    let info = memoria::Memoria::nueva(memoria::PAGINA as usize, &crate::cupo::Cupo::raiz())?;
    let mut datos = [0u8; 20];
    for (i, v) in [ancho, alto, paso, formato, (fisica - pagina) as u32].iter().enumerate() {
        datos[4 * i..4 * i + 4].copy_from_slice(&v.to_le_bytes());
    }
    info.escribir(0, &datos);
    Some((Objeto::Firmware { fisica: pagina, tamano: fin - pagina }, Objeto::Memoria(alloc::sync::Arc::new(info))))
}

/// Arma las llaves de arranque y lanza `inicio`. Falso si no se pudo.
/// La pantalla de la consola del kernel, para el compositor (`escritorio`): la consola deja de pintar en ella. Mismo
/// formato que `pantalla_del_firmware`.
#[cfg(feature = "escritorio")]
fn pantalla_del_kernel() -> Option<(Objeto, Objeto)> {
    let (fisica, ancho, alto, paso, bgr) = crate::pantalla::ceder()?;
    let tamano = paso as u64 * alto as u64;
    let pagina = fisica & !(memoria::PAGINA - 1);
    let fin = (fisica + tamano).div_ceil(memoria::PAGINA) * memoria::PAGINA;
    kprintln!("pantalla de la consola del kernel, al compositor: {}x{} en {:#x}", ancho, alto, fisica);
    let info = memoria::Memoria::nueva(memoria::PAGINA as usize, &crate::cupo::Cupo::raiz())?;
    let mut datos = [0u8; 20];
    for (i, v) in [ancho, alto, paso, bgr as u32, (fisica - pagina) as u32].iter().enumerate() {
        datos[4 * i..4 * i + 4].copy_from_slice(&v.to_le_bytes());
    }
    info.escribir(0, &datos);
    Some((Objeto::Firmware { fisica: pagina, tamano: fin - pagina }, Objeto::Memoria(alloc::sync::Arc::new(info))))
}

pub fn lanzar() -> bool {
    let Some(d) = Dtb::desde() else { return false };
    let mut llaves: Vec<Llave> = Vec::new();
    let mut manifiesto: Vec<([u8; 16], u32, u32)> = Vec::new();
    // La llave 1 es el paquete; las de los aparatos empiezan en la 2.
    let mut apuntar = |llaves: &mut Vec<Llave>, nombre: &str, tipo: u32, l: Llave| {
        llaves.push(l);
        manifiesto.push((nombre16(nombre), tipo, llaves.len() as u32 + 1));
    };
    if let Some((bus, cpu, _)) = d.por_nombre("emmc2bus").and_then(|n| d.ventana_dma(&n, 0)) {
        // Uno por aparato, cada uno con su cuarentena (auditoría de la fase 4, M5): el del USB y el del buzón.
        for nombre in ["dma", "dma-buzon"] {
            let permiso = Objeto::PermisoDma(alloc::sync::Arc::new(memoria::PermisoDma::nuevo(memoria::Zona::Dma1G, bus.wrapping_sub(cpu))));
            apuntar(&mut llaves, nombre, PERMISO_DMA, Llave::nueva(permiso, DERECHOS));
        }
    }
    apuntar(&mut llaves, "registro", REGISTRO, Llave::nueva(Objeto::Registro, DERECHOS));
    apuntar(&mut llaves, "plazo", PLAZO, Llave::nueva(Objeto::PermisoPlazo, DERECHOS));
    // El permiso de máquinas virtuales (H9), haya o no hipervisor: sin él, crear una dice `E_NO_HAY`.
    apuntar(&mut llaves, "hipervisor", MAQUINAS, Llave::nueva(Objeto::PermisoMaquina, DERECHOS));
    if let Some((fisica, tamano)) = d.memoria_vc() {
        apuntar(&mut llaves, "vc", FIRMWARE, Llave::nueva(Objeto::Firmware { fisica, tamano }, DERECHOS));
    }
    // La Pi 5 (opciones `usb` y `banco`): el PCIe del RP1 y lo que cuelga de él, si están como hacen falta
    // (`diagnostico::usb_pi5` lo mira y lo cuenta).
    #[cfg(any(feature = "usb", feature = "banco"))]
    let rp1 = crate::diagnostico::usb_pi5(&d);
    // El serie del banco: el UART0 del RP1 (el cable del conector de 40, donde habla el Linux de la Pi), si el firmware lo
    // dejó encendido. El kernel saca por él lo escrito hasta ahora, y la consola lo toma en lugar del UART10.
    #[cfg(feature = "banco")]
    let serie_rp1 = rp1.map(|r| r.serie).filter(|s| crate::serie::otra(*s));
    #[cfg(not(feature = "banco"))]
    let serie_rp1: Option<u64> = None;
    for &(nombre, compatible, con_irq) in APARATOS {
        let Some(n) = d.compatible(compatible) else { continue };
        let Some((mut fisica, tamano)) = d.reg_cpu(&n, 0) else { continue };
        if nombre == "serie" && let Some(otra) = serie_rp1 {
            fisica = otra;
        }
        // La llave cubre páginas enteras: el buzón, por ejemplo, empieza a mitad de una (0x880).
        let pagina = fisica & !(memoria::PAGINA - 1);
        let tamano = (fisica + tamano - pagina).div_ceil(memoria::PAGINA) * memoria::PAGINA;
        let fisica = pagina;
        apuntar(&mut llaves, nombre, REGISTROS, Llave::nueva(Objeto::Registros { fisica, tamano }, DERECHOS));
        if con_irq {
            if let Some((datos, _)) = d.propiedad(&n, "interrupts") {
                // interrupts = <tipo número flags>; tipo 0 es SPI, que en el GIC empiezan en la 32.
                let intid = if d.celda(datos, 0) == 0 { 32 + d.celda(datos, 1) } else { 16 + d.celda(datos, 1) };
                if let Some(irq) = interrupciones::Interrupcion::nueva(intid) {
                    apuntar(&mut llaves, nombre, INTERRUPCION, Llave::nueva(Objeto::Interrupcion(irq), DERECHOS));
                }
            }
        }
    }
    // La Pi 5 (opción `usb`): los dos xHCI del RP1. Sus registros (64 KB: los del xHCI y los globales del DWC3) y un permiso DMA cada uno, con el
    // desplazamiento de bus del `dma-ranges` del PCIe (física + 64 GB). Se miran antes de dar la pantalla al compositor.
    #[cfg(feature = "usb")]
    if let Some(r) = rp1 {
        for (i, fisica) in r.usb.iter().enumerate() {
            let Some(fisica) = *fisica else { continue };
            let (nombre, dma) = if i == 0 { ("xhci0", "dma-xhci0") } else { ("xhci1", "dma-xhci1") };
            apuntar(&mut llaves, nombre, REGISTROS, Llave::nueva(Objeto::Registros { fisica, tamano: 0x1_0000 }, DERECHOS));
            let permiso = Objeto::PermisoDma(alloc::sync::Arc::new(memoria::PermisoDma::nuevo(memoria::Zona::Dma1G, r.dma)));
            apuntar(&mut llaves, dma, PERMISO_DMA, Llave::nueva(permiso, DERECHOS));
        }
        // La red con cable: los registros del GEM (16 KB) y su permiso DMA, como los de los xHCI.
        if let Some(fisica) = r.gem {
            apuntar(&mut llaves, "gem", REGISTROS, Llave::nueva(Objeto::Registros { fisica, tamano: 0x4000 }, DERECHOS));
            let permiso = Objeto::PermisoDma(alloc::sync::Arc::new(memoria::PermisoDma::nuevo(memoria::Zona::Dma1G, r.dma)));
            apuntar(&mut llaves, "dma-gem", PERMISO_DMA, Llave::nueva(permiso, DERECHOS));
        }
    }
    // G3 (opción `gpu`): la V3D de la BCM2712, si el árbol la trae (`brcm,2712-v3d`, aunque esté "disabled": su Linux
    // la enciende con un overlay; el firmware la deja con reloj y alimentación, medido con el banco). Sus registros
    // ("hub" y "core0" de `reg-names`, en páginas enteras), sus dos interrupciones (SPI) y un permiso DMA de la zona
    // normal sin desplazamiento: el bus `axi` ve la RAM 1:1 (`dma-ranges`).
    #[cfg(all(feature = "gpu", feature = "virt"))]
    {
        let permiso = Objeto::PermisoDma(alloc::sync::Arc::new(memoria::PermisoDma::nuevo(memoria::Zona::Normal, 0)));
        apuntar(&mut llaves, "dma-prueba", PERMISO_DMA, Llave::nueva(permiso, DERECHOS));
    }
    #[cfg(all(feature = "gpu", not(feature = "virt")))]
    if let Some(n) = d.compatible("brcm,2712-v3d") {
        for (i, nombre) in ["v3d-hub", "v3d-core0"].into_iter().enumerate() {
            let Some((fisica, tamano)) = d.reg_cpu(&n, i) else { continue };
            let pagina = fisica & !(memoria::PAGINA - 1);
            let tamano = (fisica + tamano - pagina).div_ceil(memoria::PAGINA) * memoria::PAGINA;
            apuntar(&mut llaves, nombre, REGISTROS, Llave::nueva(Objeto::Registros { fisica: pagina, tamano }, DERECHOS));
        }
        if let Some((datos, _)) = d.propiedad(&n, "interrupts") {
            for (i, nombre) in ["v3d-irq0", "v3d-irq1"].into_iter().enumerate() {
                if d.celda(datos, 3 * i) != 0 {
                    continue;
                }
                if let Some(irq) = interrupciones::Interrupcion::nueva(32 + d.celda(datos, 3 * i + 1)) {
                    apuntar(&mut llaves, nombre, INTERRUPCION, Llave::nueva(Objeto::Interrupcion(irq), DERECHOS));
                }
            }
        }
        let permiso = Objeto::PermisoDma(alloc::sync::Arc::new(memoria::PermisoDma::nuevo(memoria::Zona::Normal, 0)));
        apuntar(&mut llaves, "dma-v3d", PERMISO_DMA, Llave::nueva(permiso, DERECHOS));
    }
    // La Pi 5 (opción `nvme`): el NVMe del conector PCIe externo, si el pcie1 sube y todo cuadra (`diagnostico::nvme_pi5`
    // lo levanta y lo cuenta). Sus registros (la BAR 0, en la ventana de salida del pcie1) y un permiso DMA con el
    // desplazamiento de su `dma-ranges` (física + 64 GB). Sin interrupción: `nvme` sondea. En QEMU `virt` no hay pcie1:
    // el NVMe sale del PCIe genérico, más abajo, como siempre.
    #[cfg(feature = "nvme")]
    if let Some(r) = crate::diagnostico::nvme_pi5(&d) {
        apuntar(&mut llaves, "nvme", REGISTROS, Llave::nueva(Objeto::Registros { fisica: r.bar0, tamano: r.tam }, DERECHOS));
        let permiso = Objeto::PermisoDma(alloc::sync::Arc::new(memoria::PermisoDma::nuevo(memoria::Zona::Dma1G, r.dma)));
        apuntar(&mut llaves, "dma-nvme", PERMISO_DMA, Llave::nueva(permiso, DERECHOS));
    }
    // Y su modo de solo lectura (en la Pi 5 y en las imágenes de QEMU que la imitan): sin esta llave, `nvme` no se lanza.
    #[cfg(feature = "nvme")]
    if let Some(m) = memoria::Memoria::nueva(memoria::PAGINA as usize, &crate::cupo::Cupo::raiz()) {
        m.escribir(0, &[NVME_MODO]);
        apuntar(&mut llaves, "nvme-solo-leer", DATOS, Llave::nueva(Objeto::Memoria(alloc::sync::Arc::new(m)), LEER | crate::objetos::TRANSFERIR));
    }
    // La pantalla que dejó el firmware (U4): un nodo `simple-framebuffer` del árbol, que pone el cargador UEFI. Su
    // memoria, como memoria del firmware (está fuera de la RAM o en una zona reservada), y sus medidas en un objeto de
    // memoria: ancho, alto, bytes por línea, formato (0 a8r8g8b8, 1 a8b8g8r8) y desplazamiento dentro de la página.
    // Con `escritorio`, la pantalla de la consola del kernel (la del buzón en la Pi 5); si no, la del árbol.
    #[cfg(feature = "escritorio")]
    let del_firmware = pantalla_del_kernel().or_else(|| pantalla_del_firmware(&d));
    #[cfg(not(feature = "escritorio"))]
    let del_firmware = pantalla_del_firmware(&d);
    if let Some((pantalla, info)) = del_firmware {
        apuntar(&mut llaves, "pantalla", FIRMWARE, Llave::nueva(pantalla, DERECHOS));
        apuntar(&mut llaves, "pantalla-info", DATOS, Llave::nueva(info, LEER | crate::objetos::TRANSFERIR));
    }
    // El banco de medidas (M0): los ELF de los hijos de prueba, en un objeto de memoria solo de lectura.
    #[cfg(feature = "medir")]
    {
        static PAQUETE_MEDIR: &[u8] = include_bytes!("../../usuario/target/medir.paq");
        if let Some(m) = memoria::Memoria::nueva(PAQUETE_MEDIR.len(), &crate::cupo::Cupo::raiz()) {
            m.escribir(0, PAQUETE_MEDIR);
            apuntar(&mut llaves, "medir", DATOS, Llave::nueva(Objeto::Memoria(alloc::sync::Arc::new(m)), LEER | crate::objetos::TRANSFERIR));
        }
    }
    // Lo que se sabe de la máquina, para quien lo necesite (la caja Linux, H9): la RAM que conoce el kernel en bytes
    // (u64), si hay hipervisor (u64, 1 o 0) y la RAM pedida para el invitado de la caja Linux (u64, bytes; 0 = la regla
    // de serie): `DASHOS_CAJA_LINUX_MB` al compilar (caja-linux-grandes). Solo de lectura.
    if let Some(m) = memoria::Memoria::nueva(memoria::PAGINA as usize, &crate::cupo::Cupo::raiz()) {
        let mut datos = [0u8; 24];
        datos[0..8].copy_from_slice(&(memoria::paginas().total() as u64 * memoria::PAGINA).to_le_bytes());
        datos[8..16].copy_from_slice(&(crate::base::hiper::hay() as u64).to_le_bytes());
        datos[16..24].copy_from_slice(&(caja_linux_mb() << 20).to_le_bytes());
        m.escribir(0, &datos);
        apuntar(&mut llaves, "sistema", DATOS, Llave::nueva(Objeto::Memoria(alloc::sync::Arc::new(m)), LEER | crate::objetos::TRANSFERIR));
    }
    // A3 (`docs/CAJA_LINUX_X86_LOOP.md`): la marca de la caja Amiga de usar ("caja-uso"): `inicio` no la espera.
    #[cfg(all(en_uso, not(feature = "demo")))]
    if let Some(m) = memoria::Memoria::nueva(memoria::PAGINA as usize, &crate::cupo::Cupo::raiz()) {
        apuntar(&mut llaves, "caja-uso", DATOS, Llave::nueva(Objeto::Memoria(alloc::sync::Arc::new(m)), LEER | crate::objetos::TRANSFERIR));
    }
    // La caja Linux (H9) con un kernel de Linux de verdad: su Image, en un objeto de memoria solo de lectura.
    #[cfg(feature = "linux")]
    {
        static LINUX: &[u8] = include_bytes!("../target/linux/Image");
        if let Some(m) = memoria::Memoria::nueva(LINUX.len(), &crate::cupo::Cupo::raiz()) {
            m.escribir(0, LINUX);
            apuntar(&mut llaves, "linux", DATOS, Llave::nueva(Objeto::Memoria(alloc::sync::Arc::new(m)), LEER | crate::objetos::TRANSFERIR));
        }
        // Su initramfs (busybox), de target/linux/initrd: vacío si no hay.
        static INITRD: &[u8] = include_bytes!("../target/linux/initrd");
        if !INITRD.is_empty()
            && let Some(m) = memoria::Memoria::nueva(INITRD.len(), &crate::cupo::Cupo::raiz())
        {
            m.escribir(0, INITRD);
            apuntar(&mut llaves, "initrd", DATOS, Llave::nueva(Objeto::Memoria(alloc::sync::Arc::new(m)), LEER | crate::objetos::TRANSFERIR));
        }
    }
    // M4b: las ROM de la máquina entera de la caja Amiga (`build.rs`, `roms_amiga`), en objetos de memoria de solo
    // lectura: la de AROS (vacía si no estaba al construir) y, si se dio al construir, el Kickstart del usuario.
    #[cfg(feature = "virt")]
    {
        static ROM_AMIGA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rom-amiga.lz4"));
        #[cfg(kickstart_usuario)]
        static KICKSTART: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/kickstart.lz4"));
        #[cfg(not(kickstart_usuario))]
        static KICKSTART: &[u8] = &[];
        for (nombre, comprimida) in [("rom-amiga", ROM_AMIGA), ("kickstart", KICKSTART)] {
            if let Some(datos) = crate::lz4::programa(comprimida)
                && let Some(m) = memoria::Memoria::nueva(datos.len(), &crate::cupo::Cupo::raiz())
            {
                m.escribir(0, &datos);
                apuntar(&mut llaves, nombre, DATOS, Llave::nueva(Objeto::Memoria(alloc::sync::Arc::new(m)), LEER | crate::objetos::TRANSFERIR));
            }
        }
    }
    // La V3D (C50): solo si su puente contesta. QEMU no la emula, y leer su ventana daría un fallo de bus: se sondea.
    // Sus registros son ventanas fijas (`docs/spec/hw/v3d.md`, §2.1 y §2.4). Su permiso DMA tiene desplazamiento 0: la
    // V3D ve direcciones físicas.
    // Solo si esa dirección es de aparatos en esta placa (en QEMU `virt` no lo es, U3).
    let puente = if crate::placa::es_periferico(0xFEC1_1000) {
        crate::mmio::RegLe32::new(crate::mmu::virt(0xFEC1_1000) + 0x20).sondear()
    } else {
        None
    };
    if puente == Some(0x6272_6467) {
        for (nombre, fisica, tamano) in [("v3d", 0xFEC0_0000, 0x8000), ("v3d-puente", 0xFEC1_1000, 0x1000), ("pm", 0xFE10_0000, 0x1000), ("cprman", 0xFE10_1000, 0x1000)] {
            apuntar(&mut llaves, nombre, REGISTROS, Llave::nueva(Objeto::Registros { fisica, tamano }, DERECHOS));
        }
        let permiso = Objeto::PermisoDma(alloc::sync::Arc::new(memoria::PermisoDma::nuevo(memoria::Zona::Normal, 0)));
        apuntar(&mut llaves, "dma-gpu", PERMISO_DMA, Llave::nueva(permiso, DERECHOS));
    }
    // El xHCI y el NVMe del PCIe genérico (U6), si los hay: sus registros (la BAR 0) y un permiso DMA propio para
    // cada uno. En QEMU `virt` los aparatos del PCIe alcanzan toda la memoria; se les da la zona de DMA, como a los
    // demás.
    // Con GICv3, el ITS para sus MSI (U6h), si lo hay.
    if d.compatible("pci-host-ecam-generic").is_some() && crate::its::iniciar(&d) {
        ITS_LISTO.store(true, core::sync::atomic::Ordering::Relaxed);
    }
    // El sonido de virtio (A2, S19): virtio 1.2, 4.1.2, fabricante 0x1af4 y aparato 0x1040 más el tipo, 25. Sus
    // registros los dicen sus capacidades de configuración; en QEMU, todos en la BAR 4. El controlador recibe también
    // su espacio de configuración, para leerlas.
    if let Some((fisica, tamano, irq, cfg)) = aparato_pci(&d, Pci::Id(0x1af4, 0x1059), 0x20, "virtio-sonido") {
        apuntar(&mut llaves, "virtio-sonido", REGISTROS, Llave::nueva(Objeto::Registros { fisica, tamano }, DERECHOS));
        apuntar(&mut llaves, "vsonido-cfg", REGISTROS, Llave::nueva(Objeto::Registros { fisica: cfg, tamano: memoria::PAGINA }, DERECHOS));
        if let Some(irq) = irq.and_then(interrupciones::Interrupcion::nueva) {
            apuntar(&mut llaves, "virtio-sonido", INTERRUPCION, Llave::nueva(Objeto::Interrupcion(irq), DERECHOS));
        }
        let permiso = Objeto::PermisoDma(alloc::sync::Arc::new(memoria::PermisoDma::nuevo(memoria::Zona::Dma1G, 0)));
        apuntar(&mut llaves, "dma-vsonido", PERMISO_DMA, Llave::nueva(permiso, DERECHOS));
    }
    // La red de virtio (S13): virtio 1.2, 4.1.2, el aparato 0x1040 más el tipo, 1; solo el moderno (en QEMU,
    // `disable-legacy=on`). Como el sonido: registros de la BAR 4 y su configuración, para leer las capacidades.
    if let Some((fisica, tamano, irq, cfg)) = aparato_pci(&d, Pci::Id(0x1af4, 0x1041), 0x20, "virtio-red") {
        apuntar(&mut llaves, "virtio-red", REGISTROS, Llave::nueva(Objeto::Registros { fisica, tamano }, DERECHOS));
        apuntar(&mut llaves, "vred-cfg", REGISTROS, Llave::nueva(Objeto::Registros { fisica: cfg, tamano: memoria::PAGINA }, DERECHOS));
        match irq.and_then(interrupciones::Interrupcion::nueva) {
            Some(irq) => apuntar(&mut llaves, "virtio-red", INTERRUPCION, Llave::nueva(Objeto::Interrupcion(irq), DERECHOS)),
            // La INTx compartida con otro aparato ya tiene dueño: el controlador mira sus colas con un temporizador.
            None if irq.is_some() => kprintln!("virtio-red: su INTx ya es de otro; irá con un temporizador"),
            None => {}
        }
        let permiso = Objeto::PermisoDma(alloc::sync::Arc::new(memoria::PermisoDma::nuevo(memoria::Zona::Dma1G, 0)));
        apuntar(&mut llaves, "dma-vred", PERMISO_DMA, Llave::nueva(permiso, DERECHOS));
    }
    // S35, paso 2: el kernel y el initramfs del dominio de red. Su aparato es USB y lo presta el xHCI: la e1000 por PCI
    // sin IOMMU (el paso intermedio) se retiró (`docs/bitacoras/dominio-usb.md`).
    #[cfg(feature = "dominio")]
    {
        // Los dos en un objeto (un programa nace con 8 llaves como mucho): el largo de cada uno (u64) y detrás, seguidos.
        static IMAGEN: &[u8] = include_bytes!("../target/dominio/Image");
        static INITRD: &[u8] = include_bytes!("../target/dominio/initrd");
        if let Some(m) = memoria::Memoria::nueva(16 + IMAGEN.len() + INITRD.len(), &crate::cupo::Cupo::raiz()) {
            m.escribir(0, &(IMAGEN.len() as u64).to_le_bytes());
            m.escribir(8, &(INITRD.len() as u64).to_le_bytes());
            m.escribir(16, IMAGEN);
            m.escribir(16 + IMAGEN.len(), INITRD);
            apuntar(&mut llaves, "dominio-linux", DATOS, Llave::nueva(Objeto::Memoria(alloc::sync::Arc::new(m)), LEER | crate::objetos::TRANSFERIR));
        }
    }
    // La GPU de virtio (multimonitor): virtio 1.2, 4.1.2, el aparato 0x1040 más el tipo, 16; solo el moderno. Como el
    // sonido: registros de la BAR 4 y su configuración, para leer las capacidades.
    if let Some((fisica, tamano, irq, cfg)) = aparato_pci(&d, Pci::Id(0x1af4, 0x1050), 0x20, "virtio-gpu") {
        apuntar(&mut llaves, "virtio-gpu", REGISTROS, Llave::nueva(Objeto::Registros { fisica, tamano }, DERECHOS));
        apuntar(&mut llaves, "vgpu-cfg", REGISTROS, Llave::nueva(Objeto::Registros { fisica: cfg, tamano: memoria::PAGINA }, DERECHOS));
        if let Some(irq) = irq.and_then(interrupciones::Interrupcion::nueva) {
            apuntar(&mut llaves, "virtio-gpu", INTERRUPCION, Llave::nueva(Objeto::Interrupcion(irq), DERECHOS));
        }
        let permiso = Objeto::PermisoDma(alloc::sync::Arc::new(memoria::PermisoDma::nuevo(memoria::Zona::Dma1G, 0)));
        apuntar(&mut llaves, "dma-vgpu", PERMISO_DMA, Llave::nueva(permiso, DERECHOS));
    }
    // Con `usb` (la prueba en QEMU `virt` de la imagen del USB de la Pi 5), el xHCI de QEMU hace de `xhci0`.
    #[cfg(feature = "usb")]
    let xhci = ("xhci0", "dma-xhci0");
    #[cfg(not(feature = "usb"))]
    let xhci = ("xhci", "dma-xhci");
    for (nombre, dma, clase) in [(xhci.0, xhci.1, 0x0C_0330), ("nvme", "dma-nvme", 0x01_0802)] {
        if let Some((fisica, tamano, irq, _)) = aparato_pci(&d, Pci::Clase(clase), 0x10, nombre) {
            apuntar(&mut llaves, nombre, REGISTROS, Llave::nueva(Objeto::Registros { fisica, tamano }, DERECHOS));
            if let Some(irq) = irq.and_then(interrupciones::Interrupcion::nueva) {
                apuntar(&mut llaves, nombre, INTERRUPCION, Llave::nueva(Objeto::Interrupcion(irq), DERECHOS));
            }
            let permiso = Objeto::PermisoDma(alloc::sync::Arc::new(memoria::PermisoDma::nuevo(memoria::Zona::Dma1G, 0)));
            apuntar(&mut llaves, dma, PERMISO_DMA, Llave::nueva(permiso, DERECHOS));
        }
    }
    // H4 (S3): el permiso de página 0, para la caja Amiga (ExecBase en la dirección 4). El último: así no cambia el
    // número de las llaves de antes.
    apuntar(&mut llaves, "pagina0", PAGINA_CERO, Llave::nueva(Objeto::PermisoPaginaCero, DERECHOS));
    // El permiso de apagar y reiniciar (decisión del usuario del 2026-11-13): para `sesiones`. Tras el de página 0, por
    // lo mismo.
    apuntar(&mut llaves, "apagar", APAGAR, Llave::nueva(Objeto::PermisoApagar, DERECHOS));
    // S3: el del aviso de memoria baja, para `sesiones`. El último, por lo mismo.
    apuntar(&mut llaves, "memoria", AVISO_MEMORIA, Llave::nueva(Objeto::PermisoMemoria, DERECHOS));
    // S13: el de poner la hora, para `hora`. El último, por lo mismo.
    apuntar(&mut llaves, "reloj", RELOJ, Llave::nueva(Objeto::PermisoReloj, DERECHOS));
    // S32 en ARM: arrancado en vivo. El sistema en memoria ("vivo", para `disco-vivo`) y la zona entera tal como la dejó
    // el firmware ("vivo-original", de solo lectura, para el instalador), como en x86 (`inicio_x86.rs`).
    let en_vivo = match vivo_en_memoria() {
        Some((sistema, original)) => {
            apuntar(&mut llaves, "vivo", DATOS, Llave::nueva(Objeto::Memoria(alloc::sync::Arc::new(sistema)), DERECHOS));
            apuntar(&mut llaves, "vivo-original", DATOS, Llave::nueva(Objeto::Memoria(alloc::sync::Arc::new(original)), LEER | crate::objetos::TRANSFERIR));
            true
        }
        None => false,
    };
    // En vivo, el canal "disco" es el de `disco-vivo`; el NVMe sirve "nvme", que solo usa el instalador.
    let canal = |c: &'static str, programa: &str| match (c, programa) {
        ("disco", "nvme") if en_vivo => "nvme",
        _ => c,
    };
    // Un servicio al que le falta algún aparato no se lanza (la GPU en QEMU, por ejemplo).
    let lanzables: Vec<_> = PROGRAMAS
        .iter()
        // Con `medir`, nada que reste CPU a las pruebas: solo la consola y el orquestador.
        .filter(|(nombre, _, _, _)| !cfg!(feature = "medir") || ["consola", "medir"].contains(nombre))
        // Con `medir_fs` (paso F), solo el disco, el servicio de archivos y el banco.
        .filter(|(nombre, _, _, _)| !cfg!(feature = "medir_fs") || ["consola", "nvme", "archivos", "medir-fs"].contains(nombre))
        .filter(|(nombre, _, aparatos, _)| {
            let falta = aparatos.iter().find(|(a, t)| t & OPCIONAL == 0 && !manifiesto.iter().any(|(n, tm, _)| *n == nombre16(a) && tm == t));
            if let Some((a, _)) = falta {
                kprintln!("inicio: {} no se lanza: falta {}", nombre, a);
            }
            falta.is_none()
        })
        // U7: la caja Amiga en el orden de bytes que admite la CPU.
        .map(|&(nombre, elf, aparatos, suyos)| (nombre, caja_de_esta_cpu(nombre, elf), aparatos, suyos))
        .collect();
    let mut paquete: Vec<u8> = Vec::new();
    paquete.extend_from_slice(&(manifiesto.len() as u32).to_le_bytes());
    for (nombre, tipo, llave) in &manifiesto {
        paquete.extend_from_slice(nombre);
        paquete.extend_from_slice(&tipo.to_le_bytes());
        paquete.extend_from_slice(&llave.to_le_bytes());
    }
    paquete.extend_from_slice(&(lanzables.len() as u32).to_le_bytes());
    let mut canales: Vec<&str> = Vec::new();
    for (nombre, elf, aparatos, suyos) in lanzables.iter() {
        let mut suyos_aparatos = [0xFFu8; 8];
        for (k, (aparato, tipo)) in aparatos.iter().enumerate().take(8) {
            if let Some(i) = manifiesto.iter().position(|(n, t, _)| *n == nombre16(aparato) && *t == tipo & !OPCIONAL) {
                suyos_aparatos[k] = i as u8;
            }
        }
        let mut de_canales = 0u32;
        for c in suyos.iter().map(|c| canal(*c, nombre)) {
            let i = canales.iter().position(|x| *x == c).unwrap_or_else(|| {
                canales.push(c);
                canales.len() - 1
            });
            de_canales |= 1 << i;
        }
        // El tamaño del ELF sin comprimir: lo primero que guarda `build.rs`.
        paquete.extend_from_slice(elf.get(0..4).unwrap_or(&[0; 4]));
        paquete.extend_from_slice(&de_canales.to_le_bytes());
        paquete.extend_from_slice(&suyos_aparatos);
        paquete.extend_from_slice(&nombre16(nombre));
    }
    // Los nombres de los canales, para la tabla de llaves de cada programa.
    paquete.extend_from_slice(&(canales.len() as u32).to_le_bytes());
    for c in &canales {
        paquete.extend_from_slice(&nombre16(c));
    }
    for (nombre, elf, _, _) in lanzables.iter() {
        while paquete.len() % 8 != 0 {
            paquete.push(0);
        }
        let Some(elf) = crate::lz4::programa(elf) else {
            kprintln!("inicio: {} no se descomprime (o no da su huella)", nombre);
            return false;
        };
        paquete.extend_from_slice(&elf);
    }
    let raiz = crate::cupo::Cupo::raiz();
    let Some(m) = memoria::Memoria::nueva(paquete.len(), &raiz) else { return false };
    m.escribir(0, &paquete);
    llaves.insert(0, Llave::nueva(Objeto::Memoria(alloc::sync::Arc::new(m)), LEER));
    let Some(inicio) = crate::lz4::programa(INICIO) else {
        kprintln!("inicio no se descomprime (o no da su huella)");
        return false;
    };
    match crate::procesos::lanzar(&inicio, llaves, Some(1), raiz) {
        Ok(_) => true,
        Err((e, _)) => {
            kprintln!("no se pudo lanzar inicio: {:?}", e);
            false
        }
    }
}

/// S32 en ARM: la zona del sistema en vivo (la del `initramfs` de la Pi 5, o la del cargador UEFI) en dos objetos de
/// memoria: el sistema solo (de la cabecera "DashVivo", para `disco-vivo`) y la zona entera (para el instalador). El
/// formato de la cabecera es el de x86 (`uefi/src/x86_64/vivo.rs`). `None` si no hay zona o no cuadra.
fn vivo_en_memoria() -> Option<(memoria::Memoria, memoria::Memoria)> {
    let (_, tam) = memoria::vivo()?;
    let mut cab = [0u8; 80];
    if !memoria::vivo_leer(0, &mut cab) || &cab[..8] != b"DashVivo" {
        kprintln!("vivo: la zona del firmware no tiene su cabecera");
        return None;
    }
    let u = |o: usize| u64::from_le_bytes(cab[o..o + 8].try_into().unwrap());
    let (desde, largo) = (u(16), u(24));
    if largo < 4096 || desde.checked_add(largo).is_none_or(|f| f > tam) {
        kprintln!("vivo: el sistema se sale de la zona");
        return None;
    }
    let raiz = crate::cupo::Cupo::raiz();
    let sistema = memoria::Memoria::nueva(largo as usize, &raiz)?;
    let original = memoria::Memoria::nueva(tam as usize, &raiz)?;
    let mut b = alloc::vec![0u8; 1 << 20];
    let mut o = 0u64;
    while o < tam {
        let n = (tam - o).min(b.len() as u64) as usize;
        if !memoria::vivo_leer(o, &mut b[..n]) {
            return None;
        }
        original.escribir(o as usize, &b[..n]);
        let (a, z) = (o.max(desde), (o + n as u64).min(desde + largo));
        if a < z {
            sistema.escribir((a - desde) as usize, &b[(a - o) as usize..(z - o) as usize]);
        }
        o += n as u64;
    }
    kprintln!("vivo: arrancado en vivo; el sistema ({} KB) en memoria", largo / 1024);
    Some((sistema, original))
}
