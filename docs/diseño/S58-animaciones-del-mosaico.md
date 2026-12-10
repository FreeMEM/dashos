# S58: animaciones del mosaico y de las ventanas

Petición del usuario (2026-12-09): que el mosaico, al desplazarse de un lado a otro, tenga animaciones "chulas,
futuristas", como las de Hyprland y niri. Eligió, a partir de un vídeo de Hyprland ("Rate this animation"), estos
cuatro efectos:

1. **Rebote elástico.** Las ventanas y la vista del mosaico se pasan un poco de su sitio y vuelven, como un muelle.
2. **Aparecer creciendo** (popin). Una ventana nueva sale pequeña desde su centro y crece. Al cerrarse, se encoge y
   se desvanece.
3. **Deslizar con fundido** (slidefade). Al desplazar el mosaico o cambiar de escritorio, lo que sale resbala de lado
   y se funde, y lo que entra hace lo contrario.
4. **Borde que gira.** El borde de la ventana activa es un degradado de colores que da vueltas sin parar.

Más adelante elegirá otros de los vídeos de Burn My Windows y de niri (quemar, cristal roto, píxeles, fallos de
imagen...): van en una segunda parte, sobre lo de aquí.

## Lo que ya hay

- `wayland/src/efectos.rs`: qué efecto lleva cada cosa en cada momento (siempre, al abrir, al cerrar, con el puntero
  encima), en `ENV:Desktop/effects` (S53: antes `ENV:Escritorio/efectos`), una línea por efecto. Hoy el compositor pinta `neon` y `fijo` en el borde de
  las cajas, y `destello` al abrir y al cerrar.
- `wayland/src/mosaico.rs`: la vista del mosaico se desplaza para que la columna con el foco se vea entera, hoy de
  golpe o con un paso lineal.

## Cómo

- **Curvas** (`kit`, con enteros, sin FPU): bézier cúbica por tabla (como las de Hyprland: cuatro números) y un muelle
  amortiguado (rigidez y amortiguación, como niri), resuelto por pasos de tiempo fijo. El rebote elástico es un muelle
  poco amortiguado, o una bézier que pasa de 1.
- **Lo que se anima**, cada cosa con su curva y su duración en `ENV:Desktop/effects` (claves en inglés, S53; entre
  paréntesis, cómo quedaron):
  - `mosaico.desplazar` (`tiling.scroll = slide`): la vista al cambiar de columna (con muelle de serie).
  - `ventanas.mover` (`windows.move = slide`): las ventanas que se apartan o cambian de sitio.
  - `ventanas.abrir` y `ventanas.cerrar` (`windows.open`, `windows.close`): `crecer` (`grow`, popin, con su tamaño de
    partida, `scale=80` de serie) además de `destello` (`flash`) y `desvanecer` (`fade`).
  - `escritorios.cambiar` (`workspaces.switch`): `deslizar`, `deslizar-fundido` o `ninguno` (`slide`, `slide-fade`,
    `fade`, `none`).
  - `bordes.activa` (`borders.active`): `giro` (`spin`: degradado de dos o tres colores, de serie los del tema, que
    gira con su periodo), además de `fijo` (`solid`) y `ninguno`. Vale para todas las ventanas, no solo las de las cajas.
- **El coste sin GPU.** El compositor pinta con la CPU:
  - Desplazar y rebotar solo cambian dónde se copian las ventanas: casi gratis.
  - Desvanecer y fundir mezclan cada píxel: se limitan a la zona que cambia y a la duración (150 a 400 ms).
  - Crecer escala la ventana en cada cuadro: con vecino más cercano mientras se mueve, y el último cuadro, nítido.
  - El borde que gira solo repinta la tira del borde, a pocos cuadros por segundo.
  - Si el cuadro no llega a tiempo, se salta pasos en vez de ir lento (la animación acaba cuando toca). Con la GPU
    (S38), los mismos efectos van por ella.
- **Menos movimiento** (Accesibilidad): todo sin animar, salvo un fundido corto.
- **En Ajustes > Apariencia > Efectos**: cada cosa con su lista, una vista previa y tres perfiles de serie:
  "Sobrio" (sin rebote ni giro), "Vivo" (los cuatro, de serie) y "Ninguno".

## Orden

1. Las curvas (bézier y muelle) en `kit`, con pruebas de PC. **Hecho** (2026-12-10): `wayland/src/curvas.rs`, que el
   kit da como `kit::curvas` (viven en `wayland` porque el kit depende de él y el compositor las usa).
2. Desplazar el mosaico y mover ventanas con muelle y rebote. **Hecho**: `wayland/src/animaciones.rs` (las ventanas
   de la tira van a su sitio por la curva; si otro las mueve por el camino, se olvida).
3. Crecer al abrir y encoger al cerrar. **Hecho**: la que se cierra, con una foto de sus píxeles justo antes de irse
   (al destruirse su toplevel o su superficie, al quedarse sin búfer o al irse su programa). El pintor no escala, así
   que cada cuadro lleva una copia escalada; con los 16 MB del compositor, una ventana de más de unos 330.000 píxeles
   (`efectos::MAX_PX_ANIMACION`, contando lo que se pasa al rebotar) no crece: se funde con sus capas, y al cerrarse se
   va sin más. A 1920 x 1080 son casi todas las del mosaico (las capturas lo vieron: el compositor se caía por memoria).
   Queda que el pintor sepa escalar una capa (también el remoto, el de la GPU), para que crezcan todas.
4. Deslizar con fundido al cambiar de escritorio. **Hecho**, en vertical (los espacios van uno debajo de otro, como en
   niri y como Super+U/I). Al desplazar el mosaico no se funde: va con muelle, que se ve mejor y cuesta menos.
5. El borde que gira. **Hecho**: 3 px por fuera de la ventana activa, a 15 cuadros por segundo; de serie, el
   primario, el contenedor terciario y el secundario del esquema.
6. El panel de Efectos en Ajustes con los perfiles. **Hecho**, como una categoría más al final (Ajustes > Efectos, como
   Ventanas: así no cambia el orden de Tab de Apariencia), sin vista previa. Llega al compositor por la petición
   `efectos` de `dashos_tema_v1` (versión 11).

Pruebas: `cargo test` en `wayland/` (`curvas`, `efectos`, `tests_animaciones`). Las capturas y los GIF, con
`tools/x86_animaciones_capturas.py` (con los efectos más lentos, para que se vean con capturas cada 0,1 s). Queda la
prueba de arranque que captura cuadros de cada animación y la vista previa del panel.

Cada paso, con una prueba de arranque que captura varios cuadros de la animación y comprueba que se mueven y que
acaban en su sitio, y un GIF o unas capturas para el usuario.

## Segunda parte

Los efectos que el usuario elija de Burn My Windows, nirimation y liixini/shaders (MIT los dos de niri). Los más
pesados (fuego, cristal roto, goma), cuando haya GPU, o a pocos cuadros por segundo hasta entonces.
