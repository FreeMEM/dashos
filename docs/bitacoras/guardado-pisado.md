# Bitácora: un guardado escribía en el disco datos de otro fichero

Rama `guardado-pisado`, sacada de `main` (47e2c26d). Solo lleva este arreglo, su prueba y esta bitácora.

## 2026-12-31

### Cómo salió

En un arranque completo de PC, con el PC muy cargado, el comprobador dijo "A15 la foto: MAL: node 207 unreadable". No se
repetía. El disco de esa vez estaba bien al acabar: la generación siguiente ya había reescrito el bloque.

### La causa

`archivos` y el servicio de disco comparten una ventana de 128 KB. Por ella pasan las lecturas y las escrituras. Con la
lectura anticipada (A14, 2026-11-11), al leer seguido se deja pedido el tramo siguiente, que el disco escribe en una mitad
de esa ventana cuando puede.

Al guardar, `flush` copiaba los bloques en la ventana y después llamaba a `por_anillo`, que esperaba a la lectura
anticipada antes de mandar nada. El orden estaba al revés: si la lectura seguía en vuelo, el disco la dejaba encima de lo
recién copiado, y eso es lo que se escribía. Datos de otro fichero, en el sitio de un nodo, de un dato, de la lista de
bloques libres o de lo que tocara.

No se notaba porque en la caché seguía lo bueno: el servicio leía bien lo que en el disco estaba mal, hasta que el bloque
salía de la caché o se reiniciaba. DashFS lo detecta al leer (la huella no casa) y da error; no devuelve los datos
cambiados como si fueran buenos.

Hace falta que el disco tarde más en leer 64 KB que el servicio en preparar el guardado. Con el NVMe de QEMU sin freno,
en 10 arranques de 10 salió bien, y eso que en 9 hubo guardados con una lectura en vuelo.

Está en `main` desde el 2026-11-11 y en la versión 0.1. Puede pasar en cualquier máquina con NVMe o SATA, la Pi 5
incluida; en una de verdad no se ha visto ni se ha probado.

### El arreglo (`usuario/src/bin/archivos.rs`)

- `flush` recoge la lectura anticipada antes de copiar nada en la ventana. Si no puede, lo sucio sigue sucio y da error.
- `por_anillo` lo comprueba siempre, también en la versión que se publica: con una lectura en vuelo no escribe nada, da
  EIO y lo dice en el registro.
- `recoger_adelanto` no olvida la lectura hasta haberla recogido. Antes la quitaba primero, y si la espera fallaba nadie
  sabía que seguía en vuelo.
- Si una espera del anillo falla, el anillo queda por perdido: ni se lee ni se escribe más por él. No se sabe qué sigue
  en vuelo.

### La prueba

- `ficheros`, "A14 lectura anticipada": lee 1 MB a trozos y guarda otro fichero entre trozo y trozo. Ya existía, pero no
  miraba lo guardado. Ahora guarda 4 KB de ruido en cada registro de `Escrito/adelanto.bin` y lo deja en el disco.
- `tools/disco_archivos.py` lo relee desde Linux, del disco y no de la caché, en los arranques completos de PC y de ARM y
  con `--comprobar-adelanto`.
- `make -C kernel foto-lenta-x86` (`tools/foto_lenta.sh`): arranques cortos en QEMU con KVM y las lecturas del NVMe
  frenadas a 1500 por segundo. En cada uno mira la foto del comprobador, la línea de `ficheros`, `Escrito/adelanto.bin` y
  que el disco no tenga nada roto. `VUELTAS` dice cuántos (8 de serie).
- El comprobador dice ahora cada problema distinto, con la generación de la cabecera, cuántas veces cambió entre
  aperturas y el bloque. Antes solo decía el último.
- `tools/prueba_uefi.sh` con `DISCO_MAL=origen:copia` guarda el disco en cuanto la foto sale mal, antes de que se
  reescriba. Lo usan `arranque-x86` y `arranque-virt`.

### Resultados

Arranques cortos en QEMU (PC, KVM), con las lecturas del NVMe frenadas a 1500 por segundo y el mismo disco de partida:

| Servicio de archivos | Arranques | Mal |
| --- | --- | --- |
| el de `main` | 15 | 15 |
| con el arreglo | 20 | 0 |

De los 15 malos, en 8 el disco no se podía ni abrir desde Linux, tal como quedó al apagar, y en 7 había un nodo con
los datos ilegibles. Ninguno de los 35 se quedó sin probar.

@COMPLETOS@

### El mismo error en otros sitios

Se ha mirado todo lo que comparte una ventana entre lo que escribe y una lectura en vuelo. Leyendo el código, sin
probarlo:

- **Sin el error.** El camino sin anillo de `archivos` (una petición y su respuesta, de una en una, sin lectura
  anticipada). El instalador, igual. El servidor del NVMe y el de SATA: no juntan en un lote dos órdenes que toquen el
  mismo sitio de la ventana si una lee. La red (VirtIO, Intel, Realtek): cada trama tiene su búfer y no se reutiliza
  hasta que el aparato lo devuelve. El sonido: solo se escribe. USB: cada transferencia prestada lleva su búfer; el
  control propio del xHCI solo lee descriptores. El virtio-blk de la caja Linux: un búfer propio y de una en una. POSIX:
  un cerrojo por proceso.
- **Pendiente 1: órdenes que vencen su plazo en el NVMe y el SATA.** Si el disco no contesta a tiempo (el plazo del
  controlador en el NVMe, 10 s en el SATA), el servicio contesta con error, pero la orden sigue en el aparato. Una
  lectura que acabe después escribe en la ventana cuando ya la usa otra petición. Hace falta un disco que tarde tanto y
  después conteste.
- **Pendiente 2: el disco de la caja Linux** (`usuario/src/disco_caja.rs`). Si el servicio de disco tarda más de 10 s,
  la caja da error y sigue. La respuesta que llega tarde se toma por la de la petición siguiente, y desde ahí van
  descuadradas: puede dar por leído lo que aún no está.

Las dos van en otra rama: son otra causa y esta tiene que poder unirse sola.
