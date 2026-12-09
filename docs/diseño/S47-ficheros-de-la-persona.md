# S47. Los ficheros, vistos desde la persona

Lo pidió el usuario el 2026-12-05: con tres cajas (DashOS, Amiga y Linux) no se entendía cómo se organizan los
ficheros ("Si yo que soy informático no lo entiendo..."). Primero se hizo un inventario de lo que hay; después, este
modelo, que el usuario aprobó con cuatro decisiones el mismo día. Es diseño: aún no hay código. Inventario y dibujos, en
el artefacto "DashOS: los ficheros de las tres cajas" (páginas "Lo que hay hoy" y "Modelo simple").

Cambia partes de S4b (los volúmenes visibles), de S7 y de la decisión "como en ChromeOS" (dónde ve Linux los ficheros)
y de S46 (adónde llega lo que se arrastra). Donde choquen, manda este.

## Lo que había (inventario del 2026-12-05)

1. "Amiga" eran dos sitios: en el lateral del explorador, los ficheros del AmigaOS (`SYS:Amiga/AmigaOS`); escrito como
   `Amiga:` o `Caja:`, lo que guarda la caja Amiga (`Estado/Servicios/caja-amiga`).
2. "Linux" en el lateral era la lista de programas, no ficheros. Lo que guarda Linux no se veía desde DashOS.
3. `SYS:` era el disco de DashOS también dentro del Amiga; el AmigaOS se llamaba `AmigaOS:`.
4. Lo que guardan las cajas no estaba en `Home:` y era común: la caja Amiga arranca siempre con el usuario 1000 y el
   mismo cajón; Linux, con su propio disco. Una copia de `Home:` no lo llevaba.
5. `Work:` era una carpeta común del disco del sistema.
6. Dos nombres para la carpeta de la persona: "Carpeta personal" y `Home:`.
7. Lo de S4b que la persona vería (`Paquetes:`, `Usuarios:`, `Estado:` como volúmenes, `Home:Amiga`, `Home:Linux`,
   `Instantáneas`) no estaba hecho.

## La regla

**Cada caja ve tu Home con los mismos nombres, pero solo las carpetas que le tocan: la suya y las que tú compartas.**

- Una carpeta por persona: **Home** (decisión 1). El mismo nombre en el lateral del explorador, en los caminos
  (`Home:Documentos`) y dentro de las cajas.
- La carpeta de cada caja está dentro de tu Home: `Home:Amiga`, `Home:Linux` y `Home:Apps/<app>` (lo que hoy es
  `Home:Datos/<app>`). Así es de cada persona y una copia de Home la lleva.
- Dentro de una caja, lo que no le toca no existe: no sale al listar y abrirlo da "no existe", no "prohibido".
- Lo que se comparte con una caja aparece dentro de ella con el mismo camino que en DashOS.

## Lo que ve cada caja sin preguntar (decisión 4)

El equilibrio entre comodidad y seguridad (principio del usuario): leer sin preguntar lo que esa caja usaría
normalmente; escribir solo en lo suyo; si hay que preguntar, una vez, y se puede quitar. Cuanto más expuesta a internet,
menos ve.

| Caja | Lee sin preguntar | Escribe | Por qué |
| --- | --- | --- | --- |
| Amiga | `Home:Amiga`; `Home:Música` e `Home:Imágenes` | `Home:Amiga` | Sin internet y con la guardia de ficheros (S28). Suenan los módulos y se ven las fotos sin compartir nada. |
| Linux | `Home:Linux`, `Home:Descargas` y lo compartido | lo mismo | Tiene navegador: lo que baja Firefox llega a Descargas, pero Linux no lee el resto. Descargas también se lee: el navegador mira qué hay antes de guardar. |
| App de DashOS | `Home:Apps/<app>` | `Home:Apps/<app>` y el fichero que se le dé | Abrir desde el explorador o el selector le da ese fichero (cápsulas, S1, S16). |

Compartir una carpeta más con una caja se hace desde el explorador (botón derecho) y se quita desde ahí o desde Ajustes.
La lista vive en `Home:Prefs/`, una por caja.

## Dentro de cada caja

- **Amiga.** El volumen `Home:` con solo lo de la tabla y lo compartido (`Home:Amiga/...`, `Home:Música/...`). `SYS:`
  es su sistema, el AmigaOS de la persona (hoy `AmigaOS:`), de solo leer. `T:`, `ENV:` y la papelera, dentro de
  `Home:Amiga`. El disco de DashOS no se le enseña. Una caja Amiga por persona que entra, con su usuario.
- **Linux** (decisión 2). Tu Home en `~/Home` (lo que hoy monta `/mnt/DashOS`, PR #109): `~/Home/Linux`,
  `~/Home/Descargas` y lo compartido. Las carpetas de usuario de Linux (Documentos, Descargas, Música... por
  `xdg-user-dirs`) apuntan a `~/Home/Linux/...`, salvo Descargas, que va a `~/Home/Descargas`. Así lo que guarda un
  programa acaba en tu Home. La configuración de los programas (el perfil de Firefox) sigue en el disco de Linux, por
  velocidad.
- **App de DashOS.** Ve `Home:Apps/<app>` (también como `Datos:`, para no romper lo que hay) y los ficheros que se le
  den. `SYS:` y `PROGDIR:` como ahora.

## El explorador

- En el lateral: Home, Papelera y los discos y pendrives que se enchufen.
- Los programas del Amiga y de Linux salen en el lanzador, no en el lateral (hoy "Amiga" y "Linux").
- `SYS:`, `RAM:` y el resto del sistema, solo en un modo experto (Ajustes).
- `Work:` desaparece (decisión 3). Lo que haya dentro se lleva, con aviso, a la Home de quien lo pida.

## Un sistema común en cada caja (decisión del usuario del 2026-12-09)

Como un Linux con varios usuarios: el sistema y los programas se instalan una vez y valen para todas las personas; cada
una tiene lo suyo aparte.

- **Linux** (#154): un Arch común; cada persona entra con su usuario de Linux (`ana`, su `/home/ana`, su Home de DashOS
  en `~/Home`). Lo que se abre para ella va con su usuario, no como root; `sudo` lo confirma un administrador de DashOS.
- **Amiga**: un AmigaOS común (hoy `AmigaOS:`, el `SYS:` de la caja), de solo leer para las personas. Los programas
  Amiga los instala Paq ahí, una vez, con sus generaciones y la confirmación de administrador; lo de cada persona va en
  su `Home:Amiga`. Esto cambia "el AmigaOS de la persona" de arriba. `Work:` sigue desapareciendo (decisión 3).
- **Hangar en DashOS**: uno solo, el nativo (la cara de Paq): enseña también los paquetes Amiga 68k, que Paq instala en
  el AmigaOS común. El Hangar de 68k queda para los Amiga de verdad y los emuladores: en DashOS no se ofrece (ni en el
  dock ni en el menú), aunque siga funcionando si alguien lo lanza.

## Lo que se queda abierto

- En Linux, la configuración de los programas está en un disco común a todas las personas. Separarla pide un usuario
  de Linux por persona (o un disco por persona). Hasta entonces se dice en Ajustes.
- La caja Linux recibe hoy `Home:` entero y es `ficheros_caja.rs` quien filtra. Con este modelo debe recibir solo sus
  carpetas: el servicio de archivos ya cede una raíz por carpeta (`CEDER`, como hace el explorador con `Work` y el
  cajón del Amiga); falta que `sesiones` lo haga con la lista de cada caja.
- Antivirus al entrar software nuevo en las cajas (idea del usuario, PLAN.md): aparte.

## Tareas (por orden)

El orden cambió al empezar: mudar lo del Amiga a `Home:Amiga` pide antes una caja Amiga por persona, así que va con
ella, y Linux va primero porque no depende de nada.

1. La caja Linux: `~/Home` en vez de `/mnt/DashOS`, `Home:Linux` y `Home:Descargas` siempre (se crean si faltan), y
   las carpetas de usuario. **Hecha** (x86).
2. La caja Amiga por persona: su usuario, `Home:Amiga` (con la mudanza de `Estado/Servicios/caja-amiga`), `Home:`
   filtrado dentro, `SYS:` el AmigaOS. Por partes:
   - a. **Hecha** (x86): al entrar la persona, `sesiones` cede a la caja `Home:Amiga` (leer y escribir), `Home:Música`
     e `Home:Imágenes` (leer), cada uno como una raíz (`VOL_RAIZ` con camino; se crean si faltan).
   - b. **Hecha** (x86): dentro del Amiga, el volumen `Home:` con solo esos tres (`caja/dos/src/compuesto.rs`): lo demás
     de `Home:` no existe para la caja, y lo niega el servicio, no la caja. Ya cumple la tarea 4 para el Amiga.
   - c. **Hecha en parte** (x86, imagen de usar): `Caja:` es `Home:Amiga` (la caja espera a que `sesiones` se lo ceda,
     hasta 10 s), y con él `T:` y `ENV:`. La papelera de la caja va a la de la persona, `Home:.Papelera/amiga`: fuera de
     su alcance, como pedía S28. Faltan la mudanza de lo que había en el cajón común (en la imagen de usar solo hay restos
     de las pruebas) y que el explorador enseñe esa papelera. En las imágenes de prueba, el cajón común de siempre.
   - d. **Hecha** (x86, imagen de usar): en la caja de la persona, `SYS:` es la carpeta del AmigaOS que dice
     `Prefs/amigaos` del disco, de solo lectura, y `AmigaOS:` es lo mismo; el disco de DashOS no se le enseña. Sin
     AmigaOS, y en las imágenes de prueba, el disco, como antes. Lo de "de la persona": hoy el AmigaOS es uno para todos
     (el del disco); uno por persona iría en su `Home:`.
   - e. **Hecha en parte** (x86, imagen de usar): la caja Amiga la lanza `inicio` cuando `sesiones` se la pide al entrar
     la persona, con su usuario; al salir, `sesiones` la cierra, y al volver a entrar se lanza otra. Falta: una caja por
     cada persona dentro a la vez (hoy, una sola: la de quien entró primero), y su `Caja:` sigue siendo el cajón común
     (eso es la c).

   Van en el orden e, c, d: la caja lee de `SYS:` su lista de programas (`Prefs/programas-amiga`) y el sitio del
   AmigaOS (`Prefs/amigaos`); con `SYS:` siendo el AmigaOS (d), eso tiene que estar ya en `Home:Amiga` (c), y `Home:Amiga`
   solo existe con la persona dentro (e).

   **Cómo se hace la e.** `inicio` ya guarda el programa de la caja y una copia de sus llaves para relanzarla (como a los
   servicios). En la imagen de usar (la caja con la marca `caja-uso`), `inicio` no la lanza al arrancar: la deja lista.
   Al entrar una persona, `sesiones` le pide por su canal "lanza la caja Amiga para el usuario N"; `inicio` la lanza con
   las llaves guardadas y le da de alta en archivos con ese usuario (su raíz 0, un cajón vacío suyo, porque sin raíz no
   hay alta). Al llegar el alta, `sesiones` le cede `Home:Amiga`, `Home:Música` e `Home:Imágenes` como ahora (a y b). La
   caja espera a tener `Home:Amiga` (unos segundos, mirando la raíz 10) antes de montar sus volúmenes. Al salir la
   persona, `sesiones` la cierra. Con dos personas dentro (cambio rápido de usuario), dos cajas, cada una con su tope de
   memoria. En las imágenes de prueba sigue como hoy: la lanza `inicio` al arrancar, porque la prueba la usa antes de que
   entre nadie.

   Al probarla salió un fallo de antes (desde S44, parte 2a): en la imagen de usar, Ana no podía cerrar la sesión (-13).
   Las raíces de su `Home:` que tienen el escritorio y la caja contaban como abiertas, y el volumen no se cerraba. Ahora,
   al cerrar un volumen, las raíces que apuntan dentro se sueltan antes (y vuelven si no se cierra por otra cosa).
3. `Home:Apps/<app>` para las apps (con `Datos:` igual), con la mudanza de `Home:Datos`, y la de `Work`. **Hecha en
   parte** (x86): el cajón de cada app encerrada es `Home:Apps/<app>` y la app lo sigue viendo como `Datos:`. Al entrar
   la persona, `sesiones` muda su `Home:Datos` a `Home:Apps` (orden `VOL_MUDAR` de archivos); si ya están los dos, no los
   mezcla y lo dice. Falta la de `Work`.

   **Cómo se hace la de `Work`** (decidido por el usuario el 2026-12-06: pregunta al entrar). `Work:` deja de ser un
   volumen de las personas: sin la raíz 4, fuera de las asignaciones de la sesión, del Workbench y del explorador. Si el
   cajón `Work` del disco tiene algo, al entrar una persona `guardian` le pregunta, con el diálogo de teclado de apagar:
   "Work: desaparece. ¿Llevar lo que tiene a tu Home:Work?". Se lo lleva la primera que diga sí (archivos copia el árbol
   del disco a su volumen y borra el de origen); las demás ya no lo ven. Lo que hay que mover antes: el repositorio de
   pruebas de Paq vive en `Work/Repos` del disco (Paq lo lee como `SYS:Work/Repos`) y la prueba del Shell escribe en él
   (`Copy ... Work:Repos/...`, el repositorio que publica la serie 2). Tiene que irse a otro sitio que se pueda escribir
   en la prueba sin ser `Work:`. Tocan también la prueba de las capturas de los discos (el menú de `Work:`), la de `cambio`
   (los volúmenes de su tabla), la del encierro (no llega a `Work:`) y la hostil (quitar `Work`).
4. `sesiones` cede a cada caja solo sus carpetas (no `Home:` entero).
5. El explorador: el lateral nuevo, los programas al lanzador, el modo experto, sin `Work:`. **Hecho en parte** (x86):
   el lateral es Home y Papelera, "Carpeta personal" pasa a Home, y lo del sistema sale con "Mostrar los ocultos"
   (el modo experto). Faltan los discos que se enchufen y quitar `Work:` (con la tarea 3).
6. Ajustes: lo compartido con cada caja, con un botón para quitarlo.

Cada tarea se prueba en x86 primero; ARM después.
