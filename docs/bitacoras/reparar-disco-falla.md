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

De paso, `check` desbordaba una cuenta al no poder leer la cima del árbol. Solo se nota al compilar con comprobaciones.

## Lo que falta

- Verlo en un arranque entero, con el disco callado en QEMU.
- Un sector que falla siempre ya no se repara al arrancar: el disco queda de solo lectura. Hace falta una orden para que un
  administrador lo repare sabiendo lo que pierde.
- Con el disco callado del todo, cada lectura agota su plazo antes de rendirse: el arranque puede tardar mucho más de 30 s.
- Al abrir el disco, antes de comprobarlo, una lectura sin contestar puede dejar a `archivos` sin arrancar. No se pierde nada,
  pero no se reintenta. No está probado.
