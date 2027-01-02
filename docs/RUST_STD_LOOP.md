# Rust con `std` en DashOS: diseño, plan y bitácora

Encargo del usuario del 2026-12-12 ("vamos a darle Rust completo a DashOS"), por jefe-dash, tras preguntar por WordCraft
(github.com/storytold/wordcraft, Rust y egui, MIT o Apache-2.0). Rama `rust-std`, worktree `.worktrees/rust-std`. Es la
P6 de `docs/POSIX_LOOP.md`, hecha aparte.

Objetivo: programas de Rust con `std` (ficheros, hilos, red, hora, entorno, argumentos y, si se puede, procesos),
estáticos, de x86-64 y de AArch64, que arranquen desde el Shell y desde el lanzador. Prueba de fuego por etapas: un
hola, ficheros e hilos; una ventana de egui (winit + softbuffer) en el escritorio; WordCraft dibujando por CPU.

## Diseño

### El target: `<arch>-unknown-linux-musl`, con el `std` que ya da rustup

Para el programa, DashOS es "un Linux" (`docs/POSIX_LOOP.md`): relibc con la capa de llamadas de Linux dentro del
programa. Así que el programa de Rust se compila para Linux y se enlaza contra el sysroot de `posix/` en vez de contra
la libc de Linux.

Se usa el target musl, no el gnu ni el de Redox:

- **musl** (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`): rustup da su `std` ya compilado, para las dos
  arquitecturas y con Rust estable. Es estático de serie (`crt-static`) y trae `libunwind.a` (la de LLVM) en
  `self-contained/`. Con `-C link-self-contained=no` no mete ni la musl ni su arranque: se enlaza con ld.lld contra
  `crt0.o` y `libc.a` del sysroot. Prueba de hoy: el `std` de 1.96 enlazado así solo pide dos funciones que relibc no
  tiene (`pthread_setname_np` y `__xpg_strerror_r`).
- **gnu**: pide `libgcc_eh`, `libgcc`, `-ldl`, `-lrt`, `-lutil`... y funciones propias de glibc
  (`gnu_get_libc_version`, `__cxa_thread_atexit_impl`). Más remiendos, y la de ARM pide la libgcc cruzada.
- **Redox** (como en su sistema, `std` sobre relibc): obliga a `-Z build-std` con nightly, `aarch64-unknown-redox` es de
  nivel 3, y el crate `libc` de Redox sigue las estructuras de relibc para Redox, no las de Linux, que son las de
  nuestra capa. Habría que compilar otra relibc.

### Lo que no casa: una capa de compatibilidad con musl

El `std` de musl usa el crate `libc` con las estructuras y constantes de musl. relibc para Linux usa casi siempre las
mismas (son las del kernel), pero no en todo. Lo visto hasta ahora:

- `struct addrinfo`: relibc pone `ai_canonname` antes de `ai_addr`; musl y glibc, al revés.
- `struct sigaction`: relibc la ordena distinto y su `sigset_t` es de 8 bytes; el de musl, de 128.
- Las banderas de `posix_spawnattr_setflags` (relibc no las numera como bits) y el tamaño de `posix_spawnattr_t`.

Se arregla sin tocar relibc: `posix/rust/compat.c` (MPL-2.0) da esas funciones con la forma de musl y llama a las de
relibc, que en la `libc.a` para Rust (`sysroot/lib/rust/libc.a`) se renombran (`llvm-objcopy --redefine-sym
sigaction=__relibc_sigaction`; la lista, `RENOMBRAR_RUST` en `posix/Makefile`). Los
programas de C siguen con su `libc.a` de siempre. Para no ir a ciegas, `posix/rust/abi`: un programa de C contra las
cabeceras de relibc y otro de Rust con el crate `libc` de musl sacan tamaños, desplazamientos y constantes de lo que usa
`std`, y se comparan. Lo que difiera, a `compat.c`.

### Cómo se construye un programa

`posix/cargo-dashos` envuelve a cargo: `posix/cargo-dashos build --release --arch x86_64` (o `aarch64`) pone el
target musl, ld.lld como enlazador con las opciones del ELF de DashOS (las de `ENLAZAR` en `posix/Makefile`: estático,
sin PIE, segmentos separados, sin RELRO, pila de 8 MB, desde 4 MB), `crt0.o`, `libc-rust.a`, `libdashos-rust.a`
(`compat.c`) y `libunwind.a`, y para el C de las dependencias (cc-rs) clang contra el sysroot. Sin cambiar el
`Cargo.toml` de nadie: así se compila WordCraft tal cual. `make -C posix` saca también lo de Rust.

`panic = "unwind"` vale (por eso `libunwind.a`, que es Apache-2.0 con la excepción de LLVM).

### Ventanas: Wayland de verdad dentro del programa

El compositor de DashOS habla Wayland por canales y llaves, no por un socket de Unix (`docs/WAYLAND_LOOP.md`), y la
caja Linux llega a él por el puente (`wayland::puente`, sin `std`). winit, softbuffer y libwayland esperan un socket de
Unix en `$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY` con descriptores por `SCM_RIGHTS`, y `wl_shm` por `memfd`.

La capa hará de puente dentro del programa: `connect` a ese camino da un socket de Unix falso cuyo otro lado es el
canal "ventanas" del compositor; lo que se escribe se parte en trozos de canal con `wayland::puente`, y un `memfd`
enviado por `SCM_RIGHTS` cruza como el objeto de memoria que hay detrás. Para eso, `memfd_create` y `mmap` compartido
de un `memfd` tienen que proyectar ese objeto de memoria (hoy `mmap` de un fichero es una copia).

libwayland-client y libxkbcommon van compiladas con clang contra el sysroot, estáticas. winit abre libxkbcommon con
`dlopen` (crate `xkbcommon-dl`): la capa dará un `dlopen`/`dlsym` que responde con una tabla de lo enlazado dentro.
Se decide al llegar si sale más a cuenta así o parcheando las dependencias.

### Procesos

`std::process::Command` usa `posix_spawnp` (o `fork` y `exec`). La capa no tiene aún ni uno ni otro (P5 de
`docs/POSIX_LOOP.md`). DashOS sí sabe lanzar un programa (lo hacen `sesiones` y el Shell), así que `posix_spawn` se puede
hacer sobre eso sin `fork`; las tuberías entre procesos son la parte cara. Va al final y solo si cabe.

## Pasos

| Paso | Qué | Estado |
|---|---|---|
| R0 | Diseño y prueba de enlace del `std` de musl contra relibc | hecho |
| R1 | `posix/rust`: `compat.c`, `libc-rust.a`, la comprobación de ABI, `cargo-dashos`; en `make -C posix` | hecho |
| R2 | Hola con `std` (argumentos, entorno, hora, salida con código) en las pruebas del arranque de x86 y ARM | hecho |
| R3 | Ficheros, hilos y red con `std`, desde el Shell (`arranque-virt` y x86) | hecho |
| R4 | Un programa de Rust en `SYS:Programs`, desde el lanzador | hecho (el disco de x86 se arregla en `ficheros-reinicio`, sin PR) |
| R5 | Wayland en la capa: socket de Unix falso hacia el compositor, `memfd` compartido, `dlopen` de tabla | hecho |
| R6 | winit + softbuffer + egui: una ventana en el escritorio | hecho |
| R7 | WordCraft dibujando por CPU | en PC abre, escribe, guarda y lo guardado sigue tras reiniciar; faltan ARM y las pruebas largas |
| R8 | Procesos: `posix_spawn` sobre el lanzamiento de DashOS (si cabe) | |

## Bitácora

### 2026-12-12: R0, diseño

- Worktree desde `origin/main` (ce98074e). Para construir `posix/` en un worktree nuevo hace falta
  `git submodule update --init` (y dentro de relibc, `--recursive`) y `third_party/pkg2` (`tools/traer_pkg2.sh`, o
  copiado de la copia principal). Ojo: `make -C posix -j` con las dos arquitecturas a la vez aplica el parche de relibc
  dos veces y falla; se construye una y luego la otra (`ARCH=`).
- Prueba de enlace con un hola de `std` (hilos, `Instant`, `fs::write`): musl solo pide `pthread_setname_np` y
  `__xpg_strerror_r`; gnu pide siete bibliotecas de glibc y gcc. Elegido musl.
- Revisadas a mano las estructuras de lo que usa `std` (162 funciones de la libc): `stat`, `dirent`, `passwd` y
  `pthread_attr_t` (32 bytes en relibc, 56 en musl: cabe) casan; `addrinfo`, `sigaction` y `posix_spawn` no.

### 2026-12-12: R1 y R2, el hola de Rust con std en x86 y ARM

- `posix/rust/abi/abi.py` (`make -C posix abi-<arch>`): `lista.txt` dice qué comparar (368 tamaños, desplazamientos y
  constantes de lo que usa `std` y los crates de siempre); cada lado se compila a un objeto con los valores en una tabla
  y se leen del ELF, sin ejecutar nada. Lo que difiere y está atendido va en `arreglado.txt`. Salió más de lo visto a
  mano: `pthread_key_t` (8 bytes en relibc, 4 en musl: `pthread_key_create` escribía 4 bytes de más en la pila),
  `epoll_event` en x86-64 (relibc no la empaqueta), y en AArch64 `struct stat` (relibc usa la de x86-64, y la capa
  también) y los valores de `O_DIRECTORY`/`O_NOFOLLOW` (los de x86-64). También `PTHREAD_STACK_MIN` (64 KB en relibc).
  Para C contra las cabeceras de relibc nada de eso importa.
- `compat.c`: lo anterior y lo que relibc no tiene: `pthread_setname_np` (nada), `__xpg_strerror_r`, `clock_nanosleep`,
  `sched_getaffinity`, `accept4`, `gettid` y `waitid` (por `syscall()` a la capa), `copy_file_range`, `sendfile` y
  `splice` con `ENOSYS` (std copia leyendo y escribiendo), lo de procesos con `ENOSYS` (R8) y `__dso_handle`.
- **El pánico**: libunwind busca las tablas con `dl_iterate_phdr`, y la de relibc no ve el programa cuando es estático:
  un pánico acababa en "failed to initiate panic, error 5". `compat.c` da una que describe el programa desde
  `__ehdr_start`. Ojo al probar: cargo no mira los ficheros que se pasan al enlazador, y seguía enlazando con el
  `compat.o` viejo; `cargo-dashos` pone ahora una huella del sysroot en las opciones (`--cfg dashos_sysroot`).
- La capa: `sched_getaffinity` (los núcleos de `medir(14)`), para `available_parallelism`.
- `cargo-dashos` pone también `--cfg rustix_use_libc`: el camino propio de rustix hace las llamadas al sistema con
  `syscall`/`svc`, que en DashOS no son las de Linux.
- `posix/pruebas/rust`: un crate con un programa por `src/bin`. `hola-rust` (873 KB) en las pruebas del arranque:
  argumentos, entorno (`set_var`), 3 MB de `Vec`, coma flotante, `sleep` e `Instant`, `SystemTime`, 4 hilos con `Mutex`
  y `Condvar` y su `thread_local`, `available_parallelism`, `HashMap` (con azar), un pánico atrapado con
  `catch_unwind` y la salida con 45. Pasa en `make -C kernel prueba-x86 ACCEL=kvm` y en `make -C kernel prueba` (ARM).
  En ARM la hora de pared empieza en 1970 (la `raspi4b` de QEMU no tiene reloj): la prueba solo mira que ande.
- Por el camino, un fallo mío en la prueba: `println!("{}", *m.lock().unwrap(), ... *m.lock().unwrap() ...)` bloquea dos
  veces en la misma sentencia (los temporales viven hasta el final). Parecía un fallo de los hilos.
- C28 (FPU por hilo, x86 con KVM) falló una vez por tiempos ("los procesos no se turnaron") y pasó al repetir. No es de
  esta rama.

### 2026-12-12: R3, ficheros y red con std desde el Shell

- `C:posix-rust` (`posix/pruebas/rust/src/bin/posix-rust.rs`), un programa con dos órdenes para que quepa en el disco:
  `posix-rust ficheros uno "dos tres"` (desde `Home:`) y `posix-rust red`. Lo mismo que `ficheros.c` y `red.c`, con
  `std::fs` (crear, `AlreadyExists`, `set_current_dir`, líneas, añadir, `metadata`, `seek`, `NotFound`, `rename`,
  `read_dir` también de `/`, `canonicalize`, `create_dir_all` y `remove_dir_all`) y `std::net` (`to_socket_addrs`,
  `TcpStream` con el eco y 192 KB, `UdpSocket` con el vecino, `TcpListener` en el 7779). El guion del Shell los ejecuta
  tras `posix-red`. Con LTO y `opt-level = "z"`: 795 KB (relibc ocupa buena parte; el `ficheros` de C, 341 KB).
- El disco de `arranque-virt` crece ahora 2 MB por POSIX (C y Rust juntos pasan del MB): las seis líneas que dicen su
  tamaño, al día. Un tercer `red_entra.py` y otro `hostfwd` (el 7779) para el `TcpListener`.
- **`canonicalize`** usa `realpath`, y el de relibc lee `/proc/self/fd/N`. La capa contesta ahora `readlinkat` de esos
  caminos con el camino POSIX con que se abrió el descriptor (ficheros y cajones lo guardan); lo demás que existe no es
  un enlace (`EINVAL`). Vale también para C.
- Pasa todo en `make -C kernel arranque-virt`. La primera vez falló el `TcpListener` sin decir por qué; la prueba dice
  ahora el error de cada paso, y la segunda pasó. Queda como intermitente sin explicar.
- En x86 (`make -C kernel arranque-x86`), el disco lleva ahora también POSIX (`DASHOS_POSIX=1`) y pasa lo mismo. El
  intermitente del `TcpListener` era un intento viejo de `red_entra.py` que llegaba tras cerrarse en el PC: la prueba
  acepta hasta 10 conexiones y salta las que llegan vacías o se cierran al contestar.

### 2026-12-12: R5, Wayland en la capa

- **Kernel, llamada 58** (`memoria_paginas`, decisión de jefe-dash): poner páginas vale ahora en un objeto compartido
  (soltar, no). Entran al momento en las proyecciones de quien llama; los demás procesos las proyectan al tocarlas
  (`Espacio::rellenar` desde el fallo de traducción en ARM y el `#PF` de página ausente en x86; también las copias del
  kernel). Dos que ponen la misma página a la vez se quedan con la misma. Solo crece, solo con derecho de escribir, con
  el cupo del grupo; DMA y vistas, `E_DERECHOS`. Prueba nueva en `grupos` (pasos 53 a 57, con la orden 19 de `hijo`).
  Así `wl_shm_pool.resize` funciona sin parchear softbuffer.
- **`memfd`** (`posix/linux/src/memfd.rs`): un objeto disperso (llamada 57) con sitio para crecer (64 MB como poco,
  1 GB como mucho); `ftruncate` pone páginas, `mmap` compartido proyecta el objeto (cada `mmap`, una proyección).
  También lo crea `memfd_create` y lo leen `read`, `write`, `lseek`, `fstat` y `fcntl` (sellos, que no sellan).
- **Socket de Unix falso** (`posix/linux/src/unix.rs`): `connect` a un camino que acaba en `wayland-*` da un socket
  cuyo otro lado es el compositor: un canal nuevo que se le manda por la llave "ventanas" (`TROZO_CONECTAR`). Lo que se
  escribe va en trozos de canal; `sendmsg` con `SCM_RIGHTS` manda las llaves de los `memfd`, y `recvmsg` convierte las
  que llegan (el mapa de teclado) en `memfd`. `arranque.rs` pone `XDG_RUNTIME_DIR=/T` y `WAYLAND_DISPLAY=wayland-0`
  si el programa tiene la llave "ventanas".
- **libwayland-client 1.23.1 y libxkbcommon 1.7.0** (MIT), bajadas al construir con su huella y compiladas con clang
  contra relibc, en `libwayland-client.a`. libffi, uno mínimo propio (`posix/wayland/ffi.c`: solo enteros y punteros,
  lo que usa libwayland-client). winit abre libxkbcommon con `dlopen`: `compat.c` da un `dlopen` que contesta
  `libxkbcommon.so*` con una tabla de lo enlazado dentro (`__dashos_xkb_tabla`, de `xkbcommon.map`). Sin libxkbcommon,
  winit se cae al ver el teclado (`Context::new().unwrap()`).
- `sesiones`, el Shell y FKey admitían programas de hasta 4 MB; ahora 16 MB (lo que mide un objeto de memoria), en una
  constante del protocolo (`MAX_PROGRAMA`). La ventana de egui mide 5,8 MB.
- El disco de prueba crece 8 MB con POSIX. En x86 eso movió en el tiempo la prueba de memoria de `ficheros`, que llena
  `archivos` hasta su tope a propósito, y coincidía con `entrada` al volver a la sesión de Carla (abrir su volumen pasa
  por `archivos`): `sesiones` tardaba más de los 5 s que esperaba `entrada`. `entrada` espera ahora 30 s.

### 2026-12-12: R6, la ventana de egui

- `C:rust-ventana` (`posix/pruebas/rust-ventana`): winit 0.30, softbuffer 0.4 y egui 0.34 con
  `egui_software_backend` (dibuja por CPU en el búfer de softbuffer). Abre una ventana de 480x320, pinta y, con
  `--cuadros N`, sale sola. 5,8 MB en x86 con LTO. El guion del Shell la lanza con `--cuadros 30`.
- En x86 (`make -C kernel arranque-x86`): se conecta, abre la ventana (el compositor la pone en el escritorio y el dock
  la cuenta), el primer cuadro en 9 ms, 30 cuadros y adiós.
- libxkbcommon pide al crear el contexto que exista algún cajón de mapas: `SYS:Storage/Keymaps`. Avisa de que no hay
  fichero de Compose para `C.UTF-8`; sin él no hay teclas muertas, nada más.
- `prueba-x86`: C28 (FPU por hilo) pide al menos 4 cambios de dueño de la FPU, y los dos procesos acaban en 3 o 4 tics.
  Con este kernel, 3 cambios en 4 tics (5 vueltas, las 5 MAL). Con el kernel de `main` en el mismo árbol, una vuelta 4
  en 4 tics (bien, justo) y otra 3 en 3 tics (MAL). Está en el filo también en `main`; no depende de la llamada 58.
- Con `CAPTURA_RUST=fichero.ppm`, el guion de QEMU guarda la pantalla tras el primer cuadro de la ventana.
- En ARM (`make -C kernel arranque-virt`, entera, sin faltas): igual, el primer cuadro en 157 ms. Allí `stat` de
  libxkbcommon iba a la versión de forma musl de `compat.c` (en AArch64 la `struct stat` de musl no casa con la de
  relibc) y no veía el cajón: las bibliotecas de C que van en `libwayland-client.a` llaman ahora a las de relibc
  (`llvm-objcopy --redefine-sym` con la misma lista que `libc.a`).

### 2026-12-12: R4, desde el lanzador

- `posix-rust` pasa de `C:` a `SYS:Programs` (`POSIX_CAJON` en `tools/disco_archivos.py`). Un programa más no cabía en los
  8 MB que crece el disco por POSIX: en x86 ya van 7563 de 8128 KB, y `hola-rust` son 938. El Shell lo llama como
  `SYS:Programs/posix-rust`.
- Sin argumentos, como lo arranca el lanzador (por `sesiones`, sin Shell), prueba los argumentos, `HOME`, el cajón actual,
  un fichero en `HOME` y un hilo. Su salida va al registro del sistema.
- El guion de QEMU, en el paso de la barra que antes cerraba el lanzador con Esc, teclea "posix" e Intro.
- En x86 y en ARM: `[sesiones] barra lanza Programs/posix-rust: 0` y sus cinco líneas en bien, con el cajón actual en
  `/Home`. `arranque-virt` pasa entero.
- La rama lleva fusionada `guion-desplegable`, que arregla la cadena del guion de x86 (el desplegable de Ajustes y lo que
  va detrás), para poder probar entero.
- `arranque-x86` saca todas sus líneas, pero falla la comprobación del disco tras la prueba (`disco_archivos.py
  --comprobar`): falta `Escrito/`. En la lista de la raíz que lee `ver` faltan `Escrito` y están sus hijos de antes
  (`hola.txt`, `Sub/x/hola.txt`, `entre.bin`, que la prueba de ficheros ya había borrado): la raíz apunta a un bloque con
  contenido viejo de `Escrito`. En marcha, el servicio de archivos veía la raíz bien, también en el segundo arranque
  ("comprobado al arrancar: limpio"). Pasa 3 de 3 veces. No es el corte de QEMU (igual esperando 20 s tras el segundo
  arranque). Con el disco sin POSIX (como el de main) sale bien, y en ARM, con POSIX, también. Antes no se veía porque en
  x86 la prueba se paraba en las faltas del guion. Parece un fallo de DashFS (reutiliza un bloque que la raíz aún usa)
  que sale con la disposición del disco de x86 con POSIX. Una imagen rota, en `kernel/target/disco-roto-x86.img` (sin
  git). Pendiente de decidir quién lo mira.

### 2026-12-12: el fallo del disco de x86 era la prueba, no DashFS; parada

- La imagen rota no es del primer arranque sino del segundo. La cabecera más nueva (la 413) está bien y su árbol es el del
  segundo arranque a mitad de la prueba de ficheros. En ese arranque `ficheros` se repetía encima de lo del primero:
  CREAR "Escrito" daba "ya existe" y lo demás caía en la raíz (asa 0), con `hola.txt`, `Sub` y `entre.bin`, y `Escrito`
  movido a `Sub/x`. El corte de QEMU dejaba el disco a medias. En main pasa igual, pero el corte llega antes de que
  escriba; con POSIX el segundo arranque dura algo más. DashFS guardó bien lo que había al cortar.
- Arreglo en la rama `ficheros-reinicio` (sobre main): tras reiniciar, `ficheros` mira que `Escrito/hola.txt` siga entero
  y acaba; si le falta un cajón que usa como padre, dice MAL y acaba con código 10, en vez de seguir en la raíz (lo
  añadió jefe-dash). Y `tono-b` reintenta abrir el sonido hasta 5 s, como `tono-a`: una vuelta falló solo por eso.
- `guion-desplegable` ya está en main (PR #215).
- Parada por orden del usuario (todo salvo dashos-gpu). R7 sin empezar.
- Última vuelta de `arranque-x86` en rust-std con main y `ficheros-reinicio` unidos: todas las líneas y la comprobación del
  disco bien ("tras reiniciar, Escrito/hola.txt sigue: bien"), pero salió 2 por el análisis del sonido.

### 2026-12-31: el sonido también era la prueba

- El WAV de QEMU lleva los dos arranques seguidos, y el segundo vuelve a tocar los tonos. `tools/sonido_wav.py` los
  mezclaba con los del primero: de ahí los huecos, los chasquidos y que el tono de 1 kHz "no acabara antes". No era el
  servicio de sonido, ni el reintento de `tono-b`, ni la carga del PC. Ahora solo mira los del primer arranque.
- Con KVM salió otro choque entre pruebas: `ficheros` llena el disco a propósito cuando `pide` pide comprobarlo, y daba -11.
  El comprobador empieza ahora otra vez si el servicio le suelta el disco por falta de sitio.
- Las dos cosas, en `ficheros-reinicio`, unida aquí.

### 2026-12-31: R7, WordCraft en DashOS de PC

- `posix/wordcraft/hacer.sh` baja WordCraft (MIT o Apache-2.0) en un commit fijo, sin tocar su código, y le da otro
  `egui-wgpu` que dibuja por CPU (`pintor.rs`, con `egui_software_backend`). El programa mide unos 128 MB.
- En la imagen de usar de PC (QEMU, 1920 x 1080): abre su ventana, abre un documento en blanco, se escribe en él, y Ctrl+S
  saca su propia ventana de guardar (no hay portal ni zenity). Sin probar: que el fichero quede en el disco, y ARM.
- Hizo falta:
  - Lanzar programas de hasta 256 MB, y que el tope de memoria de lo lanzado cuente lo que mide el programa.
  - `fsync`, `fdatasync`, `flock` (dentro del programa), `fchmod` y `fchmodat`: con ellas guarda su configuración.
  - Wayland por `dlopen`: su winit no enlaza libwayland, la abre al arrancar. `posix/enlazar.sh` la mete dentro si el
    programa lleva su nombre, y `dlopen` da una tabla (`posix/rust/compat.c`).
- Un fallo del enlazador que costó dos compilaciones: con muchos ficheros `xargs` llama a `grep` varias veces, y si una
  no encuentra nada da error aunque otra sí. Ahora vale lo que `grep` escribe.

### 2027-01-01: R7, WordCraft guarda de verdad en PC (rama `wordcraft-guardar`)

- Probado en la imagen de usar de PC (QEMU con KVM, 1920 x 1080): escribir, Ctrl+S, guardar en `/Home`, guardar encima,
  cerrar, apagar DashOS, arrancarlo con el mismo disco y abrir la carta desde sus recientes. Falta ARM y las pruebas
  largas.
- Salieron tres fallos de DashOS, arreglados aquí:
  - **No guardaba sus ajustes ni los recientes** ("the original's extended attributes cannot be kept... was replaced while
    saving"). `st_ino` salía del camino, así que cambiaba al renombrar, y `stat` y `fstat` daban números distintos del
    mismo fichero. El servicio de archivos tiene una orden nueva, `NODO` (36), con el volumen, el número del nodo y su
    fecha. De paso, `fstat` daba la fecha de cuando se abrió el fichero, no la de lo último escrito. El `d_ino` de
    `getdents` sigue saliendo del camino.
  - **La pregunta "¿puede usar la red?" se quedaba sin teclado** si el programa abría su ventana después. Ahora una ventana
    nueva no se lo quita a una capa del sistema.
  - **Tras decir "no", volvía a preguntar** cada vez que el programa lo intentaba. Un "no" vale ahora mientras el programa
    siga abierto, como en la guardia de ficheros de la caja Amiga.
- En la imagen de usar salen líneas "MAL" del selector, el workbench y el explorador ("lo ajeno"...): son pruebas que buscan
  cuentas y cajones que solo tiene la imagen de pruebas (Carla no existe, y da "no está" en vez de "no puedes").
