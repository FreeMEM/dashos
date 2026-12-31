# smoltcp en DashOS

Copia de smoltcp **0.14.0**, la publicada en crates.io. Licencia 0BSD (`LICENSE-0BSD.txt`).

- Suma SHA-256 del paquete (`smoltcp-0.14.0.crate`): `b6f8b28ad56c6e35524a37dd492af5d1a47e31e1a4d175cd12f89c075f01980f`.
- Quitado, porque aquí no se compila: `benches/`, `examples/`, `tests/`, `utils/`, `.github/`, `ci.sh`, `gen_config.py`,
  `CONTRIBUTING.txt`, `CHANGELOG.md`, `.gitignore`, `.cargo_vcs_info.json`, `Cargo.lock` y `Cargo.toml.orig`; y de `Cargo.toml`, las entradas de los ejemplos, las medidas y esa prueba.
- Quién la usa: el servicio de red (`usuario/src/bin/red.rs`), por el `[patch.crates-io]` de `usuario/Cargo.toml`.

Para comprobar que lo demás es lo publicado: bajar el paquete, mirar su suma, abrirlo y `diff -r` con esta carpeta.
