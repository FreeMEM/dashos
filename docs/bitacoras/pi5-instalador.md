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
    que marcar ese disco por otro lado (`DiscoVisto.de_arranque`). Pendiente.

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
