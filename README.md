# DashOS

[English](README.en.md)

DashOS es un sistema operativo nuevo para placas ARM (la Raspberry Pi primero) y para PC x86-64, y más adelante para
máquinas PowerPC. Es moderno por dentro y Amiga por fuera: kernel propio en Rust, memoria protegida y todos los núcleos
de la CPU, con la organización, las ideas y los programas de AmigaOS.

Los programas 68k de AmigaOS 3.x se ejecutan sin emular un Amiga entero. Un JIT (un traductor que convierte el código
68k en código ARM o x86-64 mientras se ejecuta) corre su código, y sus llamadas al sistema van a bibliotecas nativas. Es la
idea de Petunia en AmigaOS 4 y de Trance en MorphOS. Además, DashOS imitará los chips del Amiga para que también
funcionen los juegos y demos que los tocan directamente.

El proyecto está en desarrollo, y ya funciona en una máquina real: en una **Raspberry Pi 5** arranca hasta el
escritorio, con teclado y ratón, y abre programas de Amiga. En QEMU va además la caja Linux, en ARM y en x86-64. La
primera versión es DashOS 0.1 "Hangar" (`CHANGELOG.md`). Abajo está el detalle de lo hecho y lo que falta.

![Escritorio de DashOS con Firefox, el Shell y HippoPlayer a la vez](docs/capturas/portada/escritorio.png)

Tres mundos en un escritorio: Firefox en la caja Linux, el Shell nativo de DashOS y HippoPlayer, un programa de Amiga,
tocando un módulo. Capturas de DashOS en x86-64, en QEMU, del 2026-12-26.

<table>
<tr>
<td width="50%"><img src="docs/capturas/portada/lanzador.png" alt="El lanzador junta los programas de Amiga, los de Linux y los nativos"><br>El lanzador junta los programas de Amiga, los de Linux y los nativos</td>
<td width="50%"><img src="docs/capturas/portada/claro.png" alt="El explorador y los Ajustes, en claro: los colores salen del fondo de escritorio"><br>El explorador y los Ajustes, en claro: los colores salen del fondo de escritorio</td>
</tr>
<tr>
<td width="50%"><img src="docs/capturas/portada/forja.png" alt="Forja, el entorno de Dash: un programa de Amiga con los colores del sistema"><br>Forja, el entorno de Dash: un programa de Amiga con los colores del sistema</td>
<td width="50%"><img src="docs/capturas/portada/protracker.png" alt="ProTracker 4.1, el clásico de la música en el Amiga"><br>ProTracker 4.1, el clásico de la música en el Amiga</td>
</tr>
</table>

## Por qué

El hardware original del Amiga se estropea cada vez más y no hay repuestos. Las placas aceleradoras como PiStorm
alargan su vida, pero dependen de una placa base original: dentro de veinte años no tendrán sentido. Los emuladores
como UAE imitan la máquina entera y dejan al Amiga dentro de una ventana de otro sistema.

DashOS va por otro camino: un sistema completo, en hardware que se puede comprar hoy, donde los programas Amiga son
ciudadanos de primera y conviven con programas nativos nuevos.

## Para quién

- Quien tiene programas, juegos o costumbres de Amiga y quiere seguir usándolos en una máquina actual.
- Quien programa para Amiga: el mismo programa en [Dash](https://github.com/FreeMEM/dash) compila para AmigaOS 3.x
  (68k) y para DashOS (ARM y x86-64).
- Quien quiere un sistema pequeño, que se entienda entero y que responda siempre.

## Lo que tendrá

Esta lista es el sistema entero, como está decidido en los diseños (`docs/diseño/`). Una parte ya está hecha y otra
no: el estado real está en la sección siguiente.

**Programas Amiga**

- Caja Amiga: un proceso donde viven los programas 68k y sus bibliotecas, compartiendo memoria como en un Amiga.
  Si un programa falla, cae la caja, no el sistema.
- `Forbid()` solo para la caja: no para el resto del sistema. Prioridades estrictas de exec dentro.
- Cualquier tarea 68k se puede matar: exec apunta el dueño de cada recurso.
- Enforcer integrado, siempre activo, con los avisos a un registro.
- Las ventanas de los programas Amiga son ventanas del escritorio de DashOS.
- Bibliotecas nativas de exec, dos, graphics, intuition, gadtools... Mientras falten, se usan las de la ROM de
  Kickstart del usuario.
- MUI y ReAction de 68k funcionando dentro de la caja.
- Chips propios (Paula, Blitter, Copper, Denise, Agnus, CIA) para juegos y demos que tocan el hardware, con la CPU en
  el JIT y exactitud a nivel de línea de pantalla. Velocidad de A500 o A1200 a elegir. Con el Kickstart del usuario.
- Caja PowerPC: programas de WarpOS y PowerUP, después MorphOS, y AmigaOS 4 al final.
- La caja Amiga también fuera de DashOS: como programa de Linux (el "WINE de AmigaOS", ya empezado) y, nos gustaría,
  de AROS.
- `bsdsocket.library` nativa (red en la caja) y, más adelante, `amissl.library` nativa.

**Organización a lo Amiga**

- Volúmenes, cajones, asignaciones (`C:`, `S:`, `LIBS:`, `DEVS:`, `FONTS:`, `LOCALE:`, `ENV:`, `ENVARC:`), Prefs,
  `DEVS:Monitors`, catálogos de idioma, iconos y Workbench.
- Asignaciones por proceso y en capas (usuario, paquetes y sistema). `SYS:` de solo lectura.
- Nombres de fichero que no distinguen mayúsculas, como en el Amiga, guardando cómo se escribieron. Los programas de
  Linux tienen sus carpetas que sí las distinguen.
- Atributos del Amiga en los ficheros: comentario y bits de protección.

**Escritorio**

- Un compositor oficial de confianza, y escritorios de cualquiera encima, sin privilegios: algo parecido a lo que
  hacen Noctalia o DMS sobre Niri en Linux, pero con permisos por programa.
- Ventanas en mosaico y flotantes a la vez: arrastrar una ventana la saca del mosaico o la devuelve.
- Escritorios virtuales como las "pantallas" del Amiga, que se arrastran.
- Menús del programa en la barra, con el botón derecho.
- Aspecto Material 3 con los colores sacados del fondo de pantalla, y un tema "Amiga clásico".
- El escritorio oficial: marco con esquinas redondeadas, barra en cuatro estilos, lanzador con categorías, ajustes
  rápidos, centro de control (música con carátula, calendario, avisos, portapapeles con imágenes), grabación de
  pantalla, selector de fondo y animaciones con desenfoque.
- Personalización completa: barra editable, fondos de vídeo, temas como paquetes, módulos de terceros en Dash.
  Prefs con Usar, Guardar y Cancelar.
- Commodities y ARexx. La pantalla de bloqueo la dibuja el compositor, no el escritorio.

**Un sistema moderno**

- Micronúcleo con capacidades (llaves): un programa nuevo no puede hacer nada salvo lo que le dan.
- Usuarios, grupos y permisos como en Linux, sin superusuario: los administradores confirman cada acción.
- Permisos por aplicación, preguntados en el primer uso.
- Matar un programa siempre funciona.
- Planificador con plazos para el escritorio, la entrada y el sonido.
- Sin intercambio a disco: memoria comprimida.
- Sistema de archivos con copia al escribir, sumas de comprobación, instantáneas automáticas y cajón de cada usuario
  cifrado con su contraseña.
- Sistema base como imagen firmada y actualizaciones A/B que vuelven solas atrás si fallan. Paquetes con la orden
  `Paq`.
- Programas de Linux en una caja con Arch Linux ARM en máquina virtual (DashOS 0.2), con sus ventanas en el
  escritorio.

**Programar**

- API nativa con los conceptos del Amiga, de 64 bits y sobre capacidades, con POSIX al lado.
- Motor de interfaz con el modelo de MUI, y las caras de ReAction y GadTools encima.
- Las aplicaciones y bibliotecas del sistema se escriben en Dash.

**Máquinas**

- Raspberry Pi 5, la primera en la que ha arrancado, y también la Pi 4 y la Pi 3.
- PC x86-64 (desde el 2026-11-14): sobremesas y portátiles, arrancando por UEFI desde un pendrive. El JIT 68k de x86
  es [RelevoJIT](https://github.com/FreeMEM/RelevoJIT), un proyecto aparte.
- Otros ordenadores ARM que arrancan por UEFI, con menos prioridad: placas, portátiles ARM y Macs con Apple Silicon.
- Candidatas: THEA500 Mini y THEA1200.
- Más adelante, las máquinas PowerPC de la comunidad Amiga: AmigaOne X5000, Mirari, Pegasos II y A1222. Hay un plan
  (`docs/diseño/S40-ppc-anfitrion.md`), pero no código: antes van ARM y x86-64. Es distinto de la caja PowerPC, que
  ejecutará programas PowerPC dentro de DashOS en ARM.

Metas medibles (`docs/diseño/S0-principios.md`), aún sin medir: de encender a escritorio en menos de 5 s en una Pi 4,
menos de 128 MB de memoria en reposo, y 60 cuadros por segundo moviendo ventanas con los cuatro núcleos al 100 %.

## Estado

La mayor parte se prueba en QEMU: `raspi4b` y `virt` en ARM, `q35` en PC. La primera máquina real es la Raspberry
Pi 5, desde el 2026-12-12 (`docs/PI5_PRIMER_ARRANQUE.md` y la bitácora `docs/bitacoras/pi5.md`). Para PC está
preparado el pendrive.

### En una Raspberry Pi 5 de verdad

- Arranca con los cuatro núcleos hasta la pantalla de entrada y el escritorio entero, con teclado y ratón por USB.
- La caja Amiga ejecuta programas 68k con el JIT, en big-endian de verdad. HippoPlayer y ProTracker se
  abren (con la rama `gpu-pi5`, aún sin fusionar).
- Falta: el sonido, la red (en curso), la gráfica acelerada (en curso), la caja Linux y guardar los cambios, porque
  hoy todo va en memoria. A veces parpadean las ventanas.

### Hecho en ARM (AArch64)

- **Kernel** en Rust, little-endian: excepciones, árbol de dispositivos y ACPI, memoria física, MMU, temporizador e
  interrupciones, todos los núcleos, hilos con planificador justo y clase de plazos, procesos aislados, llaves y
  canales, memoria compartida, memoria para DMA, crear, matar y esperar procesos, cupos de memoria por grupo. Procesos
  little-endian o big-endian, cada uno con su orden.
- **Seguridad del kernel**: cuatro fases de endurecimiento, cada una cerrada con una auditoría independiente
  (`docs/seguridad/`), y pruebas hostiles para cada fallo arreglado. Defensa contra el malware del Amiga y de Linux
  en las cajas (S28, S29).
- **Máquinas**: Raspberry Pi 4 y Pi 3 en QEMU; QEMU `virt` por UEFI (árbol de dispositivos o ACPI, GICv2 o GICv3,
  xHCI, NVMe, MSI-X); la Pi 5, en la placa, por el firmware de la Pi, con pantalla, teclado y ratón por el RP1.
- **Controladores fuera del kernel**, como procesos: serie, SD, USB, NVMe, red, sonido (virtio-sound), virtio-gpu.
  También dominios de controladores con Linux para lo que no tiene controlador propio (S35: red y USB prestados).
- **Escritorio**: compositor Wayland; kit de interfaz al estilo MUI con Material 3 y colores del fondo; un escritorio
  como DMS (barra configurable, dock, lanzador, centro de control, panel rápido, avisos, pantalla de bloqueo, monitor
  de procesos); fondos animados; iconos; menús en la ventana o en la barra; varios monitores; Workbench nativo,
  explorador de archivos, Shell nativo, Commodities y Exchange, y Trasfondo integrado.
- **Sistema**: DashFS (copia al escribir, atributos del Amiga, comprobar y reparar, instantáneas, volúmenes
  cifrados); cuentas de usuario con cambio rápido, permisos por aplicación y su registro; red; sonido con mezcla y
  plazos; idiomas y catálogos; asignaciones; ajustes en texto; Paq, el gestor de paquetes; el instalador y el pendrive
  en vivo; discos ADF y HDF de solo lectura.
- **Caja Amiga** (H4, H5): exec, dos, graphics, layers, intuition, gadtools y más, nativas en Rust, con el JIT de
  Emu68 (también en CPU sin big-endian: U7). Van MUI 5, ReAction y programas de verdad (en la caja de DashOS o en la
  de Linux): AMines, AmigaAMP, Directory Opus 5, ProTracker 4.1, HippoPlayer, Tachyon. Las ventanas son ventanas del
  escritorio.
- **Chips del Amiga** (S18): CIA, Blitter, Copper, Paula, Denise y sprites, para los programas que los tocan, y la
  máquina entera mínima con la ROM del usuario, elegida en Ajustes.
- **Caja Linux** (H9): Arch Linux ARM en máquina virtual, con sus ventanas (Firefox) en el escritorio de DashOS.
- **JIT PowerPC**, primera fase: enteros, cargas, FPU y saltos, comparados con `qemu-ppc` en un banco. Los arreglos
  se han mandado a Emu68.
- **Dash** compila programas para DashOS (AArch64) con sus funciones propias de procesos, canales, llaves y memoria,
  y ventanas del kit. Eso vive en el repositorio de Dash.
- **Diseño** de todo el sistema, con las decisiones tomadas: `docs/diseño/RESUMEN.md`.

### Hecho en PC (x86-64)

Desde el 2026-11-14 el PC también es plataforma (`docs/diseño/S30-x86.md`, bitácora en `docs/X86_LOOP.md`).

- **Kernel**: arranque por UEFI, GDT, IDT y tablas de páginas propias, ACPI, APIC local (x2APIC si lo hay), todos los
  núcleos, procesos en el anillo 3 con `syscall`. Las mismas llamadas y los mismos servicios que en ARM.
- **Aparatos**: PCIe con MSI y MSI-X, xHCI, NVMe, IOMMU (VT-d de Intel y AMD-Vi) y la red RTL8125B.
- **Pantalla**: el mismo escritorio que en ARM, en QEMU con KVM (`make -C kernel x86-uso`).
- **Caja Amiga** con [RelevoJIT](https://github.com/FreeMEM/RelevoJIT), el JIT 68k propio para x86 (intérprete y
  JIT), con los bytes del 68k dados la vuelta como en U7.
- **El pendrive en vivo** con el instalador, probado en un banco de discos (vacío, con Windows, con Debian), y un
  dominio Linux que encoge Windows para hacer sitio.

### En curso

- **La caja Amiga como programa de Linux** (abajo) y, más adelante, de AROS.
- **DashFS**: falta el cajón cifrado de cada usuario y el cuidado de la SD.

### Falta

- **Máquinas reales**: lo que falta en la Pi 5 (arriba), la Pi 4 (H6: arranque, red, HDMI, sonido, USB por PCIe) y un
  PC de verdad (X9), con los aparatos de cada PC (AHCI, sonido HDA, más tarjetas de red).
- **Lo que quedó de H8**: probarlo todo en máquinas reales (la imagen de `SYS:` firmada y su vuelta atrás ya están, con
  `paq upgrade`, desde DashOS 0.1).
- **La gráfica compartida en PC** (S34): un dominio con los controladores del fabricante para Intel, AMD y NVIDIA.
- **RelevoJIT como único motor**, también en ARM, cuando gane a Emu68 en programas reales.
- Después: GPU con Mesa, Wi-Fi y Bluetooth, y la caja PowerPC (S17, aplazada en x86).

El orden y el detalle, en `docs/diseño/S15-hoja-de-ruta.md` y en las bitácoras de `docs/`.

## Probar lo que hay

Hace falta:

- Rust nightly (con `rustup`, que lee los `rust-toolchain.toml`).
- El compilador cruzado `aarch64be` de [Bootlin](https://toolchains.bootlin.com/) 2026.08-1 en
  `~/.local/opt/toolchains/` (o la variable `BOOTLIN` apuntando a su `bin`). Ver `toolchains/LEEME.md`.
- `qemu-system-aarch64`, y EDK2 para AArch64 en `/usr/share/edk2/aarch64/QEMU_EFI.fd` (o la variable `EDK2`).
- Python 3.

```sh
make -C kernel prueba          # pruebas del kernel en QEMU raspi4b
make -C kernel arranque        # arranque normal en QEMU raspi4b, hasta "DashOS en marcha"
make -C kernel prueba-virt     # pruebas del kernel en QEMU virt, arrancando por UEFI
make -C kernel arranque-virt   # arranque por UEFI con pantalla, xHCI y NVMe
```

Los bancos del JIT necesitan Emu68 en `third_party/Emu68`, un submódulo (`git submodule update --init --recursive`;
cómo compilarlo, en `toolchains/LEEME.md` y `docs/PPC_LOOP.md`), y `qemu-aarch64_be`:

```sh
make -C jit-host run           # programa 68k en el JIT, en big-endian
make -C jit-host ORDEN=le run  # lo mismo con la CPU en little-endian (necesita qemu-aarch64)
```

En PC hacen falta además `qemu-system-x86_64` y OVMF (EDK2 para x86-64, en `/usr/share/edk2/x64/` o la variable
`OVMF`); con `/dev/kvm`, va con KVM:

```sh
make -C kernel prueba-x86      # pruebas del kernel de x86 en QEMU q35
make -C kernel caja-x86        # la caja Amiga con RelevoJIT
make -C kernel x86-uso         # el escritorio, para usarlo a mano
make -C kernel vivo-x86        # el pendrive en vivo, con un disco vacío al lado para instalar
```

`make -C kernel x86-uso` es la orden para usar DashOS en el PC. Lleva la caja Linux (Arch de x86-64, con Firefox y
foot en el dock) si encuentra su kernel. Ese kernel y el disco de Arch no van en git: se preparan una vez con
`DASHOS_CAJA_ARQ=x86_64 DASHOS_CAJA_APPS=1 tools/caja_linux_invitado.py preparar-arch`. Sin ellos, o con
`SIN_LINUX=1`, el escritorio arranca solo con lo nativo y la caja Amiga.

### Programas de Amiga en Linux (experimental, todavía verde)

La caja Amiga de DashOS también corre como un programa normal de Linux: ejecuta programas de AmigaOS 68k sin emular
el Amiga entero ni usar el Kickstart. Un JIT traduce el código 68k (RelevoJIT en x86-64, Emu68 en AArch64), las
bibliotecas de AmigaOS (exec, dos, graphics, intuition...) están hechas en nativo, cada ventana del Amiga es una
ventana de Wayland y el sonido sale por PulseAudio o PipeWire.

**No está madura.** Van programas sencillos y algunos grandes (HippoPlayer suena, ProTracker 4.1 y Directory Opus 5
abren), pero a muchos les faltan funciones (la caja lo dice: `falta: <función>`), otros caen (LightWave, OctaMED)
y en AArch64 falta probarla en un ARM de verdad. El detalle, programa a programa, en `docs/CAJA_LINUX_LOOP.md`.

Hace falta Rust nightly, `gcc`, Python 3 y el submódulo de Emu68 (`git clone --recursive`). En x86-64:

```sh
make -C caja linux-x86                          # caja/build-linux-x86/caja-amiga
caja/build-linux-x86/caja-amiga programa [argumentos]
CAJA_AMIGAOS=~/mi-amigaos caja/build-linux-x86/caja-amiga programa   # con las Libs, C, Fonts... de tu AmigaOS
```

En AArch64, `make -C caja linux` (con el compilador de Bootlin de arriba). Dentro, `Linux:` es la raíz de Linux (el
programa empieza en el directorio actual), `SYS:` y `Caja:` son el cajón de la caja y `RAM:` va a
`$XDG_RUNTIME_DIR`. `-v` cuenta lo que hace.

Nos gustaría llevarla también a **AROS** (x86-64). La caja ya separa lo que depende del sistema en una capa de
plataforma (`caja/plataforma.h`, con una versión para DashOS y otra para Linux): haría falta una para AROS, con sus
ventanas y su sonido. Aún no está empezado.

## Qué hay en el repositorio

| Carpeta | Qué |
|---|---|
| `kernel/` | El kernel (Rust) y sus pruebas |
| `usuario/` | Biblioteca de los programas y los servicios: `inicio`, consola, USB, SD, NVMe, xHCI, compositor... |
| `uefi/` | El programa de UEFI que carga el kernel |
| `caja/` | La caja Amiga: el C del JIT (Emu68 o RelevoJIT), las bibliotecas nativas en Rust (`pegamento/`), los chips y la versión para Linux |
| `caja-linux/` | La caja Linux: el monitor de máquinas virtuales, el invitado y los dominios de controladores |
| `kit/`, `kit-c/` | El kit de interfaz (el modelo de MUI con Material 3) y su ABI de C para los programas de Dash |
| `wayland/`, `puente/` | Los mensajes de Wayland sobre canales y llaves, y el puente con la caja Linux |
| `archivos/` | DashFS y sus herramientas |
| `amigados/` | Lectura de OFS y FFS, para montar ADF y HDF |
| `shell/`, `ordenes/` | El Shell nativo al estilo de AmigaDOS y las órdenes de `SYS:C` |
| `sonido/`, `audiodevice/` | La mezcla del servicio de sonido y el `audio.device` nativo |
| `paq/` | Paq, el gestor de paquetes |
| `idioma/`, `locale/` | Idiomas, catálogos y sus textos |
| `iconos-cajas/` | Los iconos de los programas de las cajas (`.info` del Amiga y temas de Linux) |
| `jit-host/` | Bancos de pruebas de los JIT de Emu68 (68k y PowerPC) como programas de Linux |
| `third_party/Emu68` | Emu68 con nuestros cambios: submódulo, rama `dashos` de FreeMEM/Emu68 |
| `toolchains/` | Ficheros de CMake y envoltorios para los compiladores de Bootlin |
| `tools/` | Guiones para arrancar y comprobar en QEMU |
| `docs/diseño/` | El diseño (S0 en adelante) y su resumen |
| `docs/referencia/` | Llamadas del kernel y protocolos de los servicios |
| `docs/spec/` | Especificaciones de hardware escritas en sala limpia |
| `docs/seguridad/` | Auditorías del kernel |
| `docs/*_LOOP.md` | Bitácoras del trabajo |
| `PLAN.md` | El plan y todas las decisiones tomadas |

## Cómo se trabaja

- **Sala limpia.** Lo que no está documentado lo estudia una persona (o sesión) que escribe una especificación en
  prosa; otra escribe el código solo con esa especificación. No se copia código de la ROM del Amiga ni de proyectos
  con licencias incompatibles. Las reglas están en `AGENTS.md`.
- **Un oráculo.** El mismo programa 68k se ejecuta en un Amiga emulado con el Kickstart real y en DashOS, y las
  salidas se comparan.
- **Cada cambio con su prueba**, y las de seguridad con un programa hostil que intenta romper el kernel.

## Lo que nunca va al repositorio

ROMs de Kickstart, imágenes de AmigaOS, AmigaOS 4 o MorphOS, ni ningún otro software comercial. DashOS usará la ROM
que cada usuario tenga legalmente; no la distribuye.

## Licencia

El código de DashOS es MPL-2.0 (`LICENSE`), la misma licencia que Emu68. Los cambios a ficheros de Emu68 siguen
siendo MPL-2.0. RedoxFS, del que parte el sistema de archivos, es MIT.
