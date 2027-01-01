# S61. Todo al día: el sistema y los programas, desde Hangar

Lo pidió el usuario el 2027-01-01: "necesitamos un sistema de actualizaciones por paquetes. Tenemos Hangar para ello,
pero el Hangar de DashOS además sería para el sistema operativo", con "distintas fuentes de paquetes": las de DashOS,
Aminet para el Amiga, "una especie de wrapper de Pacman para la caja Linux", y OS4Depot y MorphOS-Storage. "Hay que
planificarlo bien."

Es un plan: nada de aquí está programado salvo lo que se marca como hecho. Se apoya en S8 (paquetes), S14 (arranque),
S48 (Paq, la única puerta) y S49 (lo de cada persona), y no cambia lo decidido en ellos.

## En media página

**La persona ve una sola cosa**: Hangar, con una lista de lo que hay que poner al día y un botón. Debajo hay un solo
motor, `Paq`, y cada fuente tiene su manera de instalar. `Paq` no reescribe ningún gestor: en la caja Linux manda `pacman`.

**Gran parte ya está hecha.** `Paq` instala, quita y actualiza en DashOS, en la caja Linux de PC y, en pequeño, en la
caja Amiga. Cambia la imagen del sistema al reiniciar y vuelve a la de antes si no arranca bien. Lo que falta:

1. **No hay de dónde bajar el sistema.** El servidor no publica ninguna imagen de DashOS, y el disco no sabe dónde buscarla.
2. **El kernel queda fuera.** La imagen del sistema se actualiza y se deshace; el kernel y el arranque, todavía no.
3. **El repositorio de programas de DashOS está vacío**: existe y va firmado, sin un solo programa.
4. **Lo de Aminet no entra**, porque `Paq` no abre `.lha` ni ejecuta los guiones de instalación.
5. **Nadie avisa.** Hay que ir a mirar.
6. **OS4 y MorphOS** necesitan antes una caja que ejecute sus programas (S17).

## El sistema, en paquetes

Lo pidió el usuario el 2027-01-01: "uno de los éxitos de Linux es precisamente que era un kernel. Me gustaría separarlo todo en
paquetes para que otros puedan crear sus distros y montarlo como deseen. Hasta podrían tener sus propios gestores de
paquetes. Nosotros Hangar."

### Cómo está hoy

El kernel lleva dentro los servicios, el compositor y el escritorio (`kernel/src/inicio.rs` e `inicio_x86.rs`, con
`include_bytes!`), con la tabla de quién arranca y qué permisos tiene. Cambiar la barra obliga a rehacer el kernel. De los
protocolos entre piezas, solo `compartida` y `sonido` llevan número de versión.

### Cómo queda

| Paquete | Qué trae | Se puede cambiar por otro |
|---|---|---|
| **kernel** | El kernel, uno por máquina (Pi, PC, ARM con UEFI) | No: es lo que hace que sea DashOS |
| **base** | Arranque, sesiones, permisos, ficheros, disco, red, hora | Pieza a pieza, si habla el mismo protocolo |
| **controladores** | Uno por aparato o familia | Sí |
| **posix** | relibc y lo que hace falta para programas de C y Rust | Sí |
| **sonido** | El mezclador | Sí |
| **compositor** | Las ventanas, por Wayland | Sí |
| **kit** | Los controles y los temas | Sí |
| **escritorio** | Barra, dock, centro de control, explorador, ajustes | Sí, entero o por partes |
| **shell** | El Shell y las órdenes | Sí |
| **caja Amiga**, **caja Linux** | Cada caja, con lo suyo | Sí, y se pueden no poner |
| **paq** y **Hangar** | El motor de paquetes y la tienda | Sí: otra distribución puede traer los suyos |
| **letras, iconos, fondos, idiomas** | Lo que se ve | Sí |

**Una receta** es un fichero con la lista de paquetes, sus versiones y qué arranca con qué permisos. Con ella,
`tools/componer.py` hace un disco o un pendrive. La de DashOS es una receta más. Quien quiera la suya copia la nuestra y cambia
lo que quiera.

**Paquetes y vuelta atrás a la vez.** Se baja solo el paquete que cambia, pero no se toca el sistema en marcha: con los paquetes
de la receta nueva se compone un `SYS:` entero al lado, y se cambia de uno a otro al reiniciar, en una sola transacción. Si no
arranca, vuelve el de antes. Así nadie se queda con medio sistema de una versión y medio de otra.

### Lo que hay que prometer a quien haga la suya

1. **Protocolos con versión.** Cada canal dice su versión al abrirse. Si una pieza es demasiado vieja se dice cuál, en vez de
   colgarse. Hasta la 1.0 pueden cambiar; desde la 1.0, una versión vieja se sigue entendiendo un tiempo fijado.
2. **El gestor no es especial.** `Paq` cambia el sistema con un permiso que le da la receta, no por llamarse `Paq`. Otro gestor
   con ese permiso hace lo mismo.
3. **El formato, escrito y abierto**: el del paquete, el de la receta y el del índice, con un programa que los comprueba.
4. **Cada distribución, su clave.** La receta dice de quién se fía. La nuestra no manda en el sistema de otros.
5. **El nombre y los dibujos.** El código es MPL-2.0 y se puede usar. Falta decidir qué puede llamarse DashOS.

### Cómo se sabe que está separado de verdad

La batería compone y arranca dos recetas más, además de la nuestra: una mínima, sin escritorio ni Hangar, que llega al Shell por
la consola; y otra con un escritorio de una sola ventana. Si alguien vuelve a atar dos piezas, una de las dos deja de arrancar.

Todo sigue en un solo repositorio: muchos paquetes, un solo sitio donde trabajar. Partirlo en varios ahora solo daría trabajo.

## Las fuentes

| Fuente | Qué trae | Quién instala | Quién responde de que no venga cambiado | Estado |
|---|---|---|---|---|
| **DashOS, sistema** | La receta y sus paquetes: kernel, base, escritorio... | `Paq`, al reiniciar | Firma de DashOS, con su propia clave | El mecanismo, hecho en PC; sin servidor ni kernel |
| **DashOS, programas** | Programas nativos (`.paq`) | `Paq` | Índice firmado de Hangar | Hecho; vacío |
| **Aminet** | Programas de Amiga (`.lha`) | `Paq`, dentro de la caja Amiga | La huella de cada fichero en el índice firmado, y el antivirus | Lo mínimo; falta `.lha` |
| **Arch** | Órdenes, bibliotecas y herramientas de Linux | `pacman`, dentro de la caja | Las firmas de Arch, que mira `pacman` | Hecho en PC; falta ARM |
| **Flathub** | Programas de Linux con ventana | `flatpak`, dentro de la caja | Las firmas de Flathub, que mira `flatpak` | Hecho en PC; falta ARM |
| **OS4Depot** | Programas de AmigaOS 4 | `Paq`, dentro de la caja PowerPC | La huella en el índice, y el antivirus | Espera a la caja |
| **MorphOS-Storage** | Programas de MorphOS | `Paq`, dentro de la caja PowerPC | Lo mismo | Espera a la caja |

Tres reglas para todas:

- **Cada fuente se queda en su sitio.** Un paquete de Aminet no puede escribir fuera de la caja Amiga, ni uno de Arch fuera de
  la caja Linux. Solo la fuente "DashOS, sistema" toca `SYS:`, y solo con la clave del sistema.
- **Se baja del sitio original.** Hangar guarda la ficha y la huella, y no copia lo de otros sitios. A los que llevan OS4Depot y
  MorphOS-Storage se les escribe antes de leer su lista de forma automática.
- **Siempre se ve de dónde viene.** Cada programa lleva su origen a la vista. Una fuente se puede apagar en Ajustes, menos
  la del sistema.

**Aminet ya trae programas de PowerPC**: unos 1.280 de MorphOS y unos 1.500 de AmigaOS 4 en el catálogo de Hangar. Cuando haya
caja se empieza por ahí, que no pide permiso a nadie nuevo.

## Cómo se pone al día

1. **Mirar.** Una vez al día, con la máquina encendida y red, `Paq` lee los índices firmados. No manda nada de la persona: se
   baja el índice entero y compara en casa.
2. **Avisar.** Un aviso al día como mucho, con el número y lo que pesa. Lo de seguridad se dice aparte y primero.
3. **Bajar.** Lo del sistema, en segundo plano y solo lo que ha cambiado. Lo demás, al pulsar.
4. **Poner.** Un botón, "Poner todo al día", y una lista donde quitar lo que no se quiera. Este orden: programas de DashOS,
   Amiga, Linux y, al final, el sistema. Si uno falla, los demás siguen y se dice cuál.
5. **Reiniciar**, solo si cambia el sistema, y cuando la persona quiera.
6. **Volver atrás.** El sistema, a la versión de antes desde Hangar o desde el menú de arranque. Un programa, a su generación
   anterior. La caja Linux, a su instantánea.

## El sistema, que es lo delicado

Una actualización mala de un programa molesta. Una del sistema deja la máquina sin arrancar. Por eso:

- **Kernel y `SYS:` van juntos**, con el mismo número, y se prueban en el mismo arranque (S14). En la Pi, con `tryboot`; en PC,
  con `BootNext`. Los dos valen para un solo arranque: si se cuelga, el siguiente es el de antes, sin hacer nada.
- **Un vigilante** reinicia si en un minuto no se llega a la pantalla de entrada. Hoy, si se cuelga, hay que apagar a mano.
- **Sano** pasa a ser "salió la pantalla de entrada y los servicios contestan". Ahora es "entró alguien", y apagar sin entrar
  deshace una actualización buena.
- **Espacio.** Antes de bajar se comprueba que caben la nueva y la de antes. Si no, se dice cuánto falta.
- **Corte de luz.** El cambio es una sola transacción del disco. Hay que probarlo cortando en cada paso, como ya se hace con lo
  guardado.
- **Dos canales**: "estable", el de serie, y "pruebas", para quien quiera lo último. Una imagen pasa a estable cuando ha
  pasado la batería entera y unos días en pruebas.
- **La clave** que firma el sistema no está en el servidor. Se firma en el PC de quien publica, y el servidor solo reparte. Si
  alguien entra en el servidor, no puede colar un sistema. Hace falta una segunda clave guardada aparte, por si se pierde.

## Orden de trabajo

Cada fase acaba en algo que se puede usar y con su prueba.

| Fase | Qué | Acaba cuando |
|---|---|---|
| **F0. Separar** | Los servicios y el escritorio, fuera del kernel; la tabla de quién arranca, en la receta; protocolos con versión; `componer.py` | Las tres recetas arrancan en la batería, y cambiar la barra no obliga a rehacer el kernel |
| **F1. Publicar el sistema** | Guion que construye, firma y sube los paquetes y la receta; los dos canales en el servidor; el disco de usar sabe dónde buscar; la clave de verdad y su copia | Una máquina virtual con la versión de ayer pasa sola a la de hoy desde Internet, en PC y en ARM |
| **F2. El kernel, con vuelta atrás** | Kernel y `SYS:` juntos; `BootNext` y `tryboot`; el vigilante; lo de "sano"; volver a mano | Con un kernel que se cuelga a propósito, la máquina vuelve sola a la versión de antes. En la Pi 5, también |
| **F3. Que se vea** | Aviso diario, "Poner todo al día", notas de cada versión, las fuentes en Ajustes, volver atrás en Hangar | Una persona pone todo al día sin abrir el Shell |
| **F4. Programas de DashOS** | El repositorio con contenido: Tachyon, Chipnotik, Titán Kaizark y lo que esté listo; cómo se sube un `.paq` | Se instalan y se actualizan desde Hangar en un disco recién hecho |
| **F5. Aminet** | `Paq` abre `.lha`; el guion de instalación corre en una caja aparte y se guarda solo lo que escribió; asignaciones y arranque; instalar para una persona | Veinte programas conocidos de Aminet se instalan, se abren y se quitan sin dejar nada |
| **F6. Linux, completo** | Buscar en Arch y Flathub desde la ventana; las actualizaciones de Linux en la misma lista; ARM | Lo mismo que hoy en el Shell, desde la ventana, en PC y en la Pi |
| **F7. OS4 y MorphOS** | Detrás de la caja PowerPC (S17). Primero lo de Aminet, después OS4Depot y MorphOS-Storage con su permiso | Un programa de cada sistema se instala y se abre |

F0, F1 y F2 van primero aunque se vean menos. Sin F0 se publicaría una imagen entera que luego habría que partir. Sin F1 y F2,
cada mejora de DashOS pide volver a grabar el disco. F4, F5 y F6 no
dependen entre sí y se pueden cambiar de orden.

## Lo que puede salir mal

| Riesgo | Qué se hace |
|---|---|
| Una imagen mala llega a todos | Canal de pruebas, batería entera antes, vuelta atrás sola |
| Se pierde o se filtra la clave del sistema | Segunda clave aparte; la imagen trae las claves que valen y puede anular una |
| Arch cambia algo y rompe la caja | Instantánea antes de tocar (hecho) y volver con un botón |
| Un guion de Aminet escribe donde no debe | Corre en una caja aparte, y solo se guarda lo suyo |
| Dos fuentes traen el mismo programa | El orden ya decidido en S48: DashOS, Flathub, Arch. El Amiga, aparte |
| El servidor se cae | Todo sigue funcionando; solo no hay novedades |
| Se ofrece algo que esta máquina no puede abrir | No se enseña: nada de OS4 ni de MorphOS hasta que su caja exista |

## Por decidir por el usuario

1. **Canales.** Estable y pruebas. *Recomendado: sí, los dos desde el principio.*
2. **Bajar solo.** Que el sistema se baje en segundo plano y solo pregunte al reiniciar. *Recomendado: sí, con un ajuste para
   apagarlo.*
3. **La clave del sistema.** En el PC de quien publica, con una copia cifrada fuera de casa. *Recomendado: sí, y nunca en el
   servidor.*
4. **Cuándo se empieza.** *Recomendado: F0, F1 y F2 cuando se cierren las ramas abiertas, antes que los temas y el instalador de la
   Pi, porque a partir de ahí todo lo demás llega sin volver a grabar el disco.*
5. **El nombre.** Si otra distribución puede llamarse DashOS o solo decir "hecha con DashOS". *Recomendado: lo segundo, como hacen
   casi todos.*
