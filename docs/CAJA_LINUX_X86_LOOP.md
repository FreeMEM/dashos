# Bucle: programas de Amiga desde el dock y el explorador, y la caja Linux en x86

Rama `caja-linux-x86` (worktree `.worktrees/caja-linux-x86`), sacada de `main` (053bf0e8). Encargo del usuario del
2026-12-01, por la sesión "dash". Orden de prioridad que dio el usuario:

1. Abrir a mano programas de Amiga desde DashOS: doble clic en el explorador sobre un ejecutable de Amiga, y fijarlos en
   el dock con su icono `.info`. La caja no los ejecuta sola al arrancar.
2. La caja Amiga en el escritorio de PC (`make -C kernel x86-uso`).
3. La caja Linux en x86, con un Arch de x86-64 y Firefox fijado en el dock.

Papel de esta sesión: implementa. Sala limpia (AGENTS.md): sin leer código de Linux, QEMU, KVM, Xen ni crosvm.

## Tareas

- [x] **A1. La caja de usar en x86.** `make -C caja x86-uso` (`USO=1`, `caja/build-x86-uso`) compila la caja con
  `CAJA_USO`: sin sus pruebas, arranca, pone los tipos de datatypes del AmigaOS del usuario y deja en marcha su servidor
  (`caja/pruebas68k/servidor.c`), que no acaba. Sin tope de espera para las tareas. `kernel/src/inicio_x86_uso.rs` la
  lanza al final (marcas de los demás sin cambiar) con "ventanas", "archivos", "sesiones", "red" y "sonido";
  `make x86-uso-imagen` la compila antes. `tools/disco_archivos.py`: un programa de `DASHOS_PROGRAMAS_AMIGA` que está
  dentro de `DASHOS_AMIGAOS` se apunta como `AmigaOS:...` y no se copia.
- [x] **A2. Abrir programas de Amiga desde DashOS** (en x86; el código es común a ARM).
  - `sesiones`: `ESCUCHAR_LANZAR` (solo la caja Amiga del sistema se apunta, con un canal suyo) y `LANZAR_AMIGA` (de
    la barra, el dock o el explorador, con alguien delante: una ruta de dos de hasta 200 bytes, sin letras de control;
    se pasa tal cual a la caja).
  - La caja (`pegamento/src/lanzar.rs`): un hilo lee el canal y deja las peticiones en una cola fija; en cada llamada
    nativa, si la tarea en marcha es el servidor, se la pone en su variable local `DashOS-lanzar`. El servidor la mira
    cada 200 ms y lanza el programa (LoadSeg y CreateNewProc, con su CLI, su cajón y `NP_CommandName` = la ruta).
  - El `app_id` de las ventanas Amiga es la ruta con que se lanzó su programa (`Exec::app_de`: el `cli_CommandName`
    del proceso, o el que heredó una tarea de quien la creó; HippoPlayer y ProTracker abren sus ventanas desde tareas
    suyas, con otro nombre). El dock ve `amiga:AmigaOS:Apps/hippoplayer/HippoPlayer/HiP`.
  - El dock: fija `amiga:<ruta>` (hasta 160 bytes), enseña el nombre tras la última barra, pinta el `.info` de al lado
    (`iconos_cajas::amiga`, leído una vez por el servicio de archivos; `AmigaOS:` es `SYS:Amiga/AmigaOS`) y lo abre con
    `LANZAR_AMIGA`.
  - El explorador: doble clic en un fichero de `SYS:Amiga/` sin extensión o `.exe` lo pide a la caja; el lugar "Amiga"
    de la barra lateral es ahora el AmigaOS del usuario (`SYS:Amiga/AmigaOS`).
- [x] **A3. Lo mismo en ARM.** `make -C caja uso` (build-uso y build-uso-le, `CAJA_USO`), que hace `make virt-uso`;
  `inicio.rs` la lanza al final en las imágenes `uso` que no son la demo (la demo lleva la suya). `build.rs` toma esas
  (vacías si faltan). `tools/qemu_a_mano.sh` admite `VENTANA=none` y `QMP=ruta`; el guion, `ARQ=arm`.
- [ ] **L1-L6. La caja Linux en x86** (detrás de A3). Lo que ya hay: el hipervisor (`base/x86_64/hiper.rs`), el monitor
  de x86 sin DashOS (`caja-linux/vmm/src/x86/`: bzImage, tabla MP, APIC local, IOAPIC, virtio-mmio) y el dominio de
  `usuario/src/dominio_x86.rs` (una vCPU), que ya arranca Linux para el instalador y el dominio de gráficos. Lo que
  falta, en orden:
  - L1: el servicio `caja-linux` de x86 sobre `dominio_x86` con los aparatos de ARM que no dependen del GIC: consola,
    disco por el servicio "disco" (sacar `DiscoNvme` de `caja_linux.rs` a un módulo común), red, vsock con el puente de
    Wayland (`puente_caja.rs`, con la RAM del invitado en 0) y el globo.
  - L2: el kernel de x86-64 para Arch (`x86_64.config` y lo de `FRAGMENTO_ARCH`: systemd, zram, vsock, sin ACPI ni PCI,
    virtio-mmio por la línea de órdenes) y el disco de Arch de x86-64 con Firefox (`caja_linux_invitado.py`, con los
    repositorios y la firma de Arch de x86-64; el puente para `x86_64-unknown-linux-musl`).
  - L3: varias vCPU (INIT y SIPI en el APIC del monitor, un hilo por vCPU, IPI entre ellas).
  - L4: la partición de la caja Linux en el disco de x86-uso y su lanzamiento.
  - L5: Firefox fijado en el dock (abrir un programa de Linux desde DashOS: falta un agente en el invitado).
  - L6: pruebas y capturas en Full HD.
- [x] **L8. Lo que se instala en la caja Linux, en el lanzador y el dock con su icono** (lo pidió el usuario,
  2026-12-08). Es el paso 2 de S48 (`docs/diseño/S48-paq-puerta-unica.md`: Paq, la única puerta para instalar).
  Ya hecho (todo es una caja, tarea 3): el agente del invitado mira cada 5 s los cajones de `.desktop` (los de pacman y
  los de Flatpak) y manda la lista con sus iconos a la caja; la barra se la pide por `sesiones` (`PROGRAMAS_LINUX`) al
  abrir el lanzador. Falta:
  - Con la caja apagada (recién arrancado DashOS: la caja se enciende con el primer programa de Linux), el lanzador
    enseña `SYS:Prefs/Menu/Linux`, la de cuando se hizo la imagen: guardar la última lista que mande la caja (y sus
    iconos) para que sirva hasta que vuelva a arrancar.
  - El dock pinta `linux:<id>` con el PNG de `SYS:Iconos/Linux`, también de la imagen: lo instalado después sale con
    la letra. Que lo tome de la lista guardada.
  - Prueba: instalar un programa pequeño con ventana desde foot y verlo en el lanzador con su icono, abrirlo desde ahí,
    fijarlo en el dock con su icono, desinstalarlo y que desaparezca; y que siga tras reiniciar DashOS.
  - Hecho (2026-12-09, noche del 2026-12-08, N5). La caja guarda la última lista entera del agente (con sus iconos) en
    su cajón (`Estado/Servicios/caja-linux/programas`, escrita en `programas.nuevo` y cambiada de nombre) y la lee al
    arrancar, antes de encender Linux: contesta `PROGRAMAS_LINUX` con ella hasta que el invitado mande la suya. La
    sesión de archivos la comparten el aparato de virtio-fs y el agente, con un cerrojo (`CARPETAS`). El dock toma el
    icono de `linux:<id>` de esa lista y, si no está, de `SYS:Iconos/Linux`. Probado en la máquina de x86: un
    `.desktop` nuevo en `/usr/local/share/applications` (PruebaL8, copia del de foot) llega a la lista y se guarda; tras
    reiniciar DashOS, la caja dice "la lista de programas de la última vez: 11 programas", y el lanzador lo encuentra
    con su icono antes de que Linux mande la suya; abierto con su `app_id`, el dock lo pinta con su icono. Sin probar:
    fijarlo en el dock (el lanzador no fija) y desinstalarlo.

## Decisiones del usuario (2026-12-02)

- **Orden**: programas de Amiga en el dock y el explorador (A1-A3), luego Ajustes (rama `ajustes-controles`), luego la
  caja Linux en x86 (L1-L6), y **POSIX nativo detrás** (S7, relibc; por fases: ficheros, hilos y sockets; luego `mmap`
  de ficheros y `poll`; señales y `fork` al final).
- **Paneles de control gráficos para todo**: lo de POSIX y todos los aspectos de DashOS se administran desde Ajustes,
  de forma gráfica y elegante. La consola tiene que ser muy potente, pero lo gráfico más: "los usuarios de Amiga no
  se quieren encontrar un Linux".
- **Paq y Hangar, muy bien diseñados**: DashOS como una distribución. Una instalación mínima, y el resto del sistema
  (y los programas nativos de DashOS) se completa desde Hangar. Parte de `docs/diseño/S8-paquetes.md`; falta el
  diseño de qué es lo mínimo, cómo se parte el sistema en paquetes y cómo se pone al día. El sistema, repartido en
  paquetes con sus dependencias (escritorio → compositor, barra, dock, kit...; caja-amiga → exec, dos, intuition...), y
  la instalación mínima como un metapaquete. Y **distribuciones al gusto**: cada una, un metapaquete (o una lista
  firmada) de paquetes de Hangar, con sus ajustes de serie y su aspecto; todas tiran del mismo Hangar.

- **Perfiles del kernel en vez de varios kernels** (idea del usuario, como los kernels de CachyOS): un solo kernel y
  configuraciones hechas (escritorio de baja latencia, ahorro, servidor, juegos o caja Amiga...), que se eligen y se
  retocan en Ajustes: el planificador (turnos, prioridades, núcleos), el reloj, PCID (hoy opción al compilar), las
  mitigaciones, la memoria (zram, cupos) y la energía. Lo que solo se puede al compilar (instrucciones de x86-64-v3/v4)
  iría con varias versiones de las funciones calientes, elegidas al arrancar. Sin diseñar.

- **Los programas de siempre, nativos y de sus fuentes originales** (ssh, git, coreutils, vim, top, btop...): en
  Hangar, con una receta por programa (la fuente de su proyecto, versión y huella, los parches para DashOS), compilados
  y empaquetados en una granja de compilación, firmados, y puestos al día cuando el proyecto saca otra versión. Como el
  "cookbook" de Redox o los PKGBUILD de Arch. Necesita POSIX nativo (va detrás); con las licencias de cada uno (GPL:
  la fuente, con el paquete).

- **Los programas "*Craft"** (PhotoCraft y los demás hechos con IA a imagen de programas conocidos): de sus
  repositorios, compilados y empaquetados en Hangar como los demás. PhotoCraft ya es un programa Amiga (motor en C,
  interfaz en Dash con MUI): en la caja Amiga hoy, y nativo de DashOS si su interfaz de Dash compila para DashOS.
  Antes de publicar cada uno: su licencia y que su origen sea limpio.

- **Muchos lenguajes, nativos de DashOS** (usuario, 2026-12-02): no solo Dash; también Rust, C, Go y otros,
  compilando para DashOS (con sus bibliotecas nativas: kit, ventanas, llaves), no por la caja Linux. Rust con su `std`
  para DashOS; C con relibc y las cabeceras de la API nativa; Go con su runtime portado (`GOOS=dashos`). Amplía lo de
  PLAN.md ("Compiladores dentro de DashOS: Dash, Rust y C").

## Cómo se prueba

```bash
export DASHOS_AMIGAOS=~/.cache/dash-emu/sys32mui-apps   # nunca a git
make -C kernel x86-uso-imagen target/nvme-x86.img
python3 tools/guion_caja_x86.py <carpeta> entrar "espera 8" sys "espera 3" "cosa lugar.Amiga uno" ...
```

`tools/guion_caja_x86.py` arranca `qemu_x86_a_mano.sh` sin ventana (KVM, Full HD) y sigue pasos como una persona
(entrar, el explorador en SYS:, clics en lo que dicen el explorador y el dock por la serie, capturas).

## Bitácora

### 2026-12-01: A1 y A2 en x86

- La caja de usar arranca en `x86-uso` (RelevoJIT, JIT): monta el AmigaOS del usuario, `AddDataTypes REFRESH`, y el
  servidor queda esperando. Sin programas que arranquen solos.
- Probado en QEMU con KVM, 1920x1080, con el AmigaOS de `sys32mui-apps`:
  - Explorador > Amiga > Apps > hippoplayer > HippoPlayer > doble clic en `HiP`: "explorador abre el programa Amiga
    AmigaOS:Apps/hippoplayer/HippoPlayer/HiP: 0", la caja lo lanza y sale su ventana; en el dock, con el hipopótamo de
    su `HiP.info`.
  - Fijado desde el menú del dock ("fija amiga:AmigaOS:Apps/hippoplayer/HippoPlayer/HiP: en ENV: 0; guardado: 0"),
    cerrado con el botón del centro y vuelto a abrir con un clic en el fijado: "dock abre el programa Amiga ...: 0" y
    su ventana otra vez.
  - ProTracker 4.1 igual: abre su pantalla ("PT4.1 RTG") desde el explorador y se fija en el dock.
- Lo que se vio y no es de esta rama: los botones de HippoPlayer salen negros (lo arregla la PR #39, sin fusionar).
  Sin probar el sonido de HippoPlayer (no se cargó ningún módulo).
- Pruebas: `cargo test` de `caja/exec`, `caja/dos` e `caja/intuition`; `rustc --test` de `dock_ajustes.rs` (12) y
  `dock_modelo.rs` (30). Sin pasar aún `make -C kernel arranque-x86`, `caja-x86` ni las de ARM.
- A3, en ARM (`virt-uso` en QEMU con TCG, 1920x1080): lo mismo, de punta a punta: el explorador abre HiP, se fija,
  se cierra con el botón del centro y se vuelve a abrir desde el dock ("dock abre el programa Amiga ...: 0").
- Pruebas de make (2026-12-02): `arranque-virt` BIEN. `arranque-x86` (KVM) falla en "[ventana] tecla 30 recibida"
  (una ventana Amiga sale y se lleva el teclado entre el clic y la "a"), dos de dos; `main` limpio (053bf0e8) falla
  igual: no es de esta rama.
- Pendiente: el ejecutable que no deja leer su `.info` sale con la letra; la caja lanza los programas como el
  sistema, no como la persona de delante.

### Pendiente, fuera de este encargo (visto por el usuario el 2026-12-01)

- **La ventana de Ajustes** en el escritorio de PC (Permisos, Seguridad, Discos, Pantallas, Apariencia, Monitor del
  sistema, Escritorio) no se puede mover ni redimensionar, y no tiene controles de verdad: en Apariencia solo hay
  líneas de texto ("Modo claro · elegido", "Color fijo azul · elegido") que se eligen con Intro o doble clic, sin
  interruptores, botones de opción, deslizadores ni muestras de color; solo los botones de abajo (Cancelar, Usar,
  Guardar, Cerrar) y la lista de la izquierda. El usuario quiere una ventana de ajustes normal: con barra para moverla
  y redimensionarla, y con controles. Va detrás de A3 y de la caja Linux en x86, o a otra sesión si jefe-dash lo da.

### 2026-12-02: la caja Linux de x86 arranca Arch y abre Firefox desde el dock (L1, L2, L4 y L5, primera vuelta)

Rama `caja-linux-x86-l` (sobre `caja-linux-x86`).

- **L2, el invitado**: `tools/caja_linux_invitado.py` con `DASHOS_CAJA_ARQ=x86_64` (caché propia,
  `~/.cache/dashos-caja-linux-x86-apps`): el kernel 6.18 de tinyconfig como bzImage (`FRAGMENTO_ARCH_X86`: lo de la caja
  de ARM sin lo de ARM, más la máquina del monitor de x86: sin ACPI ni PCI, tabla MP, APIC e IOAPIC, virtio-mmio por la
  línea de órdenes, 8250, CMOS), 2,9 MB; el rootfs de arranque de Arch x86-64 (archlinux-bootstrap, con su firma: la
  clave la firma una maestra de `archlinux-trusted`, como pacman-key), reempaquetado como el de ARM; `base` y los
  paquetes de siempre (GTK4, Firefox...) del espejo de Arch, con su suma y su firma; el puente para
  `x86_64-unknown-linux-musl`. El disco: 6 GB.
- **L1, el servicio** (`usuario/src/bin/caja_linux_x86.rs`, lanzado como `caja-linux` en `x86-uso`): la máquina del
  dominio de x86 (`dominio_x86.rs`, ahora con `correr_hasta`, el aviso de los aparatos y `MaquinaX86::sondear`), una
  vCPU, la consola (hvc0, al registro), el disco por "disco" (`DiscoNvme`, sacado a `disco_caja.rs`, común con ARM) y
  vsock con el puente de Wayland (`puente_caja.rs`, la RAM desde 0). La RAM, con la regla de la caja de ARM o
  `DASHOS_CAJA_LINUX_MB` al compilar (en `sistema`, también en x86).
- **L4, el disco**: `caja_linux_invitado.py disco-x86 <nvme-x86.img> <salida>`: la partición de DashOS del de serie y,
  detrás, la de la caja Linux con el ext4 de Arch. `tools/qemu_x86_a_mano.sh` con `DISCO=` y `MEMORIA=`.
- **L5, abrir desde el dock**: `sesiones` `LANZAR_LINUX` (el nombre de un .desktop) a la caja que escucha
  (`ESCUCHAR_LANZAR`, ahora también la caja Linux); la caja lo pasa al agente del invitado (`dashos-agente`, por una
  segunda consola, hvc1), que lo abre (un guion propio `dashos-abrir-<id>` o el Exec del .desktop). El dock fija
  `linux:<id>`. `DASHOS_PREFS="dock=linux:firefox, ..."` pone fijados de fábrica.
- **inicio**: no esperaba nunca al resto tras la caja Amiga de usar (estaba en `SE_ESPERAN` y no acaba): ahora la de usar
  lleva la marca "caja-uso" y no se espera (en x86 y en ARM). Lo vio esta prueba: la caja Linux, detrás, no se lanzaba.

Probado en QEMU con KVM (anidado), 1920x1080, `MEMORIA=2800M`, 512 MB para el invitado: Arch arranca hasta el login
de root en hvc0 en unos 6 s; el puente conecta por vsock; un clic en el Firefox fijado del dock lo abre (unos 5 s) en
una ventana de DashOS con hola.html.

Lo que falta o se vio:
- Con más de 2,75 GB en QEMU (`MEMORIA=4G`), DashOS de x86 cae al arrancar (fallo de página en un memcpy justo tras
  cargar la GDT y la IDT, leyendo por encima de 4 GB): es del kernel de x86, no de esta rama. Para la otra sesión.
  Arreglado en la rama x86-memoria-alta: con más de ~2,75 GB, OVMF carga el cargador UEFI por encima de 4 GB, y con él
  la `InfoArranque` y el mapa de memoria, que eran variables suyas; el kernel los lee al empezar, cuando solo ve los 4
  primeros GB. El cargador los pone ahora en páginas por debajo de 4 GB. Probado con 2, 4 y 8 GB: llega al escritorio.
  `x86-uso-linux` pasa a 4 GB.
- La ventana de Firefox salía en el dock como "?", aparte de su fijado: la marca de caja solo se miraba en la conexión
  de la caja (la de x86 no tiene ventana propia). Arreglado en `dock_escena.rs` (la subconexión también cuenta).
- Sin red en el invitado, sin varias vCPU (L3), sin terminal de la caja, sin el icono de Firefox en el dock y sin la
  hora del CMOS (systemd la toma de `clock-epoch`).

### 2026-12-02: red, hora y el dock agrupado

- **Red** (`red_caja.rs`, sacado de `caja_linux.rs`, común con ARM): la virtio-net por un puerto del servicio de red;
  en el invitado de x86, systemd-networkd con DHCP y systemd-resolved (el rootfs de arranque de Arch no los trae
  puestos). Firefox abre una web de verdad por https.
- **Hora**: el reloj del CMOS (0x70 y 0x71) con la de DashOS, en BCD y 24 horas (`Cmos`, un `Extra` de la máquina):
  `rtc_cmos` pone el reloj del sistema al arrancar. Sin ella, el año 2000 y ningún certificado vale.
- **Dock**: la ventana de Firefox se agrupa con su fijado (`linux:firefox`).
- El agente ya no devuelve su eco por hvc1 (se ignora lo que escribe ahí).

Visto y pendiente: al teclear deprisa en Firefox se pierden letras ("example.org" llegó "e.org"), con una sola vCPU
muy ocupada. Mirarlo con varias vCPU (L3).

### 2026-12-02: L3, cuatro vCPU

- `caja_vmm::x86`: un APIC local por CPU (con su ID), las IPI del ICR (fijas a otras CPU, INIT y SIPI, abreviaturas,
  destino físico y lógico plano) que la máquina reparte (`MaquinaX86::con_cpus`, `leer_de`, `escribir_de`, `msr_de`,
  `sacar_patadas`, `sacar_arranques`); el IOAPIC entrega a la CPU de destino de cada entrada; la tabla MP con todas las
  CPU (y el IOAPIC detrás de sus ID). Pruebas nuevas (`varias_cpu_ipi_init_sipi_y_destinos`).
- `caja_linux_x86.rs`: `VCPUS` = 4, un hilo por vCPU, la máquina en un cerrojo (`CAJA`); las secundarias se crean
  paradas y arrancan en modo real con su SIPI (`maquina_reiniciar_modo`); lo que llega para otra CPU la patea.
- Probado (KVM anidado): "smp: Brought up 1 node, 4 CPUs"; Firefox abre y navega. Al teclear justo tras Ctrl+L se
  pierde la primera letra (con una vCPU se perdían varias): parece del guion (teclea antes de que la barra tenga el
  foco), sin comprobar.

### 2026-12-02: `make x86-uso-linux` y los iconos de Linux en el dock (L6, L7)

- `make -C kernel x86-uso-linux`: lo construye todo (la imagen con 512 MB para el invitado, el disco con la partición
  de la caja) y arranca el escritorio de PC con Firefox y foot fijados en el dock (`DOCK_X86_LINUX`).
- Los iconos: `preparar-arch` saca el PNG de cada programa instalado (su .desktop, su `Icon=`, el de 48 del tema
  hicolor) a `iconos/`; `disco_archivos.py` los pone en `SYS:Iconos/Linux` (`DASHOS_ICONOS_LINUX`) y el dock pinta el
  de `linux:<id>`. Solo los de los programas que trae la imagen: los que se instalen después en el invitado salen con
  la letra (falta que el agente los mande).
- foot (la terminal de Linux) se abre desde el dock, como Firefox.

### 2026-12-02: la caja Linux de x86, bajo demanda

Como decidió S7 ("arranque bajo demanda"): la caja escucha los programas que pida DashOS y no arranca Linux hasta el
primero; mientras, no gasta la RAM del invitado. El agente del invitado espera al socket del puente de Wayland, abre
hvc1 y dice "listo": hasta entonces la caja guarda las órdenes (la primera llegaba antes de que Linux arrancara y se
perdía). `DASHOS_CAJA_LINUX_YA` al compilar la arranca enseguida (para pruebas).

Medido (KVM anidado): del clic en Firefox, con Linux apagado, a "firefox: empieza", unos 5 s; su ventana, poco después.

### 2026-12-02: la imagen de usar de x86, como la de ARM (lo pidió el usuario)

Lo vio el usuario con `make -C kernel x86-uso-linux` (4 GB, tras #46): la caja Amiga no arrancaba, HippoPlayer no iba en
el dock y el escritorio no tenía fondo.
- **La caja Amiga no se lanzaba** ("caja-amiga: no se pudo lanzar (-3)"): la llave de datos "caja-uso" (la marca de la
  caja de usar, L-commit `6dbac356`) se creaba solo con leer, sin transferir, y `proceso_crear` daba `E_DERECHOS`. Ahora
  con transferir, en x86 y en ARM (`inicio.rs`, `inicio_x86.rs`).
- **Y, lanzada, no hablaba con nadie**: con esa llave de más delante, los canales se corrían un número, y la caja los
  usaba por número (2 ventanas, 3 archivos, 4 sesiones): `sesiones` daba -4 y no veía el AmigaOS del usuario. Ahora los
  busca por su nombre en la tabla de llaves (como ya hacían sonido, red y aviso), con los números de siempre si no hay
  tabla (`caja/pegamento`).
- **El dock**: `x86-uso` y `x86-uso-linux` llevan el AmigaOS del usuario si está (`AMIGAOS_X86`, de serie
  `~/.cache/dash-emu/sys32mui-apps`; se copia al disco de la imagen, nunca a git; el pendrive no lo lleva) y fijan
  HippoPlayer y ProTracker de fábrica (en `x86-uso-linux`, delante de Firefox y foot).
- **El fondo**: el atardecer de serie, como en las pruebas de ARM (`fondo=atardecer.png`).
- El disco de x86 compila también `archivos/herramientas` (en un worktree nuevo faltaba `duenos`).
- Visto en QEMU (KVM, 4 GB, 1920x1080, sin la caja Linux): la caja arranca con el AmigaOS del usuario, el dock enseña
  HippoPlayer y ProTracker con sus iconos, y los dos se abren desde él; HippoPlayer, entero.
- Queda: la pantalla de ProTracker (640x480 a 2x) sale negra; los servicios de las dos imágenes son los mismos (Ajustes es
  el centro de control, en las dos); si el dock debe dejar de esconderse solo, lo decide el usuario (hoy, como el de
  shiva). Sin probar: `x86-uso-linux` con Firefox y la caja de usar de ARM (`virt-uso`), que tenía los dos mismos fallos.

### 2026-12-03: ProTracker en negro (lo contó el usuario)

ProTracker 4.1 RTG, desde el dock de x86-uso, salía en negro. Dibuja en el mapa de su pantalla propia, y la pantalla
se presenta bien. Pero su ventana es una `wl_subsurface` encima, del tamaño de la pantalla, que nunca se presenta, y se
creaba con su búfer vacío puesto: negro y opaco (XRGB), tapaba todo. En la caja de Linux con el compositor de mentira
no se veía, porque allí no hay `wl_subcompositor` y cada ventana es de primer nivel. Ahora la subsuperficie no lleva
búfer hasta su primer `presentar` (`caja/pegamento/src/compositor.rs`, `crear_hija`). Probado en x86-uso por QMP:
ProTracker se ve y DISK OP. abre su panel.

Queda: al abrir DISK OP. quedan restos de dibujo encima; la pantalla de 640x480 a 2x (1280x960) no cabe en 1080 de alto
con la barra; y si se pulsa un programa Amiga del dock antes de que la caja esté lista, `sesiones` da -1 y no se abre
(no se reintenta). HippoPlayer: en la prueba, sus botones responden ("i" abre HippoInfo).

### 2026-12-03: HippoPlayer no podía añadir canciones (lo contó el usuario)

Los botones de HippoPlayer respondían, pero Add no abría el pedidor de ficheros de reqtools, así que no había manera de
cargar un módulo. reqtools necesitaba tres cosas que la caja no tenía:

- `VideoControl` con `VTAG_VIEWPORTEXTRA_GET` (graphics): da la `ViewPortExtra` del mapa de colores de la pantalla, que
  se crea cuando se pide, con su `DisplayClip` del tamaño de la pantalla. `GfxLookUp` da NULL, como en el Kickstart.
  Prueba del oráculo: `caja/pruebas68k/video.c`.
- `GENERIC_KIND` en `CreateGadget` (gadtools): un gadget vacío, con su texto si lo lleva, que el programa dibuja.
  Prueba del oráculo: `caja/pruebas68k/generico.c`.
- Los gadgets clásicos con una imagen BOOPSI (Depth -1) se dibujan con `IM_DRAW`, desde la cola con el puente a 68k.

Probado en la caja de Linux (escena `tools/amiga_apps/hipadd.txt`) y en x86-uso por QMP: Add abre "Select files & dirs
to add" con SYS: listado. Queda: `ActivateGadget` (intuition) sin hacer (reqtools la llama para poner el cursor en el
texto; sin ella hay que pulsar en el campo); y las letras subrayadas de los botones dejan un hueco ("C lear").

### 2026-12-03: ProTracker como ventana del Workbench (lo contó el usuario)

ProTracker 4.1 abría su pantalla de 640x480 con su interfaz de 640x256 en medio (franjas azules arriba y abajo), y esa
ventana no se podía mover ni cerrar. Tiene un modo ventana (RTG WINDOW: ventana del Workbench, se redimensiona y escala
la imagen) que elige solo con un Workbench de 800x600 o más; el de la caja, a 2x en 1080, mide 960x500. Se fuerza con el
tooltype `RTG=WINDOW`, que solo lee si se lanza desde el Workbench. Así que:

- El servidor de la caja de uso lanza como el Workbench (sin CLI, con un `WBStartup`) los programas con icono de
  herramienta y sin argumentos (`caja/pruebas68k/lanza_wb.h`); el lanzador de las escenas lo hace con `abre`. Mientras
  crea el proceso, la orden de su CLI es la ruta del programa: sus ventanas llevan ese app_id y el dock las reconoce.
- La imagen de usar de x86 cambia `(RTG)` por `RTG=WINDOW` en el icono de ProTracker de la copia del AmigaOS
  (`DASHOS_AMIGA_TOOLTYPES`, `tools/disco_archivos.py`); el del usuario no se toca.
- En DashOS, el Workbench de la caja resta las dos barras (la de arriba y la de título, 80): una ventana de su alto cabe.

Probado en x86-uso por QMP: ProTracker sale como ventana con la barra de DashOS (mover, cerrar), de 1280x1040, y llega
justo al borde de abajo. Queda: los 6 avisos de `FreeMem` del Enforcer al arrancar ProTracker (ya salían antes); y una
vez, de cuatro, el dock arrancó antes que el servicio de archivos y salió sin fijados.

### 2026-12-03: las pantallas propias, con la barra de DashOS (lo contó el usuario)

La ventana de una pantalla propia (un programa que abre la suya: ProTracker sin RTG=WINDOW, juegos, demos) no tenía
barra: no se podía mover ni cerrar. Ahora pide la barra de DashOS si el compositor la pone (`pantallas.rs`). Cerrar
desde ella manda `IDCMP_CLOSEWINDOW` a cada ventana de la pantalla que lo escuche (`apilado.rs`): una pantalla no se
cierra desde fuera, decide el programa.

Probado en x86-uso por QMP (ProTracker sin su tooltype): la pantalla sale con la barra y se arrastra. Sin probar:
cerrar. Queda: un programa que no escucha `CLOSEWINDOW` (o que se cuelga) necesita que DashOS lo cierre a la fuerza.

### 2026-12-03: el dock antes de que la caja esté lista (lo contó el usuario)

- Un programa Amiga o de Linux pulsado en el dock antes de que su caja escuche ya no se pierde (`sesiones` daba -1):
  espera en una cola de `sesiones` (8 por caja) y se manda cuando la caja se apunta (`ESCUCHAR_LANZAR`). Probado en
  x86-uso: ProTracker pulsado a los 4 s de entrar abre cuando arranca la caja.
- El dock espera hasta 10 s (antes 2) a que conteste el servicio de archivos, que al arrancar comprueba el disco: una vez
  de cuatro salía sin sus fijados. En la prueba no pasó, pero como era una vez de cuatro, no queda demostrado.

### 2026-12-03: cerrar a la fuerza un programa Amiga que no responde (lo contó el usuario)

No había cómo cerrar una ventana Amiga colgada, ni una pantalla cuyo programa no escucha `IDCMP_CLOSEWINDOW`. Ahora:

- Cerrar (la barra de DashOS, o la del compositor en Linux) se pide al programa, como siempre. Si se pide otra vez
  pasados 2 s y sigue abierta (`ESPERA_FORZAR_US`), intuition apunta su tarea (`pedir_cierre`, `tomar_forzados`).
- La caja manda Ctrl-C a todas las tareas del programa (la de arriba, la que creó el servidor o el lanzador, y las que
  creó ella); muchos acaban con eso. Las que sigan se quitan como las de una tarea que cae (`forzar_cierre`), cuando
  ninguna es la que corre ni tiene un nivel anidado abierto: quitar la que corría dejaba la caja parada. Se mira al
  atender al compositor y en cada cambio de tarea. El programa principal de la caja (el servidor) no se cierra así.
- `caja/pruebas_linux/forzar.sh` (en `maquina.sh`): ProTracker en su pantalla, cerrar dos veces; acaba y la caja sigue
  (tres de tres, unas veces con el Ctrl-C y otras quitando sus tareas). El compositor de mentira sabe `cerrar@N`.

Sin probar: la caja de ARM y en x86-uso. Queda: un programa lanzado como el Workbench que se cierra a la fuerza no
devuelve su `WBStartup`: el servidor no suelta su código ni el cerrojo de su cajón (poco, pero se pierde).

### 2026-12-03: el menú con los programas de Amiga y de Linux (S43, parte 1; lo pidió el usuario)

El lanzador de la barra enseña ahora los programas de los tres mundos en una lista, cada uno con su marca ("68K",
"Linux"). Diseño en `docs/diseño/S43-menu.md`.

- La imagen escribe dos listas en `SYS:Prefs/Menu` (`tools/disco_archivos.py`): `Amiga`, con las herramientas con
  icono de `Apps/` del AmigaOS del usuario (hasta dos cajones por debajo), y `Linux`, con los `.desktop` de la caja que
  se ven en un menú (`linea_menu` en `tools/caja_linux_invitado.py`, al lado de sus iconos).
- La barra las lee por su raíz de `Prefs` (`lanzador_lista::de_amiga`, `de_linux`) y abre lo elegido por `sesiones`:
  `LANZAR_AMIGA` o `LANZAR_LINUX`, como el dock.

Probado en x86-uso-linux por QMP: 36 programas (17 de Amiga, 10 de Linux); "f" da Firefox, Foot y Forja; HippoPlayer
elegido en el menú abre aunque la caja aún arrancaba. Queda (partes 2 y 3): los iconos, las pestañas, buscar archivos
y lo que instale Paq.

### 2026-12-03: los iconos en el menú (S43)

- Cada programa de las cajas lleva su icono en el menú de la barra: el `.info` de al lado para los de Amiga, y el PNG de
  `SYS:Iconos/Linux` para los de Linux, con el lector del dock (`iconos_cajas`). Se leen una vez y se guardan (128 como
  mucho). Los de DashOS siguen con su inicial. La barra lee el disco entero, solo para leer (su raíz 2 en `inicio`).
- La copia del AmigaOS del usuario en la imagen se deja legible para todos (`tools/disco_archivos.py`): algunos iconos
  del original eran solo de su dueño (600) y la barra no es Ana.

Probado en x86-uso-linux por QMP: 23 iconos leídos; faltan los 4 programas de Linux que no traen PNG.
### 2026-12-03: lo abierto como el Workbench y cerrado a la fuerza ya no se pierde

Un programa abierto como el Workbench (`lanza_wb.h`) y cerrado a la fuerza no devuelve su `WBStartup`: el servidor y el
lanzador no soltaban su código ni el cerrojo de su cajón. Ahora `recoger_wb` apunta los que están fuera (16 como mucho)
y, sin que corra nadie (`Forbid`), suelta los que ya no tienen tarea (`FindTask` por su nombre); los que vuelven en ese
momento se sueltan una sola vez. `forzar.sh` cierra a la fuerza ProTracker abierto de las dos maneras, y abre
`wbsale.exe`, que acaba bien y devuelve su mensaje: no se toma por cerrado a la fuerza. Tres de tres en la caja de
Linux de x86. Sin probar: ARM y x86-uso.

### 2026-12-03: ActivateGadget

`ActivateGadget` (intuition) pone el cursor en un campo de texto o de números de GadTools, sin moverlo, y lo marca
seleccionado; reqtools la llama al abrir sus pedidores. Lo que dice el oráculo (`caja/pruebas68k/activa.c`): no con un
botón, ni con un campo desactivado, ni si ya hay otro activo. Y un campo nuevo de GadTools nace con el cursor al
principio (la caja lo ponía al final). Los campos de intuition que no son de GadTools, la caja aún no los edita: tampoco
se activan. `prueba.sh` entera sin fallos, con las dos cajas de Linux.

### 2026-12-03: arreglo de lo anterior: la tarea viva, por su dirección

Lo de #73 buscaba la tarea del programa por su nombre (`FindTask`). ProTracker 4.1 se cambia el nombre ("PT4.1 RTG"):
no la encontraba, lo tomaba por cerrado a la fuerza y soltaba su código mientras corría, y caía (excepción 4). Se vio
en una escena con ProTracker abierto como el Workbench. Ahora se mira por su dirección en las listas de exec
(`tarea_viva` en `lanza_wb.h`), también en el lanzador, que por lo mismo lo daba por acabado antes de tiempo (la prueba
de #73 pasaba por eso). `forzar.sh` da MAL si se suelta sin cerrar a la fuerza o si una tarea cae. Tres de tres.

### 2026-12-03: Firefox sin la ventana vacía de avisos de fallo

Cuando Firefox caía, su programa de avisos de fallo (crashreporter) abría una ventana que en la caja salía vacía. La
escena de Firefox lo apaga (`MOZ_CRASHREPORTER_DISABLE=1`) y, si Firefox acaba con error, lo escribe en la consola
("firefox: acaba con N"). Probado en x86-uso: Firefox arranca desde el dock y enseña su página. Sin probar: el caso de
una caída de verdad, que no se sabe provocar.

### 2026-12-04: los restos de DISK OP. de ProTracker, sin arreglar

Al abrir DISK OP. en ProTracker 4.1 quedan encima textos del menú principal: los números de la derecha salen en amarillo
sobre la lista de ficheros, y a la izquierda, letras rojas sobre "RESET PATTS" y "FORMAT DISK". Pasa en x86-uso (como
ventana del Workbench) y también en la caja de Linux, en su pantalla propia: allí los clics sí le llegan, con el
compositor de mentira a 1600x1200 (`lanza` o `abre`, y `clic:550,368@2` en DISK OP.). Lo averiguado:

- ProTracker no dibuja con graphics. Pide el blitter (`OwnBlitter`), dibuja en un mapa de planos suyo en la memoria
  chip, y lo copia a su pantalla con `WriteChunkyPixels` o, como ventana, con `WriteLUTPixelArray`.
- Las letras las pinta el blitter de los chips (modo mixto), en dos planos, con punteros impares (bit 0 fuera,
  `ASH` y `BSH` de 8) y B fijo (módulo -4). Al abrir DISK OP., el blitter solo borra otro búfer de un plano (118 filas);
  el panel nuevo lo copia la CPU.
- No usa los registros de ECS (`BLTCON0L`, `BLTSIZV`, `BLTSIZH`), que el blitter de la caja no tiene.
- No es el tiempo: con el blit acabado al momento sale igual.

Siguiente paso: una prueba del oráculo con los blits de ProTracker tal cual (sus `BLTCON`, máscaras, módulos y punteros
impares) sobre un búfer conocido, para ver si el blitter de la caja da lo mismo que el del Amiga. Y si da lo mismo,
mirar qué planos borra la CPU al cambiar de panel.

### 2026-12-04: DISK OP. de ProTracker: el blitter va bien; la causa está en LoadSeg, y debajo hay otra

- **El blitter da lo mismo que el del Amiga.** Los blits de ProTracker tal cual (letras con punteros impares, `ASH` y
  `BSH` de 8, B fijo; rectángulos sin `USEA`; inversiones; una franja de 40 palabras) son los casos 43 a 57 de
  `caja/pruebas68k/blitter_casos.h`: en FS-UAE con el Kickstart y en `caja/chips` salen iguales.
- **La causa de los restos: `LoadSeg` no respeta la memoria chip.** Los hunks 2 y 3 de ProTracker (47 KB de datos y
  78 KB de BSS) piden chip en su cabecera (`HUNKF_CHIP`). El cargador de dos (`caja/dos/src/hunk.rs`) lo ignora y los
  pone en fast ($25xxxx). El blitter del modo mixto solo ve 2 MB: sus blits a esos búferes caen por debajo de la RAM
  del 68k y se pierden. Por eso no se borra lo del menú principal.
- **Con el arreglo, sale otra cosa.** `LoadSeg` en chip lo comprueba el oráculo (un ejecutable con un hunk
  `HUNKF_CHIP` y otro con `MEMF_CHIP` en sus atributos: los dos en chip, según `TypeOfMem`). Con eso, los restos de la
  lista de ficheros se van, pero la pantalla principal sale peor: textos de la columna de la derecha también a la
  izquierda ("SINGLE", "DOWN", "PATTERN"), "TRK#80N" en lugar de "POS" y el logo tapado. Así que hay otra diferencia
  debajo: lo que el blitter pinta ahora se ve donde no debe. No usa los registros de ECS ni de AGA.
- No se fusiona: arreglar `LoadSeg` solo dejaría ProTracker peor que hoy. El arreglo y su prueba del oráculo
  (`chipseg.c`) están guardados fuera del repositorio, para la sesión que lo siga.

Siguiente paso: averiguar por qué los textos del blitter caen en otro sitio. Por ejemplo, volcar los planos del BSS
chip de ProTracker antes y después de un blit de una letra mal puesta, y ver quién convierte esos planos a la pantalla.

### 2026-12-04: la imagen de usar de x86, sin los ficheros de las pruebas (S44, parte 1)

- Lo decidió el usuario (S44). `tools/disco_archivos.py` con `DASHOS_DISCO=uso` (lo pone `kernel/Makefile` en el disco de
  `x86-uso`, `x86-uso-linux` y `pendrive-x86`) deja fuera lo que solo sirve a las pruebas: `LEEME.txt`, `Imagenes/`,
  `DeCarla/`, los ficheros grandes y raros de `C`, `C/Privado`, los fondos rotos, los catálogos rotos, el centro de
  control roto, `S/Prueba-Shell`, la apariencia mala de Ana, la transacción de Paq cortada y su cerrojo, el registro casi
  lleno, los programas de prueba de `Programas/` y lo de prueba del cajón de la caja Amiga (ejecutables, bibliotecas,
  ADF, iconos). Y no estropea el disco (el daño de A10): sale sano. Al hacerlo comprueba que no queda nada de la lista
  (`USO_FUERA`) y que la comprobación del disco sale limpia.
- Se queda, de momento: las cuentas de Ana y Carla con sus claves de prueba (parte 2, `Home:`), el repositorio de Paq de
  pruebas (no hay otro) y `C/` como Home provisional.
- Comprobado en QEMU (x86, 1920x1080): entra Ana, el menú enseña 18 programas (el Shell y 17 del AmigaOS) y abre
  HippoPlayer. El disco de las pruebas sale igual que antes (mismo árbol con `ver`).
- Sin hacer: el de ARM. Su imagen de usar (`virt-uso`) arranca con el disco de las pruebas (`DISCO_NVME`), que comparte con
  ellas; hace falta un disco suyo.

### 2026-12-04: el Workbench y el explorador, con el Home: de verdad (S44, parte 2a)

- Lo decidió el usuario (S44, la parte 2 entera). El Workbench y el explorador ya no se ceden el cajón `C` como `Home:`:
  `sesiones`, al entrar la persona, les da la raíz de su volumen cifrado (`home_entrar`, con la orden nueva `VOL_RAIZ` del
  servicio de archivos, hermana de `RAM_RAIZ`: solo si el volumen está abierto y es de esa persona). Al salir, el volumen
  se cierra y la raíz deja de valer.
- Antes de entrar no tienen `Home:`. El Workbench mira lo de `Home:` (que ".." no sube, que no enseña los nombres con
  '|') cuando entra la persona; el explorador espera a tener `Home:` para sus comprobaciones y su papelera (lo mira cada
  segundo; antes las hacía a los 40 s).
- El disco de las pruebas lleva en el volumen de Ana lo que usan de su casa (fondos, `Privado`, los tres ficheros
  grandes, el nombre raro), con `poner`, que ahora copia una carpeta entera con sus permisos. El disco crece 3 MB.
- `hostil` espera hasta 30 s (antes 5) la respuesta a su acción de administrador: con los tiempos nuevos del arranque,
  en x86 `guardian` tenía delante la pregunta de `pide`, que contesta el guion.
- Comprobado: `make -C kernel arranque-virt` y `arranque-x86` pasan enteras (con la comprobación del disco). Una pasada
  de ARM se quedó en el desplegable de Ajustes (la ventana de GadTools encima justo antes del clic); la siguiente pasó.
- Falta (2b a 2d): el centro, el dock, la máquina de la caja y el fondo siguen con `C`; `C` sigue llevando lo de Ana.

### 2026-12-04: el centro, el dock y la máquina de la caja, fuera de C (S44, parte 2b)

- Lo decidió el usuario (S44, la parte 2 entera). El aspecto de las cajas pasa de `C/Prefs/cajas` a
  `ENV:Escritorio/cajas`, y la ROM de la máquina de `C/Prefs/Env-Archive/Amiga/maquina` a `ENV:Amiga/maquina`; los dos
  se guardan en `ENVARC:` por `sesiones`. Antes de entrar nadie, como en las pruebas de Apariencia, se quedan en uso
  sin guardarse.
- `sesiones` da al centro el `Home:` de verdad al entrar, como al Workbench y al explorador (`RECIBEN_HOME`): las ROM de
  `Home:Amiga/ROM` y los temas de iconos de `Home:Iconos` salen de ahí.
- El dock no leía nada de `C`. Su raíz pasa a un cajón suyo vacío, `Estado/Servicios/dock` (sin raíz no hay alta).
- La máquina de la caja la lanza el kernel antes de que entre nadie, y solo en las imágenes de prueba. Su raíz pasa a
  `Estado/Servicios/caja-maquina`, que hace de su `Home:` hasta que la lance `sesiones` como la persona; el disco de
  `arranque-virt-amiga` pone ahí la ROM y el ajuste.
- Falta (2c): el centro sigue con `C` para la lista de fondos, el fondo elegido y el panel del monitor, que van con el
  fondo.

### 2026-12-04: el fondo y lo que le quedaba al centro, fuera de C (S44, parte 2c)

- Lo decidió el usuario (S44, la parte 2 entera). `sesiones` da el `Home:` de verdad también al fondo. Un fondo por su
  nombre se busca en `Home:Fondos` y, si no está, en `SYS:Fondos`. Antes de entrar nadie vale el ajuste de fábrica,
  `SYS:Prefs/Env-Archive/Escritorio/fondo`; ya no hay `Prefs/fondo`.
- El centro lista los fondos de los dos sitios; lo que se elige en Apariencia lo apunta el fondo en `ENV:` y el centro
  lo guarda en `ENVARC:`. El panel del monitor pasa a `ENV:Escritorio/monitor`.
- El centro y el fondo tienen un cajón suyo vacío como raíz (`Estado/Servicios/centro` y `fondo`).
- En el disco de las pruebas, los fondos de prueba van a `SYS:Fondos` y el de fábrica es `enorme.png` (las pruebas de
  Apariencia corren antes de entrar nadie); en la imagen de usar, `atardecer.png`. `DASHOS_PREFS` con `fondo=` o
  `cajas=` pone el de fábrica.
- `C/Fondos` y `C/Prefs` se quedan vacíos hasta la 2d, porque el guion del selector cuenta las filas de `C`.

### 2026-12-09: cada persona, con su usuario de Linux; sudo lo confirma un administrador de DashOS

Lo contó el usuario: en la caja Linux todo lo que se abría iba como root (los programas del agente y la terminal, que
salía como `root@caja`), y por eso VS Code no arrancaba (Electron no va como root sin `--no-sandbox` y se caía sin que
se viera nada). Lo que decidió: un solo Linux para todos (los paquetes, una vez), y cada persona de DashOS entra con su
usuario de Linux.

- **Quién está delante.** `sesiones` pone tras cada `LANZAR_LINUX` que pasa a la caja la persona: la de delante, o la
  que entra (en el de largo 0, al entrar). Su número, si la caja tiene su `Home:` (la caja es suya: hoy es de Ana, 1000,
  en `FICHAS` de `inicio`) y su nombre de cuenta. La caja se lo pasa al agente: "abrir <id> <uid> <usuario> <casa>", y
  al entrar alguien, "person <uid> <usuario> <casa>". El usuario de Linux es el nombre de cuenta en minúsculas.
- **El usuario de Linux** (`dashos-persona`, lo llama el agente, que sigue como root porque instala con pacman lo que
  pide Paq): el mismo número que en DashOS, su grupo del mismo número, su carpeta `/home/<usuario>` (con lo de
  `/etc/skel`: sus carpetas de usuario en `~/Home`) y `/bin/bash`, sin contraseña de Linux, en `audio` y `wheel`. Se
  crea la primera vez. Si el nombre ya es de otro usuario o grupo de Linux (`mail`, `http`...), el nombre con su número
  detrás. Si el número ya es de otro, no se abre nada y se dice en el registro.
- **Lo que se abre** (`dashos-como`): con `setpriv`, sin PAM (`runuser` abre una sesión de logind, que monta otra
  `/run/user/<uid>` encima). Su sitio en `/run/dashos/<uid>` (`XDG_RUNTIME_DIR`), con su bus de sesión de D-Bus (uno
  por persona), Wayland por el puente (`/run/wayland-0`, que ya era 0666), el sonido por el PipeWire del sistema y en
  su `~/Home`. Sin persona, el agente no abre nada: nada va como root. Firefox, con su perfil en su carpeta
  (`~/.mozilla/firefox/dashos`; el de root, en las pruebas de ARM, sigue en `/tmp/ff`).
- **El sonido**: PipeWire, WirePlumber y pipewire-pulse siguen como servicios del sistema, ahora con el grupo `audio` y
  `UMask=0007`: `/run/pipewire` es `root:audio` 0750, y las personas están en `audio`. pipewire-pulse deja su cajón
  `pulse` en 0700; su servicio lo pasa a 0750 al arrancar.
- **`~/Home`**: el aparato de virtio-fs dice que todo es de la persona de quien es la caja (`Ficheros::dueno`, nuevo en
  `caja_vmm::virtio::fuse`; antes, siempre `caja`, 1100), con su mismo número en Linux. La raíz del montaje es 0700:
  los demás usuarios del invitado no entran. `~/Home` es `/mnt/Home` solo para esa persona; para otra no se pone (la
  caja solo tiene el `Home:` de su dueña: S47, tarea 4, sin hacer).
- **sudo** (paquete `sudo`): no pide una contraseña de Linux. Su PAM (`/etc/pam.d/sudo`) lanza
  `/usr/local/lib/dashos/sudo-pregunta` con `pam_exec`, que escribe "sudo <número> <usuario>" en hvc1 (con el cerrojo
  `/run/dashos/hvc1.lock`, para no mezclarse con las listas del agente). La caja lo pide a `sesiones` como una tanda
  de una acción, `linux-sudo <usuario>` (solo la puede pedir la caja Linux): `guardian` pide la contraseña de un
  administrador de DashOS, como Paq al instalar en Linux. La respuesta vuelve al agente ("sudo-yes" o "sudo-no"), que
  la deja en `/run/dashos/sudo/<número>` (solo de root), y `sudo-pregunta` acaba con ella. La contraseña no pasa por
  Linux ni por la caja. Cada vez (`timestamp_timeout=0`). Root no tiene contraseña (`*`, la de serie), así que `su`
  no sirve; hvc1 es solo de root (0600).
- El usuario `caja` (1100) y `como-caja` siguen para las pruebas de los programas grandes (`prueba-code`,
  `prueba-chrome`...), que los abren desde la terminal de root de ARM, no desde el agente.

Probado en la máquina de x86 (KVM, la imagen de `temas.sh` con `linux:code-oss` también en el dock): entra Ana, foot
desde el dock sale como `ana@caja:~/Home` (`whoami`: ana; `id`: 1000, en audio y wheel), `~/Home` es suyo
(`drwx------ ana ana`, con Linux y Descargas dentro), `pactl info` como ana habla con el PipeWire del sistema;
`sudo pacman -Sy --noconfirm code` abre la ventana de `guardian` ("caja-linux pide... Let ana run one command as root
(sudo) in the Linux box"), con la contraseña de Ana pacman instala VS Code, y desde el dock (`linux:code-oss`: el
`.desktop` del paquete `code` de Arch se llama así) VS Code abre su ventana como ana.

Lo que queda: con otra persona delante (U6), la caja sigue siendo de Ana (sus ventanas no se ven, y `sesiones` no
pregunta las tandas de un programa cuya sesión está detrás), así que de verdad solo la usa su dueña.
