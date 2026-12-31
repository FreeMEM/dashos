# DashOS

[Español](README.md)

DashOS is a new operating system for ARM boards (the Raspberry Pi first) and x86-64 PCs, with PowerPC machines planned
for later. It is modern inside and Amiga outside: its own kernel in Rust, protected memory and all CPU cores, with the
layout, ideas and programs of AmigaOS.

AmigaOS 3.x 68k programs run without emulating a whole Amiga. A JIT (a translator that turns 68k code into ARM or
x86-64 code as it runs) executes their code, and their system calls go to native libraries. It is the idea behind Petunia in
AmigaOS 4 and Trance in MorphOS. DashOS will also imitate the Amiga chips, so that games and demos that drive the
hardware directly work too.

The project is in development, and it already works on a real machine: on a **Raspberry Pi 5** it boots to the desktop,
with keyboard and mouse, and opens Amiga programs. In QEMU the Linux box runs too, on ARM and on x86-64. The first
release is DashOS 0.1 "Hangar" (`CHANGELOG.md`). What is done and what is missing is listed below.

![DashOS desktop with Firefox, the Shell and HippoPlayer side by side](docs/capturas/portada/escritorio.png)

Three worlds on one desktop: Firefox in the Linux box, the native DashOS Shell, and HippoPlayer, an Amiga program,
playing a module. Screenshots of DashOS on x86-64, in QEMU, taken on 2026-12-26.

<table>
<tr>
<td width="50%"><img src="docs/capturas/portada/lanzador.png" alt="The launcher brings together Amiga, Linux and native programs"><br>The launcher brings together Amiga, Linux and native programs</td>
<td width="50%"><img src="docs/capturas/portada/claro.png" alt="Files and Settings in light mode: the colours come from the wallpaper"><br>Files and Settings in light mode: the colours come from the wallpaper</td>
</tr>
<tr>
<td width="50%"><img src="docs/capturas/portada/forja.png" alt="Forja, the Dash IDE: an Amiga program wearing the system colours"><br>Forja, the Dash IDE: an Amiga program wearing the system colours</td>
<td width="50%"><img src="docs/capturas/portada/protracker.png" alt="ProTracker 4.1, the Amiga music classic"><br>ProTracker 4.1, the Amiga music classic</td>
</tr>
</table>

The design documents and work logs are in Spanish.

## Why

Original Amiga hardware breaks down more and more, and there are no spare parts. Accelerator boards such as PiStorm
extend its life, but they need an original motherboard: in twenty years they will make no sense. Emulators such as
UAE imitate the whole machine and leave the Amiga inside a window of another system.

DashOS takes another road: a complete system, on hardware you can buy today, where Amiga programs are first-class
citizens next to new native programs.

## Who it is for

- People with Amiga programs, games or habits who want to keep using them on a current machine.
- Amiga programmers: the same [Dash](https://github.com/FreeMEM/dash) program compiles for AmigaOS 3.x (68k) and for
  DashOS (ARM and x86-64).
- Anyone who wants a small system that can be understood as a whole and always responds.

## What it will have

This list is the whole system, as decided in the design (`docs/diseño/`). Some of it is done and some is not: the
real state is in the next section.

**Amiga programs**

- Amiga box: one process where 68k programs and their libraries live, sharing memory as on an Amiga. If a program
  crashes, the box goes down, not the system.
- `Forbid()` only stops the box, not the rest of the system. Strict exec priorities inside.
- Any 68k task can be killed: exec records the owner of every resource.
- Built-in Enforcer, always on, reporting to a log.
- Amiga program windows are DashOS desktop windows.
- Native exec, dos, graphics, intuition, gadtools... libraries. Until they are all there, the ones in the user's
  Kickstart ROM are used.
- 68k MUI and ReAction running inside the box.
- Own chips (Paula, Blitter, Copper, Denise, Agnus, CIA) for games and demos that drive the hardware, with the CPU in
  the JIT and accuracy at the level of a screen line. A500 or A1200 speed. With the user's Kickstart.
- PowerPC box: WarpOS and PowerUP programs, then MorphOS, and AmigaOS 4 last.
- The Amiga box outside DashOS too: as a Linux program (the "WINE of AmigaOS", already started) and, we would like,
  as an AROS program.
- Native `bsdsocket.library` (networking in the box) and, later, a native `amissl.library`.

**Amiga-style layout**

- Volumes, drawers, assigns (`C:`, `S:`, `LIBS:`, `DEVS:`, `FONTS:`, `LOCALE:`, `ENV:`, `ENVARC:`), Prefs,
  `DEVS:Monitors`, language catalogs, icons and Workbench.
- Per-process assigns, in layers (user, packages and system). Read-only `SYS:`.
- File names that ignore case, as on the Amiga, keeping how they were written. Linux programs get folders that
  respect case.
- Amiga file attributes: comment and protection bits.

**Desktop**

- A trusted official compositor, and anyone's desktops on top of it with no privileges: something like Noctalia or
  DMS on top of Niri in Linux, but with per-program permissions.
- Tiled and floating windows at the same time: dragging a window takes it out of the tiling or puts it back.
- Virtual desktops as Amiga "screens" that can be dragged.
- Program menus in the bar, on the right mouse button.
- Material 3 look with colours taken from the wallpaper, and a "classic Amiga" theme.
- The official desktop: a frame with rounded corners, a bar in four styles, a launcher with categories, quick
  settings, a control centre (music with cover art, calendar, notifications, clipboard with images), screen
  recording, a wallpaper picker, and animations with blur.
- Full customisation: editable bar, video wallpapers, themes as packages, third-party modules in Dash. Prefs with
  Use, Save and Cancel.
- Commodities and ARexx. The lock screen is drawn by the compositor, not by the desktop.

**A modern system**

- Microkernel with capabilities (keys): a new program can do nothing except what it is given.
- Users, groups and permissions as in Linux, with no superuser: administrators confirm each action.
- Per-application permissions, asked on first use.
- Killing a program always works.
- Scheduler with deadlines for the desktop, input and sound.
- No swapping to disk: compressed memory.
- Copy-on-write file system with checksums, automatic snapshots, and each user's drawer encrypted with their
  password.
- Base system as a signed image, and A/B updates that roll back by themselves if they fail. Packages with the `Paq`
  command.
- Linux programs in a box with Arch Linux ARM in a virtual machine (DashOS 0.2), with their windows on the desktop.

**Programming**

- Native API with Amiga concepts, 64-bit and built on capabilities, with POSIX next to it.
- User interface engine with the MUI model, and ReAction and GadTools faces on top.
- System applications and libraries are written in Dash.

**Machines**

- Raspberry Pi 5, the first one it has booted on, and also the Pi 4 and the Pi 3.
- x86-64 PCs (since 2026-11-14): desktops and laptops, booting through UEFI from a USB stick. The 68k JIT for x86 is
  [RelevoJIT](https://github.com/FreeMEM/RelevoJIT), a separate project.
- Other ARM computers that boot through UEFI, with lower priority: boards, ARM laptops and Apple Silicon Macs.
- Candidates: THEA500 Mini and THEA1200.
- Later on, the PowerPC machines of the Amiga community: AmigaOne X5000, Mirari, Pegasos II and A1222. There is a plan
  (`docs/diseño/S40-ppc-anfitrion.md`, in Spanish) but no code yet: ARM and x86-64 come first. This is separate from
  the PowerPC box, which will run PowerPC programs inside DashOS on ARM.

Measurable goals (`docs/diseño/S0-principios.md`), not measured yet: power-on to desktop in under 5 s on a Pi 4,
under 128 MB of memory at idle, and 60 frames per second moving windows with all four cores at 100 %.

## State

Most of it is tested in QEMU: `raspi4b` and `virt` on ARM, `q35` on PC. The first real machine is the Raspberry Pi 5,
since 2026-12-12 (`docs/PI5_PRIMER_ARRANQUE.md` and the log `docs/bitacoras/pi5.md`). For PCs, the USB stick is ready.

### On a real Raspberry Pi 5

- It boots with all four cores to the login screen and the whole desktop, with USB keyboard and mouse.
- The Amiga box runs 68k programs with the JIT, on real big-endian hardware. HippoPlayer and ProTracker
  open (with the `gpu-pi5` branch, not merged yet).
- Missing: sound, network (in progress), accelerated graphics (in progress), the Linux box and saving changes, because
  today everything lives in memory. Windows sometimes flicker.

### Done on ARM (AArch64)

- **Kernel** in Rust, little-endian: exceptions, device tree and ACPI, physical memory, MMU, timer and interrupts,
  all cores, threads with a fair scheduler and a deadline class, isolated processes, keys and channels, shared
  memory, DMA memory, creating, killing and waiting for processes, memory quotas per group. Little-endian or
  big-endian processes, each with its own byte order.
- **Kernel security**: four hardening phases, each closed with an independent audit (`docs/seguridad/`), and hostile
  tests for every fixed bug. Defence against Amiga and Linux malware in the boxes (S28, S29).
- **Machines**: Raspberry Pi 4 and Pi 3 in QEMU; QEMU `virt` through UEFI (device tree or ACPI, GICv2 or GICv3, xHCI,
  NVMe, MSI-X); the Pi 5, on the board, through the Pi firmware, with screen, keyboard and mouse through the RP1.
- **Drivers outside the kernel**, as processes: serial, SD, USB, NVMe, network, sound (virtio-sound), virtio-gpu.
  Also driver domains with Linux for what has no driver of its own (S35: lent network and USB).
- **Desktop**: Wayland compositor; MUI-style interface kit with Material 3 and colours from the wallpaper; a desktop
  like DMS (configurable bar, dock, launcher, control centre, quick panel, notifications, lock screen, process
  monitor); animated wallpapers; icons; menus in the window or in the bar; several monitors; native Workbench, file
  manager, native Shell, Commodities and Exchange, and built-in Trasfondo.
- **System**: DashFS (copy on write, Amiga attributes, check and repair, snapshots, encrypted volumes); user accounts
  with fast switching, per-application permissions and their log; network; sound with mixing and deadlines;
  languages and catalogs; assigns; text settings; Paq, the package manager; the installer and the live USB stick;
  read-only ADF and HDF disks.
- **Amiga box** (H4, H5): exec, dos, graphics, layers, intuition, gadtools and more, native in Rust, with the Emu68 JIT
  (also on CPUs without big-endian: U7). MUI 5, ReAction and real programs work (in the DashOS box or the Linux one):
  AMines, AmigaAMP, Directory Opus 5, ProTracker 4.1, HippoPlayer, Tachyon. Their windows are desktop windows.
- **Amiga chips** (S18): CIA, Blitter, Copper, Paula, Denise and sprites, for programs that drive them, and the
  minimal whole machine with the user's ROM, chosen in Settings.
- **Linux box** (H9): Arch Linux ARM in a virtual machine, with its windows (Firefox) on the DashOS desktop.
- **PowerPC JIT**, first phase: integers, loads, FPU and branches, compared with `qemu-ppc` on a bench. The fixes have
  been sent to Emu68.
- **Dash** compiles programs for DashOS (AArch64) with its own functions for processes, channels, keys and memory, and
  kit windows. That lives in the Dash repository.
- **Design** of the whole system, with the decisions taken: `docs/diseño/RESUMEN.md`.

### Done on PC (x86-64)

Since 2026-11-14 the PC is a platform too (`docs/diseño/S30-x86.md`, log in `docs/X86_LOOP.md`).

- **Kernel**: UEFI boot, own GDT, IDT and page tables, ACPI, local APIC (x2APIC when present), all cores, ring 3
  processes with `syscall`. The same calls and services as on ARM.
- **Devices**: PCIe with MSI and MSI-X, xHCI, NVMe, IOMMU (Intel VT-d and AMD-Vi) and the RTL8125B network card.
- **Screen**: the same desktop as on ARM, in QEMU with KVM (`make -C kernel x86-uso`).
- **Amiga box** with [RelevoJIT](https://github.com/FreeMEM/RelevoJIT), our own 68k JIT for x86 (interpreter and
  JIT), with the 68k bytes swapped as in U7.
- **The live USB stick** with the installer, tried on a bench of disks (empty, with Windows, with Debian), and a Linux
  domain that shrinks Windows to make room.

### In progress

- **The Amiga box as a Linux program** (below) and, later, as an AROS program.
- **DashFS**: each user's encrypted drawer and SD card care are missing.

### Missing

- **Real machines**: what the Pi 5 lacks (above), the Pi 4 (H6: boot, network, HDMI, sound, USB over PCIe) and a real
  PC (X9), with each PC's devices (AHCI, HDA sound, more network cards).
- **What is left of H8**: trying everything on real machines (the signed `SYS:` image and going back are done, with
  `paq upgrade`, since DashOS 0.1).
- **The shared graphics card on PC** (S34): a domain with the vendor drivers for Intel, AMD and NVIDIA.
- **RelevoJIT as the only engine**, on ARM too, once it beats Emu68 on real programs.
- Later: GPU with Mesa, Wi-Fi and Bluetooth, and the PowerPC box (S17, postponed on x86).

Order and details in `docs/diseño/S15-hoja-de-ruta.md` and in the logs in `docs/`.

## Trying what exists

You need:

- Rust nightly (with `rustup`, which reads the `rust-toolchain.toml` files).
- The [Bootlin](https://toolchains.bootlin.com/) 2026.08-1 `aarch64be` cross compiler in `~/.local/opt/toolchains/`
  (or the `BOOTLIN` variable pointing to its `bin`). See `toolchains/LEEME.md`.
- `qemu-system-aarch64`, and EDK2 for AArch64 at `/usr/share/edk2/aarch64/QEMU_EFI.fd` (or the `EDK2` variable).
- Python 3.

```sh
make -C kernel prueba          # kernel tests in QEMU raspi4b
make -C kernel arranque        # normal boot in QEMU raspi4b, up to "DashOS en marcha"
make -C kernel prueba-virt     # kernel tests in QEMU virt, booting through UEFI
make -C kernel arranque-virt   # UEFI boot with screen, xHCI and NVMe
```

The JIT benches need Emu68 in `third_party/Emu68`, a submodule (`git submodule update --init --recursive`; how to
build it, in `toolchains/LEEME.md` and `docs/PPC_LOOP.md`), and `qemu-aarch64_be`:

```sh
make -C jit-host run           # a 68k program in the JIT, big-endian
make -C jit-host ORDEN=le run  # the same with the CPU in little-endian (needs qemu-aarch64)
```

On PC you also need `qemu-system-x86_64` and OVMF (EDK2 for x86-64, in `/usr/share/edk2/x64/` or the `OVMF`
variable); with `/dev/kvm` it runs with KVM:

```sh
make -C kernel prueba-x86      # x86 kernel tests in QEMU q35
make -C kernel caja-x86        # the Amiga box with RelevoJIT
make -C kernel x86-uso         # the desktop, to use by hand
make -C kernel vivo-x86        # the live USB stick, with an empty disk next to it to install on
```

### Amiga programs on Linux (experimental, still green)

DashOS's Amiga box also runs as a normal Linux program: it runs 68k AmigaOS programs without emulating the whole
Amiga or using the Kickstart. A JIT translates the 68k code (RelevoJIT on x86-64, Emu68 on AArch64), the AmigaOS
libraries (exec, dos, graphics, intuition...) are native, each Amiga window is a Wayland window and sound goes out
through PulseAudio or PipeWire.

**It is not mature.** Simple programs and some big ones work (HippoPlayer plays, ProTracker 4.1 and Directory Opus 5
open), but many still miss functions (the box says so: `falta: <function>`), others crash (LightWave, OctaMED) and AArch64
still has to be tried on real ARM hardware. Program by program details in `docs/CAJA_LINUX_LOOP.md` (Spanish).

You need Rust nightly, `gcc`, Python 3 and the Emu68 submodule (`git clone --recursive`). On x86-64:

```sh
make -C caja linux-x86                          # caja/build-linux-x86/caja-amiga
caja/build-linux-x86/caja-amiga program [arguments]
CAJA_AMIGAOS=~/my-amigaos caja/build-linux-x86/caja-amiga program   # with the Libs, C, Fonts... of your AmigaOS
```

On AArch64, `make -C caja linux` (with the Bootlin compiler above). Inside, `Linux:` is the Linux root (the program
starts in the current directory), `SYS:` and `Caja:` are the box's drawer and `RAM:` lives in `$XDG_RUNTIME_DIR`.
`-v` tells what it does.

We would like to bring it to **AROS** (x86-64) too. The box already keeps what depends on the system in a platform
layer (`caja/plataforma.h`, with one version for DashOS and one for Linux): it would need one for AROS, with its
windows and sound. Not started yet.

## What is in the repository

| Folder | What |
|---|---|
| `kernel/` | The kernel (Rust) and its tests |
| `usuario/` | Library for programs, and the services: `inicio`, console, USB, SD, NVMe, xHCI, compositor... |
| `uefi/` | The UEFI program that loads the kernel |
| `caja/` | The Amiga box: the JIT's C (Emu68 or RelevoJIT), the native libraries in Rust (`pegamento/`), the chips and the Linux version |
| `caja-linux/` | The Linux box: the virtual machine monitor, the guest and the driver domains |
| `kit/`, `kit-c/` | The interface kit (the MUI model with Material 3) and its C ABI for Dash programs |
| `wayland/`, `puente/` | Wayland messages over channels and keys, and the bridge with the Linux box |
| `archivos/` | DashFS and its tools |
| `amigados/` | OFS and FFS reading, to mount ADF and HDF |
| `shell/`, `ordenes/` | The native AmigaDOS-style Shell and the `SYS:C` commands |
| `sonido/`, `audiodevice/` | The sound service's mixing and the native `audio.device` |
| `paq/` | Paq, the package manager |
| `idioma/`, `locale/` | Languages, catalogs and their texts |
| `iconos-cajas/` | The icons of the boxes' programs (Amiga `.info` and Linux themes) |
| `jit-host/` | Test benches for the Emu68 JITs (68k and PowerPC) as Linux programs |
| `third_party/Emu68` | Emu68 with our changes: submodule, `dashos` branch of FreeMEM/Emu68 |
| `toolchains/` | CMake files and wrappers for the Bootlin compilers |
| `tools/` | Scripts to boot and check in QEMU |
| `docs/diseño/` | The design (S0 onwards) and its summary |
| `docs/referencia/` | Kernel calls and service protocols |
| `docs/spec/` | Hardware specifications written in a clean room |
| `docs/seguridad/` | Kernel audits |
| `docs/*_LOOP.md` | Work logs |
| `PLAN.md` | The plan and every decision taken |

## How the work is done

- **Clean room.** What is not documented is studied by one person (or session), who writes a specification in prose;
  another writes the code from that specification alone. No code is copied from the Amiga ROM or from projects with
  incompatible licences. The rules are in `AGENTS.md`.
- **An oracle.** The same 68k program runs on an emulated Amiga with the real Kickstart and on DashOS, and the
  outputs are compared.
- **Every change with its test**, and security fixes with a hostile program that tries to break the kernel.

## What never goes into the repository

Kickstart ROMs, AmigaOS, AmigaOS 4 or MorphOS images, or any other commercial software. DashOS will use the ROM each
user legally owns; it does not distribute it.

## Licence

DashOS code is MPL-2.0 (`LICENSE`), the same licence as Emu68. Changes to Emu68 files stay MPL-2.0. RedoxFS, the base
of the file system, is MIT.
