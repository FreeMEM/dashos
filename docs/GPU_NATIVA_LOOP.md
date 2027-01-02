# Gráficas nativas: plan y bitácora

Encargo del usuario del 2026-12-12 (por jefe-dash): controladores nativos de gráficas en DashOS, en este orden:
Raspberry Pi 5 (V3D 7.1 de la BCM2712), Intel Arc A310 (DG2) y Radeon 610M (Granite Ridge), las dos de shiva. Después,
NVIDIA (el usuario la quiere también). Es la fase de gráficas de S41 (`docs/diseño/S41-controladores-de-linux-nativos.md`),
camino B: el controlador de Linux tal cual, en un proceso de DashOS, con una capa que le imita el kernel de Linux.

Rama `gpu-pi5`, worktree `.worktrees/gpu-pi5`, desde `origin/main` (ce98074e). PR y fusión en `main` solo con el sí
del usuario (lo pide jefe-dash).

Papel de esta sesión: **zona del controlador de Linux** (AGENTS.md, regla 7). Aquí se lee y se compila Linux. Por eso
esta sesión no escribe controladores propios de sala limpia (camino A) ni pasa nada de lo leído a ficheros MPL que
vengan de código GPL. Lo que toque del kernel de DashOS (llamadas nuevas) es genérico y no sale de Linux.

## Lo que hay hoy

- **La gráfica va por dominio**: una máquina virtual con Linux y sus controladores (S34, S35, S38). Funciona, pero
  cuesta memoria, latencia y un hipervisor.
- **V3D 4.2 de la Pi 4, propia (camino A, MPL)**: `docs/spec/hw/v3d.md` (lado del kernel; la sección 16 dice qué cambia
  en la 7.1), `mesa-v3d.md` (lo que Mesa pide al kernel), `v3d-listas.md` (listas para borrar sin Mesa), y el código en
  `usuario/src/graficos/` y el servicio `gpu` (C24, C27, C50). Probado solo en QEMU a medias: QEMU no imita la V3D.
- **Un controlador en un proceso ya se puede hacer**: el proceso pide al kernel sus registros
  (`registros_proyectar`), su interrupción (`interrupcion_asociar`, llega como mensaje por un canal) y memoria DMA
  (`memoria_dma`, trozos contiguos de hasta 4 MB con su dirección de bus). Así van NVMe, xHCI, HDA, la red...
- **POSIX** (`docs/POSIX_LOOP.md`): relibc sobre `posix/linux`. Hay `open`, `ioctl`, `mmap`, `poll`, hilos y futex.
  Falta lo propio de DRM: un `/dev/dri/renderD128` que lleve sus `ioctl` y su `mmap` al controlador.
- **La Pi 5 de verdad**: DashOS arrancó en ella con tarjeta y fotos (pantalla del firmware, escritorio). No hay banco de
  pruebas: ni serie, ni arranque por red. El plan de arranque por red de 2026-11-28 no se llegó a montar.
- **shiva**: la Arc A310 (0a:00.0, `i915`) lleva las tres pantallas del usuario. La Radeon 610M (01:00.0, `amdgpu`)
  no tiene nada conectado.

## Licencias (dato de jefe-dash, 2026-12-12; se comprueba fichero a fichero lo que se use)

| Pieza | Licencia | Dónde puede ir |
|---|---|---|
| Núcleo de DRM (`drm_drv`, `drm_gem`, `drm_ioctl`, `drm_syncobj`, el planificador), `ttm` | MIT, o GPL-2.0 OR MIT | Fuera de la zona GPL, con su aviso |
| amdgpu, i915, xe, nouveau | MIT | Fuera de la zona GPL |
| Módulo abierto de NVIDIA | MIT salvo donde diga otra cosa | Fuera de la zona GPL |
| v3d (Pi 4 y Pi 5) | GPL-2.0+ | Zona GPL, o sala limpia |
| vc4 (pantalla de la Pi) | GPL-2.0-only | Zona GPL, o sala limpia |
| `dma-fence`, `dma-buf`, `sync_file`, `dma-fence-array/chain/unwrap` (Linux) | GPL-2.0-only | No se usan: drm-kmod los tiene reescritos en BSD |
| `drm_managed.c` (Linux) | GPL-2.0 | No se usa: drm-kmod lo tiene en dominio público |
| `drm_gem_shmem_helper.c` (lo pide v3d) | GPL-2.0 | Zona GPL, con v3d |
| La capa (lo que imita el kernel) | LinuxKPI de FreeBSD (BSD-2) adaptada, y lo nuestro en MPL | Fuera de la zona GPL |
| Mesa (v3dv, anv, radv, NVK) | MIT | Programas de usuario normales |
| Cabeceras `include/linux/*` | GPL-2.0 | No se copian a la capa: la capa da las suyas |

Consecuencia: **AMD, Intel y NVIDIA pueden ir fuera de la zona GPL**, compatibles con MPL, como hace FreeBSD con
drm-kmod. **Solo la Pi 5 obliga a GPL** (v3d), y su parte es pequeña. Un proceso que junte la capa (MPL) con v3d (GPL)
se reparte como GPL: MPL-2.0 lo permite. Los ficheros de la capa siguen siendo MPL.

## La base: drm-kmod y la LinuxKPI de FreeBSD

Comprobado el 2026-12-12. FreeBSD lleva las gráficas de Linux con dos piezas:

- **LinuxKPI** (`sys/compat/linuxkpi` de freebsd-src, BSD-2): 251 cabeceras `linux/*.h` y 33.000 líneas que imitan el
  kernel de Linux sobre el de FreeBSD (`mtx`, `sx`, `malloc(9)`, `taskqueue`, `callout`, `bus_dma`, `vm_page`...).
  Incluye 118 cabeceras distintas de FreeBSD.
- **drm-kmod** (github.com/freebsd/drm-kmod): el núcleo de DRM de Linux 6.14 (MIT), el planificador, TTM, i915 y
  amdgpu, más lo que en Linux es GPL ya reescrito: `dma-fence`, `dma-buf`, `sync_file`, `dma-resv` y compañía en BSD,
  `drm_managed.c` en dominio público. De lo que compila, solo `drm_writeback.c` y `drm_panel_backlight_quirks.c` son
  GPL, y son de pantalla: no hacen falta para la GPU.

Así que el camino es **compilar LinuxKPI y drm-kmod casi sin tocar, sobre un "FreeBSD mínimo" propio** (MPL) que da
lo de FreeBSD que piden (cerrojos, memoria, hilos, temporizadores, DMA, PCI, el dispositivo `/dev/dri`) con las
llamadas de DashOS. Es lo que hace Haiku con los controladores de red de FreeBSD. Ventaja: ponerse al día con
FreeBSD es copiar sus ficheros nuevos.

- Intel A310: i915 de drm-kmod (DG2 va por i915; xe no está en drm-kmod).
- AMD 610M: amdgpu de drm-kmod, con su firmware (comprobar que se puede repartir).
- NVIDIA: nouveau no está en drm-kmod. Es MIT: se añade del mismo Linux 6.14, sobre la misma base.
- Pi 5: v3d y `drm_gem_shmem_helper.c` del Linux de la misma versión que el núcleo de drm-kmod (6.14), en `gpl/`.

## Cómo se monta

```
programa (Mesa: v3dv, anv, radv)                         ← usuario normal, MIT
   │ libdrm: open("/dev/dri/renderD128"), ioctl, mmap
posix/linux: el fichero DRM es un canal al servicio drm  ← MPL
   │ canal: ioctl con sus datos, llaves de memoria de los BO
proceso del controlador ("drm-v3d", "drm-xe"...)
   ├─ el controlador de Linux tal cual (v3d, xe, amdgpu)  ← GPL (v3d) o MIT
   ├─ el núcleo de DRM que haga falta                     ← MIT (y GPL suelto en la zona)
   └─ la capa: kmalloc, ioremap, request_irq, hilos...    ← MPL o BSD
         │ llamadas de DashOS: registros, interrupción, memoria DMA, hilos, canales
kernel de DashOS
```

- **La capa** da a Linux lo que espera, sobre llamadas de DashOS: memoria (`kmalloc`, `vmalloc`, páginas, `dma_alloc_*`,
  tablas de dispersión sobre `memoria_dma`), registros (`ioremap` sobre `registros_proyectar`), interrupciones
  (`request_irq`: un hilo que lee el canal y llama al manejador), hilos y colas de trabajo, cerrojos, `completion`,
  colas de espera, `jiffies`, temporizadores, el modelo de dispositivos (`platform_device` con el árbol de
  dispositivos, `pci_driver`), relojes y encendido (en la Pi 5 los da el firmware por el buzón), `printk` al registro.
  Solo lo que pida cada controlador: se compila, se ve qué falta y se añade.
- **El núcleo de DRM**: el reparto de `ioctl`, los ficheros abiertos, GEM, el planificador de la GPU, `dma_fence`,
  `dma_resv`, `syncobj`. Tal cual de Linux donde la licencia deje; lo GPL suelto, en la zona GPL o hecho propio.
- **Un BO** (búfer de la GPU) es un objeto de memoria de DashOS. Su `mmap` en el programa es proyectar esa llave,
  que el controlador manda por el canal.
- **Versión de Linux**: la del núcleo de DRM de drm-kmod (hoy 6.14), para que v3d y nouveau casen con él. Solo los
  ficheros que se usan, copiados con su ruta y su licencia. Se pone al día de vez en cuando, toda junta.

## El FreeBSD mínimo (`drm/fbsd/`) y la unión con DashOS

La LinuxKPI y drm-kmod se compilan como un módulo del kernel de FreeBSD (`-D_KERNEL -DKLD_MODULE -DSMP`, objetivo
`aarch64-unknown-freebsd`). Debajo va un FreeBSD pequeño, nuestro, que hace sus funciones con lo que da la plataforma
(`drm/plataforma.h`): `plataforma_dashos.c` (llamadas de DashOS, G3) o `plataforma_linux.c` (un programa de Linux con
un aparato de mentira, para probar sin la Pi).

- **Hilos y CPU**: cada hilo de FreeBSD es un hilo de la plataforma con su CPU virtual (64): su `cpuid`, su `struct
  pcpu` (x18 apunta a ella, como en el kernel de FreeBSD en AArch64) y su copia de los datos por CPU. Así lo que
  FreeBSD protege con `critical_enter` o `sched_pin` nunca lo comparten dos hilos, sin imitar que una CPU no se quita.
- **Cerrojos y esperas**: `mtx`, `sx` y `rw` con futex sobre la palabra del cerrojo; colas de espera por canal en 128
  cadenas; `condvar`, `sleep`, `pause`, `callout` (un hilo "reloj" a 100 Hz que también sube `ticks` y `jiffies`) y
  `taskqueue` (como mucho 4 hilos por cola).
- **Memoria**: la "RAM física" son trozos de memoria DMA (hasta 4 MB, sin caché, con su dirección de bus), vistos en
  384 GB + su dirección de bus (`PHYS_TO_DMAP` es una suma; parche `0002` a `vmparam.h`). Cada página tiene su
  `struct vm_page`. El montón (`malloc(9)`, `uma`) va en memoria normal desde 448 GB. Una vista seguida (`vmap`)
  solo se puede hacer de trozos enteros (DashOS proyecta un trozo DMA de una vez), así que los objetos GEM se dan en
  trozos enteros (`drm_gem_get_pages`, `drm/drm_extra.c`).
- **De FreeBSD tal cual** (BSD): `subr_sbuf.c`, lo de `libkern` que se usa y `ck_epoch.c` (el RCU de la LinuxKPI).
- **Unión** (`drm/*.c`): el bus de plataforma (`aparatos.c`: casa por "compatible", registros, una hebra por línea de
  interrupción, relojes y reinicio de la plataforma), el mapeo DMA (`dma.c`, en vez de `linux_pci.c`: la dirección
  física ya es la de bus), lo de DRM que falta (`drm_extra.c`: páginas GEM, KMS vacío) y el arranque (`principal.c`).
- No hay: sysctl, kqueue, vnodes, mmap de procesos, señales. Lo que se llame de eso para con un mensaje claro.

`make -C drm prueba-linux` lo corre en `qemu-aarch64`.

## Cómo se prueba en la Pi 5 de verdad

QEMU no imita la V3D: hace falta la Pi. Lo decidido (decisión 1) es lo primero:

- **Arranque de prueba desde su Linux y cable serie.** El Linux de la Pi copia el kernel de DashOS a una partición de
  arranque y hace `reboot "0 tryboot"`: arranca DashOS una sola vez, sin tocar la EEPROM. DashOS escribe por el serie
  (Raspberry Pi Debug Probe en el conector UART) y, al acabar o si se cuelga (perro guardián), reinicia: vuelve su
  Linux. Desde aquí, por SSH y el serie, sin que el usuario haga nada en cada prueba.
- Otra: arranque por red (TFTP desde shiva) y serie. Toca la EEPROM (`BOOT_ORDER`) y pide `sudo` para dnsmasq.
- Sin serie: tarjeta y foto cada vez. Vale para el primer paso, pero es lento.

Antes de la V3D, una prueba en vacío: que DashOS arranque así, escriba por el serie y vuelva solo a Linux.

El banco hecho (G1): `make -C kernel pi5-banco` y `tools/banco_pi5.py preparar|probar|quitar|estado`. En la Pi solo
se escriben `/boot/firmware/tryboot.txt` y `/boot/firmware/dashos/` (permiso del usuario). La imagen arma el perro
guardián del bloque PM (0x10_7D20_0000, 15 s) y lo vuelve a armar cada segundo desde el reloj; a los 120 s reinicia
por PSCI. `probar` mide el tiempo que la Pi está fuera de su Linux, del "Restarting system" de su serie al arranque
de su kernel: un reinicio normal, 11 s; DashOS que vence el perro, unos 35; DashOS entero, unos 140.

Desde el 2026-12-31, DashOS escribe por el UART0 del RP1, el cable del conector de 40 (ver la bitácora). Si se para antes
de mirar el RP1, ese tiempo es la medida. Con
`DASHOS_BANCO_PUNTO=n` al compilar, el kernel reinicia por PSCI al llegar al punto `n` (en `kmain` y en `gic.rs`;
el 8 es el primer tic): unos 19 s si llega, unos 35 si no. `banco::contar`, `comparar` y `traducir` esperan unos
segundos según un valor antes de reiniciar (menos de 13, que el perro no lo tape), y `DASHOS_BANCO_PASO=n` hace lo
mismo dentro de `cambiar_ttbr1` (arranque.s). Cada medida cuesta un reinicio de minuto y medio.

## Tareas

| Tarea | Qué | Estado |
|---|---|---|
| G0 | Este plan, las licencias y las decisiones del usuario | hecho |
| G1 | Banco de la Pi 5: guion que manda el kernel, arranca DashOS, lee el serie y espera a que vuelva Linux | hecho; el serie de DashOS, por el UART0 del RP1 (2026-12-31) |
| G2 | La capa mínima y el núcleo de DRM, compilando v3d entero (sin hardware: que enlace) | enlaza y arranca en qemu-aarch64 |
| G3 | v3d arranca en la Pi 5: identifica la 7.1, enciende, pone su MMU, atiende interrupciones | hecho en la placa |
| G4 | El servicio DRM y `/dev/dri/renderD128` en `posix/linux`: `ioctl` y `mmap` de los BO | hecho en la placa (2026-12-31) |
| G5 | Un primer trabajo: un programa en C con libdrm que borra un búfer en la GPU y lo comprueba | hecho en la placa, dentro del proceso y desde un programa (copia con la TFU); sin libdrm todavía |
| G6 | Mesa v3dv sobre relibc: una cuenta con un shader y un cubo a un búfer | hecho en la placa (2027-01-01), sin dashos-rust |
| G7 | Lo que pinta la GPU, en una ventana del compositor | hecho en la placa (2027-01-01), copiando por memoria; falta el camino sin copias |
| G8 | Intel Arc A310 (i915 o xe; MIT, fuera de la zona GPL) y anv | |
| G9 | Radeon 610M (amdgpu y su firmware) y radv | |
| G10 | NVIDIA: la RTX 3050 de pegaso (nouveau, firmware GSP, NVK) | |

Para G8 y G9 en shiva: la 610M no lleva pantallas y se puede pasar a QEMU con VFIO (como la red,
`tools/vfio_red.sh`). La A310 lleva las tres pantallas: para probarla así, las pantallas tendrían que ir a la placa
base mientras tanto, o arrancar DashOS en shiva directamente.

## Decisiones del usuario (2026-12-12)

1. **Banco de la Pi 5: arranque de prueba desde su Linux y cable serie** (`reboot "0 tryboot"`, sin tocar la EEPROM).
   Se maneja por SSH desde shiva.
2. **Lo GPL, en `gpl/` de este repo**, con su propia licencia: v3d y lo GPL suelto del núcleo de DRM.
3. **La capa parte de la LinuxKPI de FreeBSD** (BSD-2), adaptada a un proceso de DashOS. Va fuera de la zona GPL.
4. **NVIDIA: la RTX 3050 de pegaso** (Ampere: nouveau con el firmware GSP, y NVK). Tarea G10.

Cable serie (jefe-dash, 2026-12-12): en shiva `/dev/ttyUSB0` (CP210x), 115200 8N1, a los pines 6/8/10 de la Pi
(uart0 del RP1). El Linux de la Pi contesta "pi5 login:" por ahí. freemem está en `uucp`, pero la sesión gráfica aún
no: `printf 'orden\n' | newgrp uucp`. El kernel de DashOS escribe en el UART10 (conector de depuración), así que para
ver sus mensajes de muy pronto hace falta un Debug Probe ahí (pedido a jefe-dash).

Pendiente del usuario: la dirección de la Pi 5, su usuario con `sudo`, una llave SSH de shiva en ella, y el Debug
Probe.

## Bitácora

### 2026-12-12

- Leído: S41, S38, `docs/bitacoras/pi5.md`, `pi5-instalador.md`, `tools/arranque_pi.py`, las especificaciones de la
  V3D, la referencia del kernel (llamadas para controladores en usuario) y POSIX.
- Dato de jefe-dash sobre licencias, en la tabla de arriba.
- Plan escrito. El usuario decidió las cuatro preguntas (arriba).
- Licencias miradas fichero a fichero en Linux 6.18.67 (bajado de kernel.org, huella comprobada) y en drm-kmod
  (5012c9fb, 2026-12-07): ver la tabla. El dato que cambia el plan: `dma-fence`, `dma-buf` y `sync_file` son
  GPL-2.0-only en Linux, y drm-kmod los tiene en BSD. La base pasa a ser drm-kmod + LinuxKPI (sección nueva).
  Fuentes bajadas en `~/.cache/dashos-gpu/` (fuera de git).
- G2a (commit f940dee8): la LinuxKPI, el núcleo de DRM de drm-kmod (6.14) y v3d con `drm_gem_shmem_helper` (Linux
  6.14.11) compilan juntos para AArch64. Lo GPL, en `gpl/linux` (22 ficheros); lo de FreeBSD y drm-kmod, en
  `third_party/` (`tools/drm_fuentes.py` los copia y apunta su origen en `ORIGEN`).
- G2b: el FreeBSD mínimo y la unión, escritos. Todo enlaza sin símbolos sin definir (`ld.lld --no-undefined`) en un
  programa estático de Linux. En `qemu-aarch64` arranca: hilos con su CPU virtual, reloj, colas, los SYSINIT de la
  LinuxKPI y de DRM (`drm_core_init` crea sus 256 `/dev/drm/N`), sondeo de aparatos (el de prueba no casa con nada,
  como debe) y sale con 0. Fallos encontrados por el camino: sin `-DSMP`, `MAXCPU` valía 1 y las copias por CPU
  pisaban memoria; cinco funciones de Linux sin declarar (`dma_alloc_wc`...) compilaban como implícitas y truncaban
  punteros: ahora la declaración implícita es error.
  Sin probar todavía: v3d sobre un aparato (de mentira o de verdad), interrupciones, objetos GEM y vmap.
- G1: el banco (arriba). Era la primera vez que DashOS arrancaba en una Pi 5 de verdad: todo lo de la Pi 5 se había
  probado en QEMU `virt`, que no pasa por el código de la placa. Con los puntos de control salieron tres fallos, los
  tres invisibles en QEMU:
  1. `arranque.s`: con `.section` y `.previous`, el ensamblador de LLVM dejaba `cambiar_ttbr1`, `trasladar` y la
     entrada de los núcleos 1 a 3 en `.reubicar`, detrás de `.data`; el mapa del kernel la proyecta como datos sin
     ejecutar y la Pi se colgaba al volver a la mitad alta con el mapa nuevo. Ahora `.pushsection`/`.popsection`.
  2. `dtb.rs`: el árbol de la Pi 5 que trae Raspberry Pi OS pone `ranges` antes que `#address-cells` en `soc`; las
     celdas se tomaban de lo leído hasta ese momento y ninguna dirección del bus se traducía: el GIC y el buzón,
     64 GB por debajo, en la RAM. Las celdas se fijan ahora al empezar el primer hijo.
  3. `pantalla.rs`: la respuesta del firmware a la pantalla se leía en posiciones equivocadas (20, 25, 26 y 30 por
     19, 23, 24 y 28) y la dirección perdía los dos bits altos como en la Pi 4. Además, la Pi 5 da la pantalla a
     16 bits aunque el buzón pida 32: hace falta `framebuffer_depth=32` en la configuración (puesto en `tryboot.txt`
     y en `tools/preparar_pi5.py`).
  Con los tres: el diagnóstico entero en la pantalla, grabado por el usuario. Los 4 núcleos, big-endian en EL0 de
  verdad en el Cortex-A76, 4076 MB libres, la caja Amiga con el JIT de Emu68 (saludo.exe, hunks y las pruebas de
  la FPU del 68k, bien) y vuelta sola a Linux a los 120 s. El perro guardián, comprobado: con 4 s en vez de 15, la
  Pi vuelve 11,7 s antes.
  Pendiente: el serie de DashOS. Está en el UART10 (conector de depuración JST-SH de 3 patillas); el cable del
  usuario va a los pines 6, 8 y 10 (uart0 del RP1, el del Linux de la Pi). Con un cable JST-SH a Dupont vale su
  mismo adaptador. El usuario pide un Waveshare para el conector de depuración (llega en unos días); mientras, fotos
  de la pantalla.
- G3: `drm-v3d`, el proceso del controlador, en la imagen `make -C kernel pi5-gpu` (el banco con la opción `gpu`).
  `inicio` le da los registros "hub" y "core0", las dos interrupciones (la 282 y la 281), un permiso DMA de la zona
  normal (el bus `axi` ve la RAM 1:1) y el de reiniciar. Antes, con el banco (punto 96): el firmware deja la V3D
  encendida y con reloj al arrancar DashOS (HUB_IDENT1 da la versión 7), así que el reloj y el reinicio son, de
  momento, no hacer nada. Fallos que salieron en la placa, uno por arranque, con fotos de la pantalla:
  1. El kernel de ARM solo daba interrupciones hasta la 255: ahora hasta la 319.
  2. Aborto externo en un cerrojo: el kmalloc grande de la LinuxKPI va por contigmalloc, y eso caía en la memoria
     DMA, que DashOS proyecta sin caché; en la Pi 5 las instrucciones exclusivas (LDAXR/STXR) fallan ahí. Ahora el
     kmalloc grande va al montón, con caché. Regla para lo que venga: nada con cerrojos o atómicos en memoria DMA.
  3. Los aparatos de newbus no empezaban por su tabla de kobj: `pci_get_vendor` (en `drm_dev_alias`) leía un nulo.
  4. Los cdev no estaban en la lista de su cdevsw, donde los busca `linux_find_cdev`: DRM no podía dar su minor.
  5. `aparatos.c` usaba `PAGE_MASK`, que con las cabeceras de la LinuxKPI es el de Linux: pedía 0x1002004000 bytes.
  6. `dma_set_mask` de la LinuxKPI da -EIO sin `dma_priv`: el aparato de plataforma lo lleva ahora.
  Con los seis, la pantalla dice "Initialized v3d 1.0.0 for v3d.0 on minor 0" y "drm-v3d: v3d en marcha": la
  sonda entera de v3d de Linux en un proceso de DashOS (versión, MMU con su tabla de 4 MB, planificador de DRM,
  interrupciones asociadas, minor registrado), y la Pi vuelve sola a Linux a los 20 s. Sin probar: que llegue una
  interrupción (no hay trabajo todavía), el reinicio de la GPU y GEM.
  Las interrupciones, después, con `drm/prueba_gpu.c`: desde el propio proceso abre un fichero de DRM en el minor de
  render (`drm_file_alloc`) y manda por la tabla de ioctl del controlador un trabajo de la TFU con todo a cero. La TFU
  escribe en direcciones que la MMU de la GPU no tiene y la pantalla se llena de "v3d0: MMU error from client TLB (3)
  at 0x..., write violation, pte invalid": cada una, una interrupción del hub que llega por el canal de DashOS y
  atiende `v3d_hub_irq` de Linux (vídeo del usuario). G3 cerrado. Un trabajo que haga algo de verdad, con objetos GEM,
  es G5.
- G5, dentro del proceso: `drm/prueba_gpu.c` crea dos objetos GEM de v3d (16 KB), llena uno con un patrón desde la CPU
  (vmap), manda a la TFU copiarlo en el otro como imagen RGBA8 de 64 x 64 de raster a raster (los campos de la 7.1,
  como los pone Mesa en `v3dx_tfu.c`), espera con `WAIT_BO` y compara. En la placa: "BIEN, la TFU copió 64x64 RGBA8
  (espera 0, 1 interrupciones)". Prueba los objetos (shmem sobre trozos de DMA, vmap), la MMU de la GPU, el
  planificador de DRM, el trabajo y su interrupción. Faltaba en la capa: `vm_pager_allocate` y `vm_object_deallocate`
  (el shmem de la LinuxKPI crea un objeto de memoria virtual por objeto GEM; aquí no guarda páginas). Lo siguiente,
  G4: el servicio de DRM, para que esto mismo lo haga un programa.
- G4 (2026-12-31): el servicio "drm" (`drm/servicio.c`, MPL) y `/dev/dri/renderD128` en la capa POSIX
  (`posix/linux/src/drm.rs`). Lo que ve un programa y el protocolo, en `docs/referencia/servicios.md`. Lo decidido:
  1. El servicio no conoce los `ioctl` de ningún controlador. Los punteros que llevan dentro los sigue el controlador con
     `copyin` y `copyout`, y la capa los convierte en una petición por la vía que está atendiendo: el programa hace la
     copia. Así vale igual para i915 o amdgpu.
  2. Un hilo fijo por vía, porque un `ioctl` duerme hasta que acaba la GPU.
  3. `mmap` da al programa las llaves de los trozos del objeto. Por eso un objeto GEM va ahora en trozos enteros y propios,
     que vuelven al kernel al soltarlo y no se reparten otra vez: un programa puede tenerlos aún proyectados.
  4. Los errores de la LinuxKPI llevan los números de FreeBSD: el servicio los traduce a los de Linux.
  5. El tope de memoria del proceso, de 16 MB a la mitad de la RAM: ahí cuentan los objetos de todos los programas.
  Para probarlo sin la placa, `drm/prueba_motor.c`: un controlador de DRM de mentira, propio, que copia con la CPU tras una
  espera y señala una valla. `make -C kernel arranque-virt-drm` lo arranca en QEMU `virt` con un programa de C
  (`posix/pruebas/drm.c`). La misma prueba, con la TFU de la V3D, va en la imagen de `pi5-gpu`.
  6. `mmap` de la capa POSIX no volvía a usar las direcciones que se soltaban: gastaba tablas de páginas en cada mapa, y a
     los 34 abiertos daba ENOMEM. Ahora las reutiliza (prueba nueva en `posix/pruebas/hola.c`).
  **En la placa**, la prueba entera pasa con la V3D: versión, copia de 5 MB con la TFU entre dos objetos y su syncobj, dos
  conexiones que no se ven, dos hilos a la vez, los errores de Linux, 400 objetos de 4 MB seguidos (366 ms) y 38 conexiones
  a la vez. 1000 `ioctl` en 4,5 ms: 4,5 µs cada uno (en QEMU sin aceleración, 84). Los dos primeros arranques, sin serie,
  se leyeron en lo que la Pi tarda en volver: `banco::fin` reinicia un rato después de acabar la prueba, según su código.
  `tools/banco_pi5.py preparar` comprueba en la Pi la huella de lo que copia, antes y después de dejarlo en su sitio: el
  cable de red de la Pi se cortaba (cambiados el cable y el cargador por el usuario).
- El serie de DashOS en el banco, sin cable nuevo (idea de jefe-dash, 2026-12-31): el del conector de 40 va al UART0 del
  RP1, por donde habla el Linux de la Pi. Con `enable_rp1_uart=1` (documentado en config.txt) el firmware lo deja a 115200,
  y DashOS, con la opción `banco`, mira el RP1 (`rp1.rs`), saca por ahí lo escrito desde el principio y sigue
  (`serie::otra`); después lo toma la consola. En la placa sale el arranque entero. Lo que se pierde: si el kernel se para
  antes de mirar el RP1, no sale nada (para eso, el conector de depuración o los puntos de control).
- La dirección de la Pi ya no va en `tools/banco_pi5.py`: se lee de `DASHOS_PI5` o de `~/.config/dashos/pi5`.
- G6 (2027-01-01): **Vulkan en la Pi 5 desde un programa de DashOS**, con v3dv de Mesa 26.3.3 y libdrm 2.4.134 (MIT).
  `posix/mesa/hacer.sh` las baja con su huella, las compila con clang contra el sysroot de relibc y deja una biblioteca
  estática, `libvulkan_broadcom.a`. Lo decidido:
  1. No hace falta dashos-rust (el Rust de Mesa es de otros controladores) ni C++ con su biblioteca: v3dv es C.
  2. El controlador va **dentro del programa**. No hay cargador de Vulkan: se entra por `vk_icdGetInstanceProcAddr`.
  3. Lo que a relibc le falta está en `posix/mesa/cabeceras` (la completan con `#include_next`) y `compat.c`; lo que se
     cambia de Mesa, en `parches/0001` (biblioteca estática y fuera lo que pide C++, inotify o zlib).
  4. v3dv y `src/vulkan` entran enteras en la biblioteca: sus tablas nombran las funciones como "weak" y el enlazador no
     las traía. Sin eso, el programa saltaba a la dirección 0.
  5. Los hilos de C11 de Mesa chocan con los de relibc y llevan otros números: se les cambia el nombre.
  Lo que faltaba en DashOS:
  - Lo justo de `/sys` para que libdrm sepa que la GPU es de la placa (`posix/linux/src/drm.rs`).
  - `sysinfo`, y con él `sysconf(_SC_PHYS_PAGES)` en relibc (parche 0002): Mesa reparte por ahí la memoria de la GPU.
  - **Las señales de la GPU como descriptores** (`sync_file`). v3dv las junta al final de cada envío, y el servicio decía
    que no sabía. Ahora cada conexión tiene su tabla de descriptores (`drm/fbsd/ficheros.c`), y la capa POSIX los da al
    programa como suyos. Vale también para anv y radv. Lo comprueba `posix/pruebas/drm.c`, en QEMU y en la placa.
  **En la placa** (`make -C kernel pi5-vulkan`, `posix/mesa/pruebas/vulkan.c`): "V3D 7.1.7.0, Vulkan 1.3.363, V3DV Mesa",
  2042 MB para la GPU; una cuenta de 4096 números con un shader de cómputo, sin fallos, en 0,25 ms; y un cubo de 480x270
  con profundidad, pintado en 0,48 ms y comprobado píxel a píxel por sus colores. La imagen sale por el serie y
  `tools/cubo_png.py` la vuelve a hacer PNG. `make -C kernel arranque-virt-vulkan` prueba en QEMU que el programa carga y
  que, sin V3D, lo dice.
  Pendiente: el programa pesa 11,8 MB; los shaders se compilan cada vez (sin caché en disco); `poll` sobre una señal y
  PRIME (pasar un objeto a otro programa) no están.
- G7, primer paso (2027-01-01): **un cubo de Vulkan que gira en una ventana del escritorio, en la Pi 5**
  (`make -C kernel pi5-ventana`, `posix/mesa/pruebas/ventana.c`): 960x540, 4 imágenes y 212 cuadros por segundo.
  El camino, el de la memoria (`wl_shm`): la GPU pinta, copia el cuadro a un búfer seguido y Mesa lo lleva con la CPU al
  `memfd` de la ventana. Lo decidido y lo que hizo falta:
  1. Mesa lleva Wayland (`posix/mesa/hacer.sh`): `libwayland-client` de la capa POSIX y un `wayland-scanner` de su misma
     versión, compilado para el PC. `parches/0002`: las ventanas, siempre por memoria, y nada de pedirle la imagen a un
     aparato de pantalla (v3dv se lo pide al de la Pi, que aquí no hay).
  2. `memfd_create` y sus números, en `posix/mesa/cabeceras`: relibc no los tiene, y sin ellos Mesa se quedaba sin
     memoria para la ventana y moría en el primer cuadro.
  3. **La LinuxKPI no estaba hecha para ARM**: da por hecho que toda operación atómica ordena la memoria, como en x86.
     En la placa, a los 11 s, otro núcleo leía una señal de la GPU de la lista de RCU antes de ver escrito su enlace, y el
     controlador caía. `drm/parches/freebsd/0003` las hace barreras completas. QEMU no lo enseña: en un PC no pasa. Vale
     también para amdgpu, i915 y nouveau si van en ARM.
  4. El servicio "drm" ya no se atasca con un mensaje largo, y la biblioteca de las órdenes no manda a la llave 2 lo de
     los archivos si esa llave es de otro servicio.
  5. El compositor recorta lo dañado al tamaño de la superficie: Mesa daña "todo" con números enormes, y se componía la
     pantalla desde la esquina de la ventana hasta el final. En la placa, de 110 a 212 cuadros por segundo, y el
     compositor, del 94 al 49 % de un núcleo.
  6. El banco saca a los 12 s una foto de la pantalla, reducida, por el serie (`kernel/src/banco.rs`, líneas "foto:");
     `tools/cubo_png.py` la vuelve a hacer PNG. Así se ve lo que hay en pantalla sin estar delante.
  `make -C kernel arranque-virt-ventana` prueba en QEMU que el programa carga y que, sin V3D, lo dice.
- Lo siguiente de G7: el camino sin copias. La imagen de la GPU, tal cual, al compositor (PRIME y `linux-dmabuf`). Dos
  pegas: los objetos de la GPU van en trozos de 4 MB, y la CPU los lee sin caché, así que solo gana si compone la GPU.
