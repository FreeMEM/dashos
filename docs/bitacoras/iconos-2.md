# Iconos 2: aplicaciones en tres estilos

Rama `iconos-2`, desde `iconos` (9f515832). Encargo del usuario: "Hay que crear muchos más tipos de iconos, de todos
los tipos de aplicaciones [...], por lo menos tres diseños de cada", elegibles en Ajustes. Diseño en
`docs/diseño/S37-iconos.md`, apartado 2b.

## Diseño en tres frases

Cada aplicación es una línea `app` de `kit/iconos/aplicaciones.iconos` con su categoría, su familia de color y un
emblema (Material Symbol) por estilo, y da tres iconos sobre la baldosa de cada estilo. Los estilos son formas con
`@b` y `@c` (volumen y biselado al modo del Workbench 2), que cambian también carpetas y hojas; el elegido va en la
clave `estilo` de `Escritorio/iconos` (Ajustes > Apariencia > Estilo de iconos, de serie A). Lo de B y C (definiciones
y 131 emblemas, comprimidos con zlib) solo se lee y se descomprime al elegir B o C.

## Hecho

- 73 tipos de aplicación en 9 categorías, 219 iconos: oficina (procesador de textos, hoja de cálculo, presentaciones,
  base de datos, autoedición, notas, lector PDF, calendario, contactos, calculadora, traductor), diseño (vectorial,
  pintura, retoque, 3D, CAD, interfaces, tipografías, visor de imágenes, escáner), programación (IDE, editor de
  texto, terminal, control de versiones, compilador, depurador, editor hexadecimal), internet (navegador, correo,
  mensajería, videollamada, descargas, torrents, mapas, tiempo, noticias, red, cortafuegos, VPN), multimedia
  (música, vídeo, edición de audio y de vídeo, grabación, cámara, radio, juegos, emulador), discos (discos y
  particiones, comprobar, reparar, copiar, imagen de disco, borrado seguro, copias de seguridad, compresor, gestor de
  ficheros), sistema (monitor, ajustes, paquetes, tienda, impresoras, reloj, usuarios, registros, ayuda,
  accesibilidad), seguridad (contraseñas, cifrado, seguridad) y cajas (Amiga, Linux, máquina virtual).
- Formas de los estilos B y C para la baldosa, la carpeta (en C, un cajón con tirador) y la hoja.
- `coleccion.rs`: `Estilo`, `app`, `forma X@b`, `emblema ... sombra`, `categoria=`, variantes por estilo,
  `Iconos::poner_estilo`. `freedesktop.rs`: `estilo_de` y `texto_de_estilo`.
- Ajustes: fila "Estilo de iconos: A (tonal)" tras los fondos; Intro pasa a la siguiente y lo guarda en `ENV:` y
  `ENVARC:`. Explorador: lee el estilo al prepararse; los programas conocidos (shell, explorador, centro, paq,
  hangar, firefox...) llevan el icono de su tipo de aplicación.
- `tools/iconos_material.py`: lee también `aplicaciones.iconos`; los emblemas que solo usan B y C van aparte,
  comprimidos (`kit/iconos/emblemas-bc.z`); un lleno que aún está en el formato viejo de Material (caja de 24) se
  cambia por el de contorno. Cambiados tres emblemas que venían en ese formato (auto_fix_high, auto_awesome,
  photo_filter).
- Hojas de comparación en `~/recuperar/geosian-7d/iconos-2-capturas/` (una por categoría y otra de carpetas y
  ficheros; en `acento-verde/`, las mismas con otro acento): `cargo run --release --example iconos_estilos`.

## Pruebas

- `cargo test` del kit: 97 bien (5 nuevas): cada aplicación en los tres estilos, a 16, 24, 48 y 72, en claro, oscuro y
  azul, con tinta y con los tres dibujos distintos; los estilos cambian carpetas y hojas y lo que no tiene variante
  sale en A; nueve aplicaciones malas (sin c=, emblema que no existe, nombre con @, clave de más, familia, repetida,
  forma con estilo desconocido) y sin baldosa del estilo; el estilo en el texto (con el tema al lado, sin pisarse); los
  emblemas comprimidos (todos se pintan; vacío, basura y cortado no tumban).
- `make prueba` BIEN; `arranque-virt` BIEN a la primera (con el reinicio); `arranque-virt-escritorio`, `-shell` y
  `-menus` BIEN (capturas de menús en `iconos-2-capturas/pruebas-menus/`). Ninguna línea esperada cambia; la fila
  nueva de Ajustes va al final de Apariencia (tras los fondos) y el guion no se entera.

## Lo medido

- Explorador (texto y datos de solo lectura): 774 628 → 845 108 bytes (+70 KB sobre `iconos`): 22 KB de emblemas
  del estilo A, 20 KB de emblemas de B y C comprimidos, 12 KB de `aplicaciones.iconos` y el código. Sin comprimir lo de
  B y C eran +115 KB. Centro +1,7 KB; los demás programas, igual. `kernel8-virt.img`: 9 810 104 → 9 867 448 (+56 KB).
- Memoria en `arranque-virt` (estilo A): 68,1 MB en total (68,0 en `iconos`); el explorador, 1,1 MB (1,0). Con B o C,
  además, los 67 KB de emblemas descomprimidos y las 146 definiciones de más.
- La hoja de todo (73 tipos × 3 estilos × 4 tamaños × 2 temas) deja la caché en 416 KB, por debajo del tope de 512.

## Decisiones (pendientes del usuario)

- Qué tres estilos: A tonal, B volumen, C biselado (Workbench 2). Son una propuesta; mirar las hojas.
- Familias de color por tipo (oficina y documentos en primario, imagen y sonido en terciario, PDF y vídeo en error...).
  La secundaria sale grisácea (es la de Material); si se quiere más color, se cambian en `aplicaciones.iconos`.
- En C, la carpeta es un cajón con tirador (los "cajones" del Amiga).
- Los volúmenes dibujados enteros (USB, SD, óptico, disquete, RAM, papelera) no cambian con el estilo.

## Lo que queda y lo que no se ha comprobado

- Elegir B o C dentro de DashOS no lo prueba el guion: está probado en el PC (pruebas del kit y hojas), no en QEMU. Un
  cambio de estilo se ve al volver a abrir el explorador.
- El lanzador de la barra sigue con las iniciales: no usa aún los iconos de aplicación.
- Unir con `iconos-cajas`: los dos tocan `usuario/src/explorador/iconos.rs`.
