# Bitácora: Paq, el gestor de paquetes (paq)

Rama `paq`, sacada de `revision` (66e0f990). Diseño: S8 (con lo decidido el 15 y el 16/11), S6 (firmas), S6b (tanda de
administrador, `guardian`), S4b (asignaciones en capas), S5 (instantáneas). Papel: implementa. El código común del
formato es `pkg2`, de Hangar (MPL-2.0), traído con `tools/traer_pkg2.sh` a `third_party/pkg2` (fuera de git, como
Emu68) y sin tocar. No se leyó código ajeno a DashOS ni a Hangar.

## 2026-11-16 y 17

### Las piezas

- **`tools/traer_pkg2.sh`**: copia `servicio/pkg2` (sin `target/`) a `third_party/pkg2` y `servicio/docs/formato` (la
  especificación, los vectores y la referencia en Python) a `third_party/docs/formato`, que es donde las pruebas de pkg2
  buscan sus vectores (`../docs/formato/vectores`). Apunta una huella de lo traído en `third_party/pkg2/HUELLA`. Las
  pruebas propias de pkg2 pasan desde ahí (`cargo test` en `third_party/pkg2`).
- **`paq/`, la biblioteca** (`no_std`, MPL-2.0). Sin disco: huellas (CRC-32, SHA-256), firmas Ed25519 con etiqueta
  (`verify_strict`), gzip y tar estrictos, el índice `PKG-INDEX 2`, la lista de repositorios y las claves, la ficha de
  cada versión (`PKG-DB 2` con `Sum:`), las generaciones y los cambios de un plan en una línea. Con disco (rasgo
  `Disco`): el motor (`motor.rs`). Crates nuevos, todos `no_std`: `ed25519-dalek` y `curve25519-dalek` (BSD-3-Clause,
  sin las tablas precalculadas), `sha2` (MIT/Apache-2.0), `miniz_oxide` (MIT/Zlib/Apache-2.0, solo descomprimir).
- **La orden `Paq`** (`ordenes/src/paq.rs`, programa suelto `SYS:C/Paq`, no dentro de `C/Ordenes`):
  `Instalar`, `Quitar`, `Buscar`, `Info`, `Actualizar`, `Generaciones`, `Volver [n]`, `Limpiar [TODO]`, `Repos`,
  `Claves`; con `HOME`, en `Home:Paquetes`. Alias en inglés: `install`/`in`, `remove`/`rm`, `search`/`se`, `info`,
  `upgrade`/`up`, `generations`/`gen`, `rollback`/`back`, `clean`, `repos`, `keys`.
- **El servicio `paq`** (`ordenes/src/bin/paq.rs`, lo lanza `inicio`): el único que escribe en `Paquetes:` (usuario
  2, dueño de `Paquetes`; raíz 0 `Paquetes` para escribir, raíz 1 el disco para leer). Su canal solo lo tiene
  `sesiones` (una copia sin marca que le da `inicio`), y solo atiende mensajes sin marca.
- **`sesiones`** (cambios pequeños, lo demás en `usuario/src/sesiones_paq.rs`): las acciones de Paq de una tanda
  (`instalar`, `actualizar`, `volver`, `quitar`, `limpiar`, en `usuario/src/tanda.rs`) van juntas al servicio `paq` y
  se espera su respuesta en el hueco del comprobador; y las asignaciones de los paquetes de todos
  (`Paquetes:Paq/Asignaciones`) van en la tabla de nombres de cada proceso.
- `Paquetes=SYS:Paquetes` en las asignaciones de la sesión (`asignaciones::DE_SESION`).

### Cómo es

**Dónde vive cada cosa** (los dos niveles, igual): `<raíz>/<Cajón>` es lo que se ve (`Paquetes:Saludo`); en
`<raíz>/Paq/` va lo de Paq, sin icono (ordenado, no escondido): `Almacen/<nombre>/<hueco>.pkg` (la ficha), `.readme`
(el manifiesto tal cual) y `<hueco>/` (el cajón cuando no está en uso), `Generaciones/<n>`, `Asignaciones`, `Series` y
`Cerrojo`. `<raíz>` es `Paquetes:` (lo de todos) o `Home:Paquetes` (lo de cada uno). La lista de repositorios y las
claves, en `SYS:Estado/Paq/Repositorios` y `SYS:Estado/Paq/Claves/<nombre>` (S8: `Estado:`, que aún no es volumen).

**La generación manda.** Cada generación es un fichero de texto que se escribe entero de una vez (`GUARDAR` del
servicio de archivos: crear y escribir en una transacción) y no se cambia nunca. Manda la de número más alto que cuadra
con su `Sum:`; una dañada no cuenta (se usa la de antes y se avisa). Volver es escribir otra nueva igual a una de antes
("Volver a la generación 1"), así que la lista solo crece hasta que se limpia.

**El cambio de vista.** El sistema de archivos no tiene enlaces ni vistas por proceso de un cajón suelto, y una tabla
de nombres con una línea por paquete no cabe (1 KB, 6 capas). Así que cada versión tiene un solo cajón, que está o en el
almacén o a la vista, y se pasa de un sitio a otro cambiando de nombre (atómico, sin pisar). Una versión cuyo cajón
falta en el almacén es la que está a la vista: no hace falta otro fichero que lo diga. Tras escribir la generación,
Paq mueve lo que sobra al almacén y pone lo que toca; si se corta a medias, al empezar otra vez (el servicio al
arrancar, la orden antes de cada transacción) se termina, hacia la generación que manda. Lo que se ve es siempre una
generación entera: la de antes (si el corte fue antes de escribir la nueva) o la nueva. Lo que dejó a medias una
transacción (un `.nuevo` a medio desempaquetar, un cajón sin ficha, un manifiesto suelto) se barre. Un programa abierto
sigue con su cajón: se mueve entero, no se pisa.

**Una transacción**: el cerrojo; poner en orden; leer y comprobar los índices; el plan (con `pkg2::resolutor::resolver`
para instalar y actualizar, a mano para quitar con los huérfanos, y la diferencia con la tabla de antes para volver) y
`pkg2::plan::comprobar` siempre (necesita, choques, mismo cajón o asignación, retenidos, bajar de versión, cabe); bajar
cada paquete que falte, comprobar su tamaño y su SHA-256 contra el índice, descomprimir con tope, leer el tar con todas
sus reglas, leer el manifiesto con `pkg2::formato::leer` y mirar que es el del índice, y dejarlo en el almacén; todo eso
sin tocar nada de lo que se ve. Luego la generación, la vista, las asignaciones, la serie vista de cada índice, y la
limpieza sola (las tres últimas y las de 30 días).

**Un plan, una contraseña.** Para lo de todos, la orden hace el plan (solo lee) y lo pide como tanda: una acción por
cambio, con las palabras de `paq/src/cambio.rs` (`instalar saludo 1.0-1 prueba explicit`...). `guardian` enseña la
lista entera ("Instalar para todos saludo 1.0 (de prueba)", "... letras 1.0 (de prueba; lo necesita otro)") y pide la
contraseña una vez; `sesiones` pasa al servicio las líneas confirmadas y el servicio hace solo esas: si lo instalado
cambió entre medias, no hace nada ("pídelo otra vez"). El servicio lo vuelve a comprobar todo (firmas, huellas, plan):
lo que diga la orden no le vale de nada a la seguridad. Lo de cada usuario (`HOME`) lo hace la orden misma, con sus
permisos, sin administrador.

**El contenedor** de un paquete de DashOS (el formato lo deja a DashOS): `tar` ustar con gzip, en un fichero `.paq`
(S54). Se admiten solo
ficheros y cajones; un enlace, un aparato o una cabecera extendida tiran el paquete, como una ruta con `:`, `..`, `.`,
partes vacías, barra delante o al revés, bytes de control, o dos rutas que solo cambian en mayúsculas. Todo va dentro
de su cajón (`Install: drawer X`), salvo el manifiesto en la raíz. Las asignaciones (`Assigns`) solo a su cajón y con
un nombre que no sea del sistema (`LIBS:`, `C:`, `SYS:`...). `Startup` solo `Run <su programa>` con `autostart` (se
apunta; aún no se lanza).

### Para la sesión de Hangar (pkg2 no se ha tocado)

1. **Falta leer el índice.** El encargo dice que pkg2 trae "índice" y "firmas", y no los trae. Paq los lee con su
   código (`paq/src/indice.rs`, con `leer_lista`, `numero`, `version_valida` y `nombre_valido` de pkg2). Propuesta:
   `pkg2::indice::leer(texto) -> Result<Indice, String>` con la cabecera (`Repository`, `Architecture`, `Serial`,
   `Expires`) y una `Entrada` que sea la de `resolutor::Entrada` más `Url`, `Size`, `Sha256`, `Installed-Size`,
   `Install`, `Short`, `Permissions`, `Assigns`, `Declared` y `Security`; una entrada con algo que no se entiende, fuera
   y contada (no tira el índice). Con sus vectores (`vectores/indices/`).
2. **Falta comprobar firmas.** Con Ed25519 dentro, pkg2 dejaría de ser "sin dependencias". Propuesta sin dependencias:
   `pkg2::firma::comprobar(etiqueta, datos, sig_texto, claves, verificar)`, que lee las líneas `ed25519 <id> <firma>`,
   calcula el id (necesita SHA-256: o un `sha256` propio pequeño, o que lo pase quien llama), arma `etiqueta + 0 +
   datos` y llama a `verificar(pública, mensaje, firma) -> bool`, que pone quien la usa (`ed25519-dalek` en el servicio
   y en Paq). Paq lo hace hoy en `paq/src/firma.rs` (con `verify_strict`); sus casos de prueba sirven de vectores.
3. **El resolutor no quita.** No hay `Orden::Quitar` ni los huérfanos de la sección 3 ("Orphans"). Paq lo hace en
   `motor::plan_quitar` (quita lo pedido y las dependencias que ya no alcanza nada pedido por `Requires` o `Recommends`)
   y lo comprueba con `plan::comprobar`. Propuesta: `Orden::Quitar(Vec<String>)` que dé `- x` también para los
   huérfanos, con vectores.
4. **Las líneas del plan no se pueden leer de vuelta sin ambigüedad.** `+ x 1.0-2 repo #Id (motivo)` lleva el Id, pero
   `^ x 1.0 -> 1.0-2 repo` no, y `1.0-2` puede ser la versión `1.0` con release 2 o la versión `1.0-2`. Paq busca la
   entrada que, escrita igual, da ese texto. Propuesta: el `#Id` también en las `^`, o que `resolver` devuelva pasos con
   el índice de la entrada (`Vec<Paso { que, entrada: usize, motivo }>`) además del texto de los vectores.
5. **`tests/formato.rs` no está.** `formato.rs` dice que lo comprueban los vectores de `docs/formato/vectores` en
   `tests/formato.rs`, pero en `pkg2/tests/` solo están `azar.rs`, `comprobador.rs` y `resolutor.rs`: los vectores de
   versiones, requisitos y manifiestos no se pasan en Rust (solo en la referencia de Python o en el servicio).
6. **Las rutas de `Assigns`.** La especificación dice "relativas a donde se instaló" y el ejemplo es
   `MONITOR: Monitor` con `Install: drawer Monitor`: Paq lo lee como `Run` (desde el destino, así que empiezan por el
   cajón) y rechaza una que no lleve a su cajón. Conviene decirlo así en la sección 2 (o al revés, y Paq lo cambia).
7. **El contenedor de DashOS**: Paq usa `tar` ustar con gzip (la especificación lo deja a DashOS). Cuando Hangar
   publique `aarch64-dashos`, su `repositorio.py` y el servicio tienen que hacerlos así (o decidir otro y avisar).
   Decisión del usuario (2026-12-09, S54): el fichero se llama `nombre-versión-release.paq` (no `.tar.gz`); por
   dentro, el mismo `tar.gz`. Paq no mira la extensión (va por la `Url` del índice), pero el repositorio la pone así.
8. **La base local de Paq** (`PKG-DB 2`) lleva las rutas de `F` desde la raíz del nivel (`Saludo/LEEME`, no
   `Paquetes:Saludo/LEEME`: el cajón cambia de sitio), y dos campos de más, `Drawer:` y `Manifest:` (la suma del
   manifiesto que va al lado). El motivo y `Hold` van en la generación, no en la ficha. La sección 6 dice "dónde, lo
   decide cada gestor": quizá también decir que los campos de más se ignoran.

### Pendiente del usuario

- **El contenedor**: `tar` ustar con gzip, con el manifiesto en la raíz y todo lo demás en su cajón. Extensión `.paq`
  (decidido el 2026-12-09, S54; antes `.tar.gz`).
- **Dónde va lo de Paq**: `<raíz>/Paq/` (sin icono), con `Almacen`, `Generaciones`, `Asignaciones`, `Series` y
  `Cerrojo`; ningún paquete puede tener un cajón `Paq`. La lista y las claves en `SYS:Estado/Paq/` (texto; formato
  arriba, el de la sección 5 del formato sin las claves dentro: cada clave en su fichero, para un repositorio).
- **Volver crea una generación nueva** (copia de la que se pide), en lugar de mover un puntero: la lista crece y lo que
  se ve es siempre "la más alta". `Volver` sin número, a la de antes de la que está en uso.
- **Limpiar a mano** (`Paq Limpiar`) guarda la de ahora y la de antes (para poder deshacer la última); `Paq Limpiar
  TODO`, solo la de ahora. La sola (tras cada transacción), las tres últimas y las de 30 días, como dice S8.
- **Lo de cada uno no se confirma**: `Paq Instalar x HOME` enseña el plan y lo hace, sin preguntar (como
  `pacman --noconfirm`). El formato dice "se enseña y se confirma"; para lo de todos la confirmación es la de `guardian`.
- **`HOME`** como interruptor de la orden (lo de cada uno); sin él, lo de todos.
- **Los nombres de la orden**: `Instalar`, `Quitar`, `Buscar`, `Info`, `Actualizar`, `Generaciones`, `Volver`,
  `Limpiar`, `Repos`, `Claves`, y los alias en inglés (arriba). Las frases de `guardian`: "Instalar para todos saludo
  1.0 (de prueba)", "Actualizar para todos saludo de 1.0 a 1.1 (de prueba)", "Volver para todos saludo de 1.1 a 1.0",
  "Quitar para todos saludo 1.0", "Borrar las versiones viejas de los paquetes de todos (menos la de ahora y la de
  antes)".
- **Sin instantánea por transacción.** El encargo pedía instantánea si existe la orden (existe: `TOMAR`). No se toma:
  S8 (15/11) cambió "una instantánea nueva de `Paquetes:` por transacción" por el cambio de tabla, y hoy `Paquetes:`
  no es un volumen: la instantánea sería del disco entero (con los datos de todos, que no deben volver atrás) y
  sujetaría sus bloques. Cuando `Paquetes:` sea un volumen, una antes de cada transacción es un seguro barato contra un
  almacén estropeado.
- **Un cerrojo de `Home:` viejo**: si un `Paq` muere a medias, el siguiente lo da por viejo si es de otro arranque o de
  hace más de 10 minutos, y sigue (lo pone en orden antes). En `Paquetes:` no hace falta: lo quita el servicio al
  arrancar (es el único que escribe ahí), y dos tandas a la vez no llegan (la segunda da "ocupado").
- **Un repositorio cuyo índice no vale no tira los demás**: se dice ("el repositorio firmamal no se usa: ...") y se
  sigue con los otros.

### Lo que queda

- **Las capas de paquetes en `C:`, `LIBS:`, `FONTS:`...** (S4b, `Paquetes:*/C`): no están. Una tabla de nombres con
  una capa por paquete no cabe (6 capas, 1 KB) ni escala; es lo que S8 deja "por diseñar al hacerlo" (cómo se resuelven
  con la tabla sin coste al abrir programas). Hoy un paquete se usa por su cajón (`Paquetes:Saludo/...`) o por sus
  asignaciones declaradas.
- Lo que una persona instala para ella con la sesión abierta no cambia sus asignaciones hasta que entra otra vez
  (`sesiones` las lee al entrar; las de todos, tras cada tanda).
- Un programa que ya está abierto (el Shell, por ejemplo) no ve las asignaciones nuevas hasta que se abre otra vez:
  su tabla es la de cuando nació (como dice S8 de las versiones). Lo lanzado desde él las hereda de él.
- Los repositorios por `https://` (no hay TLS), las respuestas firmadas, los deltas, el fichero `keys` con las claves
  raíz (S8, 15/11): Paq lee repositorios en un disco o por `http://` (2026-12-10), con las claves de índice en
  `Estado:`. Con `--home`, el índice se baja dos veces (el plan y la transacción). El permiso de red es de "Shell"
  entero, no de Paq.
- Añadir y quitar repositorios y claves (acción de administrador): `Paq Repos` y `Paq Claves` solo enseñan.
- Paquetes sueltos (un `.tar.gz` de un USB, con `PKG-FILE-2` o sin firma, el "suelto" de S6b), `Install: system` y
  `installer` (programas Amiga), variantes (`Variant:`), `Config:` (`.new`), `Hold` desde la orden, `nombre@repo`
  probado, `Recommends` que se pueden desmarcar, avisar de lo de seguridad, la comprobación diaria y bajar en segundo
  plano, "no se puede volver atrás desde esta versión", el espacio y la limpieza al llenarse el disco.
- La máquina de `aarch64-dashos` (`hypervisor`, la memoria): Paq aún no la sabe (`Maquina::default()`); un paquete que
  pide alguna de las dos no se instala.
- Los permisos que declara un paquete (`Permissions`) se enseñan en `Paq Info`, pero `sesiones` aún no los usa (S6b:
  se niega lo no declarado): sigue con su tabla `PERMISOS` y lo concedido.
- `Startup: Run <programa>` con `autostart` se acepta y se guarda; aún no se lanza al entrar.
- La generación no apunta la versión de `SYS:` con que se hizo (S8): aún no hay versión de `SYS:` que leer.

### Pruebas

- PC: `cargo test` en `paq/` (27): huellas, firmas (buena, datos cambiados, otra etiqueta, otra clave, un bit), gzip
  (bombas, cortado en cada byte, un byte cambiado, algo detrás, basura), tar (rutas que se salen, cada tipo de enlace y
  de cabecera rara, repetidas sin mayúsculas, grande, cortado, basura), el índice, las fichas, las generaciones, los
  cambios; y el motor con un disco en memoria: instalar con dependencia, actualizar, volver, quitar con huérfanos,
  limpiar; índice con firma de otra clave, índice cambiado tras firmar, índice más viejo que el último visto; paquete
  cambiado tras firmar (nada a la vista ni generación nueva); `..`, `/`, volumen, escribir en el cajón de otro, enlace
  simbólico, asignación del sistema (`LIBS:`) o a otro cajón; ciclo (se instalan los dos), dependencia imposible,
  choque, quitar lo que otro necesita; dos Paq a la vez (cerrojo); **un corte de luz en cada escritura** de una
  actualización: tras poner en orden se ve la generación de antes entera o la nueva entera, y no queda basura; una tabla
  dañada (se usa la anterior, se avisa, la siguiente no la pisa); un cajón ajeno en el sitio (no se pisa). Y el
  repositorio de verdad (`tools/repo_paq.py`, con el `tarfile` de Python y `cryptography`) leído con lo de aquí.
- PC: `usuario/src/tanda.rs` (21, con las acciones de Paq y sus frases) y `usuario/src/asignaciones.rs` (12).
  `third_party/pkg2`: sus pruebas pasan.
- QEMU (`make arranque-virt`, el guion del Shell, `S:Prueba-Shell`, como Ana): `Paq Repos`, `Claves`, `Buscar`;
  `Instalar saludo` (tanda de 2 en `guardian`, con letras), `Execute Paquetes:Saludo/Saludo` ("Saludo 1.0"), `Info`;
  copiar el índice de la serie 2 y `Actualizar` ("Saludo 1.1"); `Volver` ("Saludo 1.0", del almacén); `Quitar saludo`
  (se lleva letras; el cajón ya no está); `Generaciones`, `Limpiar` (otra tanda), `Generaciones`. Lo de cada uno, con
  alias: `install saludo HOME`, `in circulo-a HOME` (el ciclo), `gen HOME`, `rm saludo circulo-a HOME`. Lo hostil:
  `fuera`, `absoluto`, `enlace`, `vecino`, `cambiado`, `imposible`, `ajeno` (repositorio mal firmado), `noexiste`; el
  Shell escribiendo en `Paquetes:` o borrando una generación (protegido); la tanda de `letras` con una contraseña mala
  (nada). Al arrancar, el servicio quita el cerrojo viejo y barre el cajón a medias que trae el disco. Tras la prueba,
  `disco_archivos.py --comprobar` mira `Paquetes/` entero (lo que queda tras limpiar, nada a medias, nada del intruso)
  y que el índice del repositorio es el de la serie 2.
- Cambios en lo compartido, por esto: `kernel/pruebas/arranque_virt.txt` (la raíz del disco tiene 22 entradas, con
  `Paquetes/`, y las líneas de Paq), `tools/prueba_uefi.sh` (a la tanda de "Instalar para todos letras" le teclea una
  contraseña mala) y `tools/disco_archivos.py`.

### Resultados

- `cargo test` (paq), `tanda.rs`, `asignaciones.rs`: bien.
- `make prueba`, `make arranque-virt-2`, `make arranque-virt-linux`, `make arranque-virt-shell`: bien a la primera.
- `make arranque-virt`: tres vueltas, ninguna entera, por el fallo conocido de las teclas y clics perdidos con carga
  (no es de esta rama; lo lleva `firefox-firme`). La 1.ª llegó al final del guion del Shell (todo Paq salió bien) y se
  paró en la línea de la raíz de `ficheros`, que había que poner con 22 entradas (arreglado). La 2.ª se paró antes, en
  "[dash-ventana] pulsado". La 3.ª, en "[ajustes] el desplegable dice: Destello", ya pasado todo el guion del Shell:
  las 55 líneas de Paq salen y en orden (comprobado aparte sobre su salida), y `--comprobar` no encuentra nada en
  `Paquetes/` ni en el repositorio (lo que sí señala es de lo que no llegó a pasar tras el fallo: `C/informe.txt`,
  `C/Prefs/panel`, la fecha de `hola.txt`).

### Lo medido

- `SYS:C/Paq` mide 404 KB (las firmas, gzip, tar y pkg2; `opt-level = "z"`); el servicio `paq`, 328 KB, en la imagen
  (comprimido con LZ4 como los demás). El disco de pruebas pasa a tener 1.656 KB libres al arrancar (unos 410 KB menos:
  `C/Paq` y el repositorio, 7 KB). A15 sigue bien.
- El tiempo de una transacción no se midió (en QEMU, cada tanda se ve acabar en menos de un segundo tras la contraseña,
  a ojo por el orden de las líneas, no medido).

### Lo que no se comprobó

- La ventana de `guardian` con las tandas de Paq en pantalla (solo su línea en la consola); con teclado de verdad.
- Que un programa nuevo vea `SALUDO:` (la asignación del paquete): `sesiones` la carga ("1 (y 0 que no valen)"), pero
  ningún proceso nacido después la usa en la prueba.
- Un corte de luz de verdad en QEMU a media transacción: solo el disco que trae los restos de uno (y en el PC, cortes
  en cada escritura).
- Dos `Paq` a la vez en QEMU (solo en el PC).
- Paquetes grandes (de MB), el tiempo y la memoria de descomprimirlos (el paquete entero se lee a memoria).
- En la Pi.

### 2026-12-09: las asignaciones de lo de cada uno (S49, paso 2)

`sesiones` lee al entrar una persona su `Home:Paquetes/Paq/Asignaciones` (`cargar_paquetes_de`), con un cliente que lee
como ella (`sd::leer_de_persona`, sin `HUECO_SUYO`: el cajón es suyo, no de `sesiones`), y las pone encima de las de todos
en lo que arranca suyo sin heredar (`sp::poner_de`). Valen las que llevan a su `Home:Paquetes/<algo>`, sin `..`, sin
tapar un volumen, `PROGDIR` ni algo de la sesión (`sp::linea_valida_home`). Se quitan al salir. Lo encerrado (`ABRIR`) no
las recibe, como no recibe la capa de la persona (S6b, regla 6). Prueba: en `arranque-virt`, el `Home` de Ana trae un
fichero con una buena y dos malas; `sesiones` dice "1 (y 2 que no valen)" y el Shell de Ana ve `MiPaq:`.

### 2026-12-09: `Paq Lista` y lo de Linux (S48, paso 3)

`Paq Lista` (alias `list`, `ls`): lo pedido (sin lo traído por otro, como `pacman -Qe`) de la generación en uso de
`Paquetes:` y de `Home:Paquetes`, y los paquetes de Arch de la caja Linux, que pide a `sesiones` con `PAQUETES_LINUX`
(la caja contesta con lo que le mandó el agente o, con Linux apagado, con lo que guardó). Sin caja, lo dice. Probado en
`arranque-virt` (sin caja) y en la máquina de x86: `pacman -Sy cowsay` en foot y `Paq Lista` lo enseña.

### 2026-12-09: instalar y quitar en la caja Linux (S48, paso 5)

`Paq Instalar <nombres> LINUX` y `Paq Quitar <nombres> LINUX`: el plan, la tanda con la contraseña de un administrador
(`tanda.rs`: `linux-instalar`, `linux-quitar`, argumento `PaqueteLinux`, `palabra_de_pacman`), y `sesiones` la pasa a
la caja (`PACMAN_LINUX`, sin respuesta; sin caja, la tanda no se pregunta). El agente lo hace con `pacman` sin pararse
(si no hay base de paquetes, antes `pacman -Sy`); lo que dice va al registro de la caja. `Paq` mira la lista del gancho
cada 2 s, hasta 5 minutos, y dice la versión instalada. Probado en la máquina de x86: `Paq Instalar sl LINUX`, la
ventana de `guardian`, y "Hecho: sl 5.05-6 en la caja Linux". En `arranque-virt`, un nombre que no vale no pide nada.

### 2026-12-09: Paq, en inglés

Las palabras de `Paq` pasan al inglés, como las demás órdenes del Shell (lo pidió el usuario): `Install`, `Remove`,
`Search`, `Info`, `List`, `Upgrade`, `Generations`, `Rollback`, `Clean`, `Repos` y `Keys`, con sus atajos (`in`, `rm`,
`se`, `up`, `gen`, `back`, `ls`); la plantilla, `ACTION/A,NAMES/M,HOME/S,ALL/S,LINUX/S` (`ALL` era `TODO`). Las palabras
en español ya no valen. Lo que dice sigue en español.

### 2026-12-09: opciones al estilo GNU, como apt (S54, pasos 1 y 2)

Lo pidió el usuario: Paq con "el formato de parámetros como se hace en Linux". Diseño y lo elegido al implementar, en
`docs/diseño/S54-opciones-gnu.md`. Rama `paq-gnu`.

- `paq install x`, `paq remove --home x`, `paq install --linux sl`, `paq clean -a`, `paq rollback 3`... con las
  subórdenes de siempre y sus atajos; las opciones, en cualquier sitio de la línea. La plantilla de `ReadArgs` ya no vale: en
  `Paq Install x HOME`, `HOME` es otro nombre de paquete (y no lo hay), no "para ti".
- Nuevas: `paq update` (lee los índices y dice cuántos se pueden actualizar), `-n`/`--dry-run` (el plan, sin hacer
  nada), `-q`/`--quiet` (sin el plan), `-y`/`--yes` (se acepta; Paq no pregunta), `paq help`, `-h`/`--help` y
  `--version`.
- El analizador es común (`ordenes/src/opciones.rs`): lo usarán las demás órdenes propias (paso 3 de S54).
- Los paquetes, `.paq` (arriba, punto 7): `tools/repo_paq.py` y las pruebas del motor y del índice.
- `C:Paq` mide lo mismo que antes (422.312 bytes con `cargo build --release` en esta carpeta; el código nuevo cabe en
  las mismas páginas).
- Pruebas: las del analizador en el PC (13); `cargo test` en `paq/` (41, con el repositorio de Python); en
  `arranque-virt`, el guion del Shell con la forma nueva, más `paq --help`, `paq --bogus` (el error y la pista),
  `paq update` antes y después de la serie 2 ("Con versión nueva para todos: 1") y `paq install --dry-run`.
- Resultados: `make prueba`, bien; `make arranque-virt`, entera y bien a la primera (con `--comprobar`); `make
  arranque-x86`, la 1.ª se paró en "[ventana] tecla 30 recibida" (una tecla perdida, ya pasado todo Paq), la 2.ª
  entera y bien.

### 2026-12-10: Paq por la red, desde Hangar (rama `paq-red`)

Lo pidió el usuario: que Paq instale desde Hangar, el repositorio de paquetes del proyecto.

- **La arquitectura, la de la máquina.** `paq::ARQUITECTURA` es `x86_64-dashos` en x86 y `aarch64-dashos` en ARM (y en
  las pruebas del PC, que traen repositorios de ARM). `tools/repo_paq.py` hace el repositorio de pruebas de la
  arquitectura de la imagen (`DASHOS_ARQ`), y el guion del Shell copia la serie 2 a su cajón.
- **Repositorios `Url: http://...`.** Se bajan `<url>/<arquitectura>/index.gz` y su `.sig`, y la firma se comprueba con
  las claves de `SYS:State/Paq/Claves/`, como en un disco. Cada paquete, de sus `Url:` del índice: relativas, o `http://`
  enteras de cualquier servidor (un espejo); vale lo que dé el `Size` y el `Sha256` del índice. Un repositorio de disco
  también puede traer copias `http://`. `https://` se rechaza en llano (sin TLS aún: la integridad la dan la firma y las
  sumas, así que basta http).
- **El cliente HTTP** (`paq/src/http.rs`, sin `std`): HTTP/1.1 `GET` con `Connection: close` y sin compresión;
  `Content-Length`, por trozos o hasta el cierre; hasta 5 redirecciones a `http://`; nunca guarda más del tope (un
  `Content-Length` mayor ni se baja). Va sobre el rasgo `Transporte`; el disco gana `bajar` (sin red, "no tiene red").
- **La red de DashOS** (`ordenes/src/paq_red.rs`): el nombre por el resolvedor del servicio de red (había DNS: no hizo
  falta uno propio), la conexión con `red_cliente::Conexion`, plazos (nombre 10 s, conectar 15 s, 30 s sin moverse
  nada, 15 minutos una bajada) y los errores en llano ("el nombre ... no existe", "el servidor de nombres no contesta",
  "no contesta o no deja conectar", "el servidor contestó 404 (no está)", "la respuesta llegó cortada", "pasa del tope
  de N bytes", "... tardó demasiado en contestar").
- **El permiso.** El servicio `paq` nace con la llave de "red" (va en `PROGRAMAS` tras `red`, que sirve el canal, y
  busca sus llaves por su nombre). La orden la pide a `sesiones` solo cuando hay un repositorio `http://`: la primera
  vez se pregunta si "Shell" puede usar la red (lo que se lanza desde el Shell lleva su ficha).
- **De serie, Hangar.** El disco de usar trae el repositorio `main` (`http://hangar.freemem.space/repo/main`, prioridad
  50) y sus claves públicas de índice y de respuestas, en vez del de pruebas (ya no va `Work/Repos` en él). Ninguna
  clave privada.
- **Un arreglo de paso.** El disco de usar llevaba `Prefs/Network` de la prueba (registro por syslog y hora a
  10.0.2.53, y su `hosts`). En la red de usuario de QEMU nadie contesta en 10.0.2.53, y la pila preguntaba su ARP cada
  segundo sin preguntar nunca por los demás (ni el DNS 10.0.2.3 ni la puerta 10.0.2.2): ninguna conexión salía. Visto
  con `RED_VOLCADO=f.pcap` (nuevo en `tools/qemu_x86_a_mano.sh`). Sin esos ficheros, la hora es la de serie y el
  registro no sale. Y otro: el servicio `paq` tenía el cupo de serie de `inicio` (16 MB) y un paquete de verdad no
  cabía (titanforce: 2,9 MB y 8,6 descomprimido; el gzip crecía doblando hasta 17 MB): ahora 96 MB (un tope, no una
  reserva), y `gz::descomprimir` toma la medida de la cola del gzip, sin doblar. **De fondo queda** (servicio de red, no de esta rama): una dirección de la red local que no contesta
  deja sin ARP a las demás.

Pruebas:

- `cargo test` en `paq/` (47): las del cliente con un servidor de mentira (200 con largo, por trozos y hasta el cierre,
  vacío, 404, 500, que no conecta, cortada en la cabecera, en el cuerpo y en un trozo, callada, enorme con los tres
  modos, lo que no es HTTP, dos `Content-Length`, comprimida, otra `Transfer-Encoding`, cabecera enorme, redirecciones
  buenas, a https, sin `Location` y en bucle; siempre cierra); las del motor con un repositorio por http (instalar,
  índice por trozos, sin índice, sin firma, firmado con otra clave, cambiado, enorme, sin red, https, ftp, servidor que
  no contesta, paquete cortado, más largo o cambiado, y un espejo http detrás de una copia que da 404). Y una a mano
  con la red del PC (`PAQ_HTTP=url cargo test -- --ignored red_del_pc`): el índice y las claves de Hangar, y titanforce
  de un `http.server`, con su SHA-256.
- QEMU, `make -C kernel prueba-paq-red-x86` (nueva): la imagen de usar de x86 con la red de usuario de QEMU (llega a
  Internet). Entra Ana y, en un Shell con `LOG`: `paq update` lee el índice de Hangar y el de un repositorio `local`
  servido desde el PC (`repo_paq.py servir` con la clave de pruebas y el titanforce de x86, y `python3 -m http.server`);
  `paq install --home titanforce` (lo baja la orden), `paq info`, y `paq install titanforce` para todos (lo baja el
  servicio `paq`, tras la contraseña de Ana). El disco de esa prueba lleva 48 MB más: titanforce ocupa 8 instalado y el
  de usar de serie no tiene sitio. Resultado: las dos instalaciones hechas, generación 1 en `Home:Packages` y en
  `Packages:`, y `Packages:TitanKaizark/TitanForce` de 5.089.704 bytes (la 5.ª vuelta, entera y bien; las de antes
  sacaron los dos arreglos de arriba).
- `make arranque-x86`, entera y bien a la primera (el guion del Shell con el repositorio de pruebas de `x86_64-dashos`);
  `make arranque-virt`, la 1.ª bien salvo el sonido (huecos de tiempo, con la máquina cargada), la 2.ª entera y bien.

### 2026-12-11: actualizar el sistema entero, como Silverblue (rama `paq-sistema`, lo pidió el usuario)

Parte 1 de 3 del cierre de Paq. `paq upgrade` pone al día lo de todos, lo de quien lo pide y la imagen de `SYS:`; la
imagen se prepara ahora y entra al reiniciar, y si ese arranque no llega a estar sano se vuelve a la de antes. Cómo es,
en `docs/referencia/servicios.md` ("La imagen de `SYS:`").

- **a. Los dos niveles.** Sin `--home`, `paq upgrade` hace una tanda con lo de todos (y la imagen, si hay) y luego lo
  de quien lo pide, sin contraseña. `paq update` da la misma pista para los dos (`paq upgrade`). Si no hay nada
  instalado ni de dónde bajar imágenes, lo dice.
- **b. La imagen firmada.** `paq/src/sistema.rs`: el manifiesto (`DASHOS-SYSTEM 1`), su firma (Ed25519, etiqueta
  propia) con las claves de `SYS:System/Keys` (no las de Paq: `paq keys` no las toca y llegan con la imagen), y
  preparar: el servicio `paq` copia de `SYS:` lo que ya está igual y baja lo demás (`objects/<sha256>.gz`), con su suma
  comprobada, en `State/System/Next.part`, que al acabar pasa a `Next`. `tools/imagen_sys.py` la publica y la firma
  (clave de pruebas, semilla a la vista; la de verdad, con `--clave`).
- **c. Al arrancar.** `usuario/src/archivos_sistema.rs`, en el servicio de archivos antes de atender a nadie, en una
  transacción: lo de la imagen de ahora a `State/System/Previous`, lo de `Next` a la raíz, y `Trial`. Sano es que entre
  alguien (S14: "escritorio y servicios básicos en marcha"): `sesiones` manda la orden 43 al entrar la primera persona.
  Si se arranca con `Trial`, se vuelve a `Previous`; lo que se tira va a `Discard` y se borra poco a poco.

Pruebas:

- `cargo test` en `paq/` (50, 1 a mano) y en `archivos/herramientas/` (16; nueva: aplicar, sano, volver atrás, una
  preparada sin manifiesto o que tapa `State`, tirar y volver cuando se pide, sobre DashFS en memoria). Lo que hace
  `imagen_sys.py` lo lee y comprueba `paq::sistema` (a mano, en el PC).
- QEMU, `make -C kernel prueba-sistema-x86` (nueva): la imagen de usar de x86 con KVM, el mismo disco en cinco
  arranques y un `http.server` del PC con la imagen 2 y luego la 3. Entera y bien a la primera: la 2 preparada (33
  ficheros copiados de `SYS:`, 1 bajado, 63 ms), aplicada y sana al entrar Ana (`Type SYS:System/Notes` la enseña); la 3
  preparada, aplicada, y QEMU apagado en la pantalla de entrada; al arrancar otra vez, de vuelta a la 2, y `paq update`
  lo dice y vuelve a ofrecer la 3.
- `make arranque-virt` (con el guion del Shell: saludo también en `Home:Packages`, y `paq upgrade` pone al día los dos):
  todos los esperados bien; la comprobación del disco de después falló por el cajón nuevo `State/System`, que no estaba
  en su lista: añadido, y repetidas a mano sobre ese mismo disco esa comprobación y las de después (syslog, captura,
  sonido, ventanas), bien. `make arranque-x86`, entera y bien a la primera.

Lo que queda y las preguntas, para decidir:

- El kernel y la imagen de arranque no van en la imagen: falta su A/B (tryboot en la Pi, BootNext en UEFI) y el
  vigilante que reinicia solo si el arranque se cuelga. Hoy, si se cuelga, hay que reiniciar a mano.
- ¿Sano es "entra alguien" o "sale la pantalla de entrada"? Con lo primero, apagar en la pantalla de entrada tras una
  actualización la deshace (se vuelve a ofrecer con `paq upgrade`).
- ¿De dónde baja las imágenes DashOS? El disco de usar no trae `SYS:State/Paq/System`, así que hoy no mira imágenes.
- `Prefs` queda fuera de la imagen (mezcla lo de fábrica y lo de la máquina): sus cambios de fábrica no llegan así.
- El aviso en pantalla tras volver atrás (S14) no está: solo lo dicen la serie y `paq update`/`paq upgrade`. Tampoco
  hay orden para volver a mano (`State/System/Rollback` funciona, pero nadie lo escribe) ni `paq` dice cuál hay en
  `Previous`.
- Al arrancar no se vuelve a comprobar la firma de la imagen: solo al prepararla. Los ficheros preparados quedan del
  usuario del servicio `paq` (2).
- `paq upgrade` no pone al día la caja Linux (S48, paso 6: `pacman -Syu` con instantánea).
