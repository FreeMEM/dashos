# Bucle de uso: DashOS probado como lo usaría una persona

Lo pidió el usuario el 2026-12-11. Se prueba DashOS de x86 (la imagen de usar con la caja Linux) como un usuario:
programas nativos, de Amiga y de Linux; ficheros entre ellos; instalar con Hangar, Paq y pacman; ventanas, escritorios
y todas las opciones de Ajustes. Lo que chirría o falla se apunta en la bitácora y se arregla (rama propia, prueba, PR
y a main en cuanto pase).

## Cómo se prueba

La imagen: `make -C kernel x86-uso-imagen target/nvme-x86.img` y el disco de la caja Linux,
`DASHOS_CAJA_ARQ=x86_64 DASHOS_CAJA_APPS=1 python3 tools/caja_linux_invitado.py disco-x86 kernel/target/nvme-x86.img
kernel/target/disco-x86-linux.img`. Luego el guion de x86 en modo interactivo, sin ventana y con QMP:

```sh
mkfifo T
DISCO=$PWD/kernel/target/disco-x86-linux.img MEMORIA=4G INTERACTIVO=$PWD/T \
  python3 tools/guion_caja_x86.py CARPETA entrar
echo "lanza Hangar" > T; echo "captura 1-hangar" > T   # y se mira CARPETA/1-hangar.png
```

Se prueba a 2560x1440 (`PANTALLA=2560x1440`), la resolución de los monitores del usuario (lo pidió el 2026-12-11).

Los pasos, en la cabecera de `tools/guion_caja_x86.py`. Lo que dice el sistema, en `kernel/target/x86-uso/serie.txt`.
Cada captura se mira como la miraría quien lo usa: textos cortados, cosas solapadas, idioma mezclado, algo que no
responde, lo que tarda, lo que no se entiende. Y a nivel visual (lo pidió el usuario, 2026-12-11): que ningún control
quede tapado, cortado o fuera de la ventana, que nada salga raro (colores, bordes, sombras, alineación, letras), en
claro y en oscuro, con ventanas pequeñas y maximizadas.

## Lo que se puede hacer

Cada fila es una dimensión. Una combinación toma una cosa de varias filas (por ejemplo: "Amiga" × "abrir un fichero
de Linux" × "en el espacio 2" × "tema oscuro"). Con estas filas salen miles; cada vuelta prueba unas cuantas que no se
hayan probado y las apunta en la bitácora con su código (A1×F3×E2...).

### P. Programas

- P1 nativos: Shell, Hangar, Exchange, Ajustes (centro), explorador, Workbench, mezclador (Sonido), lanzador de la
  barra, selector de fondos, panel rápido, dock, avisos, monitor del sistema.
- P2 Amiga (caja Amiga): HippoPlayer, ProTracker, el Workbench de AmigaOS, Shell de AmigaOS, Hangar(68K), programas de
  Packages:Amiga instalados con Paq (amisnip, lupa, skinpatch...), demos y juegos de un ADF.
- P3 Linux (caja Linux): foot, Firefox, programas de GTK, los instalados con pacman.
- P4 Dash: programas con ventana de kit-c (titanforce, dash-ventana).

### A. Abrir y cerrar

- A1 desde el lanzador de la barra (buscar por nombre).
- A2 desde el dock (fijado y no fijado; clic, clic central, derecho).
- A3 desde el explorador o el Workbench (doble clic en el icono).
- A4 desde el Shell (la orden, con y sin RUN).
- A5 cerrar con la X de la barra de la ventana, con Super+Q o con el menú del dock; cerrar un programa colgado.
- A6 abrir dos veces el mismo programa.

### F. Ficheros

- F1 crear, renombrar, copiar, mover y borrar en el explorador (arrastrar, menús, teclas).
- F2 los mismos en el Shell (Copy, Rename, Delete, MakeDir, List).
- F3 de Home: a la caja Linux (~/Home) y al revés.
- F4 de Home: a la caja Amiga (sus volúmenes) y al revés.
- F5 abrir con su programa (un .mod en HippoPlayer, una imagen, un texto) desde cada caja.
- F6 RAM:, Work:, SYS: (solo lectura: que lo diga bien), Packages:.
- F7 arrastrar un fichero de una ventana de una caja a otra (S46).
- F8 copiar y pegar texto entre programas nativos, Amiga y Linux (portapapeles).

### I. Instalar

- I1 Hangar: buscar, instalar solo para mí, para todos (con la clave), quitar, actualizar; las tres vistas.
- I2 Paq desde el Shell: update, search, install, remove, upgrade, info; --home.
- I3 Amiga con Paq (Packages:Amiga) y que se vea y se abra en la caja Amiga.
- I4 Linux con pacman en foot (sudo con la clave de admin de DashOS) y que salga en el lanzador y el dock.
- I5 sin red, con la red cortada a medias, con un paquete que no existe.
- I6 los programas grandes de Linux, instalados con Paq o Hangar y usados un rato (lo pidió el usuario el 2026-12-11):
  LibreOffice, OBS, VS Code, GIMP, Thunderbird, Inkscape; que abran, que se vean bien a 2560x1440, abrir y guardar en
  `Home:`, y que salgan en el lanzador y el dock.
- I7 la suite Craft de storytold en la caja (S60): PhotoCraft, WordCraft, ArtCraft (de sus paquetes de Arch firmados);
  más adelante GridCraft y DeckCraft.

### V. Ventanas y escritorios

- V1 mover, redimensionar, maximizar, minimizar, cerrar (por la barra y los bordes).
- V2 mosaico (Super+Alt+T), ventanas nuevas en mosaico o flotantes.
- V3 espacios: Super+1..9, Super+Mayús+1..9 (llevar la ventana), con ventanas de cada caja.
- V4 traer al frente con clic, ClickToFront y AutoPoint (Exchange).
- V5 pantalla completa y ventanas Amiga ampliadas (1x, 2x, 3x).
- V6 dos pantallas (DASHOS-1 y DASHOS-2) y llevar ventanas de una a otra.

### S. Ajustes (centro de control), cada sección y cada opción

- S1 Permisos. S2 Seguridad. S3 Discos. S4 Pantallas. S5 Apariencia (claro/oscuro, acentos, paleta del fondo,
  aspecto de los programas de las cajas, escala Amiga, memoria Amiga, tope Linux, cursor y su tamaño).
- S6 Monitor del sistema. S7 Escritorio (fondos, paneles). S8 Acerca de. S9 Cuentas. S10 Barra. S11 Avisos.
- S12 Centro de control (panel rápido). S13 Dock (sitio, pantallas, estilo, esconderse, clic central). S14 Sonido.
- S15 Caja Amiga. S16 Ventanas. S17 Efectos.
- Cada opción: cambiarla, ver que se aplica en el acto, salir y entrar (que se guarda), y en la otra cuenta (Carla)
  que no se cuela.

### C. Iconos y tooltypes

- C1 los iconos del Workbench y del explorador (estilos de iconos, tamaños, de Amiga y nativos).
- C2 tooltypes de un .info (ProTracker con RTG=WINDOW, cambiar uno y que se aplique).
- C3 los iconos de los programas de Linux en el lanzador y el dock.

### U. Cuentas y sesiones

- U1 entrar como Ana y como Carla; bloquear y volver; cambiar de usuario con programas abiertos.
- U2 permisos que pregunta el guardián (red, ficheros) y sus respuestas.
- U3 apagar y reiniciar desde el panel.

### X. Estados que se cruzan con todo

- X1 tema claro / oscuro. X2 idioma inglés / castellano. X3 1920x1080 / 1280x720. X4 con mucha carga (Firefox y
  una demo Amiga a la vez). X5 con la caja Linux apagada o aún arrancando.

## Al final: el vídeo de la demo

Lo pidió el usuario el 2026-12-11, para cuando el bucle deje el sistema fino. Un vídeo para presentar DashOS que haga
que la gente quiera instalarlo ("traer el software de Amiga a 2026 como se merece"): música electrónica épica, letras
grandes que entran con destellos y efectos, ritmo de demo. Lo que enseña:

- programas y juegos Amiga de Coffin (`~/Descargas/Telegram Desktop/coffin_r65_32GB.7z.*`, fuera de git);
- programas de Linux (VS Code, LibreOffice, Firefox) y de DashOS (Forja, Hangar, el Shell, Ajustes);
- el Shell con la potencia de zsh y oh-my-zsh (en la caja Linux);
- los temas claro y oscuro, las animaciones y efectos de las ventanas, los escritorios;
- lo que se configura del escritorio (dock, barra, paneles, fondos, cursores, efectos);
- que funciona en x86 y en ARM.

Antes de hacerlo: la música tiene que poderse usar (con licencia libre o hecha por nosotros), y se pregunta al usuario
antes de bajar nada y antes de publicar el vídeo.

## Bitácora

Una línea por vuelta: la fecha, lo que se probó (con sus códigos), lo que chirrió y qué se hizo.

- 2026-12-11. A1×P1 (Hangar): salía sin barra de ventana, sin moverse ni cerrarse; Exchange igual. Arreglado (#186):
  piden la barra del compositor, como el Shell.
- 2026-12-11, vuelta 1 (rama uso-1). Probado: A1×P1 (Shell, Hangar, Ajustes), A1×P3 (foot), A2×P2 (HippoPlayer),
  F2+F3 (fichero del Shell a Linux y al revés), I1 (Hangar, Amiga), V3 (HippoPlayer al espacio 2), A5 (Super+Q),
  S5×X1 (modo oscuro en el acto). Arreglado:
  - abrir algo desde el lanzador con otra ventana delante dejaba el teclado en la de detrás (lo tecleado en el
    lanzador contaba como escribir en otro programa; `wayland/src/escena.rs`, con su prueba). Solo la barra: lo
    tecleado en `guardian` sigue contando (si no, la prueba del desplegable de `arranque-x86` fallaba);
  - en el dock, los programas de las cajas (fijados o no) no llevaban el punto de abierto ni el latido al abrirse;
  - la terminal de Linux se abría en `~/Home`, donde no se puede escribir: ahora en `~/Home/Linux`;
  - el lanzador ofrecía el Hangar de 68k (decidido en S47 que no);
  - la barra se quedaba en UTC a ratos (pedía la zona antes de que el servicio de archivos contestara);
  - Hangar instalaba los Amiga "solo para mí" de serie, y Paq no sabe: ahora van para todos, con la clave;
  - Hangar enseñaba 4 programas Amiga que no se podían instalar: eran `.lha` con una dirección que no lo dice (las que
    se suben a Hangar). Ahora se esconden los que no tienen copia `.paq`/`.tar.gz`; hoy son todos los del índice
    Amiga de Hangar.
  Pendiente (apuntado, no arreglado):
  - `Work:` sigue en el panel de discos, el explorador y `SYS:` (S47, tarea 3, por hacer);
  - los programas de DashOS no tienen icono (la inicial en el dock y el lanzador);
  - los tamaños: el explorador cuenta en MB de 1000 ("120.5 MB") y el panel de discos en los de 1024 ("115 MB"), y
    el panel del escritorio usa coma decimal aunque el sistema esté en inglés;
  - las carpetas de Linux (`Documentos`, `Imágenes`...) en castellano, las de `Home:` en inglés;
  - Hangar (el servidor, sesión de Dash "hangar-sistema"): las direcciones de bajada deberían llevar el nombre del
    fichero, para saber su formato;
  - `List` de `SYS:` (solo lectura) enseña `---rwed` en todo.
- 2026-12-11, vuelta 2 (rama uso-2), a 2560x1440. Lo contó el usuario: Tachyon no encaja en su ventana, sus botones
  salen mal, no carga https://freemem.space y no se cierra; en HippoPlayer, los botones del selector de ficheros salen
  mal. Arreglado:
  - a 2560x1440 no se podía entrar: la pantalla de entrada (14,7 MB) no cabía en el tope de `guardian` (32 MB) ni la
    del compositor en el suyo (16). Los topes de lo que pinta a pantalla entera (compositor, `guardian`, fondo,
    explorador) llegan ahora a 4K (`usuario/src/bin/inicio.rs`); un tope no aparta memoria;
  - `tools/qemu_x86_a_mano.sh`: la VGA de virtio-vga tiene 8 MB y OVMF no da más de 1920x1080; para más, la VGA de
    siempre con 32 MB;
  - la caja Amiga escribía siempre con el teclado de EE. UU.: con uno español, "https://" salía "https>&&" (por eso
    Tachyon no cargaba nada). Ahora usa la distribución que manda el compositor, con las tablas del kit (es, us, gb,
    de, fr; `caja/intuition/src/teclado.rs`, su prueba en `tests/distribucion.rs`);
  - los botones de reqtools (el selector de HippoPlayer) salían "C lear" y ". info": escribe la etiqueta en dos trozos
    para subrayar la tecla rápida, y con la letra de DashOS, más estrecha que topaz, quedaba un hueco. Los trozos
    seguidos se juntan, con la fila de debajo, donde reqtools pinta la raya (si no, la raya se quedaba donde estaba en
    topaz; `caja/intuition/src/lienzo.rs` y `nitido.rs`).
  Visto y no arreglado:
  - Tachyon abre su propia pantalla (`pantalla=si` en sus preferencias) y DashOS enseña la pantalla entera como una
    ventana, con la de Tachyon dentro. La caja de Linux ya saca sueltas las ventanas de una pantalla propia
    (`pantallas_sueltas`); en DashOS, por decidir con el usuario;
  - los iconos de la barra de Tachyon (`iconos/*.iff`, con Dtpic.mui) no se ven: botones vacíos. Sin mirar aún;
  - HippoPlayer se cae al abrirlo después de haber abierto y cerrado Tachyon (excepción 4 y luego 2); abierto el
    primero, va bien;
  - con la letra de DashOS, la tilde de las mayúsculas (Ñ) se corta en los campos de texto Amiga;
  - los acentos (teclas muertas) aún no componen en la caja: "´" y "a" dan "´a";
  - la casilla del contador del selector de reqtools ("0") sale descolocada;
  - el `keymap` que da `AskKeyMapDefault` se hace al empezar la caja, aún con la distribución de EE. UU.
- 2026-12-11, vuelta 3 (rama uso-3), Ajustes a 2560x1440, sección a sección, en claro. Ningún control cortado ni
  tapado. Arreglado:
  - los números salían siempre con coma decimal ("12,3 %", "778,2 MB") aunque el sistema estuviera en inglés. El
    separador sale ahora del idioma (`kit::textos::decimal`, MSG_97 del catálogo del kit): lo usan el monitor, el
    panel del escritorio, la barra y Ajustes;
  - Pantallas decía "Refresh rate: 60,000 Hz", que en inglés se lee sesenta mil: ahora "60 Hz" (o "59.95 Hz");
  - Centro de control: "1 columns" pasa a "1 column";
  - Barra, Dock y Avisos decían "as in DMS" en su descripción: nadie sabe qué es DMS. Quitado.
  - lo contó el usuario: los controles salían muy juntos; con las medidas compactas una fila de ajustes medía 30 y
    su interruptor 32, así que los de filas seguidas se tocaban. Las listas de ajustes llevan ahora filas de 44
    (`kit/src/controles.rs`, `fila_de`).
  Visto y no arreglado:
  - la ventana de Ajustes abre a 720x500 también en 2560x1440: se ve pequeña, y la lista de secciones no cabe sin
    desplazar (sobran Ventanas y Efectos, abajo);
  - el orden de las secciones es el de cuando se fueron añadiendo (Permisos, Seguridad, Discos... Acerca de, Cuentas,
    Barra...): pide agruparlas (sistema, apariencia y escritorio, cuentas, cajas);
  - el monitor enseña los nombres internos de los procesos ("fondo", "explorador", "wallpapers", "imagen").
  - lo contó el usuario: el selector de reqtools (HippoPlayer) se ve de Amiga, gris y con relieve. Idea: con "aspecto
    DashOS", los colores básicos de la pantalla con los del tema, y los botones y campos de Intuition pintados como
    los de DashOS (no solo los de GadTools).
- 2026-12-11, vuelta 4 (rama uso-4): programas de Linux grandes en la caja, a 2560x1440. Lo pidió el usuario: la suite
  Craft (S60), LibreOffice, OBS, VS Code, GIMP, Thunderbird, Inkscape..., "que funcione fino, bien integrado
  visualmente". Visto con PhotoCraft, WordCraft y ArtCraft (sus paquetes de Arch firmados, `pacman -U`):
  - WordCraft, bien. Los tres salen solos en el lanzador de DashOS tras instalarlos.
  - PhotoCraft: la franja del menú, vacía, y los iconos de las herramientas no salen.
  - ArtCraft (Tauri, WebKitGTK): la ventana sale vacía y transparente; con `WEBKIT_DISABLE_DMABUF_RENDERER=1` pinta,
    pero se queda congelada a media animación. Y dos barras de título: la de GTK y la suya.
  - GTK 3 no usa xdg-decoration (el compositor lo da; GTK 4, Qt y foot lo usan): para quitar su barra propia y poner el
    marco de DashOS hace falta `org_kde_kwin_server_decoration`, el que entiende GTK 3.
  - el gancho de pacman dice "Avisando a DashOS de los paquetes" en castellano con el sistema en inglés.
  - el guion de pruebas no teclea `|`, `{` ni `}` en foot.
  Plan: (1) WebKitGTK sin DMA-BUF en la caja de serie y su repintado; (2) `org_kde_kwin_server_decoration`; (3) los
  colores, el cursor y la letra de DashOS en GTK y Qt (claro y oscuro); (4) PhotoCraft; (5) los programas grandes con
  Paq.
  Hecho en la vuelta:
  - WebKitGTK, de serie en la caja sin DMA-BUF y sin su modo de composición: ArtCraft pinta entero y sigue pintando al
    perder el foco.
  - `org_kde_kwin_server_decoration` en el compositor (con su prueba): GTK 3 pide la barra de DashOS y la tiene. Los
    que llevan su cabecera (gtk3-demo, la de Tauri de ArtCraft) piden la suya, como en KDE.
  - El agente del aspecto (S26) entra en la caja de x86, uno por persona (lo lanza `dashos-como`): GTK 3, Qt (Qt
    Designer) y foot salen con los colores de la paleta del fondo y la letra de DashOS. Ya no pisa la configuración
    de la persona (`foot.ini`, `settings.ini`, sus claves de GSettings).
  - El gancho de pacman, en inglés.
  Visto, sin arreglar:
  - Subir una ventana con un clic, a veces no: dos veces, pulsar en el título de foot (tapado por ArtCraft o Qt) le
    dio el teclado sin subirlo; y un clic dentro de Qt Designer no lo subió encima de foot. Luego, en los mismos
    sitios, sí. La lógica del compositor sí lo hace (prueba `la_barra_sube_la_ventana`): falta dar con el caso.
  - ArtCraft lleva sus botones de ventana dentro de la página, además de la cabecera de GTK.
  - El cambio a oscuro con programas de Linux abiertos, sin mirar.
- 2026-12-12, vuelta 5 (rama uso-5): instalar programas de Linux grandes desde Hangar, como una persona. GIMP: buscarlo,
  instalarlo (con la clave de administrador) y abrirlo desde el lanzador.
  - Hangar no buscaba en Linux: "gimp" daba "Nothing matches". Ahora busca también en Arch y en Flathub (en el hilo de
    Paq, lo último tecleado tras una pausa), los enseña debajo con su origen e instala con `paq install --linux` o
    `--flathub`. La ficha dice que pide la clave de un administrador.
  - La caja Linux, a veces, no escuchaba nunca a DashOS: pedía escuchar antes de que `inicio` la diera de alta en
    `sesiones`, que decía que no, y no lo volvía a pedir. Sin eso no llegaban a Linux ni los programas del dock ni las
    búsquedas de Paq y Hangar. Ahora lo pide otra vez durante unos 10 s.
  - El lanzador no encontraba GIMP por "gimp": su nombre es "Programa de manipulación de imágenes de GNU". Ahora los de
    Linux se buscan también por el nombre de su `.desktop` (con su prueba).
  - GIMP 3.2 abre con la barra de DashOS (GTK 3, por el protocolo de KDE) y su tema oscuro propio.
  Visto, sin arreglar:
  - Los nombres de los programas de Linux salen siempre en castellano (el agente toma `Name[es]`), también con DashOS en
    inglés: la caja no sabe el idioma de DashOS.
  - En el lanzador, la fila "Buscar ... en los archivos" y "Home y lo de dentro", en castellano con DashOS en inglés.
  - Hangar: la lista enseña 8 filas y deja media ventana vacía; buscar "gimp" da 48 resultados, casi todos
    `gimp-help-*`. Lo instalado en Linux se lee al abrirlo: si la caja aún arranca, sale 0 hasta pulsar Refresh.
  - `paq search` en el Shell: los repositorios de DashOS no se leen por falta de permiso de red.
- 2026-12-12, vuelta 6 (rama uso-6): lo visto en la 5.
  - Los programas de Linux, con su nombre y su comentario en el idioma de DashOS: la caja manda los de serie del
    `.desktop` y, aparte, los de castellano; el lanzador y el explorador eligen. Visto en inglés (Firefox, "Fast and
    private browser"); en castellano, solo con la prueba del lanzador.
  - La fila "Buscar ... en los archivos" del lanzador ya salía en el idioma de DashOS (la barra la traduce al
    pintarla): no era un fallo.
  - Hangar: la lista crece con la ventana (16 filas a su tamaño; toda la ventana, maximizada), y los paquetes de idioma
    (`gimp-help-*`, `*-i18n-*`...) no salen salvo que se busquen: "gimp" da 16 resultados que valen en vez de 48.
  Visto, sin arreglar:
  - Hangar, a su tamaño: una versión larga ("0.4.5+gimp3rc1") pisa el final del nombre.
- 2026-12-12, vuelta 7 (rama uso-7): pasar a oscuro y a claro desde el panel rápido con Firefox y foot abiertos.
  - DashOS, la barra de DashOS de las ventanas de Linux y la de Firefox cambian al momento. foot se quedaba claro (lee
    `foot.ini` solo al abrirse): ahora el agente del aspecto le manda SIGUSR1 u SIGUSR2, que lo pasan a sus colores
    oscuros o claros. Visto en los dos sentidos.
  - El panel rápido no se cerraba ni con Esc ni con un clic fuera: solo con su botón. Ahora un clic fuera lo cierra,
    como un menú (con su prueba).
  Visto, sin arreglar:
  - La página de inicio de Firefox ("Firefox en DashOS") se queda clara en oscuro.
  - Esc no cierra el panel rápido.
  - El guion de pruebas espera las ventanas de Linux por su nombre de programa ("Firefox"), y su título es otro.
- 2026-12-12, vuelta 8 (rama uso-8): lo visto en la 6 y la 7.
  - Esc cierra el panel rápido: abierto, se lleva el teclado (como el de GNOME) y, al cerrarse, vuelve a la ventana
    de antes (visto con foot: se escribe en ella sin un clic).
  - Hangar: una versión de más de 10 letras sale recortada en la lista ("0.4.5+gim…"); entera, en la ficha.
- 2026-12-12, vuelta 9 (rama uso-9): instalar Inkscape desde Hangar y abrirlo.
  - Buscar "inkscape" da 3 resultados (Arch, Flathub y un paquete de TeX); se instala con la clave de administrador en
    unos 2 minutos, y abre desde el lanzador: la bienvenida y luego Inkscape 1.4.4 con la barra de DashOS.
  - Con la lista más alta de la vuelta 6, lo que dice Paq al instalar (plan, la clave, "Done...") se salía por abajo.
    Ahora deja sitio para unas cinco líneas (visto instalando potrace).
  Visto, sin arreglar:
  - Inkscape no toma el tema de GTK de DashOS (lleva el suyo, gris con la pestaña azul de Adwaita).
  - Hangar, abajo, cuenta solo lo de DashOS ("Installed: 0") aunque haya programas de Linux instalados.
- 2026-12-12, vuelta 10 (rama uso-10): Hangar cuenta también lo de la caja Linux ("Installed: 0, and 2 in the Linux
  box"), con su texto en el catálogo.
- 2026-12-12, vuelta 11 (rama uso-11): escritorios con ventanas de las dos cajas (V3) y portapapeles (F8).
  - V3: HippoPlayer (Amiga) al escritorio 2 y foot (Linux) al 3 con Super+Mayús+N; Super+N cambia y cada una sale en
    el suyo, con el teclado.
  - F8: los campos de texto del kit no sabían copiar ni pegar, y Ctrl+V escribía una "v". Ahora Ctrl+C, Ctrl+X y Ctrl+V
    en un campo avisan al programa, que lo pasa al portapapeles de Wayland; Hangar es el primero que lo usa. Visto en
    los dos sentidos con foot: copiado en foot, pegado en el buscador de Hangar (y busca); copiado en Hangar, pegado
    en foot.
  - En los programas de Linux no salían las letras con AltGr ("@", "#", "\", "{", "[", "|"): el compositor mandaba
    Alt derecho como Alt (Mod1), y en los mapas con AltGr es Mod5. Ahora sí (visto en foot), salvo con el mapa de
    EE. UU., donde sigue siendo Alt.
  Visto, sin arreglar:
  - El explorador, Ajustes y el lanzador aún no usan el portapapeles en sus campos.
- 2026-12-12, vuelta 12 (rama uso-12): portapapeles en el explorador (F8).
  - El camino, la búsqueda, el cuadro de renombrar y los campos de Propiedades del explorador ya copian, cortan y pegan
    con el portapapeles de Wayland (Ctrl+C, Ctrl+X, Ctrl+V; sin nada marcado se copia toda la línea). Visto con foot en
    los dos sentidos: "Documents" copiado en foot y pegado en la búsqueda, que busca; "Linux" copiado en la búsqueda y
    pegado en foot. La línea de texto pasa a `explorador/logica.rs`, con su prueba en el PC.
  Visto, sin arreglar:
  - En el lanzador no está el explorador: "files" (o "archivos") e Intro buscan esa palabra en los archivos en vez de
    abrir el programa.
  - Ajustes y el buscador del lanzador aún no usan el portapapeles.
- 2026-12-12, vuelta 13 (rama uso-13): el explorador en el lanzador.
  - El explorador no está en `Programs/` (va siempre en marcha), así que el lanzador no lo tenía, y el favorito fijado
    en la barra de tareas no lo abría sin ventanas. Ahora sale en el lanzador con su nombre traducido ("Archivos") y
    también se encuentra por "files", "archivos" o "explorador". Se abre con `BUSCAR_ARCHIVOS` sin texto: una ventana
    en `Home:` (o una pestaña, si ya no caben más ventanas). Visto: "files" e Intro abren Files en Home.
- 2026-12-12, vuelta 14 (rama uso-14): LibreOffice desde Hangar (P3).
  - "libreoffice" en Hangar, instalar `libreoffice-fresh` (Arch) con la clave de administrador: unos 4 minutos. Abre
    desde el lanzador (con Base, Calc, Draw, Impress, Math y Writer, cada uno con su icono). Writer: escribir y guardar
    `carta.odt` en Documents, con el cuadro de guardar de GTK y el tema de DashOS.
  - Arreglado: el paquete principal salía quinto, detrás de `libcdr` (que solo lo nombra en su descripción). Lo hallado
    en Linux va ahora por lo que casa: el nombre exacto, lo que empieza así (lo más corto antes), lo que lo lleva dentro
    y lo que solo lo dice la descripción (`ordenes/src/hangar_orden.rs`, con su prueba).
  - Arreglado: tras instalar, Hangar elegía la primera fila (otro paquete, sin instalar) en vez de lo instalado: al
    volver a buscar en Linux la lista se queda sin lo de Linux un momento. Ahora se recupera. Visto con
    `libreoffice-extension-texmaths`.
  - Arreglado: las carpetas de usuario de Linux (las de xdg) eran "Documentos", "Música", "Imágenes" y "Vídeos" junto a
    "Downloads": ahora "Documents", "Music", "Pictures" y "Videos", como el resto del Home (S53); las de antes las
    muda `sesiones` al entrar (`cajones_ingles.rs`, sin probar a mano: el disco de prueba es nuevo).
  Visto, sin arreglar:
  - En el cuadro de guardar de GTK, las filas del lateral sin elegir parecen desactivadas (gris claro, poco contraste).
  - LibreOffice usa su letra (DejaVu), más grande que la de DashOS.
  - La ficha de una aplicación de Flathub se titula con su identificador ("org.libreoffice.LibreOffice").
  - En Hangar, la lista cambia de ancho según lo largo de la ficha.
- 2026-12-12, vuelta 15 (rama uso-15): lo visto en la vuelta 14.
  - Arreglado: en los cuadros de abrir y guardar de GTK 3 (LibreOffice, Firefox), el lateral salía gris claro, como
    desactivado. Era el `:backdrop` de Adwaita (el gris es justo la mitad entre su texto y su fondo): el compositor
    mandaba el primer `configure` sin el estado "activa" y nunca otro, así que GTK 3 creía que ninguna ventana estaba
    activa. Ahora, al recibir o perder el teclado, la ventana recibe un `configure` con su tamaño de antes y el estado
    que toca (con su prueba en `tests_linux.rs`). Visto en Firefox: el lateral, con su color, y la ventana de detrás,
    como inactiva.
  - Arreglado: la ficha de una aplicación de Flathub se titula con su nombre ("LibreOffice") y no con su identificador.
  Visto: en Firefox, una raya gris vertical a la izquierda de la página: es el borde de su barra lateral nueva (con su
  botón arriba a la izquierda), de Firefox y no de DashOS.
- 2026-12-12, vuelta 16 (rama uso-16): Thunderbird desde Hangar (P3).
  - "thunderbird" en Hangar: el de Arch primero y el de Flathub detrás. Se instala con la clave de administrador en
    unos 3 minutos, y "thunder" e Intro en el lanzador lo abren con su asistente de la primera vez.
  - Arreglado: el asistente proponía "DashOS" como nombre completo: el usuario de Linux de cada persona se creaba con
    ese nombre para todas. Ahora lleva el de la persona ("Ana"), y los ya creados se corrigen al entrar
    (`dashos-persona`). Visto con `getent passwd ana`.
- 2026-12-12, vuelta 17 (rama uso-17): el portapapeles en el buscador del lanzador.
  - Arreglado: Ctrl+V no hacía nada en el buscador del lanzador. Ahora pega lo del portapapeles donde acaba lo
    escrito. La barra ya usaba los números de objeto 60 a 67 (los monitores), así que el portapapeles acepta otra base
    (`Portapapeles::con_base`). Visto: "gimp" copiado en Hangar con Ctrl+C, y "han" más Ctrl+V da "hangimp".
  - En la caja Linux no hay `wl-copy` (wl-clipboard) para copiar desde la terminal.
- 2026-12-12, vuelta 18 (rama uso-18): lo visto antes en Hangar.
  - Arreglado: la lista de Hangar cambiaba de ancho al elegir otra fila. El kit da a la lista y a la ficha su mínimo y
    reparte lo que sobra a medias, y el mínimo de la ficha cambiaba: el desplegable "Where" se oculta en lo de Linux
    y Amiga, y el título no se partía. Ahora el kit tiene `Hijo::Minimo(obj, hijo)` (un grupo al menos tan ancho
    como un objeto, aunque esté oculto; con su prueba), la ficha lo usa con "Where" y el título se parte en líneas.
    Como la lista quedaba más estrecha, Hangar se abre con 1080 de ancho (antes 920). Visto: el borde de la lista,
    en el mismo sitio con "gimp" y con "Resynthesizer" elegidos.
  - Sin hacer: Ctrl+V en Ajustes. Solo tiene un campo de texto (el nombre de una cuenta nueva).
- 2026-12-12, vuelta 19 (rama uso-19): DashOS en oscuro con el fondo zafiro (el aspecto que prefiere el usuario).
  - Hangar, la barra y el panel del monitor se ven bien en oscuro.
  - Arreglado: una vez, el panel de los discos (`workbench`) salió vacío, solo con su título. Pide la tabla de nombres
    a `sesiones` al arrancar, y esa vez no traía volúmenes ("volúmenes de su tabla de nombres: :"); no la volvía a
    pedir. Ahora la pide otra vez cada 5 s mientras no haya volúmenes (como mucho 24 veces). En la sesión siguiente
    la tabla llegó llena a la primera: el panel sale bien, pero el reintento no se vio funcionar.
  - El centro de control (el panel de Super+A), mosaico a mosaico (lo pidió el usuario: "no funciona bien"). Van:
    el volumen (un clic en el medio, 47 %), el detalle de la red (estado y dirección) y el de la salida de sonido,
    el modo oscuro (claro y vuelta; lo siguen la barra, el explorador y la caja Amiga), Bluetooth ("aún no"), el menú
    de apagar, bloquear y desbloquear con la clave, el modo de edición y el botón de Ajustes (abre "Control center").
  - Arreglado: en el modo de edición, la píldora de botones (antes, después, quitar) iba dentro del mosaico, arriba a
    la izquierda, y tapaba el icono de los pequeños (ajustes, candado, apagar, el lápiz) y la caja del icono de los
    demás. Ahora asoma por el borde de arriba, a caballo del hueco entre filas, y se pinta tras todos los mosaicos.
  - Arreglado: el detalle de la salida decía "Plays through Altavoces" y "Caja Linux" con el sistema en inglés. La
    salida del servicio de sonido se llama "Speakers", los nombres de `nombre_visible` van en inglés, y el panel y el
    mezclador los traducen con `kit::textos::nombre_de_sonido` (catálogo del kit, 98 y 99).
  - Arreglado: Ajustes se abría a 720x540 también a 2560x1440: no se veían las categorías "Windows" ni "Effects", y la
    lista de mosaicos solo enseñaba 6 filas. Ahora, si la pantalla es de 1600x1000 o más y nadie la ha cambiado de
    tamaño, crece a 1000x720 al saber la pantalla (en las pruebas de 800x600 sigue igual).
  - Para probar sin pisar una sesión abierta a mano: `CARPETA_X86=target/x86-uso-2` en `tools/qemu_x86_a_mano.sh` y
    en `tools/guion_caja_x86.py`.
  Visto, sin arreglar:
  - El menú de apagar no tiene cómo volver a los mosaicos (solo Esc, que cierra el panel).
  - "Running programs" sale como "aún no" (en DMS, los programas abiertos). La disposición es la de shiva: va solo en
    su fila, con el lápiz encima.
- 2026-12-12, vuelta 20 (rama uso-20): Ajustes, categoría a categoría (las 17), a 2560x1440 en oscuro.
  - Arreglado: "settings" en el lanzador no encontraba Ajustes (buscaba en los archivos y abría el explorador). Ahora
    Ajustes está en el lanzador ("Settings"; también por "ajustes", "preferences", "configuración"...) y abre
    Apariencia por el canal "centro" de la barra; con su prueba en `lanzador_lista.rs`.
  - Arreglado: Permisos y Seguridad enseñaban nombres internos ("caja-linux · maquinas", "service maquinas · done").
    Ahora, el nombre visible del programa y la frase del permiso de `permisos_texto` ("Linux box · start virtual
    machines (the Linux box)"); el catálogo de Ajustes lleva esas frases (`permisos_texto.rs` en `programas.txt`).
  - Arreglado: Acerca de ponía la coma decimal con el sistema en inglés ("1017,2 MB") y "caja-linux" entre los que
    más memoria gastan. Ahora, el separador del idioma y "Linux box" / "Amiga box".
  - Arreglado: Avisos decía "top-center" (el nombre del fichero) y Ventanas "1/3, 1/2 y 2/3" (en castellano). Ahora,
    "top center" y "1/3, 1/2 and 2/3", traducidos en el catálogo.
  Visto, sin arreglar:
  - Apariencia: los fondos salen como una lista de nombres ("Wallpaper: zafiro-amanecer.png"), sin miniaturas; el
    acento negro (mono) casi no se ve sobre el fondo oscuro.
  - Monitor del sistema: los procesos con su nombre interno (centro, fondo, explorador, workbench...).
  - Discos: solo el del sistema (115 MB), no Home: ni Work:.
- 2026-12-12, vuelta 21 (rama uso-21): el panel rápido y Apariencia otra vez.
  - Arreglado (grave): Ajustes abierto directamente en Apariencia (el lanzador, "abrir apariencia") marcaba "Light
    mode", violeta y 64 MB con el escritorio en oscuro: los controles solo se ponían al cambiar de categoría, y Guardar
    habría dejado el tema de fábrica. Ahora se ponen al abrir y cuando el tema cambia desde fuera (el panel).
  - Arreglado: el menú de apagar del panel no tenía cómo volver a los mosaicos; ahora tiene "Back".
  - Arreglado: el acento Monocromo (negro) no se veía sobre el fondo oscuro; las muestras llevan un filo fino.
  - Arreglado: el Monitor del sistema (en Ajustes y en el escritorio) y "Top memory users" decían "centro", "fondo",
    "explorador"...; ahora "Settings", "Desktop wallpaper", "Files"... (`kit::textos::nombre_de_programa`).
  Visto, sin arreglar: "Running programs" sigue sin hacer nada; los fondos de Apariencia, sin miniaturas.
- 2026-12-12, vuelta 22 (rama uso-22): el menú de programas por secciones (el usuario no lo encontraba), fondos y
  "Running programs".
  - El menú tipo KDE (Kickoff, S51) existe: Ajustes > Bar, el botón "Menu: in the center". Arreglado: el botón dice
    ahora "App menu: centered" / "App menu: by sections, like KDE". El "Estilo del escritorio" de S51 (KDE, Windows)
    sigue sin hacer.
  - Arreglado: en el menú, los programas de Amiga caían en Utilidades (AmigaAMP, AMines, AmiMineSweeper, PhotoCraft)
    y no salía Juegos; ahora van a Sonido, Juegos y Gráficos, y Hangar a Sistema (con su prueba).
  - Arreglado: la línea de debajo de cada programa era su ruta ("AmigaOS:Apps/AMines12/", "Programs/Hangar"); ahora
    "Amiga program" / "DashOS program" (los de Linux, su descripción).
  - Arreglado: el selector de fondos era la última fila de una lista de veinte nombres; Apariencia tiene, debajo de
    la lista de fondos, "Choose wallpaper…", que lo abre. (Debajo y creado tras la lista: el kit sigue con Tab el orden de creación; antes cambiaba las cuentas de Tab con
    que la prueba de arranque llega a la lista, el paso de Ajustes se atascaba y fallaba otro, el desplegable de
    `ajustes`. Su marca no puede empezar por "ap-": esas las toma Apariencia como filas.)
  - Arreglado: el mosaico "Running programs" del panel no hacía nada; abre Ajustes > Monitor del sistema.
  Visto, sin arreglar: el menú por secciones no tiene abajo la persona ni los botones de apagar (los dice S51).
- 2026-12-12, vuelta 23 (rama uso-23): el pie del menú por secciones (S51 lo pedía y no estaba).
  - Hecho: abajo, quién está delante (su inicial y su nombre) y cuántos programas se ven; a la derecha, bloquear,
    cerrar sesión, reiniciar y apagar, como el panel rápido. Sale la línea de las teclas, que ocupaba ese sitio.
  - Bloquear va al compositor (`dashos_tema_v1.bloquear`), que ahora lo deja pedir también a la barra: por `sesiones`
    contestaba -2 (la barra no corre como la persona). Probado: el candado del menú pone la pantalla de bloqueo. Los
    otros tres botones, sin probar a mano (apagarían la máquina de prueba): usan el mismo pedido que el panel.
- 2026-12-12, vuelta 24 (rama uso-24): comprobar pendientes de Linux, sin cambios de código.
  - Firefox con DashOS en oscuro: sus barras salen oscuras (el tema de GTK del agente de aspecto); la página de
    prueba es clara porque no tiene estilo oscuro. Bien.
  - Pasar a claro desde el panel con Firefox abierto: Firefox cambia en el acto, con el escritorio. Bien (era "el
    cambio a oscuro con programas de Linux abiertos, sin mirar", de la vuelta 4).
  - Subir una ventana con un clic: Ajustes encima de Firefox, un clic en Firefox lo sube. Bien esta vez; el fallo de
    la vuelta 4 (a veces no) sigue sin reproducirse.
- 2026-12-12, vuelta 25 (rama uso-25): el estilo del escritorio de S51, de una vez (el usuario buscaba "la barra
  tipo KDE" y no la encontraba).
  - Hecho: en Ajustes > Bar, "Desktop style: KDE / DashOS". KDE pone la primera barra abajo con esquinas rectas, el
    menú por secciones y apaga el dock (iría encima de la barra); DashOS lo deja como de serie y enciende el dock.
    Probado a 2560x1440: la barra baja, el dock se apaga y el menú por secciones se abre encima de la barra de abajo,
    con su pie. Prueba nueva en `barra_config.rs`.
  - El estilo Windows de S51 (barra de tareas con las ventanas abiertas) queda fuera: falta el widget de ventanas.
- 2026-12-12, vuelta 26 (rama uso-26): `paq search` en el Shell (visto sin arreglar en la vuelta 5).
  - Ya pregunta por el permiso de red al Shell, pero el diálogo de permisos no atendía al ratón: un clic en "Yes" no
    hacía nada y, a los 30 s, contaba como "no". Ahora un clic en una respuesta la da (no en el primer segundo, como
    las letras; en una tanda, no, porque lleva nombre y contraseña). Los sitios de los botones salen de una función
    que usan el pintado y el ratón. Probado: clic en "Yes", el Shell tiene la red y `paq search tetris` da lo de Arch
    y Flathub.
- 2026-12-12, vuelta 27 (rama uso-27): los puntos de los escritorios de la barra no decían si un escritorio tiene
  ventanas: uno con ventanas iba al 30 % y uno vacío al 16 % (como DMS), y en la barra oscura no se distinguían.
  - Ahora: el que se ve, en el color primario; uno con ventanas, relleno al 60 %; uno vacío, solo su borde; con el
    ratón encima, al 80 %. Probado: Ajustes al escritorio 3 con Super+Mayús+3, y el 3 sale relleno y el 2 hueco.
  - `limpiar.sh` no existe en el repositorio: el disco va al 64 %, sin limpiar nada.
