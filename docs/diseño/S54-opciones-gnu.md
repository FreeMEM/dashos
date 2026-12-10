# S54: las órdenes propias, con opciones al estilo GNU

Decisión del usuario (2026-12-09). No le gustaba cómo funciona Paq: "debería tener el formato de parámetros como se
hace en Linux, con los parámetros en plan `--help` `-h`, `--loquesea` `-q`... Vamos a seguir un estándar conocido".

## Lo decidido

- **Todas las órdenes propias de DashOS** pasan a opciones al estilo GNU (`getopt_long` de POSIX y GNU). Las de AmigaDOS
  (`Dir`, `List`, `Copy`, `Delete`, `Assign`, `Echo`, `If`...) siguen con su plantilla de `ReadArgs`: los guiones y los
  programas Amiga cuentan con ella.
- **Paq, con subórdenes como apt y dnf**: `paq install firefox`, `paq remove --home x`, `paq search texto`, `paq list`,
  `paq upgrade`, `paq info x`, `paq generations`, `paq rollback [N]`, `paq clean`, `paq repos`, `paq keys`.

## La forma (la de GNU)

- Opción corta: `-h`; varias juntas: `-qy`; con valor: `-o fichero` o `-ofichero`.
- Opción larga: `--help`; con valor: `--output fichero` o `--output=fichero`; se puede acortar mientras no sea ambigua
  (`--hel`).
- `--` acaba las opciones: lo de detrás son argumentos aunque empiecen por `-`.
- Las opciones y los argumentos pueden ir mezclados (como GNU, no como POSIX estricto).
- En todas: `-h` y `--help` (la ayuda, a la salida normal, y código 0) y `--version`. Una opción que no existe o a la
  que le falta el valor: un error que dice cuál y "prueba --help", y código de error (`RC_ERROR`).
- Las de siempre, donde tengan sentido: `-q`/`--quiet`, `-v`/`--verbose`, `-y`/`--yes`, `-a`/`--all`, `-f`/`--force`,
  `-n`/`--dry-run`.
- La ayuda, como la de GNU: `Usage: paq <command> [options] [names...]`, la lista de subórdenes y de opciones, cada una
  con su frase. Los textos van al catálogo (S53, fase 3).
- El nombre de la orden no cambia (DashOS no distingue mayúsculas en las órdenes): `Paq` y `paq` son la misma.

## Pasos

1. El analizador común, en `ordenes` (una tabla de opciones por orden; saca la ayuda de la misma tabla), con sus
   pruebas en el PC.
2. Paq con él y con sus subórdenes. Lo que lanza Paq por dentro (Paq Lista del escritorio, el instalador, los guiones de
   prueba) se pone al día en el mismo cambio.
3. El inventario de las órdenes propias (las que no son de AmigaDOS 3.1) y, en tandas, el resto: `Admin`, `Install`,
   `Log`, `Open`, `Permission`, `Setting`, `User`, `Wallpaper`, `Exchange`, `Zone` y las internas propias del Shell
   (`Panel`, `Highlight`, `Complete`, `Completion`, `Timing`, `TypeText`, `Why`, `History`...). El inventario dice
   cuáles son de AmigaDOS y se quedan.

## Los paquetes, `.paq`

Decisión del usuario (2026-12-09): los paquetes de DashOS llevan la extensión `.paq`: `nombre-versión-release.paq`
(antes `.tar.gz`). Por dentro, lo mismo: `tar` ustar con gzip, con el manifiesto en la raíz y lo demás en su cajón. Paq
no mira la extensión (baja lo que dice la `Url` del índice); la pone quien hace el repositorio (`tools/repo_paq.py`, y
Hangar cuando publique `aarch64-dashos`: bitácora de Paq, "Para la sesión de Hangar", punto 7).

## Hecho: pasos 1 y 2 (2026-12-09)

- **El analizador**, en `ordenes/src/opciones.rs`: una `Tabla` por orden (nombre, uso, frase, subórdenes y opciones),
  `leer` (la línea en `Leido`: opciones, argumentos, si se pidió la ayuda o la versión) y `ayuda` (el texto, de la
  misma tabla). `Orden::opciones` lo usa: parte la línea con las comillas de AmigaDOS, enseña la ayuda o la versión y
  acaba, o dice el error con la pista y acaba con 10 (`Orden::mal_uso`, también para los errores de uso de cada orden).
  Pruebas en el PC: `rustc --edition 2024 --test ordenes/src/opciones.rs` (13, en `make -C kernel prueba`).
- **Paq**: `paq <orden> [opciones] [nombres...]`. Subórdenes: `install` (`in`), `remove` (`rm`), `search` (`se`),
  `info`, `list` (`ls`), `update`, `upgrade` (`up`), `generations` (`gen`), `rollback` (`back`) `[N]`, `clean`,
  `repos`, `keys` y `help`. Opciones: `--home`, `--linux`, `-a`/`--all`, `-n`/`--dry-run`, `-q`/`--quiet`,
  `-y`/`--yes`, y las de todas. La plantilla de `ReadArgs` (`ACTION/A,NAMES/M,HOME/S,ALL/S,LINUX/S`) ya no vale.
- Lo que lanzaba Paq con la forma vieja: solo el guion del Shell de `arranque-virt` (`tools/disco_archivos.py`). Ni
  el escritorio ni el instalador lanzan `Paq`; las líneas de las tandas (`install saludo 1.0-1 prueba explicit`) son
  de `sesiones` y el servicio, no de la orden, y no cambian.

### Elegido al implementar

- **El analizador va en un fichero sin nada del sistema** (`opciones.rs`, solo `alloc`), para probarlo en el PC con
  `rustc --test` como otros de `usuario/`: la biblioteca `ordenes` no se compila para el PC.
- **Las subórdenes no se acortan** (`ins` no es `install`), como en apt; valen los atajos de siempre y no distinguen
  mayúsculas (`Paq Install x` sigue valiendo: DashOS no las distingue en las órdenes). Las opciones sí las
  distinguen, como en GNU.
- **`update`**, como `apt update`: lee y comprueba los índices (firmas, serie) y dice cuántos de lo instalado tienen
  versión nueva, para todos y para ti. No guarda nada: Paq lee los índices en cada transacción.
- **`-n`/`--dry-run`** (`apt -s`): el plan, sin cerrojo ni tanda; solo lee. `clean` no lo tiene (lo dice).
- **`-q`/`--quiet`**: sin el plan ni "Se pide la contraseña..."; los avisos, los errores y el "Hecho" salen igual.
- **`-y`/`--yes`** se acepta y no cambia nada: Paq no pregunta en la terminal (lo de todos lo confirma `guardian`, lo
  de cada uno no se confirma). Así vale lo que se escribe por costumbre de apt.
- **`--home` y `--linux`, sin corta**: `-h` es la ayuda y no hay otra letra clara (apt tampoco tiene corta para esto).
- **Sin suborden**: error "falta qué hacer" con la pista (como GNU con un operando que falta). `paq help` es la ayuda,
  como `dnf help`.
- **La ayuda, en el idioma del sistema** ("Uso:", "Órdenes:", "Opciones:"), como el resto de lo que dice Paq hasta el
  catálogo (S53, fase 3); el formato es el de GNU. Las opciones de cada suborden no tienen ayuda aparte: una sola
  ayuda, que dice con qué suborden va cada opción (C:Paq va justo de sitio).
- **Los errores llevan el nombre de la orden como las demás de DashOS** (`Paq: opción desconocida: --x`), y debajo
  `Prueba "paq --help".`
- **`--version`** dice `paq (DashOS) <versión de las órdenes>`, como `Version`.

## Paso 3: el inventario (2026-12-10)

Las órdenes que hay hoy y qué les toca. Las de AmigaDOS 3.1 se quedan con su plantilla de `ReadArgs`; las propias
pasan a opciones al estilo GNU.

| Dónde | De AmigaDOS 3.1 (se quedan) | Propias (pasan a GNU) |
| --- | --- | --- |
| `SYS:C/Commands` (`ordenes/src/base/`) | `Ask`, `Assign`, `Cd`, `Copy`, `Date`, `Delete`, `Dir`, `Echo`, `Filenote`, `Info`, `List`, `MakeDir`, `Protect`, `Rename`, `Type`, `Version`, `Wait` | `Admin`, `Install`, `Log`, `Open`, `Permission`, `Setting` (ya con opciones GNU desde S56, paso 1a), `User`, `Wallpaper` |
| Programas sueltos (`ordenes/src/bin/`) | | `Paq` (hecha, paso 2), `Exchange` y `FKey` (las commodities son de AmigaOS, pero su uso desde el Shell, `Exchange LIST`, `FKey LIST`, es de DashOS) |
| Internas del Shell | `Alias`, `Break`, `Get`, `GetEnv`, `NewShell`, `Path`, `Prompt`, `Run`, `Set`, `SetEnv`, `Status`, `Unalias`, `Unset`, `UnsetEnv`, `Which` | `Cls`, `Complete`, `Completion`, `Highlight`, `History`, `Panel`, `Timing`, `TypeText`, `Why` |
| De control del Shell | `Else`, `EndCLI`, `EndIf`, `EndShell`, `EndSkip`, `Execute`, `FailAt`, `If`, `Lab`, `Quit`, `Skip` | |

- `ordenes/src/bin/sueltas/` no trae órdenes nuevas: es cada orden de `SYS:C/Commands` en su programa (con
  `DASHOS_ORDENES_SUELTAS=1`), con el mismo código.
- `Zone` no existe como orden: la zona horaria es `Setting zone` (S56, paso 1a).
- `SYS:System/Shell` con `FROM`, `LOG`, `NOSTARTUP` y `COMMAND` se queda: es lo que le pasan `NewShell` y `Run`, no una
  orden que se teclee.

## Hecho: paso 3 (2026-12-10)

Todas las órdenes propias del inventario tienen `--help`/`-h`, `--version`, y ante un error dicen la pista
(`Try "orden --help" for more information.`) y acaban con 10. Lo que las lanza por dentro (los guiones de prueba de
`tools/`, `disco_archivos.py`) usa la forma nueva. Y `Setting` sabe del cursor de Ajustes > Apariencia (PR #166):
`cursor` (`amiga`, `theme` o un tema Xcursor instalado) y `cursor-size` (`normal`, `large`, `huge`).

### Elegido al implementar

- **El lector y las tablas, en el crate `shell`** (`shell::opciones` y `shell::ordenes`): así Tab y el resaltado saben
  de cada `--opción` y de cada suborden sin cargar la orden. Cada orden de la lista es `Forma::Plantilla` (las de
  AmigaDOS, su plantilla de `ReadArgs`) o `Forma::Opciones` (su tabla GNU). `Completion` sigue registrando plantillas
  de `ReadArgs` para órdenes de fuera; una opción GNU se puede escribir ahí como `--quiet/S`.
- **Tab ofrece las `--largas` solo si lo tecleado empieza por `-`**, y las subórdenes siempre (sus alias, no). Las
  cortas (`-s`) se resaltan pero no se ofrecen.
- **Las subórdenes no distinguen mayúsculas**: `User LIST`, `Panel VERTICAL`, `Permission GRANT` o `Wallpaper
  SELECTOR` siguen valiendo. Las palabras clave de antes (`QUIET`, `WAIT`, `LAST`...) pasan a opciones (`--quiet`,
  `--wait`, `-n`...). `Setting` sigue aceptando `SAVE`, `LIST` y `DMS <fichero>`, que usan guiones viejos.
- **`User`**: los grupos al crear con `-G grupo1,grupo2`, y `join`/`leave` para meter y sacar (lo de `+grupo` y
  `-grupo` ya no: `-admin` se leería como una opción). El número, con `--uid`.
- **`Log note <texto>`** apunta; sin `note`, lee. `--reason` y `--times` van solo con `note`; las de leer, solo sin él.
- **`Install`**: los modos en inglés (`free-space`, `whole-disk`, `reinstall`, `shrink`); los de antes en castellano
  siguen valiendo. `--dashos-first` en vez de la palabra `dashos-primero` al final (que también vale).
- **`Exchange`**: lo que dice en el Shell, en inglés con catálogo. Su ventana sigue en castellano, sin catálogo aún.
- **`FKey`** entra (`--list`), aunque las commodities son de AmigaOS: su uso desde el Shell es de DashOS.
- **El cursor en `Setting`** escribe lo mismo que Ajustes: `amiga` y `normal` quitan su línea; un tema instalado es un
  cajón de `Home:Icons` o `SYS:Icons` con `cursors` dentro, y pone `cursor = installed` y `cursor-theme = <tema>`.
  Leerlo dice el nombre del tema.

### Queda

- La ventana de `Exchange`, en castellano sin catálogo.
- Los nombres de los ficheros del registro (`seguridad`, `programas`...) y las palabras del servicio del instalador
  siguen en castellano por dentro; la orden los traduce donde hace falta.
