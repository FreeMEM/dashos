# Un disco que no contesta no es un disco roto

Rama `reparar-disco-falla`, 2026-12-31.

## El fallo

Al arrancar, `archivos` comprueba el disco y, si ve algo mal, lo repara. Una lectura que el disco no contestaba contaba como
un bloque roto. Con dos seguidas (la que comprueba y la que mira antes de reparar), la reparación rehacía el árbol sin lo que
no había podido leer, lo guardaba y daba el disco por limpio:

- si era un fichero, se perdía;
- si era un cajón o la carpeta principal, desaparecía de su sitio, y la principal quedaba vacía. No se ha mirado cuánto de lo
  que llevaban dentro acaba en `Perdidos`.

Salió al buscar otra cosa: con el SATA de QEMU, tras reiniciar el puerto, el disco pasa hasta 20 s sin acabar las lecturas
(`docs/bitacoras/disco-tardio.md`), y un arranque dijo "6 problemas; reparado, quedan 3".

## El arreglo

- `dashfs` cuenta las lecturas que el disco no contesta (`FileSystem::unanswered`), aparte de las que llegan con la suma mal.
- `repair` no escribe la cabecera nueva si alguna quedó sin contestar desde que empezó: da `EIO` y el disco sigue como estaba.
  Hasta la cabecera solo se escribe en bloques libres.
- `archivos` lo intenta otra vez cada segundo, 30 s como mucho. Si el disco sigue callado, arranca de solo lectura.

## Las pruebas

`archivos/dashfs/src/tests_disk_fails.rs`, con un disco de mentira que no contesta cuando se le dice:

- Falla la lectura de la carpeta principal, de un cajón, de un fichero o de lo que toque, desde una vez hasta siempre. Con el
  disco otra vez bien, tiene que estar todo. Sin el arreglo se pierde algo en 11 de los 15 casos.
- Un disco con un fichero roto de verdad que además deja de contestar: se prueba el corte en cada una de sus 155 lecturas, una
  vez y para siempre. Al repetir con el disco bien, queda reparado y solo falta el fichero que estaba roto.

**En un arranque entero** (`tools/disco_mudo.py`, QEMU de PC). El disco lo sirve la propia prueba. Desde que empieza la
comprobación, cada lectura de un sitio tarda 12 s, más que los tres intentos de `archivos`. Luego se arranca otra vez con el
disco bien y se mira desde Linux si está todo. Los mismos cinco sitios, con el main de antes (a1b82963) y con el arreglo:

| Sitio | main | con el arreglo |
|---|---|---|
| 2142208 | falta un fichero (`Wallpapers/zafiro.png`) | está todo |
| 2568192 | falta un fichero (`Tools/Commodities/FKey`) | está todo |
| 4120576 | falta un cajón con lo suyo (`S/Shell-Plugins`) | está todo |
| 4268032 | falta un cajón (`Libs`) | está todo |
| 2187264 | la carpeta principal: faltan las 203 entradas | está todo |

Con el arreglo, ese arranque va de solo lectura y el siguiente ya es normal.

Con el disco callado del todo 12 s, una vuelta de cada: main no perdió nada, se quedó en solo lectura (`EIO`). La del arreglo no
vale, porque el silencio llegó con la comprobación ya hecha. Lo que borraba es un sitio que falla mientras el resto contesta.

De paso, `check` desbordaba una cuenta al no poder leer la cima del árbol. Solo se nota al compilar con comprobaciones.

## Lo que falta

- La prueba del arranque entero es solo de PC con NVMe. En ARM y con SATA, el mismo código, sin verlo.
- Con el disco callado del todo, cada lectura agota su plazo antes de rendirse: el arranque puede tardar mucho más de 30 s.
- Al abrir el disco, antes de comprobarlo, una lectura sin contestar puede dejar a `archivos` sin arrancar. No se pierde nada,
  pero no se reintenta. No está probado.

# La orden para reparar un sector que falla siempre

Rama `orden-reparar`, 2027-01-01 (lo pidió el usuario).

Con un sector que no se lee nunca, el disco arranca de solo lectura y así se queda. La orden son dos pasos:

- `admin repair-plan`: busca los sectores que fallan y dice qué se perdería. No cambia nada. Da un número.
- `admin "repair N"`: lo hace, si lo que se pierde sigue siendo lo que decía ese número. Si no, no toca nada.

Los dos piden la contraseña de un administrador en la ventana del sistema.

## Cómo va

- **Qué sector es malo** (`archivos/dashfs/src/bad.rs`): el que falla la primera vez y tres más, con un segundo entre medias y el
  disco contestando en otro sitio antes y después. Si el disco no contesta en ninguno, no se sabe nada y no se toca nada.
- **Quién lo busca**: el comprobador, con una foto sujeta. Puede tardar segundos por lectura y así `archivos` sigue atendiendo.
  Luego le da la lista a `archivos` (`REPARAR`), que hace el plan o repara en una sola transacción.
- **Lo que pierde su sitio** va a `Perdidos`: si lo roto es un cajón, se pierde su lista de nombres y no lo de dentro.
- **El sector no se vuelve a usar**: lo guarda el fichero `Perdidos/Bad-sectors`, con una marca que dice que no se lee. Borrarlo
  devuelve el sector al reparto.
- **Un corte de luz** a medias deja el disco como estaba o reparado. Para eso, lo que usaba la versión vieja no se pisa hasta
  guardar la nueva.

## Lo que no dejaba usarla

Al probarla en un arranque entero no podía entrar nadie, ni el administrador. Eran tres cosas, y ya están:

- `archivos` no dejaba abrir el volumen de una persona con el disco de solo lectura. Abrirlo no escribe nada.
- `archivos` esperaba 30 s a que el disco volviera, y `sesiones` se cansaba a los 15 sin haber leído las cuentas. Ahora `archivos`
  no espera si solo falla un sitio, y `sesiones` lee las cuentas cuando `archivos` contesta, aunque sea tarde.
- `RAM:` tampoco se podía escribir, y no es del disco.

- Con la carpeta principal de una persona rota, el Shell no encontraba ninguna orden: `C:` empieza por `Home:C`, y un error de disco
  ahí cortaba la búsqueda. Ahora, si pasa eso, busca también en `SYS:C`. Solo para las órdenes: con los ajustes sería peligroso,
  porque se darían por buenos los de fábrica y al guardar se pisarían los suyos.

Y una más, ya reparado: el comprobador lee de 64 en 64 KB, y daba por malo lo que estaba cerca del sector apartado.

## Un fallo que ya estaba: la reparación de cada arranque y las carpetas cifradas

Salió al probar un sector roto dentro del volumen de una persona. También pasa en main (34aa166a), y sin sectores rotos: basta
con un bloque estropeado.

- Al arrancar, los volúmenes cifrados están cerrados. Sin su llave no se puede saber si un nodo está bien: se lee lo que haya.
- Con uno dañado, o con una rama del árbol que no se lee, los bloques que colgaban de él parecían de nadie. La reparación los
  daba por libres, y lo siguiente que se escribiera podía caer encima.
- Se estropea cada uno de los 32 bloques de un volumen, se repara con él cerrado y se devuelve ese bloque a como estaba. Tendría
  que estar todo igual. En main, en 21 de los 32 no lo está: bloques buenos quedan libres y en alguno ya se ha escrito encima.

Ahora, si lo que usa un volumen cerrado no cuadra, queda "en duda" (`Problem::Doubt`):

- Lo que estaba en uso y no parece de nadie se queda en uso. Nada de lo suyo se pisa.
- El disco arranca de solo lectura.
- Cuando entra su persona, `archivos` lo repara con la llave, antes de que la sesión escriba nada, y el disco vuelve a ser normal.

Y un sector roto que solo se ve con el volumen abierto: el comprobador no tiene la llave, así que `archivos` le dice qué le falla y
es él quien mira si falla siempre.

## Las pruebas

- `tests_bad.rs`, con un volumen cifrado: cada bloque que se lee falla o se estropea, con el volumen cerrado y con él abierto.
  Cerrado no se pierde nada suyo. Abierto se repara siempre.
- `tests_bad.rs`: cada bloque que lee la comprobación falla, uno a uno y de dos en dos. Lo que se pierde es lo que dice el plan, ni
  más ni menos, y el sector no se vuelve a usar. También un corte de luz en cada escritura de la reparación.
- Arranque entero de PC en QEMU, con NVMe y el sector de `Tools/Commodities` roto de verdad (`SECTORES_MALOS` en
  `tools/qemu_x86_a_mano.sh`: da error al leer y al escribir). Arranca de solo lectura y Ana entra. El plan dice que se pierde ese
  cajón y que sus 4 ficheros van a `Perdidos`. Con un número equivocado no hace nada. Con el bueno, repara y se puede escribir
  sin reiniciar. Al arrancar otra vez, con el sector aún roto, el disco está limpio y queda todo lo demás.
- Lo mismo con la carpeta cifrada de Ana. Con una carta estropeada, el disco arranca de solo lectura y se repara solo al entrar
  ella. Con el sector de una carta roto, el plan dice cuál se pierde. Con el sector de su carpeta principal roto, que sin su llave
  no se ve, el plan también sale, y lo que había dentro queda en `Home:Perdidos`.
- Desde Linux, con la carpeta principal rota y con la de las cuentas rota: las dos se reparan y quedan limpias.

## Lo que hay que saber

- **Si lo roto es la carpeta principal, `State` o `State/Accounts`, no hay cuentas que leer y no entra nadie.** Entonces se repara
  desde Linux con la herramienta `dashfs-fsck`: `--bad-sectors DISCO` y luego `--give-up=N DISCO`.
- Si se pierden las cuentas, el arranque siguiente cree que es el primero y deja crear una cuenta de administrador a quien esté
  delante. Las de antes quedan en `Perdidos`, con un número por nombre.
- Solo ve los sectores de la estructura (nombres, cajones, listas). Uno en medio de los datos de un fichero no se busca: ese
  fichero da error al leerlo y el resto va bien.
- Si falla la lista de bloques libres o la cabecera, `archivos` no abre el disco y la orden no llega a existir.
- Si el sector es de la carpeta cifrada de alguien, tiene que haber entrado esa persona para repararlo. Hasta entonces el disco
  puede ir de solo lectura para todos.
- Un disco lleno del todo puede no tener sitio para repararse. Lo dice y no cambia nada.

## Lo que falta

- Verlo en ARM, con SATA y en un disco que esté roto de verdad.
