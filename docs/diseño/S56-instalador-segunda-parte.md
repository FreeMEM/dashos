# S56. El instalador, segunda parte

Pedido del usuario (2026-12-09): "hay que ir planificando el instalador". Entran las cuatro partes que eligió: el
primer arranque, actualizar sin borrar, las cajas al instalar y el cifrado. Es un plan: nada de lo que sigue está
hecho, salvo lo que se dice como existente.

## Lo que hay (S32)

- El pendrive en vivo de x86 (`make -C kernel pendrive-x86`) y el de la Pi 5: DashOS de verdad, sin tocar los discos.
- El servicio `instalador` y su biblioteca (`usuario/src/instalador/`): reconoce lo que hay en el disco (GPT, MBR, ESP,
  NTFS, BitLocker, ext4, btrfs, LUKS, APFS, FAT...), calcula un plan en texto con dibujo antes y después, e instala en
  un hueco, en un disco entero o encima de DashOS. En x86, su carpeta `EFI/DashOS/` en la ESP y su entrada en la NVRAM.
- Encoger Windows (`ntfsresize`) y Linux (`resize2fs`) en un dominio Linux pequeño (S35), con sus comprobaciones.
- El asistente por pasos ("Instalar DashOS": bienvenida, disco, dónde, resumen, progreso y final) y la orden
  `Instalar`, con una sola confirmación de administrador.
- Lo que falta: instalar encima de DashOS borra la partición entera, `Home:` incluido. (Idioma, teclado, zona y cuenta
  en el asistente: hechos en el paso 1a.)

## 1. El primer arranque

Lo que se pregunta una vez, como en cualquier sistema: idioma, teclado, zona horaria, red, la primera cuenta y el
nombre del equipo.

- **Dónde se pregunta.** Idioma y teclado, nada más arrancar el pendrive: valen ya para usarlo en vivo. Lo demás, en el
  asistente de instalar, antes del resumen, y se escribe en el disco nuevo. Si DashOS se pone sin instalador (la
  imagen de tarjeta de la Pi), el mismo asistente sale al primer arranque, como "Bienvenida", con los mismos pasos.
- **Idioma.** Inglés de serie (S53); el español y los que vengan, de la lista de catálogos que trae la imagen. Se guarda
  en `Sys/locale` de la cuenta y como idioma del sistema (las ventanas de antes de entrar).
- **Teclado.** La distribución (es, us, uk, de, fr...), con una línea para probarlo. Va al servicio de entrada y a las
  cajas (la caja Linux y la caja Amiga la reciben al arrancar).
- **Zona horaria.** Se propone por el idioma y, con red, por la dirección; se elige en una lista con buscador.
  `SYS:Prefs/timezone` existe, pero hoy no lo escribe nadie (`Setting zone` no sabe): hay que hacerlo.
- **Red.** Cable, sin preguntar. Wi-Fi, con su lista y su clave (cuando haya Wi-Fi: hoy va por los controladores de
  Linux, S35). Se puede saltar: sin red se instala igual.
- **La primera cuenta.** Nombre, nombre de usuario y clave, que es de administrador (S6b). Su `Home:` se crea al
  instalar. Sin cuentas de prueba en un disco instalado (Ana y Carla son de las pruebas).
- **El nombre del equipo**, propuesto ("dashos-" y unas letras), para la red y los registros.

Pasos: a) el asistente con idioma, teclado, zona y cuenta, escritos en el disco nuevo; b) la Bienvenida para la imagen
de tarjeta; c) la red (Wi-Fi, cuando la haya).

**Paso a), hecho** (2026-12-10, rama `primer-arranque`). La primera pantalla del pendrive la enseña `guardian` antes de
la de entrada (`usuario/src/primera_pantalla.rs`): idioma (inglés de serie y los que tienen catálogo) y teclado (es, us,
gb, de, fr) con su línea de prueba; `sesiones` los guarda como los del sistema y el compositor cambia el mapa de
teclado en marcha. La ventana "Instalar DashOS" tiene dos páginas más antes del resumen: la zona (propuesta por el
idioma, con buscador) y la cuenta (nombre, usuario, el nombre del equipo propuesto y la contraseña dos veces). Las
páginas están en `usuario/src/asistente.rs`, para la Bienvenida. El instalador escribe en el disco nuevo
`SYS:Prefs/timezone`, el idioma y el teclado del sistema, `Prefs/Network/hostname` y la cuenta, administradora, con su
`Home:` y su idioma; quita Ana y Carla; la contraseña no se escribe. `Setting zone <zona>` cambia la zona con la
confirmación de un administrador. El registro hacia fuera lleva el nombre del equipo. Prueba:
`make -C kernel prueba-instalar-arm-ventana` (recorre todo y arranca el disco nuevo con la cuenta nueva).
Queda: el resto de la ventana del instalador sigue en castellano (S53, paso 4); no se pregunta el país; la caja Amiga
no recibe aún el teclado elegido; el texto de la primera pantalla va en inglés (`guardian` no lee catálogos).

## 2. Actualizar sin borrar

Hoy no hay forma de poner un DashOS nuevo sin perder lo de las personas. Lo que se quiere (S8, S14): el sistema es una
imagen que se cambia entera y lo de cada persona no se toca nunca.

- **Lo que se separa.** `SYS:` (la imagen: kernel, servicios, órdenes, la ROM libre de AROS) por un lado; `Home:` de
  cada persona, `State` (cuentas, registros, lo concedido) y `Packages:` por otro. Todo en la misma partición de
  DashFS, en volúmenes elásticos (FS10), como dice S32: no hay particiones que se queden cortas.
- **Paso a: "Actualizar" en el instalador.** Si encuentra un DashOS, ofrece actualizarlo: cambia el volumen de `SYS:`
  y el cargador, y deja el resto. Lo guardado con nombres de antes ya se pasa solo al arrancar (S53, pasos 6a y 6b).
  Antes de tocar, una instantánea del `SYS:` de antes, para volver.
- **Paso b: dos copias del sistema (A/B).** El kernel y el cargador, en dos ranuras: en la Pi, las de su firmware
  (`autoboot.txt` y `tryboot`, S14); en x86, `EFI/DashOS/A` y `B`, y la ranura nueva se prueba con `BootNext` de la
  NVRAM (un solo arranque). `SYS:` va por instantáneas, y cada ranura dice cuál le toca: se prueban juntos. Si el
  arranque nuevo no llega al escritorio, el vigilante reinicia y vuelve la ranura buena, y se dice al entrar.
- **Paso c: actualizar desde el sistema.** Paq baja la imagen firmada nueva (por trozos, S8) y la deja en la ranura
  libre; se aplica al reiniciar, avisando, nunca a la fuerza. Necesita el https de Paq.

## 3. Las cajas al instalar

- **La caja Linux.** El asistente pregunta si se quiere y cuánto sitio darle (de serie, 16 GB si caben). Crea su
  partición (tipo `…-0018`, como hoy) y pone el Arch común de la imagen; si la imagen no lo trae, lo baja en el primer
  arranque con su huella comprobada. Se puede añadir después desde el centro de control. Cada persona entra con su
  usuario de Linux (#154).
- **El AmigaOS común** (decidido el 2026-12-09, #155): el `SYS:` de la caja Amiga, de solo leer, para todas las
  personas. Tres maneras, por este orden: el AmigaOS de la persona (su carpeta o sus discos ADF, de un USB; el
  Kickstart también, si lo tiene), la ROM libre de AROS que trae la imagen (se baja al construirla, con su huella; S18),
  o nada (se pone después). Los programas Amiga los instala Paq ahí (S47). Nunca se copia nada de Commodore a la
  imagen: solo lo que trae la persona.
- **Lo que pesa.** La imagen con Arch es grande: dos pendrives, uno con todo y otro pequeño que baja las cajas con red.

## 4. Cifrado

- **Qué se cifra.** El `Home:` de cada persona, con su clave, y `State` (cuentas y registros), con una clave del
  sistema. `SYS:` no: va firmado y no tiene nada de nadie. La imagen de hibernación (S22), cifrada siempre.
- **Cómo.** DashFS ya cifra volúmenes (`adiantum.rs`): Adiantum en la Pi 4 (no tiene AES), AES en la Pi 5 y en x86. La
  clave del volumen, envuelta con una que sale de la clave de la persona (con un derivador lento, para que adivinar
  cueste); cambiar de clave solo vuelve a envolver, no recifra el disco.
- **Si se olvida la clave.** Una clave de recuperación que se enseña una vez al instalar (para apuntarla o
  fotografiarla), y un administrador puede reponer la cuenta, pero no leer lo cifrado sin ella. Se dice así en llano.
- **En el asistente**, una casilla "Cifrar mis archivos" marcada de serie, con una línea de qué cuesta (un poco de
  velocidad en la Pi 4).

## Orden

1. El primer arranque (1a): es lo que más se nota y no depende de nada.
2. Actualizar desde el instalador (2a): deja de borrar lo de las personas.
3. Las cajas al instalar (3).
4. Las dos copias del sistema (2b) y actualizar desde el sistema (2c, tras el https de Paq).
5. El cifrado (4).

Cada paso, con su prueba en el banco de AmiCachy (Windows 11, Debian, disco vacío; los discos base no se tocan) y en
`tools/prueba_instalador.py`.

## Lo que queda abierto

1. ¿La Bienvenida del primer arranque también en x86 sin instalador (una imagen de disco para máquinas virtuales)?
   Propuesta: sí, es el mismo código.
2. ¿Cuánto sitio para la caja Linux de serie, y si se puede crecer después sin reinstalar? Propuesta: 16 GB, y crecer
   desde el centro de control cuando la herramienta de discos (S32) sepa mover particiones.
3. ¿Cifrado de serie, o elegido? Propuesta: marcado de serie, con la casilla para quitarlo.

## Cómo encaja

S32 (lo hecho del instalador), S14 (arranque y ranuras), S8 (la imagen de `SYS:` y Paq), S5 y FS10 (DashFS, volúmenes,
cifrado), S6b (cuentas), S47 y #155 (el sistema común de cada caja), S53 (idioma de serie y los nombres de los cajones),
S22 (hibernación), S35 (dominios de Linux y Wi-Fi).
