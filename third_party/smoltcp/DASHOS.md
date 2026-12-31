# smoltcp en DashOS

Copia de smoltcp **0.14.0**, la publicada en crates.io. Licencia 0BSD (`LICENSE-0BSD.txt`).

- Suma SHA-256 del paquete (`smoltcp-0.14.0.crate`): `b6f8b28ad56c6e35524a37dd492af5d1a47e31e1a4d175cd12f89c075f01980f`.
- Quitado, porque aquí no se compila: `benches/`, `examples/`, `tests/`, `utils/`, `.github/`, `ci.sh`, `gen_config.py`,
  `CONTRIBUTING.txt`, `CHANGELOG.md`, `.gitignore`, `.cargo_vcs_info.json`, `Cargo.lock` y `Cargo.toml.orig`; y de `Cargo.toml`, las entradas de los ejemplos, las medidas y esa prueba.
- Quién la usa: el servicio de red (`usuario/src/bin/red.rs`), por el `[patch.crates-io]` de `usuario/Cargo.toml`.

## Nuestro cambio

Insistir a un equipo apagado dejaba sin conectar con equipos nuevos a todos los demás: tras preguntar por uno, smoltcp callaba un
segundo para todos. Ahora calla un segundo por cada uno. La tabla es fija, de 64 direcciones, y con ella llena no se pregunta por
nadie hasta que una caduca: no crece, y no salen más de 64 preguntas por segundo. Por qué y cómo se vio, en
`docs/bitacoras/red-vecinos.md`.

- `src/iface/neighbor.rs`: `Cache::asked` en vez de `silent_until`, `lookup`, `limit_rate`, y dos pruebas.
- `src/iface/interface/mod.rs`: la llamada a `limit_rate` dice por quién se ha preguntado.
- `tests/vecinos.rs`: la prueba, con su entrada en `Cargo.toml` y un `Cargo.lock` para que use siempre las mismas bibliotecas.
- `.gitignore`: nuestro, por lo que compilan las pruebas.

Para comprobar que lo demás es lo publicado: bajar el paquete, mirar su suma, abrirlo y `diff -r` con esta carpeta.

## Quitarlo cuando lo arreglen ellos

Ya lo conocen (visto el 2027-01-01): el fallo es https://github.com/smoltcp-rs/smoltcp/issues/1209 y el arreglo, sin unir todavía,
https://github.com/smoltcp-rs/smoltcp/pull/1246. No es igual que el nuestro: el suyo solo recuerda la última dirección por la que se
preguntó, y el nuestro, las 64 últimas. Con el suyo, quien mande paquetes desde muchas direcciones inventadas nos hace llenar la red de
preguntas: probado ese día, `direcciones_inventadas_no_llenan_la_red` falla (1.000 preguntas en un segundo) y las otras cinco pasan.
Antes de cambiar, esa tiene que pasar con su versión.

1. Mirar que su versión nueva ya no calla para todos, y que `tests/vecinos.rs` pasa entera con ella.
2. En `usuario/Cargo.toml`, quitar el `[patch.crates-io]` y poner la versión nueva en `smoltcp`.
3. `cargo update -p smoltcp` en `usuario/`, y borrar esta carpeta y su línea en `kernel/Makefile`.
4. Pasar la prueba de red: `red-prueba` lo comprueba también dentro de DashOS.

Para pasar a una versión nueva que aún falle: copiarla aquí, quitar lo de arriba y volver a poner nuestro cambio.
