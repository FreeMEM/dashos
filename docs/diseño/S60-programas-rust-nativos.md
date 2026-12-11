# S60: programas de escritorio en Rust, nativos (la suite Craft)

Lo pidió el usuario (2026-12-11): tener en DashOS "el photoshop, la suite de ofimática que imita a la de MS": la suite
Craft de storytold (github.com/storytold), primero en la caja Linux y como paquete de Hangar, y después nativa.

Sin decidir todavía: esto recoge lo visto y las preguntas.

## La suite

Más de 20 programas, cada uno en su repositorio, escritos desde cero en Rust, con licencia Apache-2.0 (o MIT):
PhotoCraft (fotos), WordCraft (textos), GridCraft (hoja de cálculo), DeckCraft (presentaciones), PdfCraft, VectorCraft,
LightCraft, DesignCraft, FilmCraft, SoundCraft, LoopCraft, CADCraft, AniCraft, TextureCraft, MaterialCraft, FigCraft
y EffectCraft; con bibliotecas comunes (`craft-libs`, `craft-fonts`, `craft-i18n`, `craft-extensions`) y su lanzador
(`craft-launcher`). Aparte, ArtCraft (creación con IA, Tauri: Rust y una web con React y three.js) y su versión en
egui, `artcraft-native`.

Mirado el 2026-12-11 en PhotoCraft, WordCraft y GridCraft (los demás, sin mirar):

- La interfaz, con egui y eframe 0.37 (bifurcaciones propias de egui y winit); los ficheros, con rfd.
- Publican paquetes de Linux firmados (AppImage, deb, rpm, Flatpak y el de Arch, `.pkg.tar.zst`), con la misma clave
  que ArtCraft. PhotoCraft 0.24.6 y WordCraft 0.21.0 con versión publicada; GridCraft y DeckCraft, solo nocturnas.
- El paquete de Arch pide `vulkan-icd-loader`: pintan con la GPU (wgpu). En la caja, sin GPU, con el Vulkan por
  software de Mesa (`vulkan-swrast`, que ya lleva el disco de la caja).
- Instalados ocupan mucho: PhotoCraft 446 MB y WordCraft 383 MB.

## Por pasos

1. **En la caja Linux** (bucle de uso, vuelta 4): instalar con pacman, abrir, mirar a 2560x1440 y apuntar lo que falle.
2. **En Hangar, aunque corran en la caja**: un programa de Linux que sale en Hangar como uno de DashOS, con su icono.
   Al instalarlo, Paq baja el paquete de la dirección del índice, comprueba su huella y lo pasa a la caja
   (`pacman -U`). Hoy Paq solo instala de Arch y Flathub por nombre (S48). Publicarlo en el servidor de Hangar, solo con
   el sí del usuario.
3. **Nativos**. Lo que hace falta, de abajo arriba:
   - Rust con `std` sobre el POSIX nativo (P6 de `docs/POSIX_LOOP.md`, sin empezar; P5, señales y `posix_spawn`,
     tampoco). Hilos, ficheros, red y hora ya están (P1 a P4).
   - La ventana: el compositor de DashOS habla Wayland. Con `libwayland-client` compilada sobre relibc, el winit de
     Wayland podría servir tal cual; si no, un winit propio para DashOS.
   - Pintar sin GPU: eframe pinta con glow (OpenGL) o wgpu. Sin GPU, un pintor de egui por software sobre el búfer de
     la ventana (hay crates que lo hacen; por elegir) o el Vulkan por software. Con la GPU de la Pi (V3D) o la del PC,
     más adelante.
   - Elegir ficheros: rfd por el selector de DashOS, no por GTK ni el portal de xdg.
   - El portapapeles y el arrastrar y soltar con el resto del escritorio.

   Hecho eso una vez, vale para toda la suite y para cualquier programa de egui (y, con poco más, de winit).

## Preguntas para el usuario

- ¿Paso 2 antes que el 3? (Propuesta: sí; es barato y la suite se ve en Hangar ya.)
- Para el paso 3, ¿se empieza por P6 (Rust con `std`) aunque P5 no esté?
- ¿Qué programas primero? (Propuesta: PhotoCraft, WordCraft, GridCraft y DeckCraft: el "Office" y el "Photoshop".)
