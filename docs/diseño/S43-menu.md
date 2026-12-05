# S43. El menú: programas de los tres mundos y archivos

Lo pidió el usuario el 2026-12-03: el lanzador de la barra tiene que enseñar los programas de DashOS, los de Amiga y
los de Linux, y buscar también archivos, como el de DMS. Tiene que encajar con Paq y con Hangar ("un solo escaparate,
tres mundos", S8). Sustituye al lanzador de S27 (`barra.rs`, `lanzador_lista.rs`).

## Una sola lista, con el mundo marcado

Se mezclan los tres mundos en una lista, por nombre. Quien busca "música" quiere HippoPlayer y Audacious juntos, no
saber antes en qué caja están. Cada fila lleva una marca pequeña con su mundo: nada para DashOS, "68K" para Amiga y
"Linux" para la caja Linux. La marca es lo mismo que el dock ya hace con sus prefijos `amiga:` y `linux:`.

No es una locura porque la lista no se saca de recorrer los discos. Cada mundo da una lista corta y pensada:

| Mundo | De dónde sale | Cómo se abre |
|---|---|---|
| DashOS | `Programas/` (lo de siempre) y los paquetes de Paq | `sesiones`, `LANZAR` |
| Amiga | `SYS:Prefs/Menu/Amiga`, escrita al hacer la imagen; luego, los cajones de `Paquetes:Amiga/` | `sesiones`, `LANZAR_AMIGA` con su ruta |
| Linux | `SYS:Prefs/Menu/Linux`: una línea por `.desktop` de la caja, escrita al hacer la imagen | `sesiones`, `LANZAR_LINUX` con su nombre |

No se recorre `AmigaOS:` entero: saldrían cientos de herramientas de `C:` y de `Tools/` que nadie abre desde un
menú. La lista de Amiga tiene lo que el usuario vería al abrir `Apps` en su Workbench: las herramientas con icono
de `Apps/`, hasta dos cajones por debajo. Cada línea: la ruta de dos y el nombre que se ve, separados por un
tabulador. Más adelante entra también lo que instala Paq (con Hangar). `SYS:C/Prefs/programas-amiga` no sirve: la
caja abre al arrancar todo lo que hay ahí.

Para Linux, la lista sale de los mismos `.desktop` de los que ya salen los iconos (L7, `arch_iconos`), con los que
son `Type=Application` y no llevan `NoDisplay=true`. Cada línea: `id`, nombre y comentario, separados por
tabuladores. Con la caja en marcha (todo es una caja, tarea 3, 2026-12-05), la de verdad: el agente del invitado
manda su lista con los iconos al empezar y cada vez que cambian sus cajones de `.desktop` (los de `pacman` y los de
Flatpak; se mira cada 5 s), y la barra se la pide a la caja por `sesiones` (`PROGRAMAS_LINUX`) cada vez que abre el
lanzador. La de `SYS:Prefs/Menu/Linux` queda para cuando la caja no está en marcha. El explorador tiene la misma lista en su
sitio "Linux" (con la marca de la caja): los programas con sus iconos; abrir uno se lo pide a la caja.

Las dos listas están en `SYS:Prefs`, que la barra ya lee (de ahí saca la zona horaria): no necesita más permisos.

## Lo que se ve

Como en DMS: arriba la caja de buscar, debajo unas pestañas y la lista.

- **Pestañas**: Todo, Programas y Archivos. Tab pasa de una a otra.
- **Cada fila**: el icono, el nombre, la marca del mundo y una línea de descripción (el comentario del `.desktop`, la
  descripción del paquete o el cajón del programa Amiga). Los archivos llevan su carpeta.
- **Todo**: los programas que casan primero, y luego los archivos, con un tope para cada grupo.
- **Teclas**: flechas para elegir, Intro para abrir, Esc para cerrar. Igual que hoy.

## Buscar archivos

- Por nombre, en `Home:` y `Work:`. No en `SYS:` ni en `Paquetes:`: eso lo encuentra el menú como programas.
- Se recorre en trozos, unos milisegundos por cuadro, para que escribir no se atasque. Al cambiar lo escrito, se
  empieza otra vez.
- Topes: 8 niveles de carpetas y 50 resultados. Se dice en el pie si hay más.
- Intro sobre un archivo abre su carpeta en el explorador, con él elegido. Abrirlo con su programa vendrá cuando
  DashOS sepa qué programa abre cada tipo.
- Buscar dentro de los archivos necesita un índice. Queda para después.

**Hecho, primera forma (2026-12-04).** Con algo escrito, la última fila del menú es "Buscar "…" en los archivos". Intro
la pide a `sesiones` (`BUSCAR_ARCHIVOS`): la barra es del sistema y no lee `Home:`. `sesiones` se la pasa al explorador
de quien está delante, por la copia sin marca de su canal, y el explorador abre una ventana en `Home:` que busca por
nombre ahí y en lo de dentro, con su búsqueda de siempre. Así los resultados salen en el explorador, no en el menú.
Falta lo de arriba: los resultados en el propio menú, `Work:`, los topes y abrir la carpeta con el archivo elegido.

## Por partes

1. La lista de tres mundos con su marca, y abrir por `sesiones`. Sin pestañas todavía.
2. Las pestañas y la búsqueda de archivos.
3. Los paquetes de Paq en la lista, con el trabajo de Paq para programas Amiga.

Cada parte, un PR a `main`, con sus pruebas en el PC (`rustc --test`) y una captura en x86.
