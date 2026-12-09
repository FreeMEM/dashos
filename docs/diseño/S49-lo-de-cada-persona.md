# S49. Lo de cada persona: sistema inmutable y capas, en los tres mundos

Lo pidió el usuario el 2026-12-08: "Los usuarios tienen que tener sus cosas, pero también tienen que poder
instalar/configurar sus cosas, ya sean de DashOS, Amiga o Linux (...) Quizá ese debería ser nuestro modelo, el de la
inmutabilidad", con NixOS como ejemplo. Salió al ver que `SYS:` es común y de solo leer, y que en él están el AmigaOS
(`SYS:Amiga/AmigaOS`) y los fondos. Aprobado por el usuario el mismo día (ver "Decidido"); es diseño, aún sin código.

Junta lo que ya decían S8 (dos niveles, como Silverblue; `Paq` instala en `Paquetes:` o en `Home:`; generaciones),
S47 (lo de cada persona en su `Home:`) y S48 (`Paq`, la única puerta). Lo nuevo es que el mismo modelo valga igual para
el AmigaOS y para la caja Linux, que hoy son una copia común.

## Lo que hay (2026-12-08)

| | La base | Lo que instala o cambia una persona |
|---|---|---|
| DashOS | `SYS:`, imagen de solo leer (S8: se cambia entera al actualizar, con vuelta atrás) | `Paquetes:` (todos, con contraseña de administrador) o `Home:` (S8, sin hacer). Ajustes en `Home:Prefs` y `ENV:` |
| Amiga | `SYS:Amiga/AmigaOS`, común y de solo leer; dentro de la caja es su `SYS:` | Solo `Home:Amiga` (`T:`, `ENV:`, lo que guarde). No puede instalar nada ni tocar `S:`, `LIBS:` o `Prefs` |
| Linux | Un disco de Arch para todos, de leer y escribir, sin capas | `pacman` como root cambia el disco de todos; nada es de una persona salvo `~/Home` |
| Fondos | `SYS:Fondos` | `Home:Fondos` (ya lo leen el fondo y Ajustes; la carpeta no se crea, y no hay "añadir") |

## La idea: tres capas en cada mundo

Para DashOS, Amiga y Linux, lo mismo:

1. **La base, inmutable.** Una imagen que no cambia nadie a mano: llega entera al actualizar, firmada, y se puede
   volver a la anterior. `SYS:`, el AmigaOS de fábrica de la persona o del sistema, y el Arch base.
2. **Lo instalado para todos.** Con la contraseña de administrador (S6b), por `Paq`. `Paquetes:`, `Paquetes:Amiga` y
   una capa común de la caja Linux.
3. **Lo de cada persona.** Sin contraseña, solo le afecta a ella, en su `Home:`. Sus programas, sus ajustes y lo que
   cambie de la base. Borrar esa capa es "volver a como venía de fábrica" para esa persona, sin tocar a las demás.

Lo que se ve es la suma: la capa de la persona encima, luego la de todos y abajo la base. Leer cae hasta donde esté el
fichero; escribir va siempre a la capa de la persona. Es lo que hacen Silverblue (`/usr` de solo leer, `/etc` y `/var`
de cada máquina) y las asignaciones del Amiga con varios cajones; en DashOS, las asignaciones en capas de S4b.

### DashOS

Como S8, con lo que faltaba: `Home:Paquetes` para lo de una persona (sin contraseña), y en cada carpeta del sistema que
alguien quiera ampliar, su pareja en `Home:` que se lee antes: `Home:Fondos` sobre `SYS:Fondos`, `Home:Prefs` sobre
`SYS:Prefs`. Esas carpetas se crean al hacer la cuenta, y Ajustes tiene "Añadir" donde haga falta (fondos, sonidos,
tipos de letra).

### Amiga

El AmigaOS deja de ser una copia de solo leer y pasa a ser una base con capas. Dentro de la caja, `SYS:` (y con él `C:`,
`S:`, `LIBS:`, `DEVS:`, `Prefs`) es: `Home:Amiga/Sistema` (lo de la persona) encima de `Paquetes:Amiga` encima del
AmigaOS de fábrica. Un instalador de Amiga, un `Prefs` que guarda o un `Copy` a `LIBS:` escriben en la capa de la
persona; lo que viene de fábrica no se toca. Así cada persona instala y configura su Amiga como en uno de verdad, y lo
de S8 (el instalador en una caja de captura) queda para lo que se instala para todos.

Lo hace el volumen compuesto de la caja (`caja/dos/src/compuesto.rs`, el que ya filtra `Home:`): leer por orden en las
capas, escribir en la de arriba, borrar dejando una marca en ella.

### Linux

Una caja por persona sobre una base común, como toolbox de Silverblue:

- **La base**: el disco de Arch, de solo leer para las cajas. Lo pone al día DashOS entero (como `SYS:`), con vuelta
  atrás, no un `pacman -Syu` dentro.
- **La capa de cada persona**: la raíz del invitado es un `overlayfs` con la base abajo y, arriba, un disco pequeño de la
  persona (en su `Home:`, o una partición suya). `pacman -S` y lo que se configure van ahí. Dentro, su usuario de Linux
  con su `/home` en su `Home:` (S47).
- **Flatpak de usuario** (`flatpak --user`) para los programas con ventana: van en su `Home:`, no dependen de la base y
  sobreviven a sus actualizaciones. Es lo que `Paq` elige primero (S48).
- El riesgo: lo que una persona instala con `pacman` en su capa se compiló para la base de entonces; al actualizar la
  base puede quedar desparejado. `Paq` lo mira tras cada actualización de la base y lo reinstala desde el mismo
  repositorio; si no puede, lo dice. Por eso, Flatpak primero.
- Con dos personas dentro a la vez, dos cajas, cada una con su tope de memoria. Es lo caro: la caja de Linux se apaga
  sola a los minutos sin ventanas.

### Lo declarativo de NixOS, en pequeño

De NixOS se toma la idea, no el lenguaje ni el almacén: **una lista de texto con lo que una persona quiere tener**
(`Home:Prefs/Paq/Lista`, una línea por programa con su mundo: `dashos:editor`, `amiga:HippoPlayer`, `flatpak:org.gimp.GIMP`,
`arch:ripgrep`), y otra igual para todo el sistema en `Estado:`. `Paq` la cumple: instala lo que falta y quita lo que
sobra. Cada cambio es una generación nueva, y `paq rollback` vuelve a la anterior. Copiar esa lista a otra máquina deja
los programas igual, en los tres mundos. Lo que se instala a mano (`paq install`, `pacman -S`, `flatpak install`) se
apunta en la lista solo (S48: `Paq` se entera).

Lo que no se toma de NixOS: el lenguaje Nix, el almacén con huellas (`/nix/store`) y recompilar desde la receta. Es
mucho más de lo que hace falta, y la caja Linux ya trae su gestor.

### Nada se instala sin que `Paq` se entere

Lo pidió el usuario el 2026-12-08. La regla: lo que DashOS sirve (sus volúmenes, el de la caja Amiga, la capa de la
caja Linux), DashOS lo ve escribir; lo que no se puede impedir sin quitarle libertad a la persona, se apunta.

- **DashOS.** `Paquetes:` y `Home:Paquetes` solo los escribe el servicio `paq` (como ya es `Paquetes:`): ni la persona
  ni un programa pueden dejar ahí nada. Un programa copiado a mano a otro sitio de `Home:` no está instalado: es un
  "suelto" (S6b), que pregunta todo, no sale en el lanzador hasta que se instale con `Paq`, y `paq list` lo enseña
  aparte.
- **Amiga.** El volumen de la caja es de DashOS (`compuesto.rs`): cada escritura en la capa de la persona por debajo
  de `C:`, `LIBS:`, `DEVS:`, `S:`, `L:`, `Fonts:`, `Locale:` o `Prefs` se apunta en un diario, con el programa que la
  hizo. `Paq` lo lee y lo junta en "instalado a mano: <programa>, estos ficheros", que se puede adoptar (pasa a ser
  un paquete de la persona, con su deshacer) o borrar. No se prohíbe: en el Amiga, copiar a `LIBS:` es lo normal.
- **Linux.** La persona no es root en su caja: su usuario de Linux no tiene contraseña de root ni `sudo` de verdad.
  `pacman` y `sudo pacman` son un envoltorio que le pasa la orden a `Paq` por el agente (lo mismo que se teclea en
  cualquier Arch), y `Paq` la hace como root, con su instantánea y su apunte. `flatpak` igual. Lo que una persona deja
  en su `/home` sin ser root (`pip install --user`, un `make install` a `~/.local`) son ficheros suyos, en su `Home:`, y
  `Paq` los ve como tales. Si aun así algo escribe en la raíz (un administrador que entra como root), la capa de la
  persona se sirve por virtio-fs desde DashOS, así que DashOS ve cada fichero nuevo: `Paq` enseña los que no son de
  ningún paquete, como `pacman -Qkk`. Ser root en la caja queda para el administrador, con su contraseña de DashOS.

### La seguridad

Lo preguntó el usuario el 2026-12-08. Lo que el esquema da:

- **El sistema no se infecta para siempre.** La base (`SYS:`, el AmigaOS de fábrica, el Arch base) no la escribe nadie:
  nada se queda escondido en ella, y se puede volver a la anterior.
- **Una persona no afecta a otra.** Cada una tiene su capa y su caja Linux; lo de todos solo con la contraseña de
  administrador (S6b).
- **En Linux, la persona no es root.** Lo que ejecuta no toca el sistema de su caja sin pasar por `Paq`, y si rompe la
  caja sigue dentro de una máquina virtual (S29).
- **Todo queda apuntado.** `Paq` solo instala de repositorios firmados (S8), lo hecho a mano queda en el diario, y los
  sueltos preguntan todo (S6b).

Lo que no da, y cómo se tapa:

- **La capa de la persona.** Un programa malo que ella ejecute puede escribir en su capa y arrancar cada vez que entra
  (como un `.bashrc`). Se tapa con los permisos por programa (S6), con Flatpak encerrado para lo de Linux, y con
  "volver mi capa a como venía" en Ajustes (deja aparte lo que se quita, para mirarlo).
- **Dentro del Amiga** no hay protección de memoria: un programa Amiga puede hacer lo que quiera dentro de la caja. El
  diario avisa, no impide; la caja sigue encerrada respecto a DashOS (S29).
- **Lo que DashOS sirve a la caja Linux** (virtio-fs de la capa, el agente, `Paq` por el agente) es una puerta: una caja
  tomada lo atacará. Todo lo que llega de la caja se trata como hostil (como el resto de aparatos de la caja), y el
  envoltorio de `pacman` solo pasa órdenes con forma conocida, sin camino libre a nada.
- **`Paq`** es lo más valioso de atacar (el único que escribe en `Paquetes:`): pequeño, sin red propia más allá de
  bajar y comprobar, y con pruebas hostiles.

## Lo que cambia respecto a lo decidido

- S8 y S6b: `Paq` instala sin contraseña en `Home:` de quien lo pide (ya estaba en S8; S6b le daba solo `Paquetes:`).
- S47: el AmigaOS deja de ser de solo leer para la persona: es su base con su capa (S47 ya decía "uno por persona iría
  en su `Home:`").
- S7, S29 y S48: la caja Linux pasa de un disco común a una base común con una capa por persona; la instantánea antes de
  `pacman -Syu` (S29) se cambia por la vuelta atrás de la base y de la capa.

## Decidido por el usuario (2026-12-08)

- **El modelo**: base inmutable, capa de todos y capa de cada persona, en los tres mundos ("sí al modelo").
- **Amiga**: el AmigaOS de fábrica más la capa de cada persona.
- **Linux**: una caja por persona sobre una base común, con su capa.
- **La lista declarativa** con generaciones, en pequeño (sin el lenguaje ni el almacén de NixOS), como último paso:
  lo hecho a mano se apunta solo en la lista, y `Paq` nunca borra sin preguntar.
- **Nada se instala sin que `Paq` se entere**, con el mecanismo de arriba (en Linux, la persona no es root en su caja).

## Las preguntas que se hicieron

1. ¿Este modelo (base inmutable, capa de todos y capa de cada persona, en los tres mundos) es el de DashOS?
2. ¿La lista declarativa por persona y del sistema, con generaciones, sin el resto de NixOS?
3. Amiga: ¿AmigaOS de fábrica más la capa de cada persona (propuesto), o una copia entera por persona?
4. Linux: ¿una caja por persona sobre una base común (propuesto), o una caja común con un usuario de Linux por persona
   (más barata en memoria, pero `pacman` cambia lo de todos)?

## Por hacer, en orden

1. `Home:Fondos` y las carpetas de su pareja al hacer la cuenta, con "Añadir" en Ajustes (pequeño, se puede ya).
2. `Paq` en `Home:Paquetes`, sin contraseña. Hecho (2026-12-09): `paq ... --home` (antes `HOME`) ya instalaba con los permisos de la persona; ahora `sesiones` lee sus
   asignaciones al entrar (`docs/bitacoras/paq.md`).
3. El AmigaOS en capas (volumen compuesto de la caja), con el diario de lo que se escribe en la capa de la persona.
4. La caja Linux en capas: base de solo leer, `overlayfs` con la capa de la persona (por virtio-fs), su usuario sin
   root, `pacman`/`sudo`/`flatpak` como envoltorio de `Paq` y Flatpak de usuario (con S48, pasos 3 a 6).
5. La lista declarativa y sus generaciones en `Paq`, la última.
