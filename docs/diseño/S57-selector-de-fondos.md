# S57: el selector de fondos

Petición del usuario (2026-12-09): algo como skwd-wall (github.com/liixini/skwd-wall, MIT), el selector de fondos que
se usa con niri y Hyprland. Eligió las cuatro partes: el selector con vistas, ordenar y filtrar, el fondo vivo, y el
vídeo con las descargas.

skwd-wall se mira como idea (qué hace y cómo se ve). Su código no hace falta: es Rust con Qt y GPU, y aquí el
compositor y los programas no tienen FPU. Todo se hace de nuevo sobre `kit`.

## Lo que ya hay

- `fondo` y `kit/src/fondos`: ajustes (llenar, encajar, centrar, mosaico, estirar), un fondo por pantalla
  (`image-<salida>`), uno para el modo oscuro, pase cada N minutos desde una carpeta, cinco transiciones (fundido,
  barrido, círculo, disolver, azar), fondos animados (aurora...) y efectos encima (luciérnagas, nieve), con tope de
  CPU.
- `kit/src/semilla.rs`: el color del tema sale del fondo (C3 de S10c).
- Ajustes > Apariencia > Fondos y la orden `Wallpaper`, que escriben `ENV:Desktop/wallpaper`.

Lo nuevo es la forma de elegir, no el motor.

## 1. El selector

Un programa nuevo, `wallpapers` (o una capa del propio `fondo`), que se abre encima del escritorio con un atajo
(Amiga+W, decidido por el usuario el 2026-12-09; cambiable en Ajustes > Teclado) y desde Apariencia > Fondos ("Abrir el selector"). Escape lo cierra sin
cambiar nada.

- **Tres vistas**, que se cambian con Tab o con botones arriba:
  - **Franjas**: un carrusel de franjas inclinadas (paralelogramos) que se abren al ponerse encima; la elegida, ancha.
  - **Cuadrícula**: miniaturas en rejilla, la de siempre.
  - **Panal**: hexágonos encajados.
- **Vista previa en vivo**: al pasar por una miniatura (ratón o flechas), el fondo de detrás cambia con su
  transición; Escape vuelve al de antes. Intro o clic lo deja.
- **Con varias pantallas**, el selector sale en la que tiene el ratón y pone el fondo de esa; con Mayúsculas, el de
  todas.
- **Miniaturas**: se hacen una vez y se guardan en `State:Wallpapers/miniaturas` (por nombre, tamaño y fecha), para
  abrir al instante. Se rehacen solas si el fichero cambia. (Al final, en `Home:Apps/wallpapers`: ver Estado.)
- **Animaciones**: entrada y salida cortas, y las franjas se mueven suaves. Con "menos movimiento" (Accesibilidad),
  sin animar.

## 2. Ordenar y filtrar

- **Por color**: cada fondo guarda su color semilla (`semilla.rs`, ya hecho) y se agrupa en 13 grupos (12 matices
  más grises). Una fila de puntos de color arriba filtra por grupo.
- **Favoritos** (estrella o tecla F), y filtros por carpeta (`Home:Wallpapers`, `SYS:Wallpapers` y las que se
  añadan), por tipo (imagen, animado, vídeo), por resolución (los que llenan la pantalla sin estirar) y por fecha.
- **Buscar** por nombre al teclear.
- Todo se guarda en `State:Wallpapers/indice` (texto, una línea por fondo).

## 3. El fondo vivo

Ya existe el pase cada N minutos. Se añade:

- **Al azar** (una vez, con un botón o la tecla R) y el pase en orden o al azar, desde los favoritos o desde un
  filtro.
- **Más transiciones**: persiana, rombos, espiral, píxeles que crecen, desplazar, cortina, y las que encajen con
  enteros. Cada una por pasos que solo tocan lo que cambia, como las de ahora.
- **Un pase por pantalla**, si se quiere distinto.

## 4. Vídeo y descargas

Van después de lo anterior, porque piden piezas que aún no están:

- **Vídeo de fondo** (el usuario lo usa a diario con mpvpaper): necesita un decodificador. En x86 y en `virt`, con
  el de la caja Linux (ffmpeg, por un canal: la caja decodifica y `fondo` pinta los cuadros), o con uno propio de un
  formato sencillo. En la Pi, con el decodificador por hardware cuando lo haya (S9). Con tope de CPU y pausa cuando
  el fondo está tapado. Su color semilla, del primer cuadro.
- **Descargas** (Wallhaven): necesita el https de Paq, que aún falta. Un buscador dentro del selector que baja a
  `Home:Wallpapers/Wallhaven` con su autor y su licencia apuntados al lado.

## Orden

1. El selector con las tres vistas, la vista previa y las miniaturas.
2. Color, favoritos, filtros y buscar.
3. Al azar y las transiciones nuevas.
4. Vídeo (primero x86 con la caja Linux).
5. Descargas, cuando Paq tenga https.

Cada paso, con sus pruebas de PC (`kit`) y una prueba de arranque que abre el selector, pasa por las vistas y elige
uno, con capturas.

## Estado (2026-12-10)

Pasos 1, 2 y 3 hechos, en la rama `selector-fondos`. Lo que ve un programa, en `docs/referencia/servicios.md` (el
evento `fondos` del compositor y el apartado del fondo de escritorio).

- **Hecho**: `wallpapers`, programa aparte (la pregunta abierta, resuelta así), con Amiga+W por el evento `fondos` de
  `dashos_tema_v1` (versión 10), la fila de Ajustes > Apariencia y `Wallpaper SELECTOR`; las tres vistas, la vista
  previa por `ENV:Desktop/wallpaper-preview`, la pantalla del ratón y Mayúsculas para todas, las miniaturas guardadas,
  las animaciones y "menos movimiento" (`selector-animation = off`); color, favoritos, filtros, buscar y el índice
  (`kit::fondos::selector`); al azar, el pase en orden o al azar de favoritos o del filtro, uno por pantalla y las seis
  transiciones nuevas (`blinds`, `diamonds`, `spiral`, `pixels`, `slide`, `curtain`). Prueba: `make -C kernel
  arranque-virt-selector`; capturas de x86 con `tools/x86_selector_capturas.py`.
- **Cambiado**: las miniaturas y el índice van en el `Home:` de cada persona (`Home:Apps/wallpapers/thumbnails` y
  `index`), no en `State:Wallpapers`: `State:` es de todos y va sin cifrar, y los favoritos y los fondos son de cada uno.
- **Falta**: cambiar el atajo en Ajustes > Teclado (ese panel aún no existe); "menos movimiento" sale del ajuste propio
  del selector, porque Accesibilidad aún no lo tiene; y los pasos 4 y 5.

## Preguntas abiertas

- ¿Programa aparte (`wallpapers`) o dentro de `fondo`? Propongo aparte: `fondo` sigue siendo el que pinta, y el
  selector, un cliente que le pide cambios por el mismo fichero de ajustes.
