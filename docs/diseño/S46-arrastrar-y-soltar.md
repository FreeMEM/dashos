# S46. Arrastrar y soltar entre programas

Lo pidió el usuario el 2026-12-05 ("diséñalo"), dentro de la tarea 4 de "todo es una caja" (portapapeles, ficheros y
sonido compartidos entre la caja Linux y DashOS). Es diseño: aún no hay código. Las preguntas del final ya tienen su
respuesta.

## Lo que hay hoy

- El explorador arrastra entre sus propias ventanas (copiar y mover; `usuario/src/bin/explorador.rs`, `Arrastre`).
  Eso no sale de su proceso.
- El compositor habla Wayland (S9). Wayland ya trae arrastrar y soltar: `wl_data_device.start_drag` y los eventos
  `enter`, `motion`, `leave` y `drop`. Va con las mismas fuentes, ofertas y tubos que el portapapeles. Hoy
  `start_drag` cancela su fuente en el acto (`wayland/src/portapapeles.rs`).
- Los programas de Linux llegan al compositor por el puente (`wayland/src/puente.rs`). El puente ya lleva las ofertas
  y los datos del portapapeles (`TUBO_NUEVO`, `TUBO_DATOS`, `TUBO_FIN`).
- La caja Amiga ya guarda las `AppWindow` y los `AppIcon` de sus programas (`caja/icono/src/wb.rs`). Les entregará
  sus `AppMessage` el día que algo suelte encima.
- S29 dejó la regla: soltar cuenta como entrada del usuario, igual que pegar.

## La idea

Un solo mecanismo para todos: el de Wayland, en el compositor. Los nativos, Linux y Amiga hablan con el compositor.
Lo que cambia entre ellos es solo cómo se traduce lo soltado al llegar.

Hay dos clases de cosas que arrastrar:

1. **Datos** (texto, una imagen, un enlace). Viajan como en el portapapeles: el compositor pasa un tubo de quien
   recibe a quien da, y no mira lo que va dentro.
2. **Ficheros.** Aquí no vale lo de Linux, que manda caminos ("file:///home/..."). En DashOS un programa no ve los
   ficheros del usuario solo por saber cómo se llaman (S6b, cajas nativas). Soltar un fichero en un programa tiene que
   darle ese fichero, como cuando lo elige en el selector. Para eso, el selector hace de portal.

## Datos: como el portapapeles, pero con el soltar

- **Empezar.** Un programa solo empieza a arrastrar con el botón pulsado sobre su propia ventana, con el número de esa
  pulsación (`serial`). Sin pulsación, o con una vieja, la fuente se cancela, como hoy. Así un programa de fondo no
  puede empezar un arrastre por su cuenta.
- **Durante el arrastre.** El compositor se queda el ratón: mueve el icono del arrastre y avisa a la ventana que hay
  debajo (`enter`, `motion`, `leave`). Esa ventana recibe los tipos (texto, imagen...), pero no los datos. Dice qué
  tipo y qué acción aceptaría (`accept`, `set_actions`). El puntero enseña si se puede soltar.
- **Soltar.** Al soltar el botón encima de una ventana que aceptó un tipo, esa ventana recibe `drop`. Solo entonces
  puede pedir los datos (`receive`). Vale para ella sola, durante `PEGAR_MS` (5 s), como al pegar. Si nadie aceptó,
  la fuente recibe `cancelled`.
- **Escape** cancela el arrastre en cualquier momento.
- **Acciones.** Entre programas distintos, copiar y nada más. Mover solo dentro de un mismo programa (el explorador
  sigue como está).
- **Encima del dock.** Pasar 1 s sobre el icono de un programa abierto trae su ventana para soltar encima. Pasar 1 s
  sobre otro espacio de trabajo cambia a ese espacio.

Lo que no se permite:

- Soltar en la pantalla de bloqueo, en `guardian` o en una sesión de detrás.
- Un icono de arrastre de más de 256 × 256 píxeles: se recorta. El icono va siempre pegado al puntero, para que no
  pueda hacerse pasar por un diálogo.
- Un tubo en el que la fuente no escribe, o escribe sin fin, no detiene al compositor (igual que en el portapapeles).
- La marca ámbar de la caja Linux (S29) sigue encima de sus ventanas durante el arrastre.

## Ficheros: el selector como portal

Funciona como el portal de documentos de Flatpak. Quien arrastra no manda caminos. Le da al selector la lista de
ficheros y recibe a cambio un billete. Lo que viaja por Wayland es el billete. Quien recibe el billete lo canjea en el
selector por los ficheros, pero solo si el compositor le confirma que hubo un soltar de verdad.

1. **Preparar.** Al empezar a arrastrar, el explorador manda al selector la lista de ficheros (orden nueva,
   "preparar"). El selector le devuelve un billete: 16 bytes al azar, que valen una vez y durante un minuto.
2. **Arrastrar.** El explorador ofrece el tipo `application/x-dashos-ficheros`, cuyo dato es el billete, y además
   `text/plain` con los nombres, para los programas que solo quieren texto.
3. **Soltar.** Al soltar, el compositor avisa al selector: "soltado de A en B". A y B son los programas, con la marca
   que el compositor conoce. Este aviso no lo puede falsificar nadie más: el compositor es el único que sabe que el
   usuario soltó.
4. **Canjear.** B lee el billete por el tubo y lo canjea en el selector (orden nueva, "canjear"). El selector solo
   entrega si el billete es de A, si hay un aviso de soltado de A en B de hace menos de 5 s, y si el billete no se ha
   usado. Entonces entrega lo mismo que "abrir": una asa por fichero, solo para leer, y su nombre. Nunca el camino.
5. **Registro.** El selector apunta cada entrega en los registros (S6, S29): de quién, a quién, cuántos ficheros y la
   hora.

Así, un billete robado no sirve: solo vale para el programa en el que el usuario soltó, y justo después.

**Quién puede arrastrar ficheros.** En la primera versión, los programas que ven todo `Home:` (el explorador, el
escritorio y el propio selector) y la caja Linux, solo con lo de sus carpetas compartidas. Un programa normal no puede ofrecer ficheros, porque el selector no puede comprobar
que esos ficheros sean suyos. Si uno ofrece el tipo, el billete no canjea nada (ver la pregunta 2).

**En qué se convierte el soltar al llegar:**

| Dónde se suelta | Qué pasa |
|---|---|
| Ventana de un programa nativo | Canjea el billete con la biblioteca (`dashos::soltar`, nueva) y recibe las asas |
| Icono del dock o del lanzador | Abre el programa con esos ficheros, como "Abrir con" |
| Ventana de un programa de Linux | La caja canjea el billete y pone los ficheros en la carpeta compartida (virtio-fs), en `/run/dashos/soltados/<n>/`, solo para leer. Al programa de Linux le llega `text/uri-list` con esos caminos del invitado |
| `AppWindow` o `AppIcon` de un programa de Amiga | La caja canjea el billete y entrega un `AppMessage` con un `WBArg` por fichero (cajón y nombre), en un volumen que la caja ve |
| Ventana de Amiga sin `AppWindow` | Nada, como en el Amiga |

**De Linux a DashOS.** La caja Linux solo ve las carpetas que el usuario comparte con ella, como en ChromeOS
(decisión del usuario, 2026-12-05; S7). Un programa de Linux ofrece `text/uri-list` con caminos del invitado. Si el
camino cae en una carpeta compartida, la caja ya tenía ese fichero: lo prepara en el selector como lo haría el
explorador, y llega a DashOS como un fichero más. Si cae fuera (por ejemplo, en `/tmp` del invitado), en la primera
versión no se pasa (ver la pregunta 3). El texto sí pasa siempre.

**De Amiga a DashOS.** Arrastrar iconos fuera de la caja Amiga necesita su Workbench, que aún no está. Se deja para
cuando esté.

## Fases

1. **Datos entre programas.** Arrastrar y soltar de Wayland en el compositor, con la regla del soltar, el icono, el
   puntero y Escape. Pruebas en `wayland/src/tests_*`, como las del portapapeles, con fuentes y destinos hostiles.
   Funciona ya entre nativos y con Linux por el puente (texto, imágenes).
2. **Ficheros entre nativos.** "Preparar" y "canjear" en el selector, el aviso del compositor, el explorador como
   fuente, el dock como destino, y `dashos::soltar` en la biblioteca.
3. **Ficheros con Linux.** Necesita virtio-fs (en marcha, con su especificación) y la carpeta de soltados.
4. **Ficheros con Amiga.** `AppMessage` a las `AppWindow` y `AppIcon` que ya se guardan.

## Respuestas del usuario (2026-12-05)

1. **Solo para leer**, como recomendado. Para cambiarlo, "Guardar como".
2. **Cualquier programa** puede arrastrar ficheros desde la primera versión, no solo el explorador, el escritorio y el
   selector. Antes hay que diseñar cómo dice el servicio de archivos "este fichero es suyo" (lo que un programa
   recibió, por el selector, al soltar o en su `Home:Apps/<app>`, S47): sin eso, el billete no canjea nada.
3. De Linux, un fichero **fuera de lo compartido** (fuera de `~/Home`, S47) **no pasa** en la primera versión.
4. Soltar ficheros en un **icono del dock** los abre con ese programa, como en macOS.

## Preguntas para el usuario (ya contestadas, arriba)

1. Soltar un fichero en un programa le da ese fichero **solo para leer**, como "Abrir" en el selector. Para cambiarlo,
   el programa usa "Guardar como". ¿Vale? Recomendado: sí. La otra opción es dar leer y escribir, como hace Android con
   "editar"; es más cómodo, pero un programa malicioso podría estropear lo que le sueltan.
2. ¿Pueden arrastrar ficheros **solo el explorador, el escritorio y el selector** en la primera versión? Recomendado:
   sí. Que un programa cualquiera arrastre los ficheros que le dieron pide que el servicio de archivos sepa decir "este
   fichero es suyo". Eso se diseña aparte.
3. De Linux a DashOS, un fichero **fuera de las carpetas compartidas**: recomendado no pasarlo en la primera versión. La
   otra opción es copiarlo a `RAM:Soltados/` y entregar esa copia.
4. ¿Soltar ficheros en un **icono del dock** los abre con ese programa? Recomendado: sí, como en macOS.

## Cómo encaja

S6 y S6b (capacidades, el selector como única puerta a los ficheros del usuario), S9 (Wayland), S10 (AppIcons donde
soltar ficheros), S29 (soltar es entrada del usuario), S7 y virtio-fs (la carpeta compartida), S4 (la caja Amiga y su
Workbench) y la tarea 6 de "todo es una caja" (las cajas nativas tipo portal), que usa el mismo selector.
