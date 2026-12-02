# S40. DashOS en máquinas PowerPC (Mirari, Pegasos, AmigaOne X5000)

Encargo del usuario del 2026-12-02: planificar qué haría falta para que DashOS arranque en las máquinas PowerPC de la
comunidad Amiga. No es la caja PowerPC (S17, el JIT de PPC para programas de OS4 y MorphOS dentro de DashOS en ARM o
x86): aquí DashOS corre **en** la máquina PPC.

**Estado: parado** (usuario, 2026-12-02: "lo vamos a parar, vamos a centrarnos primero en x86 y ARM"). El plan
se guarda tal cual para retomarlo; las preguntas del final siguen abiertas.

## Las máquinas

| Máquina | Procesador | Núcleo | MMU | Firmware | Notas |
|---|---|---|---|---|---|
| Pegasos II (Genesi) | MPC7447 (G4), 32 bits | e600, AltiVec | clásica: BAT y tabla de páginas con hash | Open Firmware (SmartFirmware) | puente Marvell MV64361 (red), sur VIA (IDE, USB 1.1, AC97); MorphOS y Linux |
| AmigaOne X5000 | NXP P5020 (o P5040) | e5500, 64 bits, sin AltiVec | Book-E (TLB por software) | CFE/U-Boot, árbol de dispositivos | PCIe, SATA, USB; AmigaOS 4 |
| A1222 | NXP P1022 | e500v2, 32 bits, SPE y no FPU clásica | Book-E | U-Boot | la más distinta: sin FPU de verdad |
| Mirari (en desarrollo, mediados de 2026) | NXP T1042 (4 × e5500) o T2081 (4 × e6500 con AltiVec 2.0) | 64 bits | Book-E | por confirmar | Micro-ATX; especificación provisional |

Lo de Mirari sale de las noticias de [Tom's Hardware](https://www.tomshardware.com/pc-components/motherboards/amiga-motherboard-project-to-add-nvme-ssd-boot-support-and-a-driver-for-the-onboard-ethernet-mirari-project-hopes-to-breathe-new-life-into-the-next-gen-amiga-platform)
y [OSnews](https://www.osnews.com/story/142420/a-new-powerpc-board-with-support-for-amiga-os-4-and-morphos-is-on-its-way/);
el X5000, de la [página de AmigaOS](https://amigaos.net/hardware/133/amigaone-x5000). Sin hoja final de Mirari.

**Propuesta de orden**: primero la familia Book-E de 64 bits (X5000 y Mirari: el mismo tipo de núcleo, e5500), que se
puede probar en QEMU (`qemu-system-ppc64 -M ppce500 -cpu e5500`); después Pegasos II (QEMU tiene `-M pegasos2`); la
A1222 al final (e500v2 sin FPU clásica: el compilador tiene que usar SPE o FPU por software).

## Lo que hace falta

1. **Compilar para PPC.** Rust y LLVM tienen PowerPC de 32 y 64 bits (y e500 con SPE), pero no un objetivo sin sistema
   operativo para todos: hará falta un fichero de objetivo propio (`powerpc64-dashos-none.json`, con nightly), como en
   ARM y x86. El JIT de la caja Amiga en PPC: ni Emu68 (ARM) ni RelevoJIT (x86) generan PPC; o un motor PPC nuevo, o el
   intérprete de RelevoJIT de entrada.
2. **El orden de los bytes.** PPC es big-endian. DashOS es little-endian (C33) y los protocolos dicen LE explícito.
   Hay que decidir: DashOS en BE en PPC (revisar que nada dependa del orden de la máquina: `to_le_bytes` está bien,
   `transmute` y lecturas de structs no) o LE (el e5500 puede marcar páginas LE, el G4 no del todo). Lo más limpio:
   **BE en PPC**, y una pasada por el código común buscando lo que suponga LE. Ventaja: la caja Amiga y la caja PPC
   (OS4, MorphOS) son big-endian como la máquina: sin dar la vuelta a los bytes.
3. **`base/powerpc/`**: arranque (desde el árbol de dispositivos de U-Boot/CFE en Book-E; desde Open Firmware en
   Pegasos, por su interfaz de cliente, o pasándolo a árbol), excepciones y vectores, cambio de contexto, llamadas al
   sistema (`sc`), y **dos MMU**: Book-E (TLB por software, sin tabla de hash) y la clásica del G4 (BAT y hash). Los
   espacios de cada proceso, como en ARM y x86.
4. **Interrupciones**: el MPIC (OpenPIC) de los QorIQ; en Pegasos, el del puente Marvell y el 8259 del sur.
   Temporizador: el decrementador y la base de tiempos (`mftb`).
5. **Varios núcleos**: el arranque de los secundarios en los QorIQ (por el árbol o por los registros del SoC).
6. **Controladores** (S41): SATA y NVMe (PCIe), USB (EHCI y xHCI por PCIe; en Pegasos, UHCI), red (la de cada SoC:
   FMan de los QorIQ, Marvell en Pegasos), sonido (HDA en PCIe; AC97 en Pegasos) y gráficas (Radeon por PCIe: la parte
   difícil; de entrada, el búfer que deja el firmware).
7. **Hipervisor**: el e5500 y el e6500 tienen el modo de hipervisor de Book-E (E.HV): la caja Linux de PPC sería
   posible en X5000 y Mirari. En el G4, no.
8. **Pruebas**: QEMU (`ppce500`, `pegasos2`) en el bucle de siempre, y las máquinas de verdad cuando las haya.

## Lo que se gana

La caja Amiga y la caja PPC sin JIT para el orden de los bytes, y los programas de OS4 y MorphOS (PPC) **sin
traducir**: en una máquina PPC la caja PPC puede ejecutarlos directamente, solo con la capa de su API.

## Preguntas para el usuario

1. ¿Por qué máquina empezar: X5000/Mirari (Book-E de 64 bits) o Pegasos II?
2. ¿DashOS en big-endian en PPC (recomendado) o little-endian?
3. ¿Hay alguna máquina de verdad para probar, o de momento solo QEMU?
