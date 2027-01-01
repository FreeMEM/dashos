# El volumen, desde la primera muestra

Un programa que abría un flujo y pedía su volumen podía empezar a sonar más alto durante unos 20 ms. Se vio en `tono-b`, en el
arranque de ARM, en la grabación del 2026-12-31: 600 Hz a 0,4 en vez de a 0,2 los primeros 20 ms.

**Por qué.** El volumen iba por la cola del servicio y las muestras por el anillo, que es memoria compartida. Si el aviso del
controlador ("toca mezclar") estaba en la cola por delante del volumen, el servicio mezclaba ya las muestras sin él.

**El arreglo.** El volumen propio va en la cabecera del anillo, con las muestras. El programa lo pone antes que ellas; el servicio lo
lee después de ver cuántas hay. Y si el flujo aún no ha sonado, se pone de golpe (`Grafo::volumen_ya`): en rampa, lo primero sonaría
con el de antes. La orden `VOLUMEN` sigue valiendo para los programas ya compilados.

**La prueba.** En el PC, `el_volumen_de_un_flujo_nuevo_vale_desde_la_primera_muestra`. En los arranques, `tono-b`, que mide
`tools/sonido_wav.py` (ahora también el principio del tono, en trozos de 5 ms). `tono-b` espera a que el servicio esté mezclando antes
de poner el volumen: si los dos tonos empiezan con la salida, la entrada en rampa del flujo tapa el fallo. Arranques cortos de PC, con
HDA, 2027-01-01:

| | 600 Hz empieza a su nivel |
|---|---|
| Como antes (el volumen por la cola) | 0 de 6 (empieza entre 0,23 y 0,30) |
| Con el arreglo | 8 de 8 |

`tono-b` ya no llena la cola del servicio de verdad: el volumen no pasa por ella. Que una petición con la cola llena espera y sigue lo
prueba con un servicio de mentira parado.
