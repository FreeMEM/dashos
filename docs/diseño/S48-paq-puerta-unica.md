# S48. Paq, la única puerta para instalar, en los tres mundos

Lo pidió el usuario el 2026-12-08, al ver que los programas de Linux solo se instalan con `pacman` desde el terminal de
la caja: "lo que quiero es que sea lo más transparente al usuario (...) sobre todo quisiera tener un sistema
centralizado", y "si usamos pacman debería funcionar también y que Paq tenga constancia". Es diseño: aún no hay código.

Pone al día S8 ("Un solo escaparate, tres mundos", 2026-11-10), que ya decía que Hangar enseña los tres mundos juntos y
le pide a cada gestor que instale. Lo nuevo: `Paq` es la puerta también desde el Shell, y lo que se hace a mano dentro
de la caja Linux no se le escapa. Donde choque con S8, manda este.

## Lo que hay (2026-12-08)

| Mundo | Cómo se instala hoy |
|---|---|
| Nativo de DashOS | `paq install <nombre>` en el Shell, del repositorio de pruebas (`Work:Repos`) |
| Amiga 68k | Ninguna manera, salvo copiarlo al hacer la imagen |
| Linux | `pacman -S` a mano en foot, como root. Con la caja en marcha, lo instalado sale en el lanzador con su icono (el agente mira los `.desktop` cada 5 s); con la caja apagada y en el dock, no (tarea L8 de `docs/CAJA_LINUX_X86_LOOP.md`). Flatpak, sin instalar en la caja |

## Decidido por el usuario (2026-12-08)

1. **Paq es la única puerta.** Desde el Shell (`Paq`) y desde Hangar, que es su cara gráfica y le pide a `Paq`, se busca,
   se instala, se quita y se actualiza en los tres mundos.
2. **`pacman` y `flatpak` a mano siguen funcionando, y `Paq` se entera.** Quien abre foot y escribe `pacman -S` no
   rompe nada: el programa sale en el lanzador y `paq list` lo enseña, marcado como de Linux.

## Cómo

### `Paq` no reescribe ningún gestor

Dentro de la caja Linux instalan `pacman` y `flatpak`. `Paq` les pasa la orden por el agente del invitado (el de L5, que
ya abre los programas que pide `sesiones`), después de la confirmación del administrador en DashOS (S6b), y enseña lo
que dicen mientras trabajan. Si la caja está apagada, se enciende sola (está bajo demanda).

### La verdad de Linux está en Linux

Para lo de Linux, `Paq` no lleva una base propia que se pueda desincronizar: la base es la de `pacman`
(`/var/lib/pacman/local`, lo instalado a petición: `pacman -Qe`) y la de Flatpak (`flatpak list --app`). `Paq` guarda
solo una copia para contestar con la caja apagada y saber qué cambió.

- **Un gancho de `pacman`** (`/usr/share/libalpm/hooks/dashos.hook`, `PostTransaction`) avisa al agente tras cada
  instalación, actualización o borrado, venga de `Paq` o de foot. El agente manda a DashOS lo que cambió.
- **Flatpak** no tiene ganchos: el agente ya mira cada 5 s sus `exports/share/applications` (los de todos y los del
  usuario), con los de pacman, para el lanzador (todo es una caja, tarea 3). Lo mismo sirve para avisar a `Paq`.
- **Al arrancar la caja**, el agente manda la lista entera: así se ve lo que cambió con DashOS apagado o sin agente.
- **Los programas con ventana** llegan al lanzador y al dock con su icono por el mismo aviso (L8: los `.desktop`).

### Antes de tocar Arch, una instantánea

S29 pide una instantánea de la caja antes de cada `pacman -Syu`. Con el gancho, también cuando se hace a mano: un
segundo gancho, `PreTransaction`, la pide a DashOS por el agente y espera (con un tope) a que esté hecha.

### Qué ve el usuario

- `paq search gimp` y Hangar: un resultado por mundo donde exista, con su origen a la vista ("DashOS", "Amiga",
  "Flathub", "Arch").
- `paq install gimp`: si está en varios, el orden de abajo, o pregunta si se pide (`ELEGIR`).
- `paq list`, `paq remove`, `paq upgrade`: los tres mundos juntos; actualizar Linux es `pacman -Syu` (con su
  instantánea) y `flatpak update`.

## Confirmado por el usuario (2026-12-08, después)

- **Orden al instalar algo que está en varios sitios**: nativo de DashOS, después Flathub para los programas con
  ventana (van encerrados y no dependen de que Arch se actualice bien; se instalan sin root), después Arch para lo
  demás (órdenes, bibliotecas, herramientas de desarrollo). Como decía S8.
- **Arch, y no CachyOS, de momento.** CachyOS es Arch con paquetes compilados para CPUs modernas (x86-64-v3 y v4) y su
  kernel. Su kernel no se usaría (la caja arranca el nuestro); que se sepa, solo es de PC (en la Pi seguiría Arch Linux
  ARM); y sus paquetes piden instrucciones (AVX2...) que el hipervisor de DashOS tendría que enseñar a la caja, sin
  comprobar. Sus repositorios se pueden añadir a un Arch más adelante, como opción en PC.

## Por hacer, en orden

1. Que `pacman -S` funcione en la caja de x86 y que lo instalado dure entre arranques (S44 lo da por no probado).
2. L8: lo que falta para que lo instalado salga en el lanzador con la caja apagada y en el dock con su icono. Hecho
   (2026-12-09).
3. El gancho de `pacman` y la vigilancia de Flatpak; la lista al arrancar.  El gancho de `pacman` y la lista al arrancar, hechos
   (2026-12-09): `/etc/pacman.d/hooks/dashos.hook` toca `/run/dashos-paquetes` tras cada transacción; el agente mira eso
   y `/var/lib/pacman/local` cada 5 s y manda `pacman -Qe` ("paquetes", "q\tnombre\tversión", "fin"); la caja guarda
   la lista en su cajón (`paquetes`) y la da por `sesiones` (`PAQUETES_LINUX`) a cualquier programa de una persona;
   `paq list` enseña lo de DashOS (para todos y para ti) y lo de Linux. Falta Flatpak (no está en la caja aún).
4. Flatpak con Flathub en la caja (S7 lo quería de serie). Hecho (rama `paq-mundos`, 2026-12-11): la imagen de Arch de
   x86 lleva Flatpak con Flathub; el agente instala, quita y pone al día con él, y manda sus programas con la lista.
5. `Paq` con los mundos: buscar, instalar, quitar, listar y actualizar en Linux por el agente. Instalar, quitar y listar,
   hechos (2026-12-09): `paq install|remove --linux <nombres>` (S54; antes `LINUX`) pide una tanda (`linux-instalar`, `linux-quitar`) con la
   contraseña de un administrador; `sesiones` la pasa a la caja (`PACMAN_LINUX`) y su agente hace `pacman -S --needed` o
   `pacman -Rs`, aparte; `Paq` espera (hasta 5 min) a verlo en la lista del gancho. El nombre se comprueba en la tanda,
   en la caja y en el agente (minúsculas, cifras y `@ . _ + -`, sin empezar por `-` ni `.`). Falta: buscar en Arch,
   elegir el mundo solo (sin `--linux`, con el orden de arriba) y actualizar (con la instantánea, paso 6).
   Hecho (rama `paq-mundos`, 2026-12-11): buscar en Arch y Flathub, elegir el mundo solo (o `--choose`), `--flathub`,
   `paq upgrade` con la caja y `paq rollback --linux` (`docs/referencia/servicios.md`, "Linux en Paq").
6. La instantánea antes de tocar Arch. Hecho (rama `paq-mundos`, 2026-12-11): el gancho `PreTransaction` la pide y
   espera, también con `pacman` a mano; una sola instantánea, copia de lo viejo al escribir. Prueba de punta a punta:
   `make -C kernel prueba-paq-linux-x86`. Falta en ARM.
7. Amiga en `Paq` (S8 lo tiene diseñado) y Hangar como cara de `Paq` (proyecto Hangar). Hangar en DashOS, hecho
   (rama `hangar-ventana`, 2026-12-11, lo pidió el usuario): un solo Hangar para todo DashOS, `SYS:Programs/Hangar`,
   con su ventana del kit (temas, acento e idioma de la persona). Busca en los repositorios de Paq, enseña lo instalado
   (lo de DashOS y lo de la caja Linux, "Arch") y lo que haría `paq upgrade` (con la imagen de `SYS:` y su aviso de
   reiniciar), y su ficha tiene Instalar (para todos o solo para mí), Quitar y Actualizar, que hacen la orden `paq`
   misma (`docs/referencia/servicios.md`, "Hangar, la ventana de Paq"). Falta: buscar en Arch y Flathub, las fichas con
   imágenes y valoraciones del escaparate de Hangar, y avisar de las novedades una vez al día.
   Amiga en `Paq`, lo mínimo de punta a punta (rama `paq-amiga`, 2026-12-11, lo pidió el usuario): el índice
   `m68k-amigaos` de cada repositorio; `paq install` lo pone en `Packages:Amiga/<cajón>` con su ficha y su generación,
   `paq search` (origen "Amiga"), `paq list`, `paq remove` y Hangar los enseñan; sale en el lanzador y se abre en la caja
   Amiga, que ve `Packages:Amiga` (`docs/referencia/servicios.md`, "Programas Amiga en Paq"; prueba `make -C kernel
   prueba-paq-amiga-x86`). Falta: ejecutar el guion de `Installer` en una caja de captura (hoy se copia el cajón entero),
   los `.lha` de Aminet, las asignaciones y el arranque de un programa Amiga, instalarlo solo para una persona
   (`Home:Packages`), la capa `Paquetes:Amiga` dentro del `SYS:` de la caja (S49) y preguntar su perfil a la caja.
   Decidido por el usuario (2026-12-11, "como recomiendas"): Hangar instala de serie solo para ti, tiene la red de
   serie y su texto filtra solo en Buscar; lo que solo viene en `.lha` no se enseña hasta que Paq lo abra; la caja ve
   `Packages:` con solo el cajón `Amiga`; Hangar tendrá su propio catálogo de textos (hoy usa el del Shell; pendiente);
   las imágenes de `SYS:` se bajarán de `http://hangar.freemem.space/repo/main/<arq>/system` (pendiente de que Hangar
   las publique: hasta entonces el disco no lleva `State/Paq/System` y Paq no las busca); un arranque está sano cuando
   entra alguien; `Prefs` no entra en la imagen.
