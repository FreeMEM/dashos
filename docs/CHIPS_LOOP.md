# Chips del Amiga, fases 1, 2 y 3: plan y bitácora

Encargo del usuario (2026-11-27), por medio de `jefe-dash`: empezar la fase 1 de S18 (`docs/diseño/S18-chips.md`).
Hay que capturar los accesos a `$DFF000` y a los CIA, con un reloj propio de la caja, sobre `caja/motor.h`, para que
valga con Emu68 en ARM y con RelevoJIT en x86. Lo lleva la sesión `dashos-x86`, en la rama `chips` (`.worktrees/chips`,
sale de `origin/main` 4d7cea5b).

Decidido por el usuario el mismo día: el Workbench clásico no se instala (para eso están DashOS, Hangar y Paq). Por
eso la ROM no hace falta para lo que importa, que son los juegos y las demos que tocan los chips. Sin Kickstart va la
ROM de AROS (S36), y la ROM propia sale de la caja nativa más los chips (el modo mixto).

## Qué cambia respecto a S18

S18 es del 2026-11-08 y piensa solo en Emu68. Desde entonces:

- **Hay interfaz de motor** (`caja/motor.h`): Emu68 en ARM y RelevoJIT en x86. Los chips van del lado de la caja,
  sin saber qué motor tienen delante. Cada motor captura los accesos a su manera y llama a los chips.
- **RelevoJIT ya captura sin fallos**: sus páginas `RELEVO_PAGE_HOST` (64 KB) llaman a `host.read` y `host.write`,
  y `relevo_cycles` da la hora en ciclos de 68000. En x86 no hace falta tocar RelevoJIT ni el kernel.
- **En ARM, Emu68 necesita del kernel la entrega del fallo** al propio proceso (S18, sección 2, "Lo que pide al
  kernel", punto 1). Hoy un fallo de página en EL0 mata el proceso (`kernel/src/base/excepciones.rs`). Después: la
  decodificación de la instrucción ARM y la reescritura con un trampolín.
- **La caja de ARM es little-endian** (U7, PR #14). Los chips reciben los valores ya en el orden del 68k, como los
  da `host.read`/`host.write` en RelevoJIT.

## Reglas de cada vuelta

1. **Cuota.** Manda `python3 ~/.claude/scripts/cuota.py`: VERDE adelante, AMBAR nada nuevo y esperas al doble,
   ROJO parar el bucle y los agentes.
2. **Un agente a la vez.** La sesión coordina, revisa y prueba; el agente implementa con papel de implementador.
3. **Sala limpia** (`AGENTS.md`, regla 1). Fuentes: el Amiga Hardware Reference Manual, la hoja de datos del 8520 y
   el núcleo de vAmiga (MPL-2.0; se puede leer y tomar trozos con su aviso, tras revisar las cabeceras). UAE, WinUAE
   y Amiberry no se leen. Nada de la ROM en git.
4. **`unsafe` solo en `kernel/src/base/`.** Los chips van en Rust sin `unsafe`, con pruebas en el PC (`cargo test`).
5. **Cada vuelta**, la sesión comprueba que siguen pasando `make -C kernel prueba` (ARM) y `caja-x86`. Si algo
   está roto y no se arregla, se revierte.
6. **Apuntar.** `[x]` en la tarea y una entrada en la bitácora: qué se hizo, qué se comprobó y qué no.
7. **Hacia fuera.** Sin push ni PR sin el sí del usuario; unir en `main`, con su sí a través de `jefe-dash`. Al
   cerrar cada fase, aviso a `jefe-dash`.
8. **Emulador compartido.** FS-UAE, con el cerrojo `/run/user/1000/dash-emu-red.lock`; se matan solo los PIDs
   propios.
9. **Otras sesiones.** `dashos-ec` (antes `dashos-aarch64`) toca `caja/caja.c`, `caja/programas.S` y `caja/Makefile` en su rama: antes
   de tocar esos ficheros, avisarla.

## Tareas

- [x] K1 **Los chips, en Rust y sin motor.** Un crate nuevo `caja/chips` (`no_std`, sin `unsafe`), con pruebas en el
  PC:
  - **Reloj.** La hora en ciclos de 68000 (PAL, 7.093.790 Hz). El reloj E de los CIA es la hora / 10. Una línea
    son 227,5 ciclos de color (454 de CPU), y un cuadro, 312 líneas (313 en los largos).
  - **Bus.** Qué es cada dirección: CIA-A en `$BFE001` (bytes impares), CIA-B en `$BFD000` (bytes pares), con el
    registro en los bits 8-11. Los chips, en `$DFF000`-`$DFF1FF`. Las demás, a la función de "nadie" (lee 0 y se
    apunta).
  - **Los dos CIA (8520).** Puertos y direcciones (PRA, PRB, DDRA, DDRB). Temporizadores A y B: una vez o
    continuos, carga forzada, cuenta de pulsos del A en el B. Contador TOD: el CIA-A cuenta cuadros y el CIA-B
    líneas, con su alarma y su lectura congelada. ICR, con su máscara y la lectura que borra. CRA y CRB. Todos
    calculados con pereza a partir de la hora.
  - **Agnus mínimo.** `VPOSR`, `VHPOSR` (y `VPOSW`/`VHPOSW`) sacados de la hora. `INTENA`, `INTENAR`, `INTREQ` e
    `INTREQR` con su bit SET/CLR. El nivel de interrupción que pide (`IPL`). `DMACON` y `DMACONR` guardados.
  - **Cola de sucesos.** La hora del siguiente: fin de línea, fin de cuadro (`VERTB`) y desborde de un temporizador.
    Lo que pasa en cada uno sube a `INTREQ`.
- [x] K2 **La interfaz.** En `motor.h`, lo que la caja da al motor: `caja_chip_leer(dir, tam, hora)` y
  `caja_chip_escribir(dir, valor, tam, hora)`. Y lo que el motor da: `motor_ciclos()`, para saber la hora fuera de un
  acceso. Las funciones en C de `pegamento/` llaman a `caja/chips`. Los chips, apagados de serie: se encienden por
  programa (en la cabecera, o una llamada de la caja) o en las pruebas. Sin ellos, la caja sigue como hoy: un acceso
  ahí es un fallo (el Enforcer).
- [x] K3 **RelevoJIT (x86).** Con los chips encendidos, `motor_relevo.c` proyecta `$BF0000`-`$BFFFFF` y
  `$DF0000`-`$DFFFFF` como `RELEVO_PAGE_HOST`, y sus `read`/`write` llaman a K2 con la hora de `relevo_cycles`.
  Una prueba 68k nueva, `caja/pruebas68k/chips.c`: lee `VPOSR` hasta que cambia de línea, pone en marcha el
  temporizador A del CIA-A una vez, espera a su bit de ICR y lee el TOD. Escribe los sucesos en orden, con
  "bien" o "MAL" en cada uno. Va en `caja-x86`. Se miran el intérprete y el JIT, porque el JIT solo estima los
  ciclos.
- [x] K4 **Oráculo.** `chips.exe`, el mismo binario, en FS-UAE con el Kickstart del usuario: las mismas líneas.
  Lo que dependa de tiempos se escribe como orden o como un margen (un temporizador de 709 tics da de 14 a 17
  líneas), no como número exacto. Con el sistema parado mientras mide (`Disable`), y usando temporizadores que el
  Kickstart no tenga en uso.
- [x] K5 **El kernel entrega el fallo al proceso** (ARM primero, x86 después). Una llamada nueva para registrar un
  manejador y otra para reanudar desde un marco (S18, sección 2, "Lo que pide al kernel"). Un fallo dentro del
  manejador mata el proceso, como hoy. Con su prueba en `pruebas.rs` y su entrada en `docs/referencia/kernel.md`.
- [x] K6 **Emu68 (ARM).** Con los chips encendidos, la caja deja sin proyectar `$BF0000`-`$BFFFFF` y
  `$DF0000`-`$DFFFFF`. El manejador de K5 decodifica el `ldr`/`str` de A64 (tamaño, registro, dirección y
  actualización de la base), llama a K2 y sigue tras la instrucción. La hora sale del contador de instrucciones de
  Emu68 por un coste medio: es aproximada hasta que el traductor sume ciclos. `chips.exe` pasa en `arranque-virt`.
- [x] K7 **Reescritura (ARM).** Tras el primer fallo en un sitio, la instrucción pasa a un `bl` a un trampolín
  (S18, "Los siguientes: la instrucción reescrita"). Se mide el coste por acceso, con fallo y con trampolín, en QEMU
  (solo para comparar; los tiempos de verdad, en la Pi).
- [x] K8 **Contador hacia atrás e interrupciones.** El motor vuelve a los chips cuando llega la hora del siguiente
  suceso, y los chips ponen el `IPL`. En la caja nativa, los niveles 6 y 7 ya los usa la caja: aquí solo se dejan
  preparados para la máquina entera (fase 2), sin entregarlos todavía.

Lo que no es de la fase 1: el Copper, el Blitter, Denise, Paula, el disco, la máquina entera y AGA (fases 2 a 7
de S18).

### Fase 2 (adelantada)

- [x] B1 **El Blitter.** De OCS, en `caja/chips/src/blitter.rs`, cableado al bus de `Chips`. Copia (las cuatro fuentes,
  minterms, desplazamientos, máscaras, módulos, descendente), relleno (inclusivo, exclusivo, `FCI`) y líneas (octantes,
  `SING`, textura, acumulador en `BLTAPT`), todo de una vez al escribir `BLTSIZE`; `BZERO`, y `BBUSY` hasta una hora
  estimada en la que sube `BLIT`. La chip RAM la da la caja (`src/memoria.rs`, `Chips::escribir_con` y
  `Chips::avanzar_con`). Oráculo: `caja/pruebas68k/blitter.c` con los casos de `blitter_casos.h`.
- [x] B2 **El Copper.** `caja/chips/src/copper.rs`, cableado a `Chips`: `COP1LC`, `COP2LC`, `COPJMP1`, `COPJMP2`,
  `COPCON` (`CDANG`) y `COPINS`; `COPEN` y `DMAEN` en `DMACON`. `MOVE` (con los registros prohibidos), `WAIT` y `SKIP`
  con sus máscaras y `BFD`, contra la posición del haz y con pereza. La chip RAM la da la caja (`src/memoria.rs`,
  `MemoriaChip`). Los registros de color y `BPLCON0`/`1`/`2` se guardan para Denise. Oráculo:
  `caja/pruebas68k/copper.c`.
- [x] B3 **El audio de Paula.** De OCS, en `caja/chips/src/paula.rs`, cableado al bus de `Chips`. Los cuatro canales
  (`AUDxLC`, `AUDxLEN`, `AUDxPER`, `AUDxVOL`, `AUDxDAT`) con la máquina de estados del manual, el DMA de audio
  (`AUDxEN` y `DMAEN`, una palabra por línea en el ciclo de cada canal), el modo manual, `AUD0`-`AUD3` en `INTREQ` como
  sucesos de `siguiente_suceso`, `ADKCON`/`ADKCONR` con la modulación de volumen y de periodo, y la salida en muestras
  estéreo i16 a una frecuencia dada (`Chips::sonido`, `Chips::muestras`), con un filtro de paso bajo que se puede
  apagar. Oráculo: `caja/pruebas68k/paula.c`.
- [x] B4 **Los planos y Denise.** `caja/chips/src/denise.rs`: el DMA de planos de Agnus (`BPL1PT`-`BPL6PT`,
  `BPL1MOD`/`BPL2MOD`, `DDFSTRT`/`DDFSTOP`, la ventana vertical, `BPLEN`; los ciclos que usa no los tiene el Copper) y
  Denise de OCS (`BPLxDAT`, `BPLCON0`-`2`, `COLOR00`-`31`, la ventana horizontal): baja y alta, 1 a 6 planos, EHB,
  HAM6, campos dobles con `PF2PRI`, desplazamiento fino, borde en `COLOR00`, campos del entrelazado. A nivel línea,
  con los cambios a mitad de línea en su sitio. La imagen (752 x 286, `0x00RRGGBB`) la recibe quien da la chip RAM
  (`MemoriaChip::linea_de_video`, `ConPantalla`). Oráculo: `caja/pruebas68k/denise.c` con `denise_modos.h`, contra
  capturas de FS-UAE.
- [x] B5 **Los CIA completos.** Las dudas de K1 resueltas con medidas en FS-UAE (`caja/pruebas68k/cia.c`, A1200 y
  A500) y vAmiga; el registro serie en los dos sentidos; el teclado del Amiga en el del CIA-A (`src/teclado.rs`,
  `Chips::tecla`), con su saludo y la resincronía; los puertos (`Chips::ovl`, `led`, `fuego`, `disco_senales`,
  `disco_lineas`) y `Chips::tras_el_arranque`. Pruebas: `caja/chips/tests/cia.rs`.
- [x] B6 **Los sprites y los choques.** `caja/chips/src/sprites.rs`: el DMA de sprites de Agnus (`SPRxPT`, las
  palabras de control y de datos en sus ciclos, `VSTART`/`VSTOP` con sus bits altos, el fin de la lista, varios
  sprites por canal, `SPREN`, los ciclos que se comen los planos con `DDFSTRT` temprano) y Denise (los 8 sprites,
  unidos, `SH0`, armar y desarmar, el modo a mano, prioridades con `BPLCON2` con un campo y con dos, solo dentro de
  la ventana), y los choques (`CLXCON`, `CLXDAT`). Oráculo: `caja/pruebas68k/sprites.c` con `sprites_escenas.h`,
  contra capturas de FS-UAE y su `CLXDAT`.

### Fase 2: la máquina entera mínima

Encargo del usuario (2026-11-28): "arranca la fase 2". La lleva la sesión `dashos-2f` (antes `dashos-x86`), en la rama
`chips-fase2` (`.worktrees/chips2`, sale de `origin/main` 45f70f38). Los chips ya están (K1-K8, B1-B6); falta la
máquina alrededor. La prueba de S18 (sección 10): el Kickstart 3.1 de A500 del usuario (r40.63, en
`~/Descargas/Telegram Desktop/`, nunca en git) llega a la pantalla de "inserta un disco", igual que en FS-UAE.

Se empieza en la caja de Linux x86 (`make -C caja linux-x86`, RelevoJIT): se prueba en segundos y sin QEMU. Luego,
ARM y DashOS. La caja de Linux es de `amiga-en-linux`: antes de tocar `caja_linux.c`, `plataforma_linux.c` o
`programas_linux.S`, avisarla (regla 9).

- [x] M1 **La máquina entera, en la caja de Linux x86.** Un modo nuevo de la caja (`--maquina <rom>` o una variable
  de entorno; los chips, encendidos):
  - **La memoria del Amiga.** Chip RAM desde 0 (512 KB; 1 MB como opción), "slow RAM" en `$C00000` (512 KB, como
    opción), la ROM en `$F80000` (512 KB; una de 256 KB, repetida en `$FC0000`). La chip RAM es la misma que ve
    `MemoriaChip`: los chips y el 68k leen y escriben la misma memoria.
  - **`OVL`.** Al encender, la ROM se ve también desde 0. Al bajar el bit 0 de `PRA` del CIA-A (`Chips::ovl`), aparece la
    chip RAM.
  - **El arranque.** SSP y PC salen de las dos primeras palabras largas de la ROM. La CPU en supervisor, sin la
    caja nativa: ni exec propio, ni línea A, ni las bibliotecas de la caja. `RESET` reinicia los chips y los CIA.
  - **Lo que no existe.** Lo que no es memoria ni chips (autoconfiguración en `$E80000`, reloj en `$DC0000`, IDE,
    `$A00000`-`$BEFFFF` fuera de los CIA) se comporta como en un A500 sin ampliaciones (manual y vAmiga; se apunta qué
    se elige). Sin Enforcer.
  - **Interrupciones.** El `IPL` de los chips (K8), de 1 a 6, llega al 68k con sus vectores y su máscara. Aquí ya no
    hay niveles reservados para la caja.
  - **`STOP`.** Con el 68k parado, la hora salta al siguiente suceso, sin dar vueltas en vacío.
  - **Unidades de disco sin disco.** DF0: existe y no tiene disco (las líneas del CIA-B y el ID de la unidad, por el
    manual). DF1-DF3, ninguna.
  - **Traza.** Con `CAJA_AMIGA_TRAZA=maquina`: cada cambio de `COLOR00`, cada `RESET`, cada acceso a "nadie" y cada
    excepción del 68k, con la hora. Sirve para ver hasta dónde llega el Kickstart.
  - La prueba: el Kickstart 3.1 de A500 corre unos segundos de hora del Amiga sin caer, y la traza llega a la espera
    del disco. Lo que falte se apunta en la bitácora, con hasta dónde llega.
- [x] M2 **La pantalla de "inserta un disco".** La caja de Linux guarda la imagen de Denise (752 x 286) como PNG en el
  cuadro N (`--captura N fichero.png`). El oráculo: FS-UAE con el mismo Kickstart, A500, OCS, sin disco, en el mismo
  cuadro, por el cerrojo de la regla 8. Las dos imágenes tienen que coincidir (con un margen de cuadros para el
  momento en que sale la pantalla). La prueba va en `caja/pruebas_linux/`, y se salta si no está el Kickstart.
- [x] M3 **La ROM de AROS.** Se baja al construir (con su huella comprobada; nunca en git, `AGENTS.md` regla 2) y arranca
  en la máquina entera si no hay Kickstart. La prueba: llega a su pantalla de arranque sin disco (la imagen se compara
  con la de FS-UAE con esa misma ROM). Lo que la ROM de AROS pida de más (su ROM de extensión, otra memoria) se
  apunta.
- [x] M4 **ARM.** M1 a M3 con Emu68: la caja de Linux de ARM y la caja de DashOS en `arranque-virt` (la ROM de AROS en
  la imagen; el Kickstart del usuario solo si está en la máquina que construye). La chip RAM y la ROM, proyectadas; los
  chips, por el fallo y el trampolín de K6 y K7; el `IPL`, por el plazo de K8. M4a (la caja de Linux de ARM) y M4b (la
  caja de DashOS, `caja-maquina`): bitácora del 2026-11-29.
- [x] M5 **La ventana.** En DashOS, la imagen de Denise va a una ventana del compositor, a 50 cuadros por segundo. Con
  la prueba de la captura del compositor, en una imagen aparte (`make -C kernel arranque-virt-amiga`; bitácora del
  2026-11-29).

- [x] M6 **Los chips en la caja nativa (el modo mixto).** Lo pide `jefe-dash` (2026-11-28), para que la caja de Linux
  lleve programas de otros. ProTracker 4.1 cae al leer `$BFE001`: la caja nativa de Linux no lleva los chips
  (`docs/CAJA_LINUX_LOOP.md`, escenas de amiga-apps). En la caja nativa (Linux y DashOS, los dos motores):
  - Los CIA y Paula, encendidos cuando un programa los toca, sin tirar el sistema nativo. Los temporizadores de los CIA
    con sus interrupciones hacia el programa, en los niveles 2 y 6, sin chocar con los de la caja. Qué hace la caja con
    el nivel 6, por decidir aquí.
  - El sonido de Paula, hacia la salida de sonido de la caja (en Linux, la que tenga la caja; si no hay, se apunta).
  - **El pie de la ROM** (lo pide `amiga-en-linux`): Directory Opus lee `$FFFFEC` y cae. Se capturan las lecturas de
    `$F80000`-`$FFFFFF` y se contesta con un pie sintético: `$00080000` en `$FFFFEC`, la versión 40.68 en `$F8000C`, y
    lo demás 0. Ni una línea de la ROM (`AGENTS.md`, regla 2). Las escrituras, al Enforcer.
  - La prueba: ProTracker 4.1 abre y suena en la caja de Linux (con el sistema del usuario, como en las escenas), y
    Directory Opus pasa de la lectura de `$FFFFEC`. Hecho (bitácora del 2026-11-29): la prueba automática es
    `mixto.c`, en las cuatro cajas; ProTracker abre (no se le hizo sonar: ver la bitácora) y Directory Opus pasa.

- [ ] M6b **ProTracker toca un módulo de verdad.** Lo pide `jefe-dash` (2026-11-29). M6 dejó ProTracker 4.1 abriendo su
  pantalla en la caja nativa, pero sin sonar: la escena no carga ningún módulo, y la 4.1 suena por AHI, no por Paula.
  - Un módulo de prueba propio, hecho por un guion nuestro: muestras sintéticas (seno, cuadrada), varias notas, los 4
    canales y algún efecto sencillo. Es creación propia y puede ir en git; ningún módulo de otros en git.
  - Que ProTracker lo cargue y lo toque en la caja de Linux (x86 y, si se puede, ARM con `qemu-aarch64`), y que el
    sonido salga por el servidor de sonido sin huecos. Ver qué camino usa (AHI de la caja o Paula por M6) y arreglar lo
    que falle en él. Si en el sistema del usuario hay un programa que toque por Paula directamente (ProTracker 2.x/3.x,
    u otro), probarlo también: es el que de verdad ejercita M6.
  - Cargar el módulo sin teclado ni ratón de verdad: con lo que ya den las escenas (argumentos, ARexx, guion de
    arranque, los clics del compositor de mentira). Sin tocar `escenas.sh` ni los ficheros de amiga-en-linux.
  - La prueba automática: grabar la salida (como `mixto.sh`) y comprobar que las frecuencias de las muestras salen, en
    orden y sin huecos. Sin ProTracker ni el sistema del usuario (no van en git), se salta. Comparar con FS-UAE y el
    Kickstart 40.68 si hay algo comparable que medir.
  - Si sale natural, ProTracker en DashOS (`arranque-virt`); si no, queda pendiente.
  - A medias (bitácora del 2026-11-29): HippoPlayer (Aminet, del sistema del usuario) toca el módulo por Paula en las
    dos cajas de Linux, sin huecos y a su tempo, como en FS-UAE (`modulo.sh`, `modulo_oraculo.sh`). ProTracker 4.1 no
    carga el módulo: solo lo hace con el ratón o el teclado, que le llegan por su manejador de input.device, y la caja
    no pasa eventos a los manejadores (de amiga-en-linux).
    ProTracker 4.1 tocando en la caja de Linux: hecho en M6c. Queda ProTracker en DashOS (`arranque-virt`).

- [x] M6c **Los botones del ratón en los chips, y ProTracker tocando.** Lo pide `jefe-dash` (2026-11-29), tras la
  cadena de entrada de amiga-en-linux (`caja-linux-10`: los manejadores de input.device ya reciben el ratón, y
  `CajaGrafica::botones_raton()` da los botones tal como llegan del compositor).
  - En la caja nativa (modo mixto, `pegamento/src/chips.rs`): el botón izquierdo en el bit 6 del `PRA` del CIA-A
    (`$BFE001`, `/FIR0`; 0 = pulsado), el derecho en `DATLY` (bit 10 de `POTGOR`, `$DFF016`) y el central en `DATLX`
    (bit 8), los dos a 0 al pulsar, con el pin en entrada o en salida (Hardware Reference Manual; en vAmiga el ratón
    baja el pin igual). Leer ahí con los chips apagados los enciende (como M6) y da también los botones.
  - Del lado de `caja/chips`: los botones derecho y central del puerto 0 (`Chips::raton`), con sus pruebas.
  - ProTracker 4.1 toca el módulo de prueba (`modulo.py`) en la caja de Linux: un guion de escena propio (no `pt.txt`)
    y el compositor de mentira hacen los clics (DISK OP., el fichero, PLAY). La grabación (`medir_modulo.py`): los
    tonos en orden y sin huecos. Prueba automática que se salte sin el sistema del usuario (como `modulo.sh`), y una
    captura del patrón avanzando.
  - Hecho (bitácora del 2026-11-29): `raton.exe` en `mixto.sh` y `protracker.sh`, con las dos cajas de Linux. Hizo
    falta también atender al compositor una vez por cuadro, no ceder con una tarea prestada y arreglar `ExNext`.

- [x] M7 **La ROM del Amiga, elegida en Ajustes.** Lo pide el usuario (2026-11-29): poder poner otra ROM (un Kickstart
  propio) sin tocar la imagen ni `DASHOS_KICKSTART`.
  - En Ajustes (`usuario/src/bin/ajustes.rs` o `centro.rs`, lo que sea el centro de control), una entrada "ROM del
    Amiga" con "Elegir ROM..." (el selector de ficheros) y "Usar AROS" (volver a la libre).
  - Se guarda como texto en `ENVARC:` (S36, regla 1), por ejemplo `kickstart = Home:Amiga/ROM/kick40068.A1200`. La ROM
    no se copia ni se mira por dentro: solo se comprueba que mide 256 KB, 512 KB o 1 MB.
  - `caja-maquina` lee ese ajuste al arrancar. Sin ajuste, o si el fichero ya no está, usa AROS y lo dice.
  - Más adelante: un ajuste por juego, en el fichero de texto junto al juego.
  - Antes de tocar Ajustes, avisar a la sesión que lo lleva (preguntar a `jefe-dash` cuál es).
  - La prueba: en `arranque-virt-amiga`, con un ajuste que apunte a la ROM de prueba propia (`ventana.bin`), la ventana
    pinta sus escenas y no las de AROS; sin ajuste, AROS como ahora.
  - Hecho (bitácora del 2026-11-29): Ajustes > Caja Amiga, `ENVARC:Amiga/maquina` y las tres vueltas de
    `arranque-virt-amiga`. Provisional: la máquina la lanza `inicio`, y su `Home:` es `C`, como el del centro.

Lo que no es de la fase 2: el disco ADF, el teclado y el ratón del Amiga en la ventana, el sonido hacia el servidor de
audio (fase 4), el disco duro y WHDLoad (fase 5), AGA (fase 6).

### Fase 3: disco, teclado, ratón y sonido de la máquina entera

Encargo del usuario (2026-11-29, en esta sesión): seguir con la fase 3. Es la fase 4 de S18 (sección 10): Paula hacia
el sonido, el disco ADF por DMA, teclado, ratón y joystick, y todo ello en la ventana de DashOS. Se enseña con un ADF
propio que arranca y suena, y con un juego del usuario jugable (en local, nunca en git). Como en la fase 2: primero en
la caja de Linux x86 (RelevoJIT), luego ARM (Emu68) y DashOS. Oráculo: FS-UAE con el Kickstart 3.1 de A500.

- [x] N1 **El disco ADF por DMA.** `--df0 <fichero.adf>` (y el ajuste de M7 cuando toque): la unidad con disco (motor,
  cabezal, pista 0, índice, cambio de disco, protección contra escritura), la pista en MFM a partir del ADF (sectores
  con su cabecera, sus sumas y el hueco), `DSKPT`, `DSKLEN` (las dos escrituras), `DSKSYNC`, `ADKCON` (`WORDSYNC`,
  `MFMPREC`), `DSKBYTR` y las interrupciones `DSKBLK` y `DSKSYNC`, a la hora del nivel línea. Solo lectura de momento.
  Fuentes: el Hardware Reference Manual, el formato de disco de AmigaDOS (el RKM de dispositivos, trackdisk) y vAmiga
  (`Core`, MPL, con su aviso). La prueba: un ADF propio, hecho por un guion de `tools/` (bloque de arranque con su suma
  que pinta la pantalla y escribe por la serie), arranca con el Kickstart 3.1 y con AROS igual que en FS-UAE (huellas y
  serie); y el Kickstart 3.1 lee un ADF de datos propio con `trackdisk.device` (DiskChange, lectura de pistas sueltas).
- [ ] N2 **Teclado, ratón y joystick de la máquina.** El teclado por el registro serie del CIA-A (`SP`, `KDAT`, el
  saludo con `KCLK`, los códigos crudos del A500, el arranque del teclado con `$FD`/`$FE`), el ratón por los contadores
  de `JOY0DAT` y los botones (`PRA` y `POTGOR`, ya de M6c), y el joystick por `JOY1DAT` y el disparo. De la ventana de
  la caja de Linux (Wayland) y de la de DashOS. La prueba: un ADF propio que enseña en pantalla y por la serie las teclas
  y el ratón que le llegan, con eventos de prueba (el compositor de mentira, `compositor_falso.py`, y en DashOS las
  teclas de QEMU), contra lo que se espera; y el Kickstart 3.1 con su pantalla de "inserta un disco" no se cuelga con
  teclas.
- [ ] N3 **El sonido de la máquina.** Paula de la máquina entera hacia el sonido del anfitrión: en Linux por el
  servidor de sonido (como el modo mixto, M6), en DashOS por el servicio de sonido, a su hora (sin huecos ni deriva; la
  máquina manda el ritmo y el sonido se ajusta). La prueba: un ADF propio que toca un tono y una muestra por los cuatro
  canales, grabado, con las frecuencias y los lados de FS-UAE.
- [ ] N4 **En DashOS.** La máquina con disco en la ventana: el ADF desde `Home:` (o el ajuste de M7, ampliado con
  `df0 = ...`), las teclas y el ratón de la ventana hacia N2, y el sonido de N3. La prueba: `arranque-virt-amiga` con el
  ADF propio de N1 arranca, pinta y suena; las teclas de QEMU llegan.
- [ ] N5 **Un juego del usuario, jugable.** Con un ADF del usuario (en local; nunca en git ni en capturas que se
  publiquen fuera), en Linux y en DashOS: arranca, se ve, suena y se juega con teclado y ratón o joystick. Tabla con lo
  que va y lo que no, como la de las escenas. Lo que salga se arregla aquí o pasa a la tarea que toque.

## Bloqueos

(ninguno)

## Bitácora

### 2026-11-27

- Plan escrito. Rama `chips` desde `origin/main` 4d7cea5b (lleva las PR #13 y #14).

- K1 hecho: `caja/chips` (crate `dashos-caja-chips`, `no_std`, `forbid(unsafe_code)`, sin dependencias, fuera de
  la compilación de la caja hasta K2). `Chips` con `leer`/`escribir` (1, 2 o 4 bytes, orden del 68k),
  `avanzar`, `siguiente_suceso` e `ipl`; los dos CIA en `src/cia.rs`. Fuentes: el Hardware Reference Manual y la
  hoja de datos del 8520, de memoria; no se leyó vAmiga ni nada de UAE o AROS.
  - Corrección al plan: en PAL todas las líneas tienen 227 ciclos de color (454 de CPU, 64 µs). El "227,5" y la
    alternancia de líneas de 227 y 228 son de NTSC. Cuadro de 313 líneas con `LOF` (de serie) y 312 sin él; `LOF`
    cambia en cada cuadro solo con entrelazado (`BPLCON0` bit 2, lo único que se guarda de `BPLCON0`).
  - Comprobado: `cargo test` (37 pruebas por el bus y 2 internas), `cargo clippy` sin avisos, y que compila sin `std`
    para `x86_64-unknown-none` y `aarch64_be-unknown-none-softfloat` (`-Zbuild-std=core`). No se tocó nada
    compartido, así que no se probó `make -C kernel`.
  - Dudas para el oráculo (K4), apuntadas como "Duda:" en el código: el pulso del TOD del CIA-A y `VERTB` caen al
    principio del cuadro y el del CIA-B al principio de la línea (en el Amiga, VSYNC y HSYNC van algo después); el
    temporizador desborda cada `latch + 1` pulsos y empieza a contar en el pulso siguiente a START (sin los dos
    ciclos de retraso del 6526); la línea /IRQ de los CIA sube `PORTS`/`EXTER` por nivel (vuelve a subir si se borra
    `INTREQ` antes de leer `ICR`); el TOD cuenta desde el reinicio y la alarma solo salta al contar; el pin CNT se
    toma alto y quieto; los espejos de los CIA van a "nadie"; escribir una posición del haz fuera del cuadro se
    queda en el borde; el bit 14 de `INTREQ` se guarda; `BZERO` a 0; las entradas de los puertos, a 1.

- K2 y K3 hechos (papel de implementador; fuentes: `caja/chips` de K1, el manual del hardware y la hoja de datos del
  8520; nada de UAE, WinUAE, FS-UAE, Amiberry ni AROS).
  - `caja/motor.h`: lo que la caja da al motor, `caja_chip_leer(dir, tam, hora)` y `caja_chip_escribir(dir, valor,
    tam, hora)` (orden del 68k); lo que da el motor, `motor_ciclos()` y `motor_chips(encendidos)`, que devuelve 1 si
    quedan como se pide. Las dos primeras, en `pegamento/src/chips.rs`, sobre `caja_chips::Chips` (dependencia nueva
    de `pegamento`), guardado en la `Caja` de `lib.rs`: sin `unsafe` nuevo.
  - Cómo se encienden: los enciende la caja entre programas, para el que los necesita (`chips()` en `caja.c`: primero
    `caja_chips_poner(1, motor_ciclos())`, unos chips nuevos con su hora 0 ahí, y después `motor_chips(1)`). El
    programa no hace nada: así `chips.exe` es el mismo binario que irá a FS-UAE en K4. Hoy solo para `chips.exe`; más
    adelante, una marca del programa. Al apagarlos, `caja_chips_poner(0, 0)` dice cuántos accesos fueron a "nadie".
  - `motor_chips(1)` dice 0 si la RAM del 68k ya llega a `$BF0000` (exec puede tener bloques ahí), y con los chips
    encendidos `caja_ampliar_ram` no crece hasta ellos. Pendiente: la RAM de la caja crece seguida desde `$100000`
    hasta 3 GB y pasa por encima de `$BF0000` y `$DF0000`; para encender los chips con un programa grande habrá que
    dejar esos huecos fuera de la RAM (o crecerla por encima de `$E00000`).
  - Emu68 (`motor_emu68.c`): `motor_ciclos` = el contador de instrucciones (`CTX_INSN_COUNT`, v20) por 8;
    `motor_chips(1)` da 0 (K6). En ARM la caja no lanza `chips.exe` y dice "chips: sin chips en este motor".
  - RelevoJIT (`motor_relevo.c`, rev f74486e: tiene `relevo_host.read/write`, `RELEVO_PAGE_HOST`, `relevo_map` y
    `relevo_cycles`): con los chips encendidos, las páginas de 64 KB `$BF0000` y `$DF0000` pasan a
    `RELEVO_PAGE_HOST`, y vuelven a `RELEVO_PAGE_NONE` al apagarlos, con `relevo_invalidate_all`. El `host.read/write`
    ya servía la primera página (la página 0 de verdad): ahora `anfitrion_leer/escribir` mira la dirección y manda lo
    de los chips a `caja_chip_*` con la hora de `relevo_cycles`.
  - `caja/pruebas68k/chips.c` (`chips.exe` en git): con `Disable()`, la línea del haz cambia a la siguiente; el
    temporizador A del CIA-A una vez con 709 tics sube TA en el ICR entre 14 y 17 líneas, se para solo, y leer el ICR
    lo borra; el TOD del CIA-A cuenta 1 entre dos cuadros y 5 en cinco (leído en la línea 20, tras el VSYNC); INTREQ
    con SET y CLR de `SOFT`. Escribe con el sistema en marcha, después. Va tras `saludo.exe` (prueba 4b de `caja.c`),
    con las líneas en `kernel/pruebas/caja_x86.txt` y en `arranque_virt.txt` (las de x86 con `#x86`, la de ARM entre
    `#[arm` y `#]`). "Duda:" en su cabecera sobre los temporizadores que usa el Kickstart.
  - Comprobado: `cargo test` de `caja/chips`; `make -C kernel caja-x86` con `MOTOR=interprete` y con `MOTOR=jit`
    (BIEN los dos): 16 líneas hasta TA, 4 lecturas del haz por línea, TOD +1 y +5, 0 accesos a nadie, en los dos
    motores (el bucle de espera va por el intérprete aun con el JIT: cada acceso a una página del anfitrión pasa por
    él). `make -C kernel prueba` (ARM). No comprobado: `arranque-virt` (ARM) ni `arranque-x86`, que llevan las líneas
    nuevas de `arranque_virt.txt`; ni FS-UAE (K4).
  - Toca `caja/caja.c`, `caja/programas.S` y `caja/Makefile` (regla 9: avisar a `dashos-aarch64`): la prueba 4b, el
    tope de la RAM con los chips, `prog_chips` y la dependencia de `chips.exe`.

- K5 hecho en ARM (papel de implementador; fuentes: el manual de la arquitectura ARMv8-A para ESR, FAR y SPSR, y el
  código del propio kernel). Rama `chips-fallo`.
  - Llamadas nuevas: **61** `fallo_manejador(entrada, pila, tamaño)` (entrada 0 lo quita) y **62** `reanudar(marco)`.
    En x86 las dos dan `E_NO_HAY`. Documentadas en `docs/referencia/kernel.md`, "Fallos del propio proceso".
  - Por hilo, no por proceso: el estado (entrada, fin de la pila y "dentro") va en el `Hilo` del planificador y solo
    lo toca el propio hilo, sin cerrojo. Los hilos nuevos nacen sin manejador.
  - Se entregan las clases 0x00 (no definida), 0x20 y 0x24 (fallo de instrucción y de datos: traducción, permisos,
    alineación) y 0x22 y 0x26 (PC y SP sin alinear). La FPU atrapada (C28) se trata antes, como hoy; el kernel no
    tiene más fallos propios de EL0 (no hay proyección bajo demanda ni pila que crezca). SError, BRK y los registros
    del sistema prohibidos (0x18) siguen matando.
  - El marco (288 bytes: x0-x30, SP, PC, PSTATE, ESR, FAR) va en lo alto de la pila del manejador, **en el orden de
    bytes del proceso** (la caja es big-endian), escrito y leído con las copias de C31 (permisos de EL0). Al entrar,
    x0 = SP = marco y x30 = 0. `reanudar` toma de PSTATE solo NZCV; rechaza un M distinto de EL0t de AArch64 y D, A o
    I enmascaradas, y un PC fuera de la mitad baja. Un fallo con "dentro" puesto, o un marco que no se puede escribir,
    mata el proceso como antes.
  - `unsafe`: ninguno nuevo fuera de `kernel/src/base/` (la lógica está en `base/excepciones.rs` y
    `base/planificador.rs`; `llamadas.rs` solo despacha).
  - Biblioteca: `dashos::fallos` (`fallo_manejador`, `fallo_quitar`, `reanudar`, `MarcoFallo` con un `assert` de
    288 bytes en compilación; el kernel lleva su `MARCO_FALLO` = 36 × 8).
  - Prueba: `usuario/src/bin/fallos.rs`, lanzado por `prueba_fallos` en `pruebas.rs`, en little-endian y en
    big-endian. Lee y escribe en una dirección sin proyectar (el manejador mira FAR, ESR y la instrucción, pone el
    registro destino o ve el valor escrito, PC + 4 y reanuda), ejecuta `udf #0` (el manejador comprueba que un marco
    con EL1h se rechaza y reanuda con Z puesta) y al final falla dentro del manejador: el kernel ve el proceso muerto
    con `Fin::Fallo`. En x86, `prueba_fallos` de `pruebas_procesos_x86.rs` comprueba `E_NO_HAY`.
  - Comprobado: `make -C kernel prueba` (ARM, BIEN, con las dos líneas K5), `make -C kernel prueba-x86` (BIEN, con la
    línea K5 de `E_NO_HAY`) y `make -C kernel caja-x86` (BIEN).
  - No comprobado: la Pi de verdad; los fallos de instrucción y de alineación (solo se prueban datos y la instrucción
    no definida); varios hilos con manejador a la vez.

- K4 (la sesión): `chips.exe` en FS-UAE con el Kickstart 3.1 del A1200 (`emu_run.py --machine a1200`). La primera
  vez, el TOD contó +3 en "cinco cuadros": en el Amiga, el acceso largo a `VPOSR`/`VHPOSR` son dos lecturas, y al pasar
  de la línea 255 a la 256 entre ellas sale la línea 0, un cuadro falso. La imitación lee las dos a la misma hora y no
  lo ve. Arreglado en la prueba (lee hasta que dos lecturas coinciden). Ahora, las seis "bien" en FS-UAE y en
  `caja-x86`. Diferencia que no es fallo: 9 lecturas del haz por línea en el A1200 de FS-UAE y 4 en la caja.
  Las dudas de K1 siguen sin mirar una a una: las pruebas no las distinguen.
- `arranque-virt` (ARM): BIEN con K2 y K3 (la caja dice "sin chips en este motor"). La primera vez falló el guion del
  selector de guardar (no escribió el nombre); repetido, bien. Intermitente, no de los chips.
- `arranque-x86`: no llegaba a arrancar desde la unión de `main` (el disco de prueba pedía `blanker` y `nocapslock`
  sin compilarlos para x86); arreglado (04e2f684). Ahora falla en "cuentas-2" del guardián: en x86 el guardián da el
  Shell por acabado antes de que acabe (línea 3187 frente al fin del Shell en la 3827), y Berta aún no existe. Viene
  de `main` (PR #11) y no de los chips: avisado a `jefe-dash`.

- B1 hecho (papel de implementador; rama `chips-blitter`, sale de `chips`): el Blitter de OCS, adelantado de la fase 2.
  - Fuentes: el Hardware Reference Manual (capítulo 6), de memoria, y vAmiga (`Core/Components/Agnus/Blitter`,
    MPL-2.0, cabeceras revisadas): de `FastBlitter.cpp`, `Blitter.cpp` y `BlitterRegs.cpp` sale el orden de cada
    palabra y de cada punto, el desplazador, el relleno y lo que hace cada escritura de registro; de los
    microprogramas de `SlowBlitter.cpp`, los ciclos por palabra según `USEx`. Reescrito en Rust, con el aviso MPL y el
    origen en la cabecera de `blitter.rs`. Nada de UAE, WinUAE, FS-UAE (su código), Amiberry ni AROS.
  - `src/memoria.rs`: el trait `MemoriaChip` y `SinMemoria`, tal cual los pide el encargo (la sesión del Copper hace
    el mismo fichero). `Chips::escribir_con` y `Chips::avanzar_con` reciben la chip RAM; `escribir` y `avanzar` son
    esas con `SinMemoria`, así que `pegamento/` no cambia (hoy sus blits leen 0 y no escriben). Punteros de 512 KB
    (`MASCARA_CHIP`, bits 18-1).
  - Cómo es: el blit entero al escribir `BLTSIZE`. `BBUSY` sigue a 1 hasta (2 + palabras × ciclos por palabra) ciclos
    de bus, o 4 por punto en líneas, a 2 ciclos de CPU cada uno; entonces baja y sube `BLIT` en `INTREQ`, como un
    suceso de `siguiente_suceso`. Sin `DMAEN` y `BLTEN`, el blit espera (con `BBUSY` a 1) y se hace al encenderlos.
    Los registros quedan como los deja el blit (punteros, `ASH`, `BSH`, `SIGN`, la última A y B leídas), y
    `BLTBDAT` pasa por el desplazador al escribirlo. Los registros del Blitter no se leen (van a "nadie").
  - Oráculo: `caja/pruebas68k/blitter.c` (`blitter.exe` en git) hace con `OwnBlitter` y `Disable` 42 blits de
    `blitter_casos.h` (24 de copia y relleno, 18 de líneas: los ocho octantes, horizontal, vertical, 45 grados, un
    punto, XOR, `SING`, textura, encadenados sin volver a escribir punteros, ancho 0, módulo negativo, relleno
    ascendente, `IFE` y `EFE` a la vez, `BLTBDAT` desplazada sin `USEB`) sobre 4096 bytes de chip RAM con datos
    conocidos, y escribe el CRC32 y `BZERO` de cada uno; al final, un blit con `BLTEN` apagado. `tests/blitter.rs`
    lee el mismo `blitter_casos.h`, hace los mismos blits y compara con las cifras de FS-UAE (A1200, Kickstart 3.1,
    `emu_run.py --machine a1200`): **los 42 iguales**, y el de sin DMA también (no escribe nada, `BBUSY` a 1, y al
    encender el DMA da la suma del caso 1). En FS-UAE, `BBUSY` se vio a 1 tras cada `BLTSIZE` y `BLIT` subió en todos.
  - Comprobado: `cargo test` (18 pruebas nuevas en `tests/blitter.rs`, a mano y el oráculo, y 3 internas),
    `cargo clippy --all-targets` sin avisos, compila sin `std` para `x86_64-unknown-none` y
    `aarch64-unknown-none-softfloat` (`-Zbuild-std=core`), y `make -C kernel caja-x86` (BIEN; `chips.exe` sigue igual).
  - No comprobado: los tiempos (la duración es una estimación; FS-UAE corre con la CPU a "max" y no sirve para
    medirlos); el robo de ciclos y `BLTPRI`; ECS (`BLTSIZV`/`BLTSIZH`, `BLTCON0L`, más de 512 KB); el Blitter a medias
    (un programa que lee lo que el Blitter está escribiendo ve ya el resultado); A1200 es AGA en FS-UAE, pero en estos
    modos el Blitter de AGA es el de OCS.
  - Dudas, en la cabecera de `blitter.rs`: qué pasa al escribir `BLTSIZE` con un blit en marcha (aquí el anterior se
    da por acabado y sube su `BLIT`); una línea con `USEB` o con ancho distinto de 2; `BZERO` antes del primer blit.
- B2 hecho (papel de implementador; rama `chips-copper`, sale de `chips`). Fuentes: el Hardware Reference Manual, de
  memoria, y el Copper del núcleo de vAmiga (`Core/Components/Agnus/Copper`, cabeceras MPL-2.0 revisadas), del que se
  toman los pasos de cada instrucción, el comparador y los registros prohibidos; el código está escrito de nuevo y lleva
  el aviso de dónde sale. No se leyó UAE, WinUAE, FS-UAE (su código), Amiberry ni AROS.
  - `src/copper.rs`: una máquina de estados por pasos de bus, cada uno a su hora (`Chips::avanzar_con` da cada paso con
    lo demás al día hasta él, así que lo que escribe queda en orden con `VPOSR`, `VERTB` y los CIA). Un `MOVE` son dos
    pasos (4 ciclos de color); un `WAIT`, tres y despierta 2 ciclos antes de la posición; un `SKIP`, cuatro. Solo
    ciclos pares, y nunca el `$E0`. La línea se compara en 8 bits (el `WAIT $FFDF` funciona por esos tiempos: el
    `WAIT` siguiente ya mira en la 256). Un `WAIT` que no llega en el cuadro y un `MOVE` prohibido lo paran hasta el
    cuadro siguiente; al empezar cada uno vuelve a `COP1LC`. Prohibidos (OCS): sin `CDANG`, `$000`-`$07E`; con él,
    `$000`-`$03E`. Un `MOVE` escribe por `escribir_custom`, el mismo camino que el 68k. `blitter_ocupado()` da `false`
    hasta que llegue el Blitter.
  - `src/memoria.rs` (`MemoriaChip`, `SinMemoria`), igual que en la rama del Blitter. `Chips` gana `avanzar_con`,
    `leer_con` y `escribir_con`; `avanzar`, `leer` y `escribir` llaman a esas con `SinMemoria`, y `pegamento/`
    no cambia.
    `MASCARA_CHIP` = 512 KB (OCS). `siguiente_suceso` no pasa del siguiente paso del Copper si está en marcha (en un
    `WAIT`, la hora en que despierta).
  - `COLOR00`-`COLOR31` (12 bits) y `BPLCON0`/`1`/`2` se guardan (`Chips::color`, `Chips::bplcon`). Escribir `COLOR00`
    ya no cuenta como acceso a nadie (cambiada esa línea de `direcciones_de_nadie`).
  - Oráculo: `caja/pruebas68k/copper.c` (`copper.exe`, en `make` de `pruebas68k` y en git). Una lista propia en chip RAM
    avisa con `MOVE` a `INTREQ` (`SOFT` o `COPER`) y el 68k, con `Disable` y `OwnBlitter`, apunta en qué línea ve cada
    bit. En FS-UAE con el Kickstart 3.1 del A1200 (`--machine a1200`): las ocho "bien", líneas 40, 80, 120, 286, 300 y
    40 (`WAIT`, `SKIP` que se cumple y que no, `WAIT $FFDF` y la línea 30, `COPJMP2` desde la lista, vuelta a `COP1LC`),
    sin `CDANG` el `MOVE` a `$044` para el Copper todo el cuadro, y con `CDANG` se hace (línea 40). La misma lista en
    `tests/copper.rs` (`oraculo_copper_c`) da las mismas líneas exactas.
  - Comprobado: `cargo test` (37 + 20 pruebas, más 2 internas), `cargo clippy --all-targets` sin avisos, que compila sin
    `std` para `x86_64-unknown-none`, `aarch64-unknown-none-softfloat` y `aarch64_be-unknown-none-softfloat`
    (`-Zbuild-std=core`), y `make -C kernel caja-x86` (BIEN; en este worktree hizo falta enlazar `third_party/Emu68` y
    `pkg2` del de `chips` y `make -C kernel usuario` antes).
  - No comprobado: la exactitud al ciclo frente al Amiga (el oráculo solo distingue líneas); el robo de ciclos de los
    planos y los demás DMA (aquí el Copper tiene todos los pares); `BFD` con un Blitter de verdad; ECS (con `CDANG`
    puede escribir todo) y AGA. La caja aún no da chip RAM a los chips, así que `copper.exe` no va en `caja-x86`.
  - Dudas: el oráculo es un A1200 (AGA): la diferencia de OCS con `CDANG` (`$000`-`$03E` prohibidos) no se pudo ver
    ahí, sale de vAmiga. Un `SKIP` que se cumple solo salta un `MOVE`; si lo siguiente es un `WAIT`, espera igual (como
    vAmiga; el manual dice "la instrucción siguiente"). Escribir `COPINS` no hace nada. Escribir `COP1LC` o `COP2LC`
    mueve también el contador si el cuadro empezó con el DMA del Copper apagado (como vAmiga). Al encender el DMA, el
    Copper sigue donde estaba, sin esperar a un ciclo par.

- Unión de B1 y B2 en `chips-blitter` (la sesión). Conflictos en `lib.rs` (los dos añadían `escribir_con` y
  `avanzar_con`, y cada uno su módulo `dma`: queda el del Blitter, que tiene todos los bits), en el `Makefile` de
  `pruebas68k` y aquí. Cosido lo que cada uno dejó para el otro: `blitter_ocupado` del Copper es ya `BBUSY`; un
  `MOVE` del Copper a `BLTSIZE` hace el blit con la chip RAM; encender `DMACON` avisa a los dos; y con el Copper
  parado en un `WAIT` con `BFD` a 0, `avanzar_con` para en el fin del blit para que siga a su hora (sin eso saltaba
  hasta el fin del cuadro). Prueba nueva `wait_con_bfd_a_0_espera_al_blitter`. Comprobado: `cargo test` (todas) y
  `cargo clippy --all-targets` sin avisos. `make -C kernel caja-x86` BIEN. No comprobado: `BFD` en el oráculo.
- B3 hecho (papel de implementador; rama `chips-paula`, sale de `chips-blitter`): el audio de Paula de OCS, adelantado
  de la fase 2.
  - Fuentes: el Hardware Reference Manual (capítulo 5 y su diagrama de estados), de memoria, y vAmiga
    (`Core/Components/Paula/Audio/StateMachine*.cpp` y, de `Core/Components/Agnus`, `Agnus.cpp`, `AgnusEvents.cpp`,
    `AgnusDma.cpp` y `Sequencer/SequencerDas.cpp`; MPL-2.0, cabeceras revisadas): las transiciones y lo que hace cada
    una, el contador de largo, el retraso de un ciclo de color de `AUDx`, y que una petición de DMA pasa a Agnus al
    acabar la línea y se sirve en la siguiente en el ciclo `$0D` + 2 × canal. Reescrito en Rust, con el aviso MPL y
    el origen en la cabecera de `paula.rs`. Nada de UAE, WinUAE, FS-UAE (su código), Amiberry ni AROS.
  - Cómo es: con pereza, de suceso en suceso (fin de periodo, lectura de DMA, subida de `AUDx`) en orden entre los
    cuatro canales. `siguiente_suceso` mira adelante en una copia, sin chip RAM, hasta la primera `AUDx` o el resto
    de sucesos (como mucho un cuadro); si un canal que modula lee una palabra antes, da esa hora. `AUDx` sube siempre;
    la enmascara `INTENA`. `Chips::leer_con` es nuevo: una lectura también pone al día el DMA de audio, y con `leer`
    (sin chip RAM) lee 0.
  - La salida: apagada de serie. `Chips::sonido(frecuencia, filtro)` la enciende; al poner al día los chips se toma una
    muestra en cada instante de salida con lo que suena entonces (canales 0 y 3 a la izquierda, 1 y 2 a la derecha,
    byte × volumen × 2), en un anillo de 2048 (unos 43 ms a 48 kHz) dentro de `Chips` (8 KB más); `Chips::muestras`
    pone al día y saca. Si nadie las saca se pierden las viejas (`muestras_perdidas`). El filtro es un polo a 4500 Hz,
    aproximado al fijo del A500; el del LED no está. No la usa nadie todavía.
  - Lo que se vio: tras cada `AUDx` se escriben `AUDxLC`/`AUDxLEN` del bloque siguiente al que empieza (el que empieza
    ya los tomó). La primera `AUDx` llega en la línea siguiente al encendido. Con `AUDxLEN` 1 el primer bloque dura
    dos palabras. Con un periodo bajo 124, el DMA da una palabra por línea y el bloque dura unas `AUDxLEN` líneas.
    Apagar el DMA no para el canal en seco: acaba la palabra y, con `AUDx` a 0, suena una más en modo manual (el
    oráculo lo vio: los casos seguidos en el mismo canal empezaban con el canal aún sonando; ahora `paula.c` espera a
    que se pare).
  - Oráculo: `caja/pruebas68k/paula.c` (`paula.exe` en git; no va en la caja), con `Disable`, mide en FS-UAE (A1200,
    Kickstart 3.1, `emu_run.py --machine a1200`) las líneas hasta la primera `AUDx` y entre las cuatro siguientes en
    11 medidas (`AUDxLEN` de 1 a 500, `AUDxPER` de 60 a 2000, los cuatro canales, `AUDxLEN` cambiado a mitad, dos
    canales a la vez) y el modo manual (20 palabras, canales 0 y 3): **0 fallos**. `tests/paula.rs` repite lo mismo y
    da las mismas líneas con una de diferencia como mucho (4 de las 11 medidas, iguales en todo).
  - Comprobado: `cargo test` (16 pruebas nuevas en `tests/paula.rs`: la hora exacta de cada `AUDx`, el ciclo de cada
    canal, `AUDxLEN` y `AUDxPER` 0, las direcciones que lee el DMA en varios bloques y al cambiar `AUDxLC`/`AUDxLEN`,
    apagar el DMA, sin `DMAEN`, el modo manual, sin `INTENA`, `ADKCONR`, las muestras con su volumen y su lado, el
    volumen nuevo en la palabra siguiente, el anillo lleno, el filtro, la modulación de volumen y los dos oráculos),
    `cargo clippy --all-targets` sin avisos, compila sin `std` para `x86_64-unknown-none` y
    `aarch64-unknown-none-softfloat` (`-Zbuild-std=core`), y `make -C kernel caja-x86` (BIEN; `chips.exe` bien, con 3
    lecturas del haz por línea en vez de 4: cada acceso pone al día también el audio, aunque esté parado).
  - No comprobado: el sonido de verdad (las muestras solo se miran en las pruebas; FS-UAE corre con
    `uae_sound_output = interrupts` y no se compara su salida); la modulación de periodo y la de los dos a la vez (solo
    se prueba la de volumen, y no con el oráculo); el filtro frente a un A500; el robo de ciclos; un Amiga de verdad.
  - Dudas, en la cabecera de `paula.rs`: el puntero de la primera palabra (la que no suena) al encender el DMA (aquí
    el que había, como vAmiga); una escritura de `AUDxDAT` por la CPU con el DMA en marcha cuenta como palabra; el
    orden de dos sucesos a la misma hora; que un canal que modula no suene (del manual; vAmiga repite su último
    byte). Coste: un canal con un periodo muy corto da un suceso por periodo (con `AUDxPER` 1, uno por ciclo de color).

- Unión de B3 en `chips-blitter` (la sesión), sobre B1 y B2. Conflictos en `lib.rs`: el paso de la hora del Copper
  (`avanzar_base`) recibe ahora la chip RAM, para que el DMA de audio lea a la hora de cada paso; los comentarios,
  juntados. Comprobado: `cargo test` (todas) y `cargo clippy --all-targets` sin avisos; `make -C kernel caja-x86`
  BIEN. No comprobado: el Copper escribiendo en los registros de audio en el oráculo.

- B4 hecho (papel de implementador; rama `chips-denise`, sale de `chips-blitter`): los planos y Denise de OCS.
  - Fuentes: el Hardware Reference Manual, de memoria, y vAmiga (`Core/Components/Denise` y
    `Core/Components/Agnus/Sequencer`, cabeceras MPL-2.0 revisadas): el orden de los planos en la unidad de lectura y
    la máquina de `DDFSTRT`/`DDFSTOP` de OCS, el biestable vertical, cuándo carga Denise sus registros según `BPLCON1`
    y dónde caen los 16 píxeles, el contador horizontal y el biestable de la ventana (borde hasta el primer
    `BPL1DAT`), y la traducción de campos dobles, EHB y HAM. Reescrito en Rust, con el aviso MPL y el origen en la
    cabecera de `denise.rs`. Nada de UAE, WinUAE, FS-UAE (su código), Amiberry ni AROS.
  - Cómo es: con pereza, ciclo de color a ciclo de color dentro de la línea. `Chips::avanzar_con` pone la imagen al
    día cuadro a cuadro (`pantalla_hasta`) antes de lo demás; antes de cada escritura en un color, `BPLCON0`,
    `BPLCON2` o la ventana, Denise traduce a colores lo que ya se ve con lo de antes (un cambio en el ciclo `h` vale
    desde la posición `2h`). `MemoriaChip` gana tres métodos con valor de serie (`quiere_video`, `linea_de_video`,
    `cuadro_de_video`): sin imagen (`SinMemoria`, `pegamento/`), Denise no pinta y Agnus solo lleva sus punteros, así
    que `pegamento/` no cambia. `Chips::cuadros_pintados()` dice cuántos cuadros hay y si el último era largo. Sin
    sprites: su sitio está marcado en `traducir`.
  - La imagen: 752 x 286, posiciones horizontales `$5C` a `$1D3` (en píxeles de baja, una columna por píxel de alta)
    y líneas 26 a 311: lo mismo que el cuadro entero de FS-UAE (su captura "full").
  - El Copper no usa los ciclos de los planos (`planos_usan_ciclo`): en alta con 4 planos, un `MOVE` pedido a mitad
    de la lectura cae al acabarla; en baja con 6, solo le quedan dos ciclos de cada 8.
  - Oráculo: `caja/pruebas68k/denise.c` (`denise.exe` en git) pone, con `Disable`, seis modos de
    `denise_modos.h` cuatro segundos cada uno, con su lista de Copper (barras de `COLOR00` en seis líneas, 16 `MOVE`
    seguidos en una, un cambio de `COLOR01` a mitad de una línea de la imagen y `BPLCON2` a mitad de pantalla): baja
    con 5 planos, alta con 4, EHB, HAM6, campos dobles con `PF2PRI` desde la línea `$AC`, y baja con 3 planos,
    desplazamiento fino distinto en cada campo, una palabra más de lectura con módulo y otra ventana. La captura no
    sirve con `--screenshot` de `emu_run.py` (la saca `shot.c` de la pantalla de Intuition): se corre FS-UAE con su
    ventana en un Xvfb propio y se pulsa F10 cada segundo con `action_screenshot`
    (`caja/chips/tests/denise_oraculo/captura.sh` y `teclas.py`). Su captura "full" es 752 x 572, sin filtro, con las
    líneas dobladas. `huellas.py` toma los grupos de capturas iguales (un modo cada uno) y guarda la huella de cada
    línea (`huellas.txt`, 26 KB); `tests/denise_oraculo.rs` pinta los mismos modos con los Chips y compara línea a
    línea: **los seis iguales, píxel a píxel**, con las barras, las bandas de los `MOVE` seguidos y el `MOVE`
    retrasado por los planos en alta (quitando ese retraso, la línea `$90` del modo 2 sale distinta). En EHB, el
    A1200 (AGA) parte a la mitad la componente de 8 bits y OCS la de 4: las 71.680 diferencias del modo 3 eran todas
    esa, y `huellas.py` la pasa a la de OCS antes de sacar la huella.
  - Comprobado: `cargo test` (18 pruebas nuevas en `tests/denise.rs` y el oráculo en `tests/denise_oraculo.rs`; las
    de antes siguen, con `direcciones_de_nadie` probando `SPR0POS` en vez de `BPL1DAT`), `cargo clippy --all-targets`
    sin avisos, que compila sin `std` para `x86_64-unknown-none` y `aarch64-unknown-none-softfloat`
    (`-Zbuild-std=core`), y `make -C kernel caja-x86` (BIEN).
  - No comprobado: el oráculo es un A1200 (Lisa), no un OCS; FS-UAE corre con la CPU a "max" (no exacto al ciclo). No
    se probaron en el oráculo: entrelazado, `BPLxDAT` escritos por el 68k, `BPU` = 7, DDF fuera de `$18`-`$D8`,
    cambios de `BPLCON1` o de DDF a mitad de línea, ni ventanas que se abren o cierran a mitad de línea. El robo de
    ciclos a la CPU no se imita. La caja aún no da chip RAM ni recibe la imagen.
  - Dudas, en la cabecera de `denise.rs`: `BPU` = 7 en OCS (aquí lee 4 y pinta 6); `PF2P` mayor que 4; las
    escrituras en `DDFSTRT`, `DDFSTOP`, `BPLCON0` y los punteros llegan a Agnus enseguida (en el Amiga, unos ciclos
    después); los píxeles que caen tras el final de la línea del haz van con su línea.

- Unión de B4 en `chips-blitter` (la sesión), sobre B1-B3. Conflictos en `lib.rs`: B3 y B4 habían dado los dos la
  chip RAM a `avanzar_base`; queda el reparto de B4 (la imagen cuadro a cuadro y después lo demás) y
  `avanzar_sin_pantalla` recibe también la chip RAM, para el DMA de audio. Comprobado: `cargo test` (todas, con el
  oráculo de la imagen) y `cargo clippy --all-targets` sin avisos; `make -C kernel caja-x86` BIEN. No comprobado: el
  audio con los planos a la vez (el DMA de audio no quita ciclos al Copper).
- K6 hecho (papel de implementador; fuentes: el manual de ARMv8-A para la codificación de las cargas y los guardados,
  el código de DashOS y el de Emu68: sus emisores en `M68k_EA.c`, `M68k_MOVE.c`, `M68k_LINE*.c` y `M68k_Endian.h`).
  - La memoria: en la caja de ARM ya no había nada en `$BF0000`-`$BFFFFF` ni en `$DF0000`-`$DFFFFF` (la RAM del 68k
    empieza en `$100000` con 4 MB; lo demás de la caja está por encima de 4 GB), así que no se quita nada: basta la
    regla de K2 de que la RAM no crezca hasta `$BF0000` y que `motor_chips(1)` diga 0 si ya llega.
  - `motor_chips(1)` (`motor_emu68.c`) pone un manejador de fallos (llamada 61) para el hilo de la caja, con una pila de
    64 KB en sus datos; `motor_chips(0)` lo quita (entrada 0). La entrada (`caja_entrada_fallo`, un asm suelto: GCC no
    hace `naked` en AArch64) guarda q0-q31, FPCR y FPSR (el JIT tiene vivos v8-v15 y v19-v31), llama a `chips_fallo` y
    reanuda (62). Atiende solo los fallos de datos con FAR en una de las dos zonas y PC en el código traducido; lo
    demás, y lo que no sabe decodificar, lo dice con `di()`, quita el manejador y reanuda en la misma instrucción: vuelve
    a fallar y el kernel termina el proceso como antes.
  - El decodificador va en `caja/fallo_a64.h`. Cubre las formas que emite el traductor para la memoria del 68k: LDR/STR
    de 1, 2, 4 y 8 bytes con desplazamiento sin signo, sin escalar (LDUR/STUR), pre y post-índice y con registro (UXTW,
    LSL, SXTW, SXTX, escalado o no); LDRSB, LDRSH y LDRSW a W y a X; LDP/STP de W y de X (desplazamiento, pre y
    post-índice, LDNP/STNP) y LDPSW; y las exclusivas de un registro (LDXR, LDAXR, STXR, STLXR, de 1 a 8 bytes; el
    guardado deja el estado a 0). No cubre las de la FPU (FMOVE a un registro de los chips), las atómicas de LSE ni
    LDAR/STLR, que el traductor no emite para esto.
  - Un acceso tiene que caer entero en una zona de 64 KB (la dirección sale de la instrucción, y FAR tiene que estar
    dentro); si cruza a RAM, a la otra zona o a nada, no se parte: acaba como sin chips. Un registro de 8 bytes son dos
    accesos de 4 a los chips y un par son dos registros, siempre el de la dirección menor primero, todos a la misma
    hora.
  - El orden de los bytes: lo que dan los chips se pone en un trozo de memoria con los bytes en el orden del 68k, y se
    carga de ahí en el orden de la caja (con la extensión de signo después); el guardado, al revés. Así el registro
    queda como con la carga de verdad: en big-endian, el valor; en little-endian, los bytes girados, que el REV que
    sigue en el código traducido endereza. La instrucción se lee siempre en little-endian.
  - La hora: `motor_ciclos()` dentro del manejador. El kernel no toca los registros de la FPU al entregar el fallo, y
    la entrada no pisa v20 antes de leerlo, así que es el contador de instrucciones (por 8) como estaba al fallar. Emu68
    lo suma al salir de cada bloque, así que dentro de un bloque la hora se queda en la de su entrada.
  - Prueba nueva en el PC: `caja/pruebas_fallo` (la lanza `make -C kernel prueba`): 83 instrucciones de todas esas
    formas se ejecutan de verdad con qemu-user sobre una memoria en `$BF0000` y se imitan con el decodificador sobre una
    copia; registros y memoria tienen que acabar iguales, en big-endian y en little-endian (20 vueltas al azar). Con un
    fallo metido a propósito (el giro de 16 bits), salen 299 errores.
  - `chips.exe` corre en ARM: fuera "chips: sin chips en este motor" en `arranque_virt.txt`, y las líneas "bien" son las
    mismas en ARM y en x86. Medidas en ARM, en las dos cajas: 3 lecturas del haz por línea (4 en x86), TA tras 15 líneas
    (16 en x86), TOD +1 y +5. Los márgenes de la prueba no se tocaron. `chips.exe` tarda unos 0,4-0,6 s en big-endian y
    de 0,6 a 2,2 s en little-endian (QEMU, no vale como medida).
  - Comprobado: `make -C caja/pruebas_fallo` (BE y LE, 0 fallos); `make -C kernel prueba` (BIEN); `make -C kernel
    caja-x86` (BIEN); `make -C kernel arranque-virt` con la caja big-endian (BIEN a la segunda: la primera falló en el
    guion del selector de guardar, el intermitente de siempre); con `CAJA_ORDEN=le`, BIEN a la tercera (las líneas de
    los chips, bien en las tres; las dos primeras fallaron lejos de la caja, una en el guion de `ajustes` y otra en los
    avisos hostiles del disco RAM, `avisos raros`: sin mirar, apuntado por si se repite).
  - No comprobado: la Pi de verdad; el coste por fallo (eso es K7); FS-UAE (no hacía falta: el binario no cambió).
  - Toca `caja/caja.c` solo en dos comentarios (regla 9: avisar a `dashos-aarch64`). No toca `caja/programas.S` ni
    `caja/Makefile`: `fallo_a64.h` es una cabecera. Toca `kernel/Makefile` (la línea de `pruebas_fallo`) y `caja/motor.h`
    (el comentario de `motor_chips`).

- B5 hecho (papel de implementador; rama `chips-cia`, sale de `chips-blitter`): los CIA completos.
  - Fuentes: el Hardware Reference Manual (el apéndice F y el teclado) y la hoja de datos del 8520, de memoria; vAmiga
    (`Core/Components/CIA`, `Core/Peripherals/Keyboard`, y de mirada `Memory.cpp`, `PaulaRegs.cpp`, `AgnusEvents.cpp`
    y el Blitter; MPL-2.0, cabeceras revisadas), del que salen la tubería de arranque de los temporizadores, la alarma
    por flanco, el registro serie en salida y el saludo del teclado, reescritos con el aviso MPL en `cia.rs` y
    `teclado.rs`. Nada de UAE, WinUAE, FS-UAE (su código), Amiberry ni AROS.
  - El oráculo: `caja/pruebas68k/cia.c` (`cia.exe` en git, no va en la caja) mide con `Disable` y escribe lo que ve.
    Pide a `ciab.resource` los temporizadores del CIA-B (libres con el Kickstart 3.1); las alarmas de los dos CIA las
    tiene el sistema, así que usa la del CIA-B sin pedirla y al acabar la deja poco después del TOD. Se pasó en FS-UAE
    con el A1200 (`--machine a1200`, 68020) y con el A500 (Kickstart 3.1 r40.63 del A500 en `DASH_KICKSTART_A500`,
    compilado aparte con `-m68000`, fuera de git): el A500 es OCS y su 68000 va exacto al ciclo.
  - Las dudas, una a una (lo medido manda donde no coincide con vAmiga):
    - **Retraso de START y de la carga**: medido leyendo el contador cada 2 pulsos E tras arrancar, ocho veces en fases
      distintas. Con `START` empieza a bajar en el 3.º o el 4.º pulso según la fase; con `LOAD` y `START`, igual; con
      el byte alto en una vez, en el 4.º (A500; en el A1200 un pulso más). Se toma vAmiga: 2, 3 y 3 pulsos de espera
      (cabe en lo medido). Con `LOAD` en marcha, FS-UAE carga al momento y sigue bajando (vAmiga espera): manda la
      medida (en el A1200 baja uno menos). Tras desbordar en continuo espera un pulso (periodo `latch + 1`, como antes). Al parar, no baja más
      (vAmiga baja dos; la medida no lo distingue). La cascada (B cuenta desbordes del A) espera un desborde al
      arrancar.
    - **VSYNC y HSYNC**: `VERTB` al principio de la línea 0. El TOD del CIA-A cambia entre la línea 4 (ciclo `$D3`) y
      la 5 (ciclo `$0B`) en el A1200, y entre la 4 (`$C8`) y la 5 (`$25`) en el A500: ahora cuenta al empezar la línea 5
      (`LINEA_VSYNC`), también para su alarma en `siguiente_suceso`. El del CIA-B cambia entre el ciclo `$DE` (A500:
      `$CD`) de una línea y el `$0C` de la siguiente: se queda al empezar cada línea. vAmiga los pone en (5, 84) y en el
      ciclo `$66`, con las lecturas retrasadas.
    - **Alarma del TOD**: por flanco. Escribir el TOD igual a la alarma la hace saltar; escribir la alarma igual al
      TOD, no (A500 y A1200; vAmiga sí). Escribir el byte alto para el TOD hasta el bajo; el del medio no lo para (medido).
      Tras el reinicio el TOD está parado y a 0 (vAmiga; no se puede medir, el Kickstart ya lo puso en marcha).
    - **Registro `$B`**: se lee `$00` en los dos CIA (vAmiga, `$FF`).
    - **Espejos en `$BFxxxx`**: A500 como vAmiga: el bit 12 a 0 elige el CIA-A y el 13 el CIA-B, los dos a la vez si
      los dos están a 0; los bits 0-7 no cuentan; una escritura de 1 byte llega al CIA elegido sea par o impar; uno de
      2 bytes da el alto al B y el bajo al A; la mitad sin CIA se lee `$FF` (de 1 byte, lo que quedó en el bus: `$00`
      o `$21`; aquí `$FF`). Con el A1200, FS-UAE no elige ninguno con los dos bits a 0: aquí se sigue al A500 (OCS).
      Leer la mitad que no se toma también lee el registro (el ICR se borra).
    - **INTREQ desde los CIA**: por nivel (medido: `EXTER` sigue a 1 tras borrarlo sin leer el ICR); como estaba.
    - **`BZERO` tras el arranque**: 0, como vAmiga; no se puede medir desde un programa (en FS-UAE se lee 0 tras el
      arranque, pero el Kickstart ya ha hecho blits).
    - **Bit 14 de INTREQR**: se guarda y se lee (medido: `$4040`); como estaba, y como vAmiga.
    - De paso: el bit 7 de CRA no existe y se lee 0 (medido); el de CRB, sí. El pin CNT y las entradas de los puertos
      quedan como estaban (sin "Duda:"): CNT alto y quieto, entradas a 1.
  - El registro serie: en entrada, cada flanco de subida de CNT mete el nivel de SP y con 8 pasa a `SDR` y sube `SP`;
    en salida, cada desborde del temporizador A es medio bit y `SP` sube en el 16.º desborde contando el que carga el
    byte (FS-UAE: 132-135 pulsos E con latch 7, más cerca de eso que del 15.º de vAmiga). Cambiar de sentido lo
    vacía. PA0 y PA1 del CIA-B no van a SP y CNT (vAmiga sí; FS-UAE no: con ellos en salida no entra nada).
  - El teclado (`src/teclado.rs`): cada código girado e invertido, bit a bit (60 µs por bit, el flanco a los 40), el
    saludo es el CIA-A con el registro serie en salida al menos 85 µs (se cambia con `teclado_saludo_minimo`; vAmiga
    acepta 1 µs), sin saludo en 143 ms resincroniza (un 1 cada 143 ms) y después manda `$F9` y el código perdido; al
    encender espera un segundo a un saludo (como vAmiga) y si no resincroniza, y con el saludo manda `$FD` y `$FE`;
    pila de 10 y `$FA` si se llena. No hace `$78` (reinicio), `$FC` ni las teclas pulsadas al encender entre `$FD` y
    `$FE`. Solo se prueba en Rust: en FS-UAE no se pulsan teclas desde el programa.
  - Los puertos: `Chips::ovl` y `led` (CIA-A PA0 y PA1, por los pines: sin `DDRA` la ROM tapa el 0),
    `fuego(puerto, pulsado)` (PA6 y PA7), `disco_senales(cambio, protegido, pista0, listo)` (PA2-PA5) y
    `disco_lineas()` (los pines de PB del CIA-B, con `paso`, `hacia_dentro`, `cara_arriba`, `elegida(x)` y `motor`).
  - `Chips::tras_el_arranque`: los puertos como los deja el Kickstart (medido), los TOD en marcha y el teclado
    sincronizado. Lo usa `pegamento/src/chips.rs` en vez de `Chips::nuevo`, porque en la caja no hay Kickstart que
    ponga en marcha los TOD (`chips.exe` mira el del CIA-A).
  - Comprobado: `cargo test` (20 pruebas nuevas en `tests/cia.rs`: cada duda con lo medido, el registro serie en los
    dos sentidos, el teclado con saludo, sin él, con uno corto, al encender y con la pila llena, y los puertos; las de
    `tests/chips.rs` puestas al día con los tiempos nuevos), `cargo clippy --all-targets` sin avisos, compila sin `std`
    para `x86_64-unknown-none` y `aarch64-unknown-none-softfloat` (`-Zbuild-std=core`), y `make -C kernel caja-x86`
    (BIEN; `chips.exe` igual: TA tras 16 líneas, TOD +1 y +5, 0 fallos).
  - No comprobado: el teclado contra un Amiga o un emulador (solo en Rust); el retraso de los temporizadores al ciclo
    (FS-UAE da dos valores según la fase del reloj E; aquí no hay fase: cada acceso cae en un pulso entero); los tiempos del registro serie en salida, solo con un
    latch; un Amiga de verdad.


- Unión de B5 en `chips-blitter` (la sesión), sobre B1-B4. Conflictos: la cabecera de `lib.rs`, la prueba
  `direcciones_de_nadie` (B4 usaba `SPR0POS` como registro sin imitar; quedan los espejos nuevos de B5 con
  `SPR0POS`, hasta que lleguen los sprites), el `Makefile` de `pruebas68k` y aquí. Comprobado: `cargo test` (todas)
  y `cargo clippy --all-targets` sin avisos; `make -C kernel caja-x86` BIEN.

### 2026-11-28

- K7 hecho (papel de implementador; fuentes: el manual de ARMv8-A para las codificaciones de `b`, `blr`, LDR literal,
  STR/LDR con pre y post-índice, `dc cvau`/`ic ivau` y NZCV; el código de DashOS y el de Emu68: `M68k_Translator.c`,
  sobre todo `M68K_VerifyUnit`, `M68K_GetTranslationUnit` y dónde suelta las unidades; `support.c` para la limpieza de
  cachés desde EL0). Rama `chips-k7`. No toca Emu68 (ni parche nuevo).
  - El trampolín: uno por sitio, de 64 bytes, en los últimos 64 KB del código traducido (`JIT_LEN`; el tlsf del JIT
    se queda con el resto), así que a menos de 128 MB de cualquier sitio. El sitio pasa a `b trampolín` y el trampolín
    vuelve con `b sitio + 4`: x30 no se pisa fuera. Dentro, guarda x30 en la pila (`str x30, [sp, #-16]!`), salta por
    x30 a una rutina común (`ldr x30, literal; blr x30`: la común está en el texto de la caja, lejos) y al volver
    repone x30. La común (`caja_trampolin_comun`, asm en `caja/trampolin_a64.c`) arma un marco como el de K5 (x0-x30,
    SP, NZCV), llama a `caja_trampolin_c` y lo repone todo, NZCV incluido, con lo que cambió del acceso (el registro
    destino, la base con pre o post-índice, x30 si era el destino). Diseño en la cabecera de `caja/trampolin_a64.h`.
  - Los registros de la FPU y SIMD no se guardan: `trampolin_a64.c` se compila con `-mgeneral-regs-only`, los chips
    son Rust softfloat y `motor_ciclos` solo lee v20. El Makefile de la caja falla si `trampolin_a64.o` llama a
    `memset`/`memcpy` (el de la caja es C normal y puede usar SIMD). Por eso `decodifica` (`fallo_a64.h`) ya no llena
    `struct acceso` con una estructura literal: con musl salía un `memset` que pisaba q0 (lo vio la prueba nueva).
  - La hora: `motor_ciclos()` dentro del trampolín, como en K6 (v20 sigue como estaba). Lo de "cuántas instrucciones
    van en el bloque hasta ese acceso" de S18 queda para cuando el traductor cuente ciclos.
  - Qué se reescribe: todos los sitios que fallan en los chips, con dirección fija o no (en el código traducido toda
    dirección va por registro, no se distingue), con el camino doble: si la dirección no cae entera en una zona de los
    chips, el trampolín vuelve a +20, donde está la instrucción original con los registros como estaban, y hace el
    acceso normal (si cruza a algo sin proyectar, falla ahí y K6 lo trata como siempre). Un sitio que va 1.024 veces
    seguidas a otra cosa vuelve a su instrucción (deja de pagar el rodeo); si vuelve a los chips, falla y se reescribe
    otra vez. No se reescriben las exclusivas (LDXR/STXR: el monitor exclusivo no sobrevive al rodeo; siguen por el
    fallo) ni las de base SP (el trampolín usa la pila).
  - Las unidades que se sueltan: Emu68 las suelta en muchos sitios (`M68K_VerifyUnit` con su CRC del código 68k, sin
    sitio en `M68K_GetTranslationUnit`, CINV/CPUSH en `M68k_LINEF.c`, `M68k_LINE4.c`, `motor_olvidar`). En vez de
    tocarlos todos, un trampolín es de un sitio solo mientras ese sitio salta a él: "deshacer" mira, para cada uno, si
    la palabra del sitio es exactamente `b <ese trampolín>`; si lo es, pone la instrucción original y limpia la caché;
    si no (la memoria ya es de otra unidad), no la toca. Emu68 nunca emite un salto a la zona de los trampolines y los
    datos de control del tlsf no pueden valer `0x14xxxxxx` (punteros por debajo de 4 MB y tamaños), así que no hay
    confusión posible. Los trampolines se reparten seguidos; cuando se acaban los 1.024, se deshace todo y se empieza
    de nuevo (las unidades vivas vuelven a fallar una vez por sitio). Un trampolín no se reutiliza mientras alguien lo
    ejecuta: solo se reparten en el manejador de fallos, y dentro de un trampolín no corre código 68k. El CRC de
    `M68K_VerifyUnit` es del código 68k, no del ARM: reescribir no invalida la unidad (el riesgo de la sección 9 de
    S18 no se da).
  - Se deshace todo en `motor_olvidar` (antes de soltar las unidades; también desde una llamada nativa, donde la unidad
    fijada sigue viva y su sitio vuelve a la instrucción original, que es correcto) y en `motor_chips(0)`: con los
    chips apagados no queda nada reescrito. `motor_chips(1)` pone las cuentas a 0.
  - Escritura del código: por `JIT_RW`, y `dc cvau` + `dsb ish` + `ic ivau` (en `JIT_RX`) + `dsb ish` + `isb`, como
    Emu68; primero el trampolín entero y después la palabra del sitio. Las instrucciones, siempre en little-endian; los
    dos literales (la común y la descripción), en el orden de la caja.
  - Prueba nueva en el PC: `caja/pruebas_fallo/prueba_trampolin.c` (la lanza el mismo Makefile, y con él `make -C
    kernel prueba`). Un arnés pone x1-x8, x30, NZCV y q0-q31 al azar y ejecuta una instrucción en su sitio: primero la
    original, después reescrita por `trampolin_poner`. 52 formas (las de K6 sin las exclusivas, y cinco con x30), 20
    vueltas, con la base en los chips (la de verdad sobre memoria en `$BF0000`, el trampolín sobre la sombra) y en la
    RAM (las dos sobre la misma memoria, por el camino normal); registros, NZCV, memoria y q0-q31 tienen que acabar
    iguales. Además: deshacer devuelve el sitio, 1.024 vueltas a la RAM también, y no se reescriben una exclusiva ni
    una de base SP. En big-endian y en little-endian. Con fallos metidos a propósito: sin reponer NZCV, 1.972 errores;
    con x30 cambiado, 1.040.
  - La medida: `caja/pruebas68k/vposr.s` (`vposr.bin`, en `$138000`) lee VPOSR mil veces por cada carácter de sus
    argumentos. La caja (ARM) lo lanza tres veces con los chips encendidos: sin argumentos (lo que cuesta lanzarlo, que
    se resta), 10.000 lecturas sin reescribir (`chips_reescribe` = 0) y 100.000 reescribiendo. Comprueba las cuentas:
    10.000 fallos y 0 trampolines; luego tantos fallos como sitios reescritos (16: Emu68 desenrolla el bucle) y el
    resto por el trampolín, y 0 por el camino normal. En QEMU (TCG, en este PC; solo para comparar):

    | caja | por el fallo | reescrita | chips.exe |
    |---|---|---|---|
    | big-endian | 22.662 ns | 299 ns | 24 ms (K6: 0,4-0,6 s) |
    | little-endian | 31.365 ns | 353 ns | 30 ms (K6: 0,6-2,2 s) |

    Unas 75-90 veces menos por acceso. Lanzar el programa, de 0,8 a 1,5 ms. En la primera vuelta en little-endian
    (la que falló lejos), 24.895 y 309 ns. Los tiempos de verdad, en la Pi.
  - Comprobado: `make -C caja/pruebas_fallo` (K6 y K7, BE y LE, 0 fallos); `make -C kernel prueba` (BIEN);
    `make -C kernel arranque-virt` con la caja big-endian (BIEN a la primera, con la línea nueva de K7); con
    `CAJA_ORDEN=le`, BIEN a la segunda (la primera, con las líneas de los chips bien, falló lejos de la caja: el
    explorador no ordenó "por Tamano" a tiempo; sin mirar, apuntado por si se repite); `make -C kernel caja-x86` (BIEN). Con objdump: ni `trampolin_a64.o` ni
    `motor_ciclos` usan registros de la FPU o SIMD.
    Nota: la vuelta en big-endian aceptaba hasta 16 sitios reescritos en `vposr`; después se aflojó a 64 (salen 16, el
    desenrollado de Emu68) y con eso corrió la de little-endian.
  - No comprobado: la Pi de verdad (ni los tiempos ni la coherencia de cachés en una A72 real); un sitio que alterna
    chips y RAM en un programa de verdad (solo la prueba del PC); que se llenen los 1.024 trampolines (no pasa en las
    pruebas); el camino de una unidad soltada por Emu68 con su sitio reescrito y la memoria reutilizada (el argumento
    de arriba, sin prueba propia).
  - Toca `caja/caja.c` (la medida K7 tras `chips.exe`, solo en ARM, y las declaraciones de las cuentas y de
    `prog_vposr`), `caja/programas.S` (`vposr.bin`) y `caja/Makefile` (`trampolin_a64.o` con `-mgeneral-regs-only` y
    su comprobación, y `vposr.bin` en `PROGRAMAS_DEPS`). Regla 9: avisar a `dashos-aarch64`. También
    `caja/fallo_a64.h` (sin `memset`), `caja/motor.h` (comentario), `caja/pruebas68k/Makefile`, `caja/pruebas_fallo/` y
    `kernel/pruebas/arranque_virt.txt` (la línea de K7, en un bloque `#[arm`).
  - Para K8: el contador hacia atrás vuelve a los chips desde el bucle de Emu68, no desde aquí; lo que haga falta de la
    hora exacta del acceso (las instrucciones del bloque hasta el sitio) puede ir como un dato más en `struct
    trampolin` cuando el traductor lo sepa.

- Unión de K7 en `chips-blitter` (la sesión), con `main` ya traído (PR #16). Solo chocaron el `Makefile` de
  `pruebas68k` y aquí. Y, pedido por `amiga-en-linux` (la caja como programa de Linux): el decodificador pasa a
  `caja/fallo_a64_decodifica.h` (`marco_fallo`, `struct acceso`, `decodifica`), sin nada de los chips ni del sistema;
  `fallo_a64.h` lo incluye. Comprobado: `make -C caja/pruebas_fallo` (83 y 52 instrucciones, 0 fallos, en los dos
  órdenes), `make -C kernel prueba` BIEN y `make -C kernel caja-x86` BIEN. No repetido tras la unión: `arranque-virt`.

### 2026-11-28

- B6 hecho (papel de implementador; rama `chips-sprites`, sale de `chips-blitter`): los sprites y los choques de OCS.
  - Fuentes: el Hardware Reference Manual (capítulos 4 y 7), de memoria, y vAmiga (`Core/Components/Agnus`:
    `Agnus.cpp`, `AgnusRegs.cpp`, `AgnusDma.cpp`, `Sequencer/SequencerDas.cpp` y `SequencerBpl.cpp`;
    `Core/Components/Denise`: `Denise.cpp`, `Denise.h`, `DeniseRegs.cpp`; cabeceras MPL-2.0 revisadas): los ciclos
    de cada sprite (`$15 + 4n` y el siguiente), qué lee Agnus según `VSTART`/`VSTOP`, la lectura del control en la
    línea 25, el ciclo que se comen los planos (OCS: desde el anterior al primero suyo), el retraso con que Denise ve
    cada registro, el primer píxel en `HSTART + 1`, el recorte desde el primer `BPL1DAT`, el orden de prioridad y los
    choques. Reescrito en Rust, con el aviso MPL y el origen en la cabecera de `sprites.rs`. Nada de UAE, WinUAE,
    FS-UAE (su código), Amiberry ni AROS.
  - Cómo es: los ciclos de sprites van en el bucle de ciclos de `denise.rs` (sin imagen y sin planos, solo los de
    `$15` a `$33`). Lo que llega a Denise (del DMA, del 68k o del Copper) se apunta con la posición en que lo ve (hasta
    128 por línea) y se aplica al traducir la línea; los sprites se mezclan en `traducir` con la prioridad de
    `BPLCON2` (con un campo, `PF2P`; con dos, el del campo que se ve) y allí mismo se calculan los choques. Leer
    `CLXDAT` y escribir `CLXCON` traducen antes lo que ya se ve. `lib.rs`: el módulo, el campo `sprites`, `SPREN` en
    `dma`, `CLXDAT` en las lecturas y `escribir_sprites` en las escrituras. Sin DMA de sprites antes de la línea 25
    (del manual; vAmiga leería en la línea 0 tras una lista acabada).
  - Oráculo: `caja/pruebas68k/sprites.c` (`sprites.exe` en git) pone, con `Disable`, 22 escenas de
    `sprites_escenas.h`: seis quietas cuatro segundos para la captura (baja con 3 planos y `BPLCON2` 0 abajo; `PF2P`
    1 y 3; campos dobles con `PF1P`/`PF2P` y `PF2PRI`; alta con 4 planos; `DDFSTRT = $28`, que se come los sprites 5,
    6 y 7; HAM6) con los ocho sprites, uno reutilizado tres veces (una en la línea siguiente al `VSTOP`), dos unidos,
    `SH0`, sprites que cruzan los cuatro bordes, el Copper moviendo el sprite 1 a mitad de línea (sale dos veces) y el
    sprite 5 a mano (armado por el Copper en la línea `$B0`, desarmado en la `$C0`); y 16 de solo choques (bandas de
    planos con `CLXCON` que miran cada campo, con uno y dos campos; choques entre grupos con y sin `ENSP`; el sprite 6
    solo fuera de la ventana; sin sprites). En cada escena lee `CLXDAT` de un cuadro entero y lo escribe por la
    consola. Capturas con `captura.sh DIR sprites 55` (ahora con el programa y el número de capturas como
    argumentos, la salida en `DIR/salida.txt` y `uae_collision_level=full`) y `huellas.py DIR sprites` (ahora salta
    las capturas de solo borde); en git, `tests/denise_oraculo/sprites_huellas.txt` (26 KB) y
    `sprites_clxdat.txt`. `tests/sprites_oraculo.rs`: **las seis imágenes iguales, píxel a píxel**, y **`CLXDAT`
    igual en las 22 escenas**, con una excepción a la vista: con `CLXCON` sin ningún `ENBP`, FS-UAE da siempre los
    bits 1-8 (también sin ningún sprite, escena 20), y en esas 17 escenas la prueba no compara esos bits.
  - Lo que se vio: el FS-UAE de serie no da nunca el bit 0 (campo con campo): hace falta `uae_collision_level=full`.
    Con un campo, un sprite sobre un píxel que choca con el campo 1 y no con el 2 no da el bit del 1; con campos
    dobles, sí (escenas 7 y 8; como vAmiga). Los sprites que cruzan el borde se cortan justo en la ventana.
  - Comprobado: `cargo test` (20 pruebas nuevas en `tests/sprites.rs`: un sprite y lo que lee Agnus, `SH0`, los
    colores de cada pareja y los ocho en una línea, reutilizar el canal, unidos, el menor delante, prioridad con un
    campo y con dos, HAM y EHB debajo, solo dentro de la ventana, sin planos no se ven, sin `SPREN`, `DDFSTRT`
    temprano con y sin planos en la línea, el modo a mano por el 68k, el Copper moviendo un sprite, choques entre
    sprites y con los campos, `CLXDAT` al encender; y los dos del oráculo; `direcciones_de_nadie` prueba ahora
    `DSKPTH`), `cargo clippy --all-targets` sin avisos, que compila sin `std` para `x86_64-unknown-none` y
    `aarch64-unknown-none-softfloat` (`-Zbuild-std=core`), y `make -C kernel caja-x86` (BIEN).
  - No comprobado: el oráculo es un A1200 (Lisa y Alice), no OCS: no se probó lo que cambia entre los dos (el segundo
    ciclo del sprite 6 con `DDFSTRT = $30`, el del 4 con `$28`). Los bits 1-8 de `CLXDAT` con `CLXCON` sin `ENBP`
    quedan sin decidir (FS-UAE frente al manual y vAmiga). Los bits altos de `VSTART`/`VSTOP` sí salen en el oráculo
    (el sprite 7 de la línea `$118` a la `$136`). No se probaron en el oráculo: sprites con entrelazado, el 68k
    escribiendo los registros de sprites, `CLXDAT` leído a mitad de cuadro, ni las escrituras que vAmiga
    pierde. Sin imagen no hay choques. La caja aún no da chip RAM ni recibe la imagen.
  - Dudas, en la cabecera de `sprites.rs`: la regla de OCS de los ciclos perdidos; la rareza del campo 1 con un
    campo; los bits 1-8 con `CLXCON` sin `ENBP`; sin imagen no hay choques; los unidos chocan con sus propios bits;
    Agnus ve `POS`/`CTL` enseguida; los registros de desplazamiento se vacían en cada línea; `PF1P`/`PF2P` mayor que
    4; más de 128 cambios de sprites en una línea.


- Unión de B6 en `chips-blitter` (la sesión), sobre B1-B5 y K7. Conflictos: la cabecera de `lib.rs`, los módulos,
  la prueba `direcciones_de_nadie` (el registro sin imitar pasa a ser `DSKPTH`, con los espejos de B5), el `Makefile`
  de `pruebas68k` y aquí. Comprobado: `cargo test` (todas, con los oráculos de la imagen y de `CLXDAT`), `cargo
  clippy --all-targets` sin avisos y `make -C kernel caja-x86` BIEN.

- K8 hecho (papel de implementador; rama `chips-k8`, sale de `chips-blitter` d2383bb9; fuentes: el Hardware Reference
  Manual, capítulo 7, para el mapa de niveles; Emu68 para `MainLoop` y el traductor; `relevo.h` de RelevoJIT).
  - Los chips: `Chips::plazo(hora)` pone todo al día y da `Plazo { ipl, siguiente }` (el nivel de `ipl()` y la hora de
    `siguiente_suceso()`). El pegamento: `caja_chips_plazo(hora)` (`chips.rs`), con la hora del motor; apagados,
    `{ UINT64_MAX, 0 }`. En `motor.h`: `struct caja_plazo`, `caja_chips_plazo`, `motor_ipl_chips()` y
    `motor_plazos_chips()` (cuántas veces llegó al plazo, para las pruebas), con lo que hará la fase 2 con el nivel.
  - Emu68 (ARM): parche nuevo `patches/emu68/0017-plazo-de-los-chips.patch`. Un byte libre de `INTF`, `INTF.CHIPS`:
    con él a 1, `INT64` no es 0, y `MainLoop`, que ya mira `INT64` entre bloques, compara el contador de instrucciones
    (v20) con `dashos_plazo` y, al llegar, guarda el contexto, llama a `dashos_plazo_llegado` (`motor_emu68.c`: pone
    los chips al día, guarda el nivel y arma el plazo siguiente, en instrucciones: la hora / 8 por arriba) y lo vuelve
    a cargar. Las dos, débiles en el parche (jit-host no las define). Con `INTF.CHIPS` a 1, los bucles internos de una
    unidad (que Emu68 repite mientras `INT64` sea 0) vuelven a `MainLoop` en cada vuelta: un bucle que no toca los
    chips no se salta el plazo. Apagados, `INTF.CHIPS` a 0 y nada cambia: ni una instrucción más. `motor_arrancar`
    pone `INT64` a 0 y vuelve a poner `INTF.CHIPS` si están encendidos. Tras cada escritura en los chips (por el fallo
    y por el trampolín), `chips_rearmar` (con `target("general-regs-only")`: corre con la FPU y SIMD del JIT vivas;
    comprobado con objdump que ni ella ni `caja_chips_plazo` las tocan).
  - Lo que se vio en `arranque-virt`: la primera versión del gancho mataba la caja (salto a 0) en el bucle de
    `ipl.bin`. `MainLoop` reutiliza x12 (`ARMCode`) si la PC no cambió, y Rust (los chips) no respeta x12 como el C de
    la caja (`-ffixed-x12`). Tras el gancho, `LastPC` pasa a "ninguna" y la unidad se vuelve a buscar.
  - RelevoJIT (x86): sin tocar RelevoJIT. Con los chips encendidos, `correr()` da a cada `relevo_run` de presupuesto
    las instrucciones hasta el plazo (los ciclos que faltan / 16: la corrida acaba antes y se da otra; solo una tanda de
    instrucciones de más de 16 ciclos de media llega tarde). Al volver, si llegó, pone los chips al día y arma el
    siguiente. Tras una escritura en los chips, también; si el plazo se adelanta, `relevo_request_stop` y `correr()`
    vuelve a calcular. Tras una corrida anidada (`motor_anidado`), otra parada, para que la de fuera recalcule.
    Apagados, el presupuesto de siempre.
  - El nivel no se entrega: `relevo_set_ipl` sigue siendo solo de la caja (6 y 7) y en Emu68 `MainLoop` no lo suma.
  - Prueba nueva en la caja: `caja/pruebas68k/ipl.s` (`ipl.bin`, en `$138000`, como `vposr.bin`) borra `INTREQ`,
    pone `INTENA` a `$C020` y da 50.000 vueltas sin tocar los chips; con argumentos, acaba quitando `INTEN`. La caja lo
    lanza dos veces con los chips encendidos tras `chips.exe` (en ARM y en x86): sin argumentos, el nivel preparado
    tiene que ser 3 tras 3 plazos o más; con uno, 0 (lo recalcula la escritura); apagados, 0. Línea nueva en
    `arranque_virt.txt` y `caja_x86.txt`. No es para el oráculo (en un Amiga, con `INTEN`, `VERTB` llegaría al 68k).
  - Pruebas en Rust: `caja/chips/tests/plazo.rs` (10): el nivel de las 16.384 combinaciones de `INTREQ` con tres
    `INTENA` y sin `INTEN`, el mapa bit a bit, el plazo sin nada (fin de cuadro), un motor de mentira (8 ciclos por
    instrucción, bloques de 1 a 256) que solo vuelve en el plazo y ve el nivel 3 en el primer bloque tras cada fin de
    cuadro, `VERTB` sin habilitar, el temporizador A del CIA-A (nivel 2) y el B del CIA-B (nivel 6), escribir `INTENA`
    o `INTREQ` cambia el nivel enseguida, una escritura adelanta el plazo, una hora anterior no cambia nada. Y en
    `pruebas_fallo/prueba_trampolin.c`: el plazo se rearma tras cada escritura en los chips por el trampolín y solo
    entonces (380 en 20 vueltas; con el fallo metido a propósito, 660).
  - La copia de Emu68: `third_party/Emu68` de este worktree era un enlace al clon de `.worktrees/chips`, que comparten
    otros worktrees; para no cambiarles nada se sustituyó por una copia (es la base más 0001-0016, comprobado con
    `git archive` y los parches) y se le aplicó el 0017. Quien construya con un clon propio tiene que aplicar el 0017.
  - Comprobado: `cargo test` en `caja/chips` (todas, 10 nuevas) y `cargo clippy --all-targets` sin avisos; el
    pegamento compila (no tiene pruebas; su clippy, con stable para `aarch64-unknown-none`, no da nada en `chips.rs`,
    sí avisos y errores de antes en `lib.rs`, `compositor.rs` y `faltan.rs`; el nightly no tiene clippy);
    `make -C caja/pruebas_fallo` (K6 y K7, BE y LE, 0 fallos, con la cuenta nueva); `make -C kernel prueba` (BIEN);
    `make -C kernel caja-x86` (BIEN: 4 plazos, nivel 3; quitando `INTEN`, 0); `make -C kernel arranque-virt` con la
    caja big-endian (BIEN, tras el arreglo de x12: 5 plazos, nivel 3; la línea de K7 también); con `CAJA_ORDEN=le`,
    dos vueltas con las líneas de la caja bien (5 plazos, nivel 3, y K7) y un fallo lejos de ella en cada una: en la
    primera, el segundo arranque tras reiniciar; en la segunda, la comprobación del sonido (el tono de 600 Hz sin
    nivel y chasquidos). No se repitió más. Con objdump: `chips_rearmar` y `caja_chips_plazo` sin registros de la FPU
    ni SIMD.
  - No comprobado: la Pi de verdad; el coste con los chips encendidos de que los bucles internos de Emu68 vuelvan a
    `MainLoop` en cada vuelta (sin medir); que el plazo llegue a tiempo en x86 con instrucciones largas; un programa
    que escriba en los chips desde una corrida anidada (el camino de `motor_anidado` con los chips encendidos).
  - Toca `caja/caja.c`, `caja/programas.S` y `caja/Makefile` (regla 9: avisar a `dashos-aarch64`).
  - Para la fase 2: entregar el nivel (en Emu68, otro cambio en `MainLoop`: sin PiStorm no mira `INTF.IPL`; en
    RelevoJIT, `relevo_set_ipl` con el más alto entre el de los chips y el de la caja); que la hora corra con el 68k en
    `STOP` (hoy no corre: ni Emu68 ni RelevoJIT avanzan el contador); bajar el tope del bloque en la máquina entera; y
    la hora exacta del acceso dentro del bloque (K7, "Para K8").


- Revisión de K8 (la sesión): el diff, el parche 0017 (el byte `CHIPS` cabe en los 8 de `INT64`; con él a 0 no
  cambia nada) y el trampolín (`chips_rearmar` sin FPU ni SIMD; el pegamento es softfloat). Repetidas todas en
  `chips-k8`: `cargo test` en `caja/chips`, `make -C caja/pruebas_fallo` (0 fallos), `make -C kernel prueba` BIEN,
  `make -C kernel caja-x86` BIEN, `arranque-virt` con `CAJA_ORDEN=le` BIEN entero (también el sonido y el
  reinicio, que fallaron antes), y en big-endian todas las líneas de la caja bien (chips, K7 y K8: 5 plazos, nivel 3)
  y un solo `FALTA`, el del selector de guardar, intermitente y conocido, lejos de los chips. **La fase 1 queda
  cerrada.** `chips-blitter` avanza hasta `chips-k8`.

- M1 hecho (papel de implementador; sesión `dashos-2f`, rama `chips-fase2`). Fuentes: el Hardware Reference Manual,
  de memoria; de vAmiga (MPL-2.0, cabeceras revisadas), el mapa de un A500 (`Memory.cpp`, `updateCpuMemSrcTable`, el
  reloj ausente y la autoconfiguración sin placas), la unidad de disco (`FloppyDrive.cpp`), `POTGOR` (`PaulaRegs.cpp`)
  y qué hace `RESET` (`CPU.cpp`: reinicia todo menos la CPU); `relevo.h` de RelevoJIT. Nada de UAE, WinUAE, FS-UAE (su
  código), Amiberry ni AROS. Las ROM solo se ejecutan: no se miró dentro.
  - Cómo se usa: `caja-amiga [-v] --maquina <rom> [--chip 512|1024] [--slow 0|512] [--segundos N] [--interprete]`
    (de serie, 10 s de hora del Amiga con el JIT). Con `CAJA_AMIGA_TRAZA=maquina`, la traza por la salida de errores
    y un resumen al final (interrupciones por nivel, accesos a nada por dirección, colores, `BPLCON0`, `DMACONR`, DF0).
  - `caja/maquina.c` y `maquina.h` (nuevos): una CPU propia de RelevoJIT (68000, 24 bits; JIT o intérprete), sin
    `motor_relevo.c` ni `caja.c`. Toda la memoria del Amiga en un bloque de 16 MB por encima de 4 GB (`cfg.memory`, sin
    `RELEVO_OPT_BASE_ZERO`: Linux no deja proyectar los primeros 64 KB). La chip RAM y la slow RAM son páginas
    `RELEVO_PAGE_RAM`, la ROM y su espejo `RELEVO_PAGE_ROM`, y todo lo demás `RELEVO_PAGE_HOST` (en el A500 no hay
    error de bus). `OVL`: los primeros 512 KB pasan a páginas del anfitrión que leen la ROM; tras cada acceso a los
    chips se mira `OVL` y se cambia el mapa (con `relevo_map` y `relevo_invalidate` desde la función del anfitrión).
    Encendido con `relevo_reset` (SSP y PC de la ROM vista en 0, supervisor, SR `$2700`). `RESET` es
    `relevo_host.reset`. El IPL de los chips, con `relevo_set_ipl` tras cada acceso y en cada plazo: RelevoJIT toma la
    interrupción con su autovector. `STOP` (`RELEVO_STOPPED`): la hora salta al plazo siguiente. La hora de la máquina
    es `relevo_cycles` más lo saltado. RelevoJIT no se ha tocado: tenía todo lo que hacía falta.
  - `caja/pegamento/src/maquina.rs` (nuevo): los chips de la máquina, aparte de los de la caja nativa (`chips.rs`):
    `Chips::nuevo` con DF0, y la chip RAM de verdad como `MemoriaChip` (un `unsafe` para hacer el trozo de memoria, con
    su porqué). `caja_maquina_encender`, `_reiniciar` (unos chips nuevos con su hora 0 ahí; DF0 pasa tal cual),
    `_leer`, `_escribir`, `_plazo` y `_estado`.
  - `caja/chips`: `src/disquetera.rs` (nuevo), DF0 sin disco: con `/SEL0` abajo da `/CHNG`, `/WPRO` y `/TK0` (en el
    cilindro 0) abajo y `/RDY` arriba; el paso con el flanco de subida de `/STEP`, cilindros 0 a 83; el motor se toma
    al bajar `/SEL0`; la identificación de la interna, `$00000000`. DF1-DF3 no existen (sus líneas se leen a 1).
    `Chips::poner_df0`, `df0`, `quitar_df0` (sin ella, nada cambia: la caja nativa no la usa) y `plazo_con`. Y
    `POTGO`/`POTGOR` (un pin en entrada se lee a 1: ningún botón pulsado; antes `POTGOR` daba 0, el botón derecho
    pulsado) y `JOY0DAT`/`JOY1DAT` a 0 (sin ratón). Pruebas: `tests/disquetera.rs` (10) y `tests/potgo.rs` (3).
  - Lo que no existe, como un A500 sin ampliaciones (del manual y del mapa de vAmiga): la chip RAM repetida hasta
    `$1FFFFF`; los CIA también en `$A00000`-`$BEFFFF`; los registros de los chips en `$C00000`-`$D7FFFF` (si no hay
    slow RAM), `$D80000`-`$DBFFFF` y `$DE0000`-`$DFFFFF` (registro = dirección & `$1FE`); el reloj (`$DC0000`), que el
    A500 no tiene: `$40` en las impares (lo que vAmiga dice leer en su A500) y 0 en las pares; la ROM otra vez en
    `$E00000`; la autoconfiguración sin placas, `$FF`; lo demás lee 0 y no escribe.
  - Decisiones que no salen del manual: "nada" lee 0 (vAmiga deja elegir; su valor de serie es el último del bus); con
    `OVL`, lo escrito en los primeros 512 KB se pierde (como vAmiga); `RESET` reinicia todos los chips y los CIA
    (también el teclado, sin sincronizar) y no la CPU ni DF0; DF0 empieza en el cilindro 0, su motor arranca y para en
    el acto y los pasos no tienen tiempo mínimo; en `POTGOR` el pin se carga al momento; las excepciones de la traza
    se ven haciendo del anfitrión la primera página de la chip RAM (solo con la traza): una lectura de un vector del 2
    al 63 cuenta si el marco ya está en la pila (SR con la misma máscara y el PC que toca); sin esa comprobación, el
    Kickstart da falsos positivos al recorrer la tabla de vectores. Las interrupciones solo se cuentan (y sale la
    primera de cada nivel), y cada acceso a nada sale las tres primeras veces de su dirección (por páginas de 64 KB
    fuera de los chips: el Kickstart recorre `$F00000`-`$F7FFFF` entero).
  - La prueba: `caja/pruebas_linux/maquina.sh` (la llama `prueba.sh` con la caja de x86). Una ROM de prueba propia
    (`maquina.s`, `maquina.bin` en git, 392 bytes, rellena hasta 256 KB al probar), con el JIT y con el intérprete:
    la ROM en `$F80000`, `$FC0000`, `$E00000` y, con `OVL`, en 0; `OVL` a 0 y la chip RAM repetida en `$080000`; 50
    `VERTB` (nivel 3) esperando en `STOP` en 1,0016 s de hora del Amiga; el temporizador A del CIA-A (nivel 2); lo
    que no hay; `RESET` vuelve a poner `OVL` y deja `INTENA` a 0. Y, si está, el Kickstart 3.1 de A500 del usuario
    (`$CAJA_KICKSTART_A500` o el zip de siempre, descomprimido a un temporal): 20 s sin caer y DF0 sondeada desde los
    5 s. Sin él, "SALTA".
  - Hasta dónde llega el Kickstart 3.1 (r40.63, A500), en la traza (las horas, con el intérprete, que cuenta los
    ciclos; con el JIT, lo mismo de 0,03 a 0,4 s más tarde): `OVL` a 0 y COLOR00 `$111` a los 0,66 s (antes, unos 4,6 millones de ciclos sin tocar los chips, con la
    ROM en 0); la CPU (instrucción ilegal y línea F a los 0,659 s, que es mirar qué CPU y FPU hay); recorre
    `$F00000`-`$F7FFFF` (lee 0) y la autoconfiguración (`$FF`: sin placas); el reloj (lee y escribe en `$DC0000`); la
    primera interrupción de nivel 3 (`VERTB`) a los 2,21 s y la de nivel 2 a los 2,89 s; DF0: motor en marcha y
    parado a los 2,2 s, y a los 3,1 s el cabezal va al cilindro 0 y vuelve al 3; COLOR00 `$414` a los 4,95 s; y desde
    los 5,7 s, un paso de DF0 cada 2,52 s (cilindro 2, 3, 2...): trackdisk mirando si hay disco. Es la espera del
    disco. 30 s de hora del Amiga en 0,6 s con el JIT; sin caer, sin errores de bus ni de dirección, con unas 390
    violaciones de privilegio en `$F80BC0` (las de `Supervisor()` en un 68000). Con `--slow 512` el Kickstart usa la
    slow RAM (SSP en `$C02578`) y con `--chip 1024` la chip RAM de 1 MB (SSP en `$100000`); los dos llegan a la
    espera. Lo que toca de los chips que no se imita: los registros de ECS y AGA (`BPLCON3`, `BEAMCON0`, `DIWHIGH`,
    `FMODE`, `VTOTAL`, `VBSTOP`, `BPLCON4`...), `DENISEID` (se lee 0: OCS), `SERPER`, `DSKLEN` (`$4000`, el DMA del
    disco apagado) y `BLTDDAT`. El Kickstart 1.3 (256 KB) llega a su pantalla blanca de "inserta un disco" (COLOR00
    `$FFF` desde los 1,9 s) y sondea DF0 igual.
  - Lo que queda para M2: si la imagen es la del oráculo. Al final de cada cuadro la 3.1 deja COLOR00-03 `$414 $EA8
    $A76 $000` y `BPLCON0` sin planos (`$8303`, `$B302`), que es lo último que escribe su lista del Copper, no lo que se
    ve. La CPU pasa poco tiempo en `STOP` (0,6 s de 20): sin mirar dentro de la ROM no se sabe en qué espera.
  - Comprobado: `cargo test` en `caja/chips` (183 bien, 13 nuevas) y `cargo clippy --all-targets` sin avisos;
    `caja/pruebas_linux/prueba.sh` (56 BIEN, 0 fallos, con las 10 de `maquina.sh`); que la caja de Linux de ARM
    (`make -C caja linux`) compila y dice que `--maquina` es solo de x86; la 3.1 con las cuatro memorias y la 1.3;
    `make -C kernel prueba` (BIEN), `make -C kernel arranque-virt` (BIEN entero, sin ningún `FALTA`) y después
    `make -C kernel caja-x86` (BIEN).
  - No comprobado: la imagen (M2); los tiempos contra FS-UAE (la hora con el JIT es una estimación, y no hay robo de
    ciclos del DMA ni espera por la chip RAM); los niveles 1, 4, 5 y 6 con la ROM de prueba (la 1.3 usa el 1); el
    `RESET` con el Kickstart (la 3.1 no lo ejecuta al encender en frío; solo lo prueba la ROM propia); con 1 MB de
    chip RAM, el DMA solo llega a los primeros 512 KB (Agnus de OCS, `MASCARA_CHIP` de los chips); lo que el Blitter
    o el Copper escriben en la chip RAM no avisa al JIT (`relevo_invalidate`): si alguna vez es código (el DMA del
    disco), habrá que hacerlo; Ctrl-C en la máquina entera no se atiende (se acaba con `--segundos`).
  - Toca ficheros de otras sesiones. De `amiga-en-linux`: `caja/caja_linux.c` (al principio de `caja_linux_main`,
    tras `-v`, una línea que manda `--maquina` a `maquina()`, que pone el montón de Rust y llama a `maquina_main`;
    y la versión débil de `maquina_main` para la caja de ARM; nada cerca de `ejecuta_hunk`), `caja/pruebas_linux/
    prueba.sh` (una línea que llama a `maquina.sh`) y `caja/pruebas_linux/Makefile` (la regla de `maquina.bin`). De
    `dashos-ec` (regla 9): `caja/Makefile` (`maquina.o` en la caja de Linux x86). También `caja/pegamento/src/lib.rs`
    (`mod maquina;`). No se tocó `programas_linux.S`, `plataforma_linux.c`, `motor_relevo.c`, `motor.h` ni RelevoJIT.

Revisión de M1 (la sesión, 2026-11-28). Repetidas en `chips-fase2` (b10bbc67): `cargo test` de `caja/chips`, bien;
`caja/pruebas_linux/prueba.sh`, 0 fallos, con el Kickstart 3.1 de A500 que llega a la espera del disco;
`make -C kernel prueba`, `arranque-virt` (sin ningún FALTA) y `caja-x86`, bien. Avisadas `amiga-en-linux` (caja_linux.c,
pruebas_linux) y `dashos-ec` (caja/Makefile). Sigue M2.

- M2 hecho (papel de implementador; sesión `dashos-2f`, rama `chips-fase2`). **Las pantallas coinciden píxel a píxel
  con FS-UAE**: la del Kickstart 3.1 de A500 (la quieta y los siete cuadros distintos de su animación que sacó
  FS-UAE) y la del 1.3 (las dos que sacó). Fuentes: el Hardware Reference Manual (capítulo 3) y vAmiga (MPL-2.0,
  cabeceras revisadas): `Agnus/Sequencer/SequencerBpl.cpp`, `Sequencer.cpp` y `SequencerRegs.cpp` (el biestable vertical
  y la máquina de DDF de OCS) y `Denise/DeniseRegs.cpp` (`DENISEID`). Nada de UAE, WinUAE, FS-UAE (su código),
  Amiberry ni AROS. Las ROM solo se ejecutan; lo que se miró de ellas es lo que escriben en la chip RAM y en los
  chips (sus listas del Copper y los registros), con la traza y el volcado.
  - Lo nuevo de la máquina: `--captura N fichero.png` y `--capturas N1,N2,... prefijo` (la imagen de Denise del cuadro
    N, 1 el primero acabado, en PNG sin comprimir; cada captura escribe su huella, FNV-1a de 64 bits de los bytes R, G,
    B), `--volcado fichero` (la chip RAM al acabar) y dos trazas, `CAJA_AMIGA_TRAZA=blit` (cada blit del 68k con sus
    registros) y `custom` (cada escritura del 68k en los chips). La imagen y el PNG van en `pegamento/src/maquina.rs`
    (la escritura del fichero, con `sys.rs` sin cambiarlo); `maquina.c` pide las capturas y alarga la corrida hasta el
    último cuadro pedido.
  - El oráculo: `caja/pruebas_linux/maquina_oraculo.sh ROM DIR [N]`, FS-UAE como A500 de OCS (512 KB de chip RAM, sin
    slow RAM ni fast RAM, sin disco; en su registro, "Chipset mask = 0", 68000 exacto al ciclo), en un Xvfb propio,
    con F10 cada segundo (`teclas.py` de B4) y el cerrojo de la regla 8; `maquina_huellas.py` saca la huella de cada
    captura "full" (sus filas pares: 752 x 286, la misma imagen que la nuestra, como en B4).
  - Lo que se vio y se arregló (cada cosa con su prueba en `caja/chips/tests/`):
    1. **`DENISEID` leía 0.** La Denise de OCS no tiene ese registro: se lee `$FFFF` (vAmiga, `peekDENISEID`). Con 0,
       el Kickstart 3.1 cree que tiene otra Denise y escribe `FMODE`, `BPLCON3` y `DIWHIGH` y otras listas del Copper;
       su pantalla salía corrida 110 bytes (el dibujo de la derecha a la izquierda). Prueba: `potgo.rs`,
       `deniseid_de_ocs_lee_ffff`.
    2. **La lectura de planos volvía a empezar en la misma línea.** En OCS, una vez parada, no vuelve a empezar hasta
       la línea siguiente aunque llegue otra vez a `DDFSTRT` (vAmiga borra `SHW` al parar; ECS no). Las dos listas del
       Kickstart dejan `DDFSTRT = $18`/`DDFSTOP = $20` al empezar el cuadro y encienden los planos y otra DDF a mitad de
       la primera línea de la imagen: aquí esa línea leía y la imagen salía corrida una línea. Con el 1.3, la pantalla
       se quedaba en la primera (la del cuadro 100) en vez de pasar a la del dibujo. Prueba: `denise.rs`,
       `ocs_no_vuelve_a_leer_en_la_misma_linea` (falla sin el arreglo).
  - Por el camino, una pista falsa que se deshizo: con el 3.1, la ventana vertical se abre en la línea 1
    (`DIWSTRT = $0181`, `DIWSTOP = $0281`, que en OCS es `$102`) y pareció que `VSTART` no debía abrirla en el borrado
    vertical. Para salir de dudas, una ROM de prueba propia, `caja/pruebas_linux/ventana.s` (en `ventana.bin`, 960
    bytes, en git; sin nada del Kickstart): nueve escenas de tres segundos con su lista del Copper (`VSTART` 1 a 5 y
    `$30` en el borrado y fuera, al empezar el cuadro y a mitad, con y sin `DIWHIGH`, `VSTOP` después del final del
    cuadro, y la forma de la lista del 3.1 en alta). En FS-UAE, las nueve como vAmiga: el biestable vertical se abre
    en la línea de `VSTART` también en el borrado y se cierra en `VSTOP` o en la última línea. La regla no se puso. Otras
    cuatro ROM de borrador (fuera de git) fueron partiendo la lista del 3.1 (`ERSY` y `GAUD` en `BPLCON0`, alta, tres
    planos, ocho colores antes, sprites, y al final las dos listas del 3.1 tal cual con un plano propio): todas iguales
    en FS-UAE y aquí con el arreglo 2; la diferencia que quedaba era la Denise que veía el Kickstart (arreglo 1).
  - Lo que explica la pista de M1: "COLOR00 `$414` y `BPLCON0` sin planos al final del cuadro" es la lista de
    `COP1LC` (`$C00`), que al empezar cada cuadro pone `BPLCON0 = $8303` y salta a la de `COP2LC` en la línea `$0C`;
    la que pinta empieza en la `$61`. El dibujo lo hacen el Blitter (líneas y rellenos) y el 68k en la chip RAM, y
    estaba bien desde el principio: lo que fallaba era leerlo.
  - La prueba, en `caja/pruebas_linux/maquina.sh` (la llama `prueba.sh`; no se tocó): con el 3.1 (si está), los
    cuadros 300 a 1000 de 25 en 25, con el JIT y con el intérprete; un tercio por lo menos con la huella de la pantalla
    quieta de FS-UAE (salen 16 de 29: la animación se repite cada 4 s); con el 1.3 (si está, `$CAJA_KICKSTART_13` o el
    de siempre), lo mismo (29 de 29); y siempre, la ROM de la ventana, sus nueve escenas contra las huellas de FS-UAE
    con esa misma ROM. Sin Kickstart, sus partes dicen "SALTA".
  - Decisión: **la prueba compara huellas, no imágenes.** La imagen de FS-UAE la pinta la ROM y no va en git
    (`AGENTS.md`, regla 2); generarla al vuelo pide FS-UAE, un Xvfb y el cerrojo compartido (con cola de decenas de
    minutos hoy), demasiado para `prueba.sh`. La huella (64 bits de FNV-1a de la imagen) no deja sacar nada de la ROM y
    dice si la imagen es la misma píxel a píxel; `maquina_oraculo.sh` la vuelve a sacar cuando haga falta. Se descartaron
    las propiedades sueltas (colores, caja del dibujo): no habrían visto la imagen corrida de los dos fallos.
  - Decisiones que no salen del manual: el umbral de un tercio de cuadros iguales (por la animación del 3.1); el cuadro
    1 es el primero que acaba tras el encendido, y los `RESET` no vuelven a contar; el PNG va sin comprimir (650 KB).
  - Comprobado: las huellas de FS-UAE de todas las capturas (3.1: 8 imágenes distintas en 20 capturas; 1.3: 2 en 12;
    las cuatro ROM de prueba: 9 + 8 + 5 + 1) salen entre las nuestras, con el JIT; el 3.1 y el 1.3 también con el
    intérprete. `cargo test` en `caja/chips` (185 bien, 2 nuevas) y `cargo clippy --all-targets` sin avisos;
    `caja/pruebas_linux/prueba.sh` (0 fallos; `maquina.sh` con 6 BIEN nuevas); la caja de Linux de ARM (`make -C caja
    linux`) compila.
  - No comprobado: la ROM de AROS (M3); los tiempos de la animación contra FS-UAE (aquí la estimación del JIT; los
    cuadros iguales salen, pero no se midió en qué cuadro exacto sale cada uno); ECS (aquí se sigue a OCS: un 3.1 en un
    A500 con Agnus de ECS no se ha probado); la línea `$102` y los cuadros cortos con entrelazado.
  - Toca ficheros de otras sesiones. De `amiga-en-linux`: `caja/pruebas_linux/Makefile` (la regla de `ventana.bin`) y
    `maquina.sh` (de M1, sus partes nuevas); `maquina_oraculo.sh`, `maquina_huellas.py`, `ventana.s` y `ventana.bin` son
    nuevos, en ese mismo directorio. No se tocó `caja_linux.c`, `prueba.sh`, `plataforma_linux.c`, `red.rs` ni `sys.rs`.

Revisión de M2 (la sesión, 2026-11-28). Repetidas en `chips-fase2` (c3c98f31): `cargo test` de `caja/chips` y
`caja/pruebas_linux/prueba.sh` (0 fallos; el 3.1 y el 1.3 de A500, iguales a FS-UAE, con el JIT y con el intérprete);
`make -C kernel prueba`, `arranque-virt` (sin ningún FALTA) y `caja-x86`, bien. Vistas las capturas: la del 3.1 sale
igual que la de FS-UAE. Avisada `amiga-en-linux` (pruebas_linux). Sigue M3.

- M3 hecho (papel de implementador; sesión `dashos-2f`, rama `chips-fase2`). **La ROM de AROS llega a su pantalla de
  arranque sin disco ("Waiting for bootable media", con los ojos, el logotipo y cuatro iconos) y es la de FS-UAE píxel
  a píxel**, con el JIT y con el intérprete, en un A500 de OCS con 512 KB de chip RAM, sin slow RAM ni fast RAM. Lo
  único que pidió de más: su ROM de extensión y el puerto serie. Fuentes: el Hardware Reference Manual (capítulo 8,
  el puerto serie) y vAmiga (MPL-2.0, cabeceras revisadas): `Core/Components/Paula/UART/UART.cpp`, `UARTEvents.cpp` y
  `UART.h`. De AROS solo se leyó su documentación pública (la página de descargas y el wikilibro "Aros/Platforms/68k
  support", que dice que son dos ROM: la principal en `$F80000` y la de extensión en `$E00000`). Nada de su código,
  ni de UAE, WinUAE, FS-UAE (su código) ni Amiberry. La ROM solo se ejecuta; lo que se miró es lo que escribe en los
  chips y en el puerto serie.
  - La ROM: `tools/rom_aros.sh` la baja a `~/.cache/dashos-rom-aros` (o `$DASHOS_ROM_AROS`), fuera del repositorio, y
    comprueba su SHA-256; si no cuadra, falla diciendo las dos huellas (lo bajado que no cuadra se borra). `--mirar`
    solo comprueba. Es la
    compilación de AROS del 13.10.2026 para amiga-m68k (exec 51.10, "Version Git e46ecb2e00"): `aros-rom.bin`
    (`5de61cb5...7031fb`) y `aros-ext.bin` (`29f8e1ff...cbedbe`), de 512 KB cada una. AROS no publica versiones fijas
    de la ROM de 68k: solo compilaciones de cada noche, que en SourceForge duran unos días. Se baja la que trae
    Amiberry en su repositorio, fijada por commit (`2a622d26`, su versión 8.5.0): esa URL no cambia. Licencia: AROS
    Public License 1.1 (basada en la MPL); el código fuente, en github.com/aros-development-team/AROS, commit
    `e46ecb2e00`. Las dos cosas van en el guion y en el `LEEME` de la caché.
  - La máquina: `--ext fichero` da la ROM de extensión (en `$E00000`-`$E7FFFF`, de solo lectura, en vez de la
    principal repetida). Se eligió un segundo fichero porque así reparte AROS su ROM y así la pide FS-UAE
    (`kickstart_ext_file`): el oráculo toma los mismos dos ficheros, sin juntarlos. También vale un fichero de 1 MB
    con las dos (la extensión primero), por quien las tenga juntas. Sin ROM, `--maquina` toma la de AROS de la caché;
    si no está, lo dice y dice qué guion la baja.
  - Lo que se arregló: **el puerto serie no existía.** AROS escribe su registro por él (`ROMInfo: 1MiB ROM
    detected`...) y espera a que salga cada byte mirando `TBE` en `SERDATR`. Sin la UART, `SERDATR` leía 0 y se
    quedaba ahí para siempre, a los 4,4 s. Nuevo `caja/chips/src/uart.rs`: la salida de la UART de Paula (`SERPER`,
    `SERDAT`, `SERDATR`, la interrupción `TBE`), sin recepción (nada conectado: `RXD` a 1). Prueba: `tests/uart.rs`
    (4 pruebas). Lo que sale se ve con `CAJA_AMIGA_TRAZA=serie` o se guarda con `--serie fichero`.
  - Lo que toca y no hay en un A500, y se deja como está (lee 0 o `$FF`, no escribe; vAmiga y el manual): mira si hay
    una ROM en `$F00000`, la autoconfiguración (`$E80000`, sin placas), el reloj (`$DC0000`), escribe en `$DD0000` y
    en registros de ECS y AGA (`BPLCON3`, `FMODE`, una escritura en `$DFF07C`). Pide la CPU con una instrucción ilegal
    y una de línea F, y sigue con el 68000. No pidió más memoria ni otra CPU.
  - La pantalla es de alta resolución, entrelazada, con 4 planos. La caja da un campo por cuadro, y ahora dice cuál
    (`maquina: cuadro N: campo largo` o `corto`, solo con `LACE`). FS-UAE junta los dos campos en su captura: las filas
    pares son el campo largo y las impares el corto (se vio en sus capturas; `maquina_huellas.py` saca ahora también la
    huella de las impares). El texto y los iconos parpadean: medio segundo con ellos y medio sin ellos (cuatro blits
    de 14 x 57 palabras, uno por plano, cada 26 cuadros). Una primera tanda de FS-UAE, una captura por segundo, dio
    siempre la imagen con texto: era el muestreo (casi el mismo periodo). Con una captura cada 0,25 s
    (`ORACULO_CADA=0.15`), FS-UAE parpadea igual que aquí, dos capturas con texto y dos sin él.
  - Lo que coincide: los campos de las dos imágenes (con y sin texto) son las filas pares e impares de las capturas
    de FS-UAE; también las tres imágenes de antes de entrelazar y los campos del fundido de entrada. Las capturas de
    FS-UAE que no salen aquí son a mitad de un blit o del fundido (cuestión de en qué momento se toma).
  - El oráculo: `maquina_oraculo.sh` acepta ahora `ORACULO_EXT`, `ORACULO_MODELO`, `ORACULO_CHIP`, `ORACULO_SLOW`,
    `ORACULO_FAST`, `ORACULO_ESPERA`, `ORACULO_CADA` y `ORACULO_SERIE` (sin ellas, lo de M2).
  - La prueba, en `caja/pruebas_linux/maquina.sh`: si la ROM de AROS está en la caché (`rom_aros.sh --mirar`; no se
    baja nada), 20 s sin caer y con su registro por el puerto serie, la espera del disco (DF0 sondeada), y los pares
    de cuadros 600 y 601, 625 y 626... hasta 1000 y 1001, con el JIT y con el intérprete: un par vale si su campo largo
    y su campo corto son los de una captura de FS-UAE. Tiene que valer un tercio; salen 16 o 17 de 17. Sin la ROM,
    "SALTA".
  - Decisiones que no salen del manual: bajar la ROM del repositorio de Amiberry (fijado por commit) y no de AROS,
    que no guarda las compilaciones; la caché en `~/.cache`, compartida por los worktrees; `--ext` y el fichero de 1
    MB; la ROM de extensión tapa la principal repetida en `$E00000`; la escritura en `SERDAT` llena el buffer al
    momento (vAmiga la retrasa un ciclo de color; solo se ve si se lee `SERDATR` en esos 2 ciclos); el umbral de un
    tercio de pares.
  - Comprobado: `cargo test` en `caja/chips` (todas bien, 4 nuevas) y `cargo clippy --all-targets` sin avisos;
    `caja/pruebas_linux/prueba.sh` (66 BIEN, 0 fallos; el 3.1 y el 1.3, iguales a FS-UAE; la ROM de AROS, 4 BIEN);
    `maquina.sh` sin las ROM (las tres partes dicen "SALTA"); la caja de Linux de ARM (`make -C caja linux`) compila;
    `tools/rom_aros.sh` con la caché vacía, con una ROM que no cuadra y con `--mirar`; la ROM de 1 MB y `--ext` dan la
    misma imagen; `make -C kernel prueba` (BIEN), `make -C kernel arranque-virt` (BIEN, sin ningún `FALTA`) y después
    `make -C kernel caja-x86` (BIEN).
  - No comprobado: la recepción del puerto serie; lo que AROS hace con un disco (no hay disco en la máquina); AROS
    con más memoria o con otra CPU; el momento exacto en que sale cada imagen contra FS-UAE (aquí, la estimación de
    los ciclos del JIT); ECS.
  - Toca ficheros de otras sesiones. De `amiga-en-linux`: `caja/pruebas_linux/maquina.sh`, `maquina_oraculo.sh` y
    `maquina_huellas.py` (de M1 y M2, sus partes nuevas). No se tocó `caja_linux.c`, `prueba.sh`, `escenas.sh`,
    `compositor_falso.py`, `red.rs` ni `sys.rs`. Nuevos: `tools/rom_aros.sh`, `caja/chips/src/uart.rs` y
    `caja/chips/tests/uart.rs`.

Revisión de M3 (la sesión, 2026-11-29). Repetidas en `chips-fase2` (2de5cbb5): `cargo test` de `caja/chips` y
`caja/pruebas_linux/prueba.sh` (0 fallos; AROS, igual a FS-UAE con el JIT y con el intérprete); `make -C kernel
prueba`, `arranque-virt` (sin ningún FALTA) y `caja-x86`, bien. Vistas las capturas: iguales. Pendiente del usuario: de
dónde se baja la ROM de AROS (hoy, del repositorio de Amiberry fijado por commit; propuesta: una release de FreeMEM).
Sigue M4.

### 2026-11-29

- M4a hecho (papel de implementador; sesión `dashos-2f`, rama `chips-fase2`): **la máquina entera en la caja de Linux de
  ARM, con Emu68.** El Kickstart 3.1 y el 1.3 de A500 y la ROM de AROS llegan a su pantalla, con las mismas huellas
  de FS-UAE que en x86, en `qemu-aarch64`. M4b (la caja de DashOS en `arranque-virt`) queda por hacer: abajo, lo que
  falta. Fuentes: el manual del 68040 (CACR tras el reinicio, la caché de instrucciones apagada con IE a 0), el de
  ARMv8-A (las operaciones de caché desde EL0) y el código de Emu68 (`ExecutionLoop.c`, `cache.c`, `M68k_LINE4.c`,
  `M68k_LINEF.c`, `M68k_ExceptionEntry.c`, `md5.c`, `M68k_Translator.c`). Nada de UAE, WinUAE, FS-UAE (su código),
  Amiberry ni AROS. Las ROM solo se ejecutan; de AROS se miró lo que escribe en la chip RAM (su tabla de saltos) y la
  traza de lo que traduce Emu68, no su código.
  - Cómo se usa: lo mismo que en x86 (`caja-amiga --maquina ...`, con la caja de `make -C caja linux`), sin
    `--interprete` (Emu68 solo tiene el JIT: lo dice y sigue con él). Al acabar dice también los fallos, los sitios
    reescritos y los accesos por un trampolín, y el CACR.
  - El código: lo común de la máquina sale de `maquina.c` a `maquina_comun.c` (el mapa, la memoria en `mem`, `leer` y
    `escribir`, los chips, la traza, los argumentos, la ROM y el resumen), que incluyen `maquina.c` (x86, RelevoJIT,
    igual que antes) y el nuevo `maquina_emu68.c` (ARM). Este se compila con `-mgeneral-regs-only` (lo que corre desde
    un trampolín no toca la FPU ni SIMD; comprobado con objdump: ni una instrucción de SIMD, y `memcpy`/`memset` solo
    desde `maquina_main`), y por eso no incluye `M68k.h` ni el `support.h` de Emu68 (traen `RegLock.h`): lo que mira
    del 68k se lo pide a `motor_emu68.c` (`motor_maquina_*`, en `maquina.h`).
  - La memoria (decisión): los 16 MB del Amiga son una memoria compartida (`plat_compartida`, un memfd en Linux),
    entera en `MEM_VA` (24 GB) para la caja y los chips (la chip RAM de `MemoriaChip` es esa), y página a página (64 KB)
    en su propia dirección para el 68k (Emu68 usa las direcciones del 68k como del proceso): la chip RAM y la slow RAM,
    de lectura y escritura; la chip RAM repetida hasta `$1FFFFF`, la misma página otra vez; la ROM y su espejo (o la
    extensión), de solo lectura (lo escrito falla y se pierde); lo demás, reservado sin nada (`plat_reservar`, falla).
    **OVL**: `$010000`-`$07FFFF` pasa de la ROM (de solo lectura) a la chip RAM cambiando la proyección
    (`plat_compartida_poner`, con `MAP_FIXED` sobre lo reservado), en el manejador de fallos o en el gancho; lo
    traducido se olvida en el gancho siguiente. Nuevas en `plataforma.h`: `plat_reservar`, `plat_compartida` y
    `plat_compartida_poner` (solo en Linux de momento).
  - **Los primeros 64 KB** (decisión): Linux no deja proyectar nada por debajo de `vm.mmap_min_addr`. Los accesos del
    68k ahí fallan y se hacen sobre `MEM_VA` (o la ROM, con OVL), y el sitio se reescribe con su trampolín (K7): con
    el Kickstart, ExecBase, la tabla de saltos de exec y la pila del principio están ahí (unos 9,6 millones de accesos
    por un trampolín en 20 s de hora del Amiga). Lo que lee Emu68 él mismo de ahí (las líneas de su caché de
    instrucciones al traducir, los vectores al tomar una excepción) va por `dashos_dir`, y la página 0 de la caja
    nativa (0018) no se desvía en la máquina. Se probó, con `qemu-aarch64 -B` y la página 0 proyectada de verdad, que
    el fallo de AROS de abajo no venía de esto.
  - Los accesos: el manejador de fallos (`plat_fallos`, SIGSEGV en Linux) decodifica la instrucción
    (`fallo_a64_decodifica.h`), la hace con `leer`/`escribir` de `maquina_comun.c` (memoria, CIA, chips, reloj,
    autoconfiguración, nada; de 4 bytes como mucho, byte a byte si cruza de página) y reescribe el sitio. El trampolín
    (`trampolin_a64.c`, nuevo gancho `trampolin_maquina`) llama a la máquina en vez de a los chips de la caja; si el
    acceso no es suyo, el camino normal de K7. No van por el trampolín (decisión): las escrituras en PRA y DDRA del
    CIA-A (OVL cambia las proyecciones, que se cambian con la FPU guardada, en el manejador) y, con la traza, lo que
    escribe en ella (los chips y lo que no hay). OVL, las capturas y la traza se miran en el manejador y en el gancho;
    desde un trampolín, en el gancho siguiente (hasta el siguiente suceso de los chips).
  - Por encima de los 16 MB (decisión): nada (lee 0, no escribe). Emu68 es un 68040 con 32 bits de dirección; primero
    se repetían los 16 MB del 68000, y es lo que no hay que hacer si alguien busca memoria arriba.
  - El tiempo y las interrupciones: la hora es el contador de instrucciones por 8 (K6) más lo saltado en STOP. Emu68,
    "DashOS 0020-maquina-entera" (abajo): MainLoop entrega el nivel de `INTF.IPL` (los niveles del 1 al 6, con su
    autovector, sin reservar ninguno: la caja nativa no corre); el plazo de K8 llama al gancho de la máquina
    (`motor_maquina`), que pone los chips al día, mira OVL, capturas y traza, y acaba la corrida poniendo el PC a 0.
    **STOP**: el traductor ya no emite `wfi`, sino `INTF.STOP` a 1 (el bloque acaba con STOP); el gancho salta la hora
    de plazo en plazo hasta que el nivel pasa la máscara del SR. **RESET**: `INTF.RESET` a 1; el gancho reinicia los
    chips y los CIA (OVL a 1) y la CPU sigue. La traza de las excepciones sale de una cuenta por vector que lleva Emu68
    (`dashos_excepciones`): de las interrupciones, la primera de cada nivel; de las demás, cuántas.
  - **La CPU, un 68040** (lo que cambia respecto al 68000 de x86): el Kickstart 3.1 no da la excepción de línea F (hay
    FPU), da unas 280 violaciones de privilegio (en x86, 390), enciende la caché de instrucciones (CACR `$8000`) y
    escribe registros de ECS y AGA (como en x86); el 1.3 no toca el CACR. Lo que hubo que arreglar:
    1. **CINV y CPUSH** mataban la caja (`mrs clidr_el1`, de EL1): en un proceso de usuario no se toca la caché de
       datos de ARM (las de "todo" son de EL1, y `dc ivac` en una dirección del 68k sin proyectar fallaría), y la de
       instrucciones ya no copia el epílogo a `icache_epilogue` (son datos, no se pueden ejecutar: sigue en su
       unidad, que no se suelta).
    2. **AROS no arrancaba**: tras su prueba de CPU (una instrucción ilegal; en x86, ilegal y línea F) caía a los
       1,77 s en una recursión SetFunction → CacheClearU → SetFunction sin fin, hasta pisar ExecBase con la pila. La
       tabla de saltos (en `$12F4`, CacheClearU) estaba ya cambiada en la memoria, pero Emu68 seguía con lo traducido
       antes. Con las cachés encendidas desde el encendido (CACR `$80008000`, como el Emu68 de la PiStorm) eso es lo que
       haría un 68040; tras el reinicio el CACR está a 0 (manual del 68040). Ahora, CACR a 0 al encender y, con IE a 0,
       Emu68 lee el código de la memoria y no de su caché imitada (`cache.c`); su modo sin caché ya comprueba cada bloque
       antes de ejecutarlo. **Es un cambio en el emulador de la CPU** (su caché, no las instrucciones), sacado del
       manual del 68040: queda para revisar. Con eso AROS llega a su pantalla igual que en x86. El Kickstart 1.3 corre
       todo el rato en el modo sin caché (más lento: 20 s en 9,3 s con `qemu-aarch64`).
  - Emu68: commit "DashOS 0020-maquina-entera" en la rama `dashos` del submódulo (MPL-2.0; sin subir: lo sube la sesión).
    `M68k.h` (`INTF.STOP`, `dashos_dir`, `dashos_baja_base`/`fin`, `dashos_excepciones`), `ExecutionLoop.c` (el gancho
    también con STOP y RESET, salir con el PC a 0, el nivel de `INTF.IPL`, el vector por `dashos_dir`), `cache.c` (las
    líneas por `dashos_dir`; sin la caché imitada con IE a 0), `M68k_ExceptionEntry.c` (el vector y la cuenta),
    `M68k_EA.c` (0018 sin desvío en la máquina), `M68k_LINE4.c` (STOP y RESET) y `M68k_LINEF.c` (CINV y CPUSH). Sin la
    máquina (`dashos_baja_fin` a 0, CACR con IE, chips apagados) nada cambia para la caja nativa ni para jit-host.
  - Otros cambios: `motor_emu68.c` (los ganchos de la máquina en `dashos_plazo_llegado`, `dashos_pc_valido` y
    `dashos_pc_perdido`; `motor_arrancar_maquina`, `motor_en_codigo` y `motor_maquina_*`); `plataforma_linux.c`
    (`plat_fallos` pone el manejador de SIGSEGV, que antes ponía solo la página 0, y la página 0 no atiende si no
    existe); `caja_linux.c` (`maquina()` proyecta también el montón de Emu68).
  - La prueba: `caja/pruebas_linux/maquina.sh`, al acabar con la caja de x86, se llama a sí misma con la de ARM
    (`MAQUINA_ARM=1`, con `qemu-aarch64` si el PC no es ARM) si está construida: las mismas pruebas y las mismas
    huellas, solo con el JIT. Así `prueba.sh` (que no se tocó) la corre para los dos motores.
  - Lo medido en ARM (`qemu-aarch64`, en este PC; no vale como medida de la Pi): la ROM de prueba, bien (50 VERTB en
    1,0016 s, RESET, niveles 3 y 2); el 3.1, 20 s de hora del Amiga en unos 8 s, la espera del disco (DF0 sondeada 5
    veces desde los 5 s; en x86, 6) y 14 de 29 cuadros con la huella de FS-UAE (en x86, 16: la fase de la animación,
    por la estimación de la hora); el 1.3, 29 de 29; la ventana, las nueve escenas; AROS, 20 s sin caer con su
    registro por el puerto serie, la espera del disco y 16 de 17 pares de campos. Con el Kickstart, los 1.024
    trampolines se llenan y se vacían a menudo (58.000 sitios reescritos en 20 s); con 4.096 iba un 8 % más deprisa, y
    no se cambió (le quitaría sitio al JIT de la caja nativa).
  - Comprobado: `cargo test` en `caja/chips` (189, bien); `caja/pruebas_linux/prueba.sh` (0 fallos: las dos cajas
    nativas y `maquina.sh` con x86 y ARM, dos veces); `make -C jit-host run` (bien); `make -C kernel prueba` (BIEN, con
    `pruebas_fallo`: K6 y K7 sin fallos); `make -C kernel arranque-virt` con la caja big-endian, BIEN entero a la
    tercera (la primera, un `FALTA` lejos de la caja: los avisos hostiles del disco RAM, faltaban 47 timbres, el mismo
    de K6; la segunda, el del selector de guardar; las líneas de la caja, bien en las tres); con `CAJA_ORDEN=le`,
    BIEN entero a la segunda (la primera, el del selector de guardar); y `make -C kernel caja-x86` tras cada una
    (BIEN).
  - No comprobado: la Pi de verdad (ni Linux en ARM de verdad: solo `qemu-aarch64`); Linux con páginas de 16 o 64 KB
    (todo va alineado a 64 KB, sin probar); el `RESET` con el Kickstart (solo la ROM de prueba lo ejecuta); el Blitter o
    el Copper escribiendo código (Emu68 no lo vería hasta un CINV); FS-UAE (no hacía falta: las huellas son las de M2 y
    M3).
  - Toca ficheros de otras sesiones. De `dashos-ec` (regla 9): `caja/Makefile` (`maquina_emu68.o` en la caja de Linux de
    ARM, con su regla y `-mgeneral-regs-only`). De `amiga-en-linux`: `caja/caja_linux.c` (en `maquina()`, el montón de
    Emu68, y el texto de la `maquina_main` débil; nada cerca de `ejecuta_hunk`), `caja/plataforma_linux.c` y
    `caja/plataforma.h` (la memoria compartida, el manejador en `plat_fallos` y la página 0) y
    `caja/pruebas_linux/maquina.sh`. No se tocó `caja.c`, `programas.S`, `prueba.sh`, `escenas.sh`,
    `compositor_falso.py`, `red.rs` ni `sys.rs`.
  - **M4b, lo que falta** (la caja de DashOS en `arranque-virt`, con la ROM de AROS en la imagen):
    1. `plat_reservar`, `plat_compartida` y `plat_compartida_poner` en `plataforma_dashos.c`. DashOS proyecta un objeto
       de memoria entero (`SC_MEMORIA_CREAR`/`PROYECTAR`, sin desplazamiento): un objeto por página de 64 KB del Amiga
       (la chip RAM, la slow RAM, la ROM y la extensión), proyectado en su dirección del 68k y otra vez en `MEM_VA`;
       cambiar una página es `SC_MEMORIA_QUITAR` y proyectar otra. Mirar que el kernel deje proyectar el mismo objeto
       en varios sitios y de solo lectura. La página 0 no hace falta proyectarla: falla, y el manejador de K5 hace lo
       mismo que en Linux.
    2. La ROM en la caja: la de DashOS no lee ficheros (`plat_fichero_leer` es de Linux). La imagen la llevaría como
       llevan lo que no va en git (como `third_party/pkg2` o los fondos), sacada de la caché de `tools/rom_aros.sh`
       con su `LEEME` (de dónde sale su código); sin ella, la prueba dice que se salta y la imagen se construye igual. El
       Kickstart del usuario, igual y solo si está en la máquina que construye.
    3. Lanzarla: un paso nuevo en `caja.c` (de `dashos-ec`) tras las pruebas de los chips, que llame a `maquina_main`
       (`maquina_emu68.o` en el `Makefile` de DashOS, en los dos órdenes; `plat_entorno` no existe allí), unos pocos
       segundos de hora del Amiga (con QEMU entero y el fallo por el kernel, mucho más lento que `qemu-aarch64`), y una
       línea en `kernel/pruebas/arranque_virt.txt` con su registro por el puerto serie ("ROMInfo") y DF0 sondeada. La
       huella de la pantalla, si da tiempo a llegar al cuadro.

Revisión de M4a (la sesión, 2026-11-29). Repetidas en `chips-fase2` (8b74080d, Emu68 en 3db7155): `cargo test` de
`caja/chips`, `caja/pruebas_linux/prueba.sh` (0 fallos, x86 y ARM), `make -C kernel prueba`, `arranque-virt` (sin ningún
FALTA, a la primera) y `caja-x86`, bien. Revisado el 0020 de Emu68: casi todo actúa solo con la máquina entera
(`dashos_baja_fin`, `INTF.STOP`/`RESET`, CACR con IE a 0; la caja nativa pone CACR a `$80008000`). Dos cosas llegan
también a la caja nativa: CINV y CPUSH sin tocar la caché de datos de ARM, y el epílogo de la caché de instrucciones sin
copiar a datos; los dos caminos mataban la caja antes. Avisadas `amiga-en-linux` y `dashos-ec`. La bifurcación de
Emu68 (3db7155) está sin subir. Sigue M4b.

- M4b hecho (papel de implementador; sesión `dashos-2f`, rama `chips-fase2`): **la máquina entera en la caja de DashOS,
  en `arranque-virt`.** Con la ROM de AROS de la imagen llega a la espera del disco y a su pantalla de arranque, con las
  huellas de FS-UAE de M3, en big-endian y en little-endian. Fuentes: `docs/referencia/kernel.md` (llamadas 7, 8, 21, 56
  y 61/62) y el código de M4a. Nada de UAE, WinUAE, FS-UAE (su código), Amiberry ni AROS; la ROM solo se ejecuta.
  - Cómo se lanza (decisión): es la misma caja. `inicio` la lanza otra vez, como `caja-maquina`, con una sola llave,
    "rom-amiga" (datos de solo lectura); `caja_main` mira su tabla de llaves (llamada 56) y, si la tiene, no hace lo
    nativo: `caja_maquina` (en `caja.c`) pone los montones de Emu68 y de Rust y llama a `maquina_main` con
    `--segundos 8 --espera-disco --huellas ... --pares ...`. Sin canales y sin esperarla (`SE_ESPERAN`): corre a la vez
    que la caja nativa (8 s de hora del Amiga en 17 a 20 s de QEMU), así que `arranque-virt` no se alarga. Su tope, 48
    MB (`usuario/src/bin/inicio.rs`). Habla con la marca `[caja-maquina]` (`di` y `plat_marca`, para lo que escribe
    `maquina_comun.c` por `plat_error`). En little-endian, `caja_de_esta_cpu` le da también la caja de `build-le`.
  - La ROM (decisión): en la imagen del kernel, como la Image de la caja Linux. `kernel/build.rs` (`roms_amiga`) toma
    la caché de `tools/rom_aros.sh` (`$DASHOS_ROM_AROS` o `~/.cache/dashos-rom-aros`) si `rom_aros.sh --mirar` dice que
    está y cuadra su huella (aquí no se baja nada), junta las dos (la de extensión primero, el formato de 1 MB de
    `cargar_rom`) con su `LEEME` y lo deja comprimido en `OUT_DIR/rom-amiga.lz4` (unos 770 KB en la imagen). `inicio.rs`
    lo pone en un objeto de memoria, la llave "rom-amiga": u64 el largo de la ROM, u64 el del texto, la ROM y el texto.
    La caja lo lee con `plat_fichero_leer("llave:rom-amiga")` (y `":LEEME"`), que en DashOS proyecta la llave un
    momento en 28 GB, copia y quita. Al arrancar dice de dónde sale el código fuente de AROS (la línea "Código fuente"
    del `LEEME`). Sin la ROM en la caché, los largos van a 0, la imagen se construye igual, la caja dice "sin ROM en la
    imagen (...): se salta" y el Makefile quita de lo esperado el bloque `#[arm aros` y espera esa línea
    (`target/esperados_virt.txt`). **Sin probar entero así**: solo que `build.rs` saca los 16 bytes y que compila.
  - El Kickstart del usuario: solo con `DASHOS_KICKSTART=<ruta>` al construir (256 o 512 KB; si no, un aviso de cargo y
    la imagen va sin él): `kickstart.lz4`, el cfg `kickstart_usuario` y otra caja, `caja-kickstart`, con la llave
    "kickstart" (sin `--pares`). Nunca en git. **Sin probar en QEMU**: solo que compila con el 1.3 de A500.
  - La memoria (`plataforma_dashos.c`): DashOS proyecta un objeto entero, sin desplazamiento (llamada 8). Así que cada
    página de 64 KB de la compartida es un objeto propio (256 como mucho, creados la primera vez que se proyectan), y
    `plat_compartida_poner` proyecta página a página (y quita lo que hubiera con la llamada 21). `plat_reservar` solo
    mira que no haya nada (en DashOS nada aparece donde no se proyecta). Los 16 MB en `MEM_VA` son 256 proyecciones, más
    unas 50 en las direcciones del 68k (el kernel deja 1.024 por proceso y 1.024 llaves). El mismo objeto, para escribir
    en `MEM_VA` y en la chip RAM, y de solo lectura en la ROM y con OVL: el kernel lo deja. Ningún cambio en el kernel.
  - La página 0: el kernel no deja proyectar nada en los primeros 64 KB (solo una página de 4 KB, de solo lectura y con
    el permiso de página 0). Lo más sencillo es lo de Linux: fallan, y el manejador de K5 y el trampolín de K7 los hacen
    sobre `MEM_VA` (`dashos_baja_fin`, sin tocar Emu68).
  - Lo nuevo de `maquina_comun.c` (también en Linux, sin cambiar lo de antes): `--huellas N1,N2,...` (la huella sin
    fichero: en DashOS la caja no tiene ficheros; `maquina.rs` no guarda con la ruta vacía), `--pares "L:C ..."` (los
    pares de campos de `maquina.sh`, contados en C) y `--espera-disco` (al acabar, "la espera del disco: ... bien" si
    llegó a la hora sin caer, con DF0 sondeada dos veces desde los 4 s y, con `--pares`, un tercio de pares iguales).
    `CAJA_AMIGA_TRAZA=serie` o `df0` sin `maquina` saca solo esas líneas (antes "serie" encendía toda la traza: con
    ella, menos accesos van por el trampolín). En DashOS no hay entorno: `plat_entorno` lee lo que pone la caja.
  - Lo medido (QEMU `virt`, 4 núcleos, a la vez que la caja nativa): 8,062 s de hora del Amiga en 17 a 20 s; los mismos
    números que `qemu-aarch64` en Linux (154.552 fallos, 153.552 sitios reescritos, 731.360 accesos por un trampolín,
    el registro serie y los pasos de DF0 en las mismas horas): la hora sale del contador de instrucciones.
  - Las capturas de pantalla: no hay. La máquina no tiene ventana (M5); solo las huellas, que van en la prueba.
  - Comprobado: `cargo test` en `caja/chips` (189, bien); `caja/pruebas_linux/prueba.sh` (0 fallos; las huellas de
    siempre: el 3.1, 16 de 29 en x86 y 14 de 29 en ARM; AROS, 16 de 17); `make -C kernel prueba` (BIEN); `make -C
    kernel arranque-virt` con la caja big-endian, BIEN entero a la tercera (las dos primeras, el `FALTA` conocido del
    selector de guardar, en la línea 4.590 de la salida, mucho después de acabar la máquina, en la 735); con
    `CAJA_ORDEN=le`, BIEN entero a la tercera (antes, el del selector y el de los avisos hostiles del disco RAM, que
    faltaban 47 timbres, el mismo de M4a); las líneas de la máquina, bien en todas; y `make -C kernel caja-x86` tras
    la última (BIEN). Sin cambios en Emu68 (sigue en 3db7155).
  - No comprobado: `arranque-virt` entero sin la ROM en la caché (solo lo que saca `build.rs` y que compila) y con
    `DASHOS_KICKSTART` (solo que compila, con el 1.3 de A500); la Pi de verdad; la caja de x86 de DashOS (no corre la
    máquina: la máquina de RelevoJIT, `maquina.c`, no va en la caja de DashOS de x86).
  - Toca ficheros de otras sesiones. De `dashos-ec`: `caja/caja.c` (la marca de `di` en una variable, `caja_maquina` y
    las dos líneas del principio de `caja_main`, solo en ARM y fuera de Linux) y `caja/Makefile` (`maquina_emu68.o` en
    las dos cajas, no solo en la de Linux). Nada de `amiga-en-linux` salvo `caja/plataforma.h` (las declaraciones de
    `plat_llave`, `plat_marca`, `plat_entorno_poner` y `plat_entorno`). También `usuario/src/bin/inicio.rs` (el tope),
    `kernel/src/inicio.rs`, `kernel/build.rs` y `kernel/Makefile`. No se tocó `programas.S`, `plataforma_linux.c`,
    `caja_linux.c`, `pruebas_linux/*`, `pegamento/src/linux/*`, `prueba.sh`, `escenas.sh` ni `compositor_falso.py`.

Revisión de M4b (la sesión, 2026-11-29). Repetidas en `chips-fase2` (1ae5408e): `cargo test` de `caja/chips`,
`caja/pruebas_linux/prueba.sh` (0 fallos), `make -C kernel prueba`, `arranque-virt` dos veces seguidas (BIEN entero las
dos, a la primera, con las líneas de `caja-maquina` y la ROM de AROS en la imagen) y `caja-x86`, bien. La caja de la
máquina corriendo a la vez no hizo salir los fallos sueltos en estas dos vueltas. Avisada `dashos-ec` (caja.c,
caja/Makefile, inicio). Al unir: la rama `pi5-instalador` de `dashos-ec` también toca `kernel/src/inicio.rs` y
`kernel/Makefile`. Sigue M5.

- M5 hecho (papel de implementador; sesión `dashos-2f`, rama `chips-fase2`): **la ventana.** En DashOS, la imagen de
  Denise va a una ventana del compositor, "Amiga", con la barra de DashOS y la marca de la caja Amiga. La prueba, `make
  -C kernel arranque-virt-amiga`: la ventana de la captura de QEMU tiene, píxel a píxel, los dos campos de la pantalla de
  arranque de AROS ("Waiting for bootable media") con las huellas de FS-UAE de M3, en big-endian y en little-endian.
  Fuentes: `docs/referencia/servicios.md` (compositor, caja Amiga), el protocolo de Wayland (`wayland/src/tablas.rs`) y
  el código de M4b y de `pegamento/src/compositor.rs` (solo leído). Nada de UAE, WinUAE, Amiberry ni AROS.
  - El cliente (decisión): uno propio, `caja/pegamento/src/maquina_ventana.rs`, por el mismo transporte que intuition
    (`transporte.rs`: el canal "ventanas" en DashOS, el socket de la sesión en Linux), sin tocar `compositor.rs` (es de
    `amiga-en-linux`, y lleva escala, tema y eventos que aquí sobran). Un `xdg_toplevel` de tamaño fijo con **dos
    búferes** `wl_shm` XRGB8888: se escribe en el que el compositor ha soltado (`wl_buffer.release`) y se da con
    `attach`/`commit`; nunca se escribe en el que se ve. Si los dos están ocupados, ese cuadro no va (se cuenta). La caja
    nativa usa uno solo; aquí hacen falta dos porque se pinta entera 50 veces por segundo.
  - El tamaño (decisión): 752 x 572. Con entrelazado (el `LOF` cambia de un campo al siguiente), los dos campos tejidos:
    el largo en las filas pares y el corto en las impares, que es la pantalla de 572 líneas; sin él, cada línea dos
    veces. La pantalla de AROS es entrelazada: sin tejer, parpadearía entre sus dos campos. El búfer mide 768 x 580: la
    imagen en x = 8, con 8 píxeles negros a los lados y abajo, donde caen el borde de la marca (`marca::GROSOR`, 3) y las
    esquinas redondeadas de la barra (`decoracion::RADIO_MARCO`, 8), que así no tapan la imagen. Con la barra, 768 x 620.
  - El ritmo (decisión): un cuadro a la ventana por campo, 50 por segundo de hora del Amiga. Al acabar cada campo, si la
    hora del Amiga (los ciclos de la máquina, con lo saltado en `STOP`) va por delante de la real, la máquina duerme lo que
    sobra (hasta 100 ms de una vez); si va por detrás, el retraso de más de 100 ms se olvida, para no correr después más
    deprisa que un A500. Sin ventana, sin ritmo (como antes: las pruebas de Linux corren lo que pueden).
  - El final (decisión): al acabar los segundos pedidos, la máquina da a la ventana la última imagen (espera a un búfer
    libre y a un `sync`), dice sus huellas (filas pares e impares) y, con `--pares`, si son un par de FS-UAE ("la pantalla
    de FS-UAE, tejida: bien"); después la deja abierta hasta que se cierre (la X de la barra) o se pierda el compositor.
    Cerrarla mientras corre la quita y la máquina sigue sin ella hasta su hora. Sin teclado ni ratón del Amiga (no son de
    la fase 2).
  - Cómo se abre (decisión, la opción 1 con la 3): la máquina abre ventana solo si tiene el canal "ventanas" (DashOS) o
    `--ventana` (Linux). En `arranque-virt` sigue sin él, como en M4b: esa prueba no cambia (ni sus capturas, ni la
    ventana de Ana, ni el foco del teclado, ni la carga). La ventana se prueba en una imagen aparte, `virt,ventana_amiga`
    (`make arranque-virt-amiga`): solo la consola, el compositor y `caja-maquina` con "rom-amiga" y "ventanas", a 1024 x
    768 (`DASHOS_PANTALLA` en el cargador; a 800 x 600 la ventana con su barra no cabe). Por qué no dentro de
    `arranque-virt`: una ventana de 768 x 620 en una pantalla de 800 x 600 tapa el escritorio que miran las capturas, una
    ventana nueva se lleva el teclado que usa el guion, y componerla 50 veces por segundo carga una prueba que ya tiene
    fallos sueltos. Aparte, nada de eso la toca, y la captura ve la ventana entera, sin nada encima.
  - La prueba: `kernel/pruebas/arranque_virt_amiga.txt` (las líneas de la máquina y de su ventana) y
    `tools/captura_maquina.py`, que recorta la imagen de la ventana en la captura (el sitio, de la línea del compositor),
    separa las filas pares y las impares y les saca la huella de `maquina.rs`: tienen que ser las que dice la caja, que a
    su vez son las de FS-UAE. Deja `target/amiga-ventana.ppm` y `.png`. Sin la ROM de AROS en la caché, se salta.
  - La marca (decisión): el compositor (`usuario/src/bin/compositor.rs`) pone la de la caja Amiga ("68K", azul) también
    a `caja-maquina` y `caja-kickstart`: la máquina corre lo que diga su ROM, y su ventana podría imitar a una de DashOS
    (S29). Y el tope de memoria de la máquina, de 48 a 52 MB (`usuario/src/bin/inicio.rs`), por los dos búferes.
  - Linux (lo opcional): `--ventana` en la caja de Linux, al compositor de `$WAYLAND_DISPLAY`. Probada con un compositor
    de mentira (un guion de Python que contesta lo justo, apunta los cuadros y guarda el último; fuera de git), no con uno
    de verdad, para no abrir una ventana en el escritorio del usuario: en x86, 8,059 s de hora del Amiga en 8,028 s (6,8 s
    dormidos: el ritmo), 402 cuadros, el último con los campos de FS-UAE, y el PPM del compositor con esas huellas; en ARM
    (`qemu-aarch64`), 400 cuadros y los mismos campos. Sin cambios en `caja_linux.c`, `plataforma_linux.c` ni
    `pegamento/src/linux/*`.
  - Lo medido (QEMU `virt`, la imagen aparte): 8,062 s de hora del Amiga en 16,9 s (17,3 en little-endian), 403 cuadros a
    la ventana y ninguno sin búfer libre; 0,44 s dormidos aun así (tras los saltos de `STOP` la hora del Amiga va por
    delante un momento). El compositor, unos 17 cuadros por segundo componiendo (168 en 10 s, un 7 % de un núcleo).
  - Sin NEON ni nada optimizado: la copia al búfer va píxel a píxel, con los bytes dados la vuelta en big-endian.
  - Comprobado: `cargo test` en `caja/chips` (189, bien); `caja/pruebas_linux/prueba.sh` (0 fallos); `make -C kernel
    arranque-virt-amiga`, BIEN con la caja big-endian y con `CAJA_ORDEN=le` (las líneas y `captura_maquina.py`, a la
    primera las dos); `make -C kernel prueba` (BIEN), `arranque-virt` (BIEN entero a la primera, con las capturas de
    siempre y la ventana de Ana; la máquina, sin ventana) y `caja-x86` (BIEN), en ese orden; y al final `arranque-virt`
    otras dos veces seguidas, BIEN entero las dos a la primera (ni el selector de guardar ni los avisos hostiles).
  - No comprobado: la ventana con un compositor de Linux de verdad (solo con el de mentira); el ritmo durmiendo de
    verdad en DashOS (en QEMU la máquina va más despacio que un A500: solo duerme tras los saltos de `STOP`); la X de la
    barra en DashOS (nadie pulsa en la prueba; en Linux, el cierre que manda el compositor de mentira, sí); la ventana de
    `caja-kickstart`; la Pi de verdad.
  - Toca ficheros de otras sesiones. De `dashos-ec`: `kernel/src/inicio.rs` (el `cfg` de la lista de `escritorio`, que
    ahora no va con `ventana_amiga`, y la lista nueva de `ventana_amiga`) y `kernel/Makefile` (el objetivo
    `arranque-virt-amiga`, sin tocar los demás). También `kernel/Cargo.toml` (la opción), `usuario/src/bin/inicio.rs` (el
    tope) y `usuario/src/bin/compositor.rs` (la marca: una línea). Nada de `amiga-en-linux`: ni `compositor.rs` del
    pegamento, ni intuition, ni `caja_linux.c`, `plataforma_linux.c`, `pegamento/src/linux/*` o `pruebas_linux/*`. No se
    tocó `caja/caja.c`, `caja/Makefile` ni `programas.S` (la ventana la decide `maquina_comun.c` mirando la llave). Sin
    cambios en Emu68 (sigue en 3db7155).

Revisión de M5 (la sesión, 2026-11-29). Repetidas en `chips-fase2` (7d0e3798): `cargo test` de `caja/chips`,
`caja/pruebas_linux/prueba.sh` (0 fallos), `make -C kernel prueba`, `arranque-virt` (BIEN entero, a la primera),
`arranque-virt-amiga` (la ventana de la máquina, con las huellas de Denise) y `caja-x86`, bien. Vista la captura: la
ventana "Amiga" con AROS esperando el disco. Avisada `dashos-ec` (inicio.rs, kernel/Makefile). **Fase 2 (M1-M5)
cerrada.** Sigue M6.

- Unión de `origin/main` (cb9d28ba, PR #27) en `chips-fase2` (la sesión, papel de implementador; con el sí de `jefe-dash`,
  antes de M6, que necesita de `main` la salida de sonido, `caja/sonido`, las escenas de amiga-apps y el hueco del chipset
  de exec). Un solo conflicto, `caja/pegamento/src/lib.rs`: quedan los `mod` de los dos lados (`maquina` y
  `maquina_ventana` de aquí; `icono` se fue en `main`, que lo cambió por `iconos`). `main` no mueve el submódulo de
  Emu68: sigue en 3db7155 (el 0020). Comprobado sobre la unión, todo a la primera: `cargo test` de `caja/chips`,
  `caja/pruebas_linux/prueba.sh` (0 fallos, con `tono.exe` por el servidor de sonido), `make -C kernel prueba` (BIEN),
  `arranque-virt` (BIEN entero, ningún `FALTA`), `arranque-virt-amiga` (la ventana de la máquina con las huellas de
  Denise) y `caja-x86` (BIEN).

- M6 hecho (papel de implementador; sesión `dashos-2f`, rama `chips-fase2`): **los chips en la caja nativa (el modo
  mixto).** Un programa que usa el sistema y toca el hardware enciende los chips para él, sin tirar el sistema nativo:
  sus interrupciones de los CIA y de Paula le llegan por exec nativo, el sonido de Paula va a la mezcla de la caja, y
  el pie sintético de la ROM contesta en `$F80000`-`$FFFFFF`. En las cuatro cajas (Linux x86 y ARM, DashOS BE y LE), con
  los dos motores. Fuentes: el Hardware Reference Manual (los registros, el mapa de niveles, `DMACON`), los autodocs de
  exec (`SetIntVector`, `AddIntServer`, `RemIntServer`, `Cause`) y de cia.resource, `exec/interrupts.h`,
  `hardware/intbits.h` y `exec/nodes.h` del NDK, y el capítulo "Exec Interrupts" del ROM Kernel Reference Manual
  (Libraries); y lo medido en FS-UAE con el Kickstart 40.68 del usuario (`mixto.c`). Nada de UAE, WinUAE, Amiberry ni
  AROS; no se miró dentro de ninguna ROM.
  - **Antes**, `origin/main` traído a la rama dos veces (la unión, 780f503d, y el avance a `chips-fase2-pr`, 3254cc34, con
    el PR #29), con el sí de `jefe-dash`: M6 necesitaba de `main` la salida de sonido (`caja/sonido`), las escenas de
    amiga-apps y el hueco del chipset de exec. Y, aparte, la ROM de AROS se baja de la release de FreeMEM (27d16bba).
  - **Cuándo se encienden** (decisión): al primer acceso a `$BF0000`-`$BFFFFF` o `$DF0000`-`$DFFFFF` (hasta ahora, un
    fallo del Enforcer), o cuando el programa pide algo que los necesita (`AddICRVector`, `AddIntServer`,
    `SetIntVector`); se apagan al acabar el programa (`caja_tarea_fin`). No para todos: con ellos encendidos, Emu68 mira
    cosas entre bloques y RelevoJIT va por las páginas del anfitrión, y un programa que no los toca no tiene por qué
    pagarlo. Encenderlos a medias (desde el manejador de fallos de Emu68 o una función del anfitrión de RelevoJIT) es
    `caja_chips_mixto` más `motor_chips(2)`, que no mapea nada ni vuelve a llamar a la caja. Los chips del modo mixto
    están preparados de antes (`chips_listos`): `Chips` mide unos 19 KB y en la pila de 64 KB del manejador de fallos no
    caben las copias que haría falta para crearlos ahí.
  - **La memoria** (decisión): las páginas de los chips (`$BF0000`, `$DF0000`) y el pie de la ROM (`$F80000`-`$FFFFFF`)
    no son nunca RAM del 68k (`CAJA_HUECOS` en `caja.h`, `HUECOS` en `memoria.rs`): `caja_ampliar_ram` las salta (un
    trozo sin llave en `crecidos`) aunque la memoria crezca por encima, `en_ram68k` y `MemoriaCaja` no las dan por
    memoria, y en RelevoJIT son páginas del anfitrión siempre. Ya no hace falta el techo de la RAM en `$BF0000` con los
    chips encendidos (K2), ni que `motor_chips` diga 0 si la RAM llegaba ahí. El hueco del chipset de exec (de `main`)
    sigue: nadie reparte esa memoria. Lo pilló `glotona` en DashOS (la primera vuelta de `caja-x86`): al crecer por
    encima del hueco, exec borra todo lo nuevo antes de darlo por libre (S28) y la página sin memoria lo paraba
    (`FueraDeMemoria` en `$900000`). Ahora `Exec::cero` (`caja/exec/src/lib.rs`) no borra nada dentro de
    `HUECO_DEL_CHIPSET`, que nunca se da.
  - **La hora** (decisión): la real, en ciclos de 68000 (en ARM, del contador del sistema, `cntvct_el0`, que se puede
    leer desde un trampolín de Emu68 sin tocar la FPU; en x86, `plataforma::ahora_us`), no la del motor. Un JIT corre el
    68k cientos de veces más deprisa que un 68000, y el programa pasa casi todo el tiempo esperando dentro de exec, donde
    el motor no cuenta: un temporizador del CIA tiene que llegar a su hora de verdad (el tempo de la música). Sin plazo
    para el motor: el siguiente suceso de los chips se apunta (`AVISO`, en ciclos reales) y el reloj de la caja
    (`reloj_turnos` en `caja.c`, el de los turnos, que ahora duerme hasta el que llegue antes, medio milisegundo como
    poco) levanta la interrupción de nivel 6 de la caja cuando llega. Una escritura que deja un nivel pedido la levanta
    también (en `caja_chips_plazo`, que los motores ya llaman tras cada escritura). Las pruebas de K3 y K8 (`chips()` en
    `caja.c`, `motor_chips(1)`) siguen con la hora del motor y su plazo.
  - **Los niveles** (decisión): el `IPL` de los chips nunca llega a los vectores del 68k. El 68k solo ve el 6, el de la
    caja (el 7 sigue siendo el corte). Con él (y en cada llamada nativa y en la espera de exec, donde el 68k no corre),
    la caja pone los chips al día y atiende lo que piden (`chips::atender`), del nivel más alto al más bajo y, dentro de
    uno, del bit más alto: `EXTER` y `PORTS` leen el `ICR` de su CIA (lo borra) y llaman a los vectores de
    `cia.resource` de sus bits y después a los servidores de su cadena; `VERTB` y `COPER`, a su cadena; los demás, a su
    manejador de `SetIntVector`. Al acabar, la caja borra el bit en `INTREQ` (en los de manejador, solo si él no lo
    hizo). Mientras atiende no atiende otra por debajo. Así los niveles 2 y 6 de los CIA no chocan con el 6 de la caja:
    van multiplexados en él, y quien los reparte es exec nativo, como el exec del Amiga reparte los suyos.
  - **exec y cia.resource** (`interrupciones.rs`, nuevo; `cia.rs`, rehecho): `SetIntVector`, `AddIntServer`
    (`AddIntServer` habilita el bit en `INTENA`), `RemIntServer` y `Cause` (la interrupción de software, con su
    `ln_Type` a `NT_SOFTINT` mientras espera, por prioridad; la caja la llama tras la interrupción que la pidió o en la
    siguiente llamada nativa, y levanta su nivel 6 para que sea pronto). Lo puesto por una tarea se quita al morir.
    `cia.resource` deja de leer de la RAM los registros que escribía el programa (lo de amiga-apps) y usa los CIA de
    `caja/chips`: `AddICRVector` y `AbleICR` ponen la máscara en el `ICR` del CIA, `SetICR` con el bit 7 pide la
    interrupción. Los registros de un servidor: A0 = `$DFF000`, A1 = `is_Data`, A5 = `is_Code`, A6 = ExecBase; la cadena
    sigue si vuelve con D0 a 0 (decisión: la caja no ve el Z del 68k al volver; `moveq #0,d0` deja los dos).
  - **Los chips del modo mixto** (`chips.rs`, `poner_mixto`): los de `tras_el_arranque`, con `INTENA` a
    `INTEN|PORTS|EXTER` (como exec en el Amiga), `DMACON` a `DMAEN|BLTEN` (el Blitter, para quien espere a `BBUSY`; el
    Copper apagado: no hay lista suya) y las máscaras de `cia.resource` en los `ICR`. El DMA lee y escribe la memoria
    del 68k (nunca por debajo de `$100000`: la página 0 guarda ExecBase), con los punteros de Paula y del Blitter a 2
    MB (`Chips::poner_mascara_chip`, nuevo en `caja/chips`: la "chip" de la caja llega a `$200000`; el Copper, los
    planos y los sprites siguen con 512 KB). Lo que pinte un programa en el chipset no se ve (no hay Denise en la caja
    nativa; ya estaba apuntado con AmiMineSweeper).
  - **El sonido**: la salida de Paula (`Chips::sonido` a 48 kHz, con el filtro) se saca en cada `atender` y va a la
    mezcla de `caja/sonido` como un canal más (`Sonido::externa_poner`, nuevo): si solo suena eso, se mezcla lo que hay
    sin rellenar con silencio y, tras quedarse sin nada, se espera a juntar lo que la mezcla lleva por delante (40 ms en
    DashOS, 100 ms en Linux) o a que deje de llegar (30 ms). Sin eso, la grabación tenía un hueco de 10 ms cada 40 (la
    mezcla iba justo detrás de lo que llegaba). Más de 200 ms sin mezclar se pierden. No hizo falta tocar
    `pegamento/src/linux/sonido.rs` ni `pegamento/src/sonido.rs` (el hueco 0 sin llave en DashOS no le afecta: la
    prueba cuenta lo que Paula da a la mezcla).
  - **El pie de la ROM**: `caja_chip_leer` contesta en `$F80000`-`$FFFFFF` con `$00080000` en `$FFFFEC` y `$0028`,
    `$0044` (40.68) en `$F8000C`, y 0 en lo demás, con los chips encendidos o no. Fuente de lo que hay en esas dos
    direcciones: el encargo (amiga-en-linux) y lo medido en FS-UAE con el Kickstart 40.68 del usuario (`mixto.c` lee las
    dos palabras largas y las escribe: `$00080000` y `$00280044`); no se miró dentro de la ROM. Las escrituras van al
    Enforcer (cae el programa): en Emu68 (`chips_atiende` da -2 y el trampolín no las toma) y en RelevoJIT (sus páginas
    del anfitrión; como la escritura en la página 0).
  - La prueba: `caja/pruebas68k/mixto.c` (`mixto.exe` en git). Pide un temporizador del CIA-B con `AddICRVector` (el A o
    el B), lo pone a 10 ms y cuenta sus interrupciones mientras espera con `Delay` (20; unas 100 en un segundo; ninguna
    tras pararlo y quitarlo); toca una muestra de 100 bytes con Paula (el canal 0 de audio.device, `SetIntVector` de
    `INTB_AUD0`, unos 50 bloques de 10 ms en medio segundo); y lee el pie de la ROM. En FS-UAE (A1200, Kickstart 40.68,
    `emu_run.py --machine a1200`), sus 11 líneas, bien; guardadas en `caja/pruebas_linux/mixto.esperado`. Con "rom",
    escribe en `$F80000`; con "paula", solo la muestra.
    - En Linux, `caja/pruebas_linux/mixto.sh` (lo lanza `maquina.sh`, con las dos cajas): las líneas del oráculo, los
      cuadros con sonido que Paula da a la mezcla, la escritura en la ROM (cae el programa) y, con servidor de sonido,
      la muestra grabada de una salida nula: 42-51 trozos de 10 ms seguidos, sin huecos, a la izquierda y nada a la
      derecha.
    - En DashOS, la prueba 4c de `caja.c`, tras las de los chips: las mismas líneas en `arranque_virt.txt` (BE y LE) y en
      `caja_x86.txt`, y "mixto.exe acabó con 0" con 100 interrupciones o más y 10.000 cuadros de Paula con sonido o más.
      Ahí la salida de Paula se cuenta pero no va a la mezcla (`caja_chips_mudo`, solo para esa prueba): la primera vez
      sí iba, y la prueba del sonido de `arranque-virt` (que graba la salida de QEMU y solo espera sus tonos) la vio:
      "la izquierda y la derecha no son iguales" y chasquidos, con 27.070 cuadros de Paula mezclados en BE y LE. O sea,
      que llega al servicio de sonido de DashOS; lo que suena se comprueba grabado en Linux.
  - Medido (Linux, x86): 100 interrupciones del CIA-B en un segundo de `Delay`, 49 bloques de Paula en medio segundo; en
    ARM (`qemu-aarch64`), 99 y 48; en FS-UAE, 102 y 50.
  - Medido en DashOS (QEMU `virt`, la prueba 4c): 99 interrupciones en un segundo y 49 bloques en BE, 98 y 48 en LE; en
    `caja-x86`, 97 y 48. La prueba entera dura unos 1,9 s.
  - **ProTracker 4.1 y Directory Opus**, a mano, con el AmigaOS del usuario (`CAJA_AMIGAOS=~/.cache/dash-emu/sys32mui-apps`,
    `escenas.sh pt dopus`, en x86 y en ARM con `qemu-aarch64`; no van en las pruebas automáticas):
    - ProTracker ya no cae: enciende los chips al tocar `$BFE001`, pide su temporizador del CIA-B (unas 50
      interrupciones por segundo, 999 en 20 s) y desde ella llama a `Cause` (por eso `Cause`), y abre su pantalla "PT4.1
      RTG" entera (la captura, en el scratchpad: `entrega/m6_protracker.png`). Antes de `DMACON` con `BLTEN` se quedaba
      esperando a `BBUSY` tras `OwnBlitter` (de ahí el DMA del Blitter encendido). **No se le hizo sonar**: la escena
      no carga ningún módulo (pasarle `AmigaOS:Apps/Mods/mod.Elysium` como argumento no lo carga, y un clic en PLAY sin
      módulo no da nada), y según `tools/amiga_apps/pt.txt` esta versión suena por AHI, no por Paula. Le falta
      `LoadView` de graphics (amiga-en-linux).
    - Directory Opus pasa de la lectura de `$FFFFEC` y abre sus ventanas (la de los iconos de los discos, la barra de
      "Directory Opus" y dos más); la escena acaba por tiempo, sin caer. Lo que le falta es de amiga-en-linux
      (amigaguide, `SetProgramName`, `EraseRect`, `TextFit`, `DrawImageState`, `ObtainGIRPort`...).
  - Comprobado: `cargo test` en `caja/chips` (con la prueba nueva de la máscara de 2 MB), `caja/sonido` (con la de lo de
    fuera) y `caja/exec`, y `cargo clippy --all-targets` de `caja/chips` y `caja/sonido`, sin avisos; `mixto.exe` en
    FS-UAE con el Kickstart 40.68 (las 11 líneas de `mixto.esperado`; el binario de antes de añadir el modo "paula", que
    no cambia el camino de serie: con el de ahora no se pudo, el cerrojo de FS-UAE estuvo ocupado por otras sesiones
    más de 40 minutos);
    `caja/pruebas_linux/prueba.sh` con 0 fallos (con `mixto.sh` en las dos cajas y las huellas de la máquina entera de
    siempre); `make -C kernel prueba` (BIEN a la segunda; la primera, un `FALTA` lejos de la caja, "proceso con ASID 3 en el
    núcleo 1", del planificador, que no se había visto apuntado), `arranque-virt` con la caja big-endian y con `CAJA_ORDEN=le` (BIEN
    entero los dos, a la primera tras el arreglo de `glotona` y el de la grabación del sonido), `arranque-virt-amiga`
    (BIEN) y `caja-x86` (BIEN). Antes, dos vueltas con fallos míos (`glotona` y la grabación del sonido, arriba) y el
    `FALTA` conocido del selector de guardar.
  - No comprobado: la Pi de verdad; Linux en ARM de verdad (solo `qemu-aarch64`); ProTracker tocando un módulo; un
    programa que use `VERTB` con `AddIntServer` o `PORTS` con servidores (la prueba usa `cia.resource` y
    `SetIntVector`); `Cause` desde una tarea (solo desde la interrupción de ProTracker); la salida de Paula en DashOS más
    allá de que llega a la mezcla (la prueba la calla; en la primera vuelta se oyó en la grabación de QEMU); qué pasa si
    un manejador tarda más que el periodo del temporizador (como en el Amiga, se pierden cuentas).
  - Toca ficheros de otras sesiones. De `dashos-ec`: `caja/caja.c` (la prueba 4c, el reloj de los turnos, el salto de
    los huecos en `caja_ampliar_ram` y `caja_encoger_ram`, y sin el techo de los chips), `caja/programas.S` (`mixto`) y
    `caja/Makefile` (`mixto.exe` en `PROGRAMAS_DEPS`). De amiga-apps (en `main`): `caja/exec/src/lib.rs` (`cero`),
    `caja/sonido` (`lib.rs`, `mezcla.rs` y su prueba), `caja/pegamento/src/cia.rs` (rehecho), `multitarea.rs` y
    `lib.rs` del pegamento. También `caja/caja.h`, `motor.h`, los dos motores, `fallo_a64.h`, `trampolin_a64.c`,
    `caja/chips`, `pegamento/src/memoria.rs` y `chips.rs`, `pruebas_linux/maquina.sh`, `kernel/pruebas/arranque_virt.txt`
    y `caja_x86.txt`, y `docs/referencia/servicios.md`. No se tocó `caja_linux.c`, `plataforma_linux.c`,
    `pegamento/src/linux/*`, `compositor.rs`, `intuition/*`, `prueba.sh`, `escenas.sh` ni `compositor_falso.py`. Sin
    cambios en Emu68 (sigue en 3db7155).
  - Para amiga-en-linux: la tabla de escenas de `docs/CAJA_LINUX_LOOP.md` (pt y dopus) ya no es así; no se tocó (es suya).


Revisión de M6 (la sesión, 2026-11-29). Repetidas en `chips-fase2` (3fe89a81): `cargo test` de `caja/chips`,
`caja/sonido` y `caja/exec`; `caja/pruebas_linux/prueba.sh` (0 fallos, con `mixto.exe` en las cajas de x86 y ARM y la
muestra de Paula por el servidor de sonido, sin huecos); `make -C kernel prueba`, `arranque-virt` big-endian y
little-endian (BIEN entero los dos, el sonido también), `arranque-virt-amiga` y `caja-x86`, todo a la primera. Vista la
captura de ProTracker 4.1 con su pantalla entera. Quitado un volcado de qemu (`caja/qemu_caja-amiga_*.core`, 54 MB,
fuera de git) que quedó de la tarea. Sin comprobar, como dice la entrada: la Pi, ProTracker tocando un módulo, `VERTB`
y `PORTS` con servidores, y `Cause` desde una tarea.

- M6b a medias (papel de implementador; rama `chips-pt`, sale de `origin/main` 0efc4c16): **un reproductor de módulos
  de verdad toca por Paula, en la caja de Linux; ProTracker 4.1 todavía no**. Fuentes: el Hardware Reference Manual (el
  mapa: `$DC0000`, el reloj), el formato de los módulos de ProTracker (el de siempre, "M.K."), lo que la máquina entera
  ya leía en `$DC0000` (`maquina_comun.c`, de vAmiga) y lo medido en FS-UAE con el Kickstart 40.68 del usuario. Para
  saber qué hacen ProTracker 4.1 y HippoPlayer se leyó su código, que es público (github.com/akustikrausch/protracker4,
  github.com/koobo/HippoPlayer; no es de la ROM, ni de UAE ni de AROS). Nada de UAE, WinUAE, Amiberry ni AROS; no se
  miró dentro de ninguna ROM.
  - **El módulo de prueba** (`caja/pruebas_linux/modulo.py`, hecho aquí, va en git; el `.mod` no, se hace al probar):
    un seno y una cuadrada de 32 bytes por ciclo; cada canal (1, 2, 3, 4) toca una nota sola 4 filas y se corta con C00
    al entrar la siguiente, y después una bajada de volumen (A01) y una subida del tono (102); vuelve a empezar (D00).
    Cinco tonos (259, 327, 389, 518 y 436 Hz), 2,88 s por vuelta. `medir_modulo.py` mide una grabación: en trozos de
    20 ms, qué tono domina (Goertzel), las vueltas con los cinco en orden, los huecos y lo que dura una vuelta. Con lo
    que saca `openmpt123` del módulo, una vuelta en orden y sin huecos.
  - **ProTracker 4.1 no carga el módulo** en la caja, y no se arregló: no carga nada por argumentos, ni por ARexx, ni
    por un guion (el de pruebas de su código, `PT:autotest.txt`, no está en el ejecutable que se reparte). Solo con el
    ratón (DISK OP., dos clics en el fichero, PLAY) o el teclado. Y los dos le llegan por **su manejador de
    input.device** (`IND_ADDHANDLER`: los `IECLASS_RAWMOUSE` con el movimiento relativo, los `IECLASS_RAWKEY`), más el
    botón izquierdo leído en el CIA-A (`$BFE001`, bit 6; un millón de lecturas en 20 s) y el derecho en `POTGOR`. La
    caja apunta los manejadores pero no les pasa eventos (`pegamento/src/dispositivos.rs`: "los recibe intuition
    directamente"), así que los clics del compositor de mentira no le llegan. Hacerlo es de amiga-en-linux: intuition
    (o el compositor de la caja) tendría que dejar sacar los eventos del ratón y del teclado para pasarlos por la cadena
    de manejadores de 68k (con `ejecutar_68k`, del de más prioridad al de menos), y el botón del ratón tendría que
    llegar a los chips (el bit 6 del puerto A del CIA-A y `POTGOR`, del lado de `caja/chips`, que es de aquí). No se
    tocó intuition ni `compositor.rs`.
  - **Qué camino de sonido usaría ProTracker**: Paula. Al arrancar elige él (AHI si funciona y no está puesto en el
    controlador de Paula); en la caja su línea de estado dice "AUTO SETUP: RTG SCREEN", sin AHI. Así que, con el
    módulo cargado, tocaría por los chips del modo mixto (M6), no por el ahi.device de la caja. Sin comprobar.
  - **HippoPlayer 2.67** (Aminet, en el sistema del usuario, la escena `musica`): toca módulos por Paula y carga el
    que se le da de argumento. Caía nada más empezar (error de bus en x86; en ARM, "lee de `$DC0000`, fuera de su
    memoria"): para la semilla de su orden al azar suma cuatro palabras largas de `$DC0000`, el reloj. Ahora la página
    del reloj (`$DC0000`-`$DCFFFF`) es un hueco más (`CAJA_HUECOS` en `caja.h`, `HUECOS` en `memoria.rs`) y la contesta
    `caja_chip_leer` como un Amiga sin reloj: `$40` en las impares y 0 en las pares (lo mismo que la máquina entera), con
    los chips encendidos o no; lo escrito se pierde. En RelevoJIT, sus páginas del anfitrión (`motor_relevo.c`); en
    Emu68, el fallo y el trampolín (`en_reloj` en `fallo_a64.h`, `caja_fallo` en `motor_emu68.c`). Con eso HippoPlayer
    toca el módulo de prueba: enciende los chips, pide su temporizador del CIA y Paula da sonido a la mezcla.
  - La prueba: `caja/pruebas_linux/modulo.sh` (la lanza `maquina.sh`, tras `mixto.sh`, con las dos cajas). HippoPlayer,
    del AmigaOS del usuario (`CAJA_AMIGAOS` o `~/.cache/dash-emu/sys32mui-apps`; sin él, se salta), con el lanzador de
    las escenas (un guion propio, el módulo de argumento) y el compositor de mentira, 10 s: no cae y Paula da más de
    400.000 cuadros con sonido; con servidor de sonido, se graba una salida nula y `medir_modulo.py` tiene que oír dos
    vueltas por lo menos con los cinco tonos en orden, ningún hueco de 20 ms y la vuelta a menos de un 2 % de 2,88 s.
    - Medido: en x86, 3 vueltas en orden, de 2,880 s (otras veces 2,870 y 2,887), sin huecos; en ARM (`qemu-aarch64`),
      3 vueltas de 2,880 s, sin huecos. Unos 470.000 cuadros de Paula con sonido en 10 s, ninguno perdido.
  - **El oráculo**: `caja/pruebas_linux/modulo_oraculo.sh` (a mano, no va en `prueba.sh`): el mismo HippoPlayer con el
    mismo módulo en FS-UAE (A1200, Kickstart 40.68 del usuario), grabado de una salida nula (FS-UAE por OpenAL, con
    `PULSE_SINK`) y medido igual. 7 vueltas en orden, de 2,873 y 2,877 s (dos vueltas), sin huecos. Los lados, como en
    la caja: los canales 1 y 4 a la izquierda, 2 y 3 a la derecha (FS-UAE mezcla un poco el otro lado; la caja, nada), y
    el seno a un 70 % de la cuadrada en los dos.
  - Captura (en el scratchpad, `entrega/m6b_hippoplayer.png`): HippoPlayer en la caja de x86 con el módulo ("Dashos
    M6b", "Protracker"), el tiempo de 00:03 a 00:07. Las letras de sus botones no salen (las fuentes; de amiga-en-linux,
    como en AmigaAMP). **De ProTracker tocando no hay captura**: no carga el módulo (arriba).
  - Comprobado: `cargo test` de `caja/chips`, `caja/sonido` y `caja/exec`; `pruebas_fallo` (el decodificador y el
    trampolín, con el reloj en `en_zona`; 0 fallos); `modulo.sh` con las dos cajas; `modulo_oraculo.sh` en FS-UAE;
    `caja/pruebas_linux/prueba.sh` (0 fallos, con `modulo.sh` en las dos cajas); `make -C kernel prueba`,
    `arranque-virt` (BIEN entero, el sonido también), `arranque-virt-amiga` y `caja-x86`, todo a la primera y sin
    ningún `FALTA`.
  - No comprobado: ProTracker 4.1 tocando (no carga); ProTracker en DashOS (`arranque-virt`), pendiente: ni el sistema
    del usuario ni HippoPlayer van en la imagen, y el ratón le llegaría igual de mal; HippoPlayer en DashOS, tampoco;
    un programa que escriba en el reloj (lo escrito se pierde, sin oráculo); la Pi de verdad.
  - Ficheros de otras sesiones: ninguno de `dashos-ec` (`caja.c`, `programas.S`, `caja/Makefile`, `kernel/src/inicio.rs`,
    `kernel/Makefile` no se tocaron). De amiga-en-linux, ninguno. `caja/caja.h`, `fallo_a64.h`, los dos motores,
    `pegamento/src/chips.rs` y `memoria.rs` son de M6. `docs/referencia/servicios.md`: la línea del reloj. Sin cambios
    en Emu68 (sigue en 3db7155).

Revisión de M6b (la sesión, 2026-11-29). Repetidas en `chips-pt` (bcdb3ff2): `cargo test` de `caja/chips`, `caja/sonido`
y `caja/exec`; `caja/pruebas_linux/prueba.sh` (0 fallos, con `modulo.sh` en las cajas de x86 y ARM); `make -C kernel
prueba`, `arranque-virt`, `arranque-virt-amiga` y `caja-x86`, bien. Dos fallos sueltos en la primera pasada, ajenos a
M6b y bien al repetir: `tono.exe` de `prueba.sh` (el servidor de sonido) y, en `arranque-virt`, el explorador al cambiar el
nombre de `Home:Viaje/grande.txt`. Vista la captura de HippoPlayer con el tiempo avanzando. M6b queda a medias: falta
ProTracker, que espera a que amiga-en-linux pase los eventos del compositor a los manejadores de `input.device`
(`caja-linux-10`, acordado); luego, aquí, el botón del ratón en los chips (`PRA` del CIA-A, bit 6, y `POTGOR`).

- M6c hecho (papel de implementador; rama `chips-raton`, sale de 89ddb677, el commit de la cadena de entrada de
  amiga-en-linux; unida después con `origin/main` 985b9f9b, el PR #33, sin conflictos): **los botones del ratón en los
  chips, y ProTracker 4.1 carga y toca el módulo de prueba con clics**. Fuentes: el Hardware Reference Manual (el CIA-A,
  `POTGO` y `POTGOR`), vAmiga (`Mouse::changePotgo`: el botón baja el pin aunque esté en salida) y el código público de
  ProTracker 4 (github.com/akustikrausch/protracker4, ya usado en M6b) para saber dónde están sus botones y cómo cuenta
  el ratón. Nada de UAE, WinUAE, Amiberry ni AROS.
  - **Los botones** (`caja/chips`, `Chips::raton`): el izquierdo en `/FIR0` (PA6 del CIA-A), el derecho en `DATLY` (bit
    10 de `POTGOR`) y el central en `DATLX` (bit 8), a 0 al pulsar. En el modo mixto (`pegamento/src/chips.rs`), cada
    lectura de los chips toma los de `CajaGrafica::botones_raton()`. Con los chips apagados, el motor los enciende al
    primer acceso (M6) y la lectura llega igual.
  - **Lo que faltaba en la caja para ProTracker**, que salió al probarlo:
    - ProTracker no espera nunca: da vueltas con `SetSignal`, `AvailMem` y `DateStamp`. La caja solo atendía al
      compositor al esperar o tras dibujar, así que ni le llegaban los eventos ni se mandaba su pantalla RTG. Ahora
      (`pegamento/src/lib.rs`) se atiende también una vez por cuadro (20 ms) desde las llamadas de exec y dos.
    - Moría en el `Delay` de su primer clic ("no se puede retomar"): con la tarea dormida en `multitarea::siguiente`,
      la caja corre con su pila las interrupciones de Paula (M6); una de ellas despertaba a otra tarea suya de más
      prioridad, la caja cedía y guardaba otra vez la tarea, encima del contexto de su espera. Ahora una tarea
      "prestada" (con su contexto guardado) no cede (`multitarea::prestada` y `puede_ceder`, también en el turno por
      reloj).
    - `ExNext` daba el mismo fichero sin fin: ProTracker le quita el "mod." a `fib_FileName` entre dos llamadas, y la
      caja miraba ese nombre para saber si se había borrado la entrada anterior. Ahora `caja/dos` recuerda lo que dio
      en cada FIB (prueba nueva en `dos/tests/cerrojos.rs`).
  - **Cómo se le hace clic** (`caja/pruebas_linux/protracker.sh`): ProTracker lleva su puntero sumando lo que se
    mueve (su manejador de input.device) y cuenta la vertical al doble (su pantalla nativa es de 256 líneas, a 112 de
    arriba en la de 640x480): el botón de la línea L de la imagen está en la Y 2 * (L - 112). Primero el ratón a la
    esquina y al (0, 0), para que su puntero empiece ahí. Su ruta de módulos es `ST-00:MODULES`: el guion asigna
    `ST-00:` al cajón de la prueba. Abre el fichero con el nombre que enseña, en mayúsculas (`MOD.M6C`), y `Linux:`
    distingue mayúsculas: el módulo se guarda así.
  - Las pruebas: `raton.exe` en `mixto.sh` (con las dos cajas, sin el sistema del usuario: sin esperar nunca, con un
    clic del compositor de mentira ve el izquierdo pulsado y suelto, y sin clic ninguno; sin oráculo, en FS-UAE no hay
    quien haga el clic) y `protracker.sh` en `maquina.sh` (con las dos cajas; sin ProTracker 4.1 del usuario, se
    salta): DISK OP., READ DIR, dos clics en el fichero, MAIN MENU y PLAY; la grabación, con `medir_modulo.py`.
    - Medido: en x86, 4 vueltas en orden de 2,880 s en 12,8 s, sin huecos, 691.405 cuadros de Paula con sonido; en
      ARM (`qemu-aarch64`), 4 vueltas de 2,880 s en 12,7 s, sin huecos, 676.758 cuadros.
  - Captura (scratchpad, `entrega/m6c_protracker.png`): ProTracker tocando "DASHOS M6B", el patrón en la fila 11 a los
    4 s y en la 21 a los 8 s.
  - Comprobado (tras unir `origin/main`): `cargo test` de `caja/chips`, `caja/sonido`, `caja/exec` y `caja/dos`;
    `caja/pruebas_linux/prueba.sh` (152 BIEN, 0 fallos, con `raton.exe`, `modulo.sh` y `protracker.sh` en las cajas de
    x86 y ARM); `make -C kernel prueba` y `caja-x86`, bien a la primera; `arranque-virt`, bien al repetir: la primera
    vez falló una prueba del servicio de RAM del kernel (`[ram] Ana: avisos hostiles`, llegaron 16 timbres de 63), que no
    pasa por la caja.
  - No comprobado: ProTracker en DashOS (`arranque-virt`; ni el sistema del usuario ni ProTracker van en la imagen) y
    `raton.exe` en la caja de DashOS (no hay quien haga el clic en esas pruebas); los botones derecho y central con un
    ratón de verdad (el compositor de mentira solo hace clics del izquierdo; los dos, solo en `cargo test`); la Pi.
  - Para amiga-en-linux (sin tocar): `Linux:` distingue mayúsculas, y los programas del Amiga no (ProTracker abre
    `MOD.M6C` para `mod.m6c`); `multitarea::siguiente` atiende BOOPSI con la anfitriona pero no mira
    `entrada_pendiente` (la cadena de entrada espera a la siguiente llamada nativa).
  - Ficheros de otras sesiones: `caja/pegamento/src/lib.rs` (el `atender` de cada cuadro al final de `llamada` y
    `puede_ceder` en sus tres cambios de tarea), `caja/pegamento/src/multitarea.rs` (`prestada`, `puede_ceder`, el
    turno por reloj), `caja/dos/src/cerrojos.rs`, `caja/dos/src/lib.rs` y `caja/dos/tests/cerrojos.rs` (`ExNext`),
    `caja/pruebas68k/Makefile` (`raton.exe`). De amiga-en-linux, ninguno de los suyos (`caja_linux.c`,
    `plataforma_linux.c`, `pegamento/src/linux/*`, `compositor.rs`, `intuition/*`, `prueba.sh`, `escenas.sh`,
    `compositor_falso.py`, `pt.txt`). Sin cambios en Emu68 (sigue en 3db7155).

- M7 hecho (papel de implementador, sala limpia; rama `chips-m7`, sale de `origin/main` 2689b2fe): **la ROM de la
  máquina entera, elegida en Ajustes** (lo pidió el usuario). Fuentes: este fichero, `docs/referencia/servicios.md`
  (archivos, selector, caja Amiga), S36 y S4b (`ENVARC:`), y el código de M4b, M5, del centro y del fondo. Ninguna ROM de
  otros se miró ni entró en git: solo la de la ventana (`ventana.bin`, nuestra).
  - El ajuste (decisión): `ENVARC:Amiga/maquina`, texto `clave = valor` (`usuario/src/rom_amiga.rs`, con sus pruebas de PC).
    `kickstart = Home:Amiga/ROM/kick40068.A1200` elige esa ROM; sin el fichero, sin la clave, vacía o `aros`, la de AROS. Un
    camino sin volumen, con `..` o con letras de control no vale y queda AROS. La ROM solo se mide: 256 KB, 512 KB o 1 MB.
  - La máquina: `caja-maquina` tiene ahora el canal "archivos" (en `arranque-virt` y en la imagen de la ventana) y su
    ficha en `inicio` (`FICHAS`: de Ana, sin derechos, encerrada en `C`; `RAICES_DE_MAS`: el disco solo para leer en la
    raíz 1). En `cargar_rom` (`maquina_comun.c`), si la ROM es la de la imagen ("llave:..."), antes pregunta a
    `pegamento/src/maquina_rom.rs`: lee el ajuste por el servicio de archivos, abre la ROM, mira su tipo y lo que mide, y la
    lee en la memoria del Amiga. Lo dice en "maquina: ROM: ...": la elegida, "sin ROM elegida en Ajustes", "ya no está",
    "mide X", "no es un fichero". Con una elegida, `--pares` y `--espera-disco` (que son de AROS, puestos por `caja.c`) no se
    miran, y lo dice. Sin tocar `caja.c`: la línea "la ROM de AROS de la imagen" que escribe antes sigue saliendo.
  - Los nombres (decisión, provisional): a `caja-maquina` la lanza `inicio`, sin sesión ni tabla de `sesiones`. Usa una
    fija: `Home:` es su raíz 0 (`C`, el `Home:` provisional de lo que lanza `inicio`, como el Workbench o el fondo), `SYS:`
    la 1, y `ENVARC:` es `Home:Prefs/Env-Archive` sobre `SYS:Prefs/Env-Archive`. Cuando la lance `sesiones` como la persona,
    irá por su tabla y su `ENVARC:` de verdad (su volumen cifrado).
  - Ajustes (decisión): una categoría nueva, "Caja Amiga" (la última, para no mover las del guion de la prueba), en
    `centro.rs`. Filas: la ROM en uso (con lo que mide, o "ya no está: va la de AROS"), "Elegir ROM… (en Home:Amiga/ROM)",
    "Usar AROS" y, tras elegir, los ficheros de `Home:Amiga/ROM` con lo que miden (los que no miden lo de una ROM salen,
    pero no se eligen). Elegir una vuelve a medirla y escribe su camino; "Usar AROS" quita la clave; lo demás del fichero
    (comentarios, otras claves) se queda. No usa el selector de ficheros: da la asa y el nombre, nunca el camino (S6b), y
    el ajuste es un camino; se hizo como los fondos de Apariencia, una lista de un cajón. El centro escribe el ajuste en su
    raíz 0 (`C/Prefs/Env-Archive/Amiga/maquina`, el mismo sitio que lee la máquina), no por `ENV:` y `GUARDAR_ENV` de
    `sesiones`, que lo dejarían en el volumen de Ana, donde la máquina de hoy no llega. Los textos nuevos, en el catálogo
    (`locale/centro.cd` y el inglés).
  - La prueba (`make arranque-virt-amiga`): la imagen de la ventana lleva ahora `nvme` y `archivos`, y tres vueltas, cada
    una con un disco pequeño de `tools/disco_rom_amiga.py` (la ROM de la ventana rellena hasta 256 KB en
    `C/Amiga/ROM/ventana.rom`). Sin ajuste: AROS como en M5, con sus huellas y la captura. Con `kickstart =
    Home:Amiga/ROM/ventana.rom`: la ventana pinta la escena C (la de los cuadros 300 a 449) con la huella de FS-UAE de
    `maquina.sh` (39dc328fb280689d) en los cuadros 350 a 396 y en lo que queda en la ventana, y `captura_maquina.py` la ve
    igual en la captura de QEMU (`target/amiga-ventana-rom.png`). Con una que ya no está: lo dice y va AROS entera.
  - Capturas: Ajustes > Caja Amiga con la ROM elegida (y antes, con AROS), con la imagen de usar y un guion de un momento
    (fuera de git: entra Ana, botón derecho en la barra, a Caja Amiga, "Elegir ROM…" y la ROM); y la ventana de la máquina
    con la ROM de la ventana. El centro dijo "ENVARC:Amiga/maquina (Home:Prefs/Env-Archive/Amiga/maquina): 0, 287 bytes".
  - Comprobado: las pruebas de PC de `rom_amiga.rs` (4); `cargo test` de `caja/chips`; `make -C kernel arranque-virt-amiga`
    (las tres vueltas y las dos capturas, BIEN a la primera); la captura de Ajustes (elegir y guardar, en la imagen de usar).
    Después, con el commit a1ea903d: `caja/pruebas_linux/prueba.sh` (0 fallos), `make -C kernel prueba`, `arranque-virt`
    (BIEN entero a la primera, ningún `FALTA`; su `caja-maquina` dice "sin ROM elegida en Ajustes" y sigue con AROS como
    antes) y `caja-x86` (BIEN).
  - No comprobado: la máquina con un Kickstart de verdad elegido en Ajustes (no hay uno en la imagen de prueba, y no se
    mira ninguno ajeno); una ROM de 512 KB o de 1 MB elegida (el código es el de `--maquina`, ya probado con esas); que la
    ROM elegida en la imagen de usar llegue a una máquina (en esa imagen no hay `caja-maquina`); la Pi de verdad.
  - Ficheros de otras sesiones: de `dashos-ec`, `kernel/src/inicio.rs` (el canal "archivos" de `caja-maquina` en las dos
    listas, y `nvme` y `archivos` en la de `ventana_amiga`) y `kernel/Makefile` (solo `arranque-virt-amiga`). No se tocó
    `caja/caja.c`, `programas.S` ni `caja/Makefile`. Nada de `amiga-en-linux`. Ajustes (`centro.rs`, no lo lleva ninguna
    sesión ahora): la categoría nueva y sus funciones, sin tocar las demás. También `usuario/src/bin/inicio.rs` (la ficha),
    `docs/referencia/servicios.md` y los catálogos. Sin cambios en Emu68.

Revisión de M7 (la sesión, 2026-11-29). Unido `origin/main` (985b9f9b, con el PR #33) en `chips-m7` (53ff0b48), sin
conflictos. Repetidas sobre la unión: `cargo test` de `caja/chips`; `caja/pruebas_linux/prueba.sh` (0 fallos); `make -C
kernel prueba`, `arranque-virt` (BIEN entero), `arranque-virt-amiga` (las tres vueltas: AROS sin ajuste, `ventana.rom`
elegida con su huella, y la ROM que falta) y `caja-x86`, todo a la primera. Vistas las capturas de Ajustes con la ROM
elegida y de la ventana con la escena de `ventana.bin`. Vale lo provisional: Ajustes escribe en `C/Prefs/Env-Archive`
hasta que `sesiones` lance la máquina como la persona. Ajustes sale cortado por la derecha a 800x600, ya pasaba antes.

Revisión de M6c (la sesión, 2026-11-29). Unido `origin/main` (983c589b, con M7 y el #34) en `chips-raton` (e5417392); solo
chocó esta bitácora (quedan las dos entradas). Repetidas sobre la unión: `cargo test` de `caja/chips`, `caja/sonido`,
`caja/exec` y `caja/dos`; `caja/pruebas_linux/prueba.sh` (0 fallos al repetir `protracker.sh` en la caja de ARM, que
falló una vez por el sonido con otro ProTracker abierto en el escritorio y `qemu-aarch64` cargado; a la segunda, 4 vueltas
en orden y 0 huecos); `make -C kernel prueba`, `arranque-virt`, `arranque-virt-amiga` y `caja-x86`, bien. Vista la
captura del patrón avanzando. En niri, a mano: ProTracker salía gris porque faltaba `AttemptLockLayerRom`; con el
arreglo de amiga-en-linux (`caja-linux-11`, 15a61cc0) pinta su pantalla entera. Sin comprobar en niri que suene con
clics de verdad.

### 2026-12-02

- N1 hecho (rama `chips-fase3`, unida en la limpieza de pendientes): la unidad DF0 con disco, la pista en MFM desde
  el ADF (`caja/chips/src/mfm.rs`) y el controlador de disco de Paula con el DMA de Agnus (`caja/chips/src/disco.rs`),
  solo lectura; `--df0 <fichero.adf>`. Los ADF propios, de `tools/adf_propio.py`; la prueba, `disco.sh`, contra FS-UAE.
  La pantalla de AROS con el ADF de datos tiene animación: en vez de tres cuadros contra una huella (fallaba según
  cayera), 200 cuadros y por lo menos 15 la de FS-UAE (salen 26 con el JIT y 32 con el intérprete).
  `prueba.sh` con las dos cajas: 177 BIEN y 0 fallos. Siguen N2 a N5.
