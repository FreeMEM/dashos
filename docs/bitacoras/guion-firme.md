# Bitácora: `make arranque-virt` firme con la máquina cargada (guion-firme)

Rama `guion-firme`, sacada de `revision` (0df01800). El encargo: dos fallos que salen a ratos con la máquina cargada,
"[guardian] cuentas-2: la lista de la entrada: [\"Ana\", \"Carla\"], primer arranque false: MAL"
(`~/recuperar/geosian-7d/salida_av_lista_entrada.txt`) y "FALTA: [ajustes] el campo dice: DashOSa"
(`salida_av_dashosa.txt`); arreglarlos de raíz y blindar los pasos del guion con la misma forma.

## 2026-11-18

### La lista de la entrada: `guardian` daba por acabado un Shell que seguía

No era una carrera entre el guion de QEMU y la prueba: la comprobación está en `guardian` (`prueba_cuentas`), que la
hace cuando acaba el Shell que lanzó con `S:Prueba-Shell` (el que crea a Berta). En la salida, "Shell nativo: lanza
System/Shell como Ana: 0, acaba: true" sale justo tras "baja de espera (proceso 65848)", y el mismo Shell (65544)
sigue después: crea a Berta 180 líneas más abajo y acaba al final de la prueba ("baja de Shell (proceso 65544)").

La causa, en `vivo` de `guardian`: lee la lista de `PROCESOS` de `sesiones` por páginas de 7 contadas desde una ficha.
Entre una página y la siguiente la lista cambia (el guion del Shell lanza una orden tras otra, y cada una acaba): si
acaba un proceso que va antes, los de detrás se corren un sitio y el que estaba el primero de la página siguiente pasa a
la ya leída: no sale en ninguna. Y si `sesiones` no contestaba en 3 s (la máquina cargada), también "acabó". Las dos
cosas dan "acabado" a un proceso vivo.

El arreglo, en un módulo común sin nada de DashOS (`usuario/src/procesos_paginas.rs`, `sigue`): las páginas se solapan
en una ficha (la siguiente empieza en la última de la anterior); si esa ficha no es la primera de la siguiente, la lista
cambió por delante y se vuelve a empezar (hasta 6 vueltas). La lista va en el orden de los huecos de `sesiones`, que no
cambia mientras un proceso vive: si la ficha de unión sigue en su sitio, lo de detrás está entero en las páginas
siguientes. Sin respuesta, o sin una vuelta limpia, "no se sabe" (`None`), y quien espera a que acabe sigue esperando
(con su plazo de siempre). Lo usan `guardian` (`vivo`, para el Shell, la espía de U6, `RAM:` y el panel impostor) y
`prueba_encierro` (`espera`), que tenía la misma lectura. Pruebas en el PC (`make prueba`): quieta, uno que acaba por
delante entre páginas (y la lectura de antes, que lo pierde), 4000 ráfagas al azar de procesos que nacen y acaban sin
dar nunca por acabado al vivo ni por vivo al que no está, sin respuesta, y un `sesiones` que miente sobre cuántas van.

Así la lista se lee después de que el Shell cree a Berta, que es lo que pedía el encargo, sin tocar la comprobación.

### "el campo dice: DashOSa": no era una "a" de fondo en el campo

La "a" en el campo de Ajustes es lo que se espera ("DashOSa", de las "a" de fondo). En `salida_av_dashosa.txt` el campo
no cambió nunca: no hay ninguna línea "el campo dice". Lo que pasó:

1. El selector del hostil ("Abrir"): las flechas no le llegaron todas y entró en C/Prefs en vez de en C/Privado.
2. El de elegir carpeta salió tarde (más de los 15 s que el guion lo espera parado). En ese hueco corrió el paso de la
   ventana Amiga, que pulsó en ella ("arrastre ... acaba en (136, 216)") y se llevó el teclado ("[barra] título: 68K ·
   Ventana Amiga"). Las flechas y el Intro del selector, mandados a ciegas, le llegaron a la ventana Amiga.
3. El selector se quedó esperando ("entra en C/Privado" no salía) y su reintento, un Intro cada 4 s, siguió a ciegas.
   Cuando el teclado acabó en Ajustes, esos Intro le llegaron a su campo: "[ajustes] el texto dice: Nombre guardado".
4. Mientras, el paso de Ajustes no corre (espera a que acabe el selector), así que no le dio el teclado ni le llegó la
   "a"; el selector se rindió al minuto ("nadie eligió en un minuto") y lo demás ya fue tarde.

La forma de fondo es la de firefox-firme: pasos que mandan teclas sin saber quién tiene el teclado. El "aDashOS" que vio
firefox-firme encaja igual (un Inicio de otro paso en el campo de Ajustes, y luego la "a").

### Lo que se cambia en el guion (`tools/prueba_uefi.sh`)

- **Teclas con destino** (`mandar(..., para=título)`): solo salen si la barra dice que esa ventana tiene el teclado
  (`teclado_en`: el último "[barra] título: "); si no, se retienen (con `GUION_TRAZA`, "RETENIDO (el teclado lo tiene
  ...)") y `mandar` devuelve False. El paso no sigue: trae su ventana delante y repite.
- **El selector del hostil**: antes de sus teclas, `traer_selector` (si la barra no dice "Abrir" o "Elegir carpeta", un
  clic en su cabecera, alternando la derecha y la izquierda, y espera a que lo diga); todas sus teclas con `para`; en
  elegir carpeta, Inicio antes de las flechas (la fila de partida, siempre la primera), y el reintento la secuencia
  entera, no solo Intro.
- **Paso escribiendo** (`escribiendo`): mientras el selector está en marcha (de "Abrir" a la carpeta elegida, también los
  15 s de esperarla y 45 más), lo de fondo no manda el clic ni la "a" (le llegarían a él, o el clic a su Cancelar).
- **Ajustes**: sus teclas (la "a" del campo, Super+Arriba, Super+Abajo), solo con la barra diciendo "Ajustes" tras su
  clic (hasta 3 s); si no, otra vuelta (hasta tres). La "a" del campo la manda este paso: antes era la de fondo, que
  le llegaba cuando tocara.
- **El centro de control**: sus teclas con `para="Centro de control"`; si se retienen, el paso no avanza (el clic que ya
  tenía de cuentas-2 lo trae delante y se repite). Si en 20 s no lo recupera (maximizado, ese clic ya no se da), se
  mandan como antes: el guion no se queda parado.
- **guarda**: el borrado del nombre, el nombre otra vez y el Fin e Intro de abrir, con `para` ("Guardar como", "Abrir").

### Otra de la misma familia, en la vuelta base: el sitio del selector de antes

La primera vuelta sin cambios falló en "FALTA: [selector] el usuario guarda C/informe.txt (nuevo)". El clic en
"Guardar" de la segunda ventana de `guarda` cayó en (650, 556), y el botón estaba en (426, 556): el guion leyó dónde está
la ventana del selector antes de que el compositor lo dijera ("botón Guardar" lo dice el selector, y "ventana de
selector en (40, 72)" el compositor, dos líneas después) y usó el sitio de la primera ventana de `guarda`, ya cerrada
(264, 72). Es la forma del primer fallo (mirar algo que otro aún no ha dicho). Ahora todos los sitios del selector se
leen solo de lo dicho tras su última "ventana de ... en pantalla" (`selector_aqui`): si el compositor aún no lo dijo, se
espera a otra vuelta. Lo usan `guarda`, el selector del hostil y el de `dash-ventana`.

### Pasadas

(se completa abajo)
