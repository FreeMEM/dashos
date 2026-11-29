# La caja Amiga en Linux: plan y bitácora

Encargo del usuario (2026-11-28, por jefe-dash): la caja Amiga de DashOS como programa de Linux, en x86-64 y AArch64.
Es el "WINE de AmigaOS": ejecutar en Linux programas 68k de otros sin emular el Amiga entero. Las bibliotecas son
las nativas de la caja (exec, dos, intuition...) y el 68k corre en el JIT: Emu68 en ARM, RelevoJIT en x86. En Linux,
siempre little-endian.

No confundir con `caja-linux/`, que es lo contrario: la máquina virtual de Linux dentro de DashOS.

Rama `amiga-en-linux`, worktree `.worktrees/amiga-en-linux`, desde `origin/main` (4d7cea5b). Emu68 en un clon
propio, `third_party/Emu68` del worktree, con los parches de `patches/emu68/`.

## Decisiones

- **Capa de plataforma** (acordado con las sesiones de DashOS): una interfaz en C y un trait de Rust, con dos
  versiones, `dashos` y `linux`. Cubre memoria (crear, proyectar, W^X; en Linux, memfd y dos mmap), hilos, reloj,
  consola, ficheros, ventanas, sonido y fallos (en Linux, `sigaction` de SIGSEGV y `ucontext`, que rellenan el
  `marco_fallo` de `caja/fallo_a64.h`).
- **La página 0 del 68k en Linux** (L1, 2026-11-28). Linux no deja proyectar nada por debajo de `vm.mmap_min_addr`
  (64 KB de serie) sin ser root. La caja de DashOS ya pone la RAM del 68k desde $100000; en los primeros 4 GB solo
  tiene, además, la página 0 (4 KB de solo lectura, ExecBase en la 4). Así que no hace falta que el JIT sume una base
  a cada acceso:
  - **ARM (Emu68):** las direcciones del 68k siguen siendo direcciones del proceso. La página 0 va a una copia de
    solo lectura en $10000 (por encima de `mmap_min_addr`, y en la caja no hay nada entre $1000 y $100000). El JIT
    desvía allí, al traducir, las lecturas con dirección absoluta (`move.l 4.w,a6`): parche
    `0018-pagina0-en-linux.patch`, con `DASHOS_PAGINA0`. Las que llegan por un registro (`move.l (a0),d0` con A0 = 4,
    o un puntero nulo) dan SIGSEGV, y el manejador las imita sobre la copia con `decodifica()` de `caja/fallo_a64.h`.
    Una escritura en la página 0, o un acceso a lo demás de los primeros 64 KB, es un fallo del programa, como en
    DashOS.
  - **x86 (RelevoJIT):** sabe sumar una base (`[base + dirección]`, `relevo_config.memory`), pero no hace falta: en
    Linux se queda como en DashOS, con base 0 (`RELEVO_OPT_BASE_ZERO`) y las direcciones del 68k como direcciones del
    proceso. La página 0 ya es una página "del anfitrión" en `motor_relevo.c` (cada acceso llama a `pagina_leer`):
    en Linux, `pagina_leer` lee la copia de $10000 en vez de la dirección 0. Es una línea en `motor_relevo.c`, para
    después de K8. Sin cambios en el JIT.
  - **Las bibliotecas nativas** pasan todas por `MemoriaCaja::sitio` (`pegamento/src/memoria.rs`), que ya lee y
    escribe la página 0 por su proyección de escribir (por encima de 4 GB). No cambian.
  - Así, en las dos arquitecturas, el C de la caja sigue usando las direcciones del 68k como punteros.
  - **El programa de Linux no puede vivir en los 4 GB bajos** (los usa el 68k): se enlaza por encima, como la caja de
    DashOS, y lo que pida al sistema (montones, pilas, el código traducido) va también arriba, con `MAP_FIXED_NOREPLACE`.

## Tareas

- [x] L1 **El escollo de la página 0** (2026-11-28). Probado en `jit-host` (`make ORDEN=le PAGINA0=1 run`, también en
  big-endian): ver la bitácora.
- [x] L2 **La capa de plataforma en la caja de DashOS** (2026-11-28). L2a, el C de `caja.c` (`plataforma.h`,
  `plataforma_dashos.c`); L2b, el trait `Plataforma` del pegamento y la opción `dashos`; L2c, los motores (tras K8).
  Solo `plataforma_dashos.c` llama al kernel de DashOS.
- [x] L3 **La caja como programa de Linux** (2026-11-28): `make -C caja linux` (AArch64) y `make -C caja linux-x86`;
  `caja-amiga [-v] programa [argumentos]`.
- [x] L4 **Ficheros de Linux** (2026-11-28): `Linux:` (la raíz, de arranque; el programa empieza en el directorio
  actual), `Caja:` y `SYS:` (el cajón de la caja). Pruebas: `caja/pruebas_linux/prueba.sh`.
- [x] L5 **Ventanas y sonido.** L5a, las ventanas por Wayland (2026-11-28), hecho; el teclado, comprobado (con
  ydotool); el ratón, con el compositor de mentira. El sonido de ahi.device y audio.device (2026-11-28), por el
  servidor del escritorio (el protocolo de PulseAudio, que habla PipeWire), sin libc: ver la bitácora. El de Paula
  (los chips, ProTracker) es de dashos-2f (M6).
- [~] L6 **Lo que falta para usarla de verdad.** Hecho: `Input()` desde la entrada estándar, Ctrl-C (SIGINT), las
  rutas de Linux en los argumentos, `$CAJA_AMIGAOS` y los segmentos a 64 KB (para Asahi; sin probar allí). Falta: medir
  en un ARM de verdad y probar en un Linux de AArch64 de verdad; el ratón, sin comprobar.

## Bitácora

### 2026-11-28: L1, la página 0

`jit-host` ya es Emu68 como programa de Linux (sin libc, con qemu-user). Con `PAGINA0=1` (directorio
`build-le-p0` o `build-p0`):

- `jit-host/pagina0.c`: el manejador de SIGSEGV (con `rt_sigaction` a mano, el `ucontext` de arm64 desde el byte 176)
  y la copia de la página 0: un memfd de 4 KB, de solo lectura en $10000 y de escritura en $3800000000.
- La prueba P0 de `host.c`: `move.l 4.w,d0`, `move.l $4.l,d1` y `movea.l 4.w,a6` (desviadas al traducir);
  `move.l (a0),d2`, `move.w 2(a0),d3`, `movem.l (a0),d4-d5` (un LDP) y `move.l (a1),d6` con A1 = 0 (por el
  manejador: 4 fallos). Todo bien, en little-endian y en big-endian. Con `PRUEBA=-w`, `move.l d0,4.w` acaba con
  "escritura en la página 0" y el código 3.
- Medida en qemu-user (en un PC x86, así que solo vale para comparar): 3 ns por vuelta con la lectura absoluta, 2,1 µs
  con la que falla. Las lecturas de la página 0 por registro son raras (punteros nulos, sobre todo), así que el fallo
  basta. Falta medirlo en un ARM de verdad.
- RelevoJIT: `make test` y `cargo test` de `~/Projects/RelevoJIT` (main, 42fe7e6) pasan; sus pruebas dan la memoria
  con `malloc`, en una base cualquiera, y comparan el JIT con el intérprete.
- `make comparar` (sin `PAGINA0`) sigue igual: el parche 0017 no cambia nada sin `DASHOS_PAGINA0`.

Acuerdos para L2 (2026-11-28):

- dashos-2f no toca ahora `caja.c` ni `pegamento/`. K7 (rama chips-k7) cambia `motor_emu68.c` y `fallo_a64.h`, y
  quizá una línea de `caja/Makefile`. K8 tocará `motor.h`, `motor_emu68.c`, `motor_relevo.c`, quizá
  `pegamento/src/chips.rs` y la función `chips()` de `caja.c` con su prueba 4b. **`pegamento/src/chips.rs` no se toca.**
  Al unir K7 parte `fallo_a64.h`: `caja/fallo_a64_decodifica.h` tendrá `decodifica()`, `struct acceso` y
  `marco_fallo`, sin los chips. Avisará entonces y al cerrar K8.
- dashos-ec tiene en su rama pi5-instalador (sin subir) `medir_u7` en `caja.c`, que escribe la línea "medida U7" (la
  usa la imagen de diagnóstico de la Pi 5). Al unir con la capa de plataforma, esa línea tiene que seguir saliendo;
  dashos-ec se ofrece a resolver el choque.
- RelevoJIT y la caja de x86: nadie los lleva (dashos-x86 está cerrada). jefe-dash da vía libre con condiciones:
  `caja-x86`, `arranque-virt` y `arranque-virt CAJA_ORDEN=le` siguen pasando y `motor_relevo.c` no se toca hasta K8.
  L2 empieza cuando union-chips (K6, que cambia `caja.c`) llegue a main; avisa jefe-dash.

Pendiente de L1: `FALLO_INC` apunta a `caja/`, pero `caja/fallo_a64.h` aún no está en main (llega con union-chips,
de dashos-2f). Hasta entonces, `make PAGINA0=1 FALLO_INC=<dir con fallo_a64.h y un motor.h>`.

### 2026-11-28: L2a, la capa de plataforma en C

Rama traída a `origin/main` con union-chips (786eb010). `jit-host` con `PAGINA0=1` compila ya con el
`caja/fallo_a64.h` de main y P0 sigue bien.

- `caja/plataforma.h`: la interfaz (consola, reloj, dormir, memoria, hilos, la página 0 y `plat_hay_memoria` para la
  comprobación de S28). `caja/plataforma_dashos.c`: `caja_sc` y todo lo que llamaba al kernel desde `caja.c`, sin
  cambiar el orden de las llamadas. `caja.c` ya no tiene ninguna llamada al kernel; `motor_emu68.c` y
  `motor_relevo.c` siguen con `caja_sc` (declarada en `caja.h`) hasta K8.
- Compila en ARM (be y le) y en x86. Pruebas: `caja-x86` BIEN; `arranque-virt CAJA_ORDEN=le` BIEN entero (155
  "bien" de la caja, el sonido sin chasquidos); `arranque-virt` (be) BIEN salvo el sonido (89 chasquidos, con el PC
  a carga 4-6, como en REVISION_LOOP del 12/11); la caja, igual: 155 "bien", ningún "MAL".
- Ojo para la próxima vez: no editar el árbol mientras corre una prueba que compila desde él. La primera referencia
  de `arranque-virt` sobre main se mezcló con el cambio a medias y no vale.
- dashos-2f ha separado el decodificador en `caja/fallo_a64_decodifica.h` (rama chips-blitter, d2383bb9, sin subir).
  Cuando llegue a main, `jit-host/pagina0.c` lo incluye a él y deja de definir los `caja_chip_*` de mentira. K7 toca
  también `caja.c` (la medida tras chips.exe), `programas.S` y `caja/Makefile` (`trampolin_a64.o`): habrá choque
  pequeño con L2a al unir. En Linux, el marco de la señal guarda y repone los registros q, así que el manejador de
  SIGSEGV puede usar la FPU.

### 2026-11-28: L2b, L2c, L3, L4 y L5a

Rama traída a `origin/main` con la fase 1 de los chips (ddc95f84, PR #17). El parche de la página 0 pasa a
`0018-pagina0-en-linux.patch` (el 0017 es el plazo de los chips); los 18 se aplican sobre el clon. `jit-host/pagina0.c`
usa `caja/fallo_a64_decodifica.h` y su regreso de la señal va en ensamblador suelto (GCC ignora `naked` en AArch64).

- **L2b.** `pegamento/src/plataforma.rs`: el trait `Plataforma` (reloj, hora, dormir, consola, salida del programa,
  final), con `Dashos` (el crate de siempre) y `Linux` (las `plat_*` de C). La opción `dashos` (por defecto) trae el
  crate `dashos` y sus servicios; sin ella, los módulos de `src/linux/`.
- **L2c.** `motor_emu68.c` pide a la plataforma el código traducido (`plat_codigo`, `plat_codigo_wx`) y el manejador
  de fallos (`plat_fallos`); la entrada en ensamblador de los fallos de DashOS pasa a `plataforma_dashos.c`.
  `motor_relevo.c`: `plat_dormir`, y `pagina_leer` lee la página 0 por `PAGINA0_RW` (ahora en `caja.h`).
- **L3.** `plataforma_linux.c` (mmap con `MAP_FIXED_NOREPLACE`, memfd, clone y futex, SIGSEGV con el `marco_fallo`
  desde el `ucontext` y el ESR de `__reserved`), `caja_linux.c` (incluye `caja.c` tal cual; sus pruebas del arranque
  las quita `--gc-sections`), `entrada_linux.S`, `programas_linux.S`. Lo que escribe el programa, a la salida estándar;
  lo que dice la caja, a la de errores con `-v`.
- **L4.** `pegamento/src/linux/archivos.rs` y `sys.rs`: `SistemaArchivos` con descriptores (openat, pread, pwrite,
  getdents64, statx...). No es una jaula: los enlaces simbólicos llevan adonde apunten, como en cualquier programa del
  usuario. Linux no guarda los bits ni los comentarios del Amiga.
- **L5a.** El compositor de la caja ya hablaba Wayland estándar: su transporte pasa a `transporte.rs` (DashOS, el
  canal de siempre) y `linux/transporte.rs` (el socket, con SCM_RIGHTS, y los búferes en memfd).

Comprobado: `prueba.sh` 12 BIEN (saludo.exe y cajones.exe, en x86-64 nativo y en AArch64 con qemu-aarch64);
texto.exe, interp.exe y listas.exe de Dash dan su salida; ventana.exe abre y dibuja su ventana en niri, en las dos
cajas. Las cajas de DashOS (be, le y x86) compilan en cada paso. `arranque-virt` (be) BIEN con L3; la tanda entera
con L5a, abajo. No comprobado: ratón y teclado en las ventanas de Linux; el coste del fallo de la página 0 en un ARM de
verdad; la caja de AArch64 en un Linux de verdad (solo qemu-user).

Para las capturas de ventanas sin tocar el portapapeles: niri no da la posición de las ventanas en mosaico, así que se
pone flotante la de la caja (`niri msg action move-window-to-floating --id N` y `move-floating-window -x 200 -y 200`) y
`grim -g` captura solo su rectángulo.

### 2026-11-28: L6, y programas de AmigaOS 3.9

- **L6a.** `Read(Input())` lee la entrada estándar (de UTF-8 a Latin-1); Ctrl-C llega como `SIGBREAKF_CTRL_C` (al
  tercero sin atender, la caja acaba con 130). **L6b.** Un argumento que es una ruta absoluta de Linux y existe pasa a
  `Linux:...`, entre comillas si lleva espacios; lo que el programa escribe y ya es UTF-8 sale tal cual. **L6c.**
  `$CAJA_AMIGAOS=<carpeta>` monta un AmigaOS del usuario como en DashOS (`montar_amigaos_en`). Los segmentos de la caja
  de AArch64 van a 64 KB y el memfd de la página 0 mide 64 KB (Asahi: sin probar).
- `prueba.sh`: 24 BIEN, 0 MAL, en las dos cajas. A mano: `teclas.exe` en niri con ydotool (con `wtype` no vale: sube
  su propio mapa de teclado, y la caja traduce los códigos estándar sin mirarlo, como en DashOS). Antes de teclear se
  mira que el foco sea de la caja.
- **Programas de otros: los comandos de `C:` de un AmigaOS 3.9** (el del usuario, que ya usa la demo de DashOS),
  con `CAJA_AMIGAOS` o un `SYS:` con enlaces a sus Libs. Van: Version (carga `version.library` de disco), Avail, Type,
  Assign, Info, MakeDir, Copy y Protect. No van, por huecos de la caja que son también de DashOS (no de Linux):
  - `dos.library`: `MatchFirst("")` da 205 (en AmigaOS es el cajón actual) y `MatchNext` no está: Dir, List, Search,
    Delete y Rename (los de patrones). `DateToStr` no está: Date.
  - `exec.library`: `Supervisor` y `CacheControl` no están: Cpu (en x86 cae después en la dirección $F; en ARM acaba).
  - `icon.library`: la rechaza ramlib (su `Init` llama a lo privado de exec; hace falta una nativa): Calculator.
  - Status y Which acaban con 20 (sin mirar).
- `arranque-virt` (be) con todo hasta L5a: la caja, 158 "bien" y ningún "MAL"; solo faltó el intermitente de
  "[ram] Ana: avisos hostiles" (el del servicio de archivos, de `X86_LOOP.md`), que no es de la caja.

### 2026-11-28: los huecos de dos y exec, e icon.library (pedido por jefe-dash: nadie lleva dos ni exec)

Todo comprobado contra el oráculo (FS-UAE con el Kickstart 40.68, `tools/emu_run.py` de Dash): pruebas nuevas en
`pruebas68k/` (`dosasl.c`, `patron.c`, `formato.c`, `supervisor.c`, `icono.c`), cuya salida guarda
`pruebas_linux/*.esperado` y compara `prueba.sh` (36 BIEN en las dos cajas). La caja de Linux es la forma más rápida
de probar las bibliotecas: segundos, frente a los 15 minutos de `arranque-virt`.

- dos: `MatchFirst("")` (el cajón actual, con el nombre vacío) y `APF_DODIR`/`APF_DIDDIR` (entrar en los cajones:
  dentro sale todo, case o no); `DateToStr` (los cuatro formatos y `DTF_SUBST`); `ParsePattern` con el patrón
  analizado de AmigaOS (las marcas `P_*`: Search lo arma a mano y Rename usa el búfer como nombre); `GetDeviceProc`
  mínimo (Delete). exec y dos: `%x` en mayúsculas en `RawDoFmt` y `VPrintf`.
- exec: `Supervisor` (la función en modo supervisor hasta su `RTE`: `caja_ejecutar_68k` con el modo 2, un marco de
  formato 0) y `CacheControl` (un CACR de mentira).
- icon.library nativa V40 (`pegamento/src/icono.rs`). La guardia de ficheros (S28) pregunta en Linux por `/dev/tty`;
  sin terminal, niega; `CAJA_AMIGA_PROTEGER=no` la quita.
- La caja de Linux, en hora local: `/etc/localtime` (TZif y su regla POSIX), sin libc; igual que `localtime_r`.
- De AmigaOS 3.9 van ya Dir, List, Date, Search, Rename, Delete ALL, Cpu ("68040 68882") y la Calculator. Falta: los
  signos × y ÷ en la letra topaz de la caja (salen como cuadrados).

### 2026-11-28: cae el programa, no la caja; y Supervisor()

Pedido por jefe-dash, en este orden; la decisión, también en `docs/diseño/S28-malware-amiga.md`.

1. **Cae el programa, no la caja.** Con `Supervisor()` dado, `residente.c` (S28) tumbaba la caja entera en
   `arranque-virt` y `caja-x86`: su código vuelve con RTS y el 68k salta fuera de su memoria. Ahora un programa que sale
   de su memoria cae solo él: en ARM, el commit "DashOS 0019" de Emu68 (no traducir un PC fuera de la memoria del 68k: la caja lo
   lleva a `PARADA68K` y lo corta) y el manejador de fallos siempre puesto (los accesos del código traducido: la carga da
   0, el guardado no se hace, se corta); en x86, RelevoJIT ya daba un error de bus, y `pagina_leer` y `pagina_escribir`
   ya no salen de la página 0. Prueba hostil `pruebas68k/perdido.c` (salta, lee, escribe, pila, cero) en la prueba 9 de
   `caja.c` y en `prueba.sh`. No toca el kernel.
2. **Supervisor().** Dado. El corte entra por el vector 31, que `residente.c` cambia: antes de cortar, la caja vuelve a
   poner sus vectores y su VBR (ARM). `residente.c` espera ahora que su código de Supervisor corra una vez, en
   supervisor dentro de la caja (no es un logro), y que caiga el programa. Cpu de AmigaOS 3.9 va en las dos cajas.

Lo que se vio por el camino: el `DateToStr`, el `ParsePattern` y lo demás de dos y exec pasaron `arranque-virt` BE con la
caja entera bien (158 "bien"); falló solo una línea del escritorio ("[sesiones] barra lanza Programas/guarda"), con otra
sesión corriendo QEMU a la vez.

Con dashos-2f y jefe-dash (2026-11-28): `third_party/Emu68` es ya un submódulo (la rama `dashos` de la bifurcación, PR
#19). El 0019 va como commit "DashOS 0019-pc-fuera-de-memoria" (d410ba6, encima de 07d4c94), y esta rama mueve el
puntero a él; el parche suelto, fuera. El código del submódulo es igual que el del clon con los 19 parches.

### 2026-11-28: el ratón, más programas de otros, y amiga-apps traída

Pedido por jefe-dash: el ratón en las ventanas de Wayland y más programas de 68k de otros (los C: de 3.9, MUI y un
juego de sistema), apuntando los huecos. Después, llevar a main la rama `amiga-apps` (del 18-nov, parada, de otra línea).

- **El ratón**: `pruebas_linux/compositor_falso.py`, un compositor de Wayland de mentira para las pruebas (no toca el
  escritorio): clics, fotos de la primera ventana, de la última o de todas, y aviso de cada ventana nueva.
- **Los C: de 3.9** (barrido de 38 órdenes): dos con StrToDate, ReadItem (con `CSource` y desde la línea de
  argumentos), MaxCli, FindCliProc, FindSegment, ReadArgs con nombres vacíos, VFWritef (los formatos de BCPL) y
  AddBuffers; las asignaciones `C:`, `S:`, `L:` y `LOCALE:`. Oráculo: `dos2.c` y `dos3.c`. Van Break, Setdate, Status,
  Wait, Eval, Version de una biblioteca y los de antes.
- **Un juego de sistema**: AMines (1992) se juega (DrawImage, DrawBorder y PrintIText; oráculo `imagen.c`).
- **MUI**: commodities.library nativa (`comodidades.rs`; oráculo `cx.c`). MUI 5 arranca: MUI-Demo y AmigaAMP 3 abren sus
  ventanas y atienden los clics. ramlib busca por nombre una biblioteca que se añade a mano y devuelve otra base desde
  su `Init` (la mathieeedoubtrans de 3.9; oráculo `ramlib2.c`).
- **Para cazar huecos**: `CAJA_AMIGA_TRAZA=1` (las llamadas a dos), `=todo` (también exec, con el nombre de lo que se
  abre); y la de amiga-apps, `ENV:traza-amiga` (por tarea, todas las bibliotecas).
- **amiga-apps**: su trabajo sin guardar, en un commit en su rama; sus 9 commits, en la rama `amiga-main` con cherry-pick.
  DrawImage y PrintIText, los de esta rama (los suyos no daban lo del oráculo); icon.library, la suya (con
  workbench.library), arreglada para el oráculo `icono.c`. Su red (bsdsocket) y su sonido (AHI y audio.device) van por
  servicios de DashOS: en Linux, sin servicio de momento (`linux/red.rs`, `linux/sonido.rs`). asl, CIA, console/input y
  mathffp valen en las dos.

Huecos que quedan (de lo visto):

| Hueco | Lo pide |
|---|---|
| ~~La red de la caja de Linux (bsdsocket sobre zócalos de Linux)~~ hecha (2026-11-28, abajo) | Tachyon, Hangar |
| ~~El sonido de la caja de Linux~~ el de AHI y audio.device, hecho (2026-11-28, abajo); el de Paula, de dashos-2f (M6) | AmigaAMP, ProTracker |
| ~~Los sucesos de entrada por commodities (las teclas de los filtros)~~ hechos (2026-11-28, abajo); falta lo de Exchange (las órdenes a los brokers) | MUI (su tecla de mostrar), Exchange |
| ~~La datatypes.library 44.47 de 3.9 no abre sin `AddDatatypes` antes~~ con el arranque (`S:Caja-Startup`), abre (2026-11-29, abajo) | AmigaAMP con el sistema de 3.9 |
| ~~Las secuencias de escape de MUI en los textos salen como cuadrados~~ eran el espacio duro: arreglado con los 24 glifos (comprobado otra vez el 2026-11-28) | MUI-Demo |
| ExtendFont, StartNotify, screennotify.library | diskfont de 3.9, AmigaAMP, MUI |
| ~~El guion de entrada de `Execute`~~ hecho (2026-11-28, abajo); faltan las redirecciones y las órdenes internas del Shell | Execute |
| ~~Los comentarios (Filenote)~~ y ~~MakeLink~~ (los duros), hechos (2026-11-28, abajo) | MakeLink, Filenote |
| ~~`DoPkt`, workbench.library de disco~~ hecho (2026-11-28, abajo) | Owner, xadList |
| ~~Los ficheros de Linux sin `x` salen sin la "e"~~ hecho (2026-11-28, abajo) | Which |

Las escenas de amiga-apps en la caja de Linux (`pruebas_linux/escenas.sh`, con `CAJA_AMIGAOS` el AmigaOS del usuario con
los programas; en x86 con RelevoJIT y, algunas, en ARM con Emu68 por qemu):

| Escena | x86 (RelevoJIT) | ARM (Emu68) |
|---|---|---|
| juegos | AMines se juega; AmiMineSweeper (Blitz) pinta en el chipset y no se ve | - |
| forja, hangar, tachyon | abren sus ventanas (sin red: Tachyon dice el error) | - |
| amp | no abre en la escena (con el sistema de 3.9 y su datatypes 44.47); a mano, con la 47.3, sí | - |
| pt (ProTracker) | abre su pantalla entera (640x480, "PT4.1 RTG"), con los chips de M6 (PR #30); no falta nada | sin probar desde M6 |
| dopus | abre su escritorio (SYS, Caja, Linux), una barra de botones y un lister ("DOS error: device (or volume) is not mounted"); solo faltan bibliotecas de disco que no están instaladas | sin probar desde M6 |
| lw (LightWave) | cae por la excepción 11 (instrucciones de la FPU: RelevoJIT no la tiene) | no cae, pero no abre ventana |
| octamed | escribe en la página 0 y cae | igual |
| musica (HippoPlayer) | abre, carga mod.Elysium y suena por Paula con los chips de M6b (PR #32); los botones salen sin letras | sin probar |
| multiview, modeler, cia, red | sin ventana en el tiempo de la escena | - |

Lo que es del motor (la FPU de RelevoJIT) y de los chips en Linux (CIA, la salida de Denise a una ventana) va a quien
los lleva (dashos-x86, dashos-2f).

Después (mismo día), cada cosa con su prueba del oráculo: StartNotify y EndNotify (`notify.c`, en RAM:), ExtendFont y
StripFont (`fuente2.c`), ScalerDiv y BitMapScale (`escala.c`; la diskfont de 3.9 escala fuentes), `RAM:` en la caja de
Linux (el volumen "Ram Disk" sobre `$XDG_RUNTIME_DIR/caja-amiga-ram`) y 24 glifos más en la topaz de la caja (el espacio
duro, que MUI pone por los tabuladores: eran los cuadrados de MUI-Demo; × ÷ de la Calculator). Muchos "falta:
X OpenLibrary" de las escenas (screennotify, bitmap.image, texteditor.gadget...) no son de la caja: son bibliotecas de
disco que no están instaladas en ese AmigaOS (screennotify, puesta a mano, carga bien).

Y `RunCommand`, `SystemTagList` y `Execute` (`sistema.c` con `eco.exe`): la orden en anidado, en la tarea que llama,
con su pila y sus argumentos (`pegamento/src/ordenes.rs` y `Continuacion::DeLaCaja` de exec); con `SYS_Asynch`, en un
proceso aparte (Forja lanza así una extensión al arrancar: en anidado se quedaba esperando). Y `MakeClass` con su
tamaño como UWORD (`clase.c`; Directory Opus pone basura en la mitad alta de D0).

Por el camino, arranque-virt BE pilló un fallo mío: las asignaciones `C:`/`S:` sobre `Caja:` dejaban a guion.exe (la
prueba de malware de S28) escribir `S:Startup-Sequence`. Ahora van solo en la caja de Linux.

Pendiente: el guion de entrada de `Execute` (no hay Shell), y la ROM ($F80000-$FFFFFF) que leen algunos programas
(Directory Opus): con los chips, de dashos-2f.

### 2026-11-28: la red de la caja de Linux

La bsdsocket.library nativa (`caja/bsdsocket`) ya pide la red al trait `Red`, que todo lo hace por sondeo. En Linux,
`pegamento/src/linux/red.rs` lo da con zócalos IPv4 que no esperan (las llamadas, a mano en `linux/sys.rs`, sin libc):

- TCP: `connect` que no espera; `fase` mira con `ppoll` y `SO_ERROR` (y `POLLRDHUP` para saber que el otro cerró). Un
  error de un envío o una recepción se guarda y es lo que dice `fase` después.
- Escuchar: la biblioteca pide varios oídos por puerto y gasta uno por entrada. En Linux, un zócalo que escucha por
  puerto, compartido por sus oídos (`SO_REUSEADDR`, en todas las direcciones); se cierra al soltar el último.
- UDP: un zócalo atado al puerto pedido o a uno libre, con difusión. `pendiente` cuenta 24 bytes de más por datagrama,
  como el anillo de DashOS que espera la biblioteca.
- Nombres: `/etc/hosts`; si no, una pregunta A al primer `nameserver` IPv4 de `/etc/resolv.conf`, por UDP, cada segundo
  hasta tres veces. `direccion_local`, la de salida hacia ese servidor (sin ruta, 127.0.0.1). `gethostname`, de `uname`.

Prueba: `red2.exe` contra `pruebas_linux/servidor_red.py` (eco TCP y UDP, y un cliente para el servidor de la caja), en
`prueba.sh` con las dos cajas. Sin oráculo: el Amiga de FS-UAE no tiene red; `red2.esperado` va escrito a mano.
`red_prueba.exe` (de amiga-apps) baja 4 MB de un servidor local y resuelve example.com por DNS, en x86 y en ARM.

Con los programas: Hangar baja su catálogo (4943 programas) y Tachyon carga páginas. aminet.net daba entonces "502 Bad
Gateway" (también a curl) y example.com, desde esta red, contesta sin cabeceras (curl: "Received HTTP/0.9"); Tachyon lo
dice bien. Con una página servida en local, la pinta.

Queda: IPv6 (la biblioteca es de IPv4), la pregunta por TCP si la respuesta viene truncada, y los dominios de `search`
de `resolv.conf`.

### 2026-11-28: el guion de entrada de Execute

`Execute(orden, entrada, salida)` con entrada: tras la orden (que puede ir vacía), una a una las líneas de la entrada
hasta su final. Lo que dice el oráculo (`pruebas68k/guion.c`, con `eco.exe`, que con FALLA acaba con 20): Execute espera
a todo y devuelve DOSTRUE; las líneas vacías y las de comentario no cuentan, y desde un `;` fuera de comillas hasta el
final de la línea es comentario (lo de antes queda tal cual, con su espacio); la que acaba con 10 o más dice "failed
returncode" y corta el guion; la última vale aunque no tenga salto; y la entrada no se cierra (no se puede borrar hasta
que la cierra el programa).

En `pegamento/src/ordenes.rs`: al volver cada orden, `acabada` lee la línea siguiente (`Dos::leer_linea`) y lanza la
orden con `Accion::Llamar`, sin volver al programa. Por el camino salió un fallo: una orden cargada y ejecutada dentro
de la misma llamada nativa podía encontrar en el JIT lo traducido de la anterior en esa memoria (excepción 4 al entrar).
Ahora, como ramlib, el JIT olvida lo traducido tras cargar la orden.

Falta del Shell: las redirecciones (`<`, `>`), sus órdenes internas (`If`, `Skip`, `CD`, `FailAt`...) y las variables.

### 2026-11-28: comentarios y protección en Linux; la ROM, a dashos-2f

Los comentarios y la protección del Amiga van en atributos extendidos de Linux (`user.amiga.comentario`, en UTF-8, y
`user.amiga.bits`). De Linux solo se toman, y solo se cambian, la lectura y la escritura del dueño. El resto va en el
atributo: archivado, puro, guion, residente, no borrar, grupo y otros, y si se quitó la "e". Un fichero de Linux sin
tocar sale como uno nuevo del Amiga (`----rwed`): antes salía sin "e" si no tenía la "x" de Linux (`Which`, el Shell),
y con los permisos de grupo y otros de Linux. Prueba del oráculo `notas.c` (SetComment, SetProtection, Examine,
ExNext). Con `C:Filenote`, `C:Protect` y `C:List` de 3.1 en la caja, el comentario y los bits se ven, y
`getfattr` los enseña en Linux. Donde no hay atributos de usuario, la protección es la de serie y comentar da error.

La ROM que leen algunos programas ($FFFFEC, Directory Opus): la hace dashos-2f en su M6, porque toca los motores. El
motor capturará las lecturas de $F80000-$FFFFFF y la caja contestará con un pie sintético (el tamaño en $FFFFEC y 40.68
en $F8000C); las escrituras irán al Enforcer. Si sale otra dirección de la ROM que lea un programa, se le pasa a
dashos-2f.

### 2026-11-28: el sonido de la caja de Linux

`pegamento/src/linux/sonido.rs`: la salida de ahi.device y audio.device nativos (`caja/sonido`) va al servidor de
sonido del escritorio por el protocolo nativo de PulseAudio (lo habla PipeWire con pipewire-pulse), a mano y sin libc,
por `$PULSE_SERVER` o `$XDG_RUNTIME_DIR/pulse/native`. El flujo se abre la primera vez que algo suena: `AUTH`,
`SET_CLIENT_NAME` y `CREATE_PLAYBACK_STREAM`, anunciando la versión 13 del protocolo (menos campos). Los datos salen
en paquetes al canal del flujo, nunca más de lo que el servidor pide (`REQUEST`); lo que el zócalo no acepta se guarda
y sale después, y la caja no espera nunca. `$CAJA_AMIGA_SONIDO` elige la salida del servidor (para las pruebas).

Lo que salió por el camino, con un cliente de prueba en Python que habla lo mismo:
- La mezcla pregunta `pendientes` antes que `hueco`: los `REQUEST` se tienen que leer en los dos, o el crédito no
  vuelve y la mezcla se para.
- Con `prebuf` (esperar algo antes de sonar), PipeWire no empieza con los 40 ms que la mezcla lleva por delante,
  aunque conteste que sí. Sin `prebuf` empieza enseguida, pero lo que llega tarde se tira: el sonido salía corto y
  con huecos. Ahora la mezcla va 100 ms por delante en Linux (`Sonido::poner_adelanto`, que DashOS no cambia) y el
  flujo pide 150 ms de búfer.

Prueba: `tono.exe` (un segundo de 440 Hz por `CMD_WRITE` de ahi.device) en `prueba.sh`, con las dos cajas. Crea una
salida nula de prueba, graba su monitor con `parecord`, mide la grabación (`medir_tono.py`: un segundo de 440 Hz y
sin huecos) y quita la salida al acabar. Sin servidor de sonido, se salta.

AmigaAMP no abría en su escena: escribía más allá de un nodo de listbrowser.gadget (la nuestra los daba de 32 bytes),
rompía la memoria de detrás (el Enforcer: `ListaRota` en el `FreeVec` siguiente) y, sin memoria, se cerraba. Con
nodos de 128 bytes abre sus ventanas (con la datatypes de 3.2; con la de 3.9, sigue el hueco de antes). Aún no carga
el MP3 que se le pasa ("no file") y algunos botones salen con letras raras: queda mirarlo. Así que el sonido aún no
se ha oído con un programa de verdad, solo con `tono.exe`.

### 2026-11-28: AmigaAMP, más cerca; la traza de dos con nombres

- `CAJA_AMIGA_TRAZA=1` enseña ahora, entre comillas, el nombre que llevan en D1 las funciones de dos que lo llevan
  (Open, Lock, LoadSeg, MatchFirst, GetVar...): `dos Open($268c68, $3ed, ...) = $b7963 "AmigaOS:Apps/Mods/acorde.mp3"`.
- `ENVARC:` (en un Amiga, `SYS:Prefs/Env-Archive`), en `Caja:EnvArc`, junto a `T:` y `ENV:` (solo en Linux): sin él, el `StartNotify`
  de AmigaAMP sobre sus preferencias fallaba.
- AmigaAMP abre sus ventanas, lee el MP3 y lo pone en su lista ("acorde --:--"), pero no se pone a tocar solo y el
  compositor de mentira solo hacía clics en la primera ventana (aquí, una tira sin título). Ahora `clic:X,Y@N` hace
  clic en la ventana N, y `escenas.sh` acepta `ESCENAS_ACCIONES`. Un clic en el segundo botón de la ventana principal
  llega, pero no se pone a tocar (los botones salen con letras raras y no sé cuál es reproducir). Queda mirarlo.

### 2026-11-28: MakeLink

`MakeLink(name, dest, soft)`: los enlaces duros. Lo que dice el oráculo en `RAM:` de 3.1 (`pruebas68k/enlace.c`): el
duro se hace, se lee por él y sigue tras borrar el original; Examine por un cerrojo lo da como fichero (-3). El blando
no está hecho (ERROR_NOT_IMPLEMENTED), y sobre un nombre que ya está, ERROR_OBJECT_EXISTS. La caja hace lo mismo: el
trait de ficheros tiene `enlazar` (de serie, no se puede), y en Linux es un enlace duro de verdad (`linkat` por
`/proc/self/fd`, que no pide privilegios). La guardia lo trata como crear (en el cajón) y como cambiar (el objeto): un
enlace a algo protegido dejaría escribirlo con otro nombre.

Lo que no puede salir igual, y la prueba no mira: ExNext da en el Amiga el enlace como tipo -4 y el original como -3,
y en Linux los dos nombres son el mismo fichero; y `RAM:` deja hacer un enlace de un cajón (aun dentro de sí mismo),
y Linux no.

De paso: `red2.exe` falló una vez en `prueba.sh`. Elegía un puerto libre P y daba por libres P+1 y P+2; si otro
programa tenía P+2 abierto, "un puerto cerrado" no lo estaba. Ahora busca un P con los tres libres.

### 2026-11-28: DoPkt y DeviceProc

`DoPkt(port, action, ...)` al puerto de un volumen (el de mentira de su `DosList`, que da DeviceProc). Como en la caja
no hay procesos que lleven los volúmenes, dos atiende las acciones más usadas con lo que ya tiene
(`dos/src/paquetes.rs`): IS_FILESYSTEM, FLUSH, CURRENT_VOLUME, LOCATE_OBJECT, FREE_LOCK, COPY_DIR, PARENT,
EXAMINE_OBJECT, EXAMINE_NEXT, DELETE_OBJECT, CREATE_DIR, SET_COMMENT y SET_PROTECT. D0 es el res1 y IoErr el res2; lo
demás da ERROR_ACTION_NOT_KNOWN, como un manejador que no lo entiende. Las acciones con nombre lo buscan desde el
cerrojo que dan. Por paquete, EXAMINE deja el nombre y el comentario de la FileInfoBlock en BSTR, como el manejador
(es Examine de dos quien los pasa a C): lo dice el oráculo. Y `DeviceProc`, la vieja, que no estaba: el puerto, y con
una asignación su cerrojo en IoErr. Oráculo: `pruebas68k/paquete.c`, en `RAM:`.

### 2026-11-28: Owner y xadList; AmigaAMP, parado

- Con el sistema de prueba de caffeine (`~/.cache/caffeine-prueba/sistema`): `xadList f.txt` lista ("unknown": no es
  un archivo comprimido, lo correcto). `Owner f.txt 0` manda un `DoPkt` con la acción 20000, que no es de AmigaOS (será
  de un sistema de usuarios como MuFS), y dice "packet request type unknown", como con un FFS que no la sabe. La
  workbench.library ya es la nativa (de amiga-apps).
- AmigaAMP: el MP3 está en su lista, pero no se pone a tocar. Probado: un clic en el segundo y en el cuarto botón de
  su ventana principal (las etiquetas salen con letras de una fuente de símbolos que no se carga; "fbb" y "aaf" serían
  "|<<" y ">>|", y "a" sería ">") y doble clic en la canción de la lista. Los clics llegan a la caja (el compositor
  manda enter, motion y button a esa ventana), pero AmigaAMP no hace nada. Pinta su propia carátula; puede que atienda
  el ratón de otra forma. Queda parado.

### 2026-11-28: los sucesos de entrada por commodities

Las teclas de las ventanas de la caja y lo que meta `AddIEvents` pasan por commodities (`comodidades.rs`, `suceso`):
por los brokers activos, en orden de prioridad, y por sus filtros activos que casen (`MatchIX`). De un filtro que casa,
un remitente manda un `CXM_IEVENT` con su identificador y una copia del suceso (`CxMsgData`), una señal señala a su
tarea y un traductor a nada se lo traga. Intuition guarda cada tecla (código del Amiga y calificadores) y la caja las
pasa a commodities tras atender al compositor (`CajaGrafica::tomar_sucesos`). Oráculo `cx2.c`, con la
commodities.library 45.2: con el broker apagado o el filtro apagado no llega nada; "alt" casa con los dos Alt; una
tecla al soltar no casa con "ctrl alt k".

Falta: lo tragado le llega igual a la ventana (intuition va antes que commodities), el ratón no pasa por commodities,
los traductores con sucesos y los objetos de usuario no hacen nada, y Exchange (sus órdenes a los brokers van por las
funciones privadas de la biblioteca). Sin probar con el teclado de verdad: el compositor de mentira no tiene teclado.

### 2026-11-28: por qué no abre la datatypes.library 44 de 3.9

Su `Open` llama a `FindNamedObject` de utility (no salía en la traza de exec: con `ENV:traza-amiga` sí, que ahora
vale también para el primer programa, no solo para los que se lanzan después) y, como no encuentra lo que busca, falla.
Lo que busca lo crea `AddDatatypes`, que en un Amiga corre la Startup-Sequence al arrancar ("AddDatatypes REFRESH
QUIET"). Comprobado con el sistema de prueba de caffeine (la 44.48, que dice 44.47 al abrirla): con `AddDatatypes`
antes, abre. Tarda unos 10 ms. La caja no tiene arranque, así que nadie lo corre. Queda decidir dónde lanzarlo.

`pruebas68k/abre.c`: abre la biblioteca que se le diga y dice su versión (para cazar huecos con bibliotecas de disco).

### 2026-11-29: el arranque de la caja de Linux (S:Caja-Startup)

Como la Startup-Sequence, y como el prefijo de WINE (idea de jefe-dash): si en el `SYS:` de la caja
(`~/.local/share/caja-amiga`, o `$CAJA_AMIGA_SYS`) está `S:Caja-Startup`, la caja lo pasa por `Execute` antes del
programa. `CAJA_AMIGA_SIN_ARRANQUE=1` se lo salta.

- `caja_linux.c` ejecuta antes del programa un programa 68k pequeño (`pruebas68k/arranque.c`, dentro de la caja como
  bytes: `caja/arranque_hunk.h`) que hace `Execute("", Open("SYS:S/Caja-Startup"), Output())`. Sin el fichero, nada.
- Lo que deja el arranque se queda, como lo de la Startup-Sequence (`caja_arranque`): mientras corre, lo que se reserva
  es del sistema y la defensa no deshace nada al acabar; después saca otra foto, que es como empieza el programa. Sin
  eso, los tipos de `AddDatatypes` se soltaban al acabar el arranque.
- Al crear el cajón de la caja por primera vez, si el AmigaOS del usuario (`$CAJA_AMIGAOS`) tiene `C/AddDatatypes`, se
  escribe un `S:Caja-Startup` de serie con "AmigaOS:C/AddDatatypes REFRESH QUIET". El usuario puede poner sus Assign y
  lo que quiera.

Con eso, la datatypes.library 44 de 3.9 abre (el sistema de prueba de caffeine). `prueba.sh` lo prueba con un
`S:Caja-Startup` que llama a `eco.exe`, con y sin `CAJA_AMIGA_SIN_ARRANQUE`.

### 2026-11-29: Tachyon en un escritorio de verdad (niri), y la geometría de las ventanas

Pedido del usuario: Tachyon en Linux, con captura. Con el compositor de mentira, Tachyon carga aminet.net entera (el
logo, la lista y los iconos). En niri, con la caja a 2x, la ventana de su pantalla propia ("TACHYON") crecía sin
parar (2048x1440, 10158x2278, 10158x9314...) y se veía gris. La caja no decía la geometría de sus ventanas
(`xdg_surface.set_window_geometry`), y niri la calculaba juntando las `wl_subsurface` de las ventanas de dentro de la
pantalla propia: una fuera de sitio la hacía enorme. Ahora la caja la dice en cada commit (la superficie, a su
factor): se queda en 2048x1440 y se ve Aminet.

Después, lo que vio el usuario en niri:
- La pantalla propia no cabía: medía el alto entero de la pantalla real a 2x (1440) y niri da menos (su barra). En Linux,
  el Workbench deja un margen de 64 píxeles reales (`tamano_escritorio`): 1024x688 a 2x, y cabe.
- Al mover una ventana dentro de una pantalla propia, desaparecía. El arrastre sumaba lo que se movía el ratón en las
  coordenadas de la ventana, que se movía con él, y cada paso se contaba otra vez. Ahora va en las de la pantalla: dónde
  estaba la ventana más lo que se movió el ratón desde que se pulsó. Mientras dura, la ventana no recibe el ratón (una
  región de entrada vacía), así el compositor lo da en la pantalla. Sin comprobar aún en niri (el usuario lo prueba).

### 2026-11-29: la letra del anfitrión

Pedido del usuario: que las letras se integren mejor con el sistema. Ampliada (a 2x en pantallas grandes), la caja de
Linux escribe ahora todo el texto en topaz con la letra del anfitrión: Noto Sans (normal, gruesa y fija), o DejaVu o
Liberation si no está, y Roboto (la de DashOS) si no hay ninguna. `CAJA_AMIGA_LETRA`, `CAJA_AMIGA_LETRA_GRUESA` y
`CAJA_AMIGA_LETRA_FIJA` eligen otro `.ttf`; `CAJA_AMIGA_LETRA=topaz` lo apaga. Sin fontconfig: la caja no tiene libc.
A 1x no cambia nada (el texto nítido solo se escribe al ampliar). En DashOS sigue como estaba (solo con el aspecto
"como DashOS").

Es el mismo mecanismo del aspecto "como DashOS" (`nitido.rs`): se pinta topaz a 1x, se apunta el hueco con lo de debajo
y lo que quedó, y al ampliar, si el hueco sigue igual, se escribe con la letra del anfitrión. Lo nuevo:
- Todo el `Text()` de los programas, no solo los gadgets de intuition, y el título de las ventanas del aspecto clásico.
- Solo con topaz. Otra fuente la eligió el programa y puede ser de dibujos.
- Los textos que un programa pinta en un mapa aparte y copia a la ventana (Tachyon pinta la página así): se apuntan en
  el mapa y pasan con la copia (`textos_que_pasan`).
- Con región de recorte, o si el texto se sale del recorte por la derecha: el hueco acaba ahí y la letra se corta
  igual (`Alinea::Recorte`: ni se encoge ni lleva "…").
- Lo que MUI pinta tras el texto ya no lo estropea (`Encima`): el subrayado de la tecla rápida va bajo su letra, y un
  botón desactivado (su tinta repintada en gris) sale en gris.

Probado con el compositor de mentira a 2560x1440 (`COMPOSITOR_FALSO_PANTALLA`): Tachyon (la página de Aminet entera,
el campo de la URL y el título), Hangar (la lista y los botones de MUI, también los desactivados), Forja y AmigaAMP, en
la caja de x86 y en la de ARM. Las escenas abren las mismas ventanas que main.

### 2026-11-29: AmigaAMP toca

Con la pista de jefe-dash (mirar qué IDCMP pide al abrir sus ventanas): las tres ventanas de AmigaAMP son de
window.class y llevan `WINDOW_SharedPort`, su propio puerto para todas. La caja no lo atendía: cada ventana tenía su
puerto, con otra señal, y AmigaAMP esperaba en el suyo sin enterarse de nada (los clics llegaban, pero a otro puerto).
Ahora:
- Con `WINDOW_SharedPort`, la ventana se abre sin IDCMP, se le pone ese puerto y después `ModifyIDCMP`, como en el
  Amiga. `WINDOW_SigMask` da su señal, también antes de abrirla. `WM_HANDLEINPUT` saca solo los mensajes de su
  ventana (en el puerto hay de las otras). Cerrar una no toca el puerto: es del programa.
- Al tocar, AHI no devolvía nunca la primera escritura sin servidor de sonido (las escenas no lo tienen): la salida
  callada tenía hueco 0 y la mezcla no avanzaba. Ahora la salida callada acepta y tira, y la mezcla va al ritmo del
  reloj: las peticiones acaban igual. `prueba.sh` lo prueba con `tono.exe` sin servidor (antes se colgaba).

Con eso, un clic en el botón de tocar y AmigaAMP decodifica el MP3 y lo toca: el tiempo avanza y la canción acaba.
Prueba nueva: `puerto_compartido` en `intuition/tests/reaction.rs` (dos ventanas en un puerto; sin oráculo:
window.class no está en el Kickstart 3.1).

Lo que queda:
- En la caja de x86, el decodificador de MP3 instalado en el sistema de prueba (`mpega.library` para 68040/60 con FPU)
  cae por la excepción 11: RelevoJIT aún no tiene FPU (la lleva la sesión de x86). Con la `mpega040.library` del mismo
  paquete (sin FPU) toca. En la caja de ARM (Emu68, con FPU), la de serie no cae.
- Las etiquetas de sus botones salen con letras ("a", "fbb"...): son de una fuente de símbolos que no se carga.
- La salida de DashOS sin la llave del sonido (`pegamento/src/sonido.rs`) tiene el mismo hueco 0: AHI tampoco
  devolvería las escrituras. Sin tocar (no es de Linux).

### 2026-11-29: lo que les faltaba a ProTracker y Directory Opus

Pedido por jefe-dash tras M6 (los chips en la caja nativa, PR #30, de dashos-2f): con los chips, ProTracker 4.1 abre su
pantalla y Directory Opus 5 pasa de la ROM, y las escenas decían las funciones que les faltaban. Cada una con su prueba
del oráculo (FS-UAE con el Kickstart 40.68), que `prueba.sh` pasa en las dos cajas:
- `gfx2.c` (graphics): `LoadView` (queda en `GfxBase->ActiView`; no hay copper que cargar), `EraseRect` (con la pluma 0
  sin capa o con el relleno de serie; nada con `LAYERS_NOBACKFILL`; un gancho de 68k aún no se llama) y `TextFit`
  (cuántas letras caben en un ancho y un alto, con el rectángulo límite y hacia atrás). De paso, `SetSoftStyle` y
  `AskSoftStyle`, que no hacían nada, y `TextExtent`, que no contaba la negrita (`tf_BoldSmear` a la derecha) ni la
  cursiva (media altura a cada lado) ni daba lo del oráculo sin letras.
- `dos4.c` (dos): `SetProgramName`, `SetPrompt` y `SetCurrentDirName` (siempre DOSTRUE; cortan a 102, 58 y 78
  letras). Los `Get` del CLI con el búfer corto devuelven DOSTRUE, cortado, con IoErr 120 (antes, DOSFALSE y vacío).
- `intui2.c` (intuition): `DrawImageState` (una `Image` de siempre, como `DrawImage` en cualquier estado; a una BOOPSI,
  `IM_DRAW` con una copia del `RastPort`; `DrawImage` de una BOOPSI también, que antes daba `NoImplementada`),
  `ObtainGIRPort` y `ReleaseGIRPort` (un `RastPort` por ventana con su capa, su mapa y su fuente, plumas 1 y 0, JAM1).
  El `GM_RENDER` de los gadgets BOOPSI lleva ahora ese mismo `RastPort`, como en el Amiga.

`gfx2` e `intui2` abren ventanas: `prueba.sh` las pasa con el compositor de mentira. Escenas pt, dopus, forja, hangar,
tachyon y juegos en la caja de x86: las mismas ventanas que antes, y a pt y dopus ya no les falta ninguna función de la
caja.

### 2026-11-29: la cadena de entrada de input.device

Pedido por dashos-2f (M6b): ProTracker 4.1 no carga módulos sin ratón ni teclado, y los lee con un manejador que pone
en input.device (`IND_ADDHANDLER`). La caja los apuntaba, pero no les llamaba. Ahora, mientras haya alguno:
- intuition retiene los eventos del compositor (`retener_entrada`), y la caja los pasa por la cadena con la pila de
  una tarea, como BOOPSI (`cadena_entrada` en `pegamento/src/lib.rs`): cada evento como una `struct InputEvent`
  (`caja_intuition::entrada`): el ratón como `IECLASS_RAWMOUSE` (botones y lo que se movió), las teclas como
  `IECLASS_RAWKEY`, con sus calificadores y la hora;
- de la prioridad más alta a la más baja; intuition va en la 50: los de más de 50 pueden quitar el evento y entonces
  no le llega; los demás lo reciben después;
- de uno en uno, como en el Amiga: el manejador de ProTracker descoloca su pila con dos en la lista (vuelve a meter A2
  por cada evento y lo saca una sola vez), y el programa caía al primer clic;
- el primer movimiento en una superficie cuenta desde su (0, 0): ProTracker lleva su propio puntero sumando lo que se
  mueve, y así lo tiene donde el de verdad.
Sin manejadores, todo va como antes.

Los botones, ProTracker no los lee de la cadena (de `IECLASS_RAWMOUSE` solo usa el movimiento): los lee del hardware
(CIA-A, `POTGOR`). Para eso, `CajaGrafica::botones_raton()` da los que están pulsados tal como llegan del compositor,
aunque un manejador se coma el evento; los chips del modo mixto los ponen ahí (dashos-2f).

Prueba nueva: `manejador.exe` en `prueba.sh` (con el compositor de mentira: un manejador de prioridad 51 ve el clic y
el movimiento con su `is_Data` y se come el clic, que no llega a la ventana; sin oráculo: en FS-UAE no hay quien haga
el clic) y `intuition/tests/entrada.rs`. Escenas de Directory Opus (que también pone un manejador), juegos y Hangar con
clics: las mismas ventanas que antes.


### 2026-11-29: las ventanas de una pantalla propia, sueltas (Tachyon como una ventana de Linux)

Pedido del usuario, tras probar Tachyon en niri: la ventana de Tachyon quedaba dentro de la de su pantalla propia
("TACHYON"), con el gris alrededor. Quiere que se ajuste a la ventana del anfitrión, que parezca una de Linux, y que
redimensionarla vaya en los dos sentidos (su gadget de tamaño mueve la del anfitrión, y el mosaico de niri la ajusta).

En la caja de Linux (`Compositor::pantallas_sueltas`), una pantalla propia ya no es una ventana del anfitrión: sus
ventanas van sueltas, como las del Workbench (cada una, un `xdg_toplevel`). Eso trae lo que ya tenían esas: el
`configure` del compositor con otro tamaño llega como `IDCMP_NEWSIZE` (con los límites de la ventana y de su pantalla),
y el gadget de tamaño pide al compositor que la redimensione (`xdg_toplevel.resize`). Los menús van en la barra de la
ventana, como siempre. La pantalla solo tiene ventana si el programa pinta en ella (lo que se pinta al abrirla no
cuenta), y desde el principio si trae su propio mapa (`SA_BitMap`: juegos y demos). `CAJA_AMIGA_PANTALLAS=propias` lo
deja como antes. En DashOS no cambia nada.

Probado con el compositor de mentira, que ahora sabe mandar un tamaño (`tamano:AxL`): Tachyon abre solo su ventana
(768x482) y se ajusta a 560x380 y a 790x536 (el alto, el de su pantalla). ProTracker pinta en su pantalla y la sigue
teniendo. Prueba nueva: `pantallas_sueltas` en `intuition/tests/pantallas.rs`.

GNOME: sin pantalla (`gnome-shell --headless`, en su propio bus) la caja se conecta, pero GNOME se queda colgado en
cuanto un cliente pide el ratón y el teclado de un asiento sin aparatos (les pasa también a los suyos), y no da
capturas a otros programas. Falta probarlo en una sesión de GNOME de verdad.

### 2026-11-29: Tachyon abre webs por https (AmiSSL)

Lo vio el usuario en niri: `https://tachyon.freemem.space` daba "timed out connecting". Eran tres cosas:
- AmiSSL estaba instalado (`AmigaOS:AmiSSL`), pero la caja no ponía lo que pone su instalador en `S:User-Startup`:
  ahora, como `MUI:`, `AmiSSL:` y `LIBS: AmigaOS:AmiSSL/Libs` si el AmigaOS del usuario los trae (`ramlib.rs`).
- `amissl_v362.library` tiene 5461 funciones (OpenSSL: todas las que caben con LVO de 16 bits) y exec solo contaba
  4096: `InitResident` la rechazaba (`TablaMala`) y amisslmaster probaba versiones viejas. Ahora, hasta 32768 / 6.
- AmiSSL busca sus certificados en `AmiSSL:certs/` y la carpeta es `Certs`: la caja de Linux distinguía mayúsculas y
  minúsculas. Ahora, como un disco del Amiga, lo que no está tal cual se busca componente a componente sin mirarlas
  (`con_su_caja` en `linux/archivos.rs`; solo cuando no está tal cual).
Con eso, en la caja de ARM la página carga entera (25 s bajo qemu). En la de x86 llega y luego Tachyon cae por la
excepción 11 al pintarla (instrucciones de la FPU: RelevoJIT aún no la tiene; la lleva la sesión de x86).

Pruebas nuevas: `make_library_con_5461_funciones` (exec) y un camino con otras mayúsculas en `prueba.sh`.

### 2026-11-29: la letra nítida al editar un campo

Lo vio el usuario en niri: al escribir en medio de la URL de Tachyon, el campo mezclaba la letra del anfitrión con la
topaz ampliada y dejaba restos de lo de antes. MUI vuelve a escribir el campo desde el cursor, y la letra del cursor
aparte:
- Un texto nítido que dejaba de valer porque el programa pintaba encima de una parte solo se repintaba en esa parte:
  en la ventana se quedaba la letra nítida en el resto. Ahora el daño crece con todos los textos que toca, valgan o no
  (`dano_con_textos`), y se repintan enteros.
- Un texto que pisa en parte a otro de la misma línea es una edición: los dos van en topaz (la letra nítida no casa
  con las posiciones de topaz ni con el cursor) y la zona se queda en topaz hasta que el programa la vuelve a escribir
  entera, o su línea desde el principio (`zonas_topaz` en el lienzo). Las filas de una lista que se desplaza no son la
  misma línea: siguen nítidas.
Mientras se edita, el campo se ve entero en topaz, sin mezclas; cuando el programa lo vuelve a escribir entero, otra vez
con la letra del anfitrión. El compositor de mentira sabe escribir (`teclas:TEXTO`).

Prueba nueva: `dano_crece_con_los_que_ya_no_valen` (nitido.rs). Probado con Tachyon a 2560x1440 (clic en medio de la
URL, letras, borrar, Intro) y Hangar a 2x (la lista, nítida).

Y `LockLayerRom`, `UnlockLayerRom` y `AttemptLockLayerRom` de graphics (lo vio el usuario: ProTracker 4.1 salía gris
en niri, con "falta: AttemptLockLayerRom"; la tarea que pinta su pantalla RTG no conseguía el cerrojo). Como los de
layers.library, no esperan, y el intento siempre lo consigue: lo dice el oráculo (`pruebas68k/capa2.c`). Sin comprobar
aún en niri que ProTracker ya no sale gris.


### 2026-11-29: el app_id de las ventanas (CAJA_AMIGA_APP_ID)

Pedido del usuario: HippoPlayer en su dock con su icono. Las ventanas de la caja tenían todas el `app_id`
"caja-amiga", y el escritorio no podía juntar la de un programa con su lanzador. Ahora `CAJA_AMIGA_APP_ID` lo elige
(letras, números, `.`, `-` y `_`; sin ella, "caja-amiga"); el `.desktop` del programa se llama igual. En DashOS no
cambia. Para el usuario: `~/.local/share/applications/hippoplayer-amiga.desktop`, con el icono del `.info` de
HippoPlayer pasado a PNG y un lanzador que espera (HippoPlayer se separa de la consola y la caja quita las tareas que
quedan al acabar el programa: eso está por arreglar).

### 2026-11-29: HippoPlayer se ve (minitérminos, gadgets clásicos y las cuatro últimas plumas)

Lo vio el usuario en niri: HippoPlayer suena, pero su ventana salía negra salvo los marcos. Tres cosas:
- Borra sus botones con `ClipBlit` y el minitérmino `$0A` (los 4 bits de arriba a 0: la pluma 0). En un mapa de color,
  la caja aplicaba el minitérmino al ARGB y salía negro. Ahora va sobre la pluma (la más cercana de la paleta del
  destino) y vuelve a su color. Oráculo: `pruebas68k/clip.c`.
- La caja no pintaba los gadgets clásicos de intuition (solo los de GadTools y BOOPSI): ni su `GadgetRender` (imagen o
  borde) ni su `GadgetText`. Ahora sí, al abrir la ventana y con `RefreshGList`. Las letras de los botones de
  HippoPlayer eran eso. Oráculo: `pruebas68k/gadget.c` (el texto, como un bloque: la topaz de la caja no es la del
  Kickstart).
- Marca la fila elegida invirtiendo (`$50`): en el Workbench de 8 bits de la caja, la pluma n pasa a 255 - n, y las
  cuatro últimas eran grises de la rampa. Ahora repiten las cuatro primeras: se ve como en un Workbench de 4 colores.
Escenas de AMines y Directory Opus, iguales que antes.
