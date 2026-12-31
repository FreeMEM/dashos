# Un programa que acapara el disco (disco-cola)

## El fallo

Los servicios de disco (NVMe y SATA) atendían los anillos hasta dejarlos vacíos, y solo entonces leían su canal. Un programa
que no dejaba nunca vacío su anillo se quedaba el disco para él: a los demás, que piden por el canal, no se les contestaba.

Además, mientras el servicio miraba los anillos tenía puesta la marca "el servicio duerme". Con ella, cada orden del
anillo manda un aviso al canal, donde caben 16 mensajes. Con 16 avisos la cola estaba llena y la petición de otro ni entraba:
su programa veía un error de disco.

Salió al estudiar por qué, una vez y con el PC muy cargado, `comprobador` no pudo abrir el disco (`disco-tardio`). No está
demostrado que aquel fallo fuera este.

## El arreglo

- De cada anillo, dos lotes seguidos como mucho (`LOTES`); luego se mira el siguiente.
- La marca "duerme" se pone solo cuando no queda trabajo, y después se mira otra vez, como antes.
- Cada dos vueltas con trabajo, el servicio se escribe un mensaje a sí mismo y lee su canal hasta dar con él (`Turno`, en
  `usuario/src/disco_servidor.rs`). Así lee todo lo que había sin quedarse esperando.

## La prueba

`disco` y `disco-sata` (`acaparar`, en `usuario/src/disco_vencido.rs`): el programa mantiene su anillo siempre con trabajo y,
sin parar, pide una lectura por el canal. Tiene que entrar en la cola y ser contestada. Con el código de antes, en los tres
discos: ni entra ni se contesta.

## Resultados

Con el commit d10ae18a (este arreglo, el de `disco-tardio` y el del guion de las pruebas), el 2026-12-31:

- `arranque-x86` completo: bien.
- `arranque-virt` completo (ARM): bien. En los dos, ninguna línea dice MAL.
- 40 arranques cortos de PC: 40 bien.
- `foto-lenta-x86` con el disco a 1500 lecturas por segundo, anulando por borrar la cola y por reiniciar: bien, dos vueltas
  cada uno.
- `sata-x86`: bien, 4 de 4. Antes hubo que arreglar la propia prueba: esperaba el tamaño viejo del disco (creció en
  `main`), y el disco del emulador contestaba tan rápido que ninguna orden vencía. Ahora va a 200 lecturas por segundo y
  vencen siempre (2 o 3 de las 3 primeras, 12 y 16 en las otras dos).

## Lo que falta

- **En una máquina de verdad no está probado.** Lo que se puede probar en la Pi 5 sin escribir en su SSD está en la rama
  `nvme-anular-placa`.
- **SATA en QEMU: tras reiniciar el puerto por una orden vencida, el disco puede tardar en volver a leer.** 1 de cada 150
  veces, y hasta 20 segundos. Reiniciar el controlador entero no lo cura. Parece de QEMU (su hilo principal estaba dormido
  con la orden pendiente), pero no está demostrado. En `sata-x86` podría hacer fallar una pasada: se vio 1 vez en 80
  arranques, con el disco a 1500 lecturas por segundo.
- **`archivos` repara al arrancar aunque lo que falle sea el disco.** En esa pasada tomó los errores de lectura por daños y
  dejó el disco de solo lectura. Ya pasaba antes de esta rama. Hay que mirar si puede perder ficheros.
