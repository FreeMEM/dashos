# S55: el centro de control se adapta a la ventana

Lo pidió el usuario (2026-12-09), con capturas: "el centro de control no se adapta bien, hay partes que no puedo ver"
(con la ventana a 930 × 700, la lista de secciones y Apariencia se cortan por abajo); en Centro de control, la lista de
mosaicos y sus botones "se ven fatal: no se sabe si es una lista o un texto ahí arrojado". "Hay que repasar todas las
secciones y que se pueda redimensionar la ventana y que se adapte todo, que no se corte. Esto debería funcionar tipo
widgets por cajas, como funciona Material Design, GTK o MUI (Amiga)."

## Qué falta en el kit

El centro ya se coloca con los grupos del kit (`kit/src/grupos.rs`, K4, como los de MUI: mínimo, máximo y peso). Falta:

1. **Desplazarse.** Un grupo con barra de desplazamiento (el `Scrollgroup` y `Virtgroup` de MUI, el `ScrolledWindow` de
   GTK): lo que no cabe se ve moviéndose con la rueda, la barra o el teclado (el foco que se va fuera de la vista la
   lleva hasta él). Lo usan la lista de secciones y el contenido de cada sección, cada uno por su lado.
2. **Listas que parecen listas.** Como la lista de Material 3 (y la `Listview` de MUI): cada fila con su alto, su
   separador o su fondo alterno, la fila elegida marcada, el foco visible, icono y texto secundario si hay; vacía, con
   un texto que lo dice. Los botones que actúan sobre la lista (subir, bajar, quitar, añadir) van pegados a ella, en su
   barra, desactivados cuando no hay nada elegido.
3. **Grupos con marco y título.** Como los `Group` con `Frame` y título de MUI o las tarjetas de Material: lo que va
   junto se ve junto.
4. **Nada se corta.** Con la ventana pequeña, el contenido se desplaza; con la ventana grande, crece lo que tiene peso. Si
   el ancho no llega al mínimo de una fila, los controles bajan a la línea siguiente (como un `FlowBox` de GTK) o la
   sección se desplaza a lo ancho, nunca se monta un control encima de otro. Los textos largos se parten en líneas.
5. **Redimensionar.** La ventana avisa al cambiar de tamaño y todo se vuelve a colocar (ya se hace al maximizar:
   `i.colocar(Rect::new(0, 0, medida.0, medida.1))`); su tamaño mínimo sale de lo que pide la interfaz.

## El centro

Se repasan todas las secciones (Permisos, Seguridad, Discos, Pantallas, Apariencia, Monitor del sistema, Escritorio,
Acerca de, Cuentas, Barra, Avisos, Centro de control, Dock, Sonido, Caja Amiga, Ventanas...) con capturas a tres tamaños
(el mínimo, 930 × 700 y maximizada) antes y después.

## Pasos

1. El kit: el grupo con desplazamiento, la lista de Material 3 con su barra de botones y los grupos con marco, con sus
   pruebas en el PC (`cargo test` de `kit`).
2. El centro con ellos, sección a sección, con capturas.
