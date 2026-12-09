# Bitácora: el aviso de memoria baja llega a las cajas (aviso-cajas)

Rama `aviso-cajas`, sacada de `revision` (16940f0). Sigue a `cupos.md` (cupos como topes): el kernel ya avisaba de la
memoria baja (llamada 53) y solo `sesiones` lo oía, sin hacer nada más que apuntarlo.

Sala limpia: el globo, escrito desde la especificación de virtio 1.2 (§5.5, el globo tradicional), sin leer QEMU,
crosvm, Firecracker, Linux, KVM ni Xen. Los manejadores de memoria baja de la caja Amiga, desde los autodocs de exec
(`AddMemHandler`, `RemMemHandler`) y los include (`exec/memory.h`, `exec/interrupts.h`), sin leer UAE, WinUAE, Amiberry
ni AROS.

## 2026-11-14: el aviso, repartido; el globo de Linux; los manejadores de la Amiga

### Cómo va

1. El kernel avisa a `sesiones` (llamada 53), como antes.
2. **`sesiones` lo reparte** a las cajas que lo escuchan. Cada caja se apunta al arrancar (orden 27,
   `ESCUCHAR_MEMORIA`) con el lado de escribir de un canal que solo lee ella. Solo se acepta a `caja-amiga` y
   `caja-linux` por el nombre que da `inicio`; a otro, -2, y su canal se cierra sin usar. Así **solo `sesiones` puede
   pedir a una caja que suelte**: nadie más tiene la llave de ese canal. Antes de mandar el aviso, `sesiones` mide lo
   que tiene cobrado el grupo de cada caja; cuando la caja dice lo que soltó (orden 29, `SOLTADO`), lo mide otra vez y
   lo apunta ("suelta memoria con el aviso: bien" si bajó).
3. **Caja Linux: el globo.** El invitado tiene ahora un virtio-balloon (`caja-linux/vmm/src/virtio/globo.rs`, en el
   transporte siguiente a los demás). Con memoria baja, la caja le pide un globo de una cuarta parte de su RAM (hasta la
   mitad, si llegan más avisos). Las páginas que el invitado mete en él se devuelven a DashOS con la **llamada 55
   `maquina_globo`** (nueva). Con memoria normal se le devuelven, sin bajar del 15 % libre; como el kernel solo avisa al
   cambiar de nivel, con el globo lleno la caja mira cada segundo lo libre (llamada 29, contadores 15 y 16, nuevos).
   Se ofrecen MUST_TELL_HOST (el invitado no usa una página que saca del globo hasta que el aparato contesta: se repone
   antes) y DEFLATE_ON_OOM (si el invitado se queda sin memoria, saca páginas del globo él solo, avisando).
4. **Caja Amiga: manejadores y lo crecido.** `AddMemHandler` y `RemMemHandler` (exec, `caja/exec/src/memoria_baja.rs`).
   Con el aviso, en la siguiente llamada a exec del programa en marcha se llama a cada manejador por su prioridad, como
   si un `AllocMem` de toda la memoria no cupiera (A0 su `MemHandlerData`, A1 su `is_Data`); `MEM_TRY_AGAIN` lo repite
   con `MEMHF_RECYCLE` (hasta 4 veces). Después, la memoria del 68k que creció y está libre al final se devuelve a
   DashOS (`caja_encoger_ram` en `caja.c`: quita y cierra los objetos de arriba). Sin programa en marcha, solo eso,
   entre un programa y otro. Lo que tenía la caja como "caché" (bibliotecas de disco sin abrir) ya se echaba al cerrar
   la última: no queda nada más que soltar.

### La llamada 55, `maquina_globo`

- Con la llave de una vCPU: soltar (quita la página de la etapa 2 y de las proyecciones del servicio, vacía las TLB del
  VMID en todos los núcleos, la devuelve al sistema y sus bytes al grupo) o reponer (página nueva a cero y limpia hasta
  la RAM, cobrada al grupo).
- Seguridad: solo memoria que no tiene nadie más. El kernel cuenta las referencias del objeto (`Arc::strong_count`) y
  tienen que ser exactamente las de esa máquina, las proyecciones y las llaves de quien llama, con su tabla de llaves y
  su espacio tomados. Una copia en un mensaje sin leer, una vista, otra máquina o una llave revocable hacen que se
  salte. Una página soltada no entra en una vista nueva, no se proyecta y el kernel no copia por ella (`Memoria::fisica`
  da 0). En el servicio, un mapa de bits de las páginas del globo: ningún aparato las toca (un invitado hostil que
  ponga una cola ahí recibe `FueraDeMemoria`, no tumba el servicio).
- `Memoria` guarda sus páginas como `AtomicU64` (0 = soltada) y cuántas hay soltadas: al soltarse el objeto, su cargo
  no devuelve otra vez lo ya devuelto.
- `unsafe` solo en `kernel/src/base/` (la etapa 2, las TLB y las tablas del proceso).

### La prueba: `presion`

`usuario/src/bin/presion.rs`, solo en las imágenes de prueba, con tope de 1 TB y el canal "presion" (lo lee él; las
cajas escriben). Cuando una caja dice que tiene algo que soltar ("caja-amiga" tras glotona, con `memh.exe` en marcha;
"caja-linux" cuando el invitado acaba su /init), llena la memoria con objetos hasta el 4 % libre (el aviso salta por
debajo del 5 %), la deja en el 7 % (sigue siendo memoria baja), espera 10 s y lo suelta todo.

- `caja/pruebas68k/memh.c`: guarda 2 MB de caché con un manejador (AddMemHandler) y espera el aviso llamando a exec;
  el manejador la suelta.
- `make arranque-virt`: la caja Amiga (la Linux no tiene hipervisor ahí).
- `make arranque-virt-linux`: las dos. El guion de la terminal espera a que el globo vuelva a estar vacío antes de
  `poweroff -f`.
- Hostil (`hostil`): apuntarse sin ser una caja, -2 y el canal cerrado sin usar; decir que soltó, -2.
- `caja-linux` (`prueba_globo`, en `-vm` y `-linux`): suelta y repone (a cero), otra vez no hace nada, direcciones sin
  alinear o fuera, tablas imposibles, una llave que no es una vCPU, la memoria en un mensaje o en una vista (no suelta).
- `cargo test` en `caja-linux/vmm` (el globo: negociación, objetivo y aviso de configuración, meter y sacar, `actual`,
  reinicio; hostiles: largo raro, búfer de escritura, lista enorme, fuera de la RAM; y en `a_lo_loco`) y en `caja/exec`
  (`crecer.rs`: lo crecido libre se devuelve y lo usado no; los manejadores en su orden, con su D0 intacto, TRY_AGAIN
  con RECYCLE y tope).

### Kernel del invitado

`Image-caja` necesita `CONFIG_VIRTIO_BALLOON` (y `CONFIG_MEMORY_BALLOON`): añadidos a `FRAGMENTO_CAJA` de
`tools/caja_linux_invitado.py`. `preparar` la vuelve a compilar sola (cambia el fragmento). Para no pisar la de las
otras sesiones, la de esta rama se compiló aparte (`~/.cache/dashos-caja-linux/Image-caja-globo`) y se pasó con
`LINUX=`.

### Lo medido

En `make arranque-virt-linux` (QEMU virt de 3 GB, invitado de 256 MB):

- Caja Linux: globo de 64 MB; el kernel recuperó 64 MB; `sesiones` ve su grupo pasar de 267.366 KB a 201.856 KB. Al
  soltar `presion`, el globo vuelve a 0 y se reponen las páginas.
- Caja Amiga: con el manejador de `memh.exe` (suelta 2 MB) y lo crecido por glotona, la memoria del 68k baja de 48 a
  4 MB: devuelve 45.056 KB; su grupo pasa de 72.356 KB a 27.326 KB.

En `make arranque-virt` (2 GB, sin hipervisor): lo de la Amiga, igual (72.386 KB a 27.356 KB).

### Comprobado

- `make prueba` bien; `make arranque-virt-linux` bien (con `LINUX=~/.cache/dashos-caja-linux/Image-caja-globo`);
  `make arranque-virt` bien (ver abajo).
- `cargo test` de `caja-linux/vmm` y de `caja/exec`.

### Fallos de por el camino

- `presion` tomaba por avisos de las cajas los mensajes de `inicio` (sin marca: quién es cada cliente del canal) y
  provocaba el aviso al arrancar, dos veces. Ahora solo cuenta "caja-amiga" o "caja-linux" con marca.
- Lo que escribe un programa 68k sale en Latin-1: los acentos de `memh.c` salían mal y la línea esperada no casaba.
- El kernel solo avisa al cambiar de nivel: con lo que sueltan las cajas, lo libre pasa del 10 % mientras `presion`
  aún llena, y al soltar `presion` ya no llega otro aviso. Por eso la caja Linux mira lo libre cada segundo con el
  globo lleno.

### Pendiente

- Cerrar con aviso al que se pase (S3), si ni así basta.
- Los manejadores de la Amiga solo se llaman con el aviso de DashOS, no cuando un `AllocMem` no cabe (como en un Amiga):
  aquí la memoria crece sola hasta el tope del grupo. Llamarlos también al llegar al tope queda por hacer.
- Un programa 68k que use memoria ya liberada en lo alto de la RAM crecida, tras devolverla, tumba la caja (antes la
  usaba sin que se notara).
- Con el puente de Wayland (vistas de la RAM del invitado), el kernel no suelta las páginas de esos trozos: hay que
  soltar las vistas o usar el globo solo en los trozos sin vistas. Sin probar con Arch ni con wayland.
- Sin estadísticas del invitado (cola de estadísticas): el globo pide siempre una cuarta parte de la RAM, sin saber
  cuánta tiene libre (con DEFLATE_ON_OOM, si le falta, la saca él).
- `Image-caja` de la caché de serie sin rehacer: hay que pasar `tools/caja_linux_invitado.py preparar` (la rehace al ver
  el fragmento nuevo). Sin el globo en el kernel del invitado, la prueba de `-linux` falla en las líneas del globo.
- Sin probar en una Pi.

## 2026-12-05: el globo en x86 (todo es una caja, tarea 2; lo pidió el usuario)

La caja Linux de x86 tiene el mismo globo que la de ARM.

- **Kernel.** `hiper::Espacio::globo` de x86 (`base/x86_64/hiper.rs`) suelta y repone páginas en las tablas NPT o
  EPT, con la misma cuenta que ARM (la memoria no puede tenerla nadie más). Para soltar sin riesgo: borra la entrada y
  la quita de las proyecciones del servicio (`quitar_pagina` y `vaciar_tlb_quitadas` en `base/x86_64/espacio.rs`),
  sube la generación del espacio (al volver a entrar, cada vCPU toma un ASID o VPID nuevo, con INVEPT) y saca del
  invitado a las vCPU que estén dentro (`Comun::sacar_vcpus` en `maquinas_x86.rs`: patada y espera hasta 100 ms a que
  no estén en ningún núcleo o hayan atendido la patada). Solo entonces devuelve las páginas; si alguna vCPU no sale,
  se quedan sin usar. No va en una máquina con aparatos pasados (X11): su IOMMU también ve la RAM.
- **Servicio.** El módulo del globo de `caja_linux.rs` pasa a `usuario/src/globo_caja.rs`, común a las dos cajas (cada
  una da `COMPARTIDO`, `GLOBO_RAM` y `GLOBO_PAGINAS`). `caja_linux_x86.rs` pone el virtio-balloon como sexto aparato
  (`0xD0005000`, pin 11) y escucha el aviso de memoria baja de `sesiones`. `dominio_x86.rs` da a los aparatos la RAM
  con una guarda (`RamDominio`, `guardar_ram`): no tocan las páginas del globo, que el kernel ya no proyecta en el
  servicio. El kernel del invitado de x86 ya traía `CONFIG_VIRTIO_BALLOON`.
- **Prueba a mano.** Con `DASHOS_CAJA_GLOBO_PRUEBA` al compilar la caja (y `DASHOS_CAJA_LINUX_YA` para que arranque
  sola), a los 90 s pide al invitado un globo de 64 MB, mide lo libre en DashOS y lo vacía otra vez. El hilo del aviso
  no toca el objetivo mientras tanto (si no, con memoria normal, lo deshacía en el acto).

### Comprobado

- `DASHOS_CAJA_LINUX_YA=1 DASHOS_CAJA_GLOBO_PRUEBA=1 VENTANA=none make -C kernel x86-uso` (QEMU q35 con KVM, Arch con
  1536 MB): "el invitado dio 64 MB; DashOS recuperó 64 MB de su RAM", 16384 páginas soltadas, 63 MB libres más en
  DashOS; después, vacío y 16384 páginas repuestas. Linux siguió en marcha.
- `make -C kernel arranque-virt` (ARM, con el módulo común).

### Pendiente

- El resto de la tarea 2: arrancar con lo justo y crecer (el globo lleno al arrancar y vaciarlo cuando el invitado lo
  necesite; el aviso de páginas libres de virtio, `VIRTIO_BALLOON_F_REPORTING`, que el kernel del invitado ya trae),
  devolver memoria con la caja parada y el tope en Ajustes.
- Con el puente de Wayland, lo de antes: los trozos con vistas no se sueltan.
- Sin probar en un PC de verdad ni con aparatos pasados.

## 2026-12-05: arrancar con lo justo y crecer (todo es una caja, tarea 2; lo pidió el usuario)

- **La cola de estadísticas** (virtio 1.2, §5.5.6.3), en `caja_vmm::virtio::globo` con `Globo::con_estadisticas`: el
  invitado deja sus cifras (memoria libre, total, disponible...) y el aparato se queda el búfer hasta que DashOS pide
  otras (`ExtremoGlobo::quiere_estadisticas`, al sondear). Linux deja el primero y avisa antes de DRIVER_OK, cuando el
  transporte aún no atiende avisos: el aparato lo busca al sondear si no tiene ninguno en la mano. Prueba nueva en
  `tests/invitado_falso.rs` (`globo_estadisticas`, con un segundo globo en el banco).
- **La regla** (`globo_caja::preparar_creciendo`, solo en x86 de momento): el invitado arranca con la mitad de su RAM
  (con 1 GB o más; `DASHOS_CAJA_GLOBO_INICIAL_MB` al compilar la cambia) y el globo con lo demás. Cada 2 s se piden
  cifras. Si le queda disponible menos de un octavo de su RAM (y de 128 MB), el globo le devuelve una cuarta parte de
  la RAM. Si tiene más del triple de eso durante un minuto, el globo crece un dieciseisavo, sin dejarle con menos de lo
  inicial: así devuelve memoria cuando está parada. Con memoria baja en DashOS, el globo crece como antes; con memoria
  otra vez normal ya no baja solo (el invitado lo saca cuando lo necesita).

### Comprobado

- `cargo test` de `caja-linux/vmm`.
- `DASHOS_CAJA_LINUX_YA=1 DASHOS_CAJA_GLOBO_INICIAL_MB=256 VENTANA=none make -C kernel x86-uso`: arranca con 256 MB
  (DashOS recupera 1280); al arrancar Arch le quedan 185 MB disponibles y el globo crece hasta dejarle 640 MB.
- Lo de serie (`DASHOS_CAJA_LINUX_YA=1 VENTANA=none make -C kernel x86-uso`): arranca con 768 de 1536 MB, DashOS
  recupera 768 y Arch llega al login sin que el globo tenga que crecer.
- `make -C kernel` (ARM) compila; no se arrancó ARM con Linux (allí la regla no se usa todavía).

### Pendiente

- El tope en Ajustes: hecho, ver abajo.
- La misma regla en ARM (la caja de ARM sigue con el globo solo para la memoria baja).
- Un arranque de Firefox con la regla: si crece a tiempo (con DEFLATE_ON_OOM, el invitado saca páginas él solo si se
  queda sin memoria entre dos cifras).

## 2026-12-05: el tope de la caja Linux en Ajustes (todo es una caja, tarea 2; lo pidió el usuario)

- **Ajustes > Apariencia, "Tope de la caja Linux"**: automático (sin tope), 512, 1024, 1536 o 2048 MB. Se guarda en
  `Prefs/cajas` como `memoria linux <MB>` (el formato de `wayland/src/aspecto.rs`, que ya lo entendía).
- **El camino**: el centro se lo dice a `sesiones` con `CAJAS_CAMBIADAS` (ahora con la memoria Linux detrás de la
  Amiga), al cambiarlo y cada vez que cambia `ENV:` (al entrar alguien: antes solo al arrancar, cuando aún no hay
  `ENV:` y no se ve el ajuste de nadie). `sesiones` lo guarda y se lo pasa a la caja por el canal del aviso de memoria
  (`TOPE_LINUX`, orden 36), también cuando la caja se apunta después.
- **En la caja**: el globo nunca deja al invitado más que el tope (crece en el acto si hace falta). Si el tope sube, el
  globo no baja solo: lo saca el invitado cuando le falta memoria. Funciona igual en ARM (el mismo `globo_caja.rs`),
  aunque allí no se ha probado. El tope no puede pasar de la RAM con que se creó la máquina (la regla de la máquina, o
  `DASHOS_CAJA_LINUX_MB` al compilar); para dar más hay que reiniciar la caja, y eso aún no se hace desde Ajustes.

### Comprobado

- x86, `x86-uso` con la caja Linux, con `memoria linux 512` de fábrica (solo para la prueba): al entrar Ana, el
  centro lo dice, el invitado baja de 768 a 512 MB (DashOS recupera 256 MB más) y el monitor del sistema dice 520,8 MB
  de la Caja Linux. En Ajustes > Apariencia sale la fila con 512 MB; elegir 1024 llega a `sesiones` y a la caja, y se
  guarda.
- `make -C kernel` (ARM) compila.


## 2026-12-05: el sonido de la caja Linux (todo es una caja, tarea 4; lo pidió el usuario)

- **El aparato** (`caja-linux/vmm/src/virtio/sonido.rs`): virtio-sound (virtio 1.2, §5.14), solo la salida, con un
  flujo: S16, S32 o float, a 44,1 o 48 kHz, de uno o dos canales. Sin jacks ni mapas de canales. Cada búfer del
  invitado se escribe en el extremo cuando cabe y vuelve cuando ha sonado (el extremo dice cuánto ha consumido); así
  el invitado avanza al ritmo al que suena, sin reloj propio. Devolverlo en cuanto cabía no valía: Linux veía su búfer
  vaciarse de golpe, lo tomaba por un fallo de ritmo y `speaker-test` acababa con "Input/output error". Pruebas en
  `tests/invitado_falso.rs` (`sonido_toca`, `sonido_hostil` y en `a_lo_loco`).
- **En la caja de x86** (`usuario/src/sonido_caja.rs`): el flujo del invitado es un flujo del servicio de sonido (S19,
  "La caja Linux"), con un anillo de 64 KB. Un hilo espera el aviso del flujo (el servicio pide más) y, mientras haya
  búferes esperando, patea a la vCPU con cada aviso y cada 20 ms. El aparato es el séptimo (pin 12 del IOAPIC). `inicio` le da a la caja la llave
  "sonido".
- **El invitado de x86**: ALSA y `snd-virtio` en el kernel, y alsa-utils (aplay) en el disco.
- Falta: PipeWire en el invitado (hoy los programas tienen que hablar ALSA), la entrada (micrófono), y lo mismo en ARM.

### Comprobado

- x86, `x86-uso` con la caja Linux, entrando como Ana: Linux ve "VirtIO SoundCard at platform/virtio-mmio.6".
  `speaker-test -D plughw -t sine -f 440 -l 2 -c 2` en foot suena entero: el servicio abre el flujo (I16, 2 canales,
  48 kHz) y lo cierra con 0 faltas. El WAV que graba QEMU lleva el tono de 440 Hz, a la izquierda y a la derecha por
  turnos, con el nivel constante (sin cortes).
- `cargo test` de `caja-linux/vmm` pasa; `make -C kernel` (ARM) compila. En ARM no se ha enchufado.

## 2026-12-05: PipeWire en la caja Linux (todo es una caja, tarea 4; lo pidió el usuario)

- **En el invitado de x86**: PipeWire, WirePlumber, pipewire-pulse y pipewire-alsa, como servicios del sistema de root
  (los programas los abre el agente como root), con su sitio en `/run/pipewire`. En `/run/user/0` no valía: al entrar
  root en la consola, logind monta allí uno nuevo y tapa los sockets. El agente da `PIPEWIRE_RUNTIME_DIR` y
  `PULSE_SERVER`. La salida del invitado, al 100 % (WirePlumber la deja al 40 %, un 6 % de amplitud en su escala
  cúbica); el volumen lo lleva el mezclador de DashOS. Página de prueba: `/usr/local/share/dashos/sonido.html`.
- **El aparato lee tarde**: el invitado le da los períodos antes de llenarlos, y PipeWire los llena justo a tiempo.
  Leídos al llegar, sonaban ceros. Ahora se leen al tocarlos, solo 15 ms por delante de lo que suena (prueba
  `sonido_lee_tarde`). Tras soltar se puede preparar otra vez sin dar los parámetros (§5.14.6.6.1).
- **Flujos del servicio**: la caja reutiliza su flujo si el invitado prepara otra vez con los mismos parámetros, y si
  abre uno nuevo pide su índice (`ABRIR` con una quinta palabra, `sonido_cliente::abrir_en`). Antes, `CERRAR` sin índice
  cerraba el 0 aunque el abierto fuera otro; los flujos se quedaban, llegaban al tope de 8 y el nuevo no sonaba.
- Falta: los programas que van como el usuario `caja` (`como-caja`, con `DASHOS_CAJA_APPS=programas`) no ven este
  PipeWire; el micrófono; y ARM.

### Comprobado

- x86, `x86-uso` con la caja Linux: `wpctl status` ve la tarjeta de la caja como salida. En Firefox, el botón de
  `sonido.html` toca 3 s de 440 Hz: el WAV de QEMU lleva 3,15 s de tono sin cortes, con la amplitud de la página (0,5).
  `speaker-test -D default` (por pipewire-alsa) suena entero, 3 s por canal y sin cortes.
- `cargo test` de `caja-linux/vmm` pasa.

## 2026-12-05: virtio-fs en el VMM, el aparato de las carpetas compartidas (todo es una caja, tarea 4; lo pidió el usuario)

- **Paso 1 de 3**: el aparato y su servidor FUSE, sin enchufar a DashOS. Sale de `docs/spec/virtio-fs.md` (lo escribió
  una sesión analista; quien implementa no ha leído Linux). Las carpetas son como en ChromeOS (decisión del usuario,
  2026-12-05): lo de DashOS va detrás del trait `Ficheros`, por caminos desde la raíz del montaje.
- `caja-linux/vmm/src/virtio/fuse.rs`: INIT (7.23 en adelante; se responde 7.36 como mucho, con ASYNC_READ,
  BIG_WRITES, AUTO_INVAL_DATA y MAX_PAGES), LOOKUP, FORGET y BATCH_FORGET, GETATTR, SETATTR, OPEN, OPENDIR, READ, WRITE,
  READDIR, RELEASE, FLUSH, FSYNC, SYNCFS, STATFS, CREATE, MKNOD (solo ficheros), MKDIR, UNLINK, RMDIR, RENAME y RENAME2
  (NOREPLACE). Lo demás, el error que dice la especificación.
- Decisiones del lado que implementa: el ino es el nodeid y un nodeid no se reutiliza; los hijos se guardan por su
  clave sin mayúsculas, así "Foo" y "foo" son el mismo nodo; los nombres con ':' no valen (EINVAL), por los caminos de
  DashOS; como el servicio de archivos no pisa al renombrar, pisar es borrar y renombrar (no de golpe: spec §7, duda
  3); cambiar solo las mayúsculas pasa por un nombre de paso. Borrar algo abierto vale: el servicio sigue leyéndolo por
  su asa.
- `caja-linux/vmm/src/virtio/ficheros.rs`: el aparato (ID 26, dos colas de 128, etiqueta y una cola de peticiones en la
  configuración, tablas indirectas).
- Falta: el lado de DashOS (paso 2: el servicio de archivos, `CONFIG_VIRTIO_FS` en el invitado y montarlo) y "Compartir
  con Linux" en el explorador y Ajustes (paso 3).

### Comprobado

- `cargo test` de `caja-linux/vmm`: 10 pruebas nuevas del servidor (`tests/fuse.rs`, con carpetas en memoria y un
  invitado hostil) y `ficheros_por_la_cola` (por el transporte, con las cadenas partidas); el aparato también en
  `a_lo_loco`. `caja-linux-x86` compila para x86. Sin probar con un Linux de verdad.

## 2026-12-05: "Compartir con Linux", las carpetas compartidas en x86 (todo es una caja, tarea 4; lo pidió el usuario)

- Como en ChromeOS (S7): la caja Linux solo ve las carpetas de `Home:` que la persona comparte. La lista es
  `Home:Prefs/Linux/compartidas`, un camino por línea (`usuario/src/compartidas_linux.rs`).
- `usuario/src/ficheros_caja.rs`: el `Ficheros` del servidor FUSE sobre el servicio de archivos. La raíz del montaje es
  virtual: una entrada por carpeta compartida, con la lista releída cada segundo; en ella no se crea, borra ni
  renombra (EACCES). Los enlaces dan ENOENT.
- `caja-linux-x86` pone el aparato (virtio-fs, etiqueta "dashos", uid y gid 1100) si tiene la llave "archivos";
  `sesiones` le da `Home:` al entrar la persona.
- El invitado (`tools/caja_linux_invitado.py`): `CONFIG_VIRTIO_FS`, la línea de fstab que monta `/mnt/DashOS` y el
  enlace `/home/caja/DashOS`.
- El explorador: botón derecho sobre una carpeta de `Home:`, "Compartir con Linux" o "Dejar de compartir con Linux".
- Falta: dejar de compartir desde Ajustes; ceder a la caja solo las carpetas compartidas y no `Home:` entero (hoy el
  límite lo pone `ficheros_caja.rs`, no el servicio); ARM. Foot abre como root en `/`, así que su `~` no es
  `/home/caja` y el atajo `~/DashOS` no se ve desde él.

### Comprobado

- `make -C kernel x86-uso` con el disco de Arch rehecho, en QEMU con QMP: Ana crea `Home:Proyecto` y la comparte desde
  el explorador. En Foot, `/mnt/DashOS` lista `Proyecto` (1100:1100); `touch` y `cp /etc/os-release` crean
  ficheros ahí (426 bytes), y el explorador de DashOS los muestra en `Home:Proyecto`. Sin probar: dejar de compartir
  con la caja en marcha, renombrar y borrar desde Linux, y ARM.

## 2026-12-05: S47, tarea 1: la caja Linux ve tu Home en ~/Home (lo pidió el usuario)

- S47 (los ficheros vistos desde la persona): Linux ve siempre `Home:Linux` y `Home:Descargas` (se crean si faltan;
  `FIJAS` en `usuario/src/ficheros_caja.rs`) y las carpetas compartidas, todas en la raíz del montaje.
- El invitado (`tools/caja_linux_invitado.py`): el montaje pasa de `/mnt/DashOS` a `/mnt/Home`, con `~/Home` para
  root (los programas los abre el agente como root) y para caja. Las carpetas de usuario (`user-dirs.dirs`) apuntan a
  `~/Home/Linux/...` y Descargas a `~/Home/Descargas`; `dashos-carpetas.service` crea Documentos, Música, Imágenes y
  Vídeos en `Home:Linux` tras el montaje.
- El aviso del explorador al compartir dice `~/Home`.

### Comprobado

- `make -C kernel x86-uso` con el disco de Arch rehecho, en QEMU con QMP: en Foot, `/root/Home` tiene `Descargas` y
  `Linux` (1100:1100), `Linux` tiene las cuatro carpetas de usuario, `/home/caja/Home` es lo mismo; `cp /etc/os-release
  /root/Home/Descargas/` y el explorador de DashOS lo ve en `Home:Descargas`. Sin probar: que Firefox guarde de verdad
  en Descargas (lee `user-dirs.dirs`), y ARM.

## 2026-12-09: el globo ya no para la máquina Linux (lo contó el usuario)

En x86, con Arch y Firefox abiertos un rato, la máquina Linux se paró sola: "la vCPU 1 paró: motivo 6 en
0xffffffff817d053c (dirección 0x1c3e4008, código 0x400)", poco después de que el globo creciera ("crece hasta 1248 MB").

### La causa

- Al desinflar, `globo_caja.rs` pedía al kernel reponer las páginas y desmarcaba todas sin mirar cuántas había repuesto.
  El kernel se saltaba al reponer las de un objeto que tenía alguien más, la misma regla que al soltar. Y la RAM del
  invitado son trozos de 16 MB: cuando se abre una ventana, el puente de Wayland hace una vista de las páginas de su
  búfer, y desde ese momento todo el trozo "lo tiene alguien más". Las páginas que ya se habían soltado de ese trozo no
  se reponían nunca. El invitado las daba por suyas y, al tocarlas, el kernel no las tenía.
- Un acceso a una página de su RAM que no está salía como si fuera a un aparato. Si era al recorrer sus tablas o con
  una instrucción que no se descodifica (código 0x400 es la salida de NPT de AMD), el kernel paraba la máquina (motivo
  6). Si era un MOV, peor: la lectura o la escritura iba al servicio como si fuera un aparato y se perdía.
- Lo mismo en ARM: el mismo código del kernel y de `globo_caja.rs`. Allí el acceso acababa en un aborto para el
  invitado o en el motivo 6.
- Comprobado antes de arreglar, con la prueba nueva de `arranque-virt-vm` sobre el kernel viejo: el invitado que toca
  una página soltada sale como una lectura de aparato en 0x40001000, y el servicio, al mirarla, muere ("excepción de
  clase 0x24 ... FAR 0x10001000"). Lo de reponer con una vista viva sale del código: la misma comprobación que hace que
  soltar dé 0 con una vista (`con_vista == 0`, prueba de antes) mandaba saltar la página al reponer.
- Por qué "DashOS recuperó 64 MB" de 672: por esa misma regla, al soltar se saltan las páginas de los trozos que ve el
  compositor. Eso es correcto (no se puede devolver al sistema una página que ve otro), pero el mensaje decía "el
  invitado dio 672 MB", que era todo su globo, no lo que dio en ese paso. Y `sesiones` comparaba con "0 KB" porque solo
  apunta lo cobrado al mandar un aviso de memoria baja, y esa vez la caja devolvía por su cuenta.

### El arreglo

1. Kernel (los dos, `base/hiper.rs` y `base/x86_64/hiper.rs`): reponer vale con cualquier objeto (no suelta nada).
   Devuelve cuántas de las primeras de la tabla están ya (las que estaban cuentan) y se para en la primera que no puede
   poner; en x1, las nuevas.
2. Kernel: una salida nueva, la 9, `SIN_PAGINA`. Un fallo de NPT/EPT (x86) o de traducción de la etapa 2 (ARM) en una
   página de la RAM que soltó el globo ya no es un aparato ni un fallo, aunque sea al ejecutar o al recorrer las tablas
   del invitado: se dice al servicio sin parar la máquina, con el PC sin mover.
3. `globo_caja.rs`: el mapa solo pierde una página cuando el kernel dice que la tiene. Al desinflar, se reintenta lo que
   falte durante 100 ms como mucho antes de contestar. Lo que quede se repone cuando el invitado lo toque (`falta`, con
   `SIN_PAGINA`; los dos servicios la atienden) o cuando lo use un aparato (`libre`). Sin memoria ni así, la vCPU espera
   10 ms y vuelve a entrar. Se dice una vez por la serie ("no hay memoria para devolver al invitado...") y otra cuando
   vuelve a haber.
4. Los mensajes: "el invitado dio N MB (su globo tiene M MB); DashOS recuperó K MB de su RAM", con N lo que subió el
   globo desde el aviso. Si K es menor, se dice por qué. `sesiones`: sin aviso pendiente, "suelta memoria por su cuenta"
   y lo cobrado, sin comparar con nada.

### Comprobado

- `make -C kernel arranque-virt-vm` (ARM): pasa. "con una vista de otra página, repone 1 (de 1 soltada); el invitado
  toca una soltada: sigue con ella a cero (HVC #0 con x0 = 7), el servicio ve 0x7"; reponer las que ya están da 2, con
  0 nuevas.
- `make -C kernel prueba-x86 ACCEL=kvm` (KVM anidado, AMD): pasa. "[maquina] globo: el invitado toca 5 páginas soltadas
  (MOV y REP STOSL), se reponen y sigue: bien". REP STOSL no se descodifica: antes habría parado la máquina (motivo 6),
  como lo del usuario.
- `caja-linux/vmm`: `cargo test`, 107 pruebas, pasan. `caja-linux-x86` y `sesiones` de x86 compilan.
- `make -C kernel arranque-virt-linux` (ARM, Linux de verdad): pasa. El globo va y vuelve dos veces: "el invitado dio
  64 MB (su globo tiene 64 MB); DashOS recuperó 64 MB de su RAM", `sesiones` "bien" y "vacío; ... 16384 páginas
  repuestas".
- `make -C kernel prueba` (las del PC y el arranque en `raspi4b`): pasa.

### Sin probar

- La caja Linux de x86 con Arch y Firefox (`make x86-uso-linux`, a mano; no hay prueba automática): el caso del usuario
  tal cual. Tampoco el camino sin memoria de verdad (reintentos, espera de 10 ms y los dos avisos por la serie): solo
  se ha leído.
