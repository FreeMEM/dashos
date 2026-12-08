# S52. Ventanas en mosaico, arrastrando o con teclas, como niri

Lo pidió el usuario el 2026-12-09: "Las ventanas deben poder ponerse en mosaico de forma cómoda e intuitiva, por
snapdrag o por teclas (como las de mi Niri)". Es la fase E3b de S10b (mosaico y flotantes sin modos), que estaba sin
hacer. Este documento la concreta.

## Lo que hay

- El compositor (`wayland/src/escena.rs`) solo tiene ventanas flotantes. Se mueven con su barra o con Super y el botón
  izquierdo, se redimensionan por el borde y se maximizan con Super+Arriba (Super+Abajo las devuelve).
- Nueve espacios de trabajo: Super+1..9 cambia; Super+Mayús+1..9 lleva allí la ventana (como en niri).
- Super sola abre el lanzador; Super+A, el panel rápido; Super+L bloquea.

## Decisiones del usuario (2026-12-09)

- **Cómo nacen las ventanas nuevas: cada espacio de trabajo a su manera.** Cada espacio dice si las nuevas van flotando
  o en mosaico. De serie, flotando (como hasta ahora). Se cambia en Ajustes > Ventanas y con una tecla.
- **Las teclas, como su niri**: Super+H/J/K/L y las flechas mueven el foco; bloquear pasa a Super+Alt+L.

## El modelo: una tira de columnas por espacio, y flotantes encima

Como niri. Cada espacio de trabajo de cada monitor tiene:

- **La tira**: columnas de izquierda a derecha, más ancha que la pantalla si hace falta; se ve el trozo que sigue a la
  columna con el foco (se desplaza sola, con animación). Cada columna tiene una o más ventanas apiladas, que se
  reparten el alto. Cada columna tiene su ancho: una proporción del área (1/3, 1/2, 2/3, entera) o unos píxeles.
- **Las flotantes**: encima de la tira, donde las deje el usuario, como ahora.
- Los diálogos (ventanas con padre), las de tamaño fijo (un programa Amiga que no se deja redimensionar) y las
  emergentes flotan siempre.
- Entre ventanas y con los bordes, un hueco (niri `gaps`, 16 de serie; en Ajustes).

## Arrastrando (snap)

Mientras se arrastra una ventana por su barra (o con Super y el botón izquierdo), una guía translúcida en el color
primario dice dónde caería al soltar:

| Se suelta en | Queda |
|---|---|
| El borde izquierdo o derecho del área | En la tira, como primera o última columna, de medio ancho |
| El borde de arriba | Maximizada (flotante), como ahora con Super+Arriba |
| Una esquina | En la tira, en la primera o última columna, en la mitad de arriba o de abajo |
| La mitad izquierda o derecha de una columna de la tira | Una columna nueva antes o después de ella |
| La mitad de abajo de una columna | Apilada en esa columna |
| Cualquier otro sitio | Flotando, donde se suelta |

Arrastrar una ventana de la tira la saca: flota con el tamaño que tenía antes de entrar, y las demás columnas cierran
el hueco. Si se suelta en una guía, vuelve a entrar donde marca.

## Teclas (las del niri del usuario, `~/.config/niri/dms/binds.kdl`)

| Tecla | Hace |
|---|---|
| Super+Izquierda/Derecha, Super+H/L | El foco a la columna de al lado |
| Super+Arriba/Abajo, Super+K/J | El foco a la ventana de arriba o de abajo de la columna |
| Super+Mayús+Izquierda/Derecha (y H/L) | Mover la columna |
| Super+Mayús+Arriba/Abajo (y K/J) | Mover la ventana dentro de la columna |
| Super+Inicio/Fin | El foco a la primera o última columna |
| Super+Ctrl+Inicio/Fin | La columna al principio o al final |
| Super+R | El ancho de la columna: 1/3, 1/2, 2/3, y vuelta |
| Super+Menos / Super+Igual | El ancho, un 10 % menos o más |
| Super+F | La columna a todo el ancho (y vuelta) |
| Super+Mayús+F | Pantalla completa |
| Super+C | Centrar la columna |
| Super+Mayús+T | La ventana, de flotante a la tira y al revés |
| Super+Mayús+V | El foco entre flotantes y tira |
| Super+Q | Cerrar la ventana |
| Super+1..9, Super+Mayús+1..9 | Como ahora |
| Super+Alt+L | Bloquear (antes Super+L) |

Lo que cambia respecto de hoy: Super+Arriba ya no maximiza, mueve el foco (maximizar sigue en la barra de la ventana,
con doble clic en ella y arrastrando al borde de arriba). Super+L ya no bloquea.

Con el foco en una flotante, Super+Izquierda/Derecha lo llevan a la tira, como en niri.

## Por partes

1. **El modelo de la tira** (`wayland/src/mosaico.rs`), sin nada de Wayland: columnas, anchos, foco, insertar, quitar,
   mover, y dónde va cada ventana en un área (con el desplazamiento). Con sus pruebas en el PC.
2. **La tira en el compositor**: cada espacio de cada salida con la suya; meter y sacar con Super+Mayús+T; colocar las
   ventanas (su sitio y su tamaño por `configure`); las teclas de la tabla; bloquear en Super+Alt+L.
3. **Arrastrar**: las guías y soltar en ellas; sacar de la tira al arrastrar.
4. **Ajustes > Ventanas**: si las nuevas van flotando o en mosaico (por espacio), el hueco y los anchos de Super+R. La
   ayuda de teclas (S36) al día.
5. **Animaciones**: el desplazamiento de la tira y el cambio de sitio de las ventanas, con la curva de S50.

Cada parte con su prueba en la máquina y sus capturas.

## Abierto

- Las pestañas en una columna (niri `toggle-column-tabbed-display`, Super+W): después.
- La vista general (niri `toggle-overview`): es otra tarea.
