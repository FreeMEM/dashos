# Bitácora: el instalador en la Pi 5, conviviendo con Linux (pi5-instalador)

Encargo del usuario (2026-11-27): "prepáralo para el fin de semana y trabaja en el instalador y lo estrenamos en la
pi5". Que DashOS conviva con el Linux que ya tiene la Pi 5 en el mismo disco, encogiendo lo que haga falta para hacerle
sitio. Y que el instalador sirva también para x86 (se lo dijo a la sesión de x86). Rama `pi5-instalador`, desde
`origin/main` (4d7cea5b), worktree `.worktrees/aarch64`. Papel: implementa.

La máquina del usuario: Raspberry Pi 5, con un SSD NVMe en un HAT (ahí está su Linux), tarjeta microSD y discos USB.
El pendrive en vivo, por USB (lo eligió el usuario; ver "El orden de arranque", abajo).

## Lo que ya había

- El instalador de x86 (`docs/bitacoras/instalador.md`, S32): la biblioteca `usuario/src/instalador/` (GPT con sus
  dos copias, reconocer sistemas por su firma, el plan con su dibujo, FAT, NVRAM, aplicar a prueba de cortes), el
  pendrive en vivo de x86 (el sistema entero en memoria, `disco-vivo`), el servicio `instalador`, su ventana y la orden
  `Instalar`. En un disco MBR solo instala borrándolo entero. Encoger NTFS está pensado para hacerlo en un dominio
  Linux (S35), que en x86 no existe aún.
- En ARM, el dominio Linux sí existe (`docs/bitacoras/caja-linux.md`): el hipervisor en EL2, virtio-blk, Arch Linux ARM
  dentro.
- La Pi 5 (`docs/bitacoras/pi5.md`): diagnóstico en pantalla, escritorio en la pantalla del firmware, el USB del RP1
  (teclado y ratón). **Nada probado aún en una Pi 5 de verdad.**

## Lo que hace falta, por piezas

1. **U7 en la Pi 5** (hecho, d6022513): la caja escribe "medida U7" con lo que tardan los seis trabajos de
   `jit-host/medidas`, y la tarjeta lleva `dashos-diag-le.img` (la caja en little-endian). Dos fotos y se compara.
2. **El NVMe de la Pi 5**: el PCIe externo de la BCM2712 (pcie1), su enlace y sus ventanas, y el controlador NVMe que
   ya hay (`nvme.rs`, probado en QEMU). Primero leer: identificar el disco y leer su tabla.
3. **MBR en la biblioteca**: Raspberry Pi OS usa MBR (p1 FAT de arranque, p2 ext4 con todo el disco). Plan nuevo:
   encoger la ext4 y añadir dos primarias (la FAT de arranque de DashOS y su DashFS). El MBR admite cuatro: justo.
4. **Encoger ext4**: leer su superbloque (bloques, libres, limpio o no) para el plan; encoger con `e2fsck` y `resize2fs`
   dentro del dominio Linux, con la partición como disco virtio. Primero el sistema de archivos, después la tabla: un
   corte deja una ext4 más pequeña que su partición, que es válida.
5. **El arranque compartido**: el firmware de la Pi 5 no tiene menú. `autoboot.txt` en la FAT de Linux (p1) elige
   la partición de arranque (`boot_partition`), y `[tryboot]` otra para un solo arranque (`reboot "0 tryboot"` desde
   Linux). Qué arranca por omisión: lo decide el usuario en el plan.
6. **El pendrive en vivo de la Pi 5**: el firmware carga el sistema en memoria con `initramfs` de `config.txt` (el árbol
   da dónde, en `/chosen`), como hace el cargador UEFI de x86 con `VIVO.IMG`; el kernel saca de ahí "vivo" y
   "vivo-original". Y un sistema entero para la Pi 5 (hoy sus imágenes son de diagnóstico).
7. **Escribir en el NVMe** desde el instalador, con la confirmación de administrador de siempre.

## Riesgos

- Es el disco con el Linux del usuario. Antes de escribir nada: copia de seguridad suya, y el plan en modo de solo
  lectura probado en su Pi.
- Nada de la Pi 5 está probado en una de verdad: el primer arranque puede no llegar ni a la pantalla.

## El orden de arranque

El de la Pi 5 está en su EEPROM (`BOOT_ORDER`, se lee de derecha a izquierda: 1 SD, 4 USB, 6 NVMe). Si el NVMe va
antes que el USB, con su Linux dentro, arranca Linux y el pendrive no llega a usarse. Para saberlo, desde ese Linux:
`rpi-eeprom-config` (solo lee). Si es así, el vivo va mejor en la microSD (si la SD va antes que el NVMe), o se cambia
el orden (eso toca la EEPROM: lo decide el usuario).

## Bitácora

### 2026-11-27

- La medida U7 de la caja (`medir_u7` en `caja/caja.c`): en QEMU `arranque-virt-diag`, "registros 9, copiar 4, ordenar
  22, crc 8, lista 35, fpu 9; total 87" (en ms, antes de pasarla a microsegundos). Es QEMU: no vale como medida.
- Arranque en vivo en ARM (pieza 6, sin probar aún en QEMU cuando se escribe esto):
  - Kernel (`base/memoria.rs`): la zona del sistema en vivo sale del árbol, de `linux,initrd-start` y
    `linux,initrd-end`. En la Pi 5 están en `/chosen`, para el `initramfs` de config.txt; con el cargador UEFI, en el
    nodo `dashos-vivo`. La zona queda apartada del reparto y se lee con `memoria::vivo_leer`.
  - `inicio.rs` hace con ella "vivo" y "vivo-original", como x86. `disco-vivo` sirve "disco" y el NVMe pasa a "nvme".
  - El cargador UEFI de ARM usa el `VIVO.IMG` de x86 (`uefi/src/x86_64/vivo.rs`, ahora con `cargar` común) y pone
    el nodo `dashos-vivo` en el árbol.
  - Prueba: `make -C kernel arranque-virt-vivo` (`pruebas/arranque_virt_vivo.txt`); `prueba_uefi.sh` acepta
    `VIVO_IMG`.
- Datos de la Pi 5 (documentación de Raspberry Pi, config.txt): `initramfs <fichero> <dirección|followkernel>`, sin
  "="; el firmware de la Pi 5 carga `kernel_2712.img`. No está documentado que deje `linux,initrd-start` en `/chosen`
  para un kernel que no es Linux, ni que deje el PCIe del NVMe levantado: hay que verlo en la Pi. `followkernel` pone
  el fichero justo tras el kernel, encima de su BSS y sus pilas: en DashOS hay que darle una dirección fija.

### 2026-11-27: la biblioteca del instalador, MBR + ext4 + autoboot.txt (piezas 3, 4 y 5, sin el servicio)

Papel: implementa (sala limpia: ni Linux, ni e2fsprogs, ni GParted ni otros instaladores leídos; sí sus
especificaciones públicas, abajo). Solo `usuario/src/instalador/`.

**Hecho**

- `reconocer.rs`: `Contenido::Ext(Ext)` (antes `Ext { version, limpio, etiqueta }`) con lo que pide el plan, leído del
  superbloque: bloque, bloques, libres (con las partes altas si tiene 64bit), inodos y libres, `limpio` (`s_state`),
  `diario`, `recuperar` (`needs_recovery`, `s_state` 4 u `orphan_present`), `errores` (`s_state` 2 o `s_error_count`) e
  `impide` (en llano). `Contenido::Fat` lleva además el `autoboot.txt` de su cajón raíz, si lo hay.
  Contrastado con una ext4 hecha con `mkfs.ext4` 1.47.4 (con `orphan_file`, `metadata_csum`): lo mismo que `dumpe2fs`.
- `gpt.rs`: el MBR se escribe. `Tabla::escribible_mbr`, `casillas_libres`, `mbr_nuevo` (el sector 0 de ahora con la
  partición encogida y las nuevas; comprueba casillas libres, que nada se pisa ni pasa de 2 TB y que lo encogido solo
  encoge) y `escribir_mbr` (un sector, de una vez, y vaciar). El código de arranque y la firma del disco (bytes 0 a 445)
  no cambian: Raspberry Pi OS busca su raíz por `PARTUUID=<firma>-02`. Las entradas nuevas llevan CHS 0xFE 0xFF 0xFF
  (solo LBA). `Tabla::huecos` vale también para un MBR (`Tabla.sectores`, nuevo).
- `plan.rs`: `calcular_con(d, pedido, Opciones { maquina, defecto }, guid)`; `calcular` es el de siempre (PC). En la Pi
  5 (`Maquina::Pi5`) y disco MBR: hueco o encoger, y reinstalar. DashOS pone dos primarias en las dos primeras
  casillas libres: su FAT de arranque (0x0C, 256 MB, etiqueta `DASHOS-ARR`) y su DashFS (0x7F). Encoger vale ahora
  para NTFS y para ext2/3/4, en MBR y en GPT (un PC con Linux): Linux se queda lo usado más `MARGEN_LINUX` (4 GB), en
  bloques enteros. Formato del plan: la línea nueva `pi <fat_linux> <fat_dashos> <dashos> <linux|dashos>`; sin ella,
  todo igual que antes (las pruebas de GPT pasan sin tocarlas). `comprobar` mira ahora además que la partición de
  arranque nueva de un plan de encoger vaya entre lo encogido y DashOS (antes aceptaba cualquier sitio: un plan escrito
  a mano podía ponerla dentro del Windows encogido).
- `aplicar.rs`: el orden de la Pi (en la cabecera del módulo): copia de las tablas; encoger la ext4
  (`Entorno::encoger_ext4`, solo si no cabe ya) y releer su superbloque (tiene que caber en la partición nueva y estar
  limpio, o se para sin tocar la tabla); el sistema al hueco; la FAT de arranque de DashOS (formateada, con los
  ficheros de `Entorno::arranque_pi`, `TABLAS.BIN` y `LEEME.TXT`); el MBR, de una vez; `autoboot.txt` en la partición 1.
  En GPT, encoger una ext4 sigue el orden de siempre con el mismo paso de encoger y releer.
- `pc.rs`: `instalar-pc plan <disco> <nombre> encoger:2 pi5`.

**El arranque compartido: autoboot.txt.** Fuente: documentación de Raspberry Pi, "config.txt", secciones
"autoboot.txt" y "The [tryboot] filter" (https://www.raspberrypi.com/documentation/computers/config_txt.html,
consultada el 2026-11-27). Lo que dice: `autoboot.txt` va en la partición de arranque inicial (en su ejemplo, la 1,
FAT); admite los filtros `[all]`, `[none]` y `[tryboot]`; `boot_partition=N` elige la partición (números desde 1; una
partición arrancable es FAT y, en la Pi 5, tiene `config.txt`); `[tryboot]` vale cuando se reinició con el indicador
tryboot (`sudo reboot "0 tryboot"`), que se borra solo: el siguiente arranque vuelve al de `[all]`; `tryboot_a_b=1` hace
que en modo tryboot se cargue el `config.txt` de siempre y no `tryboot.txt`. Lo que escribe DashOS (Linux por omisión):

```
[all]
tryboot_a_b=1
boot_partition=1
[tryboot]
boot_partition=3
```

Con DashOS por omisión, al revés (3 en `[all]`, 1 en `[tryboot]`).

**Pruebas** (`make -C kernel prueba`, o solas: `cd usuario && rustc --edition 2024 -O --test
src/instalador/pruebas.rs -o target/instalador_pruebas && ./target/instalador_pruebas -q`, 11 s): 22, seis nuevas.
`ext_superbloque` (lo leído, cada cosa que impide y un byte roto en cada sitio del superbloque), `plan_pi_encoger_y_texto`,
`plan_pi_paradas` (autoboot.txt ajeno, cuatro y tres primarias, extendida, partición 1 no FAT, casi lleno, sin sitio,
sucio, montado, GPT y disco entero en la Pi, planes escritos a mano), `aplicar_pi_encoger_y_reinstalar`,
`aplicar_pi_cortado_en_cada_sector` (un disco de Raspberry Pi OS falso: MBR con firma, FAT32 de 512 MB con sus
ficheros hecha con `fat.rs`, ext4 con un superbloque coherente; 4.466 cortes: tras cada uno el MBR conserva código y
firma, la partición 1 y sus ficheros están enteros, la ext4 cabe en la partición 2, está limpia y sus datos siguen, y si
hay `autoboot.txt` es el nuestro y nombra una partición 3 con `config.txt`; luego se repite, encogiendo o reinstalando,
y acaba) y `aplicar_gpt_encoger_ext4` (un PC con Linux). Además, en el PC, `resize2fs` aceptó el tamaño que calcula el
plan para una ext4 de `mkfs.ext4` y la dejó con los bloques esperados.

**Decisiones (pendientes del usuario)**

1. `MARGEN_LINUX` = 4 GB sobre lo usado; la FAT de arranque de DashOS, 256 MB.
2. Qué arranca por omisión: Linux (`Defecto::Otro`). Con DashOS por omisión el plan avisa: DashOS aún no sabe pedir
   el tryboot al firmware, y para volver a Linux hay que cambiar `autoboot.txt` desde otro ordenador.
3. `tryboot_a_b=1` siempre (si no, en tryboot la partición 3 buscaría `tryboot.txt`). Sin comentarios en
   `autoboot.txt`: la documentación no dice que los admita. Se reconoce el nuestro por su texto exacto.
4. Un `autoboot.txt` que ya está y no es nuestro: no se pisa, se para. La partición 1 tiene que ser FAT16/32.
5. Lo que impide encogerlo desde fuera (además de no estar limpio, errores apuntados o diario por recuperar): un
   superbloque que no cuadra o mayor que su partición, diario en otro disco o ser un diario, MMP, compresión, dirdata,
   instantáneas, réplica, bigalloc (los libres van por clusters), la marca de solo lectura y cualquier función
   incompatible o de solo lectura que la especificación no nombre. `s_error_count` > 0 también para (más vale
   pedir un `fsck` de más).
6. No se comprueba la suma del superbloque (`metadata_csum`): la especificación no deja claro cómo se calcula y un
   error aquí pararía discos buenos. La comprueba quien encoge (`e2fsck`/`resize2fs`).
7. Lo usado sale de `s_free_blocks_count`, que Linux pone al día al desmontar. Basta con el margen; el mínimo exacto lo
   decide `resize2fs`.
8. En la Pi: solo MBR; con GPT y borrando el disco entero, se para ("aún no está hecho"). En un PC, un MBR sigue siendo
   solo para borrarlo entero.
9. MBR hasta 2 TB (sectores de 32 bits): lo de más allá no se usa.
10. El pendrive del que arrancó DashOS se reconoce por el GUID de su partición; en MBR no hay GUID: el servicio tendrá
    que marcar ese disco por otro lado (`DiscoVisto.de_arranque`). Hecho el 2026-11-28: en el pendrive de la Pi 5 el
    GUID de arranque de la zona es "DashMBR\0" y la firma del disco (`aplicar::MARCA_MBR`).

**Cómo se llama (x86 y el servicio)**

- La interfaz de antes no cambia: `aplicar::ver`, `plan::calcular`, `plan::texto`, `plan::leer`, `plan::comprobar`,
  `aplicar::aplicar` con las mismas firmas. `Pedido::Encoger(n, bytes_para_dashos)` sirve ahora para ext2/3/4.
- Un PC con Linux (GPT): `plan::calcular(&v, Pedido::Encoger(n, 0), &mut guid)`, como con Windows. La ESP de Linux se
  usa; si no hay, una nueva.
- La Pi 5: `plan::calcular_con(&v, pedido, plan::Opciones { maquina: plan::Maquina::Pi5, defecto: plan::Defecto::Otro },
  &mut guid)`. El plan leído (`plan::leer`) ya lleva la máquina y el por omisión (línea `pi`).
- `Entorno`, dos métodos nuevos con su versión por omisión (el servicio compila sin tocarlo, y sin ellos no se escribe
  nada):

  ```rust
  /// Encoge el ext2/3/4 de [desde, hasta) para que acabe en `nuevo_hasta` (exclusivo); tamaño nuevo en bytes:
  /// (nuevo_hasta - desde) * tam_sector, múltiplo de su bloque. Solo se llama si no cabe ya; después aplicar
  /// relee el superbloque. Por omisión: Err (no se sabe).
  fn encoger_ext4(&mut self, d: &mut dyn Disco, desde: u64, hasta: u64, nuevo_hasta: u64) -> Result<(), String>;
  /// Los ficheros de la FAT de arranque de DashOS en la Pi: (nombre, bytes), en su raíz; `config.txt` obligatorio.
  /// Por omisión: ninguno (y en la Pi no se instala).
  fn arranque_pi(&mut self) -> Vec<(String, Vec<u8>)>;
  ```

  En el servicio, `encoger_ext4` va como `encoger` de NTFS: el dominio Linux con solo esa partición prestada; primero
  una comprobación que no escribe (`e2fsck -f -n`) y, si sale bien, `e2fsck -f -p` y `resize2fs <disco> <K>K`.
- Otros cambios que ve quien use la biblioteca: `Contenido::Ext(Ext)`; `Contenido::Fat { bits, etiqueta, autoboot }`;
  `Plan.pi`; `Tabla.sectores`; en `gpt`, `tipos_mbr`, `MBR_MAX`, `NuevaMbr`, `mbr_nuevo`, `escribir_mbr`; en `plan`,
  `MARGEN_LINUX`, `TAMANO_ARRANQUE_PI`, `ETIQUETA_ARRANQUE_PI`, `Maquina`, `Defecto`, `Opciones`, `Pi`,
  `autoboot_txt`, `autoboot_nuestro`, `es_dashos`.

**Falta** (fuera de este encargo): `encoger_ext4` y `arranque_pi` en el servicio `instalador` (resize2fs en el dominio
Linux de ARM y de x86), que el servicio y la orden `Instalar` pidan con `Maquina::Pi5` en la Pi y dejen elegir el por
omisión, y probarlo en la Pi 5 de verdad (que su firmware lea así `autoboot.txt` y el tryboot, nada de eso visto aún).

### 2026-11-27: el dominio Linux de ARM para encoger ext4

Papel: implementa (sala limpia: ni el código de e2fsprogs ni el de Linux; sí sus páginas man, los Kconfig y
`Documentation/`). Lado invitado; el monitor de DashOS va aparte. Gemelo en ARM del de x86 para NTFS
(`docs/bitacoras/x86-dominio.md`).

**Hecho**

- `caja-linux/dominios/ext4_dominio.c`: el `/init`, en C sin biblioteca, solo aarch64 (`svc #0`; `clone(SIGCHLD)`,
  `mkdirat`, `dup3`, `pipe2`, `openat`). Monta devtmpfs y proc, todo lo que dice va a `/dev/kmsg` como
  `dominio: <línea>`, y la orden viene de `/proc/cmdline`:
  - `dashos.ext4=info`: `e2fsck -f -n /dev/vda`. Fin `info <código>`.
  - `dashos.ext4=encoger:<bytes>`: paso `prueba` (`e2fsck -f -n`; si no da 0, para), paso `repaso` (`e2fsck -f -p`;
    vale 0 o 1) y paso `encoger` (`resize2fs /dev/vda <K>K`, K = bytes / 1024). Nunca `-f` en resize2fs ni `-y` en
    e2fsck. Bytes que no son múltiplo de 1024, cero o no son un número: `fin orden 2`.
  - Al final `dominio: memoria hijo_max_kb=... total_kb=... libre_kb=...` y `dominio: fin <paso> <código>`, sync y
    `reboot(RB_POWER_OFF)`: PSCI SYSTEM_OFF (QEMU sale solo).
  - El reloj (ver abajo): `dashos.hora=` si viene, y nunca por detrás de la hora más reciente del superbloque.
- `caja-linux/dominios/arm64_ext4.config`: tinyconfig + este fichero (no lleva `comun.config`).
- `tools/dominio_ext4.py`: `preparar`, `qemu`, `ver`, `minimo`. Todo lo bajado y compilado, en
  `~/.cache/dashos-dominio-ext4/` (`$DASHOS_DOMINIO_EXT4`): `Image`, `initramfs.cpio`, y en `obj/` lo demás. Cada
  arranque de QEMU va con `flock /run/user/1000/dash-emu-red.lock`.

**La línea del kernel**

```
earlycon console=ttyAMA0 printk.devkmsg=on dashos.hora=<segundos desde 1970> dashos.ext4=<orden>
```

- `earlycon`: la consola temprana, sondeada, en la UART que nombra `/chosen/stdout-path` del árbol (la PL011). Sale
  desde el primer momento.
- `console=ttyAMA0`: luego la del controlador PL011 (la misma UART), hasta el apagado.
- `printk.devkmsg=on`: sin esto, lo que el `/init` escribe en `/dev/kmsg` se recorta a 10 líneas cada 5 s.
- `dashos.hora=`: la hora para lo que e2fsck y resize2fs apuntan en el superbloque. Opcional (ver el reloj).
- `dashos.ext4=`: la orden.
- El aparato virtio-mmio y la PL011 no van en la línea: los describe el árbol de dispositivos del VMM. Sin `quiet`:
  con él se callarían también las líneas del `/init` (nivel 5).

**El reloj**

El dominio no tiene reloj de tiempo real: sin más, empieza en 1970. e2fsck apunta la hora de la comprobación con la
del reloj, y resize2fs se niega ("Please run 'e2fsck -f /dev/vda' first", código 1) si la última comprobación es
anterior al último montaje. Visto en QEMU: un volumen montado alguna vez (la hora de montaje puesta con `debugfs`) y
el reloj en 1970 daba `fin encoger 1`, sin romper nada. Por eso el `/init`, tras poner `dashos.hora`, lee el
superbloque (`s_mtime`, `s_wtime` y `s_lastcheck`, con la firma 0xEF53; `Documentation/filesystems/ext4/super.rst`) y,
si el reloj no va por delante, lo pone en la más reciente más 1 s, y lo dice ("reloj adelantado a la hora del
superbloque más 1 s: <n>"). No usa los 8 bits altos de esas horas (solo cuentan después de 2106). Así vale sin hora,
y también si la de DashOS va atrasada (la Pi 5 sin pila en el RTC).

**Opciones del kernel que importan**

- Sin el controlador de ext4. e2fsck y resize2fs trabajan sobre `/dev/vda` desde el espacio de usuario y el kernel
  nunca monta el volumen: no le hace falta, y así no lee nada de un sistema de archivos ajeno. Con `EXT4_FS` y
  `EXT4_USE_FOR_EXT2` la Image pasa de 3.180.552 a 3.641.352 bytes (+450 KB). Si se quiere, son dos líneas.
- Sin PCI, sin red (`NET=n`), sin módulos. `NR_CPUS=2` (en arm64 no baja de 2; SMP va siempre).
- GICv2 y v3, temporizador genérico, PSCI, AMBA, PL011 con consola y `SERIAL_EARLYCON`. `TTY` sí (la consola de la
  PL011 lo pide), sin VT ni pseudoterminales.
- Ningún lector de tablas de particiones (`PARTITION_ADVANCED` sin MSDOS ni EFI): la partición llega entera.
- `RANDOMIZE_BASE=n`, `HZ_100`, `NO_HZ_IDLE`. `CPU_MITIGATIONS` no se puede quitar en arm64 (no tiene opción).
- Initramfs sin comprimir. La Image de arm64 va sin comprimir (`Image`); con `gzip -9` serían 1.153.926 bytes.

**e2fsprogs**

- 1.47.4, la última estable en kernel.org (`.../people/tytso/e2fsprogs/v1.47.4/e2fsprogs-1.47.4.tar.xz`). SHA-256
  `fd5bf388cbdbe006a3d3b318d983b2948382440acc85a87f1e7d108653e8db0b`, la del `sha256sums.asc` de esa carpeta, con firma
  buena de "Kernel.org checksum autosigner" (llave `B886 8C80 BA62 A1FF FAF5 FDA9 632D 3A06 589D A6B1`, por WKD).
- Con la toolchain de Bootlin `aarch64--musl--stable-2026.08-1` (gcc 15.3, musl), `LDFLAGS=-static`, `-Os`,
  `--disable-nls --disable-fuse2fs --disable-debugfs --disable-imager --disable-defrag --disable-uuidd
  --disable-backtrace --disable-tdb --without-libarchive --enable-libuuid --enable-libblkid --enable-year2038`. Solo
  `e2fsck` y `resize2fs`, con strip. Son binarios GPL que solo corren dentro del dominio; nada suyo va a git.

**Tamaños**

| | bytes |
|---|---|
| Image (sin comprimir) | 3.180.552 |
| initramfs.cpio (sin comprimir) | 1.063.780 |
| `/init` | 8.840 |
| e2fsck | 657.680 |
| resize2fs | 396.424 |

**Las pruebas** (`tools/dominio_ext4.py qemu`)

QEMU 11.1.3, `qemu-system-aarch64 -M virt,gic-version=2 -cpu cortex-a72 -accel tcg -smp 1`, `-nodefaults`,
`-global virtio-mmio.force-legacy=false`, `virtio-blk-device` con la imagen en crudo. Disco: un ext4 de 2 GB disperso
hecho con `mkfs.ext4 -d` (unos 310 MB en 5 ficheros grandes y 200 pequeños), con la hora de montaje puesta a la del PC
y 5 montajes (`debugfs -w -R "ssv mtime now"`), como uno que se ha usado. Cada prueba parte de una copia.

- **info**: `fin info 0`; "218/131072 files, 106107/524288 blocks".
- **encoger a 1 GB** (`encoger:1073741824`): `fin encoger 0`, "now 262144 (4k) blocks long". En el PC, `e2fsck -f -n`
  da 0 y `dumpe2fs -h` 262.144 bloques de 4 KB, "clean". Un `info` después: `fin info 0`.
- **Por debajo de lo usado** (207 MB con 414 MB usados): resize2fs se niega ("New size smaller than minimum
  (172698)"), `fin encoger 1`. En el PC sigue de 524.288 bloques, "clean", `e2fsck -f -n` da 0. Los dos e2fsck de
  antes sí han pasado (el `-p` no cambia nada en un volumen limpio).
- **Orden mala** (`encoger:1073742336`): `fin orden 2`, sin tocar el disco.
- **Diario por recuperar** (`debugfs -w -R "feature needs_recovery"`, sin montar): `info` da `fin info 0` con
  "Warning: skipping journal recovery because doing a read-only filesystem check". `encoger` pasa la prueba, el
  repaso recupera el diario ("recovering journal") y encoge: `fin encoger 0`; en el PC, limpio y sin
  `needs_recovery`. Ojo: aquí el diario está vacío (solo la marca). Con transacciones de verdad sin aplicar, `e2fsck
  -n` no las aplica y puede ver diferencias y dar 4: pararía en `fin prueba 4` sin escribir. No probado.
- **No limpio** (`ssv state 0`): `e2fsck -f -n` da 0 (con `-f` lo mira entero y no encuentra nada), y `encoger` va
  bien; el repaso lo deja "clean".
- **Sin `dashos.hora`**: el `/init` adelanta el reloj a la del superbloque y `info` y `encoger` dan 0. Antes de ese
  arreglo, `fin encoger 1` ("Please run 'e2fsck -f /dev/vda' first").

Tiempos, medianas de 3, en TCG (este PC, sin KVM). "Fuera" cuenta desde el primer byte de QEMU; "reloj" es la marca
del kernel en la línea `fin`:

| | info, fuera | info, reloj | encoger 2→1 GB, fuera | encoger, reloj |
|---|---|---|---|---|
| 128 MB | 0,30 s | 0,26 s | 1,00 s | 0,97 s |
| 96 MB | 0,27 s | 0,24 s | 1,05 s | 1,01 s |
| 64 MB | 0,32 s | 0,28 s | 1,12 s | 1,08 s |

Memoria:

- Con 128, 96 y 64 MB, todo bien (3 de 3). El dominio ve 124.112, 91.408 y 58.800 KB.
- e2fsck llega a 668 KB; resize2fs, a 2.564 KB; e2fsck recuperando el diario, a 8.732 KB.
- **Mínimo en QEMU, sobre 2 GB: 11 MB para info y 13 MB para encoger** (`tools/dominio_ext4.py minimo`,
  un arranque por paso de la búsqueda).
- La memoria de e2fsck y resize2fs crece con el volumen (mapas de bits de bloques e inodos) y con lo lleno que esté.
  No está medido con volúmenes grandes ni llenos.

**Para el monitor**

- Buscar `dominio: fin <paso> <código>` en la PL011. Pasos: `info`, `prueba`, `repaso`, `encoger`, `orden`. Solo
  `fin encoger 0` quiere decir encogido; después DashOS encoge la partición a `<bytes>` (resize2fs deja el volumen en
  exactamente K KB).
- Tras la línea `fin`, el kernel pide SYSTEM_OFF por PSCI (HVC o SMC, según el árbol: en QEMU virt, HVC).
- El VMM da en el árbol: memoria, CPU con `enable-method = "psci"`, el nodo `psci`, el GIC, el temporizador, la PL011
  con `/chosen/stdout-path` y un nodo `virtio,mmio` con su IRQ; más `linux,initrd-start/end` y `bootargs`.

**No probado**

- En la Pi 5 y con el VMM de DashOS (solo QEMU virt, TCG, cortex-a72).
- Un ext4 de verdad de Raspberry Pi OS (con sus características y su tamaño), volúmenes grandes o llenos, ext2 y ext3
  (mismo e2fsck; no se ha hecho una imagen de cada uno).
- Un diario con transacciones sin aplicar (arriba) y un volumen con errores de verdad (`e2fsck -n` daría 4 y pararía
  en `prueba`).
- Un corte a medias de resize2fs.

### 2026-11-27 noche: el servicio instalador en ARM y el pendrive en vivo de la Pi 5

Papel: implementa. Solo con la biblioteca, la bitácora y las pruebas (nada de Linux ni de e2fsprogs leído).

**El instalador en ARM** (`usuario/src/bin/instalador.rs`):

- El dominio, según la arquitectura: `dominio_x86.rs` (x86) o `dominio_arm.rs` (ARM, nuevo), con la misma interfaz
  (`nuevo`, `correr`). `dominio_arm.rs` es la máquina de `caja-linux` en pequeño: una vCPU, el GIC v2, PSCI, la PL011
  (cada línea, al registro) y un virtio-blk con solo la partición prestada (`Prestada`, la misma de x86). Acaba con
  "dominio: fin ...", con un apagado por PSCI sin esa línea (error) o con el plazo.
- `encoger_ext4`: `dashos.ext4=encoger:<bytes>` al dominio; solo "fin encoger 0" vale. "prueba" o "repaso" dicen en
  llano que arranque Linux y deje que se compruebe; lo demás, que Linux puede necesitar una comprobación. En ARM, la
  línea lleva `dashos.hora` si DashOS sabe la hora.
- `arranque_pi`: los ficheros de `ARRANQUE.PI` (trozo 112 de la zona en vivo; `tools/arranque_pi.py`: "DashOS-arranque-pi
  1" y "fichero <nombre> <largo>" + bytes). Si el pendrive lo trae, el plan es el de la Pi 5 (`Maquina::Pi5`); el
  pedido admite "defecto dashos" (la orden: `Instalar nvme0 encoger 2 dashos-primero`).
- La zona en vivo (`uefi/src/x86_64/vivo.rs`): ARRANQUE.PI en 112/120, el tamaño total en 128 y un CRC-32 en 136 (el
  cargador UEFI no lo pone). En ARM, DOMINIO.BZI y DOMINIO.CPI son la Image y el initramfs de `tools/dominio_ext4.py`.
- `inicio` (virt) lanza el instalador en vivo, con "vivo-original", el permiso de máquinas y el NVMe por "nvme".
- Prueba: `make -C kernel prueba-instalar-arm` (`tools/prueba_instalador_arm.py`): un disco de Raspberry Pi OS hecho
  con sfdisk, mkfs.fat y mkfs.ext4 (10 GiB disperso, firma 0x2a5f1e70, p1 FAT32 de 512 MiB, p2 ext4 hasta el final
  con un fichero de 32 MiB al azar), el plan sin manos "pedido encoger 2" y, después, desde el PC: la firma y p1 iguales,
  p2 desde el mismo sitio y más pequeña, su ext4 limpia y dentro, el fichero igual, p3 con config.txt y
  kernel_2712.img, cuatro particiones y autoboot.txt exacto.

**El pendrive en vivo de la Pi 5** (pieza 6):

- La opción `vivo` del kernel (con `escritorio`): `disco-vivo`, `archivos` y el instalador sobre el sistema en memoria.
  El instalador va sin "nvme" (la Pi 5 aún no tiene servicio de NVMe, y quien nombra primero un canal lo lee: se
  esperaría a sí mismo); ve cero discos.
- `make pi5-vivo` (target/dashos-vivo.img) y `make pendrive-pi5` (`tools/pendrive_pi5.py`,
  ~/.cache/dashos-pi5/dashos-pi5-vivo.img): MBR, FAT32 de 256 MB con config.txt (`initramfs vivo.img 0x10000000`),
  kernel_2712.img, vivo.img, los árboles y LEEME.txt. vivo.img lleva el DashFS del disco de serie, el dominio si está
  hecho, y ARRANQUE.PI con el escritorio como kernel instalado.
- El kernel de la Pi 5 toma la zona de `/chosen` si el firmware la dice. Si no (no está documentado que lo haga para un
  kernel que no es Linux), la busca en 0x10000000 (`memoria::VIVO_PI5`) y solo la acepta con su marca, un tamaño
  razonable y el CRC-32 bien: una zona vieja de un arranque anterior no vale.
- En QEMU: `make -C kernel arranque-virt-vivo-escritorio` (la misma lista de servicios, por UEFI).

**No probado:** nada en la Pi 5 de verdad. Que el firmware cargue un `initramfs` de 13 MB en 0x10000000 con
`os_check=0`, si deja `/chosen`, y si 0x10000000 está libre de lo suyo (el árbol, sus zonas reservadas). El respaldo
por dirección fija no se puede probar en QEMU virt (su RAM empieza en 0x40000000).

**Escenarios malos de `prueba-instalar-arm`** (`ESCENARIOS="errores pequeno corte"`), 22 bien y 0 mal:

- errores: la ext4 con los enlaces de un fichero mal (debugfs; `e2fsck -f -n` da 4). El dominio para en "fin prueba",
  no se instala, y el MBR, p1 y los primeros 64 MiB de p2 quedan byte a byte iguales.
- pequeno: un disco de 8 GiB (Linux con su margen de 4 GB y DashOS no caben): el plan se niega y nada cambia.
- corte: QEMU se para en cuanto sale "Resizing the filesystem". Las tablas como antes (encoger va antes de tocarlas) y
  la ext4 limpia según `e2fsck -f -n`. **Ojo:** no se sabe si el corte cayó con resize2fs moviendo bloques o ya al
  final (el apagado llega como mucho medio segundo después de la línea y aquí el encogido tarda unos 2,6 s, casi todo
  sin datos que mover). Un corte con datos de verdad moviéndose puede dejar la ext4 a medias: entonces la segunda vez
  `e2fsck -n` lo ve y el instalador se niega sin tocar nada (es lo que hace el escenario errores), y hay que arrancar
  Linux para que lo arregle. La segunda vez, aquí, instaló bien (p2 de 4295 MiB: el plan se rehace desde la ext4 ya
  encogida).

### 2026-11-28 madrugada: el corte con datos moviéndose

Papel: implementa (solo pruebas; nada de e2fsprogs ni de Linux leído).

- **El escenario corte cortaba tarde.** Lo que resize2fs escribe por su salida (una tubería, con búfer) llega todo junto
  al acabar: "Resizing the filesystem" y "The filesystem ... is now" salen en la misma décima de segundo, unos 5 s
  después de la orden. Así que corte (que para al ver "Resizing") cae con la ext4 ya encogida y las tablas aún sin
  tocar. Sigue valiendo para eso; lo dice su descripción.
- **Escenario nuevo, moviendo** (`make -C kernel prueba-instalar-arm ESCENARIOS=moviendo`): 256 MiB al azar al final
  de la ext4 (debugfs: un relleno con `fallocate`, que reserva sin escribir, el fichero y se borra el relleno; el
  fichero queda a 9,2 GiB del principio). resize2fs tiene que moverlo entero. La máquina se para `ESPERA_MOVIENDO`
  segundos tras la línea "resize2fs /dev/vda" (`prueba_uefi.sh` admite ahora `ESPERA_FIN`: lo que corre la máquina
  tras la última línea esperada).
- **Resultado**, igual con 2,5, 3,5 y 4,5 s (17 bien y 0 mal cada vez): las tablas como antes; `e2fsck -f -n` da 0 y el
  árbol de tramos del fichero sigue apuntando al final (lo de la mudanza que llegó al disco no se nota); el
  superbloque queda con `s_state` = 3 (la marca de errores: resize2fs la pone mientras trabaja). La segunda vez la
  biblioteca lo ve y se niega antes del dominio ("el sistema de archivos de Linux tiene errores o no se desmontó bien:
  arranca Linux, deja que lo compruebe (fsck) y vuelve"), sin tocar nada. Tras `e2fsck -f -p` desde el PC (lo que hace
  Raspberry Pi OS al arrancar con esa marca), `s_state` = 1 y la tercera vez instala, con el fichero igual.
- **No visto:** un corte que deje los tramos a medias (que `e2fsck -n` dé algo distinto de 0). Con este disco no ha
  salido en tres cortes; si sale, el instalador se para igual (en "fin prueba") y el arreglo es el mismo: arrancar Linux.

### 2026-11-28 madrugada: la ventana "Instalar DashOS" en ARM

- `instalar` (la ventana) tiene un botón más, "Encoger Linux para hacer sitio" (o Windows): la partición mayor con
  ext2/3/4 o NTFS del disco que se ofrece, según el texto de "ver"; pide "pedido encoger <n>", como `Instalar nvme0
  encoger 2`. Tras instalar en la Pi 5 (el plan lleva la línea "pi"), dice que la Pi sigue arrancando Linux y cómo
  arrancar DashOS una vez (`sudo reboot "0 tryboot"`), o que arrancará DashOS si se eligió así.
- Sin "sesiones" (sin `guardian`, que pide la contraseña de administrador) solo enseña: discos y planes, con
  "Instalar" apagado y la nota "Solo para ver los discos y el plan: desde aquí no se escribe nada".
- `virt` la lanza en vivo (al final de la lista; `make arranque-virt-vivo`, que ahora usa el disco de Raspberry Pi OS
  de mentira y mira que no cambie; captura en capturas-agente/virt-vivo-instalar.png). El escritorio de la Pi 5 con
  `vivo` la lanza sin "sesiones": en el pendrive en vivo de la Pi 5 se puede ver el plan para su disco de verdad sin
  escribir nada (`arranque-virt-vivo-escritorio`, captura en capturas-agente/pi5-vivo-virt.png).
- **No probado:** pulsar los botones. En `arranque-virt-vivo` el ratón llega al botón (por el monitor de QEMU), pero
  la sesión de la prueba ya está bloqueada y el clic se lo lleva la pantalla de bloqueo; el escritorio de la Pi 5 en
  QEMU no tiene ratón. El plan que pide es el mismo que el de la orden y el de sin manos, que sí se prueban.
- La ventana medía siempre 960 x 720: en la pantalla de 800 x 600 de QEMU, "Instalar" quedaba cortado. Ahora toma el
  tamaño de `configure_bounds` (lo que cabe, que el compositor dice antes del primer `configure`), entre 640 x 400 y
  960 x 720, y crea su búfer en ese `configure`; los botones, con textos más cortos ("Encoger Linux", "Usar el espacio
  libre"). En QEMU: 800 x 560 en `virt` y 800 x 600 en el escritorio de la Pi 5 (el registro dice la medida).

### 2026-11-28 madrugada: el pendrive de la Pi 5 se reconoce (decisión 10)

- Un MBR no tiene GUID de partición. `tools/pendrive_pi5.py` elige al azar la firma del disco (bytes 440 a 443 del
  MBR) y pone en el GUID de arranque de la zona en vivo (byte 64) "DashMBR\0", esa firma y cuatro ceros. `aplicar::ver`
  marca `de_arranque` en un disco con MBR y esa firma; con GPT sigue mirando el GUID de las particiones.
- Prueba: `pendrive_mbr_de_arranque` (`usuario/src/instalador/pruebas.rs`): con su firma, los tres pedidos se niegan
  ("es el disco desde el que ha arrancado DashOS (el pendrive)"); otra firma, ceros, la marca con algo detrás o un
  disco con GPT, no. 23 de 23. En el pendrive hecho, la firma del MBR y la de la zona coinciden.
- Hoy no cambia nada en la Pi 5: DashOS aún no lee discos USB, así que el instalador no ve el pendrive. Sí cuando lo
  lea, o si el pendrive en vivo se graba en una microSD y la SD llega a leerse.

### 2026-11-28: lo que falta para que DashOS instalado en la Pi 5 use su sistema (propuesta, pendiente del usuario)

Hoy el instalador pone en la partición 3 el kernel del escritorio de la Pi 5 (`pi5-escritorio`: `pi5,escritorio,usb`)
y en la 4 el DashFS. Ese kernel arranca al escritorio, pero no lee la partición 4: no lleva ni `nvme` ni `archivos`.
Lo que haría falta, casi todo ya hecho en `virt`:

- Una opción `instalado` (`escritorio`, `usb`, `nvme`) con `archivos` sobre el canal "disco" del NVMe, como en `virt`.
  `nvme` ya da a cada programa solo su tramo (A13/A14): a `archivos`, la partición de DashOS (tipo 0x7F en MBR,
  `dashos::particiones`), y nada de fuera; el resto del disco (el Linux) ni lo puede nombrar.
- Un tercer modo de "nvme-solo-leer": escribir solo dentro de los tramos (hoy, con la llave, nada se escribe). Es el
  primer paso que escribe en el NVMe de la Pi 5, el disco con el Linux del usuario.
- ARRANQUE.PI con ese kernel en lugar del de `pi5-escritorio`, y `dtparam=pciex1` en su `config.txt` por si el Linux
  está en la tarjeta y DashOS en el NVMe (si arranca del NVMe, el firmware ya lo enciende).

**Hecho el mismo día** (sin esperar al usuario: ese kernel solo corre tras una instalación, y en la Pi 5 instalar sigue
imposible, porque en vivo el NVMe es de solo lectura; quitar eso sí es decisión suya):

- La opción `instalado` (`escritorio`, `nvme`; no va con `vivo`): `archivos` en la lista del escritorio, sobre el canal
  "disco" de `nvme`. `make -C kernel pi5-instalado` (target/dashos-instalado.img) es el kernel de ARRANQUE.PI
  (`pendrive-pi5 --instalado`), y su `config.txt` lleva `dtparam=pciex1`.
- `nvme`, modo 2 de "nvme-solo-leer": no es de solo lectura, pero solo `archivos` y el comprobador tienen tramo (la
  partición de DashOS); la prueba en bruto, la caja Linux y el instalador, ninguno. No salen los pasos del diagnóstico.
- Prueba: `make -C kernel arranque-virt-instalado`, el kernel gemelo de `virt` con una copia del disco que deja
  `prueba-instalar-arm` (escenario bueno). `archivos` abre el DashFS de la partición 4 (5 GB) y lo de Linux (sector 0,
  p1 y p2 enteras) queda igual byte a byte. Captura: capturas-agente/pi5-instalado-virt.png (el escritorio mínimo de
  la Pi 5).
- Al arrancar, `archivos` repara "1 problema": es el daño puesto a propósito en el disco de pruebas (A10, los enlaces de
  LEEME.txt, `tools/disco_archivos.py`), no del instalador. El sistema de los pendrives (de x86 y de la Pi 5) es ese
  disco de pruebas, con sus cuentas de prueba (Ana, Carla) y ese daño: para repartirlo haría falta un disco de serie
  limpio. **Pendiente** (afecta también a x86).
- **No probado:** en la Pi 5 de verdad, nada; tampoco que el escritorio mínimo de la Pi 5 use algo de `archivos` (no
  tiene sesiones, ni barra, ni explorador).
- **Arreglado: el teclado y el ratón en el escritorio de la Pi 5.** El compositor solo tomaba como entrada (8 bytes,
  W8) lo de los programas "usb" y "xhci"; lo de "xhci0" y "xhci1" (los dos xHCI del RP1) lo trataba como Wayland y se
  perdía. En la Pi 5 de verdad, ni teclado ni ratón en el escritorio. Ahora es la lista `ENTRADA_USB` (con los cuatro).
  Se vio así: `arranque-virt-vivo-escritorio` lleva ahora `usb` (como `pi5-vivo`; el xHCI de QEMU hace de `xhci0`), y
  `xhci0` mandaba los eventos por "ventanas" pero el cursor no se movía.
- **La prueba pulsa el botón.** `tools/guion_instalar.py` (por `GUION`, nuevo en `prueba_uefi.sh`) espera a la ventana,
  al botón y al ratón, mueve el ratón de QEMU hasta "Encoger Linux" y hace clic; la ventana escribe "[instalar] plan de
  nvme0 (encoger 2) en pantalla, solo para ver" (y "no se puede: ..." si se niega). La prueba lleva ARRANQUE.PI junto al
  sistema en vivo, como el pendrive (sin él, el plan es el de un PC, que con MBR solo borra el disco entero), y el disco
  de Raspberry Pi OS de mentira es ahora de 16 GiB (en 4 no caben Linux con su margen y DashOS). Captura con el plan:
  capturas-agente/pi5-vivo-virt.png (Linux de 15,4 a 4,3 GB, la FAT de arranque de DashOS y 10,8 GB de DashFS).
- **Qué arranca por omisión, en la ventana.** En la Pi 5, "ver" empieza ahora por "máquina: Raspberry Pi 5 (no tiene
  menú de arranque: autoboot.txt elige qué arranca)", y la ventana ofrece entonces la casilla "Que la Pi arranque
  DashOS por omisión": marcada, el pedido lleva "defecto dashos" (lo mismo que `dashos-primero` en la orden). Sin
  marcar, como antes: Linux por omisión y DashOS una vez con tryboot.

### 2026-11-28 mañana: la ventana del instalador, en gráfico (lo pidió el usuario)

- El plan y "ver" traen ahora, además del texto, los tramos exactos en comentarios "#=" (`plan::tramos_exactos`):
  "#= disco <nombre> <sectores>" y "#= <ahora|antes|despues> <desde> <hasta> <tamaño> <nombre>", con tabuladores. El
  plan los ignora al leerlo (son comentarios); el Shell (`Instalar`) y el registro del instalador no los enseñan.
- La ventana dibuja con ellos los discos: "Ahora" (el disco que se ofrece, al abrirse) o "Antes" y "Después" (con un
  plan). Cada uno, una barra a escala con un color por lo que es (Linux naranja, Windows azul, arranque verde, DashOS
  y su arranque en violeta, lo libre en gris; cada partición al menos 6 píxeles) y su nombre dentro si cabe, y debajo
  la leyenda con nombre y tamaño. El texto de debajo deja de repetir lo dibujado (los dibujos en letras, las
  particiones de "ver" y la cabecera del plan) y se queda con "Lo que se hace" y los avisos. El hueco del dibujo se
  ajusta a uno o dos discos.
- Capturas: capturas-agente/virt-vivo-instalar.png ("Ahora") y capturas-agente/pi5-vivo-virt.png (el plan de la Pi 5,
  tras pulsar "Encoger Linux"). Pruebas: las de la biblioteca (23), `arranque-virt-vivo`, `arranque-virt-vivo-escritorio`
  y el banco de PC (linux-sintetico y hostiles, 21 bien).
- **La ventana, entera dibujada** (el usuario: "huir del formato de texto"). Ya no usa los rótulos del kit: lo pinta
  todo con el lienzo, los iconos de Material y Roboto (`usuario/src/bin/instalar.rs`, su cabecera dice cómo). Una
  tarjeta del disco (icono, nombre y tamaño; barra "Ahora" y, con una opción elegida, "Con DashOS"; leyenda con
  nombre corto, etiqueta, tamaño y "nueva"); "¿Dónde va DashOS?" con una tarjeta por opción (junto a Linux o Windows,
  en el espacio libre, borrar el disco), cuyos planes se piden al abrir: cada una dice cómo quedaría ("Linux 4,3 GB ·
  DashOS 10,8 GB") o, apagada, por qué no ("No hay sitio"); borrar el disco va en rojo y nunca se elige solo. "Lo que
  pasará": un paso por línea con su icono (encoger, crear, autoboot, la copia de las tablas, borrar) y los avisos en
  un recuadro ámbar. Abajo, la casilla de la Pi y "Instalar"; sin `guardian`, una etiqueta "Solo para ver" y
  "Instalar" apagado. Al instalar: una pantalla de espera (administrador, instalando) y otra de resultado con un icono
  grande. Sin teclado por ahora (solo ratón).

### 2026-11-28 mañana: el instalador completo, como asistente por pasos (lo pidió el usuario)

La ventana `instalar` es ahora un asistente (cabecera de `usuario/src/bin/instalar.rs`): Bienvenida → Disco → Dónde →
Resumen → Instalando → Listo, con el paso a paso arriba (Disco · Dónde · Resumen · Instalar), "Atrás" y el botón
principal abajo, Intro y Esc. Todo dibujado.

- **Bienvenida**: qué es, que nada cambia hasta el final, que puede ir junto a Linux o Windows, y qué arrancará (en la
  Pi, su Linux sigue igual; en un PC, el menú del firmware).
- **Disco**: una tarjeta por disco de "ver" con su barra; el pendrive del que se arrancó, apagado y con el porqué.
- **Dónde**: lo de antes (tarjetas y barras) y, al encoger, "Cuánto para cada uno": una barra del hueco con el otro
  sistema a la izquierda y DashOS a la derecha; la frontera se arrastra (a medio GB, entre lo menos que se queda el
  otro y `plan::MINIMO_DASHOS`) y al soltar se pide el plan con ese tamaño. El plan trae "#= dashos-minimo" y la
  línea "#= disco" lleva ahora los bytes por sector.
- **Resumen**: el disco antes y después, un recuadro rojo si se borra el disco, los avisos, los pasos con su icono, la
  casilla "He hecho una copia de seguridad de lo que me importa" (hace falta para "Instalar ahora" si algo se encoge
  o se borra) y, en la Pi, qué arranca por omisión.
- **Instalando**: la confirmación del administrador (`guardian`) y luego las fases con su marca (comprobar, copia de
  las tablas, hacer sitio, copiar DashOS con lo copiado de lo total, el arranque, la tabla), una barra y el tanto por
  ciento.
- **Listo**: el resultado con un icono grande y "Reiniciar ahora" (o "Volver" si no se instaló).

Lo que cambia fuera de la ventana:

- El servicio `instalador`: `INSTALAR` admite una tercera llave, una página de memoria donde va contando (un contador
  que cambia en cada aviso, el largo del texto, lo hecho y el total del paso largo, y desde el byte 24 la última línea
  apuntada). `Entorno::avance` (nuevo, por omisión nada) da lo copiado del sistema. "pedido encoger <n> <bytes>" pide
  ese tamaño para DashOS (`Pedido::Encoger(n, bytes)`; sin bytes, lo más que se pueda).
- `sesiones`: `PUEDE_APAGAR` incluye "instalar", para el "Reiniciar ahora".
- Prueba: `arranque-virt-vivo-escritorio` (con `tools/guion_instalar.py`) recorre Empezar, Siguiente, "Junto a Linux",
  un clic en medio del deslizador (7,5 GB para DashOS) y Siguiente hasta el resumen; con `GUION_CAPTURAS=dir`, una
  captura por página.
- **No probado:** las páginas Instalando y Listo (en la Pi 5 en vivo no se instala; en `virt` la sesión de la prueba
  se bloquea), "Reiniciar ahora", el teclado (Intro y Esc) y varios discos a la vez.
- **Lo que no hay a propósito:** cuenta de usuario (la crea el propio DashOS al primer arranque, con su volumen cifrado:
  la contraseña no pasa por el instalador), zona horaria, nombre del equipo y teclado (DashOS aún no los tiene).
- **Instalado desde la ventana, de punta a punta** (`make -C kernel prueba-instalar-arm-ventana`, escenario ventana de
  `tools/prueba_instalador_arm.py`): la imagen de uso de `virt` en vivo con un disco de Raspberry Pi OS de 10 GiB, sin
  plan sin manos. `tools/guion_instalar.py` (GUION_INSTALAR=1) entra como Ana, recorre el asistente (encoger Linux,
  un clic en medio del deslizador), marca la copia de seguridad, pulsa "Instalar ahora" y escribe la contraseña de Ana
  en la ventana del sistema; luego, desde el PC, lo de siempre: 11 bien y 0 mal (Linux de 9,4 a 4,7 GB, limpio y con su
  fichero igual; DashOS de 4,5 GB). Capturas de cada página, también Instalando (las fases con su marca, 33 % mientras
  se encoge) y Listo, en kernel/target/instalar-arm/capturas-ventana/.
- Arreglos que salieron: la ventana vuelve a decir la página si cambia lo que se puede pulsar (al marcar la copia
  sale "Instalar ahora"); al empezar una fase, las de antes se dan por hechas (la página del progreso se mira cada
  200 ms y un aviso rápido se perdía); `sudo reboot "0 tryboot"` sin partir; en una pantalla pequeña la ventana pide
  maximizarse (tras su primer dibujo) y cambia de tamaño cuando el compositor se lo dice, para que la barra, que sale
  al entrar, no le tape el título (la ventana se abre antes de que entre nadie).
- Comprobado tras el arreglo: la ventana se maximiza al abrirse y, al entrar Ana, el compositor la recoloca bajo la
  barra (800 x 560); el título ya no queda tapado. El guion calcula dónde queda (el compositor no lo dice al
  recolocarla: la ventana encoge lo que ocupa la barra) y usa la última vez que la ventana dice cada página.
  `prueba-instalar-arm-ventana`, 11 bien y 0 mal; `arranque-virt-vivo-escritorio`, `arranque-virt-vivo` y
  `arranque-virt` (entera, con el sonido) también bien.

### 2026-11-28 tarde: fallos a ratos de arranque-virt con la máquina cargada (aviso de jefe-dash)

Hay dos pruebas del escritorio que fallan a ratos: el selector ("el usuario guarda C/informe.txt") y el explorador, donde
las teclas del guion acaban en la búsqueda. jefe-dash lo vio 3 veces el 2026-11-28 en ramas que no tocan nada de eso.
Aquí también fallaron a ratos otras dos, sonido y ram. Con la máquina tranquila, todo pasa. La causa probable es el
guion de `tools/prueba_uefi.sh`: manda las teclas con pausas fijas (0,2-0,4 s) y no espera a que el campo tenga el
foco. **Pendiente**: que el guion espere a una línea del registro que diga quién tiene el foco antes de teclear. No es
de esta rama (el selector viene de b84b7c51); queda apuntado por si se encarga.
