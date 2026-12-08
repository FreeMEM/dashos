# S51. La barra de tareas como Windows o KDE, y el menú por secciones

Encargo del usuario (2026-12-09): "También se debería poder configurar el dock como una barra de Windows con su menú
clasificando por secciones, o de KDE". Decisiones suyas del mismo día:

- La barra de arriba, **a elección**: o pasa a la barra de abajo (reloj, bandeja y avisos a la derecha de la barra de
  tareas, como Windows y KDE), o se queda donde está y abajo va solo la barra de tareas.
- El menú, **como el Kickoff de KDE**: las secciones a la izquierda y sus programas a la derecha, el buscador arriba y
  el apagado abajo. El mismo menú para el estilo Windows y el KDE.

Va con S50 (todas las opciones del dock de DMS) y con S43 (el menú de los tres mundos).

## Cómo se hace: la barra abajo, como DMS

DMS no tiene una barra de tareas aparte: su barra (DankBar) puede ir en cualquier borde y lleva los widgets
`runningApps` (los programas abiertos) y `appsDock` (fijados y abiertos, como el dock). DashOS ya tiene esa barra con su
modelo (`barra_config.rs`): va en cualquier borde, y los dos widgets están en su catálogo, marcados como pendientes
("la barra aún no sabe qué programas hay abiertos", "el dock va aparte"). Así que:

- **Todo abajo** (la barra de arriba pasa a la de abajo): la barra de DashOS abajo, de lado a lado, con el botón del
  menú a la izquierda, `appsDock` en medio y la bandeja y el reloj a la derecha. El dock se apaga.
- **Las dos**: la barra de arriba se queda; el dock, en su modo `barra` (de lado a lado, `taskbarAlign` al principio),
  hace de barra de tareas, con el botón del menú a la izquierda.

Una sola pieza nueva de verdad, el widget `appsDock` en la barra, que usa el mismo modelo que el dock
(`dock_modelo.rs`: fijados, abiertos, agrupar, indicador) y la misma suscripción al compositor (`dashos_dock_v1`, que
ya admite varios suscritos). `runningApps` es el mismo widget sin los fijados.

## Los estilos, en Ajustes

En Ajustes > Dock, arriba, **Estilo del escritorio**, que pone de una vez lo de la barra y el dock (y luego cada
ajuste se puede cambiar a mano, como siempre):

| Estilo | Barra | Dock | Menú |
|---|---|---|---|
| DashOS | arriba, como ahora | compacto, abajo, aumento si se quiere | el de ahora (en el centro, DMS) |
| Windows | abajo, de 48, iconos de 24, esquinas rectas | apagado (con "todo abajo") o barra de tareas | Kickoff, anclado al botón |
| KDE | abajo, de 44, iconos de 22, panel opaco | igual que Windows | Kickoff, anclado al botón |

Y la fila **La barra de arriba**: "pasa a la de abajo" o "se queda", solo con Windows o KDE.

El estilo se guarda en `ENV:Escritorio/estilo` (una palabra y la elección de la barra); lo que pone en la barra y el
dock va a sus ficheros de siempre, así que no hace falta que la barra ni el dock lo entiendan.

## El menú por secciones (Kickoff)

Es el lanzador de la barra (`lanzador_lista.rs`) con otra vista, que sale con los estilos Windows y KDE (y se puede
elegir con cualquiera: Ajustes > Barra, "Menú de programas: en el centro o por secciones"):

- Anclado a su botón (abajo a la izquierda con la barra abajo), no en el centro.
- Arriba, el buscador (lo de ahora: busca en los tres mundos y, al final, en los archivos).
- A la izquierda, las secciones: **Favoritos** (los fijados del dock), **Todos** (por orden alfabético, con la letra
  de separador), **Recientes**, y una por categoría con programas: Internet, Oficina, Gráficos, Sonido y vídeo,
  Juegos, Programación, Utilidades, Sistema y Ajustes, más **Amiga** y **Linux** con sus subcarpetas. Pasar el ratón
  por una sección la abre, como en KDE.
- A la derecha, sus programas: icono, nombre y la línea de debajo de siempre (de qué mundo es).
- Abajo, quién está delante y los botones de Bloquear, Cerrar sesión, Reiniciar y Apagar (los mismos que el panel).

Las categorías salen de:

- Linux: `Categories=` del `.desktop`, con la tabla de freedesktop (`Network`/`WebBrowser` a Internet, `Office`,
  `Graphics`, `AudioVideo`, `Game`, `Development`, `Utility`, `System`/`Settings`). `tools/disco_archivos.py` añade la
  categoría a cada línea de `SYS:Prefs/Menu/Linux`.
- Amiga: la carpeta en la que está (`Apps`, `Tools`, `Utilities`, `Prefs`, `Games`...), con una tabla de nombres
  típicos a categorías; lo demás, en "Amiga".
- DashOS: una línea `categoria =` en la ficha de cada programa de `Programas/` (si no la lleva, Utilidades).

## Por partes

1. El menú por secciones (lista y vista), con la categoría en las listas de Amiga y Linux. Se ve solo, sin tocar la
   barra ni el dock: una opción en Ajustes > Barra.
2. El widget `appsDock` (y `runningApps`) en la barra.
3. Los estilos en Ajustes > Dock y la elección de la barra de arriba.
4. El botón del menú con el logo (S50, `launcherLogoMode`).

Cada parte, con su prueba en la máquina y sus capturas.
