// DashOS: entrada del kernel en AArch64.
//
// El firmware de la Pi (y QEMU raspi4b) salta a _start en EL2, con la MMU apagada, en little-endian y con la
// dirección del árbol de dispositivos en x0. Solo entra el núcleo 0. Los demás esperan en la tabla de espera del
// firmware hasta que el núcleo 0 les da una dirección: entonces saltan a _secundario, también en EL2 (C9).
//
// El kernel es little-endian desde C33 (S16, A), como el firmware: EE y E0E quedan a 0. El orden de los datos de
// cada proceso lo pone el planificador con E0E (C30).

// Deja el núcleo en EL1, en little-endian, y salta a \destino. Vale tanto si el firmware entra en EL2 como en EL1.
.macro A_EL1 destino
    msr     tpidr_el1, xzr              // K1: el hilo actual, ninguno hasta que haya planificador
    mrs     x2, CurrentEL
    lsr     x2, x2, #2
    cmp     x2, #2
    b.ne    9f

    mrs     x2, sctlr_el2               // little-endian en EL2
    bic     x2, x2, #(1 << 25)
    msr     sctlr_el2, x2
    isb

    mov     x2, #(1 << 31)              // HCR_EL2.RW: EL1 en AArch64
    msr     hcr_el2, x2
    mrs     x2, cnthctl_el2             // temporizador físico accesible desde EL1
    orr     x2, x2, #3
    msr     cnthctl_el2, x2
    msr     cntvoff_el2, xzr
    mrs     x2, id_aa64pfr0_el1         // con GICv3 (U3b): sus registros del sistema, usables desde EL1
    ubfx    x2, x2, #24, #4
    cbz     x2, 8f
    mov     x2, #0xf                    // ICC_SRE_EL2: SRE, DFB, DIB y Enable
    msr     S3_4_C12_C9_5, x2
    isb
8:
    // S6: no fiarse de lo que deje el firmware en EL2. CPTR_EL2 solo con sus bits RES1: ni la coma flotante ni los
    // registros de control atrapan hacia EL2, donde no hay quien atienda. MDCR_EL2 a cero salvo HPMN (todos los
    // contadores de rendimiento para EL1): la depuración y los contadores no atrapan hacia EL2.
    mov     x2, #0x33ff
    msr     cptr_el2, x2
    mrs     x2, pmcr_el0
    ubfx    x2, x2, #11, #5             // PMCR_EL0.N
    msr     mdcr_el2, x2

    ldr     x2, =0x30D00800             // SCTLR_EL1: bits RES1, little-endian; MMU y cachés apagadas
    msr     sctlr_el1, x2

    // El hipervisor (caja Linux, H9): una tabla de vectores de EL2 que solo sabe instalar la de verdad (hiper.s), y
    // el VMID 0 para el kernel. x21 = 1 le dice a Rust que este núcleo arrancó en EL2.
    adrp    x2, vectores_el2_arranque
    add     x2, x2, :lo12:vectores_el2_arranque
    msr     vbar_el2, x2
    msr     vttbr_el2, xzr
    mov     x21, #1

    mov     x2, #0x3c5                  // SPSR_EL2: EL1h con D, A, I y F enmascaradas
    msr     spsr_el2, x2
    adr     x2, \destino
    msr     elr_el2, x2
    eret

9:  mov     x21, #0                     // sin EL2: sin hipervisor
    ldr     x2, =0x30D00800             // el firmware ya nos dejó en EL1: SCTLR conocido, no el suyo (S6)
    msr     sctlr_el1, x2
    isb
    b       \destino
.endm

// El número de núcleo (0 a 3) en \reg, desde MPIDR_EL1: Aff0 en la Pi 3 y la Pi 4 y en QEMU; Aff1 en las CPU que marcan
// MT (el bit 24), como el Cortex-A76 de la Pi 5 (MPIDR 0x81000000, 0x81000100...). Usa x2.
.macro NUCLEO reg
    mrs     \reg, mpidr_el1
    ubfx    x2, \reg, #8, #8
    tst     \reg, #(1 << 24)
    and     \reg, \reg, #0xff
    csel    \reg, x2, \reg, ne
.endm

// Enciende la MMU con las tablas de __tabla_l1 (ya construidas por el núcleo 0) y salta a \destino_alto.
.macro MMU destino_alto
    adrp    x0, __tabla_l1
    ldr     x2, =0x44FF00               // MAIR: 0 dispositivo nGnRnE, 1 normal con caché, 2 normal sin caché
    msr     mair_el1, x2
    ldr     x2, =0x14B5193519           // TCR: T0SZ=T1SZ=25, 4 KB, caché y compartible interno, IPS 44 bits, ASID de 16 bits (AS)
    msr     tcr_el1, x2
    msr     ttbr0_el1, x0
    msr     ttbr1_el1, x0
    isb
    ic      iallu
    tlbi    vmalle1
    dsb     ish
    isb
    mrs     x2, sctlr_el1               // MMU, caché de datos y de instrucciones
    orr     x2, x2, #(1 << 0)
    orr     x2, x2, #(1 << 2)
    orr     x2, x2, #(1 << 12)
    msr     sctlr_el1, x2
    isb
    ldr     x2, =\destino_alto          // saltar a la mitad alta
    br      x2
.endm

    .section .text.arranque, "ax"
    .globl _start
_start:
    mov     x20, x0                     // árbol de dispositivos
.if PLACA_PI5
    // La Pi 5: el kernel está enlazado para 0x80000 (config.txt pone kernel_address=0x80000). Si el firmware lo dejó en
    // otro sitio por encima (0x200000 es lo de siempre para 64 bits), `reubicar` lo copia a 0x80000 y sigue allí.
    adr     x1, _start
    ldr     x2, =0x80000
    cmp     x1, x2
    b.ls    12f
    adr     x3, reubicar_cerca          // reubicar está lejos (al final): por un registro
    ldr     x4, [x3]
    add     x3, x3, x4
    br      x3
    .balign 8                           // sin MMU, una lectura desalineada falla
reubicar_cerca:
    .quad   reubicar - reubicar_cerca
12:
.endif
    NUCLEO  x1
    cbz     x1, 1f
0:  wfe                                 // otro núcleo que entra por aquí: esperar
    b       0b

1:  A_EL1   en_el1

en_el1:
    // --- Tablas de páginas del arranque (S3, C6) ---
    // Una tabla de nivel 1 sirve a la vez para TTBR0 (la memoria física tal cual, para poder seguir aquí al
    // encender la MMU) y para TTBR1 (la misma memoria a partir de KERNEL_VA). Con 39 bits de dirección virtual,
    // cada entrada de nivel 1 es 1 GB: los tres primeros GB son memoria normal; el cuarto va a una tabla de
    // nivel 2 con bloques de 2 MB, porque los periféricos (0xFC000000 en adelante) son memoria de dispositivo.
    // Las tablas se escriben en el orden de EL1 (little-endian), que es como las lee la MMU (SCTLR_EL1.EE).
    adrp    x0, __tabla_l1              // direcciones físicas (adrp es relativo al PC)
    adrp    x1, __tabla_l2_g3
    mov     x2, x0                      // poner a cero las dos tablas (8 KB seguidos)
    mov     x3, #1024
5:  str     xzr, [x2], #8
    subs    x3, x3, #1
    b.ne    5b

    ldr     x4, =0x0040000000000705     // bloque normal: válido, AttrIndx 1, compartible interno, AF, UXN (EL0 nunca
                                        // ejecuta por aquí; auditoría, hallazgo 12)
.if PLACA_VIRT
    // QEMU virt (U3, placa.rs): el primer GB son aparatos y la RAM empieza en 1 GB. Bloques de 1 GB: el primero de
    // dispositivo, los demás normales hasta el GB 16. Sin nivel 2. Con highmem (caja-linux-grandes) la RAM de QEMU
    // pasa de los 4 GB, y el mapa de verdad (mapa.rs) se hace con tablas sacadas de arriba de la RAM.
    ldr     x8, =0x0060000000000401     // bloque de dispositivo: válido, AttrIndx 0, AF, PXN y UXN
    str     x8, [x0, #0]
    mov     x2, #1
13: lsl     x5, x2, #30
    orr     x5, x5, x4
    str     x5, [x0, x2, lsl #3]
    add     x2, x2, #1
    cmp     x2, #16
    b.ne    13b
.elseif PLACA_PI3
    // La Pi 3 (P3): el primer GB, por bloques de 2 MB (los periféricos desde 0x3F000000); el segundo, de dispositivo
    // (los locales de los núcleos en 0x40000000; no hay RAM ahí); los otros dos, normales (sin nada).
    orr     x5, x1, #3                  // entrada de tabla hacia el nivel 2
    str     x5, [x0, #0]
    ldr     x8, =0x0060000000000401     // bloque de dispositivo: válido, AttrIndx 0, AF, PXN y UXN
    orr     x5, x8, #(1 << 30)
    str     x5, [x0, #8]
    orr     x5, x4, #(2 << 30)
    str     x5, [x0, #16]
    orr     x5, x4, #(3 << 30)
    str     x5, [x0, #24]
    mov     x2, #0
    mov     x6, #0                      // dirección física del bloque
    ldr     x7, =0x3F000000             // desde aquí, periféricos
7:  cmp     x6, x7
    csel    x9, x4, x8, lo
    orr     x9, x9, x6
    str     x9, [x1, x2, lsl #3]
    add     x6, x6, #0x200000
    add     x2, x2, #1
    cmp     x2, #512
    b.ne    7b
.elseif PLACA_PI5
    // La Pi 5 (placa.rs): RAM desde 0 (los cuatro primeros GB, normales) y los periféricos de la BCM2712 en los GB 64
    // y 65 (0x10_0000_0000 a 0x10_8000_0000, el bus "soc" del árbol): bloques de 1 GB de dispositivo. El RP1 (detrás
    // del PCIe) aún no.
    str     x4, [x0, #0]
    orr     x5, x4, #(1 << 30)
    str     x5, [x0, #8]
    orr     x5, x4, #(2 << 30)
    str     x5, [x0, #16]
    orr     x5, x4, #(3 << 30)
    str     x5, [x0, #24]
    ldr     x8, =0x0060000000000401     // bloque de dispositivo: válido, AttrIndx 0, AF, PXN y UXN
    ldr     x5, =0x1000000000
    orr     x5, x8, x5
    str     x5, [x0, #(64 * 8)]
    ldr     x5, =0x1040000000
    orr     x5, x8, x5
    str     x5, [x0, #(65 * 8)]
.else
    str     x4, [x0, #0]
    orr     x5, x4, #(1 << 30)
    str     x5, [x0, #8]
    orr     x5, x4, #(2 << 30)
    str     x5, [x0, #16]
    orr     x5, x1, #3                  // entrada de tabla hacia el nivel 2
    str     x5, [x0, #24]

    mov     x2, #0                      // nivel 2 del cuarto GB: 512 bloques de 2 MB
    ldr     x6, =0xC0000000             // dirección física del bloque
    ldr     x7, =0xFC000000             // desde aquí, periféricos
    ldr     x8, =0x0060000000000401     // bloque de dispositivo: válido, AttrIndx 0, AF, PXN y UXN
6:  cmp     x6, x7
    csel    x9, x4, x8, lo
    orr     x9, x9, x6
    str     x9, [x1, x2, lsl #3]
    add     x6, x6, #0x200000
    add     x2, x2, #1
    cmp     x2, #512
    b.ne    6b
.endif
    dsb     ish                         // que los demás núcleos vean las tablas al leerlas sin caché

    MMU     en_alto

en_alto:
    ldr     x1, =__pilas_fin            // pila del núcleo 0, ya en direcciones altas
    mov     sp, x1

    ldr     x1, =__bss_inicio           // limpiar .bss
    ldr     x2, =__bss_fin
2:  cmp     x1, x2
    b.hs    3f
    str     xzr, [x1], #8
    b       2b

3:  mov     x0, x20                     // árbol de dispositivos (dirección física)
    mov     x1, x21                     // 1 si arrancó en EL2
    bl      kmain
4:  wfe
    b       4b

.if PLACA_PI5
// La copia de la imagen a 0x80000 (x1 = dónde está, por encima; x2 = 0x80000), hacia delante: el destino está por
// debajo, así que nunca se pisa lo que falta por leer. Va al final de la imagen (enlace.ld, tras .data): el destino
// acaba antes de llegar a estas instrucciones, que siguen intactas mientras se copia. Sin MMU: la copia va a la RAM.
    // Con push/pop: con `.section` y `.previous`, el ensamblador de LLVM dejaba en .reubicar todo lo que venía detrás
    // (cambiar_ttbr1, trasladar, los núcleos 1 a 3), y el mapa del kernel lo proyecta como datos, sin ejecutar: la Pi 5
    // se colgaba al pasar a ese mapa (G1 de docs/GPU_NATIVA_LOOP.md, hallado con el banco).
    .pushsection .reubicar_codigo, "ax"
reubicar:
    ldr     x3, =__datos_fin            // lo que hay que copiar: hasta el final del fichero (la .bss no viene)
    ldr     x4, =__kernel_inicio
    sub     x3, x3, x4
    add     x3, x3, x1                  // fin del origen
    mov     x4, x2
1:  ldp     x5, x6, [x1], #16
    stp     x5, x6, [x4], #16
    cmp     x1, x3
    b.lo    1b
    dsb     sy
    ic      iallu
    dsb     sy
    isb
    br      x2                          // a _start, ya en su sitio (x0 sigue siendo el árbol)
    .ltorg
    .popsection
.endif

// cambiar_ttbr1(x0 = tabla nueva, x1 = tabla vacía, x2 = __tabla_l1; las tres físicas): pasa la mitad alta de este
// núcleo a las tablas del mapa del kernel (mapa.rs, C34). Sigue la regla de romper antes de hacer: corre desde la
// proyección identidad, deja TTBR1 vacío, vacía la TLB y solo entonces pone la tabla nueva. Entre medias no toca la
// memoria, ni la pila. Al volver, TTBR0 queda como estaba y se vacía la TLB otra vez, para que no queden entradas
// globales de la proyección identidad.
// El banco de la Pi 5 (BANCO_PASOS, opción `banco`): si x11 vale \n, reinicia ya por PSCI (SYSTEM_RESET por `smc`),
// sin tocar memoria ni aparatos. Desde el Linux de la Pi, el tiempo fuera dice si llegó a ese paso.
.macro BANCO_PASO n
.if BANCO_PASOS
    cmp     x11, #\n
    b.ne    98f
    movz    x0, #0x0009
    movk    x0, #0x8400, lsl #16
    smc     #0
98:
.endif
.endm

// El banco (paso 9): traduce con la MMU la dirección de x3 (`at s1e1r`) y lo cuenta en el tiempo: espera tantos
// segundos como el código de fallo de PAR_EL1 (FST + 1; 0 si se traduce bien) y reinicia por PSCI. x12 a x15 se pisan.
.macro BANCO_TRADUCIR
.if BANCO_PASOS
    cmp     x11, #9
    b.ne    97f
    at      s1e1r, x3
    isb
    mrs     x12, par_el1
    mov     x13, #0
    tbz     x12, #0, 96f
    ubfx    x13, x12, #1, #6
    add     x13, x13, #1
96: mrs     x14, cntfrq_el0
    mul     x14, x14, x13
    mrs     x15, cntpct_el0
    add     x14, x14, x15
95: mrs     x15, cntpct_el0
    cmp     x15, x14
    b.lo    95b
    movz    x0, #0x0009
    movk    x0, #0x8400, lsl #16
    smc     #0
97:
.endif
.endm

    .globl  cambiar_ttbr1
cambiar_ttbr1:
    mov     x11, x3                     // el paso del banco (0: ninguno)
    mrs     x9, daif
    msr     daifset, #0xf
    mrs     x10, ttbr0_el1
    msr     ttbr0_el1, x2
    isb
    tlbi    vmalle1
    dsb     nsh
    isb
    BANCO_PASO 1
    ldr     x4, =0xFFFFFF8000000000     // KERNEL_VA
    adr     x3, 1f
    sub     x3, x3, x4
    br      x3                          // a la misma instrucción por su dirección física
1:  BANCO_PASO 2
    msr     ttbr1_el1, x1
    isb
    tlbi    vmalle1
    dsb     nsh
    isb
    BANCO_PASO 3
    msr     ttbr1_el1, x0
    isb
    tlbi    vmalle1
    dsb     nsh
    isb
    BANCO_PASO 4
    adr     x3, 2f
    add     x3, x3, x4
    BANCO_TRADUCIR
    br      x3                          // de vuelta a la mitad alta, ya con el mapa nuevo
2:  BANCO_PASO 5
    msr     ttbr0_el1, x10
    isb
    tlbi    vmalle1
    dsb     nsh
    isb
    msr     daif, x9
    ret

// trasladar(x0 = tabla nueva, x1 = tabla vacía, x2 = __tabla_l1, x3 = destino, x4 = origen, x5 = tamaño; todas
// físicas): como cambiar_ttbr1, pero con TTBR1 vacío copia la imagen del kernel de origen a destino y la lleva a la
// caché de instrucciones antes de poner la tabla nueva, que ve la imagen en el destino (C38). Entre medias no toca la
// memoria salvo para la copia, así que la copia es una foto exacta: pila, variables y todo.
    .globl  trasladar
trasladar:
    mrs     x9, daif
    msr     daifset, #0xf
    mrs     x10, ttbr0_el1
    msr     ttbr0_el1, x2
    isb
    tlbi    vmalle1
    dsb     nsh
    isb
    ldr     x11, =0xFFFFFF8000000000    // KERNEL_VA
    adr     x12, 5f
    sub     x12, x12, x11
    br      x12                         // a la proyección identidad
5:  msr     ttbr1_el1, x1
    isb
    tlbi    vmalle1
    dsb     nsh
    isb
    mov     x6, x4                      // copiar, de 16 en 16 bytes
    mov     x7, x3
    add     x8, x4, x5
6:  ldp     x12, x13, [x6], #16
    stp     x12, x13, [x7], #16
    cmp     x6, x8
    b.lo    6b
    mov     x7, x3                      // la copia, hasta la RAM (punto de coherencia): los núcleos 1 a 3 la leen
    add     x8, x3, x5                  // con las cachés apagadas (auditoría de la fase 3, M5); y de ahí a la de
7:  dc      cvac, x7                    // instrucciones
    add     x7, x7, #64
    cmp     x7, x8
    b.lo    7b
    dsb     sy
    ic      iallu
    dsb     nsh
    isb
    msr     ttbr1_el1, x0
    isb
    tlbi    vmalle1
    dsb     nsh
    isb
    adr     x12, 8f
    add     x12, x12, x11
    br      x12                         // a la mitad alta: ya es la copia
8:  msr     ttbr0_el1, x10
    isb
    tlbi    vmalle1
    dsb     nsh
    isb
    msr     daif, x9
    ret

// --- Núcleos 1 a 3 ---
// Entran aquí desde la tabla de espera del firmware, en EL2, little-endian y sin MMU (C9).
    .globl _secundario
_secundario:
    NUCLEO  x19                         // número de núcleo
    A_EL1   sec_el1
sec_el1:
    MMU     sec_alto
sec_alto:
    // Al mapa del kernel antes de usar la pila (C38): con la imagen trasladada, la pila de este núcleo está en la
    // copia, y lo que se pusiera antes en la pila vieja se perdería al cambiar.
    ldr     x3, =MAPA_L1_SECUNDARIOS
    ldr     x0, [x3]
    cbz     x0, 1f
    ldr     x3, =MAPA_VACIA_SECUNDARIOS
    ldr     x1, [x3]
    mrs     x2, ttbr0_el1
    mov     x3, xzr                     // sin paso del banco
    bl      cambiar_ttbr1
1:  ldr     x1, =__pilas_fin            // pila: una ranura de 32 KB por núcleo, hacia abajo desde el final
    lsl     x2, x19, #15
    sub     x1, x1, x2
    mov     sp, x1
    mov     x0, x19
    mov     x1, x21                     // 1 si arrancó en EL2
    bl      kmain_secundario
7:  wfe
    b       7b
