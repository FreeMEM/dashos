# S53. Todo en inglés, para el mercado internacional

Pedido del usuario (2026-12-09): "tienes que cambiar todo al inglés; piensa que va al mercado internacional". Lo que
escribe quien usa el sistema (órdenes, palabras, nombres de cajones y ficheros, claves de los ajustes) va en inglés,
como en AmigaOS. Lo que el sistema le dice va en su idioma, con el inglés de base.

## Fases

1. **Las órdenes** (esta): nombres, plantillas, acciones y palabras que se escriben detrás. Sin alias en español: aún
   no hay nadie fuera con guiones que romper. Las palabras de las tandas de administrador también, porque se escriben
   con `Admin`.
2. **Cajones, ficheros y claves de los ajustes**: `ENV:Escritorio/dock` y sus claves (`aumento`, `posicion`...), los
   valores (`claro`, `oscuro`, `si`, `no`), `SYS:Fondos`, `Paquetes:`, `Home:Prefs/Env-Archive`, `S/Shell-Complementos`...
   Hace falta convertir lo ya guardado: al leer, se aceptan los nombres de antes y se escriben los nuevos, durante una
   versión.
3. **Los mensajes**: hoy van escritos en español en el código. Pasan al catálogo (`kit::textos::tr`), con el inglés
   de base y el español como traducción. Es lo más grande; se hace por programas, empezando por el Shell y las
   órdenes.
   El idioma de serie pasa a ser el inglés (`IDIOMA_DE_SERIE`, hoy "español"); el español, si la persona lo elige
   (decisión del usuario, 2026-12-09). Se cambia al empezar esta fase.

## Fase 1: los nombres

| Antes | Ahora | Plantilla |
|---|---|---|
| `Abrir` | `Open` | `PROGRAM/A,WAIT/S` |
| `Administrar` | `Admin` | `ACTION/M,FROM/K` |
| `Ajuste` | `Setting` | `NAME,VALUE,SAVE/S,LIST/S,DMS/K` (nombres: `theme`, `accent`, `menus`, `zone`, `language`, `country`) |
| `Fondo` | `Wallpaper` | `ACTION,VALUE,SCREEN/K,DARK/S,LIGHT/S,SAVE/S` (`OPEN`, `CLOSE`, `NEXT`, `LIST`, `FIT`, `TRANSITION`, `INTERVAL`, `EFFECT`, `CPU`, `DURATION`) |
| `Instalar` | `Install` | `DISK,MODE/M,PLAN/K` |
| `Permiso` | `Permission` | `GRANT/S,REVOKE/S,PROGRAM,PERMISSION` |
| `Registro` | `Log` | `NOTE/S,TEXT/M,REASON/K,TIMES/K/N,PROGRAM/K,CLASS/K,SINCE/K,UNTIL/K,LAST/K/N,FILE/K,ALL/S,FOLLOW/S` |
| `Usuario` | `User` | `ACTION,NAME,MORE/M,UID/K/N` (`LIST`, `PASSWORD`, `GROUPS`, `CREATE`, `DELETE`, `RESTORE`) |
| `Completa` | `Completion` | `COMMAND,TEMPLATE/F` |
| `Completar` | `Complete` | `LINE/F` |
| `Historial` | `History` | `CLEAR/S` |
| `Medidas` | `Timing` | `QUIET/S,VERBOSE/S` |
| `NewShell` | igual | `FROM/K,LOG/S,NOSTARTUP/S,COMMAND/K/F` |
| `Panel` | igual | `HORIZONTAL/S,VERTICAL/S,TAB/S,CLOSE/S,NEXT/S` |
| `Resaltar` | `Highlight` | `LINE/F` |
| `Teclea` | `TypeText` | `TEXT/F` |
| `FKey LISTA` | `FKey LIST` | |
| `Exchange` | igual | `ACTION,NAME` (hecho) |
| `Paq` | igual | `ACTION/A,NAMES/M,HOME/S,ALL/S,LINUX/S` (hecho); desde S54, subórdenes y opciones GNU (`paq install --home x`) |

Las acciones de las tandas (`Admin`, y las que piden `Paq`, `User` y `Install`):

| Antes | Ahora |
|---|---|
| `comprobar`, `matar`, `registro` | `check`, `kill`, `log` |
| `crear`, `borrar`, `devolver` | `create`, `delete`, `restore` |
| `meter <cuenta> <grupo>`, `sacar <cuenta> <grupo>` | `join`, `leave` |
| `instalar`, `actualizar`, `volver`, `quitar`, `limpiar` (`todo`, `anterior`) | `install`, `upgrade`, `rollback`, `remove`, `clean` (`all`, `previous`) |
| `instalar-sistema` | `install-system` |
| `linux-instalar`, `linux-quitar` | `linux-install`, `linux-remove` |

Lo que dice `guardian` de cada una sigue siendo la frase en llano, en el idioma de quien la lee.

Lo que no se escribe a mano se queda como estaba hasta la fase 2: el programa `C/Ordenes` y los sueltos
(`orden-abrir`...), y las acciones sueltas que los programas piden a `sesiones` (`ADMINISTRAR`: `comprobar`, `matar`,
`registro`), que `guardian` traduce a las de la tanda por su número. Los documentos de diseño de antes de S53 citan
los nombres viejos: esta tabla los traduce.

## Fase 1: cómo se probó

Las pruebas de las tandas, del Shell y de Paq en el PC; `arranque-virt` y `arranque-x86`, con los guiones de prueba
(`tools/disco_archivos.py`) y las líneas esperadas pasados a los nombres nuevos; y en la máquina de x86.

## Fase 2: ajustes y cajones

Inventario completo (ficheros, claves, valores y dónde se leen) hecho el 2026-12-09; lo que sigue es la tabla de
nombres. Se hace en pasos, cada uno con su PR:

1. El paso de lo guardado y los ajustes que tocan las órdenes: `apariencia`, `menus`, `fondo`, `fondo-pide`, `Sys/locale`. Hecho (#144).
2. `dock` y `osd`. Hecho: los lectores siguen aceptando `sí`, y el dock vigila también `ENV:Desktop`.
3. `barra` (y sus perfiles de DMS). Hecho: el traductor pasa también las zonas, pieza a pieza con sus opciones, y el
   nombre de la barra de serie; el dock deja de vigilar `ENV:Escritorio`.
4. `avisos`, `centro-control`, `discos`, `monitor`, `cajas`, `iconos`, `ventanas`, `Sonido`, `Amiga/maquina`. Hecho: el
   traductor pasa también las líneas `clave valor` (sin `=`, las del monitor y las cajas) y los valores de palabras
   sueltas (los mosaicos, los días); la máquina de la caja Amiga lee `ENVARC:`, que no se traduce, y busca también
   `Amiga/maquina` si no está `Amiga/machine`; nadie vigila ya `ENV:Escritorio`.
5. Los del Shell (`Shell/Indicador`, `Shell/Perfil`, `Shell/Historial`). Hecho: el Shell los lee de `ENVARC:`, que
   no se traduce; si no está el nuevo, lee el de antes. El indicador y el perfil los traduce al leerlos, con la tabla
   (en el disco no se tocan, como la máquina de la caja Amiga); el historial, una lista de órdenes, no se traduce: la
   primera vez se copia entero al nuevo, para que lo que se teclee después vaya detrás, y `History CLEAR` borra
   también el de antes. Los comentarios tras `;` se quedan como están. El indicador y el perfil están en la tabla del
   traductor (que los pone también en `ENV:`, donde nadie los lee); el historial, no.
6. Los cajones y volúmenes, en dos partes (la tabla, abajo). 6a, hecho: los cajones que no son volúmenes ni `Estado`; los
   de la persona los pasa `sesiones` al entrar ella. 6b, hecho: los volúmenes, `Estado` y lo concedido (`Prefs/Permisos`);
   los del sistema los pasa el servicio de archivos al montar el disco.

### Cómo se pasa lo guardado

Al entrar, `sesiones` copia `Home:Prefs/Env-Archive` a `ENV:`. Antes de copiar, si hay ficheros con el nombre de
antes y no con el nuevo, los pasa una vez: escribe el nuevo con las claves y los valores traducidos (lo que no está
en la tabla, como un comentario o una clave que no conoce, se queda igual) y, si se escribió bien, borra el viejo.
La tabla de traducción es una sola, en `usuario/src/ajustes_ingles.rs`, con sus pruebas en el PC. `SYS:` no se pasa:
se hace de nuevo con la imagen.

Los valores sí/no: los lectores aceptan `yes`/`no` y siguen aceptando `sí`/`si` (no cuesta nada y un fichero escrito a
mano en español sigue valiendo). Escriben `yes`/`no`.

### Los nombres

`ENV:Escritorio/` pasa a `ENV:Desktop/`.

| Antes | Ahora | Claves (antes → ahora) y valores |
|---|---|---|
| `Escritorio/apariencia` | `Desktop/appearance` | modo → mode (claro → light, oscuro → dark); acento → accent (violeta → violet, azul → blue, verde → green, naranja → orange, monocromo → mono, zafiro → sapphire, terminal, fondo → wallpaper); semilla → seed; esquemas → schemes |
| `Escritorio/menus` | `Desktop/menus` | sitio → place (dentro → window, barra → bar) |
| `Escritorio/fondo` | `Desktop/wallpaper` | fondo → image, oscuro → dark (y `-<salida>`; ninguno → none; `animado:` → `animated:` con aurora, luciernagas → fireflies, nieve → snow, respira → breathe); ajuste → fit (llenar → fill, encajar → fit, centrar → center, mosaico → tile, estirar → stretch); transicion → transition (ninguna → none, fundido → fade, barrido → wipe, circulo → circle, disolver → dissolve, azar → random); efecto → effect (ninguno → none, luciernagas → fireflies, nieve → snow, aurora); color; duracion → duration; pase → interval; cpu; carpeta → folder |
| `Escritorio/fondo-pide` | `Desktop/wallpaper-request` | pide → request (abrir → open, cerrar → close, siguiente → next) |
| `Sys/locale` | igual | idiomas → languages; pais → country |
| `Escritorio/dock` | `Desktop/dock` | activo → enabled; ultimo_monitor → last_monitor; autoocultar → autohide; ocultar_con_ventanas → hide_with_windows; agrupar → group; separar_fijados → separate_pinned; borde → border; lanzador → launcher; insignia_desbordado → overflow_badge; aumento → magnify; aumento_expandir → magnify_expand; pantalla_completa → fullscreen; mostrar_abiertos → show_running; colorear_activo → color_active; capa_encima → on_top; aislar_monitores → isolate_monitors; posicion → position (arriba → top, abajo → bottom, izquierda → left, derecha → right); monitores → monitors (todos → all); modo → mode (compacto → compact, barra → bar); alinear → align (inicio → start, centro → center, fin → end); iconos → icons; relleno → padding; separacion → spacing; margen → margin; hueco → gap; opacidad → opacity; radio → radius; opacidad_borde → border_opacity; grosor_borde → border_width; max_fijados → max_pinned; max_abiertos → max_running; escala_aumento → magnify_scale; indicador → indicator (circulo → circle, linea → line, ninguno → none); color_borde → border_color (texto → text, primario → primary, secundario → secondary); perfil_aumento → magnify_curve (parabolico → parabolic, coseno → cosine, gauss); al_abrir → on_open (latido → pulse, rebote → bounce, nada → none); clic_central → middle_click (cerrar → close, abrir → open); color_activo → active_color (primario → primary, secundario → secondary, contenedor_primario → primary_container, error, exito → success); fijados → pinned |
| `Escritorio/osd` | `Desktop/osd` | posicion → position (arriba-derecha → top-right, y así las ocho); siempre_valor → always_value; volumen → volume; brillo → brightness; mayusculas → caps_lock; espacio → workspace; redondez → roundness |
| `Escritorio/barra` | `Desktop/bar` | Globales: barras → bars (la de serie, principal → main; las demás conservan su nombre); radios → radius_strength; radio_ventanas → window_radius; estilo → style (expresivo → expressive, clasico → classic); formato_fecha → date_format; menu (centro → center, secciones → sections); favoritos → favorites (no se guarda: lo añade el centro). De cada barra, tras `<nombre>-` (`main-position`): nombre → name (Barra principal → Main Bar); activa → enabled; visible; posicion → position (top, bottom, left, right); monitores → monitors (todos → all); ultimo_monitor → last_monitor; espaciado → spacing; relleno → padding; hueco → gap; opacidad → opacity; opacidad_widgets → widget_opacity; sin_fondo → no_background; esquinas_rectas → square_corners; pegada → attach_to_edge; borde → border; borde_color → border_color y contorno_color → outline_color (texto → text, texto_suave → text_variant, primario → primary, secundario → secondary, terciario → tertiary, contorno → outline, error); borde_opacidad → border_opacity; borde_grosor → border_width; contorno → outline; contorno_opacidad → outline_opacity; contorno_grosor → outline_width; letra → font_scale; iconos → icon_scale; estilo → style (pildoras → pills, plano → flat); autoocultar → autohide; retardo → autohide_delay; sombra → shadow; las zonas izquierda → left, centro → center, derecha → right. Las piezas (los widgets; como en DMS cuando tiene la misma) y sus opciones: lanzador → launcher (logo: apps, sistema → os); espacios → workspaces (estilo → style: pildoras → pills, puntos → dots, lineas → lines, tarjetas → cards; numeros → index; relleno → padding; cuantos → padding_count; ocupados → occupied_only; compacto → compact; borde → focused_border); ventana → window (compacto → compact); menus; programas → running_apps; dock; isla → island; reloj → clock (compacto → compact; orden → order: hora → time, fecha → date); tiempo → weather; musica → music; portapapeles → clipboard; cpu, memoria → memory, disco → disk, temperatura → cpu_temp y temperatura_gpu → gpu_temp (minimo → min_width; memory, también gb); bandeja → tray; privacidad → privacy; estado → control_center (red → network, sonido → audio, porcentaje → percent); avisos → notifications; bateria → battery; vpn; despierto → idle_inhibitor; mayusculas → caps_lock; espaciador → spacer (tam → size); separador → separator; red_velocidad → net_speed; teclado → keyboard_layout; notas → notepad; color → color_picker; actualizaciones → updates; apagado → power. Las barras nuevas, bar2, bar3... (antes barra2). |
| `Escritorio/avisos` | `Desktop/notifications` | Como en DMS (`notification*`). posicion → position (arriba-derecha → top-right, y así las seis); animacion → animation; tiempo_baja → timeout_low; tiempo_normal → timeout_normal; tiempo_urgente → timeout_critical; barra_tiempo → timeout_bar; urgentes_en_no_molestar → dnd_allow_critical; no_molestar_desde → dnd_start; no_molestar_hasta → dnd_end; no_molestar_dias → dnd_days (lun mar mié jue vie sáb dom → mon tue wed thu fri sat sun; todos → all); privado → privacy; cuerpo_hace_accion → body_invokes_action; compacto → compact; historial → history; dias_historial → history_days; bloqueo → lock_screen (nada → none, contador → count, nombres → names, todo → full) |
| `Escritorio/centro-control` | `Desktop/control-center` | columnas → columns; mosaicos → widgets (`controlCenterWidgets` de DMS). Los mosaicos, con su nombre de DMS: usuario → user, ajustes → settings, bloquear → lock, apagar → power, editar → edit, volumen → volumeSlider, brillo → brightnessSlider, red → wifi, bluetooth, salida → audioOutput, entrada → audioInput, noche → nightMode, oscuro → darkMode, no_molestar → doNotDisturb, despierto → idleInhibitor, bateria → battery, disco → diskUsage, programas → runningApps, fondos → wallpaper; pequeño → small. Los nombres de antes ya no se leen (el `id` de dentro del código sigue en castellano y no sale al fichero). |
| `Escritorio/discos` | `Desktop/disks` | mostrar → show; lado → side (derecha → right, izquierda → left); altura → vertical (arriba → top, centro → center, abajo → bottom); tamano → size (pequeño → small, mediano → medium, grande → large); opacidad → opacity; espacio → usage; titulo → title; animaciones → animations |
| `Escritorio/monitor` | `Desktop/monitor` | Líneas `clave valor`, sin `=`. mostrar → show; esquina → corner (arriba-izquierda → top-left, y así las cuatro); bloques → blocks (reloj → clock, cpu, memoria → memory, procesos → processes, discos → disks, red → network; ninguno → none); intervalo → interval; graficas → graphs; si → yes |
| `Escritorio/cajas` | `Desktop/boxes` | Líneas `palabra ...`, sin `=`, como antes. caja → box; programa → program; escala → scale; escala-programa → program-scale; memoria → memory. `general`, las cajas (amiga, linux, ppc), los aspectos (dashos, original), las escalas (auto, 1-3) y los nombres de los programas no cambian. Es también el texto de `dashos_tema_v1.cajas`. |
| `Escritorio/iconos` | `Desktop/icons` | tema → theme; estilo → style (a, b, c) |
| `ventanas` | `windows` | Es también el texto de `dashos_tema_v1.ventanas`. mosaico → tiling; hueco → gap; anchos → widths; guias → guides (1/0 → yes/no; el compositor sigue leyendo 1 y 0) |
| `Sonido` | `Sound` | tema → theme (Cristal → crystal, Suave → soft, Retro → retro); sonidos → sounds; volumen_sonidos → sounds_volume; ecualizador → equalizer (Plano → flat, Graves → bass, Agudos → treble, Voz → voice, Rock → rock, Electrónica → electronic, Clásica → classical, Noche → night); limitador → limiter; espacial → spatial (apagado → off, ensanchar → widen, auriculares → headphones); latencia → latency (normal, para tocar → low, ahorro → powersave) |
| `Amiga/maquina` | `Amiga/machine` | kickstart, igual (y su valor `aros`). La máquina lo lee de `ENVARC:`: sin el nuevo, lee el de antes. |
| `Shell/Indicador` | `Shell/Prompt` | Líneas `clave valor`, sin `=`; `;` para los comentarios. tema → theme (amiga, segmentos → segments, sobrio → plain); segmentos → segments (usuario → user, cajon → dir, codigo → status, trabajos → jobs, hora → time, git); color → color, con el segmento y su color (negro → black, rojo → red, verde → green, amarillo → yellow, azul → blue, magenta, cian → cyan, blanco → white; claro → bright). Los códigos de la orden `Prompt` (`%S`, `%N`, `%R`) son los de AmigaDOS y no cambian |
| `Shell/Perfil` | `Shell/Profile` | Como el indicador. letra → font_size; colores → colors (sistema → system, claro → light, oscuro → dark); columnas → columns; filas → rows; translucidez → transparency |
| `Shell/Historial` | `Shell/History` | Una orden por línea: no se traduce. |

Los cajones y volúmenes (paso 6): `Programas:` → `Programs:`, `Paquetes:` → `Packages:`, `Estado` → `State`
(`Cuentas` → `Accounts`, `Registros` → `Logs`, `Servicios` → `Services`), `Fondos` → `Wallpapers`, `Iconos` → `Icons`,
`Datos:` → `Data:`, `C/Ordenes` → `C/Commands`, `S/Shell-Complementos` → `S/Shell-Plugins`, `Prefs/zona` →
`Prefs/timezone`, `Prefs/Permisos` → `Prefs/Permissions`, `Prefs/Red` → `Prefs/Network`, y en `Home:` `Música` →
`Music`, `Imágenes` → `Pictures`, `Descargas` → `Downloads`, `.Papelera` → `.Trash`.

### Paso 6: los cajones en un disco instalado

Cómo se actualiza hoy un disco instalado (2026-12-09): no se actualiza. El instalador solo instala o reinstala, y
reinstalar borra la partición de DashOS entera, con los `Home:` dentro. Cambiar `SYS:` entero y dejar lo demás (S8) está
sin hacer. Los servicios van dentro del kernel (el `.EFI`) y las órdenes en el disco (`C:`): poner un `.EFI` nuevo sobre
un disco viejo no vale tampoco hoy. Así que lo que solo vive en la imagen se rehace con ella y no hay que pasarlo. Sí hay
que pasar lo que cambia mientras se usa: el `Home:` de la persona (cuando S8 exista, lo que sobrevive a una
actualización), `Estado` y `Paquetes`. Nunca se borra nada de la persona.

Cómo se pasa cada uno:

- **Imagen**: nada. Lo hace de nuevo `tools/disco_archivos.py` con el nombre nuevo.
- **Al entrar**: `sesiones` lo renombra con `VOL_MUDAR` del servicio de archivos, antes de abrir su `Home:` al
  escritorio, como `Home:Datos` a `Home:Apps` (S47). La tabla es `usuario/src/cajones_ingles.rs`, con sus pruebas en el
  PC. Si está el viejo y no el nuevo, el viejo cambia de nombre con todo dentro; si están los dos, no se toca nada y se
  dice por el puerto serie ("están Home:X y Home:Y; no se mezclan"). Los nombres van en UTF-8 compuesto, como los
  escribe DashOS (`ú`, un carácter).
- **Leer los dos**: un camino guardado en un ajuste con el cajón de antes se lee con el de ahora. En 6b, las asignaciones
  de Paq (`NOMBRE=Paquetes:Saludo`, `NOMBRE=Home:Paquetes/Mio`): `sesiones` las lee con el de ahora
  (`cajones_ingles::asignacion_al_dia`) hasta que Paq las vuelve a escribir (el servicio, al arrancar; la orden, en la
  siguiente transacción).
- **Al arrancar** (6b): se renombra antes de que nadie lo abra. `inicio` da raíces como `State/Services/<servicio>` y
  `Packages` al lanzar los servicios, antes que `sesiones`. Lo hace el servicio de archivos al montar el disco (decidido
  al hacer 6b): tras comprobarlo y antes de leer la primera orden, así que ningún alta llega antes. `inicio` tendría que
  esperar al servicio y pedírselo con una orden nueva; el servicio ya tiene el disco abierto y no depende de nadie. La
  tabla es `SISTEMA`, en `usuario/src/cajones_ingles.rs`, con el mismo paso que al entrar (si están los dos, no se toca
  nada y se dice por la serie: "están SYS:Estado y SYS:State; no se mezclan"). Con el disco de solo lectura no se toca.

| Antes | Ahora | Quién lo crea | Sitios (en `main`, sin bitácoras) | En un disco instalado | Paso |
|---|---|---|---|---|---|
| `SYS:Fondos` | `SYS:Wallpapers` | la imagen | 93 líneas en 21 ficheros, con el de `Home:` | imagen; los caminos de `Desktop/wallpaper` (`image`, `dark`, `folder`) con `SYS:Fondos` o `Home:Fondos`, leer los dos (`kit::fondos::ajustes::camino`) | 6a |
| `Home:Fondos` | `Home:Wallpapers` | la persona ("Añadir fondo") | (arriba) | al entrar, y leer los dos | 6a |
| `SYS:Iconos/Linux` | `SYS:Icons/Linux` | la imagen (`DASHOS_ICONOS_LINUX`) | 20 en 9, con el de `Home:` | imagen | 6a |
| `Home:Iconos` | `Home:Icons` | la persona (los temas de Linux que pone) | (arriba) | al entrar | 6a |
| `C/Ordenes` | `C/Commands` | la imagen | 24 en 11 | imagen (también el nombre del programa en los permisos de `sesiones`) | 6a |
| `SYS:S/Shell-Complementos` | `SYS:S/Shell-Plugins` | la imagen | 14 en 3, con el de `Home:` | imagen | 6a |
| `Home:S/Shell-Complementos` | `Home:S/Shell-Plugins` | la persona | (arriba) | al entrar | 6a |
| `SYS:Prefs/zona` | `SYS:Prefs/timezone` | la imagen (nadie lo escribe aún: `Setting zone` no sabe) | 37 en 17 | imagen | 6a |
| `SYS:Prefs/Red` | `SYS:Prefs/Network` | la imagen (solo se lee) | 48 en 16 | imagen | 6a |
| `Home:Música`, `Home:Imágenes` | `Home:Music`, `Home:Pictures` | `sesiones` al entrar (las raíces de la caja Amiga, que se crean si faltan) | 19 en 9 | al entrar | 6a |
| `Home:Linux/Documentos`, `Música`, `Imágenes`, `Vídeos` | `Home:Linux/Documents`, `Music`, `Pictures`, `Videos` | la caja Linux (`dashos-carpetas`, si faltan) | 2 en 1 | al entrar (pruebas de uso, vuelta 14) | 6a |
| `Home:Descargas` | `Home:Downloads` | la caja Linux (`ficheros_caja.rs`, si falta) | unas 10 en 4 | al entrar (antes de que se encienda la caja) | 6a |
| `Home:.Papelera` (`archivos`, `info`) | `Home:.Trash` (`files`, `info`) | el explorador, si falta; la caja Amiga, `.Papelera/amiga` | 22 en 7 | al entrar (`.Papelera` y después `.Trash/archivos`) | 6a |
| `Home:Prefs/Permisos` | `Home:Prefs/Permissions` | `sesiones` (cajón suyo: si falta, lo crea vacío al leer) | 50 en 10, con el de `Estado` | al entrar, antes de leerlo (`cajones_mudar` va antes de `cargar_permisos`) | 6b, hecho |
| `Estado` (`Cuentas`, `Registros`, `Servicios`, `Prefs/Permisos`) | `State` (`Accounts`, `Logs`, `Services`, `Prefs/Permissions`) | la imagen, y se escribe en uso: las cuentas, el registro, lo concedido del sistema, los cajones de los servicios | unas 430 líneas en 60 ficheros (`Estado`); `Cuentas` y `Registros`, cientos más | al arrancar, el servicio de archivos (`SISTEMA`). Lo de dentro que no está en la tabla (`Paq/Repositorios`, `Paq/Claves`, los ficheros de `Accounts` y `Logs`) se queda con su nombre | 6b, hecho |
| `Paquetes:` (`SYS:Paquetes`, `Home:Paquetes`) | `Packages:` | la imagen; lo escribe `paq` (lo instalado para todos) y, en el `Home:`, la persona (S49) | 132 en 21 | al arrancar el de `SYS:` (`SISTEMA`), al entrar el de `Home:` (`HOME`); los caminos de `Paq/Asignaciones`, leer los dos | 6b, hecho |
| `Programas:` (`SYS:Programas`) | `Programs:` | la imagen | 214 en 50 | imagen (el dock guarda los fijados por su nombre, sin el cajón) | 6b, hecho |
| `Datos:` | `Data:` | la tabla de nombres de un programa encerrado (su `Home:Apps/<programa>`) | 44 en 21 | nada en el disco: es un nombre de la tabla | 6b, hecho |

Cómo se probó 6b: las pruebas en el PC de las tablas, del paso y de las asignaciones (`cajones_ingles.rs`); y el disco de
las pruebas trae `SYS:Paquetes` y el `Home:Paquetes` de Ana (con sus asignaciones escritas con `Home:Paquetes/`), que
pasan al arrancar y al entrar, y un `SYS:Estado` de antes junto al `State` de ahora, que no se mezclan.

Los nombres nuevos (`State`, `Programs`, `Data`, `Packages`) quedan reservados, con los de antes, para las cuentas y las
asignaciones de los paquetes.

Fuera de la lista, con nombres en castellano aún: `SYS:Amiga/Programas` (los programas de AmigaOS del usuario) y
`SYS:Prefs/Menu/Linux/Programas`; `SYS:Prefs/Network/hora` y `registro`; `SYS:Prefs/fuente`,
`amigaos`, `programas-amiga` y `Menu`; y en el disco de las pruebas `SYS:Imagenes` y `Amiga:Iconos` (datos de prueba).

## Fase 3: cómo se hace

Se decidió el 2026-12-09, al empezarla.

**El texto base, en inglés, en el código.** Cada texto que ve la persona va como `tr(n, "inglés")` (o `trf`, con
huecos), igual que hasta ahora iba el castellano. El idioma de serie (`idioma::IDIOMA_DE_SERIE`) es `english`: con él no
se busca catálogo. Los días y los meses de serie, `idioma::fecha::INGLES`. Lo que ya tenía catálogo (kit, `cambio`,
centro, Workbench, explorador) se giró con un guion: el inglés de `locale/english/*.ct` pasó al código y el castellano
de antes a `locale/español/*.ct`. `locale/english/` ya no existe.

**El castellano, en `locale/español/`.** Un `.ct` por catálogo, con el inglés en el comentario de cada texto, y
`locale/idiomas/español.ct` para los días y los meses (`LOCALE:Languages/español.language`). Al cambiar o añadir textos:
`tools/catalogo.py todo -o build/Locale` (rehace los `.cd`), `tools/catalogo.py ct locale/<x>.cd --language español
--update locale/español/<x>.ct -o locale/español/<x>.ct`, y se traduce lo que quede vacío.

**Que no falte una traducción.** `make -C kernel catalogos` (`tools/catalogo.py todo --comprobar`, que va antes de
cada imagen y de `make prueba`) falla si al castellano le falta un texto o un catálogo, si el inglés de una traducción
cambió (hay que revisarla), o si vuelve a aparecer `locale/english/`. El castellano tiene que estar entero
(`COMPLETOS` en la herramienta); otro idioma que llegue solo avisa de lo que le falta. Lo que la herramienta no ve: un
texto escrito sin `tr`. Eso lo dice esta lista de programas pasados.

**El Shell y las órdenes: un catálogo, `shell`.** De `shell/src` y `ordenes/src` (`shell::textos::{tr, trf}`). Cada
orden lo pone al arrancar (`Orden::arrancar`) leyendo solo `ENV:Sys/locale` (y, si no trae idiomas,
`ENV:Sys/locale.prefs`) y el catálogo: ni días ni zona horaria, que las órdenes no usan. En inglés sin nada elegido son
dos preguntas al servicio de archivos; en castellano, tres. Las ayudas de S54 (las tablas de `--help`) llevan
`opciones::tr(n, "...")`, una función `const` que solo guarda el número y el texto: se traducen al escribir la ayuda.
Los nombres de las órdenes, de sus opciones y de sus palabras no se traducen (fase 1).

**Lo que no se traduce.** Lo que va al puerto serie y al registro del sistema: es para quien desarrolla y lo leen las
pruebas de arranque. Se queda como está.

**El país de serie sigue siendo España.** Nadie lo ha decidido. Con inglés y España, la fecha larga sale "Sunday, 15 de
November de 2026" (el formato de España lleva "de"); la usan pocos sitios (`cambio`). Queda por decidir: otro país de
serie, o que lo elija el instalador.

**Las pruebas de arranque: Ana elige castellano.** El disco de las pruebas le pone a Ana `Sys/locale` en su
`Home:Prefs/Env-Archive` (`languages = español`, `country = españa`), como si lo hubiera elegido en Ajustes. Carla
sigue en inglés, que ahora es el de serie. El disco de usar (`DASHOS_DISCO=uso`) no trae nada: inglés.

Por qué así y no esperar inglés: cientos de líneas esperadas llevan lo que ve Ana. Si esperasen inglés, habría que
reescribirlas cada vez que un programa pasa al catálogo. Con Ana en castellano no cambian al pasar un programa, y queda
probado elegir castellano. Lo de serie lo prueban Carla y el disco de usar (las capturas). Cambia poco: la prueba de
los catálogos malos pasa de Carla a Ana (`Catalogs/español/rota.catalog` y `ajena.catalog`), y el tramo de la prueba
del Shell en que Ana pone `english` ve ya las órdenes en inglés.

**El orden.**

1. Lo común: el idioma de serie, los catálogos girados, la herramienta, el disco de las pruebas. Hecho.
2. El Shell y las órdenes, las más usadas primero: lo común a todas (`texto_error`, las plantillas, `--help`), Paq,
   `Setting`, las de AmigaDOS de cada día (`Copy`, `Delete`, `Dir`, `List`, `MakeDir`, `Rename`, `Type`...), las propias
   (`User`, `Log`, `Admin`, `Permission`, `Install`, `Wallpaper`, `Open`), FKey y Exchange, y el Shell mismo
   (`ordenes/src/bin/shell.rs` y el crate `shell`).
3. Lo que la persona ve antes: `guardian` (entrar, bloquear), la barra y el dock, Ajustes, los avisos.
4. Los demás programas de `usuario/src/bin/`, la caja Linux y los servicios que hablan con la persona.

Los textos nuevos del centro (MSG_996 a MSG_1003, del centro que se adapta) se tradujeron al girar.

**Dónde va el paso 2 (2026-12-10).** Hecho entero: lo común (`texto_error`, las plantillas, `--help` de las órdenes con
opciones GNU), Paq, `Setting`, las de AmigaDOS de cada día, `User`, `Log`, `Admin`, `Permission`, `Install`,
`Wallpaper`, `Open`, el Shell mismo (sus mensajes, sus menús y los del crate `shell`), FKey y Exchange (sus mensajes y
la ventana), y los mensajes del crate `paq`. Todo en un catálogo, `shell`; el crate `paq` lo comparte
(`paq::textos::compartir`, que pone `ordenes::poner_idioma`). Las cabeceras en comentario de los ficheros de `ENV:`
(`CABECERA_TEMA`, `CABECERA_MENUS`, `prefs::CABECERA_TEXTO`, la del fondo), en inglés: son contenido de fichero, no
llevan catálogo.

- Las generaciones de Paq guardan el cambio en líneas neutras (`cambio::para_generacion`: las de `Cambio::linea`,
  "install hola 1.0 firmamal explicit", separadas por "; "), no en la frase; `Paq generations` las dice en el idioma
  de quien mira (`cambio::describir`). Las generaciones de antes, con la frase en castellano, se enseñan tal cual.
- El servicio `paq` no tiene persona: lo que dice en el registro sale en inglés (una línea esperada de la prueba lo
  dice).
- El Shell no cambia de idioma en marcha: un Shell abierto sigue en el suyo; las órdenes que lanza, no (cada una lee el
  idioma al arrancar).

**Dónde va el paso 3 (2026-12-10).** Los programas del sistema que se ven antes no leen `LOCALE:` ni el `ENV:` de la
persona (`guardian` no tiene servicio de archivos; la barra solo ve `Programs/` y `Prefs`). Le piden su catálogo a
`sesiones`: `CATALOGO_DELANTE` (138, `docs/referencia/servicios.md`; el cliente, `usuario/src/catalogo_delante.rs`).
`sesiones` elige el primer idioma de `languages` de la persona de delante (o, sin nadie o sin ninguno con ese catálogo,
del sistema) que tenga `SYS:Locale/Catalogs/<idioma>/<nombre>.catalog`, y lo da en un objeto de memoria; si es el que
ya tiene, no lo lee; y recuerda lo elegido por catálogo mientras sigue la misma persona delante (hasta 60 s, o
hasta que alguien guarda un `Sys/locale`), así que pedirlo otra vez no mira el disco. Lo pide cada programa al arrancar y cada 5 s (la barra, el dock, el panel rápido, el Workbench), cada vez que
enseña la pantalla (`guardian`) o antes de pintar (el panel de `fondo`). No se queda esperando: si `sesiones` tarda (está
comprobando una contraseña, por ejemplo), la respuesta se recoge la vez siguiente; esperarla 3 s hacía que el
compositor soltara a `fondo` por no leer sus eventos (arranque-x86). Hecho:

- La barra (catálogo `barra`): el lanzador, los avisos (los emergentes y el centro), el monitor de procesos, el Dash
  del reloj y los nombres de los días y los meses de la fecha (`barra_config::Nombres`; de serie, en inglés).
- El dock (`dock`): el menú, la burbuja y el OSD.
- Los mosaicos del centro de control: sus nombres van al catálogo del kit (`cc_rejilla::Def::visto`).
- El panel rápido (`panel`): el estado de la red y del sonido, los plazos de no molestar, el menú de apagar, el detalle
  de cada mosaico y la tira de edición. Pide su catálogo y el del kit. Lo que dice al registro sigue igual (los
  nombres del menú de apagar y de los plazos van aparte: `energia_visto`, `plazo_visto`).
- `guardian` (`guardian`): la entrada, el bloqueo, el primer arranque, recuperar la contraseña y el código, con la
  fecha y el contador de avisos del bloqueo.
- Ajustes: el editor de la barra (`barra_editor`, al catálogo del centro), la lista de barras, el estilo y los temas
  de iconos, y los nombres de Sonido.
- El panel del escritorio de `fondo` (`fondo`): el reloj, la CPU, la memoria, los discos y la red.
- El grupo "System (N)" y "Other users (N)" de los procesos (`monitor::Entrada::visto`, catálogo del kit), en el
  desplegable de la barra, en Ajustes y en el panel de `fondo`. `titulo()` sigue para el registro, sin traducir.
- El Workbench (`workbench`) pide sus catálogos a `sesiones` como los demás (antes leía el `ENV:` del sistema al
  arrancar, antes de que entrase nadie): el widget "Disks" y sus menús salen en el idioma de quien está delante, y lo
  mira otra vez cada 5 s (con la medida de los discos).
- El registro de widgets de la barra (`barra_config::REGISTRO`: el nombre, lo que explica, sus opciones y por qué aún
  no se ve), al catálogo del centro: cada texto es un `barra_config::Texto` (número e inglés, `tr(n, "...")` en una
  función `const`), y lo traduce el editor de la barra (`barra_editor::visto`).

- Ajustes (el centro) no pide su catálogo a `sesiones`: es de la persona (ve su `ENV:`, `LEEN_IDIOMA` en `sesiones`) y
  lee su idioma como los demás programas (`idiomas::arrancar`). Antes de que entre nadie va en el idioma del sistema; al
  entrar, vigila su `ENV:` y pasa al suyo ("idioma en marcha"), con el grupo "System (N)" de su monitor. Lo que parecía
  un fallo ("sigue en inglés con Ana delante") era la prueba de arranque: lo que el guion hace en Ajustes va antes de que
  entre Ana. La prueba mira ahora el cambio al entrar ella (`[centro] se ve:`, con el título, una categoría y la suma
  del monitor) y otra vez al pasar a inglés con `Setting language english`.
- Las cajas en las listas de procesos (la barra, Ajustes > Monitor del sistema y el panel de `fondo`): "Amiga box" y
  "Linux box", "Caja Amiga" y "Caja Linux" en castellano (`monitor::Entrada::visto`, catálogo del kit). En el registro,
  como antes (`titulo`).
- Ajustes > Acerca de da la hora en la zona del sistema (`SYS:Prefs/timezone`, como la barra y el panel de `fondo`), con
  su nombre; antes, en UTC.

- Las preguntas de `guardian` (2026-12-10): los permisos, los cambios de permiso (`Permission`), los ficheros de la caja
  Amiga, las tandas de administrador, el código de recuperación, cambiar la contraseña y apagar o reiniciar con otras
  sesiones abiertas. Cada pregunta pide su catálogo a `sesiones` antes de salir, como la pantalla de entrada: sale en el
  idioma de quien está delante (sin nadie, en el del sistema). Lo que dice por la serie, igual que antes.
- Sus teclas (decisión del usuario del 2026-12-10): en inglés, Mayús+Y "Yes" (permisos), Mayús+A "Always" (ficheros de
  la caja Amiga; se guarda), O "Only this time", N "No" y D "Details"; en castellano, Mayús+S "Sí" y "Siempre", E "Esta
  vez", N "No" y D "Detalles". La tecla es la primera letra de la palabra del catálogo (`respuestas` en `guardian`): el
  botón la subraya y el bucle de las teclas mira lo mismo, así que lo que se ve y lo que vale no se separan. El sí y el
  siempre siguen pidiendo Mayúsculas. Intro y Esc, como antes (tandas, código, contraseña). "Shift" ("Mayús") va pequeño
  en el botón.
- Las frases de los permisos (`permisos_texto`) y de las tandas (`tanda::Frase`) se escriben en inglés en el código, cada
  una como `traducible::Texto` (número e inglés, un `tr` `const`), y las traduce quien las enseña con su `tr`
  (`.traducida(tr)`): `guardian` y las órdenes `Permission`, `Admin` y `User`. Sus números (de 2001 en adelante) están en
  los dos catálogos, el de `guardian` y el del Shell (`locale/programas.txt` lista los dos ficheros en las dos líneas). El
  registro de `sesiones` y la serie las escriben sin traducir, en inglés.
- La tanda viaja como datos (`TANDA_LISTA`): una línea por acción como se escribe en la lista (`tanda::Accion::linea`) y,
  en las de `kill`, el programa y la persona. `guardian` la lee con `tanda::leer` (una línea que no se lee, no se enseña:
  se contesta que no) y compone la frase.
- El título de Ajustes en castellano es "Ajustes" ("Settings" en inglés); antes, "Centro de control", como una de sus
  categorías. La ventana de prueba del kit (`ajustes`), que el guion busca por su título, pasa a "Ajustes del kit".

El paso 3 queda cerrado. Se sabe, y no se arregla aquí: lo que los programas del sistema ya tienen en pantalla cuando
cambia quien está delante se queda hasta que se repintan (la barra repinta al cambiar; el dock y el panel, en lo
siguiente que abren). Y por qué no vale una lista de una tanda (`tanda::Mala`, lo que dicen `Admin` y `User` si una línea
no vale) sigue en castellano: es del paso 2, de las órdenes.

**En la prueba de arranque.** Lo que el guion hace en Ajustes (Permisos, Discos, Apariencia, Acerca de...) va antes de
que entre Ana: el centro está en el idioma del sistema, el de serie, y sale en inglés. Se titula "Settings", y el guion
(`tools/prueba_uefi.sh`) lo acepta con los dos títulos y busca los fondos de Apariencia también como "Wallpaper:". Al
entrar Ana pasa a castellano (lo mira la prueba). Las líneas del registro (`println!`) no se traducen. Y como
Ana tiene su `Sys/locale` en `Home:Prefs/Env-Archive`, `ENVARC:Sys` sale de su capa.

Las preguntas de `guardian` que salen antes de que entre Ana (los permisos de `pide`, los ficheros de la caja Amiga) van
en inglés: el guion contesta con las teclas del idioma que dijo `guardian` la última vez ("[guardian] idioma: X"; sin
ninguno, inglés): Mayús+Y, O y Mayús+A antes de Ana; Mayús+S y E con ella. Las frases de las tandas salen por la serie en
inglés (las líneas esperadas también).
