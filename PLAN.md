# DashOS: plan

Nombre elegido por el usuario el 2026-11-03. Antes se llamó Amigo, de forma provisional.

## Qué es

DashOS es un sistema operativo propio para placas ARM. Implementa la API de AmigaOS 3.1 de forma nativa en ARM.
Los programas 68k del sistema se ejecutan sin emular un Amiga entero. Un JIT traduce su código a ARM, y sus llamadas a
las bibliotecas van a las versiones nativas. Es la idea de Petunia en AmigaOS 4 y de Trance en MorphOS.

Los juegos y demos que tocan el chipset directamente también son objetivo (usuario, 2026-11-08): DashOS imita
los chips del Amiga (Paula, Blitter, Copper, Denise, Agnus, CIA) con código propio, sin depender de Amiberry.
Petunia no los ejecuta; DashOS sí.

## Decisiones tomadas

Estas decisiones son del usuario, del 2026-11-03.

- **Placas.** La primera placa real es la Raspberry Pi 4. La Pi 3 también es placa soportada (usuario, 2026-11-05). La Pi 5 viene después y sería lo más redondo. Más
  adelante, otras placas como las Orange Pi. Mientras no haya una Pi 4, se desarrolla en QEMU `raspi4b`.
- **THEA1200 como placa candidata** (usuario, 2026-11-05). Es la réplica del Amiga 1200 de Retro Games: tamaño real,
  teclado de verdad, unos 190 euros, a la venta el 4 de diciembre de 2026. Por dentro, un ARM de 64 bits con Linux y
  Amiberry (A1200 con Workbench 3.1). Retro Games no ha publicado el chip; el A500 Mini lleva un Allwinner H6 (cuatro
  Cortex-A53, 512 MB) y se espera ese o uno algo mejor (sin confirmar). Encaja por dos lados:
  - Sin DashOS: lo que emula es el Amiga con el que se prueba Dash (A1200, 3.1, Amiberry), así que los programas de
    Dash y Forja deberían ir tal cual. Comprobarlo en cuanto haya una.
  - Con DashOS en lugar de su Linux: si es Allwinner, Linux lo soporta sin el fabricante y hay documentación abierta;
    U-Boot da UEFI en esos chips (el camino de "otros ordenadores ARM"); 512 MB llegan para la meta de menos de
    128 MB en reposo; el Cortex-A53 admite big-endian, así que la caja Amiga va sin dar la vuelta a los bytes.
    Faltaría saber si el arranque está cerrado, y escribir sus controladores (HDMI, USB, tarjeta o eMMC).
  Se decide tras el 4 de diciembre, con el chip conocido y una máquina abierta. Un Cortex-A53 es de la clase de la
  Pi 3, que pasa a placa soportada (usuario, 2026-11-05): lo que se haga para ella (controlador de interrupciones,
  metas medidas en un A53, 1 GB) prepara el THEA1200.
- **THEA500 Mini como placa candidata** (usuario, 2026-11-07). Allwinner H6, 512 MB, 256 MB de NAND, ya a la venta.
  Se arranca por FEL (USB) sin tocar su NAND, y U-Boot de mainline da UEFI en el H6: vale el cargador de la fase U.
  Adelanta el THEA1200. Análisis y primer paso en `docs/diseño/placa-thea500-mini.md`.
- **Otros ordenadores ARM** (usuario, 2026-11-04). El objetivo es que DashOS corra en ordenadores ARM en general, no
  solo en placas: también en los Mac con Apple Silicon y en los portátiles ARM nuevos. Arrancando DashOS
  directamente, sin otro sistema debajo: el usuario descarta la máquina virtual. El primer paso común es arrancar por
  UEFI, con la pantalla que deja el firmware (GOP) y los controladores estándar donde los haya (USB xHCI, NVMe). Eso
  vale para muchas placas ARM y para los portátiles con Snapdragon; en los Mac, el arranque de Asahi Linux (m1n1 y
  U-Boot) da UEFI. Después vienen los controladores de cada máquina (GPU, Wi-Fi, sonido, teclado y panel táctil de
  los portátiles), que es lo caro: en Apple y Qualcomm no hay documentación oficial. Asahi Linux lleva desde 2021
  con los Mac.
  Se desarrolla en QEMU (usuario, 2026-11-04), porque no se puede comprar todo el hardware: la máquina `virt` con el
  firmware UEFI de EDK2 (instalado en `/usr/share/edk2/aarch64/`), la pantalla del firmware (`ramfb` o
  `virtio-gpu`), `qemu-xhci` y `nvme` cubren lo común a todas. El modo del JIT que da la vuelta a los bytes también
  se prueba ahí. Para los controladores propios de cada máquina y para medir hace falta la máquina de verdad: una o
  dos, al final.
- **Caja Amiga sin big-endian** (usuario, 2026-11-04). Los procesadores de Apple no tienen big-endian en EL0, ni en una
  máquina virtual. Para que la caja Amiga corra ahí, el JIT necesita un modo que dé la vuelta a los bytes en cada
  acceso a la memoria del 68k, en una CPU little-endian. En las CPU que sí tienen big-endian, la caja sigue como
  está.
- **Sistema moderno.** Tiene protección de memoria y usa todos los núcleos de la CPU.
- **Planificador** (usuario, 2026-11-03; `docs/diseño/S2-planificador.md`): clase de plazos para compositor, entrada
  y audio, y clase justa para el resto. Dentro de la caja Amiga, prioridad estricta como en exec. Perfil de energía
  por defecto: responder.
- **Matar siempre funciona** (usuario, 2026-11-03). Cualquier proceso se puede matar, y las señales de terminar se
  cumplen siempre, no como en AmigaOS. Dentro de la caja, exec apunta el dueño de cada recurso para poder matar una
  tarea 68k suelta.
- **Memoria** (usuario, 2026-11-03; `docs/diseño/S3-memoria.md`): sin intercambio a disco por defecto, solo memoria
  comprimida con LZ4; sin prometer de más (la petición falla al momento, no hay OOM killer); Enforcer integrado en
  la caja Amiga, siempre activo y con avisos a un registro.
- **API nativa** (usuario, 2026-11-03; `docs/diseño/S11-api.md`): conceptos del Amiga sobre capacidades, de 64
  bits, con POSIX al lado. La API Amiga de 32 bits solo vive en la caja.
- **Kits de interfaz** (usuario, 2026-11-03): un motor nativo con el modelo de MUI, y las caras de ReAction y
  GadTools encima, para que funcionen todos los programas. GTK y Qt en la caja Linux desde el principio, y en nativo
  más adelante.
- **Aspecto: Material Design** (usuario, 2026-11-03). El kit sigue el modelo de Magic User Interface y se dibuja
  con Material 3, con colores sacados del fondo de pantalla. Tema "Amiga clásico" como opción.
- **Escritorio** (usuario, 2026-11-03; `docs/diseño/S10-escritorio.md`): tan moderno como DMS, pero nativo, sin
  Quickshell; la pantalla de bloqueo la lleva el compositor. Mosaico y ventanas flotantes a la vez, de forma natural:
  arrastrar saca una ventana del mosaico y la devuelve. Personalización completa (colores del fondo, fondos de
  vídeo, barra editable, temas como paquetes, módulos de terceros en Dash) con Prefs de Usar, Guardar y Cancelar.
- **Controladores** (usuario, 2026-11-03; `docs/diseño/S12-controladores.md`): lo no documentado se hace en sala
  limpia (una sesión lee Linux y escribe la especificación, otra escribe el controlador); se acepta el firmware
  cerrado del Wi-Fi; la Pi 4 se compra al terminar la fase Base en QEMU.
- **Dash en los dos sistemas** (usuario, 2026-11-03): el mismo programa Dash compila para AmigaOS 3.x (hunks 68k)
  y para DashOS (ELF AArch64: little-endian lo nativo, big-endian las bibliotecas de la caja). Cada builtin necesita su versión para DashOS; es trabajo de las sesiones
  de Dash.
- **Cada proceso tiene su PID** (usuario, 2026-11-03), un número que lo identifica, como en Linux. Saber el PID no da
  poder sobre el proceso: para matarlo hay que ser su dueño o administrador, como en Linux.
- **Usuarios, grupos, propietarios y permisos como en Linux** (usuario, 2026-11-03). Ficheros y procesos tienen dueño
  y grupo, y permisos de lectura, escritura y ejecución. Por debajo, el kernel sigue usando capacidades (S1): los
  permisos de Linux deciden qué capacidades recibe cada proceso.
- **La organización del sistema es la de AmigaOS** (usuario, 2026-11-03): volúmenes y cajones (drawers),
  asignaciones (assigns), `C:`, `S:`, `L:`, `LIBS:`, `DEVS:`, `FONTS:`, `LOCALE:`, `ENV:` y `ENVARC:`, Prefs,
  monitores en `DEVS:Monitors`, dispositivos, catálogos de idioma, iconos y Workbench. Se hace igual que en AmigaOS.
- **Kernel propio.** No hay Linux debajo. Es un micronúcleo pragmático con capacidades (usuario, 2026-11-03;
  `docs/diseño/S1-kernel.md`).
- **Little-endian lo nativo, big-endian solo la caja Amiga** (usuario, 2026-11-03 por la tarde; antes era todo
  big-endian). Los programas 68k leen y escriben a mano las estructuras del sistema, así que la caja (el JIT y sus
  bibliotecas nativas) guarda sus datos en el orden del 68k. Todo lo demás (aplicaciones, controladores, escritorio,
  Mesa) es little-endian, como el resto del mundo ARM: hay CPU que no admiten big-endian en EL0 (las de Apple) y el
  software de ARM da por hecho little-endian. El kernel elige el orden de cada proceso al cambiar de hilo
  (`SCTLR_EL1.E0E`, C30). El propio kernel es little-endian desde C33 (S16, A).
- **Punteros de 32 bits en las estructuras compartidas.** Todo lo que ve un programa 68k vive en los primeros 4 GB.
- **Emu68 como base del JIT.** El arranque y el kernel son propios. Se explica en la sección de Emu68.
- **Lenguajes.** El kernel, en Rust. El JIT, en C: es el de Emu68 y no se reescribe. Las bibliotecas Amiga, las
  aplicaciones y las pruebas del oráculo, en Dash. Ensamblador AArch64 solo donde no hay otro remedio: entrada del
  arranque, tabla de excepciones y cambio de contexto. Python para las herramientas.
- **Dash como lenguaje del sistema que ve el usuario.** Las bibliotecas nativas se escriben en Dash. Para eso dashc
  necesita un backend nuevo. Dash no entra en el kernel.
- **Licencia MPL-2.0** para el código propio de DashOS, la misma de Emu68 (usuario, 2026-11-03). Texto en `LICENSE`.
- **La API se reimplementa, no se copia.** AROS sirve de referencia, y la ingeniería inversa del Kickstart 3.1 cubre
  lo que no está documentado.

## Moderno y compatible a la vez

La API de AmigaOS 3 choca con la protección de memoria y con varios núcleos:

- Los programas se pasan mensajes con punteros a su propia memoria. Cualquier programa puede leer la memoria de otro.
- Los programas leen y escriben a mano las estructuras del sistema.
- `Forbid()` y `Disable()` paran el resto del sistema para que un programa trabaje solo. Esto da por hecho que hay
  un único núcleo.

Si el sistema protege la memoria de cada programa 68k, muchos programas fallan. MorphOS y AmigaOS 4 no lo han
resuelto en veinte años.

La salida es separar dos mundos, como hizo MorphOS con su ABox o Mac OS X con el entorno Classic:

- **El kernel de DashOS es moderno.** Cada proceso tiene su memoria protegida, y el planificador reparte los
  procesos entre todos los núcleos.
- **La caja Amiga es un proceso más.** Dentro de la caja, todos los programas 68k y las bibliotecas Amiga comparten la
  memoria, como en un Amiga. `Forbid()` es un cerrojo de la caja y no para el resto del sistema.

Así un programa 68k que falla tira la caja, pero no el sistema. Al principio la caja usa un solo núcleo. Más tarde
puede repartir sus tareas entre varios núcleos con un cerrojo grande, como hizo Linux en sus primeras versiones con
varios procesadores.

Decidido por el usuario (2026-11-03): los programas nativos usan una API moderna con conceptos del Amiga, fuera de la
caja (S11).

## Recomendaciones aceptadas en bloque (usuario, 2026-11-03)

El usuario dijo "vale todo" a las preguntas que dejó el bucle de diseño. Cada línea es la pregunta y, en negrita,
lo que queda decidido. El detalle está en el documento de cada tarea, en `docs/diseño/`.

- (S0) ¿Valen las metas de `docs/diseño/S0-principios.md`? Sobre todo arranque en menos de 5 s y memoria en reposo por debajo de 128 MB. **esas.**
- (S0) ¿La Pi 3 entra como placa soportada? **no; solo como placa de pruebas si sale barato.**
  **Cambiada** (usuario, 2026-11-05): **la Pi 3 pasa a placa soportada**, por el THEA1200, de la misma clase de CPU
  (Cortex-A53). Ver "THEA1200 como placa candidata" y `docs/diseño/S0-principios.md`, pregunta 2.
- (S4) ¿Adornos de ventana Amiga por dentro y borde de DashOS por fuera, o todo Amiga? **Amiga por dentro, DashOS por fuera.**
- (S4) ¿Cargar bibliotecas de la ROM de Kickstart del usuario mientras falten las nativas? **sí.**
- (S4) ¿Amiberry empaquetado como aplicación para lo que toca el chipset? **sí.** Cambiado el 2026-11-08: chips propios, sin Amiberry.
- (S4b) ¿Nombre del volumen de paquetes: `Paquetes:`, `Programas:` o `Apps:`? **`Paquetes:`.**
- (S4b) ¿Sin distinguir mayúsculas en todo el sistema, con volúmenes que sí distinguen a petición? **sí.** Cambiado
  por el usuario el 2026-11-08 (FS6): una marca por carpeta, como el casefold de ext4. La raíz y lo que cuelga de
  ella no distinguen; la caja Linux parte de una carpeta que sí distingue. Hecho en DashFS 2.
- (S4b) ¿Preferencias compartidas con la caja en IFF, y las solo de DashOS en texto? **sí.**
- (S5) ¿Partir de RedoxFS o diseñar uno propio? **RedoxFS, con rama propia.**
- (S5) ¿Cajón de cada usuario cifrado de serie con su contraseña (Adiantum en la Pi 4)? **sí.**
- (S5) ¿Instantáneas automáticas del cajón del usuario cada hora? **sí.**
- (S6) ¿Sin superusuario: administradores que confirman con contraseña, y `SYS:` intocable salvo actualizaciones? **sí.**
- (S6) ¿Permisos por aplicación preguntados en el primer uso? **sí.**
- (S6) ¿Arranque verificado de la Pi 4 solo como opción documentada (es irreversible)? **sí.**
- (S7) ¿Orden: biblioteca POSIX nativa (relibc), después caja Linux en máquina virtual, y capa de llamadas solo si hace falta? **sí.**
- (S7) ¿Distribución de la caja Linux: Arch Linux ARM o Debian? **Arch Linux ARM.**
- (S7) ¿Caja Linux solo desde 4 GB de RAM? **sí.**
- (S8) ¿Nombre de la orden de paquetes? **`Paq`.**
- (S8) ¿Sistema base como imagen firmada y paquetes por encima, como Silverblue? **sí.**
- (S8) ¿Hangar como catálogo encima de `Paq`, con una arquitectura de DashOS en su catálogo? **sí (se decide en el proyecto Hangar).**
- (S9) ¿Gráficos por fases: pantalla del firmware, controlador propio del HVS y HDMI, y la GPU al final? **sí.**
- (S9) ¿Wayland como protocolo propio del compositor, sobre canales de DashOS? **sí.**
- (S10) ¿Escritorios virtuales como "pantallas" del Amiga, con el gesto de arrastrar? **sí.**
- (S10) ¿Menús del programa en la barra de la pantalla con el botón derecho? **sí.**
- (S13) ¿smoltcp como pila de red, mejorándola si hace falta? **sí.**
- (S13) ¿DNS cifrado de serie o como opción? **como opción.**
- (S13) ¿`amissl.library` nativa sobre rustls después de la primera versión? **sí.**
- (S14) ¿A/B del firmware para kernel e imagen de arranque, y `SYS:` por instantáneas, probados juntos con `tryboot`? **sí.**
- (S14) ¿Menú de arranque temprano a lo Amiga, y con qué tecla? **sí, barra espaciadora o los dos botones.**
- (S14) ¿Pantalla de entrada siempre (el cajón va cifrado)? **sí.**
- (S15) ¿Este orden, con la primera versión en H8 y la caja Linux en la 0.2? **sí.**
- (S15) ¿Arrancar ya la línea de análisis de la sala limpia, empezando por exec? **sí, empezando por exec y por el vídeo y la GPU.**
- (S15) ¿Avisar ya a las sesiones de Dash del backend ARM? **sí, avisar ya.**

## Las piezas

### Emu68

El repositorio es `michalsc/Emu68`, con licencia MPL-2.0. Se comprobó el 2026-11-03:

- Compila con `-mbig-endian` para AArch64.
- Tiene los objetivos `raspi64`, `pbpro`, `rockpro64` y `virt`. El objetivo `virt` es la máquina virtual de QEMU.
- Trae arranque, MMU, interrupciones, árbol de dispositivos, un gestor de memoria (TLSF) y cargadores de hunk y ELF.

Hoy Emu68 hace de CPU 68k completa: carga una ROM y ejecuta el sistema entero. En DashOS el reparto es el contrario.
Nuestro exec nativo es el sistema, y Emu68 es el motor que ejecuta las tareas 68k. Eso pide tres cambios:

1. **Llamadas a bibliotecas.** En el Amiga, cada entrada de la tabla de saltos es un `JMP`. En las bibliotecas
   nativas, la entrada lleva un código de operación reservado. El JIT lo reconoce y llama a la función nativa con los
   registros 68k.
2. **Varias tareas.** Emu68 da por hecho una sola CPU 68k. DashOS necesita un estado de CPU por tarea, y que el
   planificador nativo los cambie. Falta medir cuánto depende el JIT de un estado global.
3. **Sin chipset.** Se quita PiStorm y todo acceso a los chips del Amiga.

La MPL obliga por fichero. Lo que se cambie dentro de los ficheros de Emu68 sigue siendo MPL y se publica. El código
de DashOS, en ficheros propios, lleva también MPL-2.0 (decisión del usuario, 2026-11-03).

#### Lo que dio la primera prueba (2026-11-03)

- Emu68 compila para `virt` con las toolchains de Bootlin, después de un parche de 27 líneas en
  `patches/emu68/`. El objetivo `virt` estaba abandonado: le faltaban símbolos para enlazar.
- En QEMU arranca, pero se queda esperando a los núcleos 1, 2 y 3. Los despierta con el método de la Raspberry Pi,
  que escribe una dirección en una tabla de memoria fija. QEMU `virt` usa otro método, PSCI. Tampoco saca nada por
  el puerto serie. No se siguió depurando, por lo que dice el punto siguiente.
- Para Raspberry Pi (`raspi64`) compila con el mismo parche, y **arranca en QEMU `raspi4b` en big-endian**. Despierta
  los cuatro núcleos, encuentra el controlador de interrupciones (GICv2) y pide la pantalla al firmware. El registro
  está en `docs/arranque-emu68-qemu-raspi4b.log`. Se para al preparar las cachés del JIT, seguramente porque no tiene
  ROM que cargar; no se investigó.
- **Emu68 no tiene soporte para la Pi 5.** No aparece el chip BCM2712 en su código.
- Su arranque está hecho para un único programa que ocupa toda la máquina. No tiene procesos ni protección de memoria.

Conclusión: el arranque, la MMU, los núcleos y los controladores son de DashOS. De Emu68 se aprovecha el JIT: los
ficheros `M68k_*.c`, `RegisterAllocator64.c` y lo que necesiten.

#### El JIT separado (2026-11-03)

`jit-host/` compila solo el traductor de Emu68 como programa de Linux AArch64 big-endian, sin libc, y lo ejecuta en
shiva con `qemu-aarch64_be` (`make -C jit-host run`). Ejecuta un programa 68k que suma de 1 a 100.000 y lo comprueba.
Funciona: unas 300.000 instrucciones 68k traducidas, con el resultado correcto.

Lo que el JIT necesita de fuera es poco, y nada es del hardware de la Pi:

- Salida de texto: `kprintf` y `vkprintf`.
- Variables globales: `__m68k_state`, `debug_not_implemented` y `dcache_mask_bits`.
- Guardar y cargar el estado 68k en los registros ARM: `M68K_LoadContext` y `M68K_SaveContext`. Están copiados en
  `jit-host/emu68_context.c`, que sigue siendo MPL.
- El desensamblador, que se deja vacío.
- Dos montones de memoria con TLSF: uno general y otro para el código traducido.
- La memoria del código traducido, proyectada dos veces: se escribe en una dirección y se ejecuta en la misma con el
  bit 36 puesto. En el kernel serán dos entradas de MMU.

Lo que esto dice para DashOS:

- **El estado de una tarea 68k son los registros ARM.** Los registros del 68k viven fijos en x13-x29 y en v19-v26.
  Cambiar de tarea 68k es guardar y cargar registros, como con cualquier hilo. No hay un estado global escondido.
- **La caché de traducciones sí es global.** Todas las tareas de la caja la comparten, y con varios núcleos necesitará
  cerrojos.
- **Las direcciones 68k son direcciones reales del proceso.** La caja tiene que poner su memoria en los primeros 4 GB.
- **Emu68 da por hecho que la dirección 0 es memoria válida.** `M68K_InitializeCache` escribe a través de
  `__m68k_state` antes de que `M68K_StartEmu` le dé valor. En el banco de pruebas se le da valor antes.
- **`MainLoop` vuelve cuando el PC del 68k llega a 0.** Así termina el programa de prueba, con un `rts`.

Falta por probar: llamar a una función nativa desde el código 68k, varias tareas, excepciones y la FPU. Ojo: QEMU de
usuario no ve que se reescribe código a través de la otra dirección. Si el JIT reutiliza memoria, QEMU puede ejecutar
traducciones viejas. En hardware real no pasa, porque el JIT limpia las cachés.

### Dash

Dash vive en `~/Projects/FreeMEMLang`. Hoy dashc genera hunks 68k. DashOS le pide tres cosas:

1. **Un backend AArch64 en los dos órdenes, con punteros de 32 bits en las estructuras del Amiga.** GCC apenas lo soporta: su modo ILP32 está abandonado.
   Con dashc no se depende de eso.
2. **Un modo sin sistema debajo.** Hoy el runtime de Dash pide la memoria a exec. En DashOS, exec es lo que se escribe.
3. **Puentes 68k a nativo generados.** Se generan a partir de los ficheros `.fd` y `.sfd`. Cada puente pasa los
   argumentos de los registros 68k, como `d0` o `a1`, a la convención de llamada de ARM.

Los cambios en Dash los hacen las sesiones de Dash, con sus pruebas en las dos líneas (dashc y dash1).

### La API

Los nombres, los desplazamientos de cada función (LVO) y las estructuras salen del NDK 3.2. Hyperion lo publica
gratis.

AROS sirve para entender la API, no para copiarla. Su licencia es la APL.

El comportamiento no documentado se saca del Kickstart 3.1. Ejemplos: los efectos secundarios, los registros que se
conservan y los campos privados que usan los programas reales.

## Ingeniería inversa en sala limpia

En la UE se puede hacer ingeniería inversa para lograr interoperabilidad. Lo permite el artículo 6 de la directiva
2009/24/CE. No se puede copiar el código de la ROM ni traducirlo línea a línea. Esto no es consejo legal.

El trabajo se reparte en dos papeles que no se mezclan:

- **El analista** lee el desensamblado del Kickstart 3.1 con Ghidra. Escribe la especificación de cada función en
  prosa, en `docs/spec/`, y las pruebas del oráculo.
- **El implementador** no ve nunca el desensamblado. Trabaja solo con la especificación y las pruebas.

Cada papel es una sesión distinta. Las especificaciones quedan en el repositorio como registro de cómo se hizo.

## El oráculo

`tools/emu_run.py` de Dash ejecuta programas en FS-UAE con el Kickstart 3.1 real y devuelve su salida. Eso es el
oráculo.

1. Se escribe en Dash un programa que prueba una función. Por ejemplo, `AllocMem` con tamaños raros.
2. Se ejecuta con el Kickstart real, y se guarda la salida como la respuesta correcta.
3. Se ejecuta el mismo binario 68k en DashOS, y se compara.

El mismo binario 68k sirve para las dos máquinas. Así cada biblioteca llega con su tanda de pruebas.

## Fases

La hoja de ruta está en `docs/diseño/S15-hoja-de-ruta.md`: hitos H1 a H9, con DashOS 0.1 en H8. El diseño entero,
resumido, en `docs/diseño/RESUMEN.md`.

## Preguntas abiertas

- ~~Mesa y el orden de bytes~~ (V4, `docs/spec/hw/mesa-v3d.md`, sección 10). Resuelta el 2026-11-03 por la tarde: lo
  nativo es little-endian, así que Mesa va tal cual (era la opción A).
- Antes de la Pi 5, comprobar en una real que su CPU, Cortex-A76, admite big-endian en EL0 para la caja Amiga
  (`ID_AA64MMFR0_EL1`, campos `BigEnd` y `BigEndEL0`). Si no, la caja necesita el modo del JIT que da la vuelta a
  los bytes (decisión del 2026-11-04); el resto del sistema va igual. Lo mismo para cualquier otra placa ARM y para
  los Snapdragon X de los portátiles (sin comprobar).
  - Dato del 2026-11-12 (lo buscó la sesión "telegram" a petición del usuario): el manual técnico del Cortex-A76
    (Arm, doc 100798, registro `ID_AA64MMFR0_EL1`) da `BigEnd` = 1, mixed-endian con `SCTLR_ELx.EE` y
    `SCTLR_EL1.E0E` configurables, y `BigEndEL0` = 0, que con `BigEnd` = 1 no quita el big-endian en EL0. Así que
    la caja Amiga big-endian debería ir en la Pi 5 sin el modo que da la vuelta a los bytes. Falta leerlo en una
    Pi 5 real: la línea "CPU: ..." del arranque ya dice si hay big-endian en EL0. Fuente:
    https://support.arm.com/documentation/100798/0401/AArch64-System-registers/ID-AA64MMFR0-EL1--AArch64-Memory-Model-Feature-Register-0--EL1
  - Para leerlo (2026-11-12, rama `pi5`): una imagen para la Pi 5 que lo pinta en la pantalla y lo prueba de verdad
    con un programa big-endian en EL0, y corre la caja Amiga (`docs/PI5_PRIMER_ARRANQUE.md`, `docs/bitacoras/pi5.md`).
- Comprobar que "DashOS" no choca con otro proyecto conocido antes de publicar.
- **Servicio de llaves nativo** (idea del usuario, 2026-11-30, a raíz del gestor de contraseñas de Tachyon, tarea
  63g de su plan). En la caja Amiga los programas 68k comparten la memoria: un depósito de contraseñas abierto dentro
  de la caja lo puede leer cualquier otro programa 68k. La idea: un servicio nativo, fuera de la caja, que guarda las
  llaves (contraseñas de webs, claves de programas) en un volumen cifrado (servicio 25, "abrir volumen") y las da de
  una en una a quien tenga permiso, sin que la lista entera entre nunca en la caja. Por pensar: quién puede pedir qué
  llave (por programa, por usuario de S6b), cómo se desbloquea (al entrar en la sesión o con su propia contraseña),
  cuándo se cierra solo, y la puerta para los programas 68k (una biblioteca de la caja o un puerto ARexx). Mientras
  no exista, lo recomendable es correr Tachyon en su propia caja (S4, apartado 5).

## Herramientas

- `qemu-system-aarch64` está instalado en shiva.
- Compiladores cruzados de Bootlin 2026.08-1 (GCC 15.3) en `~/.local/opt/toolchains/`: `aarch64be` y
  `powerpc-440fp`. Los ficheros de CMake están en `toolchains/`. El de PowerPC solo lo pide el ROM PPC de Emu68.
- `qemu-aarch64_be` está instalado: ejecuta programas Linux AArch64 big-endian en shiva.
- El Kickstart 3.1 de A1200 está en `~/Descargas/Telegram Desktop/kick40068.A1200`.

## Decisiones del usuario del 2026-11-07

- **Caja PowerPC** (`docs/diseño/S17-caja-powerpc.md`): todo como se recomendaba. Una sola caja Amiga con dos motores
  (68k y PPC); orden WarpOS y PowerUP, MorphOS, AltiVec y OS4 al final; OS4 entero de momento solo con QEMU
  empaquetado como aplicación (como Amiberry); la licencia del SDK de OS4 se lee antes de usarlo; la fase 1 (el JIT
  PPC en el banco `jit-host`) empieza ya (bitácora `docs/PPC_LOOP.md`).
- **Propuestas de la visión**: aceptadas como direcciones del diseño, para ir pasándolas a tareas: cajas con
  pasaporte y panel de poderes revocables; congelar un programa y llevárselo a otra máquina ARM; planificador
  big.LITTLE con plazos y energía; MTE para la caja Amiga donde haya hardware; Mesa (v3dv, turnip, panvk,
  honeykrisp) sobre un servidor de GPU; ideas Amiga (puertos con llave, ARexx con permiso, datatypes aislados,
  ASSIGN como pasaporte, pantallas arrastrables).
- **Controladores de Linux como procesos (estilo DDE de Genode)**: opción C, la mezcla. Los básicos, propios (MPL);
  el resto, de Linux en procesos aparte con su capa, en una zona GPL-2.0 separada que solo habla por canales.
  Cambia la sala limpia como se recomendó (`AGENTS.md`, reglas 1 y 7; `docs/diseño/S12-controladores.md`).
- **THEA500 Mini**: placa candidata (`docs/diseño/placa-thea500-mini.md`).


## Decisiones del usuario del 2026-11-08

- **DashOS sigue con su plan aunque Emu68 no lo apoye.** Michal dijo que no dará soporte a quien use Emu68 para
  emular el Amiga entero "como un Amiberry". El usuario: el hardware original se estropea y no hay repuestos, la
  PiStorm tiene fecha de caducidad, y DashOS es el camino que queda. Los arreglos a Emu68 se siguen mandando como PR
  (con su permiso), pero el plan no depende de que los acepten. Si hace falta, el JIT va en nuestra propia rama
  (MPL: lo cambiado de sus ficheros se publica).
- **Los chips del Amiga, propios** (usuario: "tenemos que escribir un Petunia y no depender de un Amiberry"). La caja
  Amiga ejecuta también lo que toca el chipset: el JIT sigue con la CPU y los accesos a `0xDFF000` y a los CIA van a
  una imitación propia de los chips. Amiberry deja de ser el plan (S4). Falta el diseño: `docs/diseño/S18-chips.md`
  (cómo se capturan los accesos, cuánta exactitud de tiempo, qué se sacrifica, cómo se prueba contra un Amiga real
  o contra FS-UAE como oráculo, y la sala limpia: UAE es GPL, no se copia).
- **Diseños S18 (chips) y S10b (escritorios), aceptados enteros** ("vale a todo"):
  - S18 (`docs/diseño/S18-chips.md`): se empieza por la máquina entera (Kickstart del usuario y todos los chips),
    exacta a nivel de línea (el ciclo, fase opcional); el kernel entregará los fallos de página al propio proceso;
    el núcleo de vAmiga (MPL-2.0) se puede leer y reutilizar; UAE solo por un analista y en casos concretos
    (`AGENTS.md`, regla 1); velocidad A500 u A1200 por defecto; fases 1 a 3 en el banco si hay manos; ROM de AROS
    como extra. Cambiado el 2026-11-16 (S36): la ROM de AROS deja de ser un extra. Va de serie en la imagen de
    `SYS:`, bajada al construir con su huella comprobada, nunca en git; si el usuario tiene Kickstart, manda el suyo.
  - S10b (`docs/diseño/S10b-escritorios.md`): compositor oficial de confianza, servicios con el estado y escritorios
    de terceros sin privilegios, por Wayland estándar y una extensión propia ("inestable" hasta la 1.0); kit oficial
    en Dash compilado; política de ventanas en el compositor; la contraseña la dibuja el compositor; módulos que
    dan datos; Workbench aparte; nada de escritorios de la caja Linux de serie; rescate con Ctrl+Alt+Supr. El
    escritorio oficial será uno más; el usuario pasará un vídeo con la idea.

## Decisiones del usuario del 2026-11-09

- **FS10 (decidido la noche del 2026-11-08): carpeta cifrada por usuario como los datasets de ZFS** (A2 "como ZFS"): varios volúmenes en un disco que
  comparten el espacio, cada uno con su llave; la estructura a la vista y el contenido cifrado con Adiantum
  (`docs/ARCHIVOS_LOOP.md`).
- **Orden tras FS10**: los gráficos primero (el compositor que habla Wayland y el kit de interfaz en Rust), y el
  sonido detrás (`docs/diseño/S19-sonido.md`).
- **Después de los gráficos, el sonido; el pulido del kit, al final** (colores desde un color base, tamaño que pide
  el compositor, otros teclados). Bitácora del sonido: `docs/SONIDO_LOOP.md`.
- **Compiladores dentro de DashOS: Dash, Rust y C**, no solo el de Dash. Se programa en DashOS para DashOS, sin un
  PC al lado. Falta el diseño (qué compilador de C, LLVM compartido con Rust o GCC, y el `std` de Rust para DashOS
  sobre la biblioteca POSIX nativa de S7, como hizo Redox con relibc). Mientras tanto, la caja Linux de S7 los trae
  ya hechos.
- **RAD: y las imágenes del Amiga (S20, `docs/diseño/S20-rad-adf-hdf.md`):** RAD: como disco DashFS en memoria
  reservada, un volumen cifrado por usuario, que aguanta caídas y el reinicio en caliente propio, con copia opcional a
  la tarjeta; ADF y HDF montables como volúmenes, con copia al escribir (guardar o tirar los cambios al desmontar).
- **El catálogo de programas es Hangar** (S8): DashOS es una arquitectura más de su catálogo.


## Decisiones del usuario del 2026-11-12 (caja Linux)

Las cuatro que dejó abiertas el primer paso de la caja Linux (`docs/bitacoras/caja-linux.md`, rama `caja-linux`), como
se recomendaban:

- **El permiso de máquinas virtuales lo reparte `sesiones`** como permiso de aplicación (S6b): se ve y se quita en el
  centro de control y queda en el registro de seguridad. `inicio` solo se lo da a `sesiones`. A la caja Linux del
  sistema se le concede sin preguntar; a cualquier otro programa, se le pregunta a quien está delante.
- **La caja Linux va en la imagen de la Pi 4, no en la de la Pi 3.** La Cortex-A72 y el GIC-400 de la Pi 4 tienen
  virtualización; la Pi 3 tiene otro controlador de interrupciones (QA7) sin ella, y 1 GB. En la Pi 4 solo se activa
  si el firmware entra en EL2.
- **El hipervisor no se apaga.** Sin invitados no debe atrapar nada ni costar; se mide en la Pi y, si cuesta, se
  vuelve a mirar.
- **La memoria de la caja Linux se calcula:** la del invitado más unos 32 MB del servicio. La del invitado se puede
  cambiar; de serie, 256 MB con 2 GB de RAM y 512 MB con 4 GB o más (Firefox pedirá más: `maquina_memoria` la añade).
  Los 96 MB de hoy valen hasta entonces.
## Decisiones del usuario del 2026-11-14

- **Nombre público futuro: UsirOS** (cambiado el 2026-11-19: AliadaOS, más abajo) (Usir es el nombre egipcio de Osiris: lo despedazaron, Isis reunió sus pedazos y
  volvió a la vida, como el Amiga), por problemas con las marcas. Antes se pensó en AlborOS. Suena casi a "user OS":
  un sistema para quien lo usa, sencillo como AmigaOS. Logo: el sol naciente (`docs/marca/`). Mientras se desarrolla, el
  sistema se sigue llamando DashOS en el código, el repositorio y GitHub; se cambia a UsirOS cuando sea estable y se
  publique en serio (usuario, 2026-11-14). Comprobado en TMview el 2026-11-14: ninguna marca "usiros" ni "useros"
  en la clase 9 (OEPM, EUIPO, USPTO, OMPI). Registro en la EUIPO: 850 € una clase, +50 € la segunda.
  Plan: registrar UsirOS (EUIPO, clase 9, y la 42 si hay servicios) antes de anunciarlo en público, para que nadie
  lo registre antes (lo que le pasó a Linux en 1994). Mientras tanto, DashOS en todo.

- **x86-64 también es plataforma objetivo** ("vamos también a por x86"). ARM vale a corto plazo, pero tiene dos
  problemas: los ARM nuevos están dejando el big-endian, y los controladores de los portátiles y máquinas ARM nuevas
  no están resueltos ni en Linux. En x86 la caja Amiga va siempre con el modo U7 (dar la vuelta a los bytes), y el JIT
  68k se escribe nuevo: Emu68 no se puede portar. **El JIT de x86 va en un proyecto aparte en GitHub**, para que lo
  use más gente; DashOS lo usa como usa Emu68. Se llama **RelevoJIT**, con licencia MPL-2.0, y es una biblioteca.
  Diseño y decisiones en `docs/diseño/S30-x86.md`:
  - Intérprete y JIT, con los registros del 68k en memoria y cargados en registros de x86 por bloque.
  - U7 (dar la vuelta a los bytes) pasa a ser el modo por defecto también en ARM.
  - El kernel x86 y el JIT avanzan a la vez. De momento en QEMU; después, gráficos de Intel, AMD y NVIDIA.
  - ARM se queda en las placas (Pi 3, 4 y 5, THEA). Los portátiles, en x86, que son baratos. Los portátiles ARM y los
    Mac bajan de prioridad (cambia "Otros ordenadores ARM", arriba).

## Decisiones del usuario del 2026-11-15

Tras la revisión de arquitectura (`docs/diseño/S31-revision-arquitectura.md`; antes S22, renumerado al fusionar
`revision`, que ya tenía otro S22) y la de RelevoJIT (`~/Projects/RelevoJIT/docs/REVISION.md`). Prioridades: compatibilidad,
estabilidad y velocidad, por ese orden.

- **La rama `x86` se pone al día con `revision`** antes de seguir (la caja Amiga, los hilos de usuario y el permiso
  de ejecutar están allí).
- **Interfaz de motor en la caja Amiga**, con Emu68 detrás al principio. **RelevoJIT como único motor es la meta**,
  también en ARM; el cambio en ARM, solo tras programas reales, un generador para AArch64 y medirlo contra Emu68.
  Con un solo motor que gira los bytes, la caja es little-endian en todas partes.
- **RelevoJIT:** memoria 68k en la dirección 0, reentrada (`relevo_run` desde una función del anfitrión), MMU del
  68030 y 68040, y el 68060 de verdad.
- **Las bibliotecas de la caja siguen en Rust** (es lo que hay; corrige "las bibliotecas Amiga, en Dash" de arriba).
  Las que se escriban en Dash se compilan a 68k y corren dentro del JIT.
- **PCID apagado por defecto** en x86 hasta probarlo en hardware.
- **Caja PowerPC en x86: aplazada.** Sin tercer JIT.
- **Dash para x86-64, por la vía de C** (sesiones de Dash).

- **Caja Linux en dos perfiles** (usuario, 2026-11-15; cambia "caja Linux solo desde 4 GB" de S7): la **caja completa**
  (escritorio, navegador, ofimática), desde 4 GB; la **caja de terminal** (Claude Code, herramientas, compilar), sin
  escritorio, desde 2 GB, con globo de memoria (virtio-balloon), memoria comprimida (S3) y carpetas compartidas con
  DAX. Con 1 GB o menos (Pi 3, THEA), sin caja Linux.
- **Claude Code en DashOS** (usuario, 2026-11-15): a corto plazo, en la caja Linux (terminal y escritorio), con su
  ventana en el escritorio de DashOS y carpetas compartidas. A largo plazo, la terminal nativa: capa POSIX (S11) y
  Node.js portado encima. El escritorio nativo (Electron/Chromium), no.
- **La gráfica compartida en PC** (usuario, 2026-11-15; `docs/diseño/S34-grafica-compartida.md`, sustituye la sección
  de gráficas en PC de S33): un dominio de gráficos (máquina virtual con Linux mínimo y los controladores del
  fabricante) lleva las gráficas; DashOS y la caja Linux son clientes. La caja Linux sigue como máquina virtual
  aparte; CUDA, por reenvío de la interfaz de Nvidia. Con dos gráficas, dos dominios: pantalla (integrada, con el
  monitor) y cómputo (dedicada). Dominio desde 4 GB y apagable. En la Pi, sin dominio.


## Decisiones del usuario del 2026-11-19

- **Nombre público previsto: AliadaOS** (sustituye a UsirOS). **Todavía no sale al público**: ni en la web, ni en
  los README, ni en anuncios hasta que el usuario lo diga (2026-12-05). Las piezas llevan nombre de mujer, como los chips del
  Amiga: Mar el núcleo, Eva el escritorio, Blanca el compositor, Nuka el audio y Nala la guardiana de los permisos.
  Logo aprobado: el check del Amiga dado la vuelta, que es también una A; falta elegir color (`docs/marca/`). El
  código y el repositorio siguen como DashOS mientras se desarrolla. Antes de anunciarlo, los dominios y la marca en
  la EUIPO. Apuntado aquí el 2026-12-05 (se quedó sin hacer el 2026-11-22).

## Decisiones del usuario del 2026-12-01

- **La caja Amiga también en AROS** ("también nos gustaría hacer funcionar esto en AROS"): como en Linux, una versión
  de la capa de plataforma (`caja/plataforma.h`) para AROS x86-64, con sus ventanas y su sonido. Aún sin empezar ni
  diseñar.
- **La documentación cuenta lo que hay**: el README dice el estado de ARM y de x86-64, y cómo probar la caja Amiga
  como programa de Linux, avisando de que todavía no está madura (a raíz de la pregunta de Miki en el grupo de AROS).

## Decisiones del usuario del 2026-12-02

- **DashOS en máquinas PowerPC (Mirari, AmigaOne X5000, Pegasos II, A1222): parado.** Primero x86 y ARM. Lo pensado
  queda en `docs/diseño/S40-ppc-anfitrion.md`, con sus preguntas sin contestar, para cuando se retome. No toca a la
  caja PowerPC (S17), que corre programas PPC dentro de DashOS en ARM.

## Decisiones del usuario del 2026-12-05 (todo es una caja)

Llegaron por la sesión freememlang-e9, por encargo del usuario.

- **Todo es una caja**: las apps nativas, Linux y Amiga. Android, más adelante y sin tareas de momento. Es también el
  mensaje de la nueva web, que pasa a ser generalista: lo que DashOS arregla frente a Linux, no "inspirado en el
  Amiga". El usuario quiere usar DashOS a diario en vez de Linux.
- **Cajas nativas**: cada app es un proceso con sus capacidades (S1, S16; las cajas con pasaporte del 2026-11-07). No
  ve los ficheros del usuario si no se los da: abrir desde el selector de ficheros le da ese fichero y nada más, como
  en iOS, Android o los portales de Flatpak. Los permisos normales salen del uso, no de preguntas al abrir. Ajustes
  permite quitarlos. Un programa de Dash declarará sus permisos, como el manifiesto de Android (lo diseñan las
  sesiones de Dash).
- **Nombre público previsto: "cápsulas"** ("capsules" en inglés), para lo que aquí se llama "caja", en la web, la
  documentación para el usuario y los textos de la interfaz. Se descartó "cubes" porque se confunde con Qubes OS.
  **Todavía no sale al público**: ni en la web, ni en los README, ni en anuncios hasta que el usuario lo diga. Lo firme
  es la decisión de diseño, "todo es una caja". En el código y en los documentos internos sigue "caja".
- **Objetivo: "dar vida a tu ordenador"**: que vaya bien en equipos modestos y viejos. Desde octubre de 2025
  Windows 10 no tiene soporte, y millones de PC que funcionan no pueden pasar a Windows 11 (de eso viven ChromeOS
  Flex y Zorin OS). Será un mensaje de la web ("tu ordenador no es viejo; lo que pesa es el sistema"), pero solo
  cuando sea verdad: no se lanza hasta que esté muy probado, estable y seguro. Con 1 o 2 GB irán las apps nativas y
  el Amiga; la caja Linux, poco o nada (perfiles del 2026-11-15). Límites: solo 64 bits y pocos controladores.
- **Ficheros con la caja Linux, como en ChromeOS** (decisión del usuario, 2026-12-05, aparte de las de freememlang-e9): la caja no ve `Home:` entero, solo
  las carpetas que el usuario comparte con ella, y se dejan de compartir en Ajustes. Cambia lo de S7. Un fichero que
  se arrastra a una app de Linux llega solo él (S46).
- **Antivirus al entrar software nuevo** (idea del usuario, 2026-12-05): lo que se instala o llega a la caja Linux,
  a la caja Amiga o a DashOS pasa un antivirus antes de poder ejecutarse. Sin diseño ni tarea todavía. En la caja Amiga
  ya está la guardia de ficheros (S28) y lo que deshace un programa al acabar (`docs/bitacoras/caja-amiga-malware.md`).
- **PiStormPPC, de Michal Schulz** (lo contó Javitech, 2026-12-05): el autor de Emu68 enseña programas PowerPC del
  Amiga en la Pi. La `powerpc.library` de WarpOS (`RunPPC`, `WaitForPPC`, mensajes entre el 68k y el PPC) con el PPC
  en otro núcleo; aún sin `StartTask`. Sin código público todavía (ni rama en su Emu68 ni repositorio). Cuando salga, se
  mira para la caja PowerPC (S17): si viene en Emu68 con MPL, puede entrar por la rama `dashos` como motor PPC de la
  caja de ARM, en un hilo de su proceso en vez de un núcleo entero. En x86 no sirve (allí va RelevoJIT).
- **Los ficheros, vistos desde la persona** (S47, aprobado por el usuario el 2026-12-05): cada caja ve tu Home con
  los mismos nombres, pero solo las carpetas que le tocan, la suya (`Home:Amiga`, `Home:Linux`, `Home:Apps/<app>`) y
  las que compartas. El nombre es Home en todas partes; Linux lo ve en `~/Home`; `Work:` desaparece; lo que cada caja
  ve sin preguntar, la tabla de S47 (equilibrio entre comodidad y seguridad). Cambia partes de S4b, S7, la decisión
  de ChromeOS y S46. Sus tareas, en S47.
- **Caja Amiga: una sola para todo el Amiga.** Sus programas comparten memoria, puertos públicos y ARexx, y no se
  pueden separar uno a uno.
- **Caja Linux de primera**:
  - Una máquina virtual para todas las apps, o pocas agrupadas; no una por app (como Crostini). Ya era así.
  - Que no se note: ventanas, portapapeles, ficheros y sonido compartidos con DashOS.
  - Las apps instaladas en Linux salen solas en el lanzador y el explorador, sacadas de los `.desktop` y los iconos
    del invitado. Hoy solo están Firefox y foot, fijados a mano.
  - Instalar apps de Linux desde Hangar, con Flathub por debajo (Chrome, Thunderbird, VS Code...).
  - Memoria según la máquina, no fija: arranca con lo justo, crece con el globo cuando hace falta, devuelve memoria
    cuando la caja está parada, con un tope en Ajustes. Cambia la cifra fija de la decisión del 2026-11-12 y la
    completa la de los dos perfiles del 2026-11-15.
  - La imagen de uso lleva la caja Linux. Hoy `make -C kernel x86-uso` no la lleva (sí `x86-uso-linux`, con
    1536 MB fijos), y el usuario solo veía programas de Amiga. En ARM, lo mismo.

Tareas que salen (por orden):

1. La caja Linux en la imagen de uso de x86 y de ARM, o una sola orden de uso que la lleve; el README dice cuál usar.
2. Memoria de la caja Linux por globo: tamaño inicial según la RAM, crecer y devolver, tope en Ajustes.
3. Apps del invitado en el lanzador y el explorador, desde sus `.desktop` e iconos, sin fijarlas a mano.
4. Portapapeles, ficheros y sonido compartidos entre la caja Linux y DashOS (lo que falte de cada uno).
5. Hangar instala apps de Linux de Flathub dentro de la caja.
6. Cajas nativas: selector de ficheros que da solo el fichero elegido (estilo portal), permisos que salen del uso y
   panel de Ajustes para quitarlos. Diseño antes de código (S1, S16).
7. La web nueva, generalista, con "todo es una caja" como mensaje (fuera de este repositorio).
8. Una máquina modesta de referencia (memoria, CPU y gráfica de un PC típico de hace 5 a 10 años); medir allí el
   arranque, la memoria y la fluidez del escritorio. La cifra de la base (unos 77 MB al arrancar, 2026-11-12) se
   vuelve a medir.
9. Controladores para lo más común de esos PC: gráficas Intel HD y AMD de la época, Wi-Fi Intel y Realtek, Ethernet
   Realtek e Intel, audio HDA, USB y SATA/AHCI. Ver qué cubre la zona de controladores de Linux (S12b, S35) y qué
   se hace propio (S12).
10. La caja Linux se adapta a la memoria: con poca, perfil de terminal o un aviso claro; nunca arrastrarse.
11. Pruebas en máquinas reales, no solo en QEMU.
