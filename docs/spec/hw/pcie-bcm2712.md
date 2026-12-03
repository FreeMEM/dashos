# Controlador PCIe de la BCM2712 (Raspberry Pi 5): el conector externo (pcie1) y un NVMe detrás

Especificación de sala limpia. La escribe el analista leyendo el controlador `pcie-brcmstb` de Linux, el del MIP, los
de reinicio, U-Boot, los árboles de dispositivos y la documentación pública de Raspberry Pi. Quien implemente no
necesita ni debe leer ese código: todo lo necesario tiene que estar aquí.

El objetivo: que DashOS, en una Pi 5, vea un SSD NVMe en el conector PCIe externo (el FFC de 16 patillas, donde va el
M.2 HAT+ u otra placa) y le hable con su controlador NVMe propio (`usuario/src/bin/nvme.rs`). En esta fase **solo
leer** del disco: identificarlo y leer su tabla de particiones (`docs/bitacoras/pi5-instalador.md`, pieza 2).

Es la continuación de `docs/spec/hw/pcie.md` (la BCM2711 de la Pi 4). Lo que ya está allí y no cambia (qué es una
ventana de entrada, la codificación del tamaño, la familia del bloque) no se repite. Lo que cambia, sí.

## 0. Origen y convenciones

- **Fuente principal**: el kernel de Raspberry Pi, `raspberrypi/linux`, rama `rpi-6.18.y` (la rama por defecto),
  commit `16ae2649dcfa`. Es lo que lleva Raspberry Pi OS. Ficheros:
  - `drivers/pci/controller/pcie-brcmstb.c` (el controlador);
  - `drivers/irqchip/irq-bcm2712-mip.c` (el MIP, las MSI);
  - `drivers/reset/reset-brcmstb.c` y `drivers/reset/reset-brcmstb-rescal.c` (los reinicios);
  - `drivers/pci/of.c` (en qué orden se leen `ranges` y `dma-ranges`);
  - `drivers/nvme/host/pci.c` (solo para un detalle de acceso a registros);
  - `arch/arm64/boot/dts/broadcom/bcm2712.dtsi`, `bcm2712-rpi-5-b.dts`, `bcm2712-rpi.dtsi`, `bcm2712-ds.dtsi`;
  - `arch/arm/boot/dts/overlays/pciex1-compat-pi5-overlay.dts` y `pcie-32bit-dma-pi5-overlay.dts`.
- **Mensajes de commit** de esa rama que explican el porqué, por su identificador corto (por ejemplo `987f8da68fec`).
- **Contraste**: `torvalds/linux` commit `f4585067150b`; `raspberrypi/linux` rama `rpi-7.4.y` commit `9e47e62dd6ca`;
  U-Boot commit `ece349ade297` (`drivers/pci/pcie_brcmstb.c` y
  `arch/arm/mach-bcm283x/include/mach/acpi/bcm2711.h`). Se dice siempre cuándo un dato sale de ahí.
- **Árbol del firmware**: `boot/bcm2712-rpi-5-b.dtb` y `boot/bcm2712d0-rpi-5-b.dtb` de `raspberrypi/firmware`
  (commit `46c2fa49622d`), decompilados con `dtc`. Los nodos del PCIe son iguales a los de la tarjeta de DashOS
  (`~/.cache/dashos-pi5/firmware-stable`). Son iguales en la revisión C1 y en la D0.
- **Documentación pública** de Raspberry Pi (`raspberrypi/documentation`, commit `fe7c67259375`): `config_txt/boot.adoc`,
  `raspberry-pi/pcie.adoc`, `raspberry-pi/boot-nvme.adoc`, `raspberry-pi/eeprom-bootloader.adoc`,
  `raspberry-pi/bootflow-eeprom.adoc`, `accessories/m2-hat-plus/about.adoc`; el `boot/overlays/README` del firmware;
  las notas de versión de la EEPROM (`raspberrypi/rpi-eeprom`, `firmware-2712/release-notes.md`, commit
  `53859f6a77ca`); la hoja "Raspberry Pi Connector for PCIe" (RP-008298-DS, 2024-01-15); "RP1 Peripherals".
- **Citas**: `[brcmstb, función]` es `pcie-brcmstb.c` de `rpi-6.18.y`. `[mip, función]`, `[reset]`, `[rescal]`, igual
  con sus ficheros. `[DTB]` es el árbol del firmware. `[doc: fichero]` es la documentación pública.
- **Documentado, código y deducido**: "documentado" es la documentación pública de Raspberry Pi. "Linux hace X" es que
  se leyó en el código. "Se deduce" es una conclusión del analista. **Nada de esto se ha probado en una Pi 5.**
- **Notación**: como en `pcie.md`. Desplazamientos en bytes desde la base del controlador. `[h:l]`, bits de `h` a `l`.
  Registros de 32 bits. Nombres de Linux sin el prefijo `PCIE_`.
- **Direcciones**: "CPU" es la dirección física de la CPU. "PCI" es la dirección en el bus PCIe. En la Pi 5 el bus
  `axi` del árbol traduce sin cambiar nada, así que la dirección del árbol es la de la CPU.

## 1. Los tres controladores

La BCM2712 tiene tres controladores PCIe de la misma familia que el de la 2711. Linux los trata como "7712" (la
variante moderna): `bcm2712_cfg` usa los desplazamientos de la 7712, su forma de PERST#, el reinicio del puente por un
controlador de reinicios y hasta 10 ventanas de entrada. [brcmstb, `bcm2712_cfg`; commit `377bced88c32`]

| Nodo | Etiquetas | Registros (CPU) | Uso en la Pi 5 | `status` en el DTB |
|---|---|---|---|---|
| `pcie@1000100000` | `pcie0` | `0x10_0010_0000`, `0x9310` | ninguno en la Pi 5 | `disabled` |
| `pcie@1000110000` | `pcie1`, `pciex1` | `0x10_0011_0000`, `0x9310` | **el conector externo, x1** | `disabled` (lo enciende `dtparam`, 2.4) |
| `pcie@1000120000` | `pcie2`, `pciex4`, `rp1_target` | `0x10_0012_0000`, `0x9310` | el RP1, x4 | `okay` |

[DTB]

## 2. El nodo del pcie1

### 2.1. Datos

| Dato | Valor | Fuente |
|---|---|---|
| Compatible | `brcm,bcm2712-pcie` | DTB |
| `reg` | `0x10_0011_0000`, tamaño `0x9310` | DTB |
| `linux,pci-domain` | 1 | DTB |
| `max-link-speed` | 2 (Gen2). Lo cambia `dtparam=pciex1_gen` | DTB; [doc: overlays README] |
| `num-lanes` | 1 | DTB |
| Interrupciones | SPI 223 "pcie", SPI 224 "msi", nivel alto | DTB |
| INTA..INTD (`interrupt-map`) | SPI 219, 220, 221, 222, nivel alto | DTB |
| `resets` | `rescal` (sin argumento) y `bridge` = `bcm_reset` línea 43 | DTB |
| `msi-parent` | `mip1` (no él mismo) | DTB |
| `ranges` 1 | memoria de 32 bits, no prefetch: PCI `0x8000_0000` → CPU `0x1B_8000_0000`, 2 GB | DTB |
| `ranges` 2 | memoria de 64 bits, prefetch: PCI `0x4_0000_0000` → CPU `0x18_0000_0000`, 14 GB | DTB |
| `dma-ranges` 1 | PCI `0x10_0000_0000` → CPU `0x0`, 64 GB (memoria de 64 bits) | DTB |
| `dma-ranges` 2 | PCI `0xFF_FFFF_F000` → CPU `0x10_0013_1000` (los registros del MIP1), 4 KB | DTB |
| `brcm,clkreq-mode` | `"safe"` | DTB; `bcm2712-rpi-5-b.dts` |
| `brcm,fifo-qos-map` | `<3 3 3 3>` (bytes) | DTB |
| `vpcie3v3-supply` | `pcie1_3v3` (en el nodo y en su hijo `pci@0,0`) | DTB |
| Sin | `clocks`, `brcm,enable-ssc`, `aspm-no-l0s`, `brcm,tperst-clk-ms`, `dma-coherent` | DTB |

- Números del GIC: SPI + 32. "pcie" = 255, "msi" = 256, INTA..INTD = 251 a 254.
- Los `ranges` del DTB del firmware no son los de `bcm2712.dtsi` (que pone ~4 GB en PCI 0). Son los de
  `bcm2712-ds.dtsi`: la ventana de 32 bits empieza en PCI `0x8000_0000`. El comentario del overlay `pciex1-compat-pi5`
  (parámetro `mmio-hi`) explica el porqué: "para que ninguna BAR empiece en 0x0". **Vale lo del DTB que DashOS
  recibe**: hay que leerlo, no copiar estas cifras.
- Sin `dma-coherent`: se deduce que el DMA del PCIe **no es coherente** con las cachés. Los búferes del NVMe, sin caché
  (como ya hace `nvme.rs`) o con mantenimiento de caché.
- `dma-ranges` 1: el NVMe ve la RAM con **dirección de bus = física + `0x10_0000_0000`**. Igual que el RP1.

### 2.2. Los nodos que lo rodean

| Nodo | Dónde (CPU) | Qué | Fuente |
|---|---|---|---|
| `pcie_rescal` | `0x10_0011_9500`, `0x10` | calibración de resistencias de la fase física, compartida por los controladores | DTB; [rescal] |
| `bcm_reset` | `0x10_0150_4318`, `0x30` | controlador de reinicios genérico de Broadcom; dos bancos de 32 líneas | DTB; [reset] |
| `mip1` | regs `0x10_0013_1000`, `0xC0`; dirección de mensaje PCI `0xFF_FFFF_F000` | el MIP del pcie1 (sección 7) | DTB; [mip] |
| `pcie1_3v3` | regulador fijo; habilita la **patilla 28 del GPIO del RP1**, activa alta; 3,3 V; `regulator-boot-on`; `startup-delay-us` = 20000 | la corriente del conector (sección 5) | DTB; `bcm2712-rpi-5-b.dts` |

- El bus `soc` traduce `0x0` → `0x10_0000_0000`. Por eso `0x119500` del árbol es `0x10_0011_9500`. [DTB]
- La línea 28 del GPIO del RP1 se llama `PCIE_RP1_WAKE` en `gpio-line-names`. El regulador la usa como habilitación.
  [DTB]

### 2.3. Diferencias con el pcie2 (el del RP1)

| Dato | pcie1 (conector) | pcie2 (RP1) |
|---|---|---|
| Registros | `0x10_0011_0000` | `0x10_0012_0000` |
| Líneas | 1 | 4 |
| Interrupciones "pcie"/"msi" | SPI 223 / 224 | SPI 233 / 234 |
| INTA..INTD | SPI 219..222 | SPI 229..232 |
| Línea de `bcm_reset` (puente) | 43 | 44 |
| MSI | `mip1` | `mip0` (SPI 128, 64 vectores, `brcm,msi-offset` 0) |
| Ventana de salida de 32 bits | PCI `0x8000_0000` → CPU `0x1B_8000_0000`, 2 GB | PCI `0x0` → CPU `0x1F_0000_0000`, casi 4 GB |
| Ventana de salida de 64 bits | PCI `0x4_0000_0000` → CPU `0x18_0000_0000`, 14 GB | PCI `0x4_0000_0000` → CPU `0x1C_0000_0000`, 12 GB |
| `dma-ranges` en orden | RAM (64 GB), MIP1 (4 KB) | periféricos del RP1 (PCI 0 → CPU `0x1F_0000_0000`, 4 MB), RAM (64 GB), MIP0 (4 KB) |
| Ventanas de entrada de Linux | BAR1 = RAM, BAR2 = MIP1 | BAR1 = RP1, BAR2 = RAM, BAR3 = MIP0 |
| `brcm,clkreq-mode` | `"safe"` | ninguno (modo `"default"`) |
| QoS | `brcm,fifo-qos-map` | `brcm,vdm-qos-map` |
| `aspm-no-l0s` | no (lo pone `dtparam=pciex1_no_l0s`) | sí |
| Corriente | `pcie1_3v3` | ninguna |
| Lo deja el firmware | no documentado (sección 3) | con `pciex4_reset=0`, sin reiniciar [doc: config_txt/boot] |

- **Las ventanas de entrada no tienen número fijo en la 2712.** Linux toma cada entrada de `dma-ranges`, en el orden
  del árbol, y le da la ventana siguiente desde la BAR1. [brcmstb, `brcm_pcie_get_inbound_wins`; of.c,
  `devm_of_pci_get_host_bridge_resources`, que añade al final de la lista; commit `ae6476c6de18`]. Por eso la RAM es
  la BAR2 en el pcie2 (lo que mira `kernel/src/rp1.rs`) y la **BAR1 en el pcie1**.

### 2.4. Lo que cambia `config.txt`

| Opción | Qué cambia en el nodo | Fuente |
|---|---|---|
| `dtparam=pciex1` (o su alias `dtparam=nvme`) | `status = "okay"` | [doc: pcie.adoc]; overlays README; `__overrides__` del DTB |
| `dtparam=pciex1_gen=N` | `max-link-speed` = N (por omisión 2; 3 "no certificado, puede ser inestable") | ídem |
| `dtparam=pciex1_no_l0s` | añade `aspm-no-l0s` | overlays README |
| `dtparam=pciex1_tperst_clk_ms=N` (alias de `pcie_tperst_clk_ms`) | `brcm,tperst-clk-ms` = N (por omisión 0) | overlays README |
| `dtoverlay=pciex1-compat-pi5,l1ss` | `brcm,clkreq-mode = "default"` | overlay |
| `dtoverlay=pciex1-compat-pi5,no-l0s` | `aspm-no-l0s` | overlay |
| `dtoverlay=pciex1-compat-pi5,no-mip` | `msi-parent` = el propio pcie1 (MSI internas del controlador, no el MIP) | overlay |
| `dtoverlay=pciex1-compat-pi5,mmio-hi` | `ranges` como los de 2.1 (el DTB del firmware ya los trae) | overlay |
| `dtoverlay=pciex1-compat-pi5,no-pwr-ctrl` | apaga el nodo `pcie1_3v3`: "deja la corriente siempre encendida" | overlay; overlays README |
| `dtoverlay=pcie-32bit-dma-pi5` | `dma-ranges` = PCI 0 → CPU 0, 2 GB; MSI internas | overlay |

- El firmware pone `dtparam=nvme` solo si arranca desde el NVMe. Documentado en las notas de la EEPROM
  (2023-10-18: "Automatically set dtparam=nvme if booted from nvme").
- Con un HAT+ el firmware "lo detecta solo" [doc: pcie.adoc]. Cómo lo refleja en el árbol no está documentado
  (se deduce que pone `status = "okay"`).
- **Propuesta**: poner `dtparam=pciex1` en el `config.txt` de DashOS. Así el nodo dice `okay` arranque de donde
  arranque, y DashOS puede usar `status` para decidir si lo intenta.

## 3. Qué deja hecho el firmware

### 3.1. Lo documentado

1. **No hay opción para que el pcie1 se quede levantado.** La única de ese tipo es `pciex4_reset`, y es solo para el
   x4 del RP1: "por omisión el controlador PCIe x4 que usa el RP1 se reinicia antes de arrancar el sistema; con 0 no,
   y el sistema hereda la configuración del cargador" [doc: config_txt/boot, `pciex4_reset`]. Se buscó una para el x1
   en `config_txt/*.adoc`, en el README de los overlays, en `eeprom-bootloader.adoc` y en las notas de la EEPROM: no
   hay ninguna.
2. **Por omisión el conector está apagado** "salvo que haya un HAT+" [doc: pcie.adoc]. El cargador lo detecta por la
   patilla `PCIE_DET_WAKE`: un HAT+ la sube a 3,3 V y el cargador "lo detecta al arrancar y explora el bus PCIe"
   [RP-008298-DS, 2.1.2].
3. **La corriente del conector (`PCIE_PWR_EN`) la enciende el firmware.** El overlay lo dice ("It is enabled by default
   by the firmware") y las notas de la EEPROM también: el M.2 HAT+ se detecta muy pronto, "antes del arranque de la
   DDR", y el firmware "enciende `PCIE_PWR` al arrancar desde SD o USB" (2025-01-06 y 2025-01-07).
4. **Arranque desde NVMe** (`BOOT_ORDER` con el modo 6): el cargador "busca un NVMe en el PCIe" y carga de él
   [doc: bootflow-eeprom]. Con un HAT+ lo encuentra solo; con otra placa hace falta `PCIE_PROBE=1` en la EEPROM
   [doc: eeprom-bootloader, `PCIE_PROBE`]. Y pone `dtparam=nvme` (2.4).
5. **El cargador ya no abre toda la RAM.** Notas de la EEPROM de 2026-10-22: "PCIe: se cambia la ventana de entrada de
   'toda la memoria' por una ventana PCIe pequeña por complejo raíz". Así que, aunque algo quedara programado, **la
   ventana de entrada del firmware no vale para los búferes de DashOS**.
6. El cargador escribe en su UART (`uart_2ndstage=1`, por omisión en la Pi 5 desde 2025-01-06) líneas como "Boot mode:
   NVME (06)", "NVME on" [doc: boot-nvme].

### 3.2. Lo que no está documentado

- **Si el enlace del pcie1 está levantado al entrar el kernel**, en ningún caso: ni arrancando de SD, ni de USB, ni de
  NVMe. Tampoco con qué ventanas, ni si PERST# está suelto, ni si el puente está en reinicio.
- **Linux no se fía**: reinicia el puente y lo monta todo siempre (sección 4). Así que su código no dice qué deja el
  firmware.
- Se deduce, por el orden del arranque [doc: bootflow-eeprom], que **arrancando de SD o USB el cargador no entrena el
  pcie1**: solo lo explora cuando le toca el modo NVMe. Si ese modo va antes que el que arranca y falla (sin disco),
  sí lo habrá tocado. No se sabe cómo lo deja después.
- En el binario de la EEPROM (`pieeprom-2026-11-16.bin`, visto con `strings`, un dato) aparecen las cadenas
  "NVME off" y "PCIEx1: PWR %d DET_WAKE %d". Se deduce que el cargador apaga algo del NVMe antes de seguir y que
  escribe en su UART el estado de `PWR` y `DET_WAKE`. No se sabe más.

### 3.3. Consecuencia

| Arranque de DashOS | 3,3 V del conector | Nodo `pcie1` | Enlace al entrar el kernel |
|---|---|---|---|
| SD o USB, con M.2 HAT+ | encendida (documentado) | `okay` por la detección (se deduce) o por `dtparam=pciex1` | no documentado; se deduce que no entrenado |
| SD o USB, placa sin HAT+ | no documentado | `okay` solo con `dtparam=pciex1` | no documentado |
| NVMe | encendida | `okay` (`dtparam=nvme` automático) | no documentado; el cargador lo usó |

**DashOS tiene que levantar el pcie1 él mismo, siempre, como Linux** (sección 4). Antes, leer y anotar lo que dejó
el firmware (sección 9, paso 2): es la forma de cerrar este hueco.

Con `pciex4_reset=1` (lo de siempre), el firmware reinicia el RP1 antes de arrancar el sistema. Se deduce que la
patilla 28 del RP1 (la corriente del conector) vuelve a su estado de reposo y que el HAT se apaga: el HAT+ lleva una
resistencia a tierra en `PCIE_PWR_EN` [RP-008298-DS, 2.1.1]. Linux la vuelve a encender por el regulador, y por eso
fuerza que el pcie1 arranque después del pcie2 (comentario "Hack to get linux to probe this pcie after pcie2" en
`bcm2712-rpi-5-b.dts`). **DashOS debe arrancar con `pciex4_reset=0`**, que ya lleva su `config.txt`. No comprobado.

## 4. Levantarlo: el arranque completo

Orden de Linux en la Pi 5 para el pcie1. [brcmstb, `brcm_pcie_probe`, `brcm_pcie_setup`,
`brcm_pcie_post_setup_bcm2712`, `brcm_pcie_add_bus`, `brcm_pcie_start_link`, `brcm_config_clkreq`]. Donde DashOS
debería hacer algo distinto, se dice como propuesta.

### 4.1. Registros nuevos o movidos respecto a la 2711

Esto **cierra el "supuesto" de `docs/bitacoras/pi5.md`**.

| Registro | 2711 | 2712 | Fuente |
|---|---|---|---|
| `MISC_MISC_CTRL`, `MISC_CPU_2_PCIE_MEM_WIN*`, `MISC_RC_BAR1..3_CONFIG_*`, `MISC_MSI_*`, `MISC_PCIE_CTRL`, `MISC_PCIE_STATUS`, `MISC_REVISION`, `RC_CFG_*`, `RC_DL_MDIO_*`, `MSI_INTR2_BASE` (`0x4500`) | | **los mismos desplazamientos** | [brcmstb]: son constantes, iguales para todos los chips |
| `EXT_CFG_INDEX` / `EXT_CFG_DATA` | `0x9000` / `0x8000` | **iguales** | [brcmstb, `pcie_offsets_bcm7712`] |
| `HARD_DEBUG` | `0x4204` | **`0x4304`** | ídem; commit `30eb2080fe20` |
| `INTR2_CPU_BASE` | `0x4300` | **`0x4400`** | ídem |
| `RGR1_SW_INIT_1` | `0x9210`: bit 0 PERST#, bit 1 puente | **no se usa**. El puente va por `bcm_reset` línea 43 (4.2) y PERST# por `MISC_PCIE_CTRL` bit 2 (4.3) | [brcmstb, `bcm2712_cfg`, `brcm_pcie_bridge_sw_init_set_generic`]; U-Boot pone su desplazamiento a 0 en la 2712 |
| Temporizador del RBUS (`0x9208`) | 4 s en modo CLKREQ "default" | **no existe**: "la 7712 no tiene este temporizador" | [brcmstb, `brcm_extend_rbus_timeout`] |
| `MISC_RC_BAR4..10_CONFIG_LO/HI` | (no se usan) | `0x40D4` + 8·(n−4), `+4` | [brcmstb, `brcm_bar_reg_offset`] |
| `MISC_UBUS_BARn_CONFIG_REMAP` LO/HI | no se usan | `0x40AC` + 8·(n−1) para n ≤ 3; `0x410C` + 8·(n−4) para n ≥ 4. LO `[31:12]` CPU, bit 0 `ACCESS_EN`; HI `[7:0]` bits altos de la CPU | [brcmstb, `brcm_ubus_reg_offset`, `set_inbound_win_registers`]; U-Boot (máscaras) |
| `MISC_RC_CONFIG_RETRY_TIMEOUT` | | `0x405C` | [brcmstb, post_setup] |
| `MISC_CTRL_1` | | `0x40A0`: `[3:0]` TC de salida, bit 5 `EN_VDM_QOS_CONTROL` | ídem |
| `MISC_UBUS_CTRL` | | `0x40A4`: bit 13 `REPLY_ERR_DIS`, bit 19 `REPLY_DECERR_DIS` | ídem |
| `MISC_UBUS_TIMEOUT` | | `0x40A8` | ídem |
| `MISC_TC_QUEUE_TO_QOS_MAP(x)` | | `0x4160` − 4·x, x = 0..7 | ídem |
| `MISC_AXI_INTF_CTRL` | | `0x416C`: bit 13, 12, 11, 7; `[5:0]` peticiones en vuelo | ídem |
| `MISC_AXI_READ_ERROR_DATA` | | `0x4170` | ídem |
| `RC_PL_REG_PHY_CTL_1` | | `0x1804`, bit 3 `P2_POWERDOWN_ENA_NOSYNC` | [brcmstb, `brcm_pcie_setup`] |
| `RC_PL_PHY_CTL_15` | | `0x184C`, `[7:0]` periodo del reloj de gestión | [brcmstb, post_setup] |
| `RC_CFG_PRIV1_ROOT_CAP` | | `0x4F8`, `[7:3]` modo L1SS | [brcmstb, `brcm_config_clkreq`] |
| `RC_PL_LTSSM_HIST(n)` | | `0x1CEC` + 4·n (diagnóstico, 9.2) | [brcmstb, `brcm_pcie_trace_link_start`]; solo en el kernel de Raspberry Pi |

Bits de `HARD_DEBUG` (`0x4304`) que se usan [brcmstb, cabecera]:

| Bit | Nombre | Uso |
|---|---|---|
| 1 | `CLKREQ_DEBUG_ENABLE` | modo CLKREQ |
| 3 | `PERST_ASSERT` | forzar PERST# (para alargar Tperst_clk) |
| 16 | `REFCLK_OVRD_ENABLE` | modo CLKREQ "safe" |
| 20 | `REFCLK_OVRD_OUT` | ídem |
| 21 | `L1SS_ENABLE` | modo CLKREQ "default" |
| 27 | `SERDES_IDDQ` | 1 = SerDes apagado |

Los bits de `MISC_PCIE_STATUS` (`0x4068`) son los de la 2711: 7 modo RC, 6 en L23, 5 `DL_ACTIVE`, 4 `PHYLINKUP`.
Enlace arriba = bits 5 y 4 a 1. [brcmstb, `brcm_pcie_link_up`]

`kernel/src/rp1.rs` lee `HARD_DEBUG` en `0x4204` y `RGR1_SW_INIT_1` en `0x9210`: en la 2712 esos valores no son lo que
dice su nombre. El resto de lo que lee está en su sitio.

### 4.2. Los reinicios externos

**Puente** (`bcm_reset`, línea 43). [reset, `brcmstb_reset_assert`, `_deassert`, `_status`]

- Banco = línea / 32 = 1; bit = línea % 32 = 11 (`0x800`). Cada banco ocupa `0x18`.
- Registros del banco 1: `SET` en `0x10_0150_4330`, `CLEAR` en `0x10_0150_4334`, `STATUS` en `0x10_0150_4338`.
- Poner en reinicio: escribir `0x800` en `SET`. Sacar: escribir `0x800` en `CLEAR` y esperar de 100 a 200 µs ("el
  retardo típico es de 14 µs en el peor caso"). Estado: bit 11 de `STATUS`, 1 = en reinicio.
- Son escrituras de un bit: no tocan las otras líneas. **No tocar el bit 12** (el puente del pcie2, el RP1) ni el 10
  (pcie0).
- Linux nunca deja el puente del pcie1 en reinicio al apagarlo: arreglo `AVOID_BRIDGE_SHUTDOWN` de la 2712 ("apagar el
  puerto raíz no debe dejar el puente en reinicio") [brcmstb, `brcm_pcie_turn_off`; commit `377bced88c32`]. U-Boot
  dice lo mismo: dejarlo en reinicio "puede colgar después a Linux" [U-Boot, `brcm_pcie_remove`].

**Rescal** (`pcie_rescal`, `0x10_0011_9500`). [rescal, `brcm_rescal_reset_set`]

| Desp. | Registro |
|---|---|
| `+0x0` | `START`, bit 0 |
| `+0x4` | `CTRL` (no se usa) |
| `+0x8` | `STATUS`, bit 0 = calibración hecha |

- Lanzarla: poner `START` bit 0 a 1 (leer-cambiar-escribir); leerlo: si no quedó a 1, error. Sondear `STATUS` bit 0
  cada 100 µs, hasta 1 ms. Luego `START` bit 0 a 0.
- Es un reinicio **compartido** entre los tres controladores. Linux la lanza **una sola vez** para todos: el primero
  que arranca (el pcie2) la hace, y para el pcie1 ya no se repite. [brcmstb, `brcm_pcie_probe`,
  `devm_reset_control_get_optional_shared`]
- **Propuesta**: con el RP1 en marcha (`pciex4_reset=0`), el firmware ya calibró. Leer `STATUS`: si el bit 0 está a 1,
  no lanzarla. No se sabe si repetirla con el pcie2 activo molesta al RP1 (teclado, ratón, red).
- El comentario de Linux dice que, en otros chips, el bloque rescal "va atado al controlador 1" y que con ese
  controlador apagado no se puede leer, y el bus da un error o se cuelga [brcmstb, comentario antes de
  `CFG_QUIRK_AVOID_BRIDGE_SHUTDOWN`]. En la 2712 está justo detrás de los registros del pcie1. Se deduce: **sacar el
  puente del pcie1 del reinicio antes de leer el rescal**, que es lo que hace Linux en su orden.

No hay reloj (`clocks`) ni `swinit` en el nodo. La fase física propia (`PCIE_DVT_PMU_PCIE_PHY_CTRL`) no se usa en la
2712 (`has_phy` no). [DTB; brcmstb, `bcm2712_cfg`]

### 4.3. PERST#

- En la 2712 está en **`MISC_PCIE_CTRL` (`0x4064`) bit 2, `PERSTB`, activo a 0**: 0 = PERST# activo (aparato en
  reinicio), 1 = suelto. [brcmstb, `brcm_pcie_perst_set_7278`; U-Boot, `brcm_pcie_perst_set_2712`]
- Leer-cambiar-escribir: el bit 0 del mismo registro es `L23_REQUEST`.
- Linux solo activa PERST# a mano en la 2711. En la 2712 confía en que el reinicio del puente lo deja activo.
  **Propuesta**: activarlo a mano (bit 2 a 0) al empezar, antes del reinicio del puente. No hace daño y no depende de
  lo que dejó el firmware (en la 2711 hubo cargadores que lo dejaban suelto: commit `8eb8c2735306`).

### 4.4. El orden

Tiempos de Linux. Los valores de los registros, en 4.5.

| Paso | Qué | Fuente |
|---|---|---|
| 0 | (Propuesta) Leer y anotar el estado que dejó el firmware (9.2, paso 2). | — |
| 1 | Corriente: comprobar que la 3,3 V del conector está puesta (sección 5). Linux la enciende aquí, antes de soltar PERST#, y espera 20 ms. | [brcmstb, `brcm_pcie_add_bus`]; DTB |
| 2 | (Propuesta) PERST# activo: `MISC_PCIE_CTRL` bit 2 = 0. | 4.3 |
| 3 | Sacar el puente del reinicio (`CLEAR` bit 11) y esperar 100-200 µs. | [brcmstb, `brcm_pcie_probe`] |
| 4 | Rescal, si hace falta (4.2). | ídem |
| 5 | **Puente en reinicio** (`SET` bit 11), esperar 100-200 µs, **sacarlo** (`CLEAR` bit 11) y esperar 100-200 µs. Esto pone el bloque a sus valores de reposo. | [brcmstb, `brcm_pcie_setup`] |
| 6 | Encender el SerDes: `HARD_DEBUG` (`0x4304`) bit 27 = 0. Esperar 100-200 µs. | ídem |
| 7 | `MISC_MISC_CTRL` (4.5.1). | ídem |
| 8 | Ventanas de entrada (4.5.2). | [brcmstb, `set_inbound_win_registers`] |
| 9 | Comprobar modo RC: `MISC_PCIE_STATUS` bit 7 = 1. Si no, parar ("configurado como aparato final"). | [brcmstb, `brcm_pcie_setup`] |
| 10 | `RC_CFG_PRIV1_LINK_CAPABILITY` (`0x4DC`): si el árbol tiene `aspm-no-l0s`, bit 10 a 0. Si el campo `[8:4]` (anchura) no vale 1, ponerlo a 1 y poner `RC_PL_REG_PHY_CTL_1` bit 3 a 1. | ídem; commits `96ce6629d470`, `a364d10ffe36` |
| 11 | Clase del puerto raíz: `RC_CFG_PRIV1_ID_VAL3` (`0x43C`) `[23:0]` = `0x060400` (puente PCI a PCI). | ídem |
| 12 | Ventanas de salida (4.5.3). | [brcmstb, `brcm_pcie_set_outbound_win`] |
| 13 | Orden de bytes: `RC_CFG_VENDOR_VENDOR_SPECIFIC_REG1` (`0x188`) `[3:2]` = 0 (little-endian). | [brcmstb, `brcm_pcie_setup`] |
| 14 | Lo propio de la 2712 (4.5.4): PLL a 54 MHz por MDIO, `PHY_CTL_15`, errores del puente AXI, plazos, QoS. | [brcmstb, `brcm_pcie_post_setup_bcm2712`] |
| 15 | Generación: `RC_CFG_PRIV1_LINK_CAPABILITY` `[3:0]` = Gen (`max-link-speed`, 2) y `LNKCTL2` del puerto raíz (`0xAC` + `0x30`, 16 bits) `[3:0]` = Gen. | [brcmstb, `brcm_pcie_set_gen`]; commits `72d36589c6b7`, `0c97321e11e0` |
| 16 | CLKREQ# fuera antes del enlace: `HARD_DEBUG` bits 1, 16, 20 y 21 a 0. | [brcmstb, `brcm_pcie_start_link`]; commits `df289f8bf714`, `f385f39a234c` |
| 17 | **Soltar PERST#**: `MISC_PCIE_CTRL` bit 2 = 1. Con `brcm,tperst-clk-ms` = N > 0: antes `HARD_DEBUG` bit 3 = 1; soltar; esperar N ms; `HARD_DEBUG` bit 3 = 0. | ídem; commit `85d9c3d3887d` |
| 18 | Esperar **100 ms**. Luego sondear `MISC_PCIE_STATUS` cada 5 ms, hasta 100 ms más, hasta ver los bits 5 y 4 a 1. Si no: "enlace caído" (9.2). | [brcmstb, `brcm_pcie_start_link`]; `PCIE_RESET_CONFIG_WAIT_MS` |
| 19 | Modo CLKREQ "safe": `HARD_DEBUG` bits 1, 16, 20, 21 a 0 y luego bits 20 y 16 a 1; `RC_CFG_PRIV1_ROOT_CAP` (`0x4F8`) `[7:3]` = 2 (no anunciar L1SS). | [brcmstb, `brcm_config_clkreq`]; commit `75d3cc883f57` |
| 20 | Sin SSC: la 2712 no la admite ("el reloj de entrada es de 54 MHz, no 100: activarla está roto y no tiene arreglo"). | commit `e0df611a3358` |
| 21 | Leer `LNKSTA` del puerto raíz (`0xAC` + `0x12`, 16 bits): `[3:0]` velocidad (2 = 5 GT/s), `[9:4]` anchura. | [brcmstb, `brcm_pcie_start_link`] |
| 22 | CRS visible: si `RTCAP` (`0xAC` + `0x1E`) bit 0 = 1, poner `RTCTL` (`0xAC` + `0x1C`) bit 4 (`CRSSVE`) = 1. PERST# lo borra. Sin él, una lectura de configuración que el aparato responda con "reintentar" bloquea la CPU hasta el plazo largo. | ídem; commit `45ec0c57ccd6` |
| 23 | Configurar el puerto raíz y el aparato (sección 6). | — |

- Tiempo total: unos 220 ms (20 ms de corriente, 100 ms tras PERST#, hasta 100 ms de espera).
- Linux **escribe todas las ventanas y lo de la 2712 antes de soltar PERST#**, antes del enlace. Igual que en la 2711.
  (Que PERST# esté activo en ese momento lo supone del reinicio del puente: 4.3.)
- El paso 14 es imprescindible: "sin esto, el PCIe x1 de la Pi 5 no enumera aparatos en el conector" (commit
  `377bced88c32`: la PLL de la fase física espera 100 MHz por omisión y en la 2712 C1 y D0 el reloj es de 54 MHz).
- El paso 14 también evita que un acceso fallido mate la CPU (4.5.4, `UBUS_CTRL`). **Hacerlo antes de cualquier acceso
  al bus 1.**

### 4.5. Valores

#### 4.5.1. `MISC_MISC_CTRL` (`0x4008`), leer-cambiar-escribir

| Campo | Bits | 2712 en Linux | Nota |
|---|---|---|---|
| `SCB_ACCESS_EN` | 12 | 1 | |
| `CFG_READ_UR_MODE` | 13 | 1 | |
| `MAX_BURST_SIZE` | `[21:20]` | **2** (comentario de Linux: "512 bytes") | U-Boot pone 1 en la 2712. Se sigue Linux. |
| `PCIE_RCB_MPS_MODE` | 10 | 1 | U-Boot también |
| `PCIE_RCB_64B_MODE` | 7 | 1 | U-Boot no |
| `SCB0_SIZE` | `[31:27]` | **no se toca** | U-Boot pone 20 (32 GB). La 7712 "ya no tiene el mapeo interno de memoria" (commit `ae6476c6de18`): se deduce que no se usa. |

[brcmstb, `brcm_pcie_setup`, `brcm_pcie_get_inbound_wins` (vuelve antes de los tamaños SCB en la 7712)]

#### 4.5.2. Ventanas de entrada

Regla de Linux en la 2712: una ventana por entrada de `dma-ranges`, en orden, desde la BAR1. Cada una:

- `RC_BARn_CONFIG_LO` = parte baja de la dirección **PCI** con `SIZE` en `[4:0]`; `RC_BARn_CONFIG_HI` = parte alta.
  En la 2712 el registro lleva la dirección PCI tal cual (en la 2711 era "PCI menos CPU"). [brcmstb,
  `set_inbound_win_registers`; U-Boot, `brcm_pcie_set_inbound_windows`, comentario "BAR holds raw PCI address"]
- `UBUS_BARn_CONFIG_REMAP` LO = dirección **CPU** `[31:12]` con el bit 0 (`ACCESS_EN`) a 1; HI = bits altos de la CPU.
- Orden de escritura: BAR LO, BAR HI, REMAP LO, REMAP HI, ventana a ventana. Sin barreras entre ellas (`relaxed`).
- `SIZE`: la codificación de `pcie.md` §5. 64 GB → 21 (`0x15`); 4 KB → `0x1C`. El tope de 64 GB es de la 2712
  (commit `25a98c727015`).
- Ni en la 2712 ni en la 7712 se apaga la BAR1: "en la 7712 la primera ventana no va a los registros del chip".
  [brcmstb, `brcm_pcie_get_inbound_wins`]

Valores de Linux con el árbol del firmware:

| Registro | Desp. | Valor | Qué |
|---|---|---|---|
| `RC_BAR1_CONFIG_LO` | `0x402C` | `0x0000_0015` | PCI `0x10_0000_0000`, 64 GB |
| `RC_BAR1_CONFIG_HI` | `0x4030` | `0x0000_0010` | |
| `UBUS_BAR1_CONFIG_REMAP` LO | `0x40AC` | `0x0000_0001` | CPU `0x0`, activa |
| `UBUS_BAR1_CONFIG_REMAP` HI | `0x40B0` | `0x0000_0000` | |
| `RC_BAR2_CONFIG_LO` | `0x4034` | `0xFFFF_F01C` | PCI `0xFF_FFFF_F000`, 4 KB |
| `RC_BAR2_CONFIG_HI` | `0x4038` | `0x0000_00FF` | |
| `UBUS_BAR2_CONFIG_REMAP` LO | `0x40B4` | `0x0013_1001` | CPU `0x10_0013_1000` (MIP1), activa |
| `UBUS_BAR2_CONFIG_REMAP` HI | `0x40B8` | `0x0000_0010` | |

- BAR3 a BAR10: Linux no las escribe (solo escribe tantas como entradas hay). Se deduce que tras el reinicio del puente
  quedan a 0. **Propuesta**: leerlas y anotarlas; si alguna tiene `SIZE` ≠ 0, apagarla (`SIZE` = 0 y `ACCESS_EN` = 0).
  Linux no lo hace.
- **Propuesta para la primera prueba**: la BAR1 como Linux. La BAR2 (MIP) solo hace falta con interrupciones MSI.
  Mientras DashOS sondee, puede quedar apagada: así el NVMe no puede escribir en los registros del MIP.
- **Propuesta para después**: en la 2712 la ventana puede ser más pequeña y apuntar donde se quiera, porque la
  dirección CPU va aparte. Por ejemplo, 1 GB: BAR1 LO = `0x0000_000F`, HI = `0x10`, REMAP = CPU `0`. El NVMe solo
  alcanzaría el primer GB físico (la zona `Dma1G` de DashOS), y la traducción no cambia (bus = física + 64 GB). No hay
  IOMMU delante del pcie1 en el árbol (la `iommu5` es del pcie2), así que esta ventana es el único freno. No se sabe si
  la dirección CPU tiene que ir alineada a su tamaño (hueco 11); con CPU 0 no importa.

#### 4.5.3. Ventanas de salida

Iguales que en la 2711 [brcmstb, `brcm_pcie_set_outbound_win`; `pcie.md` §3]. Una por entrada de memoria de
`ranges`, en orden: la de 32 bits es la WIN0 y la de 64 bits la WIN1.

| Registro | Desp. | WIN0 (32 bits) | WIN1 (64 bits) |
|---|---|---|---|
| `MEM_WINn_LO` | `0x400C` + 8·n | `0x8000_0000` | `0x0000_0000` |
| `MEM_WINn_HI` | `0x4010` + 8·n | `0x0000_0000` | `0x0000_0004` |
| `MEM_WINn_BASE_LIMIT` (`[31:20]` límite, `[15:4]` base, en MB, 12 bits bajos) | `0x4070` + 4·n | `0xFFF0_8000` | `0x7FF0_0000` |
| `MEM_WINn_BASE_HI` (`[7:0]`, MB >> 12) | `0x4080` + 8·n | `0x1B` | `0x18` |
| `MEM_WINn_LIMIT_HI` (`[7:0]`) | `0x4084` + 8·n | `0x1B` | `0x1B` |

- `BASE_LIMIT`, `BASE_HI` y `LIMIT_HI` se escriben con leer-cambiar-escribir.
- WIN0: CPU `0x1B_8000_0000`..`0x1B_FFFF_FFFF` → PCI `0x8000_0000`..`0xFFFF_FFFF`. Ahí va la BAR del NVMe (6.3).
- WIN1 no hace falta para un NVMe (sus BAR son de memoria no prefetch). Se puede programar como Linux o dejarla.
- **El mapa del kernel**: CPU `0x1B_8000_0000` es el GB 110. Hoy `placa.rs` de la Pi 5 cubre los GB 64-65
  (periféricos: ahí están los registros del pcie1, el rescal, `bcm_reset` y el MIP1) y el 124 (el RP1). Hace falta
  añadir el GB 110 (o solo la parte de las BAR) como memoria de aparato.

#### 4.5.4. Lo propio de la 2712 (paso 14)

[brcmstb, `brcm_pcie_post_setup_bcm2712`; commits `377bced88c32`, `987f8da68fec`, `8318534133bb`]

1. **PLL a 54 MHz** por MDIO (puerto 0): escribir el registro `0x1F` (dirección de bloque) = `0x1600`. Luego:

   | Registro MDIO | `0x16` | `0x17` | `0x18` | `0x19` | `0x1B` | `0x1C` | `0x1E` |
   |---|---|---|---|---|---|---|---|
   | Valor | `0x50B9` | `0xBDA1` | `0x0094` | `0x97B4` | `0x5030` | `0x5030` | `0x0007` |

   Esperar 100-200 µs. U-Boot hace lo mismo, con los mismos valores [U-Boot, `brcm_pcie_munge_pll`].
2. `RC_PL_PHY_CTL_15` (`0x184C`) `[7:0]` = `0x12` ("periodo del reloj de gestión: 18,52 ns, 1/54 MHz redondeado").
3. `MISC_UBUS_CTRL` (`0x40A4`): bits 13 y 19 a 1. Y `MISC_AXI_READ_ERROR_DATA` (`0x4170`) = `0xFFFF_FFFF`. Por qué:
   "suprimir las respuestas de error AXI a las peticiones de la CPU; si no, son **fatales** si llegan a los núcleos ARM"
   (commit `987f8da68fec`). Con esto, una lectura fallida devuelve todo unos en vez de un error asíncrono (SError).
4. Plazos, en ciclos de 750 MHz: `MISC_UBUS_TIMEOUT` (`0x40A8`) = `0x0B2D_0000` (250 ms);
   `MISC_RC_CONFIG_RETRY_TIMEOUT` (`0x405C`) = `0x0ABA_0000` (unos 240 ms). "Los dos tienen que ser grandes, porque el
   del UBUS corta también los reintentos de configuración."
5. `MISC_AXI_INTF_CTRL` (`0x416C`): bit 7 a 0; bits 13, 12 y 11 a 1. Volver a leer: si el bit 12 lee 0 ("es una 2712
   C1 o un complejo de una sola línea", el caso del pcie1), poner `[5:0]` = 15.
6. `MISC_CTRL_1` (`0x40A0`): bit 5 a 0.
7. Con `brcm,fifo-qos-map` = `<3 3 3 3>`: valor `0x3333` (4 bits por cuarto de llenado) en los 8
   `MISC_TC_QUEUE_TO_QOS_MAP(x)`: `0x4160`, `0x415C`, `0x4158`, `0x4154`, `0x4150`, `0x414C`, `0x4148`, `0x4144`.

Los puntos 3 a 7 solo están en el kernel de Raspberry Pi. El de `torvalds` solo hace 1 y 2. Se recomienda lo de
Raspberry Pi: es lo que corre en la Pi del usuario.

**MDIO** [brcmstb, `brcm_pcie_mdio_form_pkt`, `_read`, `_write`; commits `039741a8d7c9`, `a9ec9fb7385e`]:

| Registro | Desp. |
|---|---|
| `RC_DL_MDIO_ADDR` | `0x1100` |
| `RC_DL_MDIO_WR_DATA` | `0x1104` |
| `RC_DL_MDIO_RD_DATA` | `0x1108` |

- Paquete: `[15:0]` registro; `[19:16]` puerto (bits bajos); bit 20 orden (1 leer, 0 escribir); bit 21 bit 4 del
  puerto. Con el puerto 0: paquete = registro, más `0x0010_0000` si es lectura.
- Escribir: paquete en `MDIO_ADDR`; leer `MDIO_ADDR` (para vaciar); `0x8000_0000` | dato en `MDIO_WR_DATA`; sondear
  `MDIO_WR_DATA` cada 10 µs, hasta 100 µs, hasta que el bit 31 sea 0.
- Leer: paquete en `MDIO_ADDR`; leer `MDIO_ADDR`; sondear `MDIO_RD_DATA` cada 10 µs, hasta 100 µs, hasta que el bit 31
  sea 1; el dato son los bits `[30:0]`.
- Si un sondeo se agota, Linux da error y para. Útil para el diagnóstico (9.2): un MDIO que no contesta dice que el
  puente sigue en reinicio o que el bloque no tiene reloj.

## 5. La corriente del conector

- El conector da 5 V al HAT por las patillas 1 y 2. La 3,3 V del SSD la hace el HAT, cuando la Pi sube
  `PCIE_PWR_EN` [RP-008298-DS, 2.1.1]. El HAT+ lleva una resistencia de 100 kΩ a tierra en esa patilla.
- En el árbol, esa habilitación es el regulador `pcie1_3v3`: **GPIO 28 del RP1, activa alta**, 20 ms de arranque.
  [DTB]
- Linux la enciende antes de soltar PERST# (paso 1 de 4.4) [brcmstb, `brcm_pcie_add_bus`]. Por eso necesita el RP1
  antes que el pcie1.
- El firmware la deja encendida (3.1, punto 3).
- **El GPIO 28 está en el banco 1 del RP1**, que la hoja "RP1 Peripherals" da como "reservado para uso interno"
  (3.1). Sus registros están en el mapa (`io_bank1` en `0x400d4000`, `sys_rio1` en `0x400e4000`, `pads_bank1` en
  `0x400f4000`), pero su contenido no está descrito. Se deduce que es como el banco 0, pero no consta.
- **Propuesta para la primera prueba**: no tocar el GPIO 28. Confiar en el firmware, con `pciex4_reset=0`. Si el
  enlace no sube, mirar el LED de encendido del M.2 HAT+ [doc: m2-hat-plus, "Power and activity LEDs"]: si está apagado,
  falta la corriente.
- No apagarla nunca: el disco perdería la corriente sin aviso.

## 6. El aparato de detrás

### 6.1. Configuración PCI

- **Bus 0** (el puerto raíz): acceso directo a `base + desplazamiento`, `0x000` a `0xFFF`. Solo el aparato 0, función
  0. [brcmstb, `brcm_pcie_map_bus`]
- **Bus 1** (el NVMe): escribir en `EXT_CFG_INDEX` (`0x9000`) el índice `bus << 20 | aparato << 15 | función << 12`
  y acceder en `EXT_CFG_DATA` (`0x8000`) + desplazamiento (`0x000`-`0xFFF`). Para el bus 1, aparato 0, función 0:
  índice `0x0010_0000`. [brcmstb, `brcm_pcie_map_bus`, `PCIE_ECAM_OFFSET`]
- Linux lee y escribe con accesos de 8, 16 o 32 bits según el registro (`pci_generic_config_read`). Se propone usar
  siempre 32 bits.
- **Nunca con el enlace caído**: "un acceso a nuestro hardware sin enlace provoca un aborto de la CPU". Mirar los bits 5
  y 4 de `MISC_PCIE_STATUS` antes de cada acceso al bus 1. [brcmstb, `brcm_pcie_map_bus`]
- Solo el aparato 0 en los buses 0 y 1 (un enlace PCIe tiene un solo aparato). U-Boot lo impone: "los buses 0 y 1 solo
  tienen un aparato". [U-Boot, `brcm_pcie_config_address`]
- El índice es uno solo para todo el controlador: los accesos al bus 1 van de uno en uno.
- Recién soltado PERST#, el aparato puede contestar "reintentar" (CRS) durante un tiempo (norma PCIe: hasta 1 s). Con
  `CRSSVE` puesto (paso 22), leer el identificador de fabricante devuelve `0x0001` mientras tanto (norma PCIe). Reintentar
  hasta 1 s.

### 6.2. El puerto raíz (bus 0)

Lo que hace la capa PCI de Linux, que es la norma PCI-PCI (no algo de Broadcom):

| Registro (desp.) | Valor propuesto | Qué |
|---|---|---|
| Buses (`0x18`) | `0x0001_0100` | primario 0, secundario 1, subordinado 1 |
| Ventana de memoria (`0x20`) | base `0x8000`, límite según las BAR (por ejemplo `0x8000` para 1 MB): `0x8000_8000` | PCI `0x8000_0000`..`0x800F_FFFF` |
| Ventana prefetch (`0x24`, `0x28`, `0x2C`) | base `0xFFF0`, límite `0x0000`, altos 0 | apagada (base > límite) |
| Ventana de E/S (`0x1C`) | base `0xF0`, límite `0x00` | apagada |
| Orden (`0x04`) | bits 1 (memoria) y 2 (bus maestro) | |

- No se sabe si el bloque de Broadcom filtra por estas ventanas (hueco 7). Se ponen igualmente, como manda la norma.
- La clase ya la forzó el paso 11. No se sabe si la cabecera es de tipo 1 (`0x0E`); leerla y anotarla.

### 6.3. El NVMe (bus 1)

1. Identificar: fabricante y aparato (`0x00`), clase (`0x08` `[31:8]` = `0x010802`: almacenamiento, NVM, NVMe), tipo
   de cabecera (`0x0E`, tipo 0).
2. Orden (`0x04`): memoria y bus maestro a 0 mientras se miden las BAR.
3. Medir cada BAR con la norma: escribir todo unos, leer, devolver el valor. Una BAR de memoria de 64 bits (bits
   `[2:1]` = `10`) ocupa dos registros. La BAR0 del NVMe es de memoria de 64 bits (norma NVMe); su tamaño suele ser de
   16 KB.
4. Asignar la BAR0 en la ventana de 32 bits: PCI `0x8000_0000` (alineada a su tamaño), parte alta 0. La CPU la ve en
   **`0x1B_8000_0000`**. Si hay más BAR de memoria (la tabla MSI-X puede ir en otra), asignarlas detrás, alineadas;
   así ninguna queda en 0.
5. Orden: memoria (bit 1), bus maestro (bit 2) y, sondeando, **INTx apagado** (bit 10). Valor `0x0406`.
6. No activar MSI ni MSI-X en el aparato mientras se sondee.
7. Tamaño de paquete (MPS) y de lectura (MRRS): dejar los de reposo. Linux arranca con `pci=pcie_bus_safe`
   (`bcm2712-rpi.dtsi`, `bootargs`): el MPS más pequeño de los dos extremos. Tras el reinicio los dos valen 128 bytes
   (norma PCIe).
8. ASPM: no activarlo en el aparato (tras el reinicio está apagado).

### 6.4. DMA

- **Dirección de bus = física + `0x10_0000_0000`** (BAR1 de 4.5.2). Es el `desplazamiento` del permiso DMA de DashOS,
  como en el RP1 (`docs/bitacoras/pi5.md`).
- Toda la RAM de la Pi 5 (hasta 16 GB) cae dentro de los 64 GB de la ventana.
- Las direcciones de bus pasan de 32 bits. El NVMe las admite (sus PRP son de 64 bits). Algún aparato que solo admita
  32 bits necesitaría el overlay `pcie-32bit-dma-pi5`; no es el caso de un NVMe.
- Linux lee y escribe los registros de 64 bits del NVMe (CAP, ASQ, ACQ) como dos de 32, primero la parte baja
  [`drivers/nvme/host/pci.c`, `lo_hi_readq`, `lo_hi_writeq`]. `nvme.rs` ya lo hace así.
- Muchos SSD 2230 (los del M.2 HAT+) no llevan DRAM y piden memoria del anfitrión (HMB). Es opcional: sin ella el disco
  funciona, más lento. Raspberry Pi OS la limita a 32 MB (`nvme.max_host_mem_size_mb=32` en `bootargs`).

## 7. Interrupciones

**Propuesta: sondear.** `nvme.rs` ya sabe esperar sin interrupción. No hay nada que activar.

Para más adelante, lo que se sabe:

- **MSI/MSI-X por el MIP1** (lo de Linux por omisión). Dirección del mensaje: PCI `0xFF_FFFF_F000` (segundo `reg` del
  MIP1). Dato: el número de vector del MIP. La escritura entra por la BAR2 (4.5.2) y cae en los registros del MIP1
  (`0x10_0013_1000`): se deduce que en su registro `RAISE` (`+0x00`). [mip, `mip_compose_msi_msg`; DTB]
- Registros del MIP [mip, cabecera]: `RAISE` `0x00`, `CLEAR` `0x10`, `CFGL_HOST` `0x20`, `CFGH_HOST` `0x30`,
  `MASKL_HOST` `0x40`, `MASKH_HOST` `0x50`, `MASKL_VPU` `0x60`, `MASKH_VPU` `0x70`, `STATUSL_HOST` `0x80`,
  `STATUSH_HOST` `0x90`, `STATUSL_VPU` `0xA0`, `STATUSH_VPU` `0xB0`. Al empezar, Linux: máscaras del anfitrión a 0, las
  de la VideoCore a todo unos, `CFG` del anfitrión a todo unos ("todo por flanco"). [mip, `mip_hw_init`]
- **Qué SPI del GIC sale de cada vector del MIP1**: el árbol del firmware dice `msi-ranges` = SPI 247, 8 vectores, con
  `brcm,msi-offset` = 8. Linux da los datos 8 a 15 y pide la SPI = 247 + 8 + i, es decir **SPI 255 a 262** (GIC 287 a
  294), por flanco de subida. [mip, `mip_middle_domain_alloc`]. En `rpi-7.4.y` se describió de nuevo (commit
  `16cd186e4430`: "las salidas del MIP no van a un bloque seguido de SPI"): sus 20 salidas van a las SPI 196, 197, 200,
  201, 206, 207, 240, 246, 255..262, 275, 282, 263, 283. Las 8..15 vuelven a ser 255..262. Las dos versiones
  coinciden para los datos 8 a 15. **No se ha comprobado que el GIC-400 de la 2712 tenga tantas líneas**
  (`GICD_TYPER`).
- **MSI del propio controlador** (overlay `no-mip`): como en la 2711 (`pcie.md` §4.6), con `MSI_INTR2_BASE` `0x4500` y la
  SPI 224. El overlay dice que sirve "si hacen falta más de 8 vectores o el aparato exige MSI de 32 bits".
- **INTx**: INTA → SPI 219 (GIC 251), nivel alto [DTB, `interrupt-map`]. No se sabe si hay que desenmascarar algo en
  el controlador (en `INTR2_CPU_BASE`, `0x4400`) para que llegue.

## 8. Riesgos para el disco del usuario

En el NVMe está el Linux del usuario. En esta fase no se escribe en él.

| Riesgo | Cuándo | Cómo se evita |
|---|---|---|
| Escribir en el disco | una orden NVMe de escritura, borrado, formateo, descarte (DSM), gestión de espacios de nombres, firmware o `Set Features` con "guardar" | **La imagen de prueba no las manda.** Solo: Identify (controlador y espacio de nombres 1), Get Log Page si se quiere, Create I/O Queue, Read. `nvme.rs` tiene escritura y descarte: hay que poder apagarlos (por ejemplo, un modo de solo lectura que rechace esas órdenes antes de enviarlas). |
| Corte de corriente al SSD | apagar la 3,3 V o el GPIO 28 del RP1; reiniciar el RP1 | No tocar el GPIO 28 ni el puente del pcie2 (bit 12 de `bcm_reset`). `pciex4_reset=0`. |
| PERST# con el disco trabajando | reiniciar el enlace | Solo pasa al empezar, antes de mandar nada. En lectura no se pierde nada. |
| Apagado no limpio | quitar la corriente a la Pi sin avisar al SSD | Al acabar, avisar de apagado (`CC.SHN` = 01 y esperar `CSTS.SHST` = 10, norma NVMe). Si no, solo sube el contador "apagados no seguros" del SMART: no se pierden datos, porque no se escribió nada. |
| DMA del NVMe a donde no debe | una ventana de entrada abierta de más y un fallo de DashOS | Los búferes en la zona DMA. Después, ventana pequeña (4.5.2). |
| Romper el RP1 (sin teclado ni red) | lanzar el rescal o tocar el pcie2 | 4.2: no lanzar el rescal si ya está hecho. |
| Colgar la CPU | acceder al bus 1 sin enlace, o sin el paso 14 | 6.1 y 4.4. |
| `BOOT_ORDER` | NVMe antes que USB o SD | Arranca Linux y DashOS no llega (`pi5-instalador.md`). No es un riesgo para el disco. |

## 9. La primera prueba en una Pi 5

### 9.1. Preparación

- `config.txt` de DashOS: `pciex4_reset=0` (ya está), `dtparam=pciex1` (nuevo), `uart_2ndstage=1` (ya está).
- El M.2 HAT+ con el SSD del usuario, con su Linux. Copia de seguridad hecha por él antes.
- Arrancar DashOS desde la microSD o el USB (el `BOOT_ORDER` tiene que ponerlos antes que el NVMe).

### 9.2. Pasos de diagnóstico

Solo leen del disco. Cada paso escribe una línea en el panel; si falla, dice qué y para (salvo donde se indica). Usar
la lectura que sondea (como `pcie.rs`) para todo registro del que no se sepa si contesta.

1. **Árbol.** ¿Hay nodo `pcie@1000110000`? Su `status`, `max-link-speed`, `brcm,clkreq-mode`, `brcm,tperst-clk-ms`,
   `ranges` y `dma-ranges` (que cuadren con 2.1), `msi-parent`, y que exista `pcie1_3v3`. Si `status` es `disabled`:
   "pcie1 apagado en el árbol: ¿falta dtparam=pciex1? ¿no se detectó el HAT?" y seguir igualmente.
2. **Lo que dejó el firmware**, sin escribir nada:
   - `bcm_reset` `STATUS` del banco 1: bits 10, 11 y 12 (los tres puentes).
   - Si el bit 11 está a 0 (puente fuera de reinicio): `MISC_REVISION`, `MISC_PCIE_STATUS`, `MISC_PCIE_CTRL`,
     `HARD_DEBUG` (`0x4304`), `MISC_MISC_CTRL`, `RC_BAR1..10` y sus `UBUS_REMAP`, `MEM_WIN0..3`, `LNKSTA`, `UBUS_CTRL`.
     Si está a 1: no leer nada del pcie1 todavía (podría colgarse el bus). Decirlo.
   - Rescal `STATUS`, solo con el bit 11 a 0.
   - Una línea al panel: "firmware: puente X, enlace Y (estado Z), PERST W, BAR1 ..., WIN0 ...". **Este paso cierra los
     huecos 1 y 2.**
3. **Corriente.** No se puede medir desde aquí (sección 5). Decir en el panel: "si el enlace no sube, mira el LED del
   HAT".
4. **Arranque del controlador** (4.4, pasos 2 a 14). Tras cada paso que pueda fallar, una línea:
   - "puente fuera de reinicio"; si `MISC_REVISION` no contesta tras el paso 3: "el pcie1 no contesta" y parar;
   - "rescal ya hecha" o "rescal hecha ahora" o "rescal: plazo agotado" (parar);
   - "modo RC" o "¡no es complejo raíz!" (parar);
   - "MDIO bien" o "MDIO: el registro 0xNN no contesta" (parar);
   - releer las ventanas de entrada y de salida y decir si quedaron como se escribieron.
5. **Enlace** (pasos 15 a 18). Si sube: "enlace Gen2 x1" (de `LNKSTA`; se espera Gen2 x1). Si no sube en 200 ms:
   - "enlace caído, estado 0x...", más la historia del enlace: leer `RC_PL_LTSSM_HIST(3)` (`0x1CF8`). Son 4 bytes con los
     últimos estados (`0xFF` = vacío). Según la tabla de Linux [brcmstb, `brcm_pcie_decode_ltssm_state`, solo en el
     kernel de Raspberry Pi]: `0x80`..`0x83` "Detect" (no hay nadie al otro lado: corriente, cable, HAT), `0x09`..`0x0C`
     "Polling" (alguien hay, pero no entrena: reloj de referencia, paso 14), `0x10`..`0x15` "Configuration", `0x20`..`0x27`
     y `0x70` "Recovery" (problema de señal o de velocidad), `0x01` "L0" (arriba). Linux avisa de que esa historia a
     veces se lee desplazada medio byte;
   - una vez, reintentar con Gen1 (paso 15 con 1), y decir si así sube.
6. **Puerto raíz** (6.2): fabricante:aparato, cabecera, clase. Programar buses y ventanas.
7. **Aparato**: leer el bus 1 (6.1), con reintentos si devuelve `0x0001` (CRS), hasta 1 s. Si da `0xFFFF_FFFF`:
   "nadie contesta en el bus 1". Si contesta: fabricante:aparato, clase (se espera `010802`) y revisión. Si la clase
   no es NVMe: decirlo y parar.
8. **BAR** (6.3): tamaño y tipo de cada una; la BAR0 en PCI `0x8000_0000`; orden `0x0406`. Leerlo todo de vuelta.
9. **Registros del NVMe** por la CPU (`0x1B_8000_0000`): CAP (MQES, TO, DSTRD, MPSMIN), VS y CSTS. Si todo es
   `0xFFFF_FFFF`: "la ventana de salida no llega" (gracias al paso 14 no es un cuelgue). Decir si `CSTS.RDY` ya estaba
   a 1 (el cargador dejó el controlador encendido).
10. **DMA**: reiniciar el controlador NVMe (`CC.EN` = 0, esperar `CSTS.RDY` = 0, hasta `CAP.TO` × 500 ms), colas de
    administración e **Identify del controlador**: modelo, número de serie y versión del firmware. Si se agota el plazo o
    `CSTS.CFS` = 1: "el DMA no llega: ventana de entrada", con BAR1 y su REMAP releídos.
11. **Identify del espacio de nombres 1**: tamaño en sectores y tamaño de sector.
12. **Leer los sectores 0 y 1**: firma `0x55AA`, las cuatro entradas del MBR (tipo, inicio, tamaño) y la firma del disco.
    Si el tipo de la primera es `0xEE`, la cabecera GPT del sector 1. Se espera el Raspberry Pi OS del usuario: p1 FAT
    (`0x0C`) y p2 Linux (`0x83`).
13. **Fin**: aviso de apagado al NVMe (8) y "PCIe x1 y NVMe: BIEN, solo lectura".

Con una foto del panel, o el registro por el UART, se sabe dónde se paró.

## 10. Errores típicos

| Síntoma | Causa probable | Fuente |
|---|---|---|
| El enlace no sube; historia en "Detect" | sin corriente en el HAT, cable plano al revés o mal metido, sin SSD | RP-008298-DS; [doc: m2-hat-plus] |
| El enlace no sube; historia en "Polling" | falta el paso 14 (PLL a 54 MHz) | commit `377bced88c32` |
| El enlace sube a medias o cae; "Recovery" | Gen3 forzado (`pciex1_gen=3`, "puede ser inestable"); probar Gen1 | [doc: pcie.adoc] |
| El enlace no sube con algún SSD | el SSD necesita más tiempo de reloj antes de PERST# | `pcie_tperst_clk_ms`; commit `85d9c3d3887d` |
| La CPU se cuelga o da SError al leer | acceso al bus 1 sin enlace, o sin el paso 14 (`UBUS_CTRL`) | [brcmstb, `brcm_pcie_map_bus`]; commit `987f8da68fec` |
| La lectura de configuración tarda mucho | el aparato contesta CRS y falta `CRSSVE` | commit `45ec0c57ccd6` |
| Todo `0xFFFF_FFFF` por la BAR | ventana de salida mal, BAR sin asignar, orden sin memoria | 4.5.3, 6.3 |
| Identify no acaba | ventana de entrada mal, bus maestro apagado, desplazamiento de DMA olvidado | 4.5.2, 6.4 |
| El enlace cae al rato | L1 con CLKREQ# sin conectar; por eso el modo "safe" | commit `75d3cc883f57`; [brcmstb, `brcm_config_clkreq`] |
| Fallos con L0s | aparatos con L0s roto: `pciex1_no_l0s` | overlays README |

## Lo que no está claro

1. **Si el firmware deja el pcie1 levantado** al entrar el kernel, en cada forma de arrancar (3.2). No está documentado
   ni hay opción para pedirlo. Lo dirá el paso 2 de 9.2.
2. **En qué estado deja el cargador el NVMe** tras arrancar desde él ("NVME off" en su binario). Lo dirá el paso 9
   (`CSTS.RDY`).
3. **Si `pciex4_reset=1` apaga la corriente del HAT** al reiniciar el RP1 (3.3). Se deduce que sí. Con `pciex4_reset=0`,
   si se mantiene.
4. **El banco 1 del GPIO del RP1** (la patilla 28): reservado en la hoja. Para encender la corriente desde DashOS haría
   falta saber sus registros. Mientras, depender del firmware.
5. **El rescal con el pcie2 en marcha**: si relanzarlo molesta al RP1, y si se puede leer con el puente del pcie1 en
   reinicio (4.2).
6. **`PERSTB` tras el reinicio del puente**: si el reinicio del puente lo pone a 0. Linux lo supone. Se propone ponerlo a
   0 a mano.
7. **Si el puerto raíz filtra por sus ventanas de puente** (6.2), y si su cabecera es de tipo 1.
8. **`MAX_BURST_SIZE`** en la 2712: Linux pone 2 y U-Boot 1. Se sigue Linux.
9. **`SCB0_SIZE`** en la 2712: Linux no lo toca y U-Boot pone 32 GB. Se deduce que no se usa.
10. **BAR3 a BAR10** tras el reinicio del puente: si quedan a 0.
11. **Alineación del lado CPU** de una ventana de entrada (`UBUS_REMAP`): si tiene que ir alineado a su tamaño.
12. **Qué pasa con un DMA fuera de las ventanas de entrada** (como en `pcie.md`, punto 1).
13. **Las SPI del MIP1** (255 a 262) y si el GIC-400 llega a ellas; y si las INTx necesitan algo en `INTR2_CPU` (sección 7).
14. **La revisión del bloque** (`MISC_REVISION`) en la 2712: Linux no la dice. Decide MSI internas antiguas o modernas.
15. **La ventana de entrada que deja el cargador** desde la EEPROM de 2026-10-22 ("una ventana pequeña por complejo
    raíz"). Afecta también al pcie2: `rp1.rs` hereda esa ventana con `pciex4_reset=0`, y puede que ya no cubra los búferes
    del USB. Si `rp1.rs` dice "ventana de entrada no cuadra" con una EEPROM reciente, hay que programar la BAR2 y su
    REMAP del pcie2 (valores: PCI `0x10_0000_0000`, 64 GB, CPU 0; como 4.5.2 pero en la ventana 2).
16. **La patilla 28 del RP1** se llama `PCIE_RP1_WAKE` en el árbol, pero el regulador la usa como habilitación de la
    corriente. La hoja del conector separa `PCIE_PWR_EN` (salida) y `PCIE_DET_WAKE` (entrada). No se sabe cuál es cuál
    en la placa; vale lo del regulador, que es lo que Linux usa.
