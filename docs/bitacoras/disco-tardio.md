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

- NVMe: borra la cola de lecturas y escrituras y la hace otra vez. Cuando el disco contesta que la ha borrado, ya no queda
  viva ninguna orden de las que tenía. Si no contesta a eso, apaga el controlador, espera a que diga que está apagado y lo
  enciende con las colas vacías.
- SATA: para el puerto, reinicia el enlace con el disco y lo vuelve a poner en marcha.

Si no se deja reiniciar, el disco se da por perdido: todo lo que se le pida da error, y nada de una ventana llega a él. En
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

**La primera versión reiniciaba siempre el controlador, y no valía.** Con los discos sin frenar, en cuatro de cada diez
arranques el NVMe de QEMU no contestaba a nada más después, ni reiniciándolo otras tres veces: registros, orden y timbre
estaban bien. Pasa si se le reinicia justo con una orden en vuelo; con el disco frenado, nunca, y por eso las siete vueltas
de `foto-lenta-x86` y dos arranques completos no lo vieron. Borrando la cola, 60 arranques cortos seguidos sin un fallo.

## Lo que falta

- **En una máquina de verdad no está probado.**
- El plazo de una orden del NVMe es el que da el disco para encenderse (CAP.TO). En uno que lo dé muy corto, a una orden solo
  lenta se le borra la cola. Antes daba error y nada más.
- No está probado el camino en que el disco no vuelve tras el reinicio y se da por perdido.
- Una vez, en una vuelta con el PC muy cargado, `comprobador` no pudo abrir el disco (`no se abre el disco`), antes de que
  venciera ninguna orden. No ha vuelto a pasar en 101 arranques. No se sabe por qué; el mensaje dice ahora qué contestó
  el servicio.
