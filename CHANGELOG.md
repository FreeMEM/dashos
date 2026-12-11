# Cambios

[English below](#changes)

## DashOS 0.1 "Hangar" (2026-12-11)

La primera versión. Es una vista previa para QEMU (ARM `virt` y PC `q35` con KVM): en máquinas reales casi todo está
sin probar. Lo que la cierra es Paq, que ya mantiene el sistema entero, y Hangar, su ventana.

### Lo que hay

- **Kernel propio en Rust** para AArch64 y x86-64: procesos aislados, todos los núcleos, llaves y canales,
  controladores fuera del kernel. Cuatro fases de endurecimiento con su auditoría.
- **Escritorio**: compositor Wayland propio, kit de interfaz con Material 3, barra, dock, lanzador, centro de
  control, avisos, Workbench, explorador, Shell y Commodities. Temas claros y oscuros con acento, y 32 fondos retro
  nuevos para los temas Terminal y Zafiro.
- **Caja Amiga**: los programas 68k de AmigaOS 3.x con bibliotecas nativas (exec, dos, graphics, intuition, gadtools
  y más) y un JIT (Emu68 en ARM, RelevoJIT en PC). Van MUI 5, ReAction, Directory Opus 5, ProTracker, AmigaAMP y
  HippoPlayer. Sus ventanas son ventanas del escritorio.
- **Chips del Amiga** (CIA, Blitter, Copper, Paula, Denise) para lo que toca el hardware, con la ROM del usuario.
- **Caja Linux**: Arch Linux en una máquina virtual, con sus ventanas en el escritorio.
- **Cuentas** con cambio rápido de usuario, permisos por programa y su registro; DashFS con copia al escribir e
  instantáneas; red; sonido; idiomas (inglés y castellano).

### Lo nuevo de Paq y Hangar

- `paq upgrade` pone al día todo: los paquetes, la caja Linux y el propio sistema. La imagen de `SYS:` llega
  firmada, entra al reiniciar y, si el arranque no llega a estar sano, se vuelve sola a la de antes.
- **Hangar** (`SYS:Programs/Hangar`): la ventana de Paq. Buscar, Instalado y Actualizaciones, con su ficha e
  Instalar, Quitar y Actualizar. De serie instala solo para ti, sin contraseña.
- **Linux en Paq**: `paq search` busca también en Arch y Flathub, `paq install` elige dónde instalar (o pregunta con
  `--choose`), y antes de poner Arch al día se toma una instantánea de la caja. `paq rollback --linux` vuelve a ella.
- **Programas Amiga en Paq**: se buscan, se instalan en `Packages:Amiga`, salen en el lanzador y se abren en la caja
  Amiga.
- Las preguntas de permisos tienen sus teclas en cada idioma.

### Lo que aún no

- Máquinas reales: la Pi 4, la Pi 5 y un PC de verdad.
- Paq: los `.lha` de Aminet, los guiones de `Installer`, y la instantánea de la caja Linux en ARM. Las imágenes de
  `SYS:` aún no se publican en Hangar.
- Hangar: buscar en Arch y Flathub, y su propio catálogo de textos.

### Gracias

A Michal Schulz por Emu68, al equipo de vAmiga por su núcleo, y a quien probó y avisó en el grupo.

---

# Changes

## DashOS 0.1 "Hangar" (2026-12-11)

The first release. It is a preview for QEMU (ARM `virt` and PC `q35` with KVM): almost nothing has been tested on real
machines yet. It closes with Paq, which now keeps the whole system up to date, and Hangar, its window.

### What there is

- **Its own kernel in Rust** for AArch64 and x86-64: isolated processes, every core, keys and channels, drivers
  outside the kernel. Four hardening phases, each with its audit.
- **Desktop**: its own Wayland compositor, an interface kit with Material 3, bar, dock, launcher, control centre,
  notifications, Workbench, file explorer, Shell and Commodities. Light and dark themes with an accent, and 32 new
  retro wallpapers for the Terminal and Sapphire themes.
- **Amiga box**: AmigaOS 3.x 68k programs with native libraries (exec, dos, graphics, intuition, gadtools and more)
  and a JIT (Emu68 on ARM, RelevoJIT on PC). MUI 5, ReAction, Directory Opus 5, ProTracker, AmigaAMP and HippoPlayer
  run. Their windows are desktop windows.
- **Amiga chips** (CIA, Blitter, Copper, Paula, Denise) for programs that touch the hardware, with the user's ROM.
- **Linux box**: Arch Linux in a virtual machine, with its windows on the desktop.
- **Accounts** with fast user switching, per-program permissions and their log; DashFS with copy-on-write and
  snapshots; networking; sound; languages (English and Spanish).

### New in Paq and Hangar

- `paq upgrade` updates everything: the packages, the Linux box and the system itself. The `SYS:` image arrives
  signed, is applied on restart and, if the boot never becomes healthy, goes back to the previous one by itself.
- **Hangar** (`SYS:Programs/Hangar`): Paq's window. Search, Installed and Updates, with a page for each package and
  Install, Remove and Update. By default it installs just for you, without a password.
- **Linux in Paq**: `paq search` also looks in Arch and Flathub, `paq install` chooses where to install (or asks with
  `--choose`), and before upgrading Arch it takes a snapshot of the box. `paq rollback --linux` goes back to it.
- **Amiga programs in Paq**: they are searched, installed in `Packages:Amiga`, show up in the launcher and open in the
  Amiga box.
- Permission questions have their keys in each language.

### Not yet

- Real machines: the Pi 4, the Pi 5 and a real PC.
- Paq: Aminet's `.lha` archives, `Installer` scripts, and the Linux box snapshot on ARM. `SYS:` images are not
  published on Hangar yet.
- Hangar: searching Arch and Flathub, and its own text catalogue.

### Thanks

To Michal Schulz for Emu68, to the vAmiga team for its core, and to everyone in the group who tested and reported.
