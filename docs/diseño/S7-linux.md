# S7. Software de Linux

> **Nota del 2026-11-03 por la tarde.** El usuario decidió que lo nativo sea little-endian y solo la caja Amiga
> big-endian. Donde este documento dice big-endian para lo nativo, manda `PLAN.md`.

## El problema

El encargo pide que sea sencillo aprovechar software de Linux. Hay miles de programas que nadie va a reescribir para
DashOS: navegadores, ofimática, editores, herramientas de desarrollo.

Tres hechos marcan el diseño:

- **Los programas de Linux para ARM de 64 bits son little-endian**, y DashOS es big-endian.
- **Linux no es solo llamadas al sistema.** Un programa de escritorio espera también `/proc`, `/sys`, `/dev`, D-Bus,
  Wayland o X11, fuentes, temas y cientos de bibliotecas.
- **El principio 6 de S0**: Linux es un invitado, no manda en el diseño.

## Lo que se comprobó

- **La CPU admite procesos de usuario con su propio orden de bytes.** La prueba de S1 se amplió: el bit
  `SCTLR_EL1.E0E` se puede poner a 1 y se lee a 1 en QEMU `raspi4b`. Un kernel big-endian puede ejecutar programas
  de usuario little-endian. No se ha ejecutado aún un programa entero así.
- **QEMU y el firmware de la Pi 4 entran en EL2**, el nivel del hipervisor (S1). La Cortex-A72 tiene virtualización.
  Es ARMv8.0, sin VHE, así que un hipervisor necesita un trozo pequeño en EL2 y el resto en EL1, como KVM en las CPUs
  de esa época.
- **La lección de Microsoft.** WSL1 traducía llamadas de Linux a llamadas de Windows. Siempre faltaba alguna y algún
  programa fallaba, así que WSL2 pasó a ser una máquina virtual con un kernel de Linux de verdad. A cambio se perdió
  algo de integración con los ficheros.

## Las opciones

### A. Una capa de llamadas al sistema de Linux

Como WSL1, el Linuxulator de FreeBSD o Asterinas. Los programas de Linux corren directamente sobre el kernel de
DashOS, como procesos de usuario little-endian. Una capa traduce sus llamadas al sistema.

- Gana: es la mejor integración. Cada programa es un proceso más, con sus permisos (S6), sus ventanas y sus ficheros
  de verdad. No gasta memoria en un segundo kernel.
- Cuesta: hay que escribir cientos de llamadas al sistema. Asterinas lleva más de 200 y aún no ejecuta una
  distribución entera. Cada estructura que pasa por memoria (`stat`, `sockaddr`, `iovec`...) hay que darle la vuelta
  de little a big-endian. Y siempre quedará algo sin hacer, como le pasó a WSL1.

### B. Una máquina virtual con Linux: la "caja Linux"

Como ChromeOS con Crostini o Windows con WSL2. Un kernel de Linux de verdad corre en una máquina virtual. Las ventanas
de sus programas salen en el escritorio de DashOS.

- Gana: compatible con todo, porque es Linux de verdad. El orden de bytes da igual: el invitado pone su CPU en
  little-endian por su cuenta. Solo los dispositivos virtio, que son little-endian por norma, necesitan dar la vuelta
  a los bytes en el lado de DashOS.
- Cuesta: memoria. Un Linux mínimo con sus servicios gasta cientos de megas, mucho para una Pi 4 de 1 o 2 GB. Hay que
  escribir el hipervisor y los dispositivos virtio. Sin GPU en la máquina virtual: los programas dibujan por CPU.

### C. Portar programas a DashOS

Con una biblioteca de C POSIX nativa, se recompilan los programas para DashOS.

- Gana: programas nativos de verdad, en big-endian, con todo integrado.
- Cuesta: programa a programa. Los grandes, como Firefox, son proyectos enormes. Sirve para herramientas y
  bibliotecas, no para "todo Linux".

## Recomendación

**Las tres, en este orden, cada una para lo suyo.**

### Primero C: una biblioteca POSIX nativa

DashOS la necesita de todas formas. Muchas bibliotecas que usarán los propios servicios y aplicaciones están en C:
zlib, libpng, FreeType, HarfBuzz, SQLite, Lua.

- **Partir de relibc**, la biblioteca C de Redox. Está escrita en Rust, es casi POSIX, y está pensada para portar
  programas de C, C++ y Rust a un sistema que no es Linux. Licencia MIT.
- Con ella se portan las herramientas de línea de órdenes que DashOS quiera tener de serie.

### Después B: la caja Linux para lo grande

Para navegadores, ofimática y todo lo demás, una máquina virtual. Es el camino que eligieron Google y Microsoft
después de probar el otro.

- **Hipervisor en el kernel de DashOS**: un trozo pequeño en EL2 y la gestión en un proceso, como crosvm en ChromeOS.
- **Dispositivos virtio**: disco, red, consola, `vsock` para hablar con DashOS, `virtio-fs` para compartir ficheros y
  `virtio-gpu` en modo de dibujo por CPU (hecho en 2D; la GPU de verdad para el invitado, en S25: la V3D mediada en
  la Pi 4).
- **Ventanas**: dentro de la máquina virtual corre un compositor intermediario, como Sommelier en ChromeOS. Reenvía
  cada ventana de Wayland al compositor de DashOS, que la muestra como una ventana más, con mosaico y escritorios
  virtuales (S10). Para programas de X11, XWayland dentro de la caja.
- **Ficheros**: como en ChromeOS (decisión del usuario, 2026-12-05; cambia la de compartir `Home:` entero). La caja
  Linux no ve los ficheros del usuario hasta que él comparte una carpeta concreta ("Compartir con Linux" en el
  explorador). Lo compartido se ve dentro en `/mnt/DashOS/<carpeta>`, con los permisos del usuario (S6), y se deja de
  compartir en Ajustes. Va por virtio-fs. Un fichero suelto que se arrastra a una app de Linux llega solo él (S46).
- **Integración**: los programas instalados en la caja Linux aparecen en el lanzador de DashOS, con su icono. El
  portapapeles es común. Desde el Shell y los guiones de DashOS, la orden `Caja` (abajo, "La caja se deja mirar y
  mandar").
- **Distribución**: una que ya exista, con su propio gestor de paquetes dentro (ver la pregunta 2).
- **Memoria**: la máquina virtual pide memoria al arrancar y la devuelve cuando no la usa (globo virtio). Se
  recomienda para Pi 4 de 4 y 8 GB. En las de 1 y 2 GB es posible, pero justo.
- **Arranque bajo demanda**: la caja Linux no arranca con el sistema, sino al abrir el primer programa de Linux.
  Para servidores y contenedores, se activa como servicio y arranca con el sistema, con memoria reservada, apagado
  ordenado y puertos publicados (S14, "La caja Linux como servicio", decidido el 2026-11-10).

### Más adelante, quizá A

Cuando la caja Linux funcione, se puede estudiar ejecutar algunos programas sin máquina virtual, con la capa de
llamadas y procesos little-endian. Serviría para herramientas de línea de órdenes, que usan pocas llamadas. Asterinas,
con licencia MPL-2.0 como DashOS, es la referencia para escribirla en Rust. No es necesaria para la primera versión.

## Lo que hace falta en otras partes

- **El compositor de DashOS tiene que hablar Wayland**, o tener un servidor Wayland aparte que traduzca a su
  protocolo propio, como Exo en ChromeOS. Lo decide S9.
- **El hipervisor** es trabajo del kernel (S1) y de los controladores virtio (S12).
- **Los permisos** de la caja Linux siguen S6: la caja entera es una aplicación, como la caja Amiga.

## Lo que trae la caja de serie (2026-11-10)

Decidido por el usuario:

- **Arch Linux ARM**, con pacman para la línea de órdenes, las bibliotecas y los servidores.
- **Flatpak de serie**, con Flathub, para las aplicaciones de escritorio: tienen versión para ARM, no dependen de la
  distribución y van encerradas con permisos. Lo que una aplicación de Flatpak pide (red, ficheros, cámara) se enlaza
  con los permisos de DashOS (S6b): la caja Linux es una aplicación, y lo que pase de sus permisos lo pregunta DashOS.
- **Docker y Podman** se instalan con pacman: dentro hay un kernel de Linux de verdad, con namespaces y cgroups.
- **La terminal como la del usuario**: zsh con Oh My Zsh, el tema `agnosterzak`, `zsh-autosuggestions` y
  `zsh-syntax-highlighting`, `lsd` en vez de `ls` y `fastfetch` al abrir, con una fuente con los símbolos que usa el
  tema (una Nerd Font). Terminator como terminal, con sus ventanas en el escritorio de DashOS por Wayland. Es la
  configuración por defecto de la caja; cada usuario la cambia en su `~/.zshrc`.
- Lo instalado en la caja aparece en el lanzador de DashOS y en el escaparate de Hangar (S8).
- **Instalar no pide terminal.** Hangar instala y quita las aplicaciones de Flatpak con un clic, sin nombrar Linux
  ni la caja. pacman queda para quien abra la terminal.

## Decidido el 2026-11-15: dos perfiles de caja Linux, según la memoria

Decisión del usuario (apuntada también en `PLAN.md` de la rama `x86`). Sustituye a "solo desde 4 GB" (pregunta 3 de
abajo):

| Perfil | Para qué | Desde | Cómo |
|---|---|---|---|
| **Completa** | Escritorio, navegador, ofimática (Firefox, GTK, Wayland) | 4 GB | Como hoy |
| **Terminal** | Claude Code, herramientas, compilar | 2 GB | Sin escritorio; globo de memoria (virtio-balloon, ya hecho: aviso-cajas), memoria comprimida (S3) y carpetas compartidas con DAX (las páginas del fichero, sin copia) |
| Sin caja | — | 1 GB o menos (Pi 3, THEA500) | No se ofrece |

- El perfil lo decide el instalador según la memoria de la máquina, sin preguntar, y se cambia en Ajustes
  (categoría Caja Linux, S27). Pasar de terminal a completa es instalar el escritorio dentro de la caja; no hace
  falta otra caja. Eso lo hace entero un solo botón de Ajustes, y la orden `Caja` hace lo mismo: el usuario no
  instala nada a mano.
- **Los ajustes de la caja son un fichero de texto en `ENVARC:`** (S4b): perfil, memoria y distribución. El valor de
  serie sale de la máquina, y lo que diga el fichero lo pisa. Lo escriben Ajustes y la orden `Ajuste`; editarlo a
  mano vale igual. El nombre y el formato, por diseñar al hacerlo.
- **Claude Code en DashOS**: a corto plazo, dentro de la caja Linux (en los dos perfiles), con su terminal como ventana
  del escritorio de DashOS por el puente de Wayland y las carpetas del usuario compartidas; a largo plazo, terminal
  nativa sobre la capa POSIX con Node.js.
- En el código: hoy la caja decide la memoria del invitado por la de la máquina (`dashos::maquina::memoria_invitado`:
  256 MB con 2 GB, 512 con 4 GB, 1 GB con 8 GB o más). Falta el perfil de terminal (imagen sin escritorio, DAX en las
  carpetas compartidas), que el perfil, no solo la memoria, decida qué arranca, y que se lea el fichero de ajustes.

## Decidido el 2026-11-15: qué distribución lleva la caja

- **En PC (x86-64): Arch con los repositorios de CachyOS de serie** (pedido del usuario), del nivel que admita el
  procesador (x86-64-v3, v4 o znver4): paquetes compilados para procesadores modernos. Cuesta poco: CachyOS es Arch con
  repositorios añadidos, y la caja ya instala con `pacman`.
- **El kernel sigue siendo el nuestro** (mínimo, hecho para correr como máquina virtual): el kernel afinado de CachyOS
  y su planificador no se usan, porque quien reparte el procesador de verdad es DashOS.
- **En ARM: Arch Linux ARM**, como hasta ahora. CachyOS no tiene versión para ARM (mirado el 2026-11-15 en artículos y
  en su foro, no en sus anuncios oficiales).
- **La distribución se puede elegir**: la caja es una máquina virtual con su disco; no se ata a una sola. Nunca se
  pregunta: Arch de serie. Cambiarla es una línea del fichero de ajustes de la caja y una opción de la orden `Caja`
  que rehace la caja.

## La caja se deja mirar y mandar (repaso S36, 2026-11-15)

Sale de las dos preguntas de S0. Aquí se dice qué tiene que existir; el formato de cada cosa, por diseñar al hacerlo.

- **El disco de la caja se ve.** Lo que un programa de Linux guarda fuera de su casa (`/etc`, `/var`, lo instalado
  con pacman, los contenedores) vive en el disco de la caja. Ese disco se monta en DashOS como un volumen con nombre,
  `Linux:` (nombre provisional), de solo lectura desde fuera, y se abre desde el Workbench y el Shell. No hay
  almacenamiento opaco. Dónde vive el disco (hoy, una partición; S29 propone un fichero o un volumen con
  instantáneas) se dice en el mismo sitio.
- **La orden `Caja`**, en `C:`: estado, arrancar, parar, ejecutar un programa dentro y enseñar su registro. Lo
  ejecutado devuelve su salida y su código de error al guion de DashOS. También dice el perfil de cada caja (el de
  la caja Amiga, en S4).
- **Su registro**: la consola del kernel invitado y el motivo de un arranque fallido van a un fichero de texto en
  `Estado:Registros/` (S6). Se lee con `Caja` y con la orden `Registro`.
- **Si Linux mata un programa por memoria**, la caja se lo pasa a DashOS: aviso en llano ("Firefox se cerró porque
  la caja Linux se quedó sin memoria"), con un botón para darle más, y una línea en el registro.
- **Los puertos publicados** (S14: `servicio publicar caja-linux 80`, acción de administrador) tienen también su
  botón en Ajustes, y la lista de lo publicado es texto en los ajustes de la máquina (`Estado:Prefs`, S4b).

## POSIX nativo: el plan (2026-12-02)

Decidido por el usuario el 2026-12-02: va detrás de la caja Linux en x86, con paneles gráficos para administrar todo,
y abre la puerta a los programas de siempre (ssh, git, coreutils, vim...) compilados de sus fuentes en Hangar, y a
otros lenguajes nativos (Rust con `std`, C, Go...).

- **relibc con una plataforma nueva, `dashos`.** relibc separa lo que depende del sistema en su plataforma (hoy, Linux
  y Redox): ahí van las llamadas de DashOS y los servicios. Los descriptores de fichero viven en el propio programa
  (una tabla en relibc): cada uno es un fichero abierto en el servicio de archivos, un socket del servicio de red, un
  extremo de canal o una tubería.
- **Por fases**, cada una con sus pruebas y algún programa de verdad:
  1. Ficheros y la consola: `open`, `read`, `write`, `stat`, cajones, `getcwd`, el entorno, `exit`. Primeras pruebas:
     un `cat`, un `ls` y la suite de relibc que se pueda.
  2. Hilos: `pthread` sobre los hilos de DashOS y un futex (o su equivalente con los cerrojos que ya hay).
  3. Sockets: la API BSD sobre el servicio de red (`socket`, `connect`, `bind`, `listen`, `accept`, DNS). Con esto, ssh
     y git.
  4. `mmap` de ficheros, `poll`/`select`, temporizadores, `ioctl` de la terminal (para vim, top, btop).
  5. Señales (sobre los canales) y `posix_spawn`; `fork` quizá nunca, o emulado solo para `exec` inmediato.
- **Las herramientas**: clang con `--target` y el sysroot de relibc para C; un objetivo de Rust (`x86_64-unknown-dashos`
  y `aarch64-unknown-dashos`) con relibc como su libc, como hace Redox, para el `std`.
- **Dónde vive**: una bifurcación de relibc (MIT) como submódulo, como Emu68. Pendiente del sí del usuario (es crear un
  repositorio fuera).
- **Su panel**: lo que se instale con POSIX (usuarios Unix, rutas, `PATH`, variables) se ve y se cambia en Ajustes,
  no solo en la consola.

## Lo que queda abierto

1. ¿Este orden: biblioteca POSIX nativa, después caja Linux en máquina virtual, y la capa de llamadas solo si hace
   falta? Recomendado: sí.
2. ¿Qué distribución dentro de la caja Linux? **Decidido por el usuario (2026-11-10): Arch Linux ARM**, con pacman,
   como sus máquinas con CachyOS.
3. ~~¿La caja Linux solo en Pi 4 de 4 y 8 GB, o también en las de 2 GB con avisos?~~ Decidido el 2026-11-15: dos
   perfiles (arriba).

## Cómo encaja

- Con S0: principio 6; Linux es un invitado.
- Con S1: el hipervisor es una pieza del kernel. Asterinas es la referencia para la opción A.
- Con S3: memoria de la máquina virtual con globo. Para la opción A, la capa podría prometer de más dentro de un
  límite.
- Con S4b: `/home` es `Home:`, y los volúmenes salen en `/Volumes`. Los ajustes de la caja, en `ENVARC:`.
- Con S6: permisos tipo Flatpak, la caja entera como una aplicación.
- S8: los paquetes de Linux los gestiona la distribución de dentro; Hangar los enseña en su catálogo, e instala y
  quita los de Flatpak.
- S9: el compositor tiene que aceptar ventanas de Wayland.
- S12: controladores virtio en el lado de DashOS.

## Fuentes

- Crostini, Sommelier y crosvm: [contenedores y máquinas virtuales en ChromeOS](https://chromium.org/chromium-os/developer-library/guides/containers/containers-and-vms),
  [documentación de Chromium OS](https://chromium.googlesource.com/chromiumos/docs/+/master/containers_and_vms.md),
  [resumen de OSnews](https://www.osnews.com/story/30294/linux-apps-on-chrome-os-an-overview/) y
  [charla sobre la arquitectura de Crostini](https://webapp.prod.talks.gcp.uis.cam.ac.uk/talk/index/125134/).
- WSL1 frente a WSL2: [IT Writing](https://itwriting.com/blog/?p=11543),
  [IONOS](https://www.ionos.com/digitalguide/server/know-how/wsl2-explained.md) y
  [DEV Community](https://dev.to/akionsight/the-underlying-architecture-of-wsl-and-why-is-wsl-2-better-ba0).
- relibc: [repositorio](https://github.com/redox-os/relibc) y [objetivos de Redox](https://doc.redox-os.org/book/our-goals.html).
- Asterinas: ver las fuentes de S1.
- Prueba de `E0E`: `docs/diseño/pruebas/rust-be/LEEME.md`.

Lo que no se comprobó: ningún programa little-endian ejecutado de verdad en EL0, ni una máquina virtual dentro de
DashOS. El gasto de memoria de una caja Linux es una estimación.
