# Repintar solo lo que cambia (kit y kit-c)

Rama `kit-sucio`, desde `main` (3d31a37). Encargo de jefe-dash, con el sí del usuario (2026-12-07): el kit iba lento al
desplazar y al componer en Tachyon. Cada cambio pequeño (el puntero sobre un botón, un texto de estado, un paso de la
rueda) repintaba la ventana entera y se la mandaba entera al compositor. Y `dash_ui_wait_event` no se podía despertar
desde otro hilo: Dash dependía del tic de 50 ms.

## Qué cambia

- **kit** (`controles.rs`): `Interfaz::dibujar_cambios` repinta solo lo cambiado y devuelve los rectángulos que cambiaron.
  Cuenta como cambiado:
  - lo que el árbol marca como sucio (un atributo nuevo);
  - el objeto que gana o pierde el puntero, la pulsación o el foco.

  Cada rectángulo lleva el margen de 20 px que pinta un objeto fuera de su sitio (sombra, anillo de foco). Hay dos
  casos que repintan todo:
  - Cambia el tamaño, el sitio de algún objeto, el tema, las esquinas o hay menús abiertos.
  - Lo cambiado pasa del 95 % de la ventana.

  Se juntan como mucho 8 rectángulos. Dentro de cada uno, el fondo no se borra si lo tapa entero un objeto opaco (la
  zona de dibujo).
  - `olvidar_dibujo` obliga a repintar todo la próxima vez (búfer nuevo).
  - `Clase::halo` y `Clase::opaco`: la zona (`mui_canvas`) no tiene margen y es opaca.
  - `Arbol::poner` ya no marca sucio por `CLIC`, `DOBLE`, `ENTRADA` ni `MOVIMIENTO`: son avisos al programa y no cambian el dibujo.
- **kit-c**: `pintar` usa `dibujar_cambios` y manda un `damage` por rectángulo. Si no cambió nada, no manda nada.
  `dash_ui_wait_event_until(ms)` espera un evento como mucho `ms` y devuelve 0 si se acaba el plazo. Con eso Dash
  despierta la espera cuando otro hilo le manda una señal.
- **guion de menús** (`tools/guion_menus.py`): en los pasos 5, 8 y 12, el clic en el borde izquierdo de la ventana de
  Dash iba a 300 px de su borde de arriba. Desde las medidas compactas (2026-12-04) la ventana mide 280 de alto y el
  clic caía fuera: la prueba fallaba también en `main`. Ahora va a media altura (`borde_dash`).

El compositor de DashOS ya hacía caso del `damage` del cliente (`MAX_DANOS`). No se toca.

## Medidas

### El kit solo, a 1920 × 1080

`cargo run --release --example medir_pintado`. Es una ventana como la de Tachyon: botones y un campo arriba, una zona
grande y una línea de estado. Se hacen 60 repintados por caso. "Todo" es como antes.

| Caso | Todo | Solo lo cambiado | Píxeles al compositor |
|---|---|---|---|
| Desplazar (la zona entera, cada paso) | 1,11 ms | 0,62 ms | 2,07 → 1,88 Mpx |
| El puntero de un botón a otro | 1,17 ms | 0,03 ms | 2,07 → 0,01 Mpx |
| Cambia el texto de estado | 1,09 ms | 0,02 ms | 2,07 → 0,10 Mpx |

Repartir el repintado entre varios núcleos no compensa. Repintar todo cuesta un milisegundo, y lo cambiado casi nada.

### Tachyon en Linux (1920 × 1200, el mismo guion de eventos)

Con los mismos 200 repintados, este es el tiempo de dibujar en el kit, el de enseñarlo (la textura de SDL) y los Mpx
enseñados:

| Guion | Dibujar | Enseñar | Mpx enseñados |
|---|---|---|---|
| La rueda en la página | 278 → 116 ms | 289 → 119 ms | 507 → 236 |
| El ratón que se mueve | 271 → 87 ms | 261 → 111 ms | 505 → 185 |

## Pruebas

- `cd kit && cargo test`: 115 bien. La nueva es `pruebas_cambios::repintar_solo_lo_cambiado_es_como_dibujarlo_todo`.
  Compara píxel a píxel el repintado parcial con uno entero, paso a paso:
  - puntero, clics, desplegable, menú, tabulador, teclas, rueda, texto, zona pintada;
  - el puntero dentro de la zona (no repinta nada);
  - el tema (repinta todo).

  Se probó a romper el margen de los daños, y la prueba lo detecta.
- `make arranque-virt-menus` (con el Dash de la rama `kit-sucio` en `DASH_DIR`): bien a 800 × 600, con todas sus
  capturas. A 1920 × 1080 pasan todos los pasos de la ventana de Dash (kit-c), hasta la rueda en "Largo". Luego el
  guion espera que el submenú de la barra se desplace, y a esa altura cabe entero: el guion es para 800 × 600.
- En Dash, `python3 tests/run_tests.py`: 876 de 876.
