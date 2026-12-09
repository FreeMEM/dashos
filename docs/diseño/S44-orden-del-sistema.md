# S44. Cómo está organizado DashOS hoy, y cómo ordenarlo

Lo pidió el usuario el 2026-12-03: "lo veo un poco caótico; no sé dónde está nada, ni cómo se organiza el sistema de
archivos, dónde están las cosas de Amiga 68k y las de Linux, ni cómo interactúa el gestor de paquetes con todo esto".

Papel: análisis. Se miró el diseño (S4b, S5, S7, S8, S6b), el código de `inicio`, `tools/disco_archivos.py` y el
árbol real del disco de la imagen de x86 (`kernel/target/nvme-x86.img`, leído con la herramienta `ver` de `archivos/herramientas`).

## La respuesta corta

**El diseño ya es el del Amiga, y está bien pensado (S4b).** `SYS:` con `C`, `Libs`, `Devs`, `Storage`, `Prefs`,
`Tools/Commodities`; asignaciones por capas (usuario, paquetes, sistema); `Paquetes:` para lo instalado; `Home:` de
cada usuario, cifrado.

**Lo desordenado es el disco de hoy.** No sigue ese diseño por cinco motivos:

1. **La imagen de usar se hace con el disco de las pruebas.** `tools/disco_archivos.py` llena el disco con lo que
   comprueban las pruebas: `LEEME.txt`, `DeCarla/`, `Imagenes/raro`, `C/raro|nombre.txt`, bibliotecas rotas a
   propósito... Todo eso sale en la imagen que usas.
2. **`C` no es `C:`.** En el disco, el cajón `C` es el `Home:` provisional de Ana (sus fondos, sus ajustes, sus
   ficheros de prueba). En el Amiga, `C:` son las órdenes del Shell. Es lo que más confunde.
3. **Los programas del sistema no están en el disco.** El dock, la barra, el compositor, los controladores (NVMe,
   USB, sonido, red...) y las dos cajas van metidos dentro de la imagen del kernel (`inicio_x86_uso.rs`, 34
   programas). Por eso `Devs`, `Libs`, `L`, `System` y `Utilities` están vacíos o casi: los cajones existen, pero no
   hay nada dentro.
4. **Lo provisional se quedó.** `Paquetes:`, `Estado:` y `Work:` tenían que ser volúmenes; hoy son cajones de
   `SYS:` (`SYS:Paquetes`, `SYS:Estado`, `SYS:Work`). El cajón de la caja Amiga (`Caja:`) iba a ser `Home:Amiga`, y está
   en `SYS:Estado/Servicios/caja-amiga`.
5. **Cada mundo vive por su lado.** El AmigaOS del usuario es una copia dentro de `SYS:Amiga/AmigaOS`. La caja Linux
   es una partición aparte que DashOS no ve. Paq solo instala programas nativos, y solo de un repositorio de pruebas.

## Lo que hay hoy en el disco

| En el disco | Qué tiene hoy | Qué debería ser (S4b) |
|---|---|---|
| `C/` | El `Home:` provisional de Ana: `Fondos/`, `Prefs/`, `Privado/`, ficheros de prueba, y `Paq` y `Ordenes` | Las órdenes del Shell (`List`, `Copy`, `Paq`...) |
| `Programas/` | Siete programas de prueba (`hola`, `avisa`, `cambio`...): lo que lista el lanzador | No existe en S4b. Lo instalado va en `Paquetes:` |
| `System/` | Solo el Shell | Shell, Formatear, Discos, Instalar, Monitor del sistema, Usuarios |
| `Tools/Commodities/` | Exchange, Blanker, FKey, NoCapsLock | Igual: es lo único que ya está como en el Amiga |
| `Devs/`, `Storage/` | Cajones vacíos (con su subcajón) | Los controladores y sus listas: `Devs` los carga, `Storage` los guarda |
| `Libs/`, `L/`, `Fonts/`, `Classes/`, `Utilities/`, `Rexx/` | Vacíos | Lo suyo |
| `Prefs/` | Fábrica de `ENVARC:` (`Env-Archive/`), `Presets/`, la red, la zona, la fuente y, desde hoy, `Menu/` | Los editores de preferencias y lo de fábrica |
| `S/` | `Startup-Sequence`, `Shell-Startup`, `User-Startup`, y una de prueba | Igual |
| `Locale/` | Catálogos en inglés de los programas | Igual |
| `Amiga/AmigaOS/` | La copia del AmigaOS del usuario (3.517 ficheros) | Sin sitio en S4b |
| `Iconos/Linux/` | Los iconos de los programas de la caja Linux | Sin sitio en S4b |
| `Paquetes/` | Lo instalado con Paq (de prueba) | El volumen `Paquetes:` |
| `Estado/` | Cuentas, registros, lo de Paq, los cajones de los servicios (y el de la caja Amiga) | El volumen `Estado:` |
| `Work/` | Un repositorio de Paq de pruebas | El volumen `Work:` |
| `Fondos/` | Un fondo | `SYS:Prefs/...` o donde decida el fondo |
| `LEEME.txt`, `DeCarla/`, `Imagenes/` | Ficheros de las pruebas | Nada: fuera de la imagen de usar |

Además hay dos volúmenes cifrados, `Ana` y `Carla`: los `Home:` de verdad de cada usuaria, que se abren al entrar.

## Dónde está cada mundo hoy

### DashOS nativo

- **El sistema** (servicios, controladores, escritorio): dentro de la imagen del kernel, no en el disco. `inicio`
  los arranca de una tabla fija, con los permisos de cada uno.
- **Las órdenes** (`List`, `Copy`...): en un solo programa, `C/Ordenes`, más `C/Paq` aparte.
- **Los programas que lanza el menú**: `Programas/`. Hoy, solo de prueba.

### Amiga 68k

- **La caja** (el JIT y las bibliotecas del Amiga: exec, dos, intuition, graphics...): es un programa de DashOS,
  también dentro de la imagen. Sus bibliotecas están escritas en Rust y en C dentro de él; no son ficheros de
  `LIBS:`.
- **El AmigaOS del usuario** (su `Workbench`, sus `Libs`, `MUI`, sus programas de `Apps/`): una copia en
  `SYS:Amiga/AmigaOS`, que la caja ve como `AmigaOS:`. Se copia al hacer la imagen y nunca va a git.
- **Lo que la caja puede escribir**: solo su cajón, `Caja:` (`SYS:Estado/Servicios/caja-amiga`). `SYS:` es de solo
  lectura para ella.

### Linux

- **La caja Linux** es una máquina virtual con Arch Linux. Su disco es una partición aparte, detrás del de DashOS.
  DashOS no la ve por dentro.
- Lo que DashOS sabe de ella son dos listas que se sacan al hacer la imagen: los iconos (`SYS:Iconos/Linux`) y los
  programas del menú (`SYS:Prefs/Menu/Linux`).
- Compartir `Home:` con la caja (`/home/<usuario>`) está diseñado (S7) y no hecho.

## Cómo se instala hoy un programa

| Mundo | Cómo se hace hoy | Lo que falta |
|---|---|---|
| Nativo | En el Shell, `paq install <nombre>` (o `paq in`). Va a `Paquetes:<Nombre>`; con `--home`, a `Home:Paquetes`. Pide la confirmación de administrador. | Repositorios de verdad: hoy solo está el de pruebas (`Work:Repos`). Que lo instalado salga en el menú. |
| Amiga | No hay manera, salvo copiarlo al hacer la imagen o dejarlo a mano en `Caja:` | Que Paq instale paquetes Amiga en `Paquetes:Amiga/<programa>` (S8 lo tiene diseñado), y que Hangar le pida a Paq |
| Linux | `pacman` dentro de la caja, desde su terminal (Foot). Sin probar que dure: la imagen de usar de x86 rehace el disco en cada arranque | Que lo instalado salga en el menú y en el dock sin rehacer la imagen |

## Cómo interactúa Paq con todo esto

- **El motor**: el servicio `paq`, el único que escribe en `Paquetes:`. Nadie más puede.
- **Quién le habla**: solo `sesiones`, tras la confirmación del administrador (S6b). La orden `Paq` del Shell manda
  la petición por ahí.
- **Dónde deja cada cosa**: el cajón del programa en `Paquetes:<Nombre>`; lo suyo (versiones, generaciones, el
  cerrojo) en `Paquetes:Paq/`. Si el paquete trae `C`, `Libs`, `Devs`, `Fonts` o `Locale`, entran como su capa en las
  asignaciones (`C:`, `LIBS:`...), sin tocar `SYS:`.
- **Lo que falta** para que encaje con los tres mundos: paquetes Amiga (con su instalador, en una caja aparte, ya
  diseñado en S8), que Hangar sea el escaparate y le pida a Paq, y que el menú lea lo instalado.

## La propuesta: ordenar como el Amiga

La idea que mejor encaja con el Amiga es **separar la ROM del disco**:

- **La "ROM" de DashOS** es la imagen del kernel. Lleva solo lo justo para leer el disco y entrar: la consola, el
  controlador del disco, el servicio de archivos, `sesiones` y el compositor. Como el Kickstart.
- **Todo lo demás sale de `SYS:`**, con el árbol de S4b:
  - **`SYS:Devs/`**: un fichero por controlador (USB, red, sonido, GPU...). `inicio` carga los de `Devs` al
    arrancar. Arrastrar uno a `SYS:Storage/Devs` lo desactiva. Igual que `DEVS:DOSDrivers` y `Storage` en el Amiga.
    Los permisos de cada controlador (sus registros, sus interrupciones) van en su icono o en un fichero al lado, en
    vez de en la tabla de `inicio`.
  - **`SYS:System/`**: el escritorio (barra, dock, Workbench, explorador, Ajustes, Monitor del sistema, Discos).
  - **`SYS:Tools/Commodities/`**: los commodities, como hoy. Lo que se arranca solo, desde `WBStartup`.
  - **`SYS:Utilities/`**: MultiView, el editor de texto, los visores.
  - **`SYS:C/`**: las órdenes del Shell, una por fichero o todas en `C/Ordenes` con un nombre por orden.
- **Los tres mundos, cada uno con su sitio fijo**:

```
SYS:                      el sistema (de solo lectura)
  C/ Devs/ Storage/ Libs/ L/ Fonts/ Locale/ Prefs/ S/ System/ Tools/ Utilities/ WBStartup/
  Amiga/                  la caja Amiga: su Kickstart libre y lo suyo de fábrica
Paquetes:                 lo instalado con Paq, para todos
  <Programa>/             un programa nativo
  Amiga/<Programa>/       un programa Amiga (de Hangar o de Aminet)
  Paq/                    lo de Paq (versiones, generaciones)
AmigaOS:                  el AmigaOS del usuario, si lo tiene (su Workbench, MUI, sus Apps)
Linux:                    la caja Linux vista desde DashOS (solo para mirar)
Home:                     lo de cada usuario, cifrado
  Amiga/                  lo que escriben sus programas Amiga (el Caja: de hoy)
  Linux/                  su /home en la caja Linux
  Paquetes/               lo que instala él, sin administrador
Estado:                   cuentas, registros y los cajones de los servicios
Work:                     datos compartidos
```

- **El menú y Hangar leen lo mismo**: lo instalado en `Paquetes:` y `Home:Paquetes` (los tres mundos), más el
  AmigaOS del usuario y los `.desktop` de la caja Linux.

## Por partes

Cada parte, un PR pequeño a `main`:

1. **Separar el disco de usar del de pruebas.** Hecho en x86 el 2026-12-04 (`DASHOS_DISCO=uso`); falta ARM. La imagen de usar sin los ficheros de prueba (`LEEME.txt`,
   `DeCarla/`, `Imagenes/`, las bibliotecas rotas). Es lo que más se nota y lo más barato.
2. **`Home:` de verdad.** Que Ana use su volumen cifrado como `Home:` en todo, y que `C/` vuelva a ser solo las
   órdenes del Shell.
3. **`Paquetes:`, `Estado:` y `Work:` como volúmenes** (o asignaciones claras mientras tanto), y `Caja:` en
   `Home:Amiga`.
4. **Los programas del sistema, al disco.** Primero el escritorio (`System/`, `Tools/`, `Utilities/`); luego los
   controladores en `Devs/`, con `Storage/` para apagarlos.
5. **Paq con los tres mundos**: paquetes Amiga en `Paquetes:Amiga/`, Hangar pidiendo a Paq, y el menú leyendo lo
   instalado.

## Lo que el usuario tiene que decidir

1. **¿La "ROM" y el disco, como el Amiga?** Lo justo en la imagen y todo lo demás en `SYS:`. Recomendado: sí. Cuesta
   más que lo demás (los permisos de cada controlador pasan de la tabla de `inicio` a su fichero), pero es lo que
   hace que `Devs` y `Storage` funcionen de verdad.
2. **¿El AmigaOS del usuario como volumen propio (`AmigaOS:`)?** Hoy es un cajón de `SYS:`. Recomendado: volumen
   propio. Así se ve claro qué es del usuario y qué es de DashOS, y no cuenta como sistema.
3. **¿Los programas Amiga instalados en `Paquetes:Amiga/<programa>`?** Ya estaba en S8. Recomendado: sí.
4. **¿Por dónde empezar?** Recomendado: la parte 1, que limpia lo que se ve, y luego la 2.

## Decidido el 2026-12-04

El usuario: "sí a las decisiones que esperabas". Las cuatro, como se recomendaban:

1. **"ROM" y disco, como el Amiga**: lo justo en la imagen; los controladores en `SYS:Devs/` (y `SYS:Storage/` para
   apagarlos), el escritorio en `SYS:System/`, las órdenes en `SYS:C/`.
2. **`AmigaOS:` como volumen propio**, fuera de `SYS:`.
3. **Los programas Amiga que instala `Paq`, en `Paquetes:Amiga/<programa>`.**
4. **Se empieza por la parte 1** (la imagen de usar sin los ficheros de prueba) y luego la 2 (`Home:` de verdad, y `C/`
   solo con las órdenes del Shell).

Buscar archivos desde el menú (lo pidió el usuario, S43): la barra es un proceso del sistema y no lee `Home:`. Primero
se delega en el explorador, que corre como el usuario y ya busca; más adelante, si hace falta, un buscador del usuario
que solo le devuelve nombres a la barra.

**amipkg** (correo con su autor, Thomas Lübker, 2026-11-28 y 29): Hangar publicará su catálogo también en el formato de
amipkg (`packages.json` firmado) y enseñará la línea `amipkg install` de lo que ya está en su catálogo. Para DashOS: el
amipkg 68k funcionaría dentro de la caja Amiga como el cliente 68k de Hangar, instalando por su cuenta en el cajón de la
caja (decidido el 2026-11-15, S8); `Paq` sigue instalando en `Paquetes:Amiga/`. Que haya dos maneras de instalar un
programa Amiga está por estudiar en el proyecto Hangar (que `Paq` reconozca lo de amipkg, o al revés).

## La parte 2, por pasos (2026-12-04)

Hoy el escritorio nace antes de que entre nadie, como Ana (usuario 1000), y usa el cajón `C` del disco como su casa
(`FICHAS` de `usuario/src/bin/inicio.rs`). Lo que se lanza desde el Shell ya tiene el `Home:` de verdad: el volumen
cifrado de la persona. Los pasos, un PR cada uno:

- **2a. El Workbench y el explorador**: `Home:` es el volumen cifrado, que `sesiones` les da al entrar
  (`home_entrar`, con la orden nueva `VOL_RAIZ` del servicio de archivos, como `RAM_RAIZ`). Antes de entrar no tienen
  `Home:`; sus comprobaciones de `Home:` esperan a que entre. El disco de las pruebas lleva en el volumen de Ana lo que
  ellas usan de su casa (`poner` copia una carpeta entera). **Hecho.**
- **2b. El centro, el dock y la máquina de la caja**: el aspecto de las cajas (`Escritorio/cajas`) y la ROM de la
  máquina (`Amiga/maquina`) van en `ENV:` y se guardan por `sesiones`, como los demás ajustes en texto; antes de entrar
  nadie se quedan en uso sin guardarse. `sesiones` le da también al centro el `Home:` de verdad (`RECIBEN_HOME`): de ahí
  saca las ROM (`Home:Amiga/ROM`) y los temas de iconos (`Home:Iconos`). El dock no leía nada de `C`: su raíz pasa a un
  cajón suyo vacío. La máquina de la caja la lanza el kernel antes de que entre nadie (solo en las imágenes de prueba),
  así que no puede tener el `Home:` de una persona: su raíz pasa a su cajón (`Estado/Servicios/caja-maquina`), que hace
  de su `Home:` hasta que la lance `sesiones` como la persona. **Hecho.**
- **2c. El fondo**: `sesiones` le da también el `Home:` de verdad. Los fondos salen de `Home:Fondos` y, si no están, de
  `SYS:Fondos`; antes de entrar nadie, solo de `SYS:Fondos`, con el ajuste de fábrica
  (`SYS:Prefs/Env-Archive/Escritorio/fondo`). Ya no hay `Prefs/fondo`: lo elegido en Apariencia queda en
  `ENV:Escritorio/fondo` y el centro lo guarda en `ENVARC:`. El panel del monitor, en `ENV:Escritorio/monitor`. El
  centro y el fondo tienen un cajón suyo vacío como raíz, como el dock. En el disco de las pruebas, los fondos de prueba
  van a `SYS:Fondos` (las pruebas de Apariencia corren antes de entrar nadie) y el de fábrica es `enorme.png`; en la
  imagen de usar, `atardecer.png`. **Hecho.** Los cajones `C/Fondos` y `C/Prefs` se quedan vacíos hasta la 2d: el
  guion del selector cuenta las filas de `C`.
- **2d. El disco**: lo de `C` que es de Ana (`Fondos`, `Prefs`, `Privado` y los ficheros de prueba) va a su volumen;
  `C` se queda con las órdenes del Shell. Las pruebas que miran `C` (el selector, `hostil`, `ram`) se cambian a la vez.
  También `C/Prefs/amigaos`, que lee la caja Amiga (`SYS:C/Prefs/amigaos`, el AmigaOS del usuario): es de la máquina,
  y va a `SYS:Prefs`.

  **Hecho** (2026-12-04), con un cambio: los ficheros de prueba no van al volumen de Ana sino a un cajón del disco,
  `Pruebas`, porque las pruebas que los usan (`ficheros`, `ram`, `hostil`, el selector de prueba, el Shell) corren
  antes de que entre nadie, cuando el volumen cifrado aún está cerrado. El volumen de Ana ya llevaba su copia (2a). En
  la imagen de usar, `Pruebas` no está. `hostil` queda encerrado en `Pruebas` y el selector de prueba parte de ahí (en
  `Pruebas`, `Privado` es el único cajón: el guion baja una fila en vez de tres). `C/Fondos` y `C/Prefs` ya no
  existen; el ajuste del AmigaOS del usuario y la lista de sus programas van a `SYS:Prefs/amigaos` y
  `SYS:Prefs/programas-amiga`. En `C` quedan las órdenes del Shell.

## Lo que no se comprobó

- Que `pacman` funcione dentro de la caja Linux de la imagen de usar (red, espacio) ni que lo instalado dure.
- El disco de ARM: se miró el de x86. Los dos salen del mismo `disco_archivos.py`, así que deberían ser iguales.
