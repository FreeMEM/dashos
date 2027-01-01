# Órdenes de disco que llegan tarde (rama `disco-tardio`)

Son los pendientes 1 y 2 de `docs/bitacoras/guardado-pisado.md`: un disco que tarda más de su plazo y después acaba.

## Los fallos

**1. El NVMe y el SATA.** El servicio de disco esperaba la orden hasta su plazo (en el NVMe, el que dice el propio
disco para encenderse; en el SATA, 10 s). Si no llegaba, contestaba con error y dejaba la orden viva en el disco. El
cliente, con el error en la mano, usaba la ventana para otra cosa. Cuando el disco acababa por fin una lectura, escribía
en la ventana encima de lo nuevo. Si lo nuevo era para guardar, se guardaba lo que no era.

**2. El disco de la caja Linux.** `usuario/src/disco_caja.rs` espera la respuesta del servicio 10 s como mucho. Si no
llegaba, daba error al Linux de dentro y seguía. La respuesta que llegaba después se tomaba por la de la petición
siguiente. Desde ahí iban todas descuadradas: se daba por leído lo que aún no estaba. Los demás clientes esperan sin
plazo y no les pasa.

## El arreglo

**1.** Si una orden vence, el servicio no contesta hasta que el disco ya no pueda tocar la ventana:

- NVMe: primero da 200 ms a que la orden acabe sola; si acaba, no hay nada que anular. Si no, borra la cola de lecturas y
  escrituras y la hace otra vez: cuando el disco contesta que la ha borrado, ya no queda viva ninguna orden de las que
  tenía. Si no contesta a eso, apaga el controlador, espera a que diga que está apagado y lo enciende con las colas vacías.
- SATA: para el puerto, reinicia el enlace con el disco y lo vuelve a poner en marcha.

Si no se deja reiniciar, el disco se da por perdido: todo lo que se le pida da error, y nada de una ventana llega a él. Cada 5 s
se prueba otra vez (desde el 31/12/2026). En
el SATA, si lo que no se para es el puerto, no se pide nada más a ningún disco, porque la ventana es la misma para todos.

**2.** Cada petición lleva un número (bytes 20 a 23, antes sin uso) y la respuesta lo repite (bytes 4 a 7). Si vence el
plazo, la caja apunta que se le debe una respuesta. Hasta que llegue no toca la ventana ni pide nada más. Mientras tanto,
el Linux de dentro ve errores. Los clientes que no usan el número mandan un 0 y no notan nada.

## Las pruebas

- `disco` y `disco-sata`: con la orden 7 (leer sin esperar) vencen lecturas, sueltas y por el anillo. El cliente pone
  después lo suyo en el mismo sitio, espera 50 ms y mira si sigue ahí.
- `disco-tarde`: el disco de la caja Linux contra un servicio de mentira que se retrasa cuando se le dice.
- `make -C kernel foto-lenta-x86` frena ahora los tres discos, para que las lecturas vencidas acaben siempre después.

## Resultados

Con el código de antes: con los discos sin frenar, la ventana sale pisada en una de cada cuatro vueltas, en el NVMe y en el
SATA; frenados, en todas. `disco-tarde` da sus tres líneas mal. Con el arreglo: siete vueltas de `foto-lenta-x86`, con
órdenes vencidas en cada una, y ninguna ventana pisada.

`disco-tarde` tiene que cerrar su canal al acabar: si no, su hilo de servicio sigue vivo, el proceso no termina e `inicio`,
que lo espera, no lanza lo demás. Pasó en el primer arranque completo.

## El NVMe de QEMU se queda mudo

La primera versión reiniciaba siempre el controlador. En unos tres de cada diez arranques cortos, con los discos sin frenar, el
NVMe de QEMU (11.2.0) no contestaba a nada más después, ni reiniciándolo otras tres veces, y el servicio lo daba por
perdido. Los registros, la orden y el timbre estaban bien.

**Corrección (31/12/2026).** No es el NVMe: es QEMU entero. El hilo que entrega las contestaciones de los discos se queda dormido
con trabajo pendiente y no despierta hasta que le llega otra cosa. Se quedan mudos el NVMe y los SATA a la vez, y otras veces se
para el firmware antes de cargar DashOS. En una vuelta con el NVMe perdido, 12 s sin tocar nada no cambiaron nada; al preguntarle
algo al monitor de QEMU volvieron los dos discos. Con los discos frenados, `ANULAR=reiniciar` y `perder`: en 120 arranques, 38
paradas del firmware y 6 discos mudos; preguntándole diez veces por segundo, en otros 120, nada. Desde ahí lo hacen los
lanzadores de las pruebas (`tools/despertar_qemu.py`). La causa dentro de QEMU no se ha buscado. Lo que sigue es lo que se vio
entonces.

Y el servicio ya no da el disco por perdido para siempre: cada 5 s, lo siguiente que se le pida prueba otra vez a reiniciar el
controlador. Antes, unos segundos de QEMU parado dejaban a `archivos` sin guardar nada hasta apagar (415 errores en un arranque).
Se prueba con `make -C kernel foto-lenta-x86 ANULAR=perder`, que deja el controlador apagado y mira que vuelva.

Las trazas de QEMU (`-trace events=...`, con `pci_nvme_*`) dicen cuándo: si la orden vencida ya había acabado, el reinicio va
bien; si acaba justo entre que se apaga y se enciende, desde ahí el disco ejecuta lo que se le manda y dice que lo ha
acabado, pero la contestación no llega nunca a la memoria. Es un defecto de QEMU. Con el disco frenado no sale, porque la
orden acaba mucho después, y por eso `foto-lenta-x86` y dos arranques completos no lo vieron.

Borrar la cola en vez de reiniciar lo dejó en 1 de 50 arranques: la misma carrera, más corta. Por eso se espera antes un
momento a que la orden acabe sola: con 20 ms aún salió una vez, con el PC muy cargado; con 200 ms, ninguna en 60 arranques
(912 órdenes vencidas). No esconde nada: el cliente recibe su error igual, y el servicio lo dice por el puerto serie. En un
disco de verdad ahorra además tocar las colas por una orden que solo iba lenta.

Un disco de verdad puede tardar mucho más que 200 ms. Esos dos caminos se prueban aparte, con la orden aún viva y los discos
frenados: `make -C kernel foto-lenta-x86 ANULAR=borrar` y `ANULAR=reiniciar`. Cuatro vueltas de cada uno, 19 órdenes anuladas
en cada vuelta: ninguna ventana pisada y el disco sigue bien.

La prueba tenía su propio fallo: tras esperar en el anillo podía quedar un aviso en el canal, y la petición siguiente lo
tomaba por su respuesta. Desde ahí todas iban cambiadas y salía un MAL en el SATA que no era del SATA (`sin_aviso`).

## El aviso de no esperar lo gastaba la recuperación (rama `disco-aviso-gastado`, 1/1/2027)

`foto-perder` falló una vez en la noche del 31: tras la primera orden vencida, "después sigue bien: MAL", y `archivos` no
arrancó. Estaba ya en main.

- La orden 7 (leer sin esperar) deja puesto un aviso, `sin_esperar`, para la orden siguiente. Con el disco perdido, antes hay
  que recuperarlo, y la orden siguiente era la de crear la cola de terminadas. Gastaba ella el aviso: miraba una vez, sin
  esperar, y la recuperación se daba por fallida. El disco seguía perdido `OTRA_VEZ_US` (5 s) más.
- Solo pasaba si la orden de detrás de la vencida era otra de no esperar. Casi siempre se cuela antes la petición de otro programa,
  que sí espera: 60 vueltas buenas de 60. Con los demás programas parados 3 s, mal 4 de 4.
- Ahora el aviso es solo de la cola de lecturas y escrituras. La orden 7 solo la mandan los programas de prueba.
- Si el disco no vuelve, el servicio dice en qué paso se ha quedado. Antes callaba.
- La prueba: con `ANULAR=perder`, el servicio repite la lectura vencida en el acto, sin que se cuele nadie. Sin el arreglo,
  `foto-perder` falla en todas las vueltas; con él, seis de seis bien.
- El SATA no lo tiene: allí el aviso va con cada orden.

## Lo que falta

- **En una máquina de verdad no está probado.**
- El plazo de una orden del NVMe es el que da el disco para encenderse (CAP.TO). En uno que lo dé muy corto, a una orden que
  tarde más que eso y 200 ms se le borra la cola. Antes daba error y nada más.
- Si la orden acaba justo al cumplirse los 200 ms, en QEMU aún puede salir el defecto de arriba. El disco se da entonces por
  perdido y todo da error; ninguna ventana se pisa (visto diez veces con las versiones anteriores).
- Una vez, en una vuelta con el PC muy cargado, `comprobador` no pudo abrir el disco (`no se abre el disco`), antes de que
  venciera ninguna orden. No ha vuelto a pasar en 101 arranques. No se sabe por qué; el mensaje dice ahora qué contestó
  el servicio.
