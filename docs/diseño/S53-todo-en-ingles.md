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
| `Paq` | igual | `ACTION/A,NAMES/M,HOME/S,ALL/S,LINUX/S` (hecho) |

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
