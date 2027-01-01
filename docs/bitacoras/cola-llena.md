# La cola de un servicio llena al arrancar (cola-llena)

## El fallo

En la cola de un canal caben 16 mensajes, y en la de un servicio escriben todos sus clientes. Al arrancar piden todos a la
vez a `archivos`, y al que le tocaba la cola llena, `canal_escribir` le daba `E_LIMITE`. Casi todos lo tomaban como que no
había servicio y no volvían a probar: según el arranque, el Explorador, el Workbench, el dock, la barra, el centro o el
fondo se quedaban con lo de serie ("sin servicio de archivos"). En la prueba del disquete, "montar: MAL".

Salió en un arranque completo de PC. Con el código de `main` pasaba en 6 de 70 arranques cortos (PC con carga de 6 a 26).

## El arreglo

`dashos::canal_pedir` (`usuario/src/lib.rs`): como `canal_escribir`, pero con la cola llena espera a que haya sitio, 2 s como
mucho. Es lo que ya hacían, cada uno con su bucle, las órdenes del Shell, la caja Amiga y la red. La usan todos los
clientes de `archivos`, de `imagen` y de `sesiones`, y los que abren el disco (`archivos` y `comprobador`).

La caja Linux, con el disco, igual (`disco_caja.rs`): a ella la cola llena le salía como un error de su disco.

También las altas y bajas que `sesiones` manda a `archivos`: con la cola llena se perdían sin decir nada.

Lo de `sesiones` salió después, en el arranque completo de PC con otras ramas juntas: mientras esperaba a `archivos`,
ocupado con sus pruebas de cifrado, su cola se llenó y a `entrada` le fallaron en el acto ocho pedidos seguidos (volver,
salir, lanzar...). Con las contraseñas y los permisos pasando por ahí, a una persona le habría dicho que no puede entrar.

**Que no se esperen dos entre sí.** Se espera solo hacia abajo: todos a `sesiones`; los programas a `imagen` y a
`archivos`; `sesiones`, `imagen` y `comprobador` a `archivos`; `archivos`, `comprobador` y la caja Linux al disco. Los
servicios siguen contestando y avisando con `canal_escribir`, que no espera nunca, y `sesiones` solo se queda esperando a
`archivos`. Mirado envío por envío el 2026-12-31.

**En `kit-c`, su propia copia.** Dash compila `kit-c` en el PC con un `dashos` imitado que no tiene `canal_pedir`: usarla ahí
rompía `./dash --linux` y `--windows` con ventanas (comprobado compilándolo como lo hace Dash). `kit-c/src/sonido.rs` espera
con lo que ese `dashos` ya tiene.

**La llave que se perdía al no caber el mensaje.** Con la cola llena, el kernel devolvía cada llave a su número, pero entre
sacarla y devolverla otro hilo del mismo programa podía quedarse con ese número. Entonces la llave se perdía sin decir nada, y
el número pasaba a ser de otra cosa: al reintentar se habría mandado la llave de otro hilo. Estaba en main, y salió porque
`cola-llena` dejaba fuera a uno o dos de sus 24 clientes en 1 de cada 15 arranques. Ahora el hueco queda apartado hasta saber
si la llave salió (`TablaLlaves::apartar`), también al crear un proceso. Medido con dos hilos cogiendo números medio segundo:
antes, 829 y 1.015 llaves perdidas de unas 30.000; con el arreglo, ninguna de 137.000.

**Lo mismo con `sonido`.** Quien pedía algo al servicio de sonido tampoco esperaba sitio. En un arranque entero, el tono de 600 Hz
sonó a 0,4 en vez de a 0,2: `tono-b` pide la mitad de volumen nada más abrir su flujo, la cola estaba llena y la petición se perdió
(E_LIMITE, sin mirarlo). Otras veces no salía la de abrir, y el programa no sonaba. Ahora esperan sitio los programas
(`sonido_cliente::pedir`), la barra, el dock, `guardian` y la ventana "Sonido". `sonido_cliente` lleva su propia espera porque
también lo compila Dash en el PC, con un `dashos` que no tiene `canal_pedir`. `tono-b` llena ahora la cola a propósito antes de
pedir el volumen: sin el arreglo, el tono suena a 0,4 siempre (3 de 3 vueltas en que se abrió); con él, a 0,2 en 12 de 12.
Después el volumen dejó de ir por la cola: `sonido-volumen.md`.

**Cerrar una conexión de red.** `Conexion::cerrar` tampoco esperaba sitio. Si la orden se perdía, la conexión seguía abierta hasta
el siguiente latido del servicio (2 s), y entonces la cortaba en vez de cerrarla. Ahora la orden espera. El aviso de "ya hay sitio o
datos" también puede perderse, pero no hace falta que espere: el servicio mira todas las conexiones tras cada mensaje que saca de la
cola y, como mucho, cada 100 ms.

**La barra se quedaba sin avisos toda la sesión.** Al arrancar se apunta una vez al servicio de avisos. Con la cola llena se
rendía a la primera ("sin servicio de avisos") y no volvía a probar: ni emergentes ni campana hasta reiniciar. Salió en un arranque
entero de PC el 2026-12-31, porque desde ese día `avisador` llena esa cola a propósito y la barra pidió justo entonces. Ahora espera
sitio 2 s como mucho, y mientras recoge lo que le manda el compositor, que echa a quien no lee. Si aun así no lo consigue, lo vuelve a
intentar: al segundo, a los 2, a los 4, y así hasta cada 30 s. Los ajustes que le dé el centro de control antes de apuntarse se los
pasa al servicio después. La espera no puede cruzarse con otra: `avisos` avisa a la barra sin esperar nunca, y el centro también.

## Los demás que se rendían a la primera (rama pedir-con-plazo)

De los 393 usos de `canal_escribir`, unos 60 pedían algo una vez y seguían como si nada si la cola estaba llena. Ahora esperan
sitio, 2 s como mucho: la barra y el panel al hablar con el centro, el centro con el fondo y con el sonido, `cambio`, el Workbench,
los instaladores, los controladores de red y los dominios al presentarse, la caja Amiga con el sonido, y los programas de C y de POSIX
al decir con qué código acaban.

**Esperar también puede parar cosas.** Mirado uno por uno:

- **Dos que se esperan.** La barra y el panel esperan al centro, así que el centro no los espera a ellos: si no caben los ajustes,
  quedan apuntados y se dan otra vez a los 0,5 s. Antes se perdían, y si era la configuración de la barra, el centro creía que la barra
  se había ido y no le daba ninguna más. `sesiones` tampoco espera a `inicio` al pedirle la caja Amiga: si no cabe, se la pide otra vez
  en la ronda siguiente.
- **Los que atienden a muchos.** `guardian` espera un cuarto de segundo como mucho. Su adiós al compositor no se puede perder (la ventana
  siguiente, que puede ser la de la contraseña, fallaría): si no cabe, se manda justo antes de la conexión siguiente. `sesiones`
  espera 0,2 s al decir a un servicio cómo se llama un programa; el aviso de memoria baja lo manda en un hilo aparte.
- **Los que hacen bien en no esperar.** Respuestas, timbres, avisos de un servicio a su cliente y las líneas del registro para otra
  máquina. Están en `tools/pedir_espera.txt`, cada grupo con su motivo.

Todas las esperas tienen plazo. Al vencer, cada uno hace lo que ya hacía si el servicio no contestaba: decirlo y seguir sin ello.

## La prueba

`cola-llena` (en las imágenes de prueba): 24 clientes, con el código de verdad de `sesiones`, piden a la vez a un servicio de
mentira que no lee hasta que todos han pedido. La cola se llena siempre. Con `canal_escribir` entran 8 de 24; con
`canal_pedir`, los 24. Además, la espera tiene fin si nadie lee, y si el servicio acaba se sabe enseguida.

También ahí: el adiós a un compositor parado vuelve antes de 1 s, y llega después, antes de la conexión siguiente. Sin dejarlo
apuntado no llega nunca (2 de 2); apuntado, 3 de 3.

Y `tools/pedir_espera.py`, al empezar `arranque-virt` y `arranque-x86` (antes, `pedir_espera.sh`, que solo miraba unas cuantas llaves
por su nombre y se dejó la barra). Parte de todos los usos de `canal_escribir`: el que no esté en la lista de los que hacen bien en no
esperar, falla. Y con todas las esperas hace el mapa de quién espera a quién (`--mapa`) y falla si hay una vuelta.

## Resultados

- Arranques cortos de PC, alternados: sin el arreglo, 3 de 20 con algún programa sin archivos; con él, 0 de 20.

Con la cola llena a propósito (`usuario/src/inundar.rs`: dos hilos mandan sin parar), en arranques cortos de PC (2026-12-31):

| Qué se pide | Sin el arreglo | Con el arreglo |
|---|---|---|
| Cerrar una conexión (`red-prueba`) | se pierde en 2 de 3 vueltas | en 0 de 51 |
| Mandar un aviso (`avisador`, 20 por vuelta) | contestados 1 de 80 | 80 de 80 |
| El panel, ver el estado del sonido (al arrancar) | se pierde en 2 de 6 vueltas | en 0 de 4 |
| La barra, apuntarse a los avisos y 20 pedidos más (2027-01-01) | mal en 3 de 4 vueltas | bien en 7 de 7 |

Lo de la barra lo prueba ella misma en las imágenes de prueba (la llave "barra-prueba"), en dos pasos. El primer intento va a un
servicio de mentira que no lee y con la cola llena: tiene que esperar sus 2 s, seguir viva y volver a intentarlo. Sin la espera eso
falla siempre (2 de 2). El segundo va al de verdad con la cola llena por `inundar`. Sin el segundo intento no se apunta nunca (2 de 2).

El eco de la red volvió siempre, con el arreglo y sin él, el peor a los 16 ms.

## Lo que falta

- **La red no conecta con nadie nuevo mientras se insiste a un equipo apagado** (visto el 2026-12-31 al probar esto; ya estaba en
  `main`). En los arranques cortos, 3 de unas 55 vueltas se quedaron en "no conecta con el eco del PC". Las tramas de una de ellas
  enseñan que DashOS solo pregunta por la dirección 10.0.2.53, una vez por segundo, y nunca por la del eco:

      1798745573.137735 ARP, Request who-has 10.0.2.53 tell 10.0.2.15
      1798745574.137684 ARP, Request who-has 10.0.2.53 tell 10.0.2.15
      (... así unos 40 s; 10.0.2.100, el eco, no sale)

  10.0.2.53 es el servidor de registro y de hora, que en esos arranques no existe. En los enteros sí está, y no pasa. Es de smoltcp
  0.14: tras preguntar por un equipo calla un segundo para todos (`iface/neighbor.rs`, `SILENT_TIME`), y quien insiste vuelve a
  adelantarse. Va en otra rama.
- De los que ahora esperan, solo la barra, el panel, los avisos, la red y el adiós se han probado con la cola llena a propósito. Los demás
  usan la misma función, probada en `cola-llena`, pero no uno por uno.
- El mapa solo mira la espera de sitio, no la de la respuesta. Y con la ventana de Ajustes abierta, lo que no cupo a la barra o al panel
  se les da al cerrarla.
- La caja Amiga conserva su propio bucle (`caja/pegamento/src/archivos.rs`), que reintenta con cualquier error.
- Un programa que llene la cola de `archivos` a propósito hace esperar 2 s a los demás por cada petición, en lugar de que
  fallen en el acto.
