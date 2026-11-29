# S39. Tooltypes, puertos de guiones (el ARexx de DashOS) y lo que falta de DMS

Lo pidió el usuario el 2026-11-29: "el escritorio para el amiguero es algo ultra importante. Lo que podríamos hacer
es estudiar bien DMS ... y ver qué podemos hacer en el escritorio de DashOS para mejorarlo a tope. Por cierto, la
idea de los tooltypes de los iconos de Amiga siempre me ha encantado. El ARexx o su idea pero más segura y moderna,
también." Y: "esto debe funcionar también en la versión de x86-64 o PPC o la que hagamos".

Sigue a S10 (el escritorio), S11 (la API: un puerto por aplicación), S6 y S6b (permisos), S27 (el escritorio como
DMS, que ya se porta) y S29 (malware). Es diseño: no hay código todavía.

Fuentes de DMS: la documentación de duxlabs.dev (DMS 2.1 "Stormborn"): visión general, plugins, `dms ipc`, CLI,
capas, compositores, temas y bloqueo, leída el 2026-11-29. DMS es MIT (S27, sección 0).

## 1. En todas las arquitecturas

El escritorio ya corre en AArch64 (`make -C kernel arranque-virt`) y en x86-64 (X7, paso 4). Lo de este documento
tiene que seguir igual en las dos y en las que vengan (una PowerPC como anfitrión, por ejemplo). Reglas:

- **Todo es programa de usuario en Rust**, con el kit y la biblioteca del sistema (S11). Nada de ensamblador ni de
  `cfg(target_arch)` en el escritorio, los tooltypes o los puertos. Si algo necesita la máquina, lo pide a un servicio.
- **Los formatos en disco y en los canales no dependen del orden de los bytes de la máquina.** Lo nuevo es texto
  UTF-8; si hace falta binario, con un orden fijo y escrito en la especificación (little-endian). Los `.info` del
  Amiga son big-endian: se leen con un lector explícito, nunca copiando estructuras de memoria. Así, una máquina
  big-endian (PowerPC) lee los mismos ficheros.
- **Pruebas en las dos**: la lógica, con `cargo test` en el anfitrión; y cada pieza, con una prueba de arranque en ARM
  y otra en x86. Algo no está hecho si no pasa en las dos.

## 2. Lo que trae DMS 2.1 y DashOS no (comparado el 2026-11-29)

Lo de DashOS sale de S27 y de sus bitácoras (sin repasar el código pieza a pieza). Lo que ya se porta, en S27.

| Pieza | DMS 2.1 | DashOS hoy | Falta |
|---|---|---|---|
| Columnas de niri | Las da el compositor | Ventanas flotantes, espacios 1 a 9 | Oleada 4 de S27 |
| Isla y Punto (nuevos en 2.1) | Una píldora que se abre en lanzador, música, avisos, portapapeles, apagado...; o un punto que se puede arrastrar | No | Todo, tras las columnas |
| Lanzador | Modos: programas, ficheros, plugins; calculadora, emoji, web; barra compacta (Alt+Espacio) | Lista de programas con búsqueda | Ficheros, calculadora, órdenes, ajustes, iconos (S8) |
| Portapapeles | Historial de 100, búsqueda, borrado por días | Copiar y pegar con permiso (S29), sin historial | Historial (Super+V) |
| OSD | Volumen, micro, brillo, Num Lock, teclado, perfil de energía | Volumen | Los demás, según haya servicio |
| Dash del reloj | Resumen, Música, Fondos, Tiempo, Bienestar, Avisos | Resumen | Música (con sonido), Fondos, Tiempo (red) |
| Bloqueo | Huella y llave de seguridad; estilos del reloj y del campo; editor | Como DMS de serie | Estilos; huella y llave (hardware) |
| Fondos | De vídeo, por pantalla, se paran con pantalla completa | Imagen y transiciones | Vídeo (S33, códecs) |
| Temas | JSON, registro de temas, 9 esquemas de color | Temas del kit, color del fondo (C3) | Fichero de tema en texto, más esquemas |
| Densidad y estilo Classic | 4 densidades, estilo de un solo radio | No | Oleada 7 de S27 |
| Capturas de pantalla | Región, ventana, pantalla, con desplazamiento; editor | No (las pruebas usan QEMU) | Captura con el permiso de S6 |
| Bienestar digital | Límite diario y por programa | No | Más adelante |
| Plugins | QML dentro del escritorio, **con todos los permisos de la sesión** | No | Sección 5 |
| Automatización | `dms ipc call destino función`: unos 30 destinos | No (S27: "falta por guion") | Sección 4 |
| Apagar | Menú de apagado | Hecho en la rama `pi5-instalador` (APAGAR de `sesiones`), sin unir | Ponerlo en el panel |

Lo que DashOS tiene y DMS no: pestañas en el centro de avisos, "no molestar" con horario, y lo del Amiga (iconos,
cajones, la caja).

## 3. Tooltypes

En el Amiga, un icono lleva líneas `NOMBRE=valor` que configuran el programa al abrirlo desde Workbench, y se
cambian en "Información". Se quedan, con cinco mejoras.

### Dónde están

- **En el icono nativo** (S4b: `.info` con imagen PNG): los tooltypes van como texto UTF-8, una línea cada uno. La
  orden `Info` los enseña y los cambia desde el Shell.
- **En los `.info` del Amiga**: se leen y se cambian igual, en "Información", y al guardar se respeta su formato. La
  caja los ve como siempre.
- Un tooltype entre paréntesis, `(NOMBRE=valor)`, está apagado, como en el Amiga. En "Información" es una casilla.

### Las mejoras

1. **Una sola plantilla para el Shell y el icono.** Cada programa declara sus opciones una vez, con la plantilla de
   `ReadArgs` del Amiga (`FICHERO/A,ANCHO/N,OSCURO/S`). Sirve para los argumentos del Shell y para los tooltypes, con
   los mismos nombres. El kit se lo da ya leído al programa, venga de donde venga.
2. **Con tipo y ayuda.** La plantilla dice el tipo (sí o no, número con mínimo y máximo, texto, fichero, una de
   varias) y una frase de ayuda traducida. "Información" enseña un formulario: un interruptor, un deslizador, un
   desplegable. El texto libre de siempre queda a un clic, y los tooltypes que el programa no conoce se conservan.
3. **Se comprueban antes de abrir.** Un valor que no vale se dice en llano ("ANCHO tiene que ser un número entre 1 y
   4096") y no se abre el programa a medias.
4. **Son datos, nunca órdenes ni permisos.** Un tooltype no da permisos: los permisos van por S6 y Paq. Si un icono
   que vino de fuera (de otro dueño, descargado o de un disco ajeno) apunta a una herramienta que no está instalada, o
   a una de fuera de `SYS:` y `Paquetes:`, se pregunta antes de abrirla (S29).
5. **Varios iconos a la vez.** "Información" de varios iconos cambia un tooltype en todos.

Los tooltypes que ya usa el diseño: "de fondo" (S2), la ficha de una pantalla del Amiga (S23) y los monitores de
`DEVS:Monitors` (S4b).

## 4. Puertos de guiones: el ARexx de DashOS

En el Amiga, cada programa abre un puerto con nombre. Un guion le manda órdenes de texto y recibe un código (`RC`) y
un resultado (`RESULT`). Con eso se automatizaba todo. Pero cualquier programa podía mandar a cualquier otro
cualquier cosa, y las órdenes eran una cadena que el receptor partía a su manera.

En DashOS se mantiene la idea y se cierra lo que estaba abierto.

### Cómo es

- **Un puerto es un nombre público sobre un canal del micronúcleo** (S1, S11): `EXPLORADOR.1`, `COMPOSITOR`,
  `BARRA`, `AVISOS`. El kit crea uno por aplicación, sin escribir nada, con los menús como órdenes (S11).
- **Cada orden lleva su plantilla**, la misma de la sección 3: `ABRE CAJON/A,VISTA/K`. Los argumentos viajan ya
  separados y con su tipo, no como una cadena. Así no hay inyección de órdenes.
- **Se describe solo.** `Puerto LISTA` dice los puertos abiertos, y `Puerto EXPLORADOR.1 AYUDA` dice sus órdenes y sus
  plantillas, como `dms ipc list`.
- **La respuesta**: el `RC` del Amiga (0 bien, 5 aviso, 10 error, 20 fallo grave), un texto y, para Dash, un
  resultado con estructura (lista o registro).
- **Eventos**, que DMS no da hacia fuera: un guion se suscribe ("ventana abierta", "espacio cambiado", "disco
  metido") y recibe un mensaje cada vez. Con eso se hacen reglas del tipo "cuando pase X, haz Y", que se guardan
  como texto en `ENVARC:`.

### Con qué se escribe

- **Dash**, el lenguaje de DashOS, es el principal: un puerto es un objeto con métodos.
- **La orden `Puerto`** del Shell, para una orden suelta o un guion de Shell, como `rx` o `dms ipc call`.
- **ARexx de verdad, desde la caja Amiga**: el `RexxMast` de la caja ve los puertos nativos como puertos del Amiga,
  por un puente, y los guiones nativos ven los puertos de los programas 68k. Un guion ARexx de toda la vida puede
  mover ventanas de DashOS, y uno de Dash puede manejar un programa 68k. El puente pasa por los mismos permisos.

### La seguridad, lo que ARexx no tenía

- **Hablar con el puerto de otro programa pide permiso** (S6, "Puertos ARexx de otros programas"). Se da por
  programa de destino y por clase de orden. Se ve y se quita en Ajustes, en Permisos, o con la orden `Permiso`.
- **Cada orden tiene una clase**, que declara quien la ofrece: *consulta* (leer), *acción* (cambiar algo) o
  *delicada* (borrar, enviar, gastar, ver lo de otro). Las delicadas piden la confirmación de `guardian` si el guion
  no tiene ese permiso concedido de antes.
- **El receptor sabe quién le habla**: el canal le da la identidad del remitente, y puede negarse.
- **Un guion que vino de fuera empieza sin permisos** (S29) hasta que su dueño se los da.
- **Plazos**: una orden que no contesta se corta, y el guion recibe `RC` 20 con el motivo.
- **Registro**: Ajustes enseña qué guion habló con qué puerto y cuándo, para quien lo quiera mirar.

### Los puertos del escritorio

El equivalente de los destinos de `dms ipc`, cada uno con su servicio:

- `COMPOSITOR`: espacios de trabajo, ventanas (mover, enfocar, cerrar, columnas) y pantallas.
- `BARRA`, `DOCK`, `LANZADOR`, `PANEL`: abrir, cerrar, ocultar y mostrar.
- `AVISOS`: mandar un aviso, "no molestar" y el historial.
- `SONIDO`: volumen, silencio y salida.
- `FONDO` y `TEMA`: fondo, claro u oscuro, y acento.
- `SESIONES`: bloquear, apagar y reiniciar (estas tres, delicadas).
- `WORKBENCH`: abrir cajones, "Información" e iconos, como el puerto de Workbench de AmigaOS 3.5 (S10).

## 4b. Commodities, atadas a lo anterior

El usuario (2026-11-29): "También me gusta la idea de las commodities". Ya están diseñadas (S10, "Commodities y
Exchange") y hechas en main (`docs/bitacoras/commodities.md`): nadie recibe toda la entrada, cada commodity pide al
compositor solo lo suyo (una combinación de teclas, la inactividad, un comportamiento) con su permiso. Exchange es una
ventana y una orden. Blanker, NoCapsLock, FKey, ClickToFront y AutoPoint son nativas, y la caja tiene su
`commodities.library` (MUI 5 arranca con ella). Con este documento ganan:

- **Sus tooltypes de siempre, con la plantilla de la sección 3**: `CX_PRIORITY`, `CX_POPKEY` y `CX_POPUP`, como en el
  Amiga, más los propios de cada una (el plazo de Blanker, las teclas de FKey). "Información" de su icono los enseña
  como formulario, y la tecla se elige pulsándola.
- **Un puerto cada una** (sección 4): activar, desactivar, enseñar y quitar desde un guion, como pedía S10. Exchange
  pasa a ser un cliente más de esos puertos.
- **FKey lanza guiones de Dash**, además de programas: una tecla que mueve ventanas, cambia el fondo o manda órdenes
  a otro programa, con los permisos del guion (no los de FKey).
- **Commodities de terceros por Paq**, cada una con los permisos que declare ("atajos", "fondo"), como cualquier
  programa (S8).

Pendiente de antes, que sigue: las teclas de función solas (F1 a F12) como atajos globales (hoy hace falta Ctrl+Alt a
la vez, para no quitar teclas a los programas; pregunta 4) y Exchange como categoría de Ajustes.

## 5. Widgets de terceros, más seguros que los plugins de DMS

En DMS, un plugin es QML que corre dentro del escritorio, con todos los permisos de la sesión: lo dice su propia
documentación. En DashOS, un widget de terceros es un **programa aparte**: pinta su superficie en la capa que le toca
(la barra, el dock, el escritorio, el centro de control o el bloqueo) y habla con el resto por puertos. Solo tiene lo
que declara en su paquete (S8), y si se cuelga no tira el escritorio. Se instala con Paq, como cualquier programa.

## 6. Orden de trabajo propuesto

Cada paso, con sus pruebas en ARM y en x86 (sección 1).

1. **Las plantillas** (`ReadArgs` nativo, con tipos y ayuda) en el kit. Son la base de los argumentos, los tooltypes
   y los puertos.
2. **Los puertos**: el protocolo, la orden `Puerto`, los permisos y los puertos `COMPOSITOR` y `BARRA`. Es lo que S27
   dejó pendiente ("lo del ratón, también por guion").
3. **Los tooltypes**: en el `.info` nativo, "Información" con formulario y la orden `Info`.
4. **El puente con el ARexx de la caja.**
5. **Lo que falta de DMS** (sección 2), por las oleadas de S27, y los widgets de terceros.

## 7. Preguntas para el usuario (aceptadas las cuatro recomendaciones el 2026-11-29)

El usuario: "Sí a todo". Queda decidido: "puertos" y la orden `Puerto` para lo nativo, "ARexx" para la caja;
Dash como lenguaje de guiones, REXX solo en la caja; la Isla y el Punto después de las columnas de niri; y F1 a F12
solas para FKey, con la confirmación del usuario en Exchange.

1. **El nombre.** Recomiendo "puertos" para lo nativo y la orden `Puerto`, y dejar "ARexx" para el de la caja. Otra
   opción es llamar ARexx a todo, aunque el lenguaje principal sea Dash.
2. **El lenguaje.** Recomiendo Dash como lenguaje de guiones nativo, y REXX solo dentro de la caja, sin un intérprete
   REXX nativo.
3. **La Isla y el Punto de DMS 2.1.** Recomiendo dejarlos para después de las columnas de niri.
4. **F1 a F12 solas para FKey.** Hoy un atajo global necesita Ctrl y Alt a la vez. Recomiendo dejar que una commodity
   pida una tecla de función sola si el usuario lo confirma al darla en Exchange, porque así lo hacía FKey en el
   Amiga. El programa que la usaba se queda sin ella mientras tanto, y Exchange lo dice.
