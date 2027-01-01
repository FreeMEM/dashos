# S50. El aspecto: temas y todo lo que se puede ajustar

Encargos del usuario (2026-12-08, por la noche):

- "ahora tiene un aspecto muy light, muy 'rosa'; me gustaría todo un poco más hacker... quizá podría tener dos temas,
  uno tendiendo más a AmigaOS 4 / MorphOS, que son muy bonitos, y luego otro con un enfoque más hacker, como mi web
  https://freemem.space".
- "fíjate en DankMaterialShell todas las cosas que se pueden configurar para el aspecto y trasládalo a DashOS".
- "ve mandando capturas de cómo va quedando el aspecto de ambos temas".

## Lo que hay

DashOS ya toma de DMS el esquema de Material 3: Ajustes > Apariencia tiene modo claro u oscuro, cuatro acentos, el
monocromo de matugen y la paleta sacada del fondo. El compositor reparte el color (`dashos_tema_v1`) y cada programa
saca su tema con `Tema::del_sistema`. Hay medidas compactas, fondos con transiciones y efectos, el panel del fondo,
el centro de control por mosaicos como el de DMS y la barra que lee los perfiles de DMS (`barra_config.rs`).

La barra y el dock ya se ajustan como en DMS. Falta lo demás que no es color: letra, esquinas y bordes de las
ventanas, sombras, desenfoque, horario claro/oscuro, colores para GTK y Qt, y temas que cambien algo más que la
paleta.

## Los dos temas

Un tema es más que un color: paleta, fondo, esquinas, letra y estilo de la barra y el dock. El color de los temas se
pone a mano, no se calcula de una semilla (como el monocromo).

| | Zafiro | Terminal |
|---|---|---|
| Inspiración | AmigaOS 4 | la web freemem.space |
| Paleta | gris acero y azul; naranja de secundario | casi negro `#0b0b0b`, tinta `#e2e2e2`, verde `#9bff7f`, amarillo `#ffe372` |
| Modo de serie | claro (también oscuro) | oscuro (también claro, "papel") |
| Fondo | `zafiro.png`: azul profundo con cintas de luz | `terminal.png`: negro, rejilla de puntos, barrido y brillo verde |
| Esquinas | 4 como mucho | 2, casi rectas |
| Letra | sans de siempre | mono en títulos, barra y etiquetas (Fira/Cascadia en la web) |
| Barras de título | con brillo, un corte entre botones y borde abajo | planas, con línea fina de borde |
| Barra y dock | opacos y en relieve; el dock, con una casilla y un nombre por programa | opacos, borde de 1 px, pastillas cuadradas |

Fase 1 (hecha): las dos paletas en el kit (`kit::tema::ZAFIRO`, `TERMINAL`, con su prueba de contraste WCAG AA), en
Ajustes > Apariencia y en el fichero de texto (`acento = zafiro` o `terminal`), y los dos fondos en `SYS:Fondos`.

Fase 1b (hecha): el estilo del tema (`kit::tema::estilo`). Con Terminal, todas las esquinas que pinta el kit pasan a
2 px como mucho (un tope en el lienzo; los círculos siguen redondos) y el compositor hace lo mismo con las ventanas.

Fase 1c (hecha): con Terminal, todo el texto del kit va en Roboto Mono (cada letra lleva también la mono y elige al
dibujar, así el cambio de tema se ve sin reabrir nada). Cuesta 125 KB más en cada programa del kit (Roboto Mono entera; pendiente recortarla como la Roboto).

Fase 1d (hecha, 2027-01-01): la piel de Zafiro. El usuario pidió "un tema AOS4 y otro MOS para que los usuarios amantes
de Amiga sientan el Look and feel". Zafiro deja de ser Material con otros colores y pasa a tener relieve:

- **La piel** (`kit::piel`) es una tabla de colores y degradados que va en `Tema::piel`, y las pocas formas que salen de
  ella: botón en relieve, hueco hundido, grupo con su raya, lo elegido, menú, barra de título. Un tema sin piel se pinta
  como siempre. Un tema nuevo con relieves es otra tabla: no se toca ningún control.
- **Quién la mira**: los controles del kit (también los de `kit-c`), los marcos de las ventanas (`wayland::decoracion`), la
  barra, el dock, el explorador, los paneles del escritorio, el menú de programas, el panel rápido, los avisos, el reloj,
  el monitor pequeño y las preguntas de permisos. Los que pintan a mano usan `Tema::suelta`, `tarjeta`, `placa`, `fila` y
  `tintas_de_fila`, que sin piel dan el rectángulo redondeado de siempre.
- **Los iconos** (`kit::iconos::objetos`): cajones, hojas, discos y aplicaciones por piezas con degradado y raya. Todo es
  dibujo propio. Quien elige los estilos B o C de iconos, los sigue teniendo.
- **La forma de la barra y del dock** la manda el tema (`del_tema`), sin tocar lo que cada uno tiene configurado: al volver
  a un tema liso, todo está como estaba.
- **Las cajas** (S26): los programas Amiga reciben los relieves con los demás colores (`Tokens::relieve`), y los de Linux,
  unas reglas de CSS de más en su tema de GTK.
- **Ajustes > Apariencia** empieza por el tema, en tarjetas con su muestra: Claro, Oscuro, Zafiro, Ámbar, Ocho colores y
  Terminal. Los acentos sueltos quedan debajo.

Fase 1e (2027-01-01): Ámbar, al estilo de MorphOS, con la misma pieza. Plata y pizarra, azul petróleo para lo elegido y
ámbar para la raya del título activo, lo hecho de una barra y lo elegido de un menú. La piel gana lo que lo distingue de
Zafiro:

- `suave`: el título en medio, los botones de la ventana redondos, un interruptor en vez de una casilla al final de una
  fila, y el dock redondo, sin asa ni rayas entre casillas.
- `radio_hueco`, `cebra` y `fondo_grupo`: huecos redondeados, listas a rayas y grupos con fondo.
- `de_barra`: la barra de la pantalla, el dock y los menús, con otra piel y otros colores: en Ámbar, siempre en oscuro. Quien los pinta
  pide `Tema::de_barra`; en los demás temas es el mismo tema. Quien no lo pida pinta con los colores claros: nunca queda
  letra oscura sobre un menú oscuro.
- Su fondo, `ambar.png`: la última luz detrás de unas lomas, sin sol. Sus iconos, `kit::iconos::objetos_ambar`.

Fase 1f (2027-01-01): Ocho colores (`eight-colors`), al estilo de los escritorios Amiga de ocho colores de los noventa, que
pidió el usuario ("me gustaría ver alguno del modo magicwb"). Cuatro grises, negro, blanco, azul, marrón y rosa. Lo suyo:

- `bisel`: nada de degradados ni de esquinas redondas (el tope de radio es 0, también para los círculos). El volumen lo dan
  una línea clara arriba y a la izquierda y otra oscura abajo y a la derecha; hundido, al revés. Los botones del título y
  la marca de una casilla son dibujos de puntos.
- `puntos` (`kit::iconos::puntos`): iconos de puntos con los ocho colores. Se amplían por un número entero, para que salgan
  nítidos, y cada uno puede traer dos tamaños. Encima llevan la marca de su símbolo, de 9 x 9; si no hay marca, el símbolo
  de siempre. Los dibujos, en `kit::iconos::objetos_ocho`.
- En el explorador, cada icono va en su marco (`marco_icono`) sobre un fondo con grano (`grano`).
- `de_barra`: los menús y la barra, blancos con lo elegido en negro; de noche, al revés.
- Dos fondos, `ocho-colores.png` y `ocho-colores-noche.png`: cada modo, el suyo.

Los nombres de cara al público no llevan marcas de otros.

Fase 2: que elegir un tema ponga también su fondo (ver "El fichero del tema").

## Lo que DMS deja ajustar, y su sitio en DashOS

Sale de las pestañas de ajustes de DMS (Tema y colores, Superficies, Letra y movimiento, Sombras, Fondo, Barra, Dock,
Lanzador, Avisos, OSD, Bloqueo, Composición). Solo lo del aspecto. "Hay" es que DashOS ya lo tiene.

### Tema y colores

| DMS | DashOS |
|---|---|
| Colores del fondo (matugen) | Hay: "Paleta del fondo" |
| Temas de serie (azul, morado, verde... claro y oscuro) | Hay en parte: 4 acentos y monocromo. Se suman Zafiro y Terminal |
| Esquema de matugen (tonal, expresivo, fiel, neutro, arcoíris, monocromo) | Por hacer: una fila "Estilo de la paleta" |
| Color de la semilla a mano | Por hacer: "Otro color..." con un selector |
| Contraste | Por hacer: normal, medio, alto |
| Temas de un registro, instalar y quitar | Por hacer, con Paq (S48): los temas son paquetes |
| Tema de un fichero JSON; exportar el tema a fichero | Por hacer: el fichero del tema (abajo) |

### Horario

| DMS | DashOS |
|---|---|
| Modo oscuro manual, por horas o por la posición del sol | Por hacer: "Automático" con horas; por el sol, cuando haya ubicación |

### Superficies

| DMS | DashOS |
|---|---|
| Densidad (amplia, cómoda, compacta, densa) | Hay en parte: Material o compacta. Se pasa a cuatro |
| Opacidad de las superficies | Por hacer: barra, dock, menús y paneles |
| Desenfoque del fondo | Por hacer en el compositor (cuesta GPU; apagado de serie) |
| Borde de paneles y diálogos, y su color | Por hacer |
| Esquinas: estilo y radio | Por hacer: `RADIO_VENTANA` y `RADIO_DIALOGO` salen del tema |
| Anillo de foco: grosor y color | Por hacer |
| Barras de título de las ventanas flotantes | Hay: la de la piel (Zafiro) o la plana. Por hacer: con borde (Terminal) |
| Saturación de los contenedores | Por hacer |

### Letra y movimiento

| DMS | DashOS |
|---|---|
| Familia, peso y escala | Por hacer: la escala primero (ya hay escala por caja) |
| Familia mono y de titulares | Por hacer: la mono en Terminal |
| Animaciones: duración y estilo | Por hacer |
| Reducir el movimiento | Por hacer: apaga transiciones del fondo y animaciones |

### Sombras

| DMS | DashOS |
|---|---|
| Intensidad, opacidad, color y dirección de la luz | Hay sombras fijas en el compositor. Por hacer: intensidad y apagar |

### Fondo

| DMS | DashOS |
|---|---|
| Ajuste (estirar, encajar, llenar, mosaico, centrar) | Por hacer: hoy siempre llena |
| Color de fondo sin imagen | Por hacer |
| Un fondo para claro y otro para oscuro; uno por pantalla | Por hacer |
| Cambio automático desde una carpeta, con intervalo | Por hacer |
| Transiciones (fundido, barrido, disco, píxeles...) | Hay: círculo, barrido, fundido, disolver |
| Fondo de la pantalla de bloqueo | Por hacer: el del escritorio o otro |

### Barra

Ya hay Ajustes > Barra con el modelo de DMS (`barra_config.rs`): sitio, monitores, espaciado, relleno, hueco,
opacidad de la barra y de sus elementos, sin fondo, esquinas rectas, pegada al borde, borde y contorno con color,
opacidad y grosor, y los elementos uno a uno.

| DMS | DashOS |
|---|---|
| Desenfoque y sombra de la barra | Por hacer (con el desenfoque del compositor) |
| Esquinas "góticas" (curvas hacia dentro donde toca el borde) | Por hacer |
| Estilo de los elementos (pastillas, segmentos, plano) | Por hacer: plano para Terminal |
| Escala de letra e iconos | Por hacer |

### Dock

Encargo del usuario (2026-12-09): "El dock también se tiene que poder personalizar con todas las opciones que el
dock de Dank". Referencia: la rama principal de DMS (`quickshell/Common/settings/DockConfig.js` y las pestañas
`Modules/Settings/Dock*Tab.qml`), más nueva que la v2.1.2 publicada, que es de donde salió `dock_ajustes.rs`.

Hecho (rama `temas`): Ajustes > Dock enseña todas las opciones que el dock ya entendía, por las secciones de DMS
(General, Programas, Aspecto, Aumento, Avanzado; luego los avisos en pantalla y los discos del escritorio). Lo que
depende de otra opción solo sale si esa está puesta (la alineación con la barra de tareas, el color con el borde...).
Nuevas de DMS, con su clave allí:

| DMS | DashOS (`ENV:Escritorio/dock`) |
|---|---|
| `showRunningApps` | `mostrar_abiertos` |
| `appsDockColorizeActive`, `appsDockActiveColorMode` | `colorear_activo`, `color_activo` (el de éxito, el verde de Material) |
| `useOverlayLayer` | `capa_encima` (el dock se rehace en la capa 3) |
| `isolateDisplays` | `aislar_monitores` (el compositor ya decía la salida de cada ventana) |
| `osdVolumeEnabled`, `osdBrightnessEnabled` | ya estaban en el modelo; ahora salen en Ajustes |
| Color del activo | `colorear_activo` |

Por hacer, en este orden:

1. La papelera en el dock (`showTrash`, `trashFileManager`, `trashCustomCommand`): un icono al final que abre la
   Papelera en el explorador, con su menú para vaciarla; soltar ficheros encima los manda a ella.
2. El logo del botón de programas (`launcherLogoMode`: el de DashOS, el de programas o uno propio;
   `launcherLogoColorOverride`, `launcherLogoSizeOffset`, `launcherLogoBrightness`, `launcherLogoContrast`).
3. El modo de edición (`editOnRightClick`, `showEditWidgetsInContextMenu`): ordenar y quitar lo del dock en el
   propio dock.
4. Widgets en el dock (`widgets`, `order`, `widgetExpansion`): los de la barra que no son solo de barra (reloj,
   batería...), con su sitio y un hueco que rellena en la barra de tareas. Pide que los widgets de la barra se puedan
   pintar fuera de ella.
5. Varios docks (`dockConfigs` con nombre: uno por borde o por monitor, cada uno con sus ajustes), con la cabecera de
   DMS para elegir cuál se edita. Cambia el fichero: una sección por dock.
6. `openOnOverview` (con la vista de espacios del compositor) y el desenfoque del dock (con el del compositor).
   `restoreSpecialWorkspaceOnClick` es de Hyprland: no aplica.

### Lanzador, avisos, OSD y bloqueo

| DMS | DashOS |
|---|---|
| Lanzador: tamaño, columnas, oscurecer detrás | Por hacer |
| Avisos: posición, compactos, letra | Por hacer |
| OSD (volumen, brillo): posición | Por hacer |
| Bloqueo: fondo, letra | Por hacer |

### Programas de fuera

| DMS | DashOS |
|---|---|
| Colores para GTK y Qt | Por hacer: la caja Linux recibe el tema (S26 ya le da Adwaita claro u oscuro) |
| Terminales siempre oscuros | Por hacer: foot de la caja Linux con los colores del tema |
| Plantillas de matugen | No: lo hace el fichero del tema |
| — | Amiga: los colores de Intuition y MUI con el tema (S26, aspecto "como DashOS") |

### Ventanas (compositor)

| DMS | DashOS |
|---|---|
| Huecos, radio y borde de las ventanas | Por hacer: radio y borde con el tema |
| Opacidad de las ventanas | Por hacer |

## El fichero del tema

Cada tema es un fichero de texto en `SYS:Temas/` (los de serie) o `Home:Temas/` (los de la persona, S49). Lleva su
nombre, su paleta clara y oscura, su fondo, sus esquinas, su letra y el estilo de barra, dock y títulos. Ajustes >
Apariencia lista los temas; elegir uno pone todo eso, y cada ajuste suelto se puede cambiar después. "Guardar como
tema" escribe lo que hay en un fichero nuevo; así se comparte y lo puede repartir Paq.

## Orden

1. Paletas de Zafiro y Terminal, y sus fondos (hecho).
2. El fichero del tema: elegir un tema pone paleta y fondo.
3. Esquinas y bordes con el tema (kit y compositor), y títulos planos o con relieve (hecho: fases 1b y 1d).
4. La letra mono en Terminal (kit: barra, títulos, etiquetas).
5. Que el tema ponga también los ajustes de barra y dock (Terminal: opacos, borde fino, esquinas rectas).
6. Horario claro/oscuro y contraste.
7. Lo demás de las tablas, por partes, con las capturas de cada paso.
