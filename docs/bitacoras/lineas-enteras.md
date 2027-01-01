# Las líneas largas de la consola, enteras (rama `lineas-enteras`, 1/1/2027)

## El fallo

`arranque-x86` falló una vez: faltaba "[ajustes] el desplegable dice: Destello". El guion de la prueba busca en la salida
dónde está la carpeta DeCarla, en una línea del explorador de 490 letras. Esa vez salió partida, con una del compositor en
medio. No la encontró, se quedó en ese paso y siguió tecleando en el buscador hasta el final.

`println!` juntaba 256 bytes y los mandaba; el kernel tomaba como mucho 256 por llamada. Una línea más larga iba en varias
llamadas, y entre dos podía escribir otro programa. En un arranque entero salen 38 líneas así; la más larga, del explorador,
622 bytes.

## El arreglo

- El kernel toma hasta 1024 bytes por llamada desde que la consola es un servicio: solo los copia al registro. Antes, mientras
  escribe él directo al puerto serie, siguen siendo 256 (a 115200 baudios, unos 22 ms con las interrupciones paradas).
- `Linea` (`usuario/src/lib.rs`) junta 1024. `println!` llama a una función aparte, `imprimir_linea`: el búfer ocupa pila
  solo mientras escribe, y no en cada función que tenga un `println!`.
- La caja Amiga tiene su propia `Linea` (`caja/pegamento`): también 1024.
- Una línea de más de 1024 bytes aún puede salir partida. No hay ninguna.

## La prueba

`lineas-a` y `lineas-b` (`usuario/src/lineas.rs`) escriben a la misma hora 40 líneas de 600 letras cada uno.
`tools/lineas_enteras.py` mira que estén las 80, enteras, y que vayan mezcladas: si no coincidieron, falla, porque no se ha
probado nada. Así falló la primera versión: `inicio` espera a que acabe un programa sin llaves, e iban uno detrás de otro.

En cinco arranques cortos de PC sin el cambio, mal los cinco (de 46 a 80 líneas partidas de 80). Con él, bien los cinco.
