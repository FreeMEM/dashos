# Insistir a un equipo apagado no deja sin red a los demás

## El fallo

Para hablar con un equipo de la red local hay que preguntar antes su dirección de tarjeta (ARP; en IPv6, NDP). smoltcp 0.14, tras
preguntar por uno, callaba un segundo **para todos**: `Cache::silent_until`, un solo reloj (`iface/neighbor.rs`). Si el equipo no
contesta, quien le insiste vuelve a preguntar justo al acabar ese segundo, y va siempre primero, porque los zócalos se miran en
orden. Los demás encuentran el silencio puesto otra vez, y no preguntan nunca.

Bastaba con un equipo apagado al que se hablara cada segundo: el registro por red (`Prefs/Network`, `syslog`) hacia un PC apagado, o
el servidor de hora. DashOS seguía con quien ya conocía y no conectaba con nadie nuevo.

Se vio el 2026-12-31 en arranques cortos de PC, donde 10.0.2.53 (registro y hora) no existe: 3 de unas 55 vueltas se quedaban en "no
conecta con el eco del PC". Las tramas de una (`filter-dump` de QEMU) solo llevan preguntas por 10.0.2.53, una por segundo. Según
quién preguntara primero, pasaba o no.

## El arreglo

El silencio es de cada equipo: `Cache::asked`, una tabla de por quién se ha preguntado y hasta cuándo callar por él. Por cada uno se
sigue preguntando una vez por segundo como mucho. Con 64 distintos en un segundo se calla para todos, como antes: así, quien mande
paquetes desde direcciones inventadas no nos hace llenar la red de preguntas. 64 son más que los zócalos del servicio (32 conexiones,
16 preguntas de nombres y unos pocos suyos), y cada zócalo pregunta una vez por segundo.

Hay que cambiarlo en la biblioteca: desde fuera no se toca ese reloj ni el orden de los zócalos. La copia está en
`third_party/smoltcp` (0BSD), y `usuario/Cargo.toml` la usa con `[patch.crates-io]`. Entró en dos commits: tal cual se publicó, y con
nuestro cambio. La 0.14.0 es la última publicada, y en su rama principal seguía igual el 2026-12-31. No se les ha avisado.

Qué lleva la copia, su suma y cómo quitarla cuando lo arreglen ellos: `third_party/smoltcp/DASHOS.md`.

## La prueba

- `third_party/smoltcp/tests/vecinos.rs`, en el PC, con una red de mentira y el reloj a mano: uno apagado y otro nuevo; 31 apagados y
  otro nuevo; una pregunta por segundo y equipo; y mil direcciones inventadas.
- `red-prueba`, en DashOS: dos zócalos insisten a equipos apagados, y conectar con otro por el que nadie había preguntado tarda menos
  de un segundo.

## Resultados

2026-12-31, con la copia sin tocar y con nuestro cambio:

| Prueba | Sin el cambio | Con el cambio |
|---|---|---|
| `vecinos.rs`, uno apagado y otro nuevo | en 10 s no lo llama nunca | en menos de 100 ms |
| `vecinos.rs`, 31 apagados y otro nuevo | en 10 s no lo llama nunca | en menos de 100 ms |
| `vecinos.rs`, una pregunta por segundo y equipo | falla: solo se pregunta por el primero | bien |
| `vecinos.rs`, mil direcciones inventadas | bien | bien: 64 preguntas como mucho en un segundo |
| `red-prueba`, en arranques cortos de PC | 10 s en conectar, 7 vueltas de 7 | al momento, 8 de 8 |

La primera versión de `red-prueba` esperaba 0,3 s antes de conectar, y sin el cambio pasó una vuelta de cuatro: a los que insisten aún no
les había tocado preguntar. Ahora espera 2 s.

### El router, que caduca cada minuto

smoltcp olvida la dirección de cada vecino a los 60 s si no le llega nada de esa misma dirección. La del router caduca aunque no pare
de haber tráfico por él, porque lo que llega trae la dirección del equipo de fuera. Es otro fallo conocido:
https://github.com/smoltcp-rs/smoltcp/issues/1282. En `vecinos.rs`, dos pruebas más (2027-01-01):

- **Con alguien insistiendo a un equipo apagado, al caducar el router.** Sin nuestro cambio no se vuelve a preguntar por él y no se
  llama a nadie de fuera: todo el mundo sin Internet, a la vez. Con el cambio, se le llama en menos de 100 ms.
- **Con tráfico seguido y nadie insistiendo.** Dos minutos mandando y recibiendo cada 10 ms: se pregunta por el router a los 0, 60 y
  120 s, y el parón más largo es de 20 ms, con 10 ms de cada paso. Es lo que tarda el router en contestar. No se pierde ningún
  datagrama y sale igual con el cambio y sin él. Si se perdiera esa pregunta o su respuesta, serían 1 s. No hace falta arreglarlo.

### La copia sin tocar da lo mismo que la publicada

Arranques enteros del commit que solo mete la copia (`8c938b2c`), 2026-12-31:

- PC: pasa entero, sin ningún MAL.
- ARM: pasan todas las líneas esperadas (las de red también), el disco, el registro por red y la captura. Falla el sonido: el tono de
  600 Hz suena al doble los primeros 18 ms. No es de aquí: `sonido/`, los programas y el kernel son los mismos que en main. El volumen
  va por la cola del servicio y las muestras por memoria compartida, y a veces las muestras se mezclan antes. Se arregla aparte.
- La primera vez, con el PC muy cargado (carga 56), fallaron los dos por plazos: comprobar el disco pasó de 10 s y el guion del Shell,
  de 240 s. Repetidos con carga 5, no.

### La batería entera con el cambio

Sobre `1ce7346a`, con `pedir-sitio` y Titán dentro, 2026-12-31, el PC tranquilo (carga media 6, máxima 11):

- ARM: pasa entero, sin ningún MAL.
- PC: la primera vez falla una línea que no es de la red; repetido solo ese arranque, pasa entero, sin ningún MAL. La barra pidió
  apuntarse a los avisos sin esperar sitio en la cola (`usuario/src/avisos_vista.rs`), justo mientras `avisador` la llenaba a
  propósito. Ya está en main; se arregla aparte.
- `red-prueba`, con dos equipos apagados insistiendo: el nuevo contesta en 1 ms como mucho, en PC y en ARM.
- Disco lento, NVMe en ARM y los 22 paquetes del PC: bien. SATA pasa, con las cuatro líneas MAL de main.

Sin probar: en la Pi 5, y con más de dos equipos apagados dentro de DashOS (con 31, solo en el PC, en `vecinos.rs`).
