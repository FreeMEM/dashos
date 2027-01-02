# Bitácora: DashOS en la Raspberry Pi 5

Rama `pi5` (desde `revision`). Para el préstamo de una Pi 5 con SSD el 2026-11-13: tenerlo todo listo para que el
usuario grabe una tarjeta, enchufe y haga una foto. La hoja para él: `docs/PI5_PRIMER_ARRANQUE.md`.

## 2026-11-12: primer arranque, sin cable serie

### El camino de arranque: el firmware de la Pi, sin UEFI

Dos caminos posibles:

- **(a) El firmware de la Pi 5 carga el kernel directamente** (`kernel_2712.img`, `config.txt`, el árbol de
  dispositivos del firmware). Elegido.
- (b) Un UEFI de terceros para la Pi 5 (el EDK2 de la comunidad, `rpi5-uefi`) y el cargador UEFI de DashOS.

Por qué (a):

- No depende de nada de fuera más que del firmware oficial, que ya está en la EEPROM de la Pi. En la tarjeta solo van
  `config.txt`, el kernel y los `.dtb` oficiales (bajados por el guion, fuera de git).
- Es el mismo camino que la Pi 4: el kernel ya arranca así (`enlace.ld`, 0x80000, el árbol en x0, EL2). Lo nuevo son
  las direcciones de la BCM2712.
- Con (b), el cargador UEFI pasa el control a la imagen de `virt`, enlazada para la RAM de QEMU (1 GB) y con su mapa de
  aparatos: haría falta una tercera variante del kernel igualmente, más un binario de terceros (el proyecto
  `rpi5-uefi` está parado) y su ACPI a medias. A cambio daría GOP y USB del RP1 por el firmware, que es lo que interesa
  para el escritorio: queda como opción para más adelante.

### Lo que dice el árbol oficial de la Pi 5

De `bcm2712-rpi-5-b.dtb` (github.com/raspberrypi/firmware, decompilado con dtc; es un dato, no código):

- el bus `soc@107c000000`: `ranges = <0 0x10 0 0x80000000>`, así que los periféricos están entre 0x10_0000_0000 y
  0x10_8000_0000 (GB 64 y 65);
- el buzón de la VideoCore en 0x10_7C01_3880 (`brcm,bcm2835-mbox`), y el nodo `firmware` con `dma-ranges` vacío: la
  VideoCore ve la RAM con su dirección física, sin el desplazamiento de la Pi 4;
- el UART10 (PL011, el del conector de depuración) en 0x10_7D00_1000, con un reloj de 9,216 MHz;
- el GIC-400 en 0x10_7FFF_9000 (distribuidor), 0x10_7FFF_A000 (CPU), 0x10_7FFF_C000 y 0x10_7FFF_E000 (virtual);
- el temporizador, en las PPI de siempre (la 14 para el físico no seguro);
- PSCI por `smc`, y los núcleos con `reg` 0x000, 0x100, 0x200 y 0x300: el Cortex-A76 marca MT en MPIDR y el número
  del núcleo va en Aff1, no en Aff0;
- `atf@0`: de 0 a 0x80000 es del firmware de seguridad (no-map);
- un nodo `fb` (`brcm,bcm2708-fb`) sin dirección: la pantalla se pide al firmware por el buzón; no hay
  `simple-framebuffer` en el árbol estático (el firmware podría añadirlo; si lo hace, se usa ese).

### Lo hecho

- **`pi5`** (característica del kernel, implica `diagnostico`): `placa.rs` con la ventana de periféricos de 64 a 66 GB y
  el UART10; las tablas del arranque (`arranque.s`) y el mapa del kernel (`mapa.rs`) proyectan esos dos GB como
  dispositivo fuera del mapa lineal; el UART se deja como lo dejó el firmware (o a 115200 con su reloj). `make pi5`
  saca `target/kernel_2712.img` (1,7 MB).
- **La imagen en 0x80000**: `config.txt` lo pide (`kernel_address=0x80000`). Si el firmware la deja más arriba (lo de
  siempre para 64 bits es 0x200000), el arranque se copia solo a 0x80000: el bucle de la copia va al final de la imagen
  (sección `.reubicar`), así que el destino nunca llega a pisarlo.
- **El número de núcleo** (`arranque.s`, `vectores.s`, `nucleos.rs`): Aff1 si MPIDR marca MT, Aff0 si no; y PSCI
  enciende los núcleos con esa misma afinidad. Antes, en la Pi 5 los cuatro se habrían creído el núcleo 0. En QEMU
  (Cortex-A72 y A76 sin MT) no cambia nada.
- **El orden de los colores** del buzón: se pide el orden 0, el mismo que el compositor de la Pi 4 (el píxel queda
  0x00RRGGBB en little-endian).
- **La consola en pantalla y el diagnóstico** (característica `diagnostico`, `pantalla.rs`, `diagnostico.rs`,
  `base/pantalla.rs`): la pantalla del árbol (`simple-framebuffer`) o, si no hay, la que se pide al firmware por el
  buzón (tamaño del monitor, 32 bits, alineada a 4 KB). Arriba, un panel con letra grande; abajo, todo el registro del
  kernel y de los programas. Letra Roboto Mono en mapa de bits de 12 x 24 (`tools/fuente_consola.py`, OFL), estirada
  a 18 x 36 en una pantalla de 1920. Colores que no cambian si el firmware cambia rojo y azul (verde, magenta, grises).
  Cada línea del panel se pinta en cuanto se sabe: placa y revisión, temperatura, CPU (MIDR), `ID_AA64MMFR0_EL1`
  (BigEnd, BigEndEL0, TGran4), la prueba de verdad del big-endian en EL0 (el programa `hola` compilado en big-endian,
  con E0E, en el núcleo 1: acaba con 5 si leyó 0x11 primero de 0x11223344), memoria, núcleos y la caja Amiga (sus
  líneas importantes suben solas al panel). El pánico también sale en el panel.
- **Los programas**: con `diagnostico`, `inicio` lanza solo la consola y la caja Amiga (sin escritorio, USB ni disco).
  La caja corre el JIT, exec y dos nativas y `saludo.exe`; `ventana.exe` y `hostil.exe` necesitan el compositor y
  salen mal, como se espera (la caja acaba con 12 = 10 + 2 fallos).
- **El hipervisor** no se instala en la Pi 5 por ahora (no hay caja Linux en esta imagen; una cosa menos que pueda
  parar el primer arranque). La línea de la CPU dice igualmente si entró en EL2.
- **Un fallo de antes**, que destapó el diagnóstico: `Cupo::raiz()` creaba el grupo raíz con el repartidor de páginas
  tomado; si el montón necesitaba una página nueva para ese `Arc`, el núcleo se quedaba esperándose a sí mismo. Ahora
  lee los bytes antes. Hasta hoy no se veía porque la primera llamada caía siempre con sitio en el montón.
- **La tarjeta**: `tools/preparar_pi5.py` (`make tarjeta-pi5`) hace `~/.cache/dashos-pi5/dashos-pi5.img`, 65 MB: MBR,
  una FAT32 de 64 MB con `config.txt`, `kernel_2712.img`, `bcm2712-rpi-5-b.dtb`, `bcm2712d0-rpi-5-b.dtb` y `LEEME.txt`.
  Sin root (mkfs.fat, mtools, sfdisk). Los `.dtb` se bajan a `~/.cache/dashos-pi5/firmware-stable`.
- `config.txt`: `kernel=kernel_2712.img`, `kernel_address=0x80000`, `os_check=0` (si no, el firmware busca un árbol
  de Linux compatible), `enable_uart=1` y `uart_2ndstage=1` (el UART de depuración, con el registro del firmware),
  `disable_fw_kms_setup=1` y `hdmi_force_hotplug=1`, todo bajo `[pi5]`.

### Pruebas

- `make arranque-virt-diag` (nueva): la imagen de `virt` con `diagnostico`, por UEFI, con la ramfb. Comprueba las
  líneas de `pruebas/arranque_virt_diag.txt` (pantalla, CPU, memoria, cuatro núcleos, el big-endian en EL0 BIEN, la
  caja con `saludo.exe` bien) y mira la captura (`tools/captura_diag.py`: panel pintado, líneas en verde, registro
  con texto). BIEN. Probada también a 1920 x 1080 (`DASHOS_PANTALLA`) y con `-cpu cortex-a76`.
- `make pi5` y `make tarjeta-pi5`: la imagen sale; la tabla de particiones y el `config.txt` se comprobaron con sfdisk
  y mtools, y el kernel de la FAT es igual al de `target/`.
- Lo de siempre, tras los cambios (el número de núcleo, el arranque y `Cupo::raiz` tocan a todas las placas):
  `make prueba` ("BIEN: esperado.txt" y "BIEN: cargador hunk"), `make arranque-virt` (las cinco BIEN),
  `arranque-virt-vm` y `arranque-virt-2`, todas BIEN.

### Lo que solo se sabe en la Pi 5

Sin probar, escrito con el árbol y la documentación pública: que el firmware cargue la imagen y salte a ella con
`kernel_address=0x80000` (y, si no, que la copia funcione); que el buzón dé la pantalla (y en qué HDMI); que el
mensaje del buzón vaya con la dirección física; que el UART10 esté encendido; que PSCI encienda los núcleos con
MPIDR 0x100...; que el GIC-400 y el temporizador vayan como en la Pi 4; y, sobre todo, lo que dirá la CPU del
big-endian en EL0.


## 2026-11-13: el escritorio en la pantalla del firmware (paso 4)

- Característica `escritorio` (con `diagnostico`): `inicio` lanza la consola, el compositor, `ventana-a`, `ventana-b`,
  Ajustes y la caja Amiga, ahora con el canal "ventanas". El compositor recibe la pantalla que tenía la consola del
  kernel (`pantalla_del_kernel` en `inicio.rs`, como la de UEFI: la memoria como objeto del firmware y sus medidas),
  y la consola deja de pintar (`pantalla::ceder`). Para que el compositor pueda proyectarla aunque caiga en RAM del
  árbol, la pantalla apartada queda también como reserva (`Paginas::apartar`).
- Sin `sesiones` ni `archivos`: nada de fondo, barra, centro ni SYS:. La caja abre su ventana Amiga (ventana.exe) en el
  escritorio; sin teclado ni ratón, se cierra sola a los 40 s.
- `make pi5-escritorio` saca `target/dashos-escritorio.img`; `make tarjeta-pi5` lo mete en la tarjeta, y se elige en
  `config.txt` (la línea `kernel=`). Lo que arranca por defecto sigue siendo el diagnóstico.
- Prueba: `make arranque-virt-escritorio` (QEMU virt, la ramfb pasa de la consola al compositor): BIEN; captura en
  `capturas-agente/pi5-escritorio-virt.png` (las dos ventanas de prueba, Ajustes y la ventana Amiga). En la Pi 5, sin
  probar.
- Tras el paso 4, otra vez `make prueba`, `arranque-virt` (las cinco), `arranque-virt-vm` y `arranque-virt-2`: BIEN.
  Y `arranque-virt-diag` y `tarjeta-pi5` de nuevo (la tarjeta ya lleva las dos imágenes).

### Lo siguiente: teclado y ratón (el RP1)

En la Pi 5, el USB (dos xHCI), la Ethernet, los GPIO y los UART de la cabecera están en el RP1, un chip aparte detrás
del PCIe (el `pcie@1000120000` del árbol, `rp1_target`; el conector PCIe de fuera, donde va el SSD, es otro, el
`pcie@1000110000`). Para el teclado y el ratón hace falta:

1. **El controlador PCIe de la BCM2712** (Broadcom, de la familia del de la Pi 4: `docs/spec/hw/pcie.md` sirve de
   punto de partida, pero no es igual). El firmware deja el enlace del RP1 entrenado (lo usa para sus UART); falta
   saber si deja también las ventanas de salida y de entrada como hacen falta, o hay que programarlas. Sus
   interrupciones van por un controlador de MSI propio (`msi-controller@...` en el árbol), no por el GIC directamente.
2. **El RP1 por dentro**: su BAR con todos los periféricos (el árbol los describe bajo `rp1`, en la ventana
   0x1F_0000_0000 de la CPU), su controlador de interrupciones propio (que pasa sus fuentes a MSI hacia la BCM2712) y
   encender sus relojes. Raspberry Pi publica el "RP1 peripherals" (documentación pública) con los registros.
3. **Los xHCI del RP1**: son DWC3 de Synopsys en modo anfitrión, que se manejan como un xHCI normal: el controlador
   `xhci` de DashOS debería valer tal cual, con sus registros y su interrupción.
4. La ventana del RP1 en el mapa del kernel (`placa.rs` y `arranque.s`: el GB 124) y la llave de sus registros para
   los servicios.

Es la parte grande: un controlador de PCIe nuevo y el de las interrupciones del RP1, sin poder probarlos en QEMU. El
otro camino es el UEFI de la comunidad (`rpi5-uefi`), que ya trae el PCIe y el USB del RP1 en marcha, con el cargador
UEFI de DashOS: haría falta un kernel para la Pi 5 que entre por UEFI (otra variante de `placa.rs`), y saber qué
deja preparado ese firmware al salir de los servicios de arranque.

### Otras cosas pendientes en la Pi 5

- El hipervisor (caja Linux): apagado en `pi5` hasta ver el primer arranque.
- La tarjeta SD (controlador `brcm,bcm2712-sdhci`) y el SSD (el NVMe del conector PCIe externo, que pide el mismo
  controlador de PCIe que el RP1).
- La GPU (V3D 7.1) y la pantalla por el HVS sin el firmware.
- La RAM por encima de 4 GB (el mapa lineal del kernel llega hasta 4 GB; lo mismo que en la Pi 4 de 8 GB).


## 2026-11-13: el teclado y el ratón por el RP1 (rama `pi5-usb`)

Para la prueba de mañana, sin Pi 5 a mano: código que se diagnostica solo. Un tercer kernel en la tarjeta,
`dashos-usb.img` (`make pi5-usb`, opciones `pi5,usb`), que se elige en `config.txt`; el diagnóstico de siempre
(`kernel_2712.img`) no cambia. El escritorio (`dashos-escritorio.img`) lleva ahora también el USB, con el teclado y el
ratón al compositor.

### Fuentes (sala limpia)

- El árbol oficial `bcm2712-rpi-5-b.dtb` (y el `d0`, igual en esto): el controlador `pcie@1000120000` (registros en
  0x10_0012_0000), su `ranges` (memoria de 32 bits: PCI 0 → CPU 0x1F_0000_0000, casi 4 GB), su `dma-ranges` (PCI
  0x10_0000_0000 → RAM 0, 64 GB; y PCI 0xFF_FFFF_F000 → el MIP de las MSI), el nodo `rp1` (`ranges`: 0xC0_4000_0000 del
  RP1 → PCI 0, 0x410000) y sus `usb@200000` y `usb@300000` (`snps,dwc3`, `dr_mode = "host"`, interrupciones 31 y 36 del
  RP1).
- "RP1 Peripherals" (Raspberry Pi, pública; `~/.cache/dashos-pi5/docs/rp1-peripherals.pdf`, fuera de git): los
  periféricos se ven por la BAR 1 y la SRAM por la BAR 2 (2.3.1); el USB son dos xHCI DWC3 v3.30b, xHCI 1.2, dos puertos
  cada uno (uno USB 2 y uno USB 3), en 0x4020_0000 y 0x4030_0000 (cap. 5); el bloque `pcie` (MSI-X) en 0x4010_8000.
- La documentación de `config.txt`: `pciex4_reset=0` hace que el firmware no reinicie el PCIe del RP1 y deje su
  configuración al sistema que arranca. Es lo que usa DashOS: no hay que levantar el enlace (eso solo está documentado
  en código de Linux).
- `docs/spec/hw/pcie.md` (el controlador de la 2711) para los registros MISC_*, `EXT_CFG_*` y `RGR1_SW_INIT_1`.
  **Supuesto**: que la 2712 los tiene en los mismos sitios (el `reg` mide 0x9310 en las dos).
- La norma PCI/PCIe (cabecera, capacidades, estado del enlace, orden), la de xHCI 1.2, y la referencia pública de
  registros del DWC3 de la Zynq UltraScale+ (UG1087) para GSNPSID (0xC120) y GCTL (0xC110), que solo se leen.
- Huecos que solo se cerrarían con código de Linux, y que la Pi dirá: dónde están los MISC_* en la 2712, el valor de
  `EXT_CFG_INDEX` que deja el firmware, el número de aparato del RP1 (el fabricante, 0x1DE4, es de la lista pública de
  la PCI-SIG), si el firmware deja la ventana de entrada abierta y el bus maestro puesto, la corriente de los puertos
  (sus patillas VBUS van por el banco 1 de GPIO del RP1, "reservado" en la hoja: no se toca) y lo que pida el DWC3 más
  allá de la norma xHCI.

### Lo hecho

- **El mapa**: la ventana del RP1 (el GB 124, 0x1F_0000_0000) entra en los periféricos de la Pi 5 (`placa.rs`: ahora
  una lista de zonas, `es_periferico` mira las dos; `mapa.rs` proyecta como dispositivo solo los GB de esas zonas). Las
  llaves de registros ya no pueden cruzar el hueco de en medio (`proyectar_dispositivo` mira el principio y el final).
- **`kernel/src/rp1.rs`**, sin dependencias, con pruebas en el PC (`make prueba` las corre, `rustc --test`): mira, sin
  tocar nada, el controlador (revisión, `MISC_PCIE_STATUS`: modo RC y enlace), el puerto raíz (su número, su bus
  secundario, Gen y anchura del enlace por la capacidad PCIe), la ventana de salida 0 y la de entrada 2 contra el árbol.
  Si el enlace está arriba y `EXT_CFG_INDEX` tiene forma de índice, escribe en él el bus del RP1 y lee su cabecera: si
  es de Raspberry Pi, enciende memoria y bus maestro en su orden si faltan (las únicas dos escrituras). Después lee del
  RP1 por la ventana de salida (la primera palabra de `sysinfo`) y los registros de capacidad de los dos xHCI, sus
  puertos (PORTSC) y el núcleo DWC3. Si la BAR 1 no está donde dice el árbol, usa la de verdad. El modelo falso de las
  pruebas: el caso bueno, enlace caído (no escribe nada), controlador que no contesta, índice raro y otro aparato (no se
  toca), ventana de entrada cerrada (lo dice y sigue) y la BAR 1 en otro sitio.
- **El panel** (`pantalla.rs`, con `usb`: 21 líneas): en lugar de la caja Amiga, cinco líneas (PCIe, ventanas, RP1,
  USB0, USB1), "Teclado y ratón" con la última tecla o movimiento, y debajo lo que importa de `xhci0`/`xhci1`.
  Cada línea del RP1 cabe en las 104 columnas de una pantalla de 1920 (lo comprueba la prueba).
- **Las llaves** (`inicio.rs`, `diagnostico::usb_pi5`): de cada xHCI que contesta, 64 KB de registros y un permiso DMA
  con el desplazamiento del `dma-ranges` (bus = física + 64 GB). Sin interrupciones: se sondea cada 10 ms (las MSI del
  RP1 y su MIP, para más adelante: el MIP solo está descrito en código de Linux).
- **El xHCI** (`usuario/src/xhci_comun.rs`; `xhci`, `xhci0` y `xhci1` solo cambian el nombre): dice la versión, los
  puertos, las ranuras, si es de 64 bits, los búferes de trabajo que pide (y se los da: scratchpad, hasta 32 páginas;
  el de QEMU no pide ninguno, un DWC3 puede pedirlos), PPC; prueba el DMA con una orden vacía ("DMA bien" o "MAL ... HSE:
  el DMA no llega"); da corriente a los puertos si PPC; espera hasta 1,5 s a que algo se conecte (tras el reinicio un
  aparato tarda); escribe el PORTSC de cada puerto, y de cada aparato su fabricante:producto, su clase y su primera
  interfaz; si uno no se configura, en qué paso y con qué código. Vigila el HSE mientras corre. Sin compositor, cada tecla
  y cada movimiento salen en el registro.
- **La tarjeta**: `dashos-usb.img` dentro, y `pciex4_reset=0` en `config.txt` (no persiste, solo vale ese arranque).

### Pruebas

- `make arranque-virt-usb` (nueva, `pruebas/arranque_virt_usb.txt`): la imagen `virt,usb` en QEMU con el xHCI de QEMU
  como `xhci0`, un concentrador, un teclado y un ratón. El panel dice "sin PCIe de la BCM2712 en el árbol (no es una Pi
  5)" y sigue; `xhci0` dice "DMA bien", los aparatos (0409:55aa el concentrador, 0627:0001 el teclado y el ratón) y las
  teclas que manda el monitor. Captura en `capturas-agente/pi5-usb-virt.png`.
- `rp1.rs` en el PC: 8 pruebas, bien.
- Tras fusionar `revision` (7b7e5a7) en la rama: `make prueba` ("BIEN: esperado.txt" y "BIEN: cargador hunk", y las
  pruebas de `rp1.rs`), `make arranque-virt` (las cinco BIEN), `arranque-virt-vm`, `arranque-virt-2`,
  `arranque-virt-diag`, `arranque-virt-escritorio` y `arranque-virt-usb`: todas BIEN.
- `make tarjeta-pi5`: la tarjeta lleva `kernel_2712.img`, `dashos-usb.img` y `dashos-escritorio.img` (este, ahora con
  `usb`), y `pciex4_reset=0` en `config.txt`; el `dashos-usb.img` de la FAT es igual al de `target/`.
- Sin probar en una Pi 5: todo lo del RP1. Ni el escritorio con `usb` en QEMU (allí no hay RP1; la imagen `virt` del
  escritorio no lleva `usb`).

### Qué mirar en la foto de `dashos-usb.img`

1. "PCIe del RP1": si dice enlace CAÍDO, el firmware reinició el PCIe (¿se perdió `pciex4_reset=0`?) y no se sigue.
2. "Ventanas": si la de entrada no cuadra, el DMA no llegará (lo confirmará `xhci0`: "MAL ... HSE").
3. "RP1": `1de4:xxxx` y un `sysinfo` que no sea "fallo de bus". Si en su lugar sale "EXT_CFG_INDEX vale ..." o "no
   Raspberry Pi", los registros de configuración de la 2712 no están donde en la 2711: apuntar el valor.
4. "USB0" y "USB1": versión, 64 bits, scratch, y qué puerto tiene "algo".
5. Debajo: "DMA bien" de cada uno, los aparatos con fabricante:producto y "HID de arranque: 1 teclado y 1 ratón".
6. "Teclado y ratón": la última tecla.

### Lo que queda

- Las interrupciones del RP1 (sus MSI-X por el bloque `pcie` del RP1 y el MIP de la BCM2712 hacia el GIC, SPI 128 a
  191 según el árbol): hoy se sondea cada 10 ms. El MIP solo está descrito en código de Linux: hará falta una
  especificación de analista o probarlo en la Pi.
- Levantar el enlace sin el firmware (si algún día `pciex4_reset=0` no basta): también solo en código de Linux.
- La corriente de los puertos USB (VBUS) si el firmware no la deja puesta.


## 2026-11-27: el SSD NVMe del conector PCIe, en solo lectura (rama `pi5-nvme`)

Papel: implementa (sala limpia). Fuente: `docs/spec/hw/pcie-bcm2712.md` (la escribió un analista); además
`docs/spec/hw/pcie.md`, la norma PCI/PCIe y la de NVMe, y el árbol del firmware (`bcm2712-rpi-5-b.dtb`, un dato). Nada
de Linux ni de U-Boot. Para la prueba del fin de semana: que DashOS vea el SSD del HAT y lo lea, **sin escribir nada en
él** (el instalador, `docs/bitacoras/pi5-instalador.md`, pieza 2).

### Lo hecho

- **`kernel/src/pcie1.rs`** (sin dependencias, con pruebas en el PC, como `rp1.rs`): levanta el pcie1 en el orden de
  la especificación (§4.4) y cuenta los pasos 1 a 9 de su §9.2, cada uno en su línea del panel con BIEN o MAL y lo
  leído. Los cuidados: no lee nada del pcie1 con su puente en reinicio (lo mira antes en `bcm_reset`); PERST# activo a
  mano antes y después del reinicio del puente (y apunta cómo lo deja el reinicio: hueco 6); el rescal solo si no está
  hecho (y START vuelve a 0 siempre); la PLL a 54 MHz por MDIO y lo de la 2712 (que una lectura fallida dé todo unos)
  antes de tocar el bus 1; el bus 1 nunca con el enlace caído (lo mira antes de cada acceso); solo la línea 43 del
  controlador de reinicios (nunca la 42 ni la 44, la del RP1); el GPIO 28 del RP1 (la corriente) no se toca; el puente
  no se deja en reinicio. Ventana de entrada: la BAR1 a la RAM como Linux (PCI 0x10_0000_0000, 64 GB, CPU 0); las BAR2
  a BAR10, apagadas si estaban abiertas (sin MSI no hace falta la del MIP). Ventana de salida 0 como el árbol. Enlace a
  la generación del árbol; si no sube, una vez a Gen1. CLKREQ# en modo "safe" y CRS visible. Puerto raíz: buses 0/1/1,
  E/S y prefetch apagadas, memoria y bus maestro. Aparato: reintenta mientras conteste CRS (hasta 1 s), exige clase
  010802 y cabecera 0, mide las BAR con memoria y bus maestro apagados, pone la BAR0 al principio de la ventana (PCI
  0x8000_0000, CPU 0x1B_8000_0000) y las demás de memoria detrás, alineadas; orden 0x0406 (sin INTx). Lee CAP, VS, CC y
  CSTS del NVMe por la CPU.
- **El mapa**: el GB 110 (0x1B_8000_0000, el principio de la ventana de salida del pcie1) entra en las zonas de
  periféricos de la Pi 5 (`placa.rs`); `mapa.rs` lo proyecta como dispositivo. Los registros del controlador quedan
  apartados para el kernel (`reservar_kernel`): ninguna llave puede darlos a un proceso.
- **`diagnostico::nvme_pi5`**: lee el nodo `pcie@1000110000` (status, `max-link-speed`, `brcm,clkreq-mode`,
  `brcm,tperst-clk-ms`, `aspm-no-l0s`, `ranges`, `dma-ranges`, `msi-parent`, `vpcie3v3-supply`, `brcm,fifo-qos-map`) y
  sus `resets` por phandle (el rescal, sin argumento; `bcm_reset` con la línea), y da a `pcie1` los registros con
  lectura de sondeo y una espera por el contador. `rp1.rs` usa ahora lo mismo para su puente.
- **`rp1.rs`**: `HARD_DEBUG` en 0x4304 (no 0x4204), y el estado del puente del RP1 se lee en `bcm_reset` (línea 44), no
  en `RGR1_SW_INIT_1` (0x9210), que la 2712 no usa (§4.1). Nada más cambia; una prueba nueva.
- **Las llaves** (`inicio.rs`, opción `nvme` del kernel): la BAR0 como registros de `nvme` y un permiso DMA con el
  desplazamiento del `dma-ranges` (bus = física + 64 GB), sin interrupción (sondea). Y "nvme-solo-leer" (datos, una
  página), que `nvme` pide como obligatoria en todas las listas de la Pi 5: sin ella no se lanza. Su primer byte es el
  modo: 1 en `pi5-nvme` (diagnóstico), 0 en vivo.
- **`nvme` en solo lectura** (`usuario/src/bin/nvme.rs`, `docs/referencia/servicios.md`): escribir, vaciar y descartar
  dan -6 a todos (también por el anillo), y `enviar` no deja salir más órdenes que Identify, Get Log Page, crear colas y
  Read, pase lo que pase más arriba. Escribe los pasos 10 a 13 ("[nvme] paso N ..."), que `pantalla.rs` pone en su
  línea del panel. En modo diagnóstico, al acabar avisa de apagado al disco (`CC.SHN`) y se queda quieto (sin salir:
  `inicio` lo relanzaría). Busca ahora sus llaves por nombre (antes, por número: sin interrupción y con la copia
  "yo:disco", la 4 se tomaba por el canal).
- **Las imágenes**: `make pi5-nvme` (opciones `pi5,nvme`: la consola y `nvme`, `target/dashos-nvme.img`), en la
  tarjeta como `dashos-nvme.img` (se elige con `kernel=`). `vivo` lleva ahora `nvme`: en el pendrive (`pi5-vivo`), `nvme`
  sirve "nvme" (va antes que `disco-vivo` y el instalador, que lo nombran después) y el instalador vuelve a tener
  "nvme": lista el disco y sus particiones; si quisiera escribir, -6. `pi5`, `pi5-usb`, `pi5-le` y `pi5-escritorio` no
  cambian. En `virt` sin `nvme`, nada cambia.
- **`config.txt`**: `dtparam=pciex1` en la tarjeta (`preparar_pi5.py`) y en el pendrive (`pendrive_pi5.py`), con su
  porqué: sin él, el nodo dice "disabled" salvo que el firmware vea un HAT+ o arranque del NVMe (§2.4). Su LEEME y
  `docs/PI5_PRIMER_ARRANQUE.md` dicen qué mirar.

### Qué mirar en la foto de `dashos-nvme.img`

Trece líneas numeradas en el panel, cada una con BIEN o MAL (verde o magenta). La primera en MAL dice dónde se paró:

1. Árbol: "pcie1 okay". Si dice apagado, falta `dtparam=pciex1` (sigue igualmente).
2. Firmware: cómo encontró el puente, el enlace, PERST#, la BAR1 y la WIN0 (cierra los huecos 1 y 2 de la
   especificación; el detalle de todas las ventanas va al registro, `pcie1: firmware: ...`).
3. Corriente: BIEN si el enlace subió; "MAL?" si el enlace no ve a nadie: el LED del HAT, el cable y el SSD.
4. Controlador: revisión, rescal (antes o ahora), MDIO, ventanas releídas. Si "no contesta", el puente o el reloj.
5. Enlace: "Gen2 x1" es lo esperado. Si cae, la historia: "Detect" (nadie: corriente, cable), "Polling" (la PLL),
   "Recovery" (señal o velocidad). Si a Gen2 no sube, lo intenta solo a Gen1 y lo dice.
6. Puerto raíz: buses 0/1/1. 7. Aparato: fabricante:aparato y clase 010802. 8. BAR: la BAR0 en PCI 0x80000000 (CPU
   0x1b80000000). 9. Registros NVMe: versión, colas, TO y si el cargador lo dejó encendido (hueco 2).
10. DMA e Identify: modelo, serie y firmware. Si "no acaba", el DMA no llega: ventana de entrada (línea 4).
11. Espacio de nombres: sectores y su tamaño. 12. Sectores 0 y 1: la firma 55aa, la firma del disco y las particiones
   (Raspberry Pi OS: p1 0c, la FAT; p2 83, la ext4). 13. Fin: aviso de apagado hecho.

### Pruebas

- `pcie1.rs` en el PC (`make prueba` lo corre): 22 pruebas, bien. El modelo falso lleva la cuenta de lo prohibido (leer
  el pcie1 con el puente en reinicio, tocar el bus 1 con el enlace caído, tocar otra línea de `bcm_reset`) y falla si
  pasa. Casos: todo bien (con los valores de las tablas de §4.5.2, §4.5.3 y §4.5.4), el firmware lo dejó suelto (PERST#
  activo antes del reinicio), rescal sin hacer y rescal que no acaba, enlace solo a Gen1, sin corriente ("Detect"),
  sin PLL ("Polling"), aparato que no es NVMe (no se tocan sus BAR), nadie en el bus 1, CRS un rato y CRS para siempre,
  BAR raras (de E/S, sin BAR0, de 4 GB, de 32 bits con otra de 64 detrás), el controlador o `bcm_reset` que no
  contestan (no se escribe nada más), una lectura que falla a medias (no se suelta PERST#), MDIO mudo, no es complejo
  raíz, apagado en el árbol (sigue), árbol sin ventanas o fuera del mapa, la ventana de salida que no llega, el NVMe que
  dejó encendido el cargador, `tperst-clk-ms`, y los códigos de tamaño. Ninguna línea del panel pasa de 120 columnas.
- `rp1.rs`: 9 pruebas (una nueva: `HARD_DEBUG` en 0x4304 y el puente por `bcm_reset`), bien.
- `make arranque-virt-nvme` (nueva, `pruebas/arranque_virt_nvme.txt`): la imagen `virt,nvme` con un NVMe de QEMU que
  imita el SSD de Raspberry Pi OS (4 GiB disperso, MBR con firma 2a5f1e70, p1 FAT32 "bootfs", p2 ext4 "rootfs"; hecho
  con `prueba_instalador_arm.disco_raspberry`, `make disco-rpi`). "pcie1: ... no es una Pi 5"; pasos 10 a 13 BIEN (modelo
  "QEMU NVMe Ctrl", 8388608 sectores de 512, "MBR 55aa, firma del disco 2a5f1e70; p1 0c en 8192, 512 MB; p2 83 en
  1056768, 3580 MB", "aviso de apagado hecho", CSTS 0x9). "BIEN: el disco no cambió" (su sha256, antes y después).
- `make arranque-virt-vivo-escritorio` (la gemela del pendrive): ahora con ese disco. `nvme` en solo lectura sirve
  "nvme"; el instalador lista "disco nvme0 4,0 GB (Mbr)", "1: FAT, FAT32 "bootfs" (512 MB)" y "2: Linux, ext4 "rootfs"
  (3,4 GB)". BIEN, y "BIEN: el disco no cambió".
- `make prueba` ("BIEN: esperado.txt" y todas las de PC), `arranque-virt-vivo` (BIEN, sin cambios: allí `nvme` no lleva
  solo lectura) y `arranque-virt` (BIEN: las seis, y el disco leído en Linux). Ojo: la primera vez el worktree tenía un
  `third_party/Emu68` sin los parches de `patches/emu68` y la caja Amiga caía en la prueba de la línea A; con el clon
  parcheado, bien. Nada que ver con el NVMe.
- Compilan `pi5`, `pi5-usb`, `pi5-escritorio`, `pi5-vivo` y `pi5-nvme`; `pendrive-pi5` y `tarjeta-pi5` salen
  (`~/.cache/dashos-pi5/`): la tarjeta lleva `dashos-nvme.img` (igual al de `target/`) y las dos `dtparam=pciex1`.
- Sin probar en QEMU: el rechazo de escribir (-6) de punta a punta (el instalador no llega a escribir en estas pruebas;
  lo que lo impide está en dos sitios de `nvme.rs`, mirado a mano). Sin probar en una Pi 5: todo lo del pcie1.

### Huecos

- **Todo el pcie1 es sin probar en una Pi 5.** QEMU no emula la BCM2712: solo el modelo falso.
- La corriente del conector (GPIO 28 del RP1, banco "reservado"): no se toca; se confía en el firmware (§5). Si el LED
  del HAT está apagado, DashOS no puede hacer nada.
- `pciex4_reset=0` sigue en `config.txt`: la especificación deduce (sin comprobar) que con 1 el HAT se queda sin
  corriente.
- El modo CLKREQ# es siempre "safe" (el único que describe la especificación); si el árbol dice otro, se dice y se usa
  "safe". `brcm,fifo-qos-map`: un byte por cuarto, 4 bits cada uno, en el orden de los bytes de la celda; con <3 3 3 3>
  da 0x3333 como dice la especificación, con otros valores no se sabe el orden.
- Las ventanas de entrada BAR2 a BAR10 se apagan si estaban abiertas (la del MIP también): sin MSI no hacen falta. La
  BAR1 abre los 64 GB, como Linux; cerrarla a 1 GB (§4.5.2, "propuesta para después") queda para cuando funcione.
- Sin interrupciones: `nvme` sondea (las MSI por el MIP1, §7, para más adelante).
- En vivo, `nvme` no avisa de apagado al disco (sigue sirviéndolo). Al quitar la corriente sube el contador de
  apagados no limpios del SMART; no se pierde nada, porque no se escribe.
- El kernel instalado (`ARRANQUE.PI`, el escritorio) no lleva `nvme` ni `dtparam=pciex1` en su `config.txt`. (Hecho
  el 2026-11-28: `pi5-instalado`, ver `docs/bitacoras/pi5-instalador.md`.)
- Si la Pi deja el firmware con el puente del pcie1 suelto, PERST# se pone activo antes de reiniciarlo: si el cargador
  dejó el NVMe trabajando, se corta (en lectura no se pierde nada).

## 2026-11-28: el teclado y el ratón no llegaban al compositor

El compositor solo tomaba como teclas y ratón lo de los programas "usb" y "xhci"; lo de `xhci0` y `xhci1` (el RP1) lo
leía como Wayland y se perdía. En el escritorio de la Pi 5 con `usb` no habría habido ni teclado ni ratón. Arreglado
con la lista `ENTRADA_USB` del compositor; visto en QEMU con `arranque-virt-vivo-escritorio` (que ahora lleva `usb` y
pulsa un botón con el ratón). Nada probado aún en la Pi 5 de verdad.

## 2026-12-12: el primer arranque de verdad, y tres fallos que solo salían en la placa

Hasta hoy, todo lo de la Pi 5 se había probado en QEMU `virt`, que no pasa por el código de la placa. La sesión de las
gráficas nativas (rama `gpu-pi5`, `docs/GPU_NATIVA_LOOP.md` allí) montó un banco: DashOS arranca una vez por tryboot
desde el Linux de la Pi, con el perro guardián armado, y la Pi vuelve sola a su Linux. Con puntos de control medidos por
el tiempo que la Pi pasa fuera de Linux salieron tres fallos, los tres invisibles en QEMU:

1. `arranque.s`: con `.section` y `.previous`, el ensamblador de LLVM dejaba `cambiar_ttbr1`, `trasladar` y la entrada
   de los núcleos 1 a 3 en `.reubicar`, detrás de `.data`. El mapa del kernel la proyecta como datos sin ejecutar: la Pi
   se colgaba al pasar al mapa nuevo. Ahora `.pushsection` y `.popsection`.
2. `dtb.rs`: el árbol de la Pi 5 que trae Raspberry Pi OS pone `ranges` antes que `#address-cells` en `soc`. Las celdas
   se tomaban de lo leído hasta entonces y no se traducía ninguna dirección del bus: el GIC y el buzón caían 64 GB por
   debajo, en la RAM. Ahora las celdas se fijan al empezar el primer hijo.
3. `pantalla.rs`: la respuesta del firmware a la pantalla se leía en posiciones equivocadas (20, 25, 26 y 30 por 19,
   23, 24 y 28), y la dirección perdía los dos bits altos como en la Pi 4. Además, la Pi 5 da la pantalla a 16 bits
   aunque el buzón pida 32: hace falta `framebuffer_depth=32` en `config.txt` (puesto en `tools/preparar_pi5.py`).

Con los tres, el diagnóstico entero en la pantalla de la Pi 5, grabado en vídeo por el usuario: los 4 núcleos,
big-endian en EL0 de verdad en el Cortex-A76, 4076 MB libres y la caja Amiga con el JIT de Emu68 (saludo.exe, hunks y
las pruebas de la FPU del 68k, bien). Las imágenes `pi5-usb`, `pi5-nvme` y la del escritorio pasan por el mismo
arranque, pero no se han probado en la placa con estos arreglos.

## 2026-12-12 tarde: el teclado y el ratón, en la placa (rama `gpu-pi5`)

Lo pidió el usuario. Probado con el banco de tryboot (`tools/banco_pi5.py`) y fotos de la pantalla, sin cable serie.

- **Lo que deja el firmware** (con `pciex4_reset=0`): el enlace con el RP1 levantado (Gen2 x4), pero el puerto raíz sin
  buses (0x18 a 0), la ventana de salida 0 en CPU `0x1C_0000_0000` → PCI `0x8000_0000`, la entrada 2 en PCI 0 de 64 GB
  y el RP1 sin BAR ni orden. `rp1.rs` ya no solo mira: pone los buses (0/1/1), las ventanas como el árbol
  (`pcie-bcm2712.md` §4.5.2 y §4.5.3; la del MIP cerrada) y las BAR del RP1 (la 1 en PCI 0, con la memoria apagada
  mientras). Después, `sysinfo` 0x20001927 y los dos xHCI (1.10, 3 puertos, scratch 2, DWC3 0x5533330b).
- **El xHCI0 sigue en marcha** (lo usó el firmware) y no se para: reinicio del núcleo DWC3 (GCTL bit 11, UG1087), en
  modo anfitrión y con sus registros globales repuestos.
- **En `xhci_comun.rs`**: la ranura se suelta si algo falla (se agotaban, código 9); la dirección se reintenta tras un
  error de transacción; 10 ms de recuperación tras el reinicio del puerto; un concentrador enchufado en marcha se
  recorre; el punto 0 de un aparato de plena velocidad se mide antes de pedir el descriptor (evaluar contexto).
- **Resultado**: el teclado (3434:0a51, punto 0 de 64 bytes, daba balbuceo) y el ratón (145f:02be), detrás de un
  concentrador (05e3:0610) en el puerto 2 del xHCI0, mandan teclas y movimientos en `pi5-usb`, y el escritorio de la
  Pi 5 (`escritorio,usb`) responde a ellos (lo vio el usuario).
- `make prueba` y `make arranque-virt-usb`: BIEN. Sin probar: `pi5-vivo` y `pi5-instalado` con el USB nuevo.


## 2026-12-12 noche: el escritorio entero de main, en vivo en la placa (rama `gpu-pi5`)

Lo pidió el usuario: probar en la Pi 5 lo de main, no el escritorio de prueba.

- `make -C kernel pi5-entero` saca `target/dashos-entero.img` (opción `pi5_entero`: la lista de servicios de `virt,uso`
  más xhci0 y xhci1 del RP1, sin nvme) y `target/vivo-entero.img` (el DashFS del disco de siempre).
- `tools/banco_pi5.py preparar target/dashos-entero.img --vivo target/vivo-entero.img` lo mete en la zona en vivo con
  su cabecera "DashVivo" y pone `initramfs dashos/vivo.img 0x10000000` en tryboot.txt. Sin la cabecera, el kernel no
  reconoce la zona: arranca sin sistema en memoria, tarda 20 o 30 s y la entrada dice "Wrong password" aunque la
  contraseña esté bien (la primera prueba).
- En la placa (fotos del usuario): idioma y teclado, entrada como Ana, y el escritorio: la barra, los widgets de
  discos y del sistema, el asistente de instalación y la ventana Amiga con el 68k ("Hola desde el 68k", "DashOS lee
  RedoxFS"). El teclado y el ratón responden.
- La entrada tiene un ojo (a la izquierda de la flecha) que enseña la contraseña en claro (lo pidió el usuario).
- Esta imagen no se reinicia sola: para volver a Linux hay que quitar y poner la corriente.

## 2026-12-12 noche: la imagen de usar en la placa (rama `gpu-pi5`)

Lo pidió el usuario: en la Pi 5, lo mismo que la imagen de usar de x86. `make -C kernel pi5-uso` saca el kernel de
`pi5_entero` y `target/vivo-pi5-uso.img`, el disco de las imágenes de usar (`DASHOS_DISCO=uso`, el AmigaOS del usuario
con HippoPlayer y ProTracker en el dock, el fondo de serie y 48 MB libres), de unos 170 MB. Se copia con
`tools/banco_pi5.py preparar target/dashos-entero.img --vivo target/vivo-pi5-uso.img`. Todo va en memoria: lo que se
cambie se pierde al apagar.

- La primera vez salían las demos de la caja (gadtools, guion.exe pidiendo permiso, ventanas de prueba): build.rs solo
  metía la caja de usar con la opción `uso`. Ahora también con `pi5_entero`.
- En la placa (el usuario): sin demos; HippoPlayer y ProTracker abren (la primera vez tardan más de 10 s, luego al
  momento). Antes de la entrada sale el idioma y el teclado, y luego el asistente de instalación: es lo del modo en vivo
  (S56), igual que el pendrive de x86.
- Frente a x86 falta:
  - La red (el Ethernet del RP1): Paq y Hangar no descargan.
  - El sonido.
  - La caja Linux, que pide un pendrive. Lo decide el usuario.
  - Guardar lo que se cambia: todo va en memoria.
  - Instalar en la Pi: el NVMe es de su Linux.
  - La gráfica acelerada: G4 y siguientes.
  - Volver a Linux sin quitar la corriente.
  - Además, las ventanas y partes del escritorio parpadean de vez en cuando, sin mirar aún.
- La prueba `make arranque-virt-cuentas` falla en main, no por esto: `tools/guion_cuentas.py:189` espera
  `"crear Fran 0"` y, desde el paso al inglés, el centro escribe `"create Fran 0"`.

## 2027-01-01: fuera la demo del arranque (rama `pi5-sin-demo`)

Al entrar, la Pi 5 abría sola las ventanas de prueba de la caja Amiga ("Ventana Amiga: 68k en DashOS", "Dash en DashOS",
"GadTools Demo", "ReAction Demo"). Lo avisó el usuario: ya no hacen falta.

- No tenían que estar: `make pi5-entero` compila la caja de usar (`make -C caja uso`), sin pruebas, pero `kernel/build.rs`
  metía la otra (`caja/build`), porque para elegirla solo miraba la opción `uso` y esta imagen usa `pi5_entero`.
- Ahora la lista de servicios y la caja salen de la misma función, `en_uso()`.
- Mirado dentro de la imagen, buscando la huella de cada caja: antes, la de `caja/build`; ahora, las de `caja/build-uso` y
  `caja/build-uso-le`. En la placa, el mismo día: el usuario entra y ya no sale ninguna.
- Los programas de prueba siguen en las imágenes de las pruebas (`make arranque-virt`), que los necesitan.
