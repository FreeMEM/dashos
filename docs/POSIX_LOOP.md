# POSIX nativo: bucle de construcción

Encargo del usuario del 2026-12-02 ("vamos a por POSIX"), tras fusionar la caja Linux de x86 (#43, #45) y Ajustes
(#44). El plan de fondo está en `docs/diseño/S7-linux.md` ("POSIX nativo: el plan"). Rama `posix`, worktree
`.worktrees/posix`. Para x86-64 y ARM; PowerPC está parado (S40).

## Cómo va: relibc encima de una capa de llamadas de Linux, dentro del programa

relibc tiene dos plataformas, Linux y Redox. La de Linux hace todas sus llamadas al sistema por un único sitio: el
crate `sc` (la macro `syscall!` y `sc::syscallN`). DashOS no cambia relibc: le cambia el crate `sc` por uno propio
(`posix/sc`, un `[patch]` de Cargo) cuyas `syscallN` no ejecutan `syscall`/`svc`, sino que llaman a una función de
Rust, `posix/linux` (crate `dashos-posix`), que hace lo que haría Linux con las llamadas y los servicios de DashOS.

- relibc se compila para `x86_64-unknown-linux-gnu` y `aarch64-unknown-linux-gnu`. Para el programa, DashOS es "un
  Linux": los números de error, las constantes y las estructuras (`stat`, `dirent64`, `timespec`) son las de Linux.
  Así `configure` y los programas de siempre no necesitan casos nuevos.
- relibc va tal cual (submódulo `third_party/relibc`, la de Redox) salvo donde hace llamadas sin pasar por `sc`: el
  `clone` de los hilos (P2) y el trampolín de las señales (P5). Eso va en parches (`posix/parches/relibc/`), que
  `posix/Makefile` aplica sobre el submódulo si no están; si crecen, se pasa a una bifurcación, como Emu68.
- La capa también le vale a lo que llame a la libc o a `syscall()` (Rust con `std` para Linux, P6).
- El arranque es propio (`posix/crt0`): el kernel no deja `argc`, `argv`, entorno ni vector auxiliar en la pila
  (`docs/referencia/kernel.md`), así que `_start` los monta (con `AT_PHDR` sacado de la cabecera ELF del propio
  programa, para el TLS) y llama a `relibc_start_v1`.
- El ELF: estático, sin PIE, cada segmento en sus páginas (`-z separate-loadable-segments`), sin RELRO y con la pila
  en `PT_GNU_STACK` (`-z stack-size`).

Licencias: relibc es MIT; `posix/sc` es el crate `sc` 0.2.7 (MIT o Apache-2.0) con sus avisos y solo las funciones de
llamada cambiadas; `posix/linux` y `posix/crt0` son MPL-2.0, nuestros. Sala limpia: no se lee código de Linux; la
semántica de cada llamada sale de las páginas de manual (man-pages) y de lo que relibc espera.

## Tareas

| Tarea | Qué | Estado |
|---|---|---|
| P0 | relibc compila; `posix/sc`, `posix/linux`, `posix/crt0`; sysroot (`posix/Makefile`) | hecho |
| P1a | Un "hola" en C con `printf` (también de coma flotante), `malloc`, la hora y la salida, como prueba del arranque en x86 y ARM | hecho |
| P1b | Ficheros por el servicio de archivos: `open`, `read`, `write`, `lseek`, `fstat`, `getdents64`, `getcwd`, `chdir`, `mkdir`, `unlink`, `rename`; los caminos POSIX sobre las raíces del programa | hecho en ARM (x86: falta su disco) |
| P1c | Argumentos y entorno al lanzar (de `sesiones`, del Shell nativo) y la salida estándar a una consola de verdad | hecho en ARM (x86: falta su disco) |
| P2 | Hilos: `clone` sobre `hilo_crear` y `futex` | hecho |
| P3 | Sockets sobre el servicio de red, DNS | hecho (probado en ARM) |
| P4 | `mmap` de ficheros, `poll`/`select`, temporizadores, la terminal (`ioctl`) | hecho salvo el modo crudo de la terminal (falta en el Shell) |
| P5 | Señales y `posix_spawn` | |
| P6 | Rust con `std` (para Linux, sobre relibc) y los primeros programas de Hangar | |

## Bitácora

### 2026-12-02: arranque

- Fusionados #43, #45 y #44. Rama `posix` desde main.
- relibc (fb9c8eb0) compila para Linux x86-64 sin tocarla (21 s, nightly-2026-05-24, la de su `rust-toolchain.toml`).
- Decidido el camino de arriba (capa de llamadas de Linux dentro del programa). Ventaja frente a una plataforma
  `dashos` nueva en relibc: relibc sin cambios en P1, y la capa sirve a cualquier cosa que hable con la libc.

### 2026-12-02: P0 y P1a, el primer programa de C

- `posix/sc`: el crate `sc` 0.2.7 copiado con sus avisos (MIT o Apache-2.0); solo cambian las `syscallN`, que llaman a
  `dashos_posix::llamar`. Los números de las llamadas, los suyos (`nr.rs`), que también usa la capa.
- `posix/linux` (`dashos-posix`, MPL-2.0): la capa. P1a: `write`/`writev` a la consola (la salida estándar y la de
  errores van al registro del sistema), `read` de la entrada (fin de fichero), `fstat` de la consola (dispositivo de
  caracteres), `mmap`/`munmap`/`mprotect` anónimos con objetos de memoria desde los 4 GB (trozos de 16 MB como mucho;
  `PROT_NONE` reserva y `mprotect` pone), la hora (`clock_gettime`, `nanosleep`, `clock_nanosleep`,
  `gettimeofday`), `getrandom`, `uname` ("DashOS"), `arch_prctl` (la base de FS con `wrfsbase`, para el TLS),
  `exit_group` (llamada 44) y lo que relibc pregunta al arrancar (usuario 1000, sin topes, señales que se aceptan y no
  hacen nada). Lo que no está hecho da `-ENOSYS` y lo dice una vez por el registro. Sin montón: la tabla de memoria es
  fija, porque quien pide memoria aquí es el propio asignador de relibc.
- `posix/crt0`: `_start` en ensamblador; `__dashos_posix_arranque` monta `argc`, `argv` ("programa"), el entorno de
  serie y el vector auxiliar (`AT_PHDR` desde `__ehdr_start`) y sigue en `relibc_start_v1`.
- `posix/Makefile`: relibc con `--config 'patch.crates-io.sc.path=...'`, sus `renamesyms.sh` y `stripcore.sh` (y se
  devuelve su nombre al arranque de la capa, que crt0 llama), openlibm con clang y las cabeceras de relibc, las
  cabeceras con cbindgen y `libc.a` (relibc y openlibm juntas). El C de relibc (build.rs) con clang. El hola: 3,5 MB.
- `third_party/relibc`: submódulo de la de Redox (fb9c8eb0), sin cambios; `ignore = dirty` porque el parche de `sc`
  reescribe su `Cargo.lock` al compilar.
- `usuario`: opción `posix` (sin el `memcpy` propio de ARM, que chocaría con el de la libc).
- Prueba: `posix/pruebas/hola.c` en las pruebas del arranque (`make -C kernel prueba-x86` y `prueba`, que construyen
  antes `posix`). En x86 pasa a la primera, con toda la prueba del arranque: escribe, 3 MB de `malloc`, `sqrt(2)` con
  `printf("%.3f")`, duerme 20 ms (20 ms), `uname`, `getrandom`, `stderr` y sale con 42; ninguna llamada sin hacer; el
  grupo queda a cero.
- En ARM (`make -C kernel prueba`, QEMU `raspi4b`) también pasa, con las mismas líneas.
- El enlace, con `--gc-sections -s`: el hola baja de 3,5 MB a 240 KB (relibc entera iba dentro, con la base de datos de
  zonas horarias de chrono-tz).
- `stripcore.sh` de relibc quita las funciones de matemáticas de Rust para que no choquen con las de openlibm; con la
  capa (que usa las órdenes) llvm-objcopy se niega ("named in a relocation"). Se hacen débiles en vez de quitarlas.

### 2026-12-02: P1b y P1c, ficheros y el Shell

- `consola.rs`: con el canal de arranque del Shell (como una orden de `SYS:C`), la salida y la de errores van a su
  ventana por la puerta (`ESCRIBIR`), la entrada es `LEER`, Ctrl-C acaba con 20 y la salida sin lector con 0; al
  acabar, `SALIR` con el código. `isatty` y `TIOCGWINSZ` dicen la verdad (la consola del Shell y sus columnas). Sin
  Shell, como en P1a: el registro.
- `arranque.rs`: el cajón actual, el nombre y los argumentos del canal de arranque; los argumentos se parten como en
  AmigaDOS (comillas, `*"`, `*n`). `COLUMNS` y `LINES` en el entorno.
- `ficheros.rs`: la tabla de descriptores (abiertos compartidos por `dup`) y `openat`, `read`, `write`, `pread`,
  `pwrite`, `readv`, `writev`, `lseek`, `close`, `fstat`, `newfstatat`, `faccessat`, `getdents64`, `getcwd`, `chdir`,
  `fchdir`, `mkdirat`, `unlinkat`, `renameat(2)`, `ftruncate`, `dup`, `dup3`, `fcntl` e `ioctl`, con `ordenes::Sistema`
  (lo de las órdenes del Shell). **Los caminos, como ixemul en el Amiga**: `/Work/x` es `Work:x`; `/` es un cajón
  propio con los volúmenes y las asignaciones del proceso.
- La prueba: `posix/pruebas/ficheros.c` va al disco como `C:posix-ficheros` y el guion `S:Prueba-Shell` la ejecuta desde
  `Home:` con dos argumentos (`make -C kernel arranque-virt`).
- Probado en `make -C kernel arranque-virt` (ARM, el sistema entero): pasa todo. El Shell lanza `C:posix-ficheros uno
  "dos tres"` desde `Home:`; el programa ve sus dos argumentos, su cajón actual (`/Home`), y hace bien `mkdir` (y
  `EEXIST`), `chdir`, `fopen`/`fprintf`/`fgets`, añadir, `stat`, `lseek` y `read`, un camino absoluto, `ENOENT`,
  `rename`, `readdir` (también de `/`, con los volúmenes), `unlink` y `rmdir`; la salida y la de errores salen en la
  consola del Shell.
- Lo que pasó por el camino: la primera vez fallaba todo lo que creaba algo, porque los 267 KB del programa llenaban el
  disco de las pruebas (7 MB; Paq también decía "no cabe" y la prueba de memoria de archivos fallaba). Ahora, con
  `DASHOS_POSIX=1` (solo `arranque-virt`, por una variable del objetivo en el Makefile), el disco crece 512 KB fijos y
  las seis líneas que dicen su tamaño (solo de ARM) van con los valores nuevos. El de `arranque-virt-arch` no cambia: va
  en una partición de 7 MB del disco de Arch.
- Falta: el disco de x86 (`arranque-x86`) aún no lleva el programa (sus líneas van en un bloque `#[arm`).

### 2026-12-02: P2, los hilos

- Parche de relibc (`posix/parches/relibc/0001-hilos-dashos.patch`): `rlct_clone` (que hacía `clone` en ensamblador)
  llama a `__dashos_posix_clonar` de la capa, y `exit_thread` (que en Linux no soltaba la pila: "TODO") a
  `__dashos_posix_salir_hilo`. Nada más.
- `hilos.rs`: el hilo con `hilo_crear` (llamada 40) y un trampolín que hace lo que el hijo de `clone`: la pila de relibc
  llega en el argumento (el kernel pide la suya alineada a 16 y la de relibc no lo está en x86), se sacan la función y
  sus argumentos y se llama. `exit` acaba el hilo o el proceso según la pila (la del ELF, por debajo de 2 GB, es la
  del principal; las de los hilos son de `mmap`, desde 4 GB). Un hilo acabado lo une el siguiente `pthread_create`
  (el kernel no deja más de 256 sin unir) y suelta entonces su pila. `gettid` es el número del hilo en el kernel (y en
  TLS). `futex` con `esperar` y `despertar` (llamadas 42 y 43), con plazo relativo o absoluto.
- Los cerrojos de la capa (ficheros y memoria) son `dashos::hilos::Cerrojo` (sin llamar al kernel si no hay que
  esperar), en vez de girar.
- Prueba: `posix/pruebas/hilos.c` en las pruebas del arranque de x86 y ARM: 4 hilos suman 80000 con un mutex, una
  condición los suelta a la vez, `join` con su resultado y el TLS de cada uno, `gettid` distinto, y 300 hilos seguidos.
  Pasa en las dos; el grupo queda a cero. La primera vez, los 300 seguidos se quedaban en 240: la pila de cada hilo
  (1 MB) no se soltaba y el grupo de 256 MB se llenaba.
- Queda: la memoria del TCB de cada hilo no se suelta (relibc en Linux tampoco: `dealloc_thread`, "TODO"); unos KB
  por hilo hasta que acaba el proceso. Una pila puesta por el programa (`pthread_attr_setstack`) que sea justo una
  proyección suya se soltaría al unir el hilo.

### 2026-12-02: P3, los sockets

- `zocalos.rs`: la API de Berkeley sobre el servicio de red (`dashos::red_cliente`): `socket`, `connect`, `bind`,
  `listen`, `accept4`, `sendto`, `recvfrom`, `sendmsg`, `recvmsg`, `getsockname`, `getpeername`, `setsockopt`
  (`SO_RCVTIMEO`), `getsockopt`, `shutdown`, y `read`/`write`/`close`/`fstat`/`fcntl(O_NONBLOCK)`/`ioctl(FIONBIO)` de un
  socket. TCP con `Conexion` y `Oido` (hasta 4 entradas a la vez por puerto), UDP con `Udp`; anillos de 64 KB en un tramo
  reservado (`memoria::reservar`). Bloquea como Linux; con `O_NONBLOCK` o `MSG_DONTWAIT`, `EAGAIN`.
- **Los nombres**: relibc pregunta por DNS al servidor de `/etc/resolv.conf`. La capa da ese fichero (y `/etc/hosts`)
  con `127.0.0.53`, que no sale a la red: la capa contesta como un servidor DNS (RFC 1035) con el resolvedor del servicio
  (`hosts`, caché y el servidor del DHCP).
- **El permiso**: la red la da ahora `sesiones` (lo que S13 dejó para "más adelante"): `inicio` le pasa las copias sin
  marca de los canales "red" y "red-escuchar" (por el nombre del canal: `red` sirve tres), y `sesiones` las reparte con
  su pregunta al usuario (`REPARTE`, al final). Un programa lanzado por el Shell pregunta con el nombre del Shell (un
  ayudante lleva su identidad, S6b). El servicio de red da los poderes de controlador y de caja solo a lo que lanzó
  `inicio` (marca baja): un programa de usuario puede llamarse `virtio-red`.
- Prueba: `posix/pruebas/red.c` (`C:posix-red`, en el guion del Shell tras los permisos): `getaddrinfo("localhost")`,
  TCP con el eco del PC (y 192 KB de ida y vuelta), UDP con el eco del vecino (10.0.2.53:4007) y `bind`/`listen`/`accept`
  en el 7778, por el que entra otro `red_entra.py` (un `hostfwd` más). Pasa todo `make -C kernel arranque-virt`.
- Por el camino: el guion de QEMU contestaba la pregunta de la red con una "s" minúscula, y "Sí" es Mayús+S; los dos
  programas de C ya no caben en 512 KB: el disco de esa prueba crece 1 MB; la comprobación final del disco los cuenta.
- Sin probar: `arranque-x86` (lleva el `hostfwd` y el `red_entra.py` de más, y `sesiones` con la red; sus esperados no
  cambian), y los sockets en x86.

### 2026-12-09: P4, esperar y proyectar ficheros

Tarea N6 de la noche del 2026-12-08 (lo que pidió el usuario: zsh y BusyBox nativos, "que `ls` sea `ls`").

- `espera.rs`: `poll` (x86), `ppoll`, `epoll_create1`, `epoll_ctl`, `epoll_pwait`, `epoll_pwait2` (y en x86
  `epoll_create`, `epoll_wait` y `eventfd`), `timerfd_create`, `timerfd_settime`, `timerfd_gettime` y `eventfd2`. El
  `select` de relibc va sobre `epoll`, así que con esto también vale `select`/`pselect`. Los temporizadores y los
  contadores son descriptores de la tabla de `ficheros.rs` (`Clase::Objeto`).
- **Cómo espera**: DashOS no tiene una llamada para dormir a la vez por varias cosas, así que se mira cada descriptor
  sin bloquear (`ficheros::listo`: los ficheros siempre listos; los sockets por sus anillos y su fase; un oyente
  acepta sin esperar y guarda la entrada para el `accept` siguiente) y, si nada está listo, se duerme de 1 a 10 ms,
  sin pasar del plazo ni del próximo temporizador. **La entrada de un Shell** no se puede mirar sin bloquear: sin plazo,
  se lee una línea al búfer de la consola y entonces está lista; con plazo, solo si ya hay algo leído. Mientras se lee
  esa línea, lo demás no se mira (falta una lectura con plazo en el protocolo del Shell).
- `epoll` es de nivel (`EPOLLET` se trata igual); `EPOLLONESHOT` se cumple. La `epoll_event` es de 16 bytes también en
  x86-64: la de Linux va empaquetada (12), pero la de relibc no, y quien la usa es relibc (la primera prueba de
  `select` lo destapó: veía uno de dos).
- **`mmap` de ficheros** (`memoria.rs`): memoria anónima con el fichero copiado dentro. Con `MAP_SHARED` y para
  escribir, lo cambiado vuelve al fichero con `msync` y al quitarla (también si el programa ya cerró el descriptor: la
  proyección retiene el fichero). Cada proyección es su copia: no ve lo que otro escribe después.
- relibc no trae `<sys/eventfd.h>` ni `<sys/timerfd.h>`: la prueba los llama con `syscall()`.
- Pruebas: `posix/pruebas/espera.c` en las del arranque de x86 y ARM (eventfd, poll con un hilo y con plazo, timerfd
  cada 20 ms, epoll con su dato y ONESHOT, select); `ficheros.c` suma `mmap` privado y compartido (`arranque-virt`).
- Queda para P4: el modo crudo de la terminal (`TCSETS` no hace nada: el Shell aún no tiene terminal completo). Para P5:
  señales (`SIGINT` de Ctrl-C, `alarm`, `setitimer`) y `posix_spawn`; zsh y BusyBox necesitan además `fork` o `vfork`.
