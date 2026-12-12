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
| R3 | Ficheros, hilos y red con `std`, desde el Shell (`arranque-virt` y x86) | |
| R4 | Un programa de Rust en `SYS:Programs`, desde el lanzador | |
| R5 | Wayland en la capa: socket de Unix falso hacia el compositor, `memfd` compartido, `dlopen` de tabla | |
| R6 | winit + softbuffer + egui: una ventana en el escritorio | |
| R7 | WordCraft dibujando por CPU | |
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
