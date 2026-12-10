# S59: los paneles del escritorio, a gusto de cada persona

Lo pidió el usuario (2026-12-10): "El panel que aparece a la izquierda con los procesos y a la derecha que se ven los
discos montados deberían poder configurarse para que se muestren o no y poder colocarlos donde el usuario quiera
presionando alguna tecla que permita moverlos y redimensionarlos".

Los dos paneles:

- **El panel del sistema** (izquierda): el de `fondo` (`usuario/src/fondo_panel.rs`, `docs/bitacoras/trasfondo.md`).
  Reloj, CPU, memoria, procesos, discos y red. Una capa de fondo (0) sin zona propia (-1) y sin región de entrada: los
  clics pasan a lo de debajo. Ya tiene en Ajustes > Escritorio enseñarlo y su esquina (`ENV:Desktop/monitor`).
- **El panel de los discos** (derecha): el de `workbench` (`discos_modelo.rs`, `discos_ajustes.rs`). Una capa de abajo
  (1) sin zona (0): va en lo que dejan las barras. Recibe clics (abrir, menú). Sus ajustes, en `ENV:Desktop/disks`
  (Ajustes > Dock: lado, altura, tamaño).

## Lo decidido

Lo propuesto al usuario, que vale si no dice otra cosa:

- **Mostrar u ocultar**: un interruptor por panel en Ajustes > Escritorio.
- **Mover**: mantener la tecla Amiga (Super, la de Windows en un PC) y arrastrar el panel con el botón izquierdo.
- **Redimensionar**: con Amiga, arrastrar un borde o una esquina del panel con el botón izquierdo; o, con Amiga, el
  botón derecho en cualquier sitio del panel (desde la esquina más cercana). El contenido se adapta: más o menos
  filas de procesos, más o menos tarjetas de discos. Hay un mínimo.
- **Se guarda por persona**, en su `ENV:` (y en `ENVARC:`, para que siga al volver a entrar). En Ajustes, "Volver a su
  sitio" lo deshace.

## Lo que ya hace Amiga con el ratón

Mirado en `wayland/src/escena.rs` (`raton`, `rueda`, `tecla`):

- Amiga + botón izquierdo sobre una ventana la arrastra (H9). El gesto nuevo es el mismo: así es coherente.
- Amiga + rueda cambia de espacio de trabajo (S52). No se toca.
- Amiga sola, al soltarla, abre el lanzador (S10). El gesto la anula, como ya hace arrastrar una ventana.
- Amiga + botón derecho no hace nada hoy. El botón derecho solo, sobre una ventana con menús, los abre en la barra;
  sobre el panel de los discos, su menú. Con Amiga no choca con ninguno.
- Las teclas con Amiga (A, W, L, Q, R, T, U, I, 1 a 9, flechas...) no se tocan.

Regla: con Amiga, si bajo el ratón hay una ventana, se mueve la ventana (como hasta ahora). Si no, y hay un panel, el
panel. Un panel tapado por una ventana no se coge a través de ella.

## Cómo se hace

### Quién mueve: el compositor

El panel del sistema no recibe el ratón (no tiene región de entrada), y un programa sin teclado no sabe si Amiga está
pulsada. El compositor sí lo sabe todo. Así que el gesto lo lleva el compositor, y el programa solo se entera al final.

Protocolo (`dashos_tema_v1`, versión 12):

- Petición `panel_movil(superficie, ancho_min, alto_min)`: la capa `superficie` (del mismo programa) se puede mover y
  redimensionar con Amiga, sin bajar de ese tamaño. Con 0 y 0, deja de poderse. Si no es una capa suya, nada.
- Evento `panel_movido(superficie, x, y, ancho, alto, area_ancho, area_alto)`: al soltar el botón. Dónde quedó y qué
  tamaño quiere la persona, respecto al rectángulo en el que se ancla la capa (la pantalla para una capa con zona -1;
  lo que dejan las barras para una con zona 0), y lo que mide ese rectángulo.

Mientras dura el gesto:

- **Mover**: el panel va con el ratón. El compositor le pone anclas arriba e izquierda y los márgenes de donde va,
  como si los hubiera pedido el programa (en lo pendiente y en lo actual: un commit del programa antes de enterarse
  no lo devuelve a su sitio).
- **Redimensionar**: el panel no cambia hasta soltar. Se ve una guía (el rectángulo translúcido del color del tema,
  como la guía del mosaico de S52) con el tamaño nuevo. Al soltar, el compositor pone el sitio y el tamaño nuevos en el
  estado de la capa, y el programa pinta otro búfer de ese tamaño.
- Ni moviendo ni redimensionando sale el panel de lo que dejan las barras en su pantalla, ni baja del mínimo.

### Que no quede fuera

- Al colocar una capa que se puede mover (en cada commit, y al cambiar las pantallas), el compositor la mete en lo que
  dejan las barras de su pantalla si cabe. Así, al bajar de resolución o quitar una pantalla, sigue a la vista sin que
  el programa haga nada.
- El sitio se guarda pegado a los bordes más cercanos: un panel a la derecha guarda la distancia al borde derecho. Al
  cambiar de resolución sigue a la derecha. Si el tamaño guardado no cabe, se recorta a la pantalla.
- Cada panel sigue en la pantalla que tenía (la principal). Llevarlo a otra pantalla queda fuera de esta tarea.

### Dónde se guarda

Un fichero por panel, aparte de sus otros ajustes: `ENV:Desktop/monitor-place` (el del sistema) y
`ENV:Desktop/disks-place` (el de los discos). Aparte para que Ajustes, al guardar el resto con lo que tenía en memoria,
no pise un sitio recién movido. Formato de `clave = valor`:

```
x = right 148
y = top 68
width = 380
height = 620
```

`x` es `left N` o `right N` (la distancia a ese borde); `y`, `top N` o `bottom N`. Vacío o sin fichero: en su sitio
de siempre (las esquinas y lados de sus ajustes). Lo que no se entiende, también.

Lo escribe el propio programa al recibir `panel_movido` (`ESCRIBIR_ENV` y `GUARDAR_ENV` de `sesiones`, que deja a
`fondo` y a `workbench` escribir solo su fichero, como al dock el suyo). La lógica (del rectángulo al sitio, del sitio
a anclas, márgenes y tamaño, leer y escribir) va en `usuario/src/panel_sitio.rs`, sin nada de DashOS, probada en el PC.

### El contenido se adapta

- **Panel del sistema**: el ancho es el que se pida (de 240 a 800). El alto también. Si sobra alto, más filas de
  procesos (hasta 20). Si falta, primero sin gráficas, luego menos procesos (hasta 3), luego sin reloj, discos y red.
  La tarjeta ocupa todo el tamaño pedido.
- **Panel de los discos**: el ancho, el de las tarjetas (de 160 a 600). El alto, el del panel: caben las tarjetas que
  quepan y el resto no sale (como ya pasa en una pantalla baja, "no caben").

### Ajustes > Escritorio

Filas nuevas al final (las de antes no cambian de número):

- "Mostrar el panel de los discos en el escritorio: sí/no" (el `show` de `Desktop/disks`). El del sistema ya estaba.
- "Panel del sistema: en su sitio" o "movido (Intro: volver a su sitio)". Intro vacía `Desktop/monitor-place` y avisa al
  fondo.
- "Panel de los discos: en su sitio" o "movido (Intro: volver a su sitio)". Intro vacía `Desktop/disks-place` (el
  Workbench vigila `ENV:Desktop`).
- Una fila que explica el gesto: "Para mover un panel, mantén Amiga y arrástralo; para cambiar su tamaño, arrastra un
  borde (o usa el botón derecho)".

## Pasos

1. Este documento.
2. El compositor: `panel_movil` y `panel_movido` (versión 12), el gesto (mover en vivo, redimensionar con guía), meter
   en pantalla las capas que se mueven. Pruebas en `wayland/src/tests_paneles.rs`: mover, redimensionar por un borde y
   con el botón derecho, mínimos, no salir de la pantalla, una ventana encima gana, sin Amiga no pasa nada, el lanzador
   no se abre, cambiar de resolución, una capa de otro programa no se declara.
3. `panel_sitio.rs` con sus pruebas, y el permiso en `sesiones` para los dos ficheros.
4. `fondo`: declara su panel, lee y guarda el sitio, se adapta al tamaño.
5. `workbench`: lo mismo con los discos.
6. Ajustes > Escritorio: las filas nuevas, por catálogo.
7. Guion de arranque (`tools/guion_paneles.py`, `make -C kernel arranque-x86-paneles`, imagen de usar de x86 por QMP):
   entra Ana, mueve y redimensiona los dos paneles con Amiga, comprueba el sitio guardado en lo que dicen `fondo` y
   `workbench`, Ajustes > Escritorio con los interruptores, "Volver a su sitio", y capturas.
8. `docs/referencia/servicios.md`: el protocolo y los ficheros de `ENV:`.
