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
