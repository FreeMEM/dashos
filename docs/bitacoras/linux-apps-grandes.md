# Bitácora: programas grandes de Linux en la caja (linux-apps-grandes)

Rama `linux-apps-grandes`, sacada de `revision` (ba0c2a2e). El encargo del usuario: "haz funcionar Blender, Chrome, VS
Code y OBS" en DashOS, y después también Claude Desktop, LibreOffice y GIMP, con red de verdad. Van en la caja Linux
(Arch Linux ARM en la máquina virtual de DashOS, con el puente de Wayland al compositor). Sala limpia: las guías de
instalación públicas de cada programa, el formato de los repositorios de Debian (Release, Packages, el `ar` de un
`.deb`) y la documentación de bwrap; nada de código ajeno.

## 2026-11-17: de dónde sale cada programa

Mirado en las webs oficiales el 17/11:

| Programa | Versión oficial de Linux arm64 | Lo elegido |
|---|---|---|
| Google Chrome | **Sí**: el repositorio apt de Google publica `google-chrome-stable` para arm64 (158.0.8127.36) | El `.deb` oficial de Google |
| VS Code | Sí: el repositorio apt de Microsoft (`code` 1.146.0, arm64). Arch Linux ARM no tiene `code` (code-oss) | El `.deb` oficial de Microsoft |
| Claude Desktop | **Sí** (beta): el repositorio apt de Anthropic (downloads.claude.ai) da `claude-desktop` 5.11492.5 para amd64 y arm64; la guía oficial dice "Ubuntu y Debian" | El `.deb` oficial de Anthropic. El de shiva es el paquete de CachyOS (repaquetado del oficial, x86_64): no se usa |
| LibreOffice | Paquete de Arch Linux ARM (`libreoffice-fresh` 26.8.2) | Arch Linux ARM |
| GIMP | Paquete de Arch Linux ARM (`gimp` 3.2.8) | Arch Linux ARM |
| Blender | **No**: blender.org solo publica `linux-x64` (5.1, 5.2, 5.3), Flathub solo x86_64; Arch Linux ARM no lo tiene | Debian testing (forky), 5.2.2, en un contenedor |
| OBS Studio | **No**: Flathub solo x86_64; Arch Linux ARM no lo tiene | Debian testing (forky), 32.2.2, en un contenedor |

- Los tres `.deb` oficiales se bajan de su repositorio con la firma comprobada (`tools/caja_linux_programas.py`): la
  clave, por HTTPS desde la web de quien firma, tiene que tener la huella fijada (Google EB4C1BFD…4796, Microsoft
  BC528686…29CF, Anthropic 31DDDE24…CACE, la que da su guía); su `InRelease` firmado da la suma del índice de arm64 y el
  índice, la del `.deb`. Se mete su `data.tar` en la raíz; sus guiones de dpkg no se ejecutan (el de Chrome añade su
  repositorio a apt por cron: no sirve en Arch). Lo que piden de bibliotecas (GTK 3, NSS, ALSA, libxkbfile...) sale de
  Arch Linux ARM; se comprueba al hacer el disco que todas las de sus ELF están (`faltan`: 65 ELF, ninguna falta).
- **Blender y OBS, de Debian en un contenedor** (`/opt/debian`, con `debian-caja`: bwrap con la raíz de Debian de solo
  lectura y `/dev`, `/proc`, `/sys`, `/run`, `/tmp`, `/home` y los usuarios de la caja), como distrobox: sus bibliotecas
  son las de Debian (otros sonames que Arch). 376 paquetes, firmados con la clave del archivo de Debian 13
  (04B54C3C…88BD, cotejada en ftp-master.debian.org/keys.html).
  **Testing y no la estable**: el Blender 4.3 de trixie está compilado sin Wayland (en el PC con `qemu-aarch64`:
  "GHOST: failed to initialize display for back-end(s): ['X11']"; su binario no tiene `xdg_wm_base`), y en la caja no
  hay X. El 5.2.2 de forky sí lo trae (`GHOST_SystemWayland`). OBS 32 de forky, de paso.
- **El disco de los programas grandes**: `DASHOS_CAJA_APPS=programas tools/caja_linux_invitado.py preparar-arch`, en
  `~/.cache/dashos-caja-linux-programas` (16 GB, disperso; 7,5 GB de raíz), aparte del de siempre (4 GB) y del de
  GTK4 y Firefox (6 GB), que no cambian.
- **El usuario de la caja** (`caja`, uid 1000): los programas gráficos ya no van como root. Chrome y Electron no
  arrancan como root sin quitar su sandbox, y un navegador con red de verdad no debe ir como root. `como-caja` los
  lanza con su sesión (`XDG_RUNTIME_DIR` en `/run/user/1000`, de tmpfiles). El socket del puente pasa a 0666 (es la
  pantalla de la caja; lo crea root).

### Lo que hubo que arreglar al ponerlos en marcha

- **Blender 5 no corre en la CPU de la Pi 4.** En DashOS (QEMU con `-cpu cortex-a72`) moría al empezar sin decir nada
  (código 132, SIGILL). En el PC, con `qemu-aarch64 -cpu cortex-a72` y gdb: la instrucción es un `ldadd` (atómicas LSE,
  ARMv8.1) dentro del propio binario de Blender, que tiene 9398. No es cosa de Debian: el CMake de Blender 5.2
  (`build_files/cmake/macros.cmake`, `get_compiler_simd_flags`) compila en Linux aarch64 con
  `-march=armv8.2-a+dotprod+fp16+lse`. Con `-cpu cortex-a76` (la CPU de la Pi 5, ARMv8.2) arranca. Así que la prueba de
  los programas usa la A76 (`PROG_CPU`, y `CPU` nuevo en `prueba_uefi.sh`, por defecto la A72 de siempre) y DashOS
  arranca en ella sin cambios. **En una Pi 4 (Cortex-A72) Blender 5 no va**; el 4.3 de Debian estable sí corre en la A72
  pero está compilado sin Wayland. Los demás programas (OBS de Debian, Chrome, VS Code, Claude, LibreOffice y GIMP) no
  exigen más que ARMv8.0 (OBS y Qt usan atómicas LSE solo si la CPU las tiene: `outline-atomics`).
- **El uid 1000 ya era de alguien**: el rootfs de Arch Linux ARM trae el usuario `alarm` con el 1000, y
  `/run/user/1000` salía suyo. El de la caja es el 1100.
- **Detectar la primera ventana de cada uno**: el puente dice ahora el título de cada ventana (`puente: cliente N:
  título «...»`, de `xdg_toplevel.set_title`); el director de la prueba lo espera, y si el programa muere antes, saca
  las últimas líneas que dijo (`<programa> dice: ...`) y sigue con el siguiente.
- **La caja se paraba a los 25 minutos** (1500 s, el plazo de las pruebas de Arch). Siete programas grandes uno a uno en
  QEMU sin aceleración tardan más: `DASHOS_CAJA_PLAZO_S` al compilar da otro (la prueba usa 4 horas).
- **QEMU con 16 GB da 15360 MB a DashOS**: la RAM de `virt` empieza en el GB 1 y el mapa lineal llega al GB 16.
- **Chrome, VS Code y Claude sin botón de maximizar.** Se pintan su barra (CSD) y solo enseñaban la X. El compositor
  anuncia `xdg_wm_base` 7 y no mandaba `xdg_toplevel.wm_capabilities`, que xdg-shell pide antes del primer configure
  desde la versión 5; sin él, Chromium entiende que el compositor no sabe hacer nada con la ventana. Ahora se manda
  con lo que DashOS hace: maximizar (no minimiza, ni pone a pantalla completa, ni tiene menú de la ventana). Prueba:
  `capacidades_de_la_ventana` (con las versiones 6 y 5, antes del configure; con la 4, no). En `wayland/src/escena.rs`
  (afecta a todos los programas de Linux: `gpu-diseno`, a saber).

## La red de la prueba: como en casa, sin Internet

La red de la caja era la de usuario de QEMU sin `restrict=on` (`RED_CAJA`): sin él, su DHCP no da puerta de enlace y
el cortafuegos de la caja (S29) no deja al invitado preguntar por ARP más que por la puerta y el DNS. Pero así las
pruebas de Arch salen a Internet (`pacman -Sy`). Para esta prueba, `tools/red_aislada.py`: QEMU va dentro de un espacio
de red nuevo (`unshare -rn`, sin root): solo existe la interfaz de bucle, y nada puede salir del PC. Dentro, un DNS de
mentira donde dice `/etc/resolv.conf` (allí manda QEMU las preguntas de su DNS, 10.0.2.3): `web.prueba` → 192.0.2.1;
lo demás, "no existe" (y se apunta: así se ve qué intentan los programas). Y una web en 192.0.2.1:80, una dirección de
documentación que para el cortafuegos de la caja es "de fuera", como una web de verdad: una página y 64 MB. Así se
prueba la red de punta a punta (DHCP de QEMU por el puente de tramas de DashOS, el DNS, el cortafuegos de la caja y
TCP) sin salir, y sin cambiar el cortafuegos ni las otras pruebas.
