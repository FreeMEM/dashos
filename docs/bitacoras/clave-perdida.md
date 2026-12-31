# El código de recuperación que se perdía y el relanzado sin archivos (rama `clave-perdida`)

Son los pendientes 3 y 4 de `docs/bitacoras/guardado-pisado.md`.

## Los fallos

**3. Un servicio relanzado se quedaba sin archivos.** Cuando un servicio cae, `sesiones` manda su baja al servicio de
archivos, que olvida su alta. `inicio` lo relanza con las mismas llaves, pero no repetía su alta: archivos no lo conocía y
le decía que no (-12) para siempre. Le pasaba al explorador, al Workbench y a la barra. Además, lo que recibe un programa
del escritorio cuando entra una persona (sus raíces `Home:` y `RAM:`) no se le volvía a dar.

**4. La contraseña cambiaba y el código de recuperación se perdía.** `sesiones` esperaba 5 s a archivos. Cambiar la
contraseña con el código lleva dos cálculos lentos a propósito (Argon2) y varias escrituras: con el disco o la máquina
muy cargados, puede pasar de 5 s. Entonces `sesiones` decía que había fallado, pero archivos acababa el cambio: la
contraseña era ya la nueva, el código viejo no valía y el nuevo no lo había visto nadie. Lo mismo al crear una cuenta. Y
la respuesta que llegaba tarde se tomaba por la de la orden siguiente.

## El arreglo

**3.** `inicio`, al relanzar un servicio que es cliente de archivos, da otra vez su alta. Como la baja la manda `sesiones`
por su lado, puede llegar después del alta nueva y borrarla. Por eso las dos llevan ahora la **vez**: cuántas veces se ha
relanzado ese programa. Una baja de una vez anterior no cuenta. Y un alta de una vez nueva suelta la sesión del que cayó,
sin esperar a su baja. Si la persona del programa está dentro, `sesiones` le da de nuevo `Home:` y `RAM:`.

**4.** Lo que no se puede dejar a medias (hacer un volumen, cambiar su contraseña, quitarlo) se espera sin plazo, en
`sesiones` y en `guardian`. Si archivos se cae mientras tanto, su canal se cierra y es un error, no una espera sin fin. Las
demás órdenes siguen con 5 s; si una vence, el cliente apunta que se le debe una respuesta y la recoge antes de mandar
otra o de tocar la ventana.

Lo que cuesta: mientras archivos tarda, `sesiones` no atiende a nadie más. Ya era así, con un tope de 5 s.

## Las pruebas

- `caida`, el servicio de prueba que se cae a propósito, abre su sesión de archivos cada vez que arranca y busca un
  fichero suyo.
- `sesiones-tarde` hace de servicio de archivos: tarda 5,5 s en contestar, o se cae, y mira lo que dice el código de
  `sesiones`.

Con el código de antes fallan las dos: el relanzado recibe -12 las tres veces, y la respuesta tardía da el cambio por
fallido y sin código nuevo. Con el arreglo, todas bien.

De una vez, sin dejarlo en el código:

- Retrasando a propósito la baja 300 ms y haciendo que el relanzado espere 500 ms antes de abrir, la baja del que cayó
  llega después del alta nueva. Sin mirar la vez, uno de los tres relanzados se queda fuera (-12); mirándola, ninguno.
- En la imagen de usar de PC, con Ana dentro, el explorador se cae al abrir la papelera. El relanzado recibe `Home:` y
  `RAM:`, encuentra su papelera y abre `SYS:` y `RAM:`.

## Lo que falta

`RAM:` de una sesión se crea con el plazo de 5 s de siempre (`orden_ram`): con la máquina muy cargada, se puede entrar sin
`RAM:`. No se pierde nada guardado.
