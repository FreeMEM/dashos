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
clientes de `archivos` y de `imagen`, y los que abren el disco (`archivos` y `comprobador`).

La caja Linux, con el disco, igual (`disco_caja.rs`): a ella la cola llena le salía como un error de su disco.

También las altas y bajas que `sesiones` manda a `archivos`: con la cola llena se perdían sin decir nada.

**Que no se esperen dos entre sí.** Se espera solo hacia abajo: los programas a `imagen` y a `archivos`;
`sesiones`, `imagen` y `comprobador` a `archivos`; `archivos`, `comprobador` y la caja Linux al disco. Los servicios siguen contestando y avisando
con `canal_escribir`, que no espera nunca. Mirado envío por envío el 2026-12-31.

## La prueba

`cola-llena` (en las imágenes de prueba): 24 clientes, con el código de verdad de `sesiones`, piden a la vez a un servicio de
mentira que no lee hasta que todos han pedido. La cola se llena siempre. Con `canal_escribir` entran 8 de 24; con
`canal_pedir`, los 24. Además, la espera tiene fin si nadie lee, y si el servicio acaba se sabe enseguida.

## Resultados

- Arranques cortos de PC, alternados: sin el arreglo, 3 de 20 con algún programa sin archivos; con él, 0 de 20.

## Lo que falta

- Los que piden a `sesiones` hacen lo mismo que hacían los de `archivos`: a la primera cola llena, se rinden. No se ha visto
  fallar.
- La caja Amiga conserva su propio bucle (`caja/pegamento/src/archivos.rs`), que reintenta con cualquier error.
- Un programa que llene la cola de `archivos` a propósito hace esperar 2 s a los demás por cada petición, en lugar de que
  fallen en el acto.
