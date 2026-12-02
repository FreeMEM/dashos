# Bitácora: capturas con programas nativos, de Amiga y de Linux a la vez (rama `capturas-mezcla`)

Hecho en la rama `capturas-mezcla`, copia de `fusion-fondo` (7baf481c); unido a main en la limpieza del 2026-12-02. Lo pidió el usuario para enseñar en un grupo de Telegram
cómo va DashOS: "si pudieses poner alguna captura con programas de Amiga y de Linux y falsos nativos mezclados estaría
bien". Después aclaró que "falsos nativos" no era comparar el aspecto original con el de DashOS, sino mezclar en el
mismo escritorio programas nativos de DashOS, de la caja Amiga y de la caja Linux. Las cajas van con el aspecto que
traen de serie (los programas de las cajas "como DashOS"). No se ha cambiado nada del sistema: solo un guion nuevo,
`tools/capturas_mezcla.py`.

## Cómo se hacen

1. `cd kernel && DEMO_FPS=0.5 DASHOS_PREFS="fondo_de=<fondo.png>;apariencia=oscuro fondo" make demo DEMO_GUION=no
   DEMO_PANTALLA=1920x1080 DEMO_PROGRAMAS="Tachyon=...:iconos:Forja=..."`: la imagen de la demo a 1920x1080, con el
   AmigaOS del usuario, Tachyon y Forja (sin la Calculator, que no arranca) y el fondo del usuario (Lofi Chill Room2
   de su DMS, pasado a PNG de 256 colores, solo en el disco de la prueba). La primera vez deja QEMU en marcha; se para
   con `tools/demo.py orden DIR quit`.
2. `tools/capturas_mezcla.py DIR SALIDA`: arranca esa imagen otra vez (`tools/demo.py grabar --guion no`) y la maneja
   como una persona. Entra como Ana; abre el explorador (doble clic en SYS del Workbench) y el monitor del sistema (la
   píldora de la CPU y "Abrir el monitor del sistema"); lanza Firefox, foot y GTK 4 en la terminal de la caja Linux;
   abre el Shell y pone el perfil del usuario (`Ajuste tema oscuro`, `Ajuste DMS SYS:Prefs/Presets/DMS/shiva.json
   GUARDAR`); lo coloca todo con Super y arrastrar; y, cuando la caja Amiga saca Tachyon, Forja, GadTools y ReAction,
   coloca cada una y captura la pantalla con el dock a la vista (`screendump` por el monitor de QEMU).

Nada de lo capturado va a git: van a `~/recuperar/geosian-7d/capturas-mezcla/`.

## Lo que hubo que resolver en el guion

- **La ventana de Tachyon dura unos 20 s** (la caja de las capturas da 30 s a cada programa del usuario, contando la
  carga). Encogerla y luego moverla no daba tiempo. La zona de la caja Amiga es la esquina de abajo a la derecha:
  las ventanas grandes (Tachyon, Forja) salen pegadas a ella y basta un tirón de su esquina de arriba a la izquierda
  (la franja de 6 px de fuera de la barra de DashOS). MUI se reacomoda al tamaño nuevo.
- **Las preguntas de la guardia** (los virus de laboratorio de la caja, de 50 s a 150 s tras arrancar, la de
  `actualiza.exe` tres veces) se llevan el teclado. Lo tecleado entonces se pierde, y una "e" o una "s" contestaría
  ("sí, solo esta vez" salió en las primeras vueltas). El guion teclea letra a letra mirando antes si hay pregunta, y
  si la hay repite la orden. Un clic del guion en otra ventana le quita el teclado a la pregunta: entonces la "n" cae
  en otro sitio y la pregunta se queda 30 s. La guardia del guion se lo devuelve (clic en su título) y repite la "n".
- **La terminal de la caja Linux** no lee hasta su login automático, y un clic en ella puede caer en una ventana de
  la caja Amiga que acaba de salir encima: se trae antes con el dock.
- **Traer una ventana con el dock**: el icono `i` está en `x de la capa + 29 + 44 * (1 + i)` (iconos de 40, relleno y
  separación de 4, el lanzador primero). La burbuja del dock también sale como "capa de dock": el cuerpo es la que va
  pegada abajo.
- **Leer la salida serie entera en cada letra** hacía que una orden tardara medio minuto: se lee solo lo nuevo.
- **La ventana Amiga y el compositor**: la caja dice el tamaño y la escala; el compositor, el sitio (a veces antes);
  se casan por el tamaño.

## Visto de paso (no es del guion, no lo he tocado)

- **Una sombra gris del dock escondido**: con el dock escondido queda abajo en el centro una mancha gris redondeada
  (su sombra), también encima de las ventanas. Con el dock a la vista no se nota; en las capturas sale el dock.
- `[centro] Escritorio/centro-control: no se entiende (Repetido); se queda el que había`, al poner el perfil de
  shiva con `Ajuste DMS`.
- Al apretar varias veces en el monitor o en zonas vacías, una vez se abrió `panel` y la guardia preguntó si podía
  sonar (se contestó que no). No sé qué clic lo lanzó.
- La caja Amiga con `CAJA_INTERACTIVA` espera para siempre a que alguien pulse "Vale" en el requester del error de
  Dash (ya apuntado en la bitácora de la demo).

## Pendiente

- Que la caja Amiga se pueda usar en la imagen de usar sin su batería de pruebas (lo mismo que dice la demo): hoy las
  capturas dependen del ritmo de la batería y la ventana de Tachyon dura unos 20 s.
