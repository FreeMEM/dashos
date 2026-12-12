#!/usr/bin/env python3
"""El invitado de prueba de la caja Linux, en el PC.

Nada de lo que baja o compila va a git: se queda en ~/.cache/dashos-caja-linux/.

    tools/caja_linux_invitado.py preparar   # baja y compila Linux (arm64) y un initramfs con busybox estático
    tools/caja_linux_invitado.py probar     # arranca ese Linux en qemu-system-aarch64 -M virt con el DTB y la carga
                                            # que saca caja-linux/vmm (no los de QEMU)
    tools/caja_linux_invitado.py probar-vhost  # lo mismo, con el disco virtio-blk del crate (cola y peticiones)
                                               # servido a QEMU por vhost-user: lo usa el controlador de Linux

"probar" no usa -kernel ni -dtb de QEMU. El crate coloca la Image, el DTB y el initrd según el protocolo de arranque
de arm64 y escribe un trampolín de seis instrucciones que pone x0 = DTB, x1..x3 = 0 y salta al kernel. QEMU solo
carga esos ficheros en sus direcciones (-device loader) y empieza en el trampolín, en EL1 con la MMU apagada.
Así se prueban el DTB y la carga tal como los usará el hipervisor de DashOS.

Las direcciones de los aparatos son las de la placa virt de QEMU (GIC, PL011, transportes virtio-mmio), porque los
aparatos que ve el invitado en esta prueba son los de QEMU. Se sacaron de su DTB (-M virt,dumpdtb), sin mirar su
código.
"""

import argparse
import gzip
import hashlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import struct
import tarfile
import tempfile
import time
import urllib.request
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
# H9 (caja-linux-apps): con DASHOS_CAJA_APPS=1, la imagen de Arch de los programas grandes (GTK4 y Firefox, con lo del
# rootfs que necesitan puesto al día, en un disco de 6 GB) y en su propia caché: la de siempre no cambia (ni su tamaño,
# que dicen las líneas esperadas de `arranque-virt-arch`).
# linux-apps-grandes: con DASHOS_CAJA_APPS=programas, lo mismo y además los programas grandes de verdad (Chrome, VS Code,
# Claude Desktop, LibreOffice, GIMP, y Blender y OBS en un contenedor de Debian: `tools/caja_linux_programas.py`), en
# `~/.cache/dashos-caja-linux-programas` y un disco de 16 GB.
PROGRAMAS = os.environ.get("DASHOS_CAJA_APPS") == "programas"
APPS = os.environ.get("DASHOS_CAJA_APPS") == "1" or PROGRAMAS
# L2 (docs/CAJA_LINUX_X86_LOOP.md): con DASHOS_CAJA_ARQ=x86_64, el invitado de la caja Linux de x86 (Arch Linux de
# x86-64, su kernel como bzImage), en su propia caché; sin ella, el de ARM, como siempre.
X86 = os.environ.get("DASHOS_CAJA_ARQ") == "x86_64"
CACHE = Path(os.environ.get("DASHOS_CAJA_LINUX_CACHE", Path.home() / ".cache" / ("dashos-caja-linux" + ("-x86" if X86 else "") + ("-programas" if PROGRAMAS else "-apps" if APPS else ""))))
# Para compilar los programas del invitado: el triplete de C y el objetivo de Rust (estático, musl).
TRIPLETE = "x86_64-linux-gnu" if X86 else "aarch64-linux-gnu"
RUST_MUSL = "x86_64-unknown-linux-musl" if X86 else "aarch64-unknown-linux-musl"
TOOLCHAIN = Path.home() / ".local/opt/toolchains/aarch64--musl--stable-2026.08-1/bin/aarch64-buildroot-linux-musl-"
BUSYBOX = "1.37.0"
NUCLEOS = os.cpu_count() or 8

# Lo que se añade al defconfig de arm64 (ya trae virtio-mmio, virtio-blk, virtio-console y el PL011): nada de
# módulos que hagan falta para arrancar.
FRAGMENTO = """
CONFIG_VIRTIO_MMIO=y
CONFIG_VIRTIO_MMIO_CMDLINE_DEVICES=y
CONFIG_VIRTIO_BLK=y
CONFIG_VIRTIO_CONSOLE=y
CONFIG_VIRTIO_NET=y
CONFIG_HVC_DRIVER=y
CONFIG_SERIAL_AMBA_PL011=y
CONFIG_SERIAL_AMBA_PL011_CONSOLE=y
CONFIG_BLK_DEV_INITRD=y
CONFIG_RD_GZIP=y
CONFIG_DEVTMPFS=y
CONFIG_DEVTMPFS_MOUNT=y
CONFIG_EXT4_FS=y
CONFIG_MODULES=n
"""

# El kernel pequeño para la caja de DashOS (Image-caja): tinyconfig y solo lo que hace falta para llegar a busybox con
# los aparatos de la caja (GICv2, temporizador, PSCI, PL011, virtio-mmio: consola y disco). La Image del defconfig
# (74 MB) no cabe en el paquete de arranque de DashOS, que el cargador de UEFI pone en 0x40200000 debajo de lo que
# ocupa EDK2.
FRAGMENTO_CAJA = """
CONFIG_PRINTK=y
CONFIG_PRINTK_TIME=y
CONFIG_BUG=y
CONFIG_MULTIUSER=y
CONFIG_FUTEX=y
CONFIG_EPOLL=y
CONFIG_SIGNALFD=y
CONFIG_TIMERFD=y
CONFIG_EVENTFD=y
CONFIG_SHMEM=y
CONFIG_POSIX_TIMERS=y
CONFIG_HIGH_RES_TIMERS=y
CONFIG_NO_HZ_IDLE=y
CONFIG_KERNEL_MODE_NEON=y
CONFIG_BLK_DEV_INITRD=y
CONFIG_RD_GZIP=y
CONFIG_BINFMT_ELF=y
CONFIG_BINFMT_SCRIPT=y
CONFIG_PROC_FS=y
CONFIG_SYSFS=y
CONFIG_TMPFS=y
CONFIG_DEVTMPFS=y
CONFIG_DEVTMPFS_MOUNT=y
CONFIG_TTY=y
CONFIG_VT=n
CONFIG_UNIX98_PTYS=y
CONFIG_SERIAL_EARLYCON=y
CONFIG_ARM_AMBA=y
CONFIG_SERIAL_AMBA_PL011=y
CONFIG_SERIAL_AMBA_PL011_CONSOLE=y
CONFIG_HVC_DRIVER=y
CONFIG_VIRTIO_MENU=y
CONFIG_VIRTIO=y
CONFIG_VIRTIO_MMIO=y
CONFIG_VIRTIO_CONSOLE=y
CONFIG_BLOCK=y
CONFIG_BLK_DEV=y
CONFIG_VIRTIO_BLK=y
CONFIG_OF=y
CONFIG_ARM_GIC=y
CONFIG_ARM_ARCH_TIMER=y
CONFIG_ARM_PSCI_FW=y
CONFIG_POWER_RESET=y
CONFIG_NET=y
CONFIG_INET=y
CONFIG_UNIX=y
CONFIG_PACKET=y
CONFIG_NETDEVICES=y
CONFIG_NET_CORE=y
CONFIG_VIRTIO_NET=y
CONFIG_MEMORY_BALLOON=y
CONFIG_VIRTIO_BALLOON=y
CONFIG_MODULES=n
"""

# El kernel para Arch Linux ARM en la caja (Image-arch): lo de Image-caja y lo que pide systemd (su README, "REQUIREMENTS":
# cgroups, devtmpfs, inotify, signalfd, timerfd, epoll, fhandle, espacios de nombres, seccomp, autofs, ACL de tmpfs) y
# lo que piden glibc y pacman (futex, flock, AIO, rseq, membarrier, SysV IPC; pacman 7 baja los paquetes en un sandbox
# con Landlock). El disco es un ext4 (la partición de la caja en el NVMe de DashOS, por virtio-blk) y la hora sale del
# PL031 que emula la caja. Con la virtio-gpu de la caja (S25): DRM y su controlador, sin consola de fbdev (la pantalla
# del invitado solo sale en DashOS cuando un programa la usa por KMS). Sin módulos: los de Arch son de su propio kernel (linux-aarch64, una Image de 42 MB que
# necesita los suyos en un initramfs de 15 MB), que no se usa: con 57 MB entre los dos, sin probar, es dudoso que quepa en
# el paquete de arranque de DashOS (la del defconfig, de 74 MB, no cabía). La de aquí mide 7 MB. Con vsock (virtio-vsock):
# por ahí habla el puente de Wayland con DashOS.
# Con zram (intercambio comprimido en la RAM; caja-linux-grandes): glycin, el cargador de imágenes de GTK 4.24, limita
# la memoria de su cargador con la RAM libre más el intercambio libre (su NEWS: hasta el 80 %). Con 256 MB y sin
# intercambio, el hijo que lo lanza muere con SIGSEGV justo después de "Setting process memory limit", antes de ser
# bwrap ("Loader process exited early" y GTK aborta); con 384 MB o con intercambio, carga. `dashos-zram.service` pone un
# zram del tamaño de la RAM. También ayuda a Firefox. zstd comprime más que lz4, y la caja va justa de RAM.
FRAGMENTO_ARCH = FRAGMENTO_CAJA + """
CONFIG_LOCALVERSION="-caja"
CONFIG_SYSVIPC=y
CONFIG_POSIX_MQUEUE=y
CONFIG_FHANDLE=y
CONFIG_FILE_LOCKING=y
CONFIG_AIO=y
CONFIG_IO_URING=y
CONFIG_ADVISE_SYSCALLS=y
CONFIG_MEMBARRIER=y
CONFIG_RSEQ=y
CONFIG_KCMP=y
CONFIG_CROSS_MEMORY_ATTACH=y
CONFIG_SYSCTL=y
CONFIG_PROC_SYSCTL=y
CONFIG_INOTIFY_USER=y
CONFIG_FANOTIFY=y
CONFIG_AUTOFS_FS=y
CONFIG_TMPFS_POSIX_ACL=y
CONFIG_TMPFS_XATTR=y
CONFIG_EXT4_FS=y
CONFIG_EXT4_USE_FOR_EXT2=y
CONFIG_EXT4_FS_POSIX_ACL=y
CONFIG_EXT4_FS_SECURITY=y
CONFIG_FS_POSIX_ACL=y
CONFIG_UEVENT_HELPER=n
CONFIG_FW_LOADER_USER_HELPER=n
CONFIG_CGROUPS=y
CONFIG_MEMCG=y
CONFIG_BLK_CGROUP=y
CONFIG_CGROUP_SCHED=y
CONFIG_FAIR_GROUP_SCHED=y
CONFIG_CFS_BANDWIDTH=y
CONFIG_CGROUP_PIDS=y
CONFIG_CGROUP_FREEZER=y
CONFIG_CPUSETS=y
CONFIG_CGROUP_CPUACCT=y
CONFIG_CGROUP_BPF=y
CONFIG_BPF_SYSCALL=y
CONFIG_NAMESPACES=y
CONFIG_UTS_NS=y
CONFIG_IPC_NS=y
CONFIG_USER_NS=y
CONFIG_PID_NS=y
CONFIG_NET_NS=y
CONFIG_SECCOMP=y
CONFIG_SECCOMP_FILTER=y
CONFIG_PSI=y
CONFIG_KEYS=y
CONFIG_IPV6=y
CONFIG_UNIX_DIAG=y
CONFIG_INET_DIAG=y
CONFIG_RTC_CLASS=y
CONFIG_RTC_HCTOSYS=y
CONFIG_RTC_DRV_PL031=y
CONFIG_MAGIC_SYSRQ=y
CONFIG_SECURITY=y
CONFIG_SECURITY_LANDLOCK=y
CONFIG_LSM="landlock"
CONFIG_VSOCKETS=y
CONFIG_VIRTIO_VSOCKETS=y
CONFIG_MEMFD_CREATE=y
CONFIG_DRM=y
CONFIG_DRM_VIRTIO_GPU=y
CONFIG_DRM_VIRTIO_GPU_KMS=y
CONFIG_DRM_FBDEV_EMULATION=n
CONFIG_SYNC_FILE=y
CONFIG_UDMABUF=y
CONFIG_ZRAM=y
CONFIG_ZRAM_BACKEND_ZSTD=y
CONFIG_ZRAM_BACKEND_LZ4=y
CONFIG_ZRAM_DEF_COMP_ZSTD=y
"""

# L2: lo mismo para x86-64 (bzImage-arch). Lo de ARM fuera (AMBA, PL011, GIC, temporizador, PSCI, árbol de
# dispositivos, NEON, PL031) y lo de la máquina del monitor de x86 (caja-linux/vmm/src/x86/, como en
# caja-linux/dominios/x86_ntfs.config): sin ACPI ni PCI, la tabla MP con el APIC local y el IOAPIC, los aparatos
# virtio-mmio por la línea de órdenes, la consola 8250 en COM1 (earlyprintk) y la hora del CMOS. Con el sonido de la
# caja (virtio-sound, S19; todo es una caja, tarea 4): ALSA y su controlador de virtio.
_SOLO_ARM = ("CONFIG_ARM_", "CONFIG_SERIAL_AMBA_PL011", "CONFIG_KERNEL_MODE_NEON", "CONFIG_OF=", "CONFIG_RTC_DRV_PL031")
FRAGMENTO_ARCH_X86 = "\n".join(l for l in FRAGMENTO_ARCH.splitlines() if not l.startswith(_SOLO_ARM)) + """
CONFIG_64BIT=y
CONFIG_SMP=y
CONFIG_NR_CPUS=8
CONFIG_X86_LOCAL_APIC=y
CONFIG_X86_IO_APIC=y
CONFIG_X86_MPPARSE=y
CONFIG_X86_X2APIC=n
CONFIG_ACPI=n
CONFIG_PCI=n
CONFIG_HYPERVISOR_GUEST=n
CONFIG_PARAVIRT=n
CONFIG_DMI=n
CONFIG_X86_MCE=n
CONFIG_RANDOMIZE_BASE=n
CONFIG_IA32_EMULATION=n
CONFIG_HZ_100=y
CONFIG_VIRTIO_MMIO_CMDLINE_DEVICES=y
CONFIG_EARLY_PRINTK=y
CONFIG_SERIAL_8250=y
CONFIG_SERIAL_8250_CONSOLE=y
CONFIG_RTC_DRV_CMOS=y
CONFIG_PARTITION_ADVANCED=y
CONFIG_EFI_PARTITION=n
CONFIG_MSDOS_PARTITION=n
CONFIG_SOUND=y
CONFIG_SND=y
CONFIG_SND_PROC_FS=y
CONFIG_SND_DRIVERS=y
CONFIG_SND_VIRTIO=y
CONFIG_FUSE_FS=y
CONFIG_VIRTIO_FS=y
"""

INIT = r"""#!/bin/sh
mount -t proc proc /proc
mount -t sysfs sys /sys
mount -t devtmpfs dev /dev 2>/dev/null
busybox --install -s /bin 2>/dev/null
hostname caja
echo "caja-linux: init en marcha"
echo "caja-linux: $(busybox | head -1)"
echo "caja-linux: kernel $(uname -r) $(uname -m)"
echo "caja-linux: cpus $(grep -c ^processor /proc/cpuinfo), nproc $(nproc), en línea $(cat /sys/devices/system/cpu/online)"
echo "caja-linux: memoria $(grep MemTotal /proc/meminfo)"
echo "caja-linux: virtio $(ls /sys/bus/virtio/devices | tr '\n' ' ')"
for d in /sys/bus/virtio/devices/*; do echo "caja-linux:   $(basename $d) id=$(cat $d/device) $(basename $(readlink $d/driver) 2>/dev/null)"; done
echo "caja-linux: consola $(cat /sys/class/tty/console/active)"
if [ -b /dev/vda ]; then echo "caja-linux: vda $(cat /sys/block/vda/size) sectores, primeros bytes: $(head -c 16 /dev/vda)"; fi
# En la caja de DashOS (caja.escribir en la línea de órdenes): escribe en el sector 8, y el servicio lo mira al acabar.
if grep -q caja.escribir /proc/cmdline && [ -b /dev/vda ]; then
  echo -n ESCRITO-POR-LINUX | dd of=/dev/vda bs=512 seek=8 conv=fsync 2>/dev/null && sync
  echo "caja-linux: escrito en vda: $(dd if=/dev/vda bs=512 skip=8 count=1 2>/dev/null | head -c 17)"
fi
# Con un disco de 8 MiB o más (el de probar-vhost): suma de todo, y copia del primer MiB a los 4 MiB.
if [ -b /dev/vda ] && [ "$(cat /sys/block/vda/size)" -ge 16384 ]; then
  echo "caja-linux: md5 vda $(md5sum /dev/vda | cut -d' ' -f1)"
  dd if=/dev/vda of=/dev/vda bs=65536 count=16 seek=64 conv=fsync 2>/dev/null && sync
  echo "caja-linux: copia hecha, md5 4M $(dd if=/dev/vda bs=65536 skip=64 count=16 2>/dev/null | md5sum | cut -d' ' -f1)"
fi
# La red: en QEMU, 10.0.2.15 es la de quien tenga la tarjeta; en la caja de DashOS, DashOS. El invitado, la 16.
if [ -e /sys/class/net/eth0 ]; then
  ifconfig lo 127.0.0.1 up
  ifconfig eth0 10.0.2.16 netmask 255.255.255.0 up
  route add default gw 10.0.2.2 2>/dev/null
  echo "caja-linux: eth0 $(cat /sys/class/net/eth0/address) mtu $(cat /sys/class/net/eth0/mtu)"
  echo "caja-linux: ping $(ping -c 3 -W 3 10.0.2.2 | grep packets)"
fi
# Varias vCPU (caja.paralelo en la línea de órdenes): el mismo trabajo de CPU tantas veces como CPU haya, seguidas y
# a la vez, con lo que tarda cada tanda (reloj del invitado) y el tiempo de usuario que se llevó cada CPU.
if grep -q caja.paralelo /proc/cmdline; then
  n=$(nproc)
  trabajo() { i=0; while [ $i -lt 20000 ]; do i=$((i+1)); done; }
  t0=$(cut -d' ' -f1 /proc/uptime)
  k=0; while [ $k -lt $n ]; do trabajo; k=$((k+1)); done
  t1=$(cut -d' ' -f1 /proc/uptime)
  k=0; while [ $k -lt $n ]; do trabajo & k=$((k+1)); done; wait
  t2=$(cut -d' ' -f1 /proc/uptime)
  echo "caja-linux: paralelo $n trabajos: seguidos $(awk "BEGIN{print $t1-$t0}") s, a la vez $(awk "BEGIN{print $t2-$t1}") s"
  echo "caja-linux: usuario por cpu (tics): $(grep '^cpu[0-9]' /proc/stat | awk '{printf "%s %s ", $1, $2}')"
fi
grep -E 'GIC|virtio|uart|arch_timer|IPI[01]:' /proc/interrupts | sed 's/^/caja-linux: irq /'
echo "caja-linux: psci $(dmesg | grep -o 'PSCIv[0-9.]* detected in firmware' | head -1)"
echo "caja-linux: fin de la prueba"
# Con una ventana de terminal en DashOS (caja.terminal): una shell interactiva en hvc0, con su terminal de control,
# hasta que se sale de ella (exit o poweroff -f).
if grep -q caja.terminal /proc/cmdline; then
  export HOME=/ TERM=vt102 PS1='caja:\w# '
  echo "caja-linux: terminal lista"
  (setsid cttyhack sh)
fi
poweroff -f
"""


def run(*cmd, **kw):
    print("+", " ".join(str(c) for c in cmd), flush=True)
    subprocess.run([str(c) for c in cmd], check=True, **kw)


def bajar(url, destino):
    if destino.exists():
        return
    print("bajando", url, flush=True)
    tmp = destino.with_suffix(destino.suffix + ".part")
    with urllib.request.urlopen(url) as r, open(tmp, "wb") as f:
        shutil.copyfileobj(r, f)
    tmp.rename(destino)


def version_linux():
    with urllib.request.urlopen("https://www.kernel.org/releases.json") as r:
        datos = json.load(r)
    for rel in datos["releases"]:
        if rel["moniker"] == "longterm" and rel["version"].startswith("6.18."):
            return rel["version"]
    raise SystemExit("no encuentro la 6.18 en kernel.org")


def kernel():
    imagen = CACHE / "Image"
    if imagen.exists():
        print("ya está", imagen)
        return
    v = version_linux()
    tar = CACHE / f"linux-{v}.tar.xz"
    bajar(f"https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-{v}.tar.xz", tar)
    fuente = CACHE / f"linux-{v}"
    if not fuente.exists():
        run("tar", "-xf", tar, "-C", CACHE)
    salida = CACHE / "linux-build"
    salida.mkdir(exist_ok=True)
    mk = ["make", "-C", fuente, f"O={salida}", "ARCH=arm64", "LLVM=1", f"-j{NUCLEOS}"]
    run(*mk, "defconfig")
    (salida / "caja.config").write_text(FRAGMENTO)
    run(fuente / "scripts/kconfig/merge_config.sh", "-m", "-O", salida, salida / ".config", salida / "caja.config",
        cwd=fuente)
    run(*mk, "olddefconfig")
    run(*mk, "Image")
    shutil.copy(salida / "arch/arm64/boot/Image", imagen)


def kernel_pequeno(nombre="Image-caja", fragmento=FRAGMENTO_CAJA, carpeta="linux-build-caja"):
    """Una Image de tinyconfig con `fragmento`, para el paquete de arranque de DashOS: Image-caja (busybox) o Image-arch
    (Arch Linux ARM con systemd)."""
    imagen = CACHE / nombre
    salida = CACHE / carpeta
    # La configuración con que se hizo la Image: si cambia el fragmento, se vuelve a compilar (sobre lo ya compilado).
    hecha = salida / "caja.config.hecha"
    if imagen.exists() and hecha.exists() and hecha.read_text() == fragmento:
        print("ya está", imagen)
        return
    # Las fuentes de la 6.18 que ya estén bajadas; si no hay, la última de kernel.org.
    ya = sorted(CACHE.glob("linux-6.18.*/Makefile"), key=lambda m: [int(x) for x in m.parent.name[6:].split(".")])
    if ya:
        fuente = ya[-1].parent
    else:
        v = version_linux()
        tar = CACHE / f"linux-{v}.tar.xz"
        bajar(f"https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-{v}.tar.xz", tar)
        fuente = CACHE / f"linux-{v}"
        if not fuente.exists():
            run("tar", "-xf", tar, "-C", CACHE)
    salida.mkdir(exist_ok=True)
    mk = ["make", "-C", fuente, f"O={salida}", "ARCH=x86" if X86 else "ARCH=arm64", "LLVM=1", f"-j{NUCLEOS}"]
    run(*mk, "tinyconfig")
    (salida / "caja.config").write_text(fragmento)
    run(fuente / "scripts/kconfig/merge_config.sh", "-m", "-O", salida, salida / ".config", salida / "caja.config",
        cwd=fuente)
    run(*mk, "olddefconfig")
    config = (salida / ".config").read_text()
    faltan = [l for l in fragmento.split() if l.endswith("=y") and l not in config.splitlines()]
    if faltan:
        print("aviso: no quedaron en la configuración:", " ".join(faltan))
    run(*mk, "bzImage" if X86 else "Image")
    shutil.copy(salida / ("arch/x86/boot/bzImage" if X86 else "arch/arm64/boot/Image"), imagen)
    hecha.write_text(fragmento)


def kernel_caja():
    """Image-caja: la de tinyconfig con FRAGMENTO_CAJA, para el paquete de arranque de DashOS."""
    kernel_pequeno()


def busybox():
    binario = CACHE / "busybox"
    if binario.exists():
        print("ya está", binario)
        return
    tar = CACHE / f"busybox-{BUSYBOX}.tar.bz2"
    bajar(f"https://busybox.net/downloads/busybox-{BUSYBOX}.tar.bz2", tar)
    fuente = CACHE / f"busybox-{BUSYBOX}"
    if not fuente.exists():
        run("tar", "-xf", tar, "-C", CACHE)
    mk = ["make", "-C", fuente, f"CROSS_COMPILE={TOOLCHAIN}", f"-j{NUCLEOS}"]
    run(*mk, "defconfig")
    cfg = fuente / ".config"
    texto = cfg.read_text()
    # Estático; tc no compila con las cabeceras nuevas del kernel.
    texto = texto.replace("# CONFIG_STATIC is not set", "CONFIG_STATIC=y")
    texto = texto.replace("CONFIG_TC=y", "# CONFIG_TC is not set")
    # La aceleración de SHA de 1.37 solo compila en x86.
    texto = texto.replace("CONFIG_SHA1_HWACCEL=y", "# CONFIG_SHA1_HWACCEL is not set")
    texto = texto.replace("CONFIG_SHA256_HWACCEL=y", "# CONFIG_SHA256_HWACCEL is not set")
    cfg.write_text(texto)
    run(*mk, "oldconfig", input=b"\n" * 200)
    run(*mk, "busybox")
    shutil.copy(fuente / "busybox", binario)


def cpio_newc(entradas):
    """Un archivo cpio "newc" (el que lee el kernel para el initramfs). entradas: (nombre, modo, datos, rdev)."""
    out = io.BytesIO()
    ino = 1
    for nombre, modo, datos, rdev in entradas + [("TRAILER!!!", 0, b"", (0, 0))]:
        nb = nombre.encode() + b"\0"
        cab = "070701" + "".join(f"{x:08x}" for x in (
            ino, modo, 0, 0, 1, 0, len(datos), 0, 0, rdev[0], rdev[1], len(nb), 0))
        out.write(cab.encode() + nb)
        out.write(b"\0" * (-(110 + len(nb)) % 4))
        out.write(datos)
        out.write(b"\0" * (-len(datos) % 4))
        ino += 1
    return out.getvalue()


def initramfs():
    destino = CACHE / "initramfs.cpio.gz"
    bb = (CACHE / "busybox").read_bytes()
    entradas = []
    for d in ("bin", "sbin", "dev", "proc", "sys", "etc", "tmp", "usr", "usr/bin", "usr/sbin"):
        entradas.append((d, 0o040755, b"", (0, 0)))
    entradas.append(("dev/console", 0o020600, b"", (5, 1)))
    entradas.append(("bin/busybox", 0o100755, bb, (0, 0)))
    for applet in ("sh", "mount", "echo", "cat", "ls", "grep", "head", "tr", "uname", "basename", "readlink",
                   "sed", "dmesg", "poweroff", "md5sum", "dd", "sync", "cut", "ifconfig", "ping"):
        entradas.append((f"bin/{applet}", 0o120777, b"busybox", (0, 0)))
    entradas.append(("init", 0o100755, INIT.encode(), (0, 0)))
    destino.write_bytes(gzip.compress(cpio_newc(entradas)))
    print("initramfs:", destino, destino.stat().st_size, "bytes")


def disco():
    """Un disco de prueba de 1 MiB con un texto conocido al principio."""
    destino = CACHE / "disco.img"
    datos = bytearray(1 << 20)
    marca = b"DISCO-CAJA-LINUX"
    datos[: len(marca)] = marca
    destino.write_bytes(bytes(datos))


def preparar(_args):
    CACHE.mkdir(parents=True, exist_ok=True)
    busybox()
    initramfs()
    disco()
    kernel()
    kernel_caja()


# --- Arch Linux ARM (aarch64) en la caja ---
#
# El rootfs oficial (ArchLinuxARM-aarch64-latest.tar.gz) se baja de os.archlinuxarm.org y se comprueba con su MD5 y con
# su firma, hecha por la clave de compilación de Arch Linux ARM: la huella está en archlinuxarm.org/about/package-signing
# y la clave pública, en el propio rootfs (archlinuxarm-keyring), así que lo que cuenta es que la huella case.
# Con él se hace el disco del NVMe, como el de un DashOS instalado con su caja Linux: una GPT con dos particiones. La 1,
# la de DashOS (7 MB, del MB 1 al 8): `poner-dashos` copia en ella el RedoxFS del disco de las pruebas
# (`tools/disco_archivos.py`), para que el sistema tenga su servicio de archivos como siempre. La 2, la de la caja Linux
# (su tipo, `TIPO_CAJA_LINUX`, es el que busca el servicio de disco de DashOS, `dashos::particiones`), con un ext4
# hecho por mke2fs desde el tar (`mke2fs -d fichero.tar`, e2fsprogs 1.47.1 o más): conserva dueños, permisos y
# atributos sin ser root.
ARCH = CACHE / "arch"
ARCH_URL = "http://os.archlinuxarm.org/os/ArchLinuxARM-aarch64-latest.tar.gz"
ARCH_HUELLA = "68B3537F39A313B3E574D06777193F152BDBE6A6"
TIPO_CAJA_LINUX = "d0a18dbf-bbf4-4b0e-8627-ce5006b50018"
TIPO_DASHOS = "d0a18dbf-bbf4-4b0e-8627-ce5006b50017"
DISCO_ARCH = ARCH / "disco-arch.img"
# 4 GB; 6 con DASHOS_CAJA_APPS=1 (H9, caja-linux-apps: GTK4 y Firefox con lo que piden ocupan 1,2 GB más).
# 16 con DASHOS_CAJA_APPS=programas (linux-apps-grandes: unos 9 GB de sistema y programas, y sitio para usarlos).
# 12 la de x86 con DASHOS_CAJA_APPS=1 (S48: con Flatpak, un programa de Flathub trae su runtime, de 1 a 2 GB, y poner
# Arch al día necesita sitio).
TAM_DISCO_ARCH = (16 if PROGRAMAS else 12 if APPS and X86 else 6 if APPS else 4) << 30
# La partición de DashOS: del MB 1 al 8, lo mismo que el RedoxFS del disco de las pruebas (`nvme.img`, 8 MB).
INICIO_DASHOS = 1 << 20
TAM_DASHOS = 7 << 20
INICIO_PARTICION = 8 << 20
# El final del disco: la copia de la GPT (33 sectores) y un MB de margen.
TAM_PARTICION_ARCH = TAM_DISCO_ARCH - INICIO_PARTICION - (1 << 20)
# S29 y S48: detrás del ext4, en la partición de `disco-x86`, el sitio de la instantánea de la caja (lo que cambia el
# invitado tras tomarla, en trozos de 64 KB; `caja-linux/vmm/src/instantanea.rs`). 4 GB: una puesta al día de Arch
# grande cambia 1 o 2 GB.
ZONA_INSTANTANEA = 4 << 30
TROZO_INSTANTANEA = 128
MARCA_INSTANTANEA = b"DASHOS-INSTANT-1"

# Lo que se cambia en el rootfs (lo mínimo). Rutas como en el tar ("./etc/...").
ARCH_FICHEROS = {
    "./etc/hostname": "caja\n",
    # La raíz la monta el kernel (root=/dev/vda rw); sin fsck al arrancar.
    "./etc/fstab": "# La caja Linux de DashOS: la partición de la caja en el NVMe, por virtio-blk.\n"
                   "/dev/vda  /  ext4  rw,relatime  0 0\n",
    # La consola es hvc0 (virtio-console), que es la terminal de la caja en el escritorio de DashOS: allí entra root
    # solo, sin contraseña (la de root sigue siendo la de serie de Arch Linux ARM, "root", para las demás).
    "./etc/systemd/system/serial-getty@hvc0.service.d/autologin.conf":
        "[Service]\nExecStart=\nExecStart=-/sbin/agetty --autologin root --noreset --noclear --keep-baud "
        "115200,57600,38400,9600 - ${TERM}\n",
}
# Servicios apagados: timesyncd (iría a servidores de NTP de fuera; la hora la da el PL031 de la caja), el primer
# arranque interactivo (pediría idioma y contraseña por la consola) y sshd (genera sus claves al primer arranque: un
# minuto largo en QEMU sin aceleración, y nadie entra por SSH a la caja).
ARCH_MASCARAS = ["systemd-timesyncd.service", "systemd-firstboot.service", "sshdgenkeys.service", "sshd.service"]
ARCH_QUITAR = {"./etc/systemd/system/sysinit.target.wants/systemd-timesyncd.service",
               "./etc/systemd/system/multi-user.target.wants/sshd.service",
               "./etc/systemd/system/dbus-org.freedesktop.timesync1.service"}


# El puente de Wayland (H9): el servicio que lo arranca solo (con el socket en /run/wayland-0) y WAYLAND_DISPLAY para
# las shells. Los programas de Linux se conectan a él como a cualquier compositor; él lo pasa a DashOS por vsock.
ARCH_FICHEROS.update({
    "./etc/systemd/system/dashos-puente.service":
        "[Unit]\nDescription=Puente de Wayland de DashOS: las ventanas de Linux, en el escritorio de DashOS (vsock)\n\n"
        "[Service]\nExecStart=/usr/local/bin/puente /run/wayland-0 vsock:5000\nRestart=always\nRestartSec=1\n\n"
        "[Install]\nWantedBy=multi-user.target\n",
    "./etc/profile.d/dashos-wayland.sh":
        "# La caja Linux de DashOS: los programas gráficos van al puente de Wayland (sus ventanas salen en DashOS).\n"
        "export WAYLAND_DISPLAY=/run/wayland-0\n"
        "# WebKitGTK (los programas de Tauri, como ArtCraft): sin GPU, su pintado por DMA-BUF deja la ventana vacía y\n"
        "# transparente; con su modo de composición, deja de pintar al perder el foco (pruebas de uso, 2026-12-11). Lo mismo\n"
        "# en el entorno del agente (dashos-como).\n"
        "export WEBKIT_DISABLE_DMABUF_RENDERER=1 WEBKIT_DISABLE_COMPOSITING_MODE=1\n"
        "# El bus de sesión del agente (dashos-agente): lo que se abre desde la terminal habla con lo que abrió DashOS. El de\n"
        "# root es el del agente; el de una persona, el suyo (dashos-como).\n"
        "if [ \"$(id -u)\" = 0 ]; then export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/dashos-bus\n"
        "elif [ -S \"/run/dashos/$(id -u)/bus\" ]; then export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/dashos/$(id -u)/bus; fi\n",
    # foot: sin el "pool" de 512 MB con que desplaza el texto (el compositor de DashOS no admite pools de más de 64 MB,
    # ni el puente memorias de más de 16 MB): con 0, un búfer por cuadro, como cualquier programa.
    "./etc/xdg/foot/foot.ini":
        "# La caja Linux de DashOS.\n[main]\nfont=DejaVu Sans Mono:size=11\n\n[tweak]\nmax-shm-pool-size-mb=0\n",
})
# La prueba de foot (`make arranque-virt-wayland`): abre foot con una shell que dice por hvc0 (la terminal de la caja,
# que va al registro de DashOS) que está lista y lo que se teclee en su ventana.
ARCH_GUIONES = {
    "./usr/local/bin/prueba-foot":
        "#!/bin/sh\n# Una terminal de Wayland de verdad (foot) en una ventana de DashOS; lo que se teclea en ella sale por hvc0.\n"
        "export LANG=C.UTF-8\nexec foot -W 50x8 -T 'foot en DashOS' sh -c 'echo \"foot: lista\" > /dev/hvc0; echo \"Hola desde foot, en Arch Linux ARM, en DashOS\"; "
        "read x; echo \"foot: leido $x\" > /dev/hvc0; echo \"leido: $x\"; sleep 3'\n",
}
# H9 (caja-linux-apps): un programa grande de GTK4 y Firefox, dibujados por la CPU (sin GPU en la caja), sin D-Bus ni
# accesibilidad (sin sesión de D-Bus, at-spi esperaría su bus). Cada uno dice por hvc0 cuándo empieza (el guion mide
# desde ahí hasta su primera ventana en DashOS).
ARCH_GUIONES.update({
    "./usr/local/bin/prueba-gtk":
        "#!/bin/sh\n# GTK4 en una ventana de DashOS: gtk4-widget-factory (o lo que se pida), dibujado con cairo. Los cargadores\n"
        "# de imágenes de GTK (glycin) van en su caja de bwrap, como en cualquier Arch; con poca RAM necesitan el\n"
        "# intercambio de dashos-zram.service (sin él, el cargador muere al empezar y GTK aborta).\n"
        "export LANG=C.UTF-8 GSK_RENDERER=cairo GDK_BACKEND=wayland GDK_DISABLE=gl,vulkan GTK_A11Y=none NO_AT_BRIDGE=1\n"
        "echo \"gtk: empieza\" > /dev/hvc0\n"
        "exec \"${@:-gtk4-widget-factory}\"\n",
    "./usr/local/bin/prueba-firefox":
        "#!/bin/sh\n# Firefox en una ventana de DashOS, por Wayland y sin GPU (WebRender por software), con un solo proceso de\n"
        "# contenido. Con el zram de dashos-zram.service le basta (512 MB de RAM); sin ningún intercambio, uno en el disco.\n"
        "# Como root (las pruebas), el perfil en /tmp/ff; como una persona (desde el dock), el suyo, en su carpeta.\n"
        "if [ \"$(id -u)\" = 0 ]; then\n"
        "  if [ -z \"$(swapon --noheadings)\" ]; then fallocate -l 768M /swap && chmod 600 /swap && mkswap -q /swap && swapon /swap; fi\n"
        "  perfil=/tmp/ff\nelse\n  perfil=$HOME/.mozilla/firefox/dashos\nfi\n"
        "mkdir -p \"$perfil\"\n"
        "cat > \"$perfil/user.js\" <<'FIN'\n"
        "user_pref(\"dom.ipc.processCount\", 1);\n"
        "user_pref(\"fission.autostart\", false);\n"
        "user_pref(\"browser.shell.checkDefaultBrowser\", false);\n"
        "user_pref(\"browser.startup.homepage_override.mstone\", \"ignore\");\n"
        "user_pref(\"browser.aboutwelcome.enabled\", false);\n"
        "user_pref(\"datareporting.policy.dataSubmissionEnabled\", false);\n"
        "user_pref(\"toolkit.telemetry.reportingpolicy.firstRun\", false);\n"
        "user_pref(\"app.update.enabled\", false);\n"
        "user_pref(\"browser.tabs.remote.autostart\", true);\n"
        "FIN\n"
        "# Sin la ventana de avisos de fallo (crashreporter): salía vacía (docs/bitacoras/linux-apps-grandes.md). Si\n"
        "# Firefox cae, se cierra sin más, y se dice por hvc0.\n"
        "export LANG=C.UTF-8 MOZ_ENABLE_WAYLAND=1 GDK_BACKEND=wayland GTK_A11Y=none NO_AT_BRIDGE=1 MOZ_CRASHREPORTER_DISABLE=1\n"
        "echo \"firefox: empieza\" > /dev/hvc0\n"
        "# Desde el dock (DASHOS_FIREFOX_REMOTO, dashos-abrir-firefox): sin --no-remote, para que abrirlo otra vez le pida una\n"
        "# ventana a este por D-Bus en vez de decir que ya está en marcha.\n"
        "remoto=--no-remote; [ -n \"$DASHOS_FIREFOX_REMOTO\" ] && remoto=\n"
        "firefox $remoto --profile \"$perfil\" \"${1:-file:///usr/local/share/dashos/hola.html}\"\n"
        "r=$?\n[ $r -ne 0 ] && echo \"firefox: acaba con $r\" > /dev/hvc0\nexit $r\n",
})
ARCH_FICHEROS.update({
    "./usr/local/share/dashos/hola.html":
        "<!doctype html><meta charset=utf-8><title>Firefox en DashOS</title>"
        "<body style='font-family:sans-serif;background:#f3edf7;color:#1d1b20;margin:32px'>"
        "<h1>Hola desde Firefox</h1><p>Arch Linux " + ("de x86-64" if X86 else "ARM") + " en la caja Linux de DashOS, por Wayland.</p>"
        "<p><input value='texto para copiar'></p></body>\n",
})
# Hostil (caja-linux-grandes): un programa del invitado que se come toda su memoria. `tail` guarda una "línea" de
# /dev/zero que no acaba nunca: crece hasta llenar la RAM y el intercambio, y Linux lo mata (OOM). Lo que pasó, por hvc0.
ARCH_GUIONES["./usr/local/bin/prueba-come-memoria"] = (
    "#!/bin/sh\n# Un programa que se come toda la memoria del invitado (tail de /dev/zero): Linux tiene que matarlo.\n"
    "echo \"hostil memoria: empieza con $(free -m | awk '/^Mem:/ {print $2}') MB de RAM y "
    "$(free -m | awk '/^Swap:/ {print $2}') MB de intercambio\" > /dev/hvc0\n"
    "t0=$(cut -d' ' -f1 /proc/uptime)\ntail /dev/zero\nr=$?\nt1=$(cut -d' ' -f1 /proc/uptime)\n"
    "echo \"hostil memoria: tail acabó con $r a los $(awk \"BEGIN {print $t1 - $t0}\") s\" > /dev/hvc0\n"
    "dmesg | grep -i 'out of memory' | tail -1 | sed 's/^/hostil memoria: /' > /dev/hvc0\n")
# GTK4 para el guion, sin teclear con su ventana delante (con 800 x 600 es más grande que la pantalla y tapa la terminal
# de la caja): la abre, deja $PAUSA_GTK s (300) para que el guion la pruebe (emergentes, mover, redimensionar), lanza el
# hostil de la memoria con ella abierta, dice que sigue vivo y la cierra.
ARCH_GUIONES["./usr/local/bin/prueba-gtk-guion"] = (
    "#!/bin/sh\n# GTK4 y, con ella abierta, el hostil de la memoria; lo que pasa, por hvc0.\n"
    "prueba-gtk \"$@\" &\nsleep ${PAUSA_GTK:-300}\nprueba-come-memoria\n"
    "echo \"gtk: sigue viva tras el hostil\" > /dev/hvc0\nsleep 30\npkill -f gtk4-widget-factory\nsleep 3\n"
    "echo \"gtk: hecho\" > /dev/hvc0\n")
# Lo que gasta de memoria el invitado, en una línea por hvc0 (para el guion, que no teclea bien "|"): RAM, intercambio,
# lo que ocupa comprimido el zram y los tres procesos más grandes.
ARCH_GUIONES["./usr/local/bin/prueba-memoria"] = (
    "#!/bin/sh\n# Una línea con la memoria del invitado: RAM e intercambio usados, el zram y los procesos más grandes.\n"
    "z=$(awk '{printf \"%d MB en %d MB\", $1 / 1048576, $3 / 1048576}' /sys/block/zram0/mm_stat 2>/dev/null)\n"
    "echo \"memoria: $(free -m | awk '/^Mem:/ {printf \"RAM %d de %d MB\", $3, $2} /^Swap:/ {printf \", intercambio %d de %d MB\", $3, $2}')"
    ", zram $z; $(ps -eo rss=,comm= --sort=-rss | head -3 | awk '{printf \"%s %d MB; \", $2, $1 / 1024}')\" > /dev/hvc0\n")
# Firefox para el guion (`make arranque-virt-wayland`; su ventana tapa la terminal de la caja: el guion teclea en Firefox,
# no en ella, firefox-entrada): con la página del disco, lo que gasta a los $1 s (150) y, otra vez, con una página de
# verdad por la red de la caja y lo que gasta a los $2 s. `pkill -x`: sin él, `pkill firefox` mata también a este guion
# (su nombre lo lleva).
ARCH_GUIONES["./usr/local/bin/prueba-firefox-guion"] = (
    "#!/bin/sh\n# Firefox con hola.html y luego con https://example.org; lo que gasta cada vez, por hvc0.\n"
    "prueba-firefox &\nsleep ${1:-150}\nprueba-memoria\npkill -x firefox\nsleep 8\n"
    "prueba-firefox https://example.org &\nsleep ${2:-150}\nprueba-memoria\npkill -x firefox\nsleep 5\n"
    "echo \"firefox: hecho\" > /dev/hvc0\n")
# El intercambio comprimido en la RAM (zram del tamaño de la RAM, con más prioridad que un fichero de intercambio). Solo
# si el kernel lo tiene: con un Image-arch viejo el servicio no se ejecuta y systemd sigue en "running".
ARCH_GUIONES["./usr/local/lib/dashos/zram"] = (
    "#!/bin/sh\n# dashos-zram.service: /dev/zram0 como intercambio, del tamaño de la RAM, comprimido con zstd.\n"
    "set -e\nkb=$(awk '/^MemTotal:/ {print $2}' /proc/meminfo)\n"
    "echo zstd > /sys/block/zram0/comp_algorithm 2>/dev/null || true\n"
    "echo $((kb * 1024)) > /sys/block/zram0/disksize\nmkswap -q /dev/zram0\nswapon -p 100 /dev/zram0\n"
    "# Más memoria libre de reserva (zram necesita algo para comprimir: con la de serie, kswapd avisaba de que no\n"
    "# la encontraba) y de página en página al leer del intercambio, que aquí no es un disco.\n"
    "echo $((kb / 32)) > /proc/sys/vm/min_free_kbytes\necho 0 > /proc/sys/vm/page-cluster\n")
ARCH_FICHEROS["./etc/systemd/system/dashos-zram.service"] = (
    "[Unit]\nDescription=Intercambio comprimido en la RAM (zram) de la caja Linux de DashOS\n"
    "ConditionPathExists=/sys/block/zram0\nDefaultDependencies=no\nBefore=swap.target\n\n"
    "[Service]\nType=oneshot\nRemainAfterExit=yes\nExecStart=/usr/local/lib/dashos/zram\n\n"
    "[Install]\nWantedBy=swap.target\n")
# L6: la red en x86 (el rootfs de arranque de Arch no la trae puesta, el de Arch Linux ARM sí): systemd-networkd con DHCP
# en la tarjeta virtio de la caja, y systemd-resolved para los nombres.
if X86:
    ARCH_FICHEROS["./etc/systemd/network/20-caja.network"] = "[Match]\nName=en* eth*\n\n[Network]\nDHCP=yes\n"
    ARCH_ENLACES_X86 = {
        "./etc/systemd/system/multi-user.target.wants/systemd-networkd.service": "/usr/lib/systemd/system/systemd-networkd.service",
        "./etc/systemd/system/sockets.target.wants/systemd-networkd.socket": "/usr/lib/systemd/system/systemd-networkd.socket",
        "./etc/systemd/system/multi-user.target.wants/systemd-resolved.service": "/usr/lib/systemd/system/systemd-resolved.service",
        "./etc/resolv.conf": "/run/systemd/resolve/stub-resolv.conf",
    }
    # S48, paso 1 (lo vio el usuario el 2026-12-08): el rootfs de arranque de Arch trae la lista de espejos toda comentada,
    # y `pacman -Sy` decía "no servers configured". El mismo espejo que usa el PC para hacer la imagen.
    ARCH_FICHEROS["./etc/pacman.d/mirrorlist"] = (
        "# La caja Linux de DashOS: el espejo de Arch que reparte por cercanía (el mismo con que se hizo la imagen).\n"
        "Server = https://geo.mirror.pkgbuild.com/$repo/os/$arch\n")
    # Todo es una caja, tarea 4 (S19, "La caja Linux"): el sonido por PipeWire, como en cualquier Linux. Uno para todos:
    # PipeWire, WirePlumber y pipewire-pulse, como servicios del sistema (root, con el grupo audio: los programas de
    # las personas, en ese grupo, hablan con él; desde 2026-12-09 ya no van como root), con su sitio en /run/pipewire (en /run/user/0 no: al entrar root en la consola, logind monta allí uno
    # nuevo y tapa los sockets). Por debajo, ALSA con el virtio-sound de la caja; por encima, pipewire-pulse
    # para los que hablan PulseAudio (Firefox) y pipewire-alsa para los que hablan ALSA.
    _SONIDO_UNIDAD = (
        "[Unit]\nDescription={desc}\n{tras}\n[Service]\n"
        "Environment=XDG_RUNTIME_DIR=/run/pipewire PIPEWIRE_RUNTIME_DIR=/run/pipewire\n"
        "Group=audio\nUMask=0007\n"
        "ExecStartPre=/usr/bin/install -d -m 750 -g audio /run/pipewire\nExecStart={orden}\n{extra}Restart=always\nRestartSec=1\n\n"
        "[Install]\nWantedBy=multi-user.target\n")
    # La salida del invitado, al 100 % (WirePlumber la deja al 40 %, que en su escala cúbica es un 6 % de amplitud): el
    # volumen de verdad lo lleva el mezclador de DashOS.
    _VOLUMEN = "ExecStartPost=/bin/sh -c 'sleep 2; wpctl set-volume @DEFAULT_AUDIO_SINK@ 1.0'\n"
    _TRAS_PIPEWIRE = "After=dashos-pipewire.service\nBindsTo=dashos-pipewire.service\n"
    # pipewire-pulse deja su cajón (/run/pipewire/pulse) en 0700: para el grupo audio también (su socket ya lo es).
    # ("$$": systemd lo deja en "$").
    _PULSE_AUDIO = ("ExecStartPost=/bin/sh -c 'for i in $$(seq 50); do [ -S /run/pipewire/pulse/native ] && "
                    "chmod 750 /run/pipewire/pulse && exit 0; sleep 0.1; done'\n")
    for _nombre, _desc, _tras, _orden, _extra in [
        ("dashos-pipewire", "PipeWire de la caja Linux de DashOS (el sonido, por virtio-sound)", "", "/usr/bin/pipewire", ""),
        ("dashos-wireplumber", "WirePlumber de la caja Linux de DashOS", _TRAS_PIPEWIRE, "/usr/bin/wireplumber", _VOLUMEN),
        ("dashos-pipewire-pulse", "pipewire-pulse de la caja Linux de DashOS (para los programas de PulseAudio)", _TRAS_PIPEWIRE, "/usr/bin/pipewire-pulse", _PULSE_AUDIO),
    ]:
        ARCH_FICHEROS[f"./etc/systemd/system/{_nombre}.service"] = _SONIDO_UNIDAD.format(desc=_desc, tras=_tras, orden=_orden, extra=_extra)
        ARCH_ENLACES_X86[f"./etc/systemd/system/multi-user.target.wants/{_nombre}.service"] = f"/etc/systemd/system/{_nombre}.service"
    # Para probar el sonido en Firefox: un botón que toca un tono de 440 Hz durante 3 s (sin tocar no suena: Firefox no
    # deja sonar a una página sin que se pulse algo).
    ARCH_FICHEROS["./usr/local/share/dashos/sonido.html"] = (
        "<!doctype html><meta charset=utf-8><title>Sonido en la caja Linux</title>"
        "<body style='font-family:sans-serif;background:#f3edf7;color:#1d1b20;margin:32px'>"
        "<h1>Sonido</h1><button id=b style='font-size:32px;padding:24px 48px'>Tocar 440 Hz</button><p id=e></p>"
        "<script>b.onclick=()=>{const c=new AudioContext(),o=c.createOscillator(),g=c.createGain();g.gain.value=0.5;"
        "o.frequency.value=440;o.connect(g).connect(c.destination);o.start();o.stop(c.currentTime+3);"
        "e.textContent='Suena a '+c.sampleRate+' Hz';}</script></body>\n")
    # S47 (los ficheros vistos desde la persona, lo decidió el usuario el 2026-12-05): el Home de la persona, con solo lo
    # que le toca a Linux (Home:Linux, Home:Downloads y lo que comparta; virtio-fs con la etiqueta "dashos",
    # `ficheros_caja.rs`), en /mnt/Home y como ~/Home de root (los programas los abre el agente, como root) y de caja.
    # Las carpetas de usuario (xdg-user-dirs) van dentro: lo que guarda o baja un programa acaba en el Home de la
    # persona. Sin el aparato (una caja vieja, o sin el servicio de archivos), el montaje falla y se sigue.
    ARCH_FICHEROS["./etc/fstab"] += ("# El Home de la persona en DashOS (lo que le toca a Linux), por virtio-fs.\n"
                                     "dashos  /mnt/Home  virtiofs  nofail,x-systemd.device-timeout=2s  0 0\n")
    # En inglés, como `Downloads` y el resto del Home (S53; las de antes, en castellano, las muda `sesiones` al entrar:
    # `usuario/src/cajones_ingles.rs`).
    _CARPETAS_LINUX = ("Documents", "Music", "Pictures", "Videos")
    _USER_DIRS = ("# La caja Linux de DashOS (S47): las carpetas de usuario, en el Home de la persona.\n"
                  'XDG_DESKTOP_DIR="$HOME/Home/Linux"\nXDG_DOWNLOAD_DIR="$HOME/Home/Downloads"\n'
                  'XDG_TEMPLATES_DIR="$HOME/Home/Linux"\nXDG_PUBLICSHARE_DIR="$HOME/Home/Linux"\n'
                  'XDG_DOCUMENTS_DIR="$HOME/Home/Linux/Documents"\nXDG_MUSIC_DIR="$HOME/Home/Linux/Music"\n'
                  'XDG_PICTURES_DIR="$HOME/Home/Linux/Pictures"\nXDG_VIDEOS_DIR="$HOME/Home/Linux/Videos"\n')
    ARCH_FICHEROS["./root/.config/user-dirs.dirs"] = _USER_DIRS
    ARCH_FICHEROS["./home/caja/.config/user-dirs.dirs"] = _USER_DIRS
    # Que existan (si no, xdg-user-dirs-update las devuelve a $HOME). Las crea el servidor de DashOS en Home:Linux.
    ARCH_FICHEROS["./etc/systemd/system/dashos-carpetas.service"] = (
        "[Unit]\nDescription=Las carpetas de usuario de la caja Linux, en el Home de DashOS (S47)\n"
        "After=mnt-Home.mount\nRequires=mnt-Home.mount\n\n"
        "[Service]\nType=oneshot\nExecStart=/usr/bin/mkdir -p " +
        " ".join(f"/mnt/Home/Linux/{c}" for c in _CARPETAS_LINUX) + "\n\n[Install]\nWantedBy=multi-user.target\n")
    ARCH_ENLACES_X86["./etc/systemd/system/multi-user.target.wants/dashos-carpetas.service"] = \
        "/etc/systemd/system/dashos-carpetas.service"
    ARCH_ENLACES_X86["./root/Home"] = "/mnt/Home"
    ARCH_ENLACES_X86["./home/caja/Home"] = "/mnt/Home"
    # Las personas en la caja Linux (lo contó el usuario, 2026-12-09): cada una con su usuario de Linux
    # (`dashos-persona`), que nace con lo de /etc/skel: sus carpetas de usuario, en su Home de DashOS.
    ARCH_FICHEROS["./etc/skel/.config/user-dirs.dirs"] = _USER_DIRS
    # sudo no pide una contraseña de Linux (las personas no tienen): DashOS pide la de un administrador en su ventana
    # del sistema, como Paq al instalar en Linux. PAM lanza `sudo-pregunta`, que se lo dice al agente; el agente, a la
    # caja por hvc1; la caja, a `sesiones` (una tanda `linux-sudo <usuario>`), y `guardian` pregunta. La contraseña no
    # pasa por Linux. Root no pregunta. Cada vez (sin recordarlo unos minutos) y sin el sermón de la primera vez.
    ARCH_FICHEROS["./etc/pam.d/sudo"] = (
        "#%PAM-1.0\n# La caja Linux de DashOS: sudo lo confirma un administrador de DashOS (sudo-pregunta).\n"
        "auth      sufficient  pam_rootok.so\n"
        "auth      required    pam_exec.so quiet stdout seteuid /usr/local/lib/dashos/sudo-pregunta\n"
        "account   include     system-auth\nsession   include     system-auth\n")
    ARCH_FICHEROS["./etc/sudoers.d/dashos"] = (
        "# La caja Linux de DashOS: las personas (wheel) piden sudo; lo confirma un administrador de DashOS, cada vez.\n"
        "Defaults timestamp_timeout=0, lecture=never\n%wheel ALL=(ALL:ALL) ALL\n")
    ARCH_GUIONES["./usr/local/lib/dashos/sudo-pregunta"] = r"""#!/bin/sh
# sudo en la caja Linux de DashOS (de PAM, como root): pide a DashOS, por el agente y la caja, que un administrador
# confirme con su contraseña el sudo de quien lo pide (PAM_RUSER), y espera la respuesta (hasta 3 minutos).
[ "$PAM_TYPE" = auth ] || exit 1
u=$PAM_RUSER
case "$u" in ""|[!a-z]*|*[!a-z0-9_-]*) exit 1;; esac
[ -d /run/dashos/sudo ] || { echo "The DashOS agent is not running: no sudo."; exit 1; }
n=$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')
r=/run/dashos/sudo/$n
echo "DashOS asks for an administrator's password in its system window..."
flock /run/dashos/hvc1.lock sh -c "echo 'sudo $n $u' > /dev/hvc1" || exit 1
i=0
while [ $i -lt 1800 ]; do
  if [ -f "$r" ]; then
    a=$(cat "$r"); rm -f "$r"
    [ "$a" = yes ] && exit 0
    echo "Not confirmed by a DashOS administrator."
    exit 1
  fi
  sleep 0.1; i=$((i + 1))
done
echo "DashOS did not answer."
exit 1
"""
else:
    ARCH_ENLACES_X86 = {}

# L5 (docs/CAJA_LINUX_X86_LOOP.md): el agente que abre programas cuando DashOS lo pide (un programa fijado en el dock).
# Lee órdenes de la segunda consola de la caja (/dev/hvc1; solo la escribe la caja), una por línea: "abrir <id> <uid>
# <usuario> <casa>", donde <id> es el nombre de un .desktop instalado (firefox, foot...) y lo demás, la persona de DashOS
# para quien se abre (lo contó el usuario, 2026-12-09: todo iba como root, y VS Code no arrancaba): su número, su
# usuario de Linux y si la caja tiene su Home. Se abre con ese usuario (`dashos-persona` lo crea la primera vez,
# `dashos-como` lo lanza con su sesión). Con un guion propio en /usr/local/bin/dashos-abrir-<id>, ese (Firefox con lo
# suyo para poca memoria); si no, la orden Exec del .desktop sin sus códigos de campo (%u, %F...). Nada más: ni rutas
# ni argumentos de fuera. Sin persona, no se abre (nada va como root). "person <uid> <usuario> <casa>" (al entrar
# alguien en DashOS) solo le prepara su usuario. El agente sigue como root: instala con pacman lo que pide Paq.
ARCH_GUIONES["./usr/local/bin/dashos-agente"] = r"""#!/bin/sh
# El agente de la caja Linux de DashOS: abre los programas que pide DashOS por /dev/hvc1.
export LANG=C.UTF-8
# Un bus de sesión de D-Bus de root (lo que se abra como root desde su consola).
pgrep -f 'address=unix:path=/run/dashos-bus' > /dev/null || { rm -f /run/dashos-bus; dbus-daemon --session --address=unix:path=/run/dashos-bus --fork --nopidfile; }
export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/dashos-bus
export DASHOS_CAJONES_DESKTOP="/usr/local/share/applications /usr/share/applications /var/lib/flatpak/exports/share/applications /home/caja/.local/share/flatpak/exports/share/applications"
# Hasta que el puente de Wayland tenga su socket, nada (los programas no tendrían dónde abrir su ventana).
i=0; while [ ! -S /run/wayland-0 ] && [ $i -lt 300 ]; do sleep 0.1; i=$((i+1)); done
# Lo del agente en /run/dashos (de root): el cerrojo de hvc1 y las respuestas de sudo y de las instantáneas.
install -d -m 755 /run/dashos
install -d -m 700 /run/dashos/sudo
install -d -m 700 /run/dashos/instantanea
install -m 600 /dev/null /run/dashos/hvc1.lock
# hvc1 abierto todo el rato (sin eco, y solo de root), y "listo" a la caja: hasta entonces guarda las órdenes. Lo
# que se escribe en hvc1, siempre con el cerrojo (flock): las listas y lo de sudo-pregunta no se mezclan.
chmod 600 /dev/hvc1
exec 3<>/dev/hvc1
stty -echo <&3 2>/dev/null
echo listo >&3
# Todo es una caja, tarea 3: la lista de programas (los .desktop, con su icono) a la caja al empezar y cada vez que
# cambia algo en sus cajones (pacman o Flatpak instalan o quitan algo): se mira cada 5 s.
# S48, paso 3: y la de los paquetes instalados a petición (los de Arch, pacman -Qe, y los programas de Flathub), al
# empezar y cuando cambian, venga de Paq o de foot: el gancho de pacman (dashos.hook) toca /run/dashos-paquetes, y se
# miran también /var/lib/pacman/local (por si algo lo cambia sin gancho) y /var/lib/flatpak/app (Flatpak no tiene
# ganchos).
( antes=""; antes_paq=""; while :; do
    ahora=$(ls -l --time-style=+%s $DASHOS_CAJONES_DESKTOP 2>/dev/null | md5sum)
    if [ "$ahora" != "$antes" ]; then flock /run/dashos/hvc1.lock /usr/local/bin/dashos-programas >&3; antes=$ahora; fi
    ahora=$(ls -ld --time-style=+%s /var/lib/pacman/local /run/dashos-paquetes /var/lib/flatpak/app 2>/dev/null | md5sum)
    if [ "$ahora" != "$antes_paq" ]; then flock /run/dashos/hvc1.lock /usr/local/bin/dashos-paquetes >&3; antes_paq=$ahora; fi
    sleep 5
  done ) &
export HOME=/root
cd /
while read -r orden a b c d <&3; do
  case "$orden" in
  # S48, paso 5: instalar o quitar con pacman lo que pide Paq (tras la contraseña de un administrador en DashOS),
  # aparte, sin parar el agente; lo que sale va al registro (hvc0) y lo que cambia, por el gancho de pacman.
  instalar|quitar)
    case "$a" in ""|-*|.*|*[!a-z0-9@._+-]*) echo "agente: no vale: $a" > /dev/hvc0; continue;; esac
    echo "agente: pacman, $orden $a" > /dev/hvc0
    if [ "$orden" = instalar ]; then
      ( [ -f /var/lib/pacman/sync/core.db ] || pacman -Sy --noconfirm; pacman -S --noconfirm --needed -- "$a"; echo "agente: pacman acabó ($orden $a): $?" ) > /dev/hvc0 2>&1 &
    else
      ( pacman -Rs --noconfirm -- "$a"; echo "agente: pacman acabó ($orden $a): $?" ) > /dev/hvc0 2>&1 &
    fi;;
  # S48: lo mismo con un programa de Flathub (su identificador: org.gnome.Calculator), para todos (--system); al
  # quitarlo, también lo que ya no usa nadie (como pacman -Rs). Lo que cambia, por la vigilancia de /var/lib/flatpak/app.
  flatpak-instalar|flatpak-quitar)
    case "$a" in ""|-*|.*|*[!A-Za-z0-9._-]*) echo "agente: no vale: $a" > /dev/hvc0; continue;; esac
    echo "agente: flatpak, $orden $a" > /dev/hvc0
    if [ "$orden" = flatpak-instalar ]; then
      ( flatpak install -y --noninteractive --system flathub "$a"; echo "agente: flatpak acabó ($orden $a): $?" ) > /dev/hvc0 2>&1 &
    else
      ( flatpak uninstall -y --noninteractive --system "$a" && flatpak uninstall -y --noninteractive --system --unused; echo "agente: flatpak acabó ($orden $a): $?" ) > /dev/hvc0 2>&1 &
    fi;;
  # S48: buscar en Arch y en Flathub ("buscar <n> <texto>"): la lista a la caja, con su número.
  buscar)
    case "$a" in ""|*[!0-9]*) continue;; esac
    t=$(echo "$b $c $d" | tr -s ' ' | sed 's/^ //; s/ $//')
    ( r=$(/usr/local/bin/dashos-buscar "$a" "$t" 2>/dev/hvc0); flock /run/dashos/hvc1.lock printf '%s\n' "$r" >&3 ) &;;
  # S48: poner al día la caja ("actualizar <n>"): pacman -Syu (con la instantánea que pide su gancho) y flatpak update.
  # Al acabar, "actualizado <n> <lo que dio pacman> <lo que dio flatpak>" a la caja.
  actualizar)
    case "$a" in ""|*[!0-9]*) continue;; esac
    ( r=$(/usr/local/bin/dashos-actualizar 2>/dev/hvc0); flock /run/dashos/hvc1.lock echo "actualizado $a $r" >&3 ) &;;
  # sudo en una terminal: lo que contestó DashOS (con la contraseña de un administrador, o no), a sudo-pregunta.
  sudo-yes|sudo-no)
    case "$a" in ""|*[!0-9a-f]*) continue;; esac
    [ "$orden" = sudo-yes ] && r=yes || r=no
    echo $r > "/run/dashos/sudo/$a.nuevo" && mv "/run/dashos/sudo/$a.nuevo" "/run/dashos/sudo/$a";;
  # La instantánea que pidió el gancho de pacman (dashos-instantanea): lo que contestó la caja.
  instantanea-yes|instantanea-no)
    case "$a" in ""|*[!0-9a-f]*) continue;; esac
    [ "$orden" = instantanea-yes ] && r=yes || r="no $b $c $d"
    echo "$r" > "/run/dashos/instantanea/$a.nuevo" && mv "/run/dashos/instantanea/$a.nuevo" "/run/dashos/instantanea/$a";;
  # Entra alguien en DashOS: su usuario de Linux, ya (abrir lo primero es más rápido).
  person)
    u=$(/usr/local/bin/dashos-persona "$a" "$b" "$c" 2>/dev/hvc0) && echo "agente: $b es $u en Linux" > /dev/hvc0;;
  abrir)
    case "$a" in ""|*[!A-Za-z0-9._-]*) echo "agente: no vale: $a" > /dev/hvc0; continue;; esac
    if ! u=$(/usr/local/bin/dashos-persona "$b" "$c" "$d" 2>/dev/hvc0); then
      echo "agente: $a sin una persona de DashOS que valga ($b $c): no se abre" > /dev/hvc0; continue
    fi
    if [ -x "/usr/local/bin/dashos-abrir-$a" ]; then
      echo "agente: abre $a como $u" > /dev/hvc0; setsid /usr/local/bin/dashos-como "$u" "/usr/local/bin/dashos-abrir-$a" > /dev/null 2>&1 &
      continue
    fi
    f=""; for k in /usr/local/share/applications /usr/share/applications /var/lib/flatpak/exports/share/applications; do [ -f "$k/$a.desktop" ] && f="$k/$a.desktop" && break; done
    if [ -z "$f" ]; then echo "agente: no hay $a" > /dev/hvc0; continue; fi
    e=$(sed -n 's/^Exec=//p' "$f" | head -1 | sed 's/ *%[a-zA-Z]//g')
    echo "agente: abre $a como $u ($e)" > /dev/hvc0; setsid /usr/local/bin/dashos-como "$u" sh -c "exec $e" > /dev/null 2>&1 &;;
  esac
done
"""
# La persona de DashOS en Linux: "dashos-persona <uid> <nombre> <casa>" (de root; la llama el agente). Su usuario de
# Linux es su nombre de cuenta en minúsculas, con su mismo número (el dueño de lo que se ve de su Home por virtio-fs,
# `caja_linux_x86.rs`). Si el nombre ya es de otro usuario o grupo de Linux (de los del sistema: bin, mail, http...),
# el nombre con su número detrás. La primera vez lo crea: su grupo del mismo número, su carpeta (con lo de /etc/skel)
# y su shell, sin contraseña de Linux (sudo pregunta a DashOS, `sudo-pregunta`), en audio (el PipeWire del sistema) y
# en wheel (puede pedir sudo). Con <casa> 1 (la caja tiene su Home), ~/Home es /mnt/Home. Dice el usuario por la salida.
ARCH_GUIONES["./usr/local/bin/dashos-persona"] = r"""#!/bin/sh
# La persona de DashOS en Linux (la llama el agente): crea su usuario la primera vez y dice cuál es.
uid=$1; nombre=$2; casa=$3
case "$uid" in ""|*[!0-9]*) echo "persona: el número no vale: $uid" >&2; exit 1;; esac
if [ "$uid" -lt 1000 ] || [ "$uid" -gt 65533 ]; then echo "persona: $uid no es de una persona" >&2; exit 1; fi
case "$nombre" in ""|[!a-z]*|*[!a-z0-9_-]*) echo "persona: el nombre no vale: $nombre" >&2; exit 1;; esac
if [ ${#nombre} -gt 16 ]; then echo "persona: el nombre es largo: $nombre" >&2; exit 1; fi
# Su nombre para los programas (el "nombre completo" de Linux: Thunderbird lo propone al crear la cuenta de correo),
# como lo escribe DashOS: con mayúscula ("Ana"). Antes era "DashOS" para todas (pruebas de uso, vuelta 16).
completo=$(printf '%s' "$nombre" | sed 's/^./\U&/')
u=$nombre
de=$(getent passwd "$u" | cut -d: -f3)
if [ -n "$de" ] && [ "$de" != "$uid" ] || { [ -z "$de" ] && getent group "$u" > /dev/null; }; then
  u=$nombre$uid
  de=$(getent passwd "$u" | cut -d: -f3)
fi
if [ -z "$de" ]; then
  otro=$(getent passwd "$uid" | cut -d: -f1)
  if [ -n "$otro" ]; then echo "persona: el número $uid ya es de $otro en Linux" >&2; exit 1; fi
  # Su grupo, con su mismo número si está libre (el grupo de lo compartido); si no, el que le toque.
  if getent group "$uid" > /dev/null; then groupadd "$u" || exit 1; else groupadd -g "$uid" "$u" || exit 1; fi
  g=$(getent group "$u" | cut -d: -f3)
  grupos=""; for x in audio wheel; do getent group $x > /dev/null && grupos="$grupos${grupos:+,}$x"; done
  useradd -m -u "$uid" -g "$g" ${grupos:+-G "$grupos"} -s /bin/bash -c "$completo" "$u" || exit 1
  echo "persona: crea el usuario $u ($uid) de Linux" >&2
elif [ "$de" != "$uid" ]; then
  echo "persona: $u tiene otro número en Linux ($de)" >&2; exit 1
elif [ "$(getent passwd "$u" | cut -d: -f5)" = DashOS ]; then
  usermod -c "$completo" "$u" && echo "persona: $u se llama $completo en Linux" >&2
fi
h=$(getent passwd "$u" | cut -d: -f6)
if [ "$casa" = 1 ]; then
  [ -e "$h/Home" ] || [ -L "$h/Home" ] || { ln -s /mnt/Home "$h/Home" && chown -h "$u:" "$h/Home"; }
elif [ "$(readlink "$h/Home")" = /mnt/Home ]; then
  rm -f "$h/Home"
fi
echo "$u"
"""
# Un programa como una persona: "dashos-como <usuario> <orden...>" (de root; lo usa el agente). Con su sesión, sin PAM
# (runuser abriría una sesión de logind, que monta otra /run/user/<uid> encima): su sitio en /run/dashos/<uid>
# (XDG_RUNTIME_DIR), su bus de sesión de D-Bus ahí (uno por persona; Firefox lo usa para que abrirlo otra vez dé una
# ventana del que corre), Wayland por el puente, el sonido por el PipeWire del sistema (por el grupo audio), y en su
# Home de DashOS (~/Home), o en su carpeta si la caja no lo tiene.
ARCH_GUIONES["./usr/local/bin/dashos-como"] = r"""#!/bin/sh
# Un programa como una persona de DashOS (su usuario de Linux), con su sesión.
u=$1; shift
uid=$(id -u "$u" 2>/dev/null) || exit 1
[ "$uid" -ge 1000 ] || exit 1
gid=$(id -g "$u"); h=$(getent passwd "$u" | cut -d: -f6)
r=/run/dashos/$uid
install -d -m 755 /run/dashos
install -d -m 700 -o "$uid" -g "$gid" "$r"
# S26: el aspecto de DashOS (su agente, uno por persona, escribe en su carpeta y en $r/aspecto): GTK toma el tema de
# GSettings en un fichero, las excepciones van por los envoltorios de $r/aspecto/bin, y Qt, con los colores de GTK 3.
qt=
como() { setpriv --reuid="$uid" --regid="$gid" --init-groups env -i HOME="$h" USER="$u" LOGNAME="$u" SHELL=/bin/bash \
  PATH="$r/aspecto/bin:/usr/local/sbin:/usr/local/bin:/usr/bin" LANG=C.UTF-8 GSETTINGS_BACKEND=keyfile $qt XDG_RUNTIME_DIR="$r" WAYLAND_DISPLAY=/run/wayland-0 XDG_SESSION_TYPE=wayland \
  PWD="$PWD" \
  DBUS_SESSION_BUS_ADDRESS="unix:path=$r/bus" PIPEWIRE_RUNTIME_DIR=/run/pipewire PULSE_SERVER=unix:/run/pipewire/pulse/native \
  GTK_A11Y=none NO_AT_BRIDGE=1 MOZ_ENABLE_WAYLAND=1 ELECTRON_OZONE_PLATFORM_HINT=wayland WEBKIT_DISABLE_DMABUF_RENDERER=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 "$@"; }
pgrep -u "$uid" -f "address=unix:path=$r/bus" > /dev/null || { rm -f "$r/bus"; como dbus-daemon --session --address="unix:path=$r/bus" --fork --nopidfile; }
if ! pgrep -u "$uid" -x dashos-aspecto > /dev/null; then
  como env DASHOS_ASPECTO_RUN="$r/aspecto" setsid dashos-aspecto /run/wayland-0 < /dev/null > /dev/null 2>&1 &
  # El primer programa ya con el tema: lo escribe al enlazarlo (unas décimas).
  i=0; while [ ! -s "$r/aspecto/linux" ] && [ $i -lt 30 ]; do sleep 0.1; i=$((i + 1)); done
fi
[ "$(cat "$r/aspecto/linux" 2>/dev/null)" = dashos ] && qt=QT_QPA_PLATFORMTHEME=gtk3
# PWD: la shell (foot) enseña ~/Home/Linux, no /mnt/Home: es lo suyo que se puede escribir (en ~/Home solo están sus
# carpetas, de solo lectura; antes la terminal se abría ahí y no dejaba crear nada; pruebas de uso, 2026-12-11).
cd "$h/Home/Linux" 2>/dev/null || cd "$h/Home" 2>/dev/null || cd "$h" || cd /
como "$@"
"""
# Todo es una caja, tarea 3: lo que el agente manda a la caja por hvc1 con los programas instalados, para el menú de la
# barra. Una línea "programas"; por cada .desktop que se ve en un menú (Type=Application, sin NoDisplay ni Hidden; el
# primero de cada nombre, por el orden de los cajones), "p", su nombre sin ".desktop", lo que se ve, el comentario y
# sus categorías (S51), separados por tabuladores, los de serie de su .desktop; y, si los trae en castellano, una quinta
# columna "es", 0x1f, su nombre, 0x1f, su comentario (el lanzador elige por el idioma de quien está delante; pruebas de
# uso, 2026-12-12: antes iban siempre en castellano, también con DashOS en inglés); detrás, si tiene un PNG de icono (Icon= con la ruta, o el de 48
# del tema hicolor o el más parecido, o el de pixmaps, o su SVG pasado a PNG) de hasta 48 KB, "icono <nombre> <el PNG en base64>"; y "fin".
ARCH_GUIONES["./usr/local/bin/dashos-programas"] = r"""#!/bin/sh
# Los programas instalados para el menú de DashOS (los lee la caja por hvc1).
echo programas
vistos=" "
for d in $DASHOS_CAJONES_DESKTOP; do
  [ -d "$d" ] || continue
  for f in "$d"/*.desktop; do
    [ -f "$f" ] || continue
    id=$(basename "$f" .desktop)
    case "$id" in ""|*[!A-Za-z0-9._-]*) continue;; esac
    case "$vistos" in *" $id "*) continue;; esac
    vistos="$vistos$id "
    linea=$(awk -v id="$id" '
      /^\[/ { dentro = ($0 == "[Desktop Entry]"); next }
      dentro && index($0, "=") {
        k = substr($0, 1, index($0, "=") - 1); v = substr($0, index($0, "=") + 1)
        gsub(/^[ \t]+|[ \t]+$/, "", k); gsub(/^[ \t]+|[ \t]+$/, "", v); gsub(/\t/, " ", v)
        if (!(k in c)) c[k] = v
      }
      END {
        if (c["Type"] != "Application" || c["NoDisplay"] == "true" || c["Hidden"] == "true") exit
        m = ("Comment" in c) ? c["Comment"] : c["GenericName"]
        linea = id "\t" substr(c["Name"], 1, 128) "\t" substr(m, 1, 128) "\t" substr(c["Categories"], 1, 128)
        if (("Name[es]" in c) || ("Comment[es]" in c) || ("GenericName[es]" in c)) {
          ne = ("Name[es]" in c) ? c["Name[es]"] : c["Name"]
          me = ("Comment[es]" in c) ? c["Comment[es]"] : ("GenericName[es]" in c) ? c["GenericName[es]"] : m
          gsub(/\037/, " ", ne); gsub(/\037/, " ", me)
          linea = linea "\tes\037" substr(ne, 1, 128) "\037" substr(me, 1, 128)
        }
        print linea
      }' "$f")
    [ -n "$linea" ] || continue
    printf 'p\t%s\n' "$linea"
    icono=$(sed -n 's/^Icon=//p' "$f" | head -1)
    png=""
    case "$icono" in
      "") ;;
      /*) case "$icono" in *.png) [ -f "$icono" ] && png=$icono;; esac;;
      *) for t in 48x48 64x64 96x96 128x128 32x32 256x256; do
           for b in /usr/share/icons/hicolor /var/lib/flatpak/exports/share/icons/hicolor /home/caja/.local/share/flatpak/exports/share/icons/hicolor; do
             [ -f "$b/$t/apps/$icono.png" ] && png="$b/$t/apps/$icono.png" && break 2
           done
         done
         [ -z "$png" ] && [ -f "/usr/share/pixmaps/$icono.png" ] && png="/usr/share/pixmaps/$icono.png"
         # Solo en SVG (los de Flathub, casi siempre): pasado a un PNG de 48 con rsvg-convert, en /run/dashos/iconos.
         if [ -z "$png" ] && command -v rsvg-convert > /dev/null; then
           for b in /usr/share/icons/hicolor /var/lib/flatpak/exports/share/icons/hicolor; do
             if [ -f "$b/scalable/apps/$icono.svg" ]; then
               mkdir -p /run/dashos/iconos
               rsvg-convert -w 48 -h 48 -o "/run/dashos/iconos/$id.png" "$b/scalable/apps/$icono.svg" 2>/dev/null && png="/run/dashos/iconos/$id.png"
               break
             fi
           done
         fi;;
    esac
    if [ -n "$png" ] && [ "$(stat -c %s "$png")" -le 49152 ]; then
      printf 'icono %s %s\n' "$id" "$(base64 -w0 "$png")"
    fi
  done
done
echo fin
"""
# S48, paso 3: los paquetes instalados a petición, para `paq list`: "paquetes", una línea "q", el nombre y la versión
# (separados por tabuladores) por cada uno de Arch, una "f" con el identificador y la versión por cada programa de
# Flathub (los de todos), y "fin". La base es la de pacman y la de Flatpak: DashOS solo guarda una copia.
ARCH_GUIONES["./usr/local/bin/dashos-paquetes"] = r"""#!/bin/sh
# Los paquetes instalados a petición (Arch y Flathub), para Paq (los lee la caja por hvc1).
echo paquetes
pacman -Qe 2>/dev/null | head -n 4096 | while read -r n v; do printf 'q\t%s\t%s\n' "$n" "$v"; done
if command -v flatpak > /dev/null; then
  flatpak list --app --system --columns=application,version,branch 2>/dev/null | head -n 1024 | while IFS='	' read -r n v r; do
    [ -n "$v" ] || v=$r
    printf 'f\t%s\t%s\n' "$n" "$(printf '%s' "$v" | tr -c '[:graph:]' '_')"
  done
fi
echo fin
"""
# S48: buscar en los dos mundos de Linux, para `paq search` y para elegir dónde instalar: "dashos-buscar <n> <texto>".
# Saca "busqueda <n>", una línea por resultado ("r", el mundo (arch o flathub), el nombre (de Flathub, su
# identificador), la versión, lo que se ve, la descripción y si está instalado (1 o 0), separados por tabuladores) y
# "fin". Primero lo que se llama justo así; como mucho 40 de cada mundo. El texto, en minúsculas, cifras, espacios y
# ". _ + -" (pacman -Ss lo toma como expresiones: con eso no hay nada raro). Sin la base de pacman, la baja; sin el
# catálogo de Flathub (o con uno de más de un día), lo pone al día.
ARCH_GUIONES["./usr/local/bin/dashos-buscar"] = r"""#!/bin/sh
# Busca en Arch (pacman -Ss) y en Flathub (flatpak search), para Paq.
set -f
n=$1; t=$2
case "$n" in ""|*[!0-9]*) exit 1;; esac
case "$t" in ""|-*|*[!a-z0-9\ ._+-]*) t="";; esac
echo "busqueda $n"
if [ -n "$t" ]; then
  [ -f /var/lib/pacman/sync/core.db ] || pacman -Sy --noconfirm > /dev/hvc0 2>&1
  LANG=C pacman -Ss -- $t 2>/dev/null | awk -v t="$t" '
    function sale() {
      gsub(/\t/, " ", desc)
      printf "%d\tr\tarch\t%s\t%s\t%s\t%s\t%d\n", (nom == t) ? 0 : 1, nom, ver, nom, substr(desc, 1, 200), inst
    }
    /^[^ ]/ { if (hay) sale(); split($1, rn, "/"); nom = rn[2]; ver = $2; inst = ($0 ~ /\[installed/) ? 1 : 0; desc = ""; hay = 1; next }
    /^ / { d = $0; sub(/^ +/, "", d); desc = d }
    END { if (hay) sale() }' | sort -s -t '	' -k1,1n | cut -f2- | head -n 40
  if command -v flatpak > /dev/null && flatpak remotes --system 2>/dev/null | grep -q '^flathub'; then
    a=/var/lib/flatpak/appstream/flathub/x86_64/active
    if [ ! -e "$a" ] || [ -z "$(find "$a" -maxdepth 0 -mmin -1440 2>/dev/null)" ]; then
      flatpak update --appstream --system flathub > /dev/hvc0 2>&1
    fi
    hay=" $(flatpak list --app --system --columns=application 2>/dev/null | tr '\n' ' ') "
    flatpak search --columns=application,version,name,description -- "$t" 2>/dev/null | awk -F '\t' -v t="$t" -v hay="$hay" '
      NF >= 3 && $1 ~ /^[A-Za-z0-9._-]+$/ {
        id = $1; if (visto[id]++) next; k = split(id, p, "."); exacto = (tolower(id) == t || tolower(p[k]) == t || tolower($3) == t)
        v = $2; if (v == "") v = "-"; gsub(/[^[:graph:]]/, "_", v)
        nombre = $3; d = $4; gsub(/\t/, " ", nombre); gsub(/\t/, " ", d)
        printf "%d\tr\tflathub\t%s\t%s\t%s\t%s\t%d\n", exacto ? 0 : 1, id, v, substr(nombre, 1, 80), substr(d, 1, 200), index(hay, " " id " ") ? 1 : 0
      }' | sort -s -t '	' -k1,1n | cut -f2- | head -n 40
  fi
fi
echo fin
"""
# S48: poner al día la caja (de Paq, `paq upgrade`): pacman -Syu (su gancho pide antes la instantánea a DashOS) y
# flatpak update. Lo que dicen, al registro (hvc0); por la salida, lo que dio cada uno ("-" si no hay Flatpak).
ARCH_GUIONES["./usr/local/bin/dashos-actualizar"] = r"""#!/bin/sh
# Pone al día la caja Linux de DashOS: Arch y los programas de Flathub.
echo "agente: pone al día Arch (pacman -Syu)" > /dev/hvc0
pacman -Syu --noconfirm > /dev/hvc0 2>&1; p=$?
f=-
if command -v flatpak > /dev/null; then
  echo "agente: pone al día los programas de Flathub (flatpak update)" > /dev/hvc0
  flatpak update -y --noninteractive --system > /dev/hvc0 2>&1; f=$?
fi
echo "agente: puesta al día: pacman $p, flatpak $f" > /dev/hvc0
echo "$p $f"
"""
# S29 y S48: antes de poner al día Arch (pacman -Syu, venga de Paq o de una terminal), una instantánea del disco de la
# caja, que hace DashOS (Linux no la ve ni la puede borrar). El gancho de pacman se la pide a la caja por hvc1
# ("instantanea <número>", con el cerrojo, como sudo-pregunta) y espera su respuesta (hasta 2 minutos), que le deja el
# agente en /run/dashos/instantanea/<número>. Sin respuesta, o si DashOS no puede (el disco no tiene sitio para
# instantáneas), lo dice y pacman sigue: no se queda la caja sin poder ponerse al día.
ARCH_GUIONES["./usr/local/lib/dashos/instantanea"] = r"""#!/bin/sh
# Gancho de pacman (antes de poner al día): una instantánea de la caja Linux, de DashOS.
[ -d /run/dashos/instantanea ] || { echo "The DashOS agent is not running: upgrading without a snapshot."; exit 0; }
n=$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')
r=/run/dashos/instantanea/$n
sync
echo "DashOS takes a snapshot of the Linux box before the upgrade..."
flock /run/dashos/hvc1.lock sh -c "echo 'instantanea $n' > /dev/hvc1" || exit 0
i=0
while [ $i -lt 1200 ]; do
  if [ -f "$r" ]; then
    a=$(cat "$r"); rm -f "$r"
    case "$a" in
      yes) echo "Snapshot taken: if the upgrade goes wrong, 'paq rollback --linux' in DashOS puts the box back.";;
      *) echo "DashOS could not take a snapshot (${a#no }): upgrading without one.";;
    esac
    exit 0
  fi
  sleep 0.1; i=$((i + 1))
done
echo "DashOS did not answer: upgrading without a snapshot."
exit 0
"""
ARCH_FICHEROS["./etc/pacman.d/hooks/00-dashos-instantanea.hook"] = (
    "# DashOS (S29, S48): una instantánea de la caja antes de poner al día, venga de Paq o de una terminal.\n"
    "[Trigger]\nOperation = Upgrade\nType = Package\nTarget = *\n\n"
    "[Action]\nDescription = Asking DashOS for a snapshot of the Linux box...\nWhen = PreTransaction\n"
    "Exec = /usr/local/lib/dashos/instantanea\n")
# El gancho: tras cada transacción de pacman (instalar, actualizar o quitar), avisa al agente.
ARCH_FICHEROS["./etc/pacman.d/hooks/dashos.hook"] = (
    "# DashOS (S48): Paq se entera de lo que hace pacman, venga de Paq o de una terminal.\n"
    "[Trigger]\nOperation = Install\nOperation = Upgrade\nOperation = Remove\nType = Package\nTarget = *\n\n"
    "[Action]\nDescription = Telling DashOS about the packages...\nWhen = PostTransaction\nExec = /usr/bin/touch /run/dashos-paquetes\n")
# Firefox desde DashOS (el dock, el lanzador). Si ya está en marcha, una ventana nueva del que corre (por el bus de sesión
# del agente); si no, lo de prueba-firefox con su servidor de órdenes encendido (lo vio el usuario el 2026-12-08: abrirlo
# otra vez decía "Firefox is already running, but is not responding").
ARCH_GUIONES["./usr/local/bin/dashos-abrir-firefox"] = (
    "#!/bin/sh\n# Firefox desde DashOS: una ventana del que ya corre, o uno nuevo.\n"
    "export LANG=C.UTF-8 MOZ_ENABLE_WAYLAND=1 GDK_BACKEND=wayland GTK_A11Y=none NO_AT_BRIDGE=1 MOZ_CRASHREPORTER_DISABLE=1\n"
    "# El perfil, el de prueba-firefox (el de root o el de la persona).\n"
    "perfil=/tmp/ff; [ \"$(id -u)\" = 0 ] || perfil=$HOME/.mozilla/firefox/dashos\n"
    "if pgrep -u \"$(id -u)\" -x firefox > /dev/null; then exec firefox --profile \"$perfil\" --new-window \"${1:-about:home}\"; fi\n"
    "export DASHOS_FIREFOX_REMOTO=1\nexec prueba-firefox \"$@\"\n")
ARCH_FICHEROS["./etc/systemd/system/dashos-agente.service"] = (
    "[Unit]\nDescription=Agente de DashOS: abre los programas que pide DashOS (hvc1)\nConditionPathExists=/dev/hvc1\n"
    "After=dashos-puente.service\n\n[Service]\nExecStart=/usr/local/bin/dashos-agente\nRestart=always\nRestartSec=1\n\n"
    "[Install]\nWantedBy=multi-user.target\n")
# linux-apps-grandes: el usuario de la caja (los programas gráficos no van como root: Chrome y Electron no arrancan como
# root sin quitar su sandbox, y un navegador con la red de verdad no debe ir como root). Líneas al final de esos ficheros
# del rootfs y lo suyo en /home/caja (la configuración de serie de los programas). Vacíos sin DASHOS_CAJA_APPS=programas.
ARCH_ANADIR = {}
ARCH_DE_CAJA = {}


def png_prueba(ancho=320, alto=240):
    """Una imagen PNG de prueba (un degradado con una banda), hecha aquí: para abrirla en GIMP."""
    import struct
    import zlib
    filas = b"".join(b"\x00" + bytes(v for x in range(ancho) for v in (
        (x * 255) // ancho, (y * 255) // alto, 200 if 100 <= y < 140 else 90)) for y in range(alto))

    def trozo(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    return (b"\x89PNG\r\n\x1a\n" + trozo(b"IHDR", struct.pack(">IIBBBBB", ancho, alto, 8, 2, 0, 0, 0))
            + trozo(b"IDAT", zlib.compress(filas, 9)) + trozo(b"IEND", b""))


if PROGRAMAS:
    ARCH_ANADIR.update({
        # uid 1100: el 1000 es `alarm`, el usuario de serie del rootfs de Arch Linux ARM.
        "./etc/passwd": "caja:x:1100:1100:Usuario de la caja de DashOS:/home/caja:/bin/bash\n",
        "./etc/group": "caja:x:1100:\n",
        "./etc/shadow": "caja:!*:20000::::::\n",
        "./etc/gshadow": "caja:!*::\n",
    })
    ARCH_FICHEROS.update({
        # /run/user/1100 al arrancar (sin sesión de logind: nadie entra como caja por getty).
        "./usr/lib/tmpfiles.d/dashos-caja.conf": "d /run/user/1100 0700 caja caja -\n",
        # Lo que abren los programas en la prueba: todo local (ninguna prueba sale a Internet).
        "./usr/local/share/dashos/pagina.html":
            "<!doctype html><meta charset=utf-8><title>Página de DashOS</title>"
            "<body style='font-family:sans-serif;background:#eef3fb;color:#1b1d22;margin:32px'>"
            "<h1>Hola desde Chrome</h1><p>Una página local, en la caja Linux de DashOS, por Wayland.</p>"
            "<p><input id=campo value='escribe aquí'> <button onclick=\"document.title='Pulsado en DashOS'\">Pulsar</button></p>"
            "<p><select><option>uno<option>dos<option>tres</select></p></body>\n",
        "./usr/local/share/dashos/ejemplo.c":
            "/* Un fichero de C para abrir en Visual Studio Code, en la caja Linux de DashOS. */\n#include <stdio.h>\n\n"
            "int main(void)\n{\n    printf(\"Hola desde la caja Linux\\n\");\n    return 0;\n}\n",
        "./usr/local/share/dashos/carta.fodt":
            '<?xml version="1.0" encoding="UTF-8"?>\n<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" '
            'xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3" '
            'office:mimetype="application/vnd.oasis.opendocument.text"><office:body><office:text>'
            '<text:h text:outline-level="1">Carta desde DashOS</text:h>'
            '<text:p>Un documento de LibreOffice Writer abierto en la caja Linux de DashOS, por Wayland.</text:p>'
            '</office:text></office:body></office:document>\n',
    })
    ARCH_DE_CAJA.update({
        # VS Code: sin telemetría, sin buscar actualizaciones ni enseñar la bienvenida, sin preguntar si se fía de la carpeta.
        "./home/caja/.config/Code/User/settings.json":
            '{\n  "telemetry.telemetryLevel": "off",\n  "update.mode": "none",\n  "extensions.autoCheckUpdates": false,\n'
            '  "workbench.startupEditor": "none",\n  "security.workspace.trust.enabled": false,\n  "window.restoreWindows": "none"\n}\n',
        # LibreOffice: sin el consejo del día ni el "qué hay de nuevo".
        "./home/caja/.config/libreoffice/4/user/registrymodifications.xcu":
            '<?xml version="1.0" encoding="UTF-8"?>\n<oor:items xmlns:oor="http://openoffice.org/2001/registry" '
            'xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">\n'
            '<item oor:path="/org.openoffice.Office.Common/Misc"><prop oor:name="ShowTipOfTheDay" oor:op="fuse"><value>false</value></prop></item>\n'
            '<item oor:path="/org.openoffice.Setup/Product"><prop oor:name="ooSetupLastVersion" oor:op="fuse"><value>99.0</value></prop></item>\n'
            '<item oor:path="/org.openoffice.Office.Common/Misc"><prop oor:name="FirstRun" oor:op="fuse"><value>false</value></prop></item>\n'
            '</oor:items>\n',
        # GIMP 3.2: sin la ventana de bienvenida.
        "./home/caja/.config/GIMP/3.2/gimprc": "(show-welcome-dialog no)\n",
        # OBS: sin el asistente del primer arranque, un perfil de 1280x720 a 30 cuadros y una escena con una fuente de color.
        "./home/caja/.config/obs-studio/global.ini":
            "[General]\nFirstRun=true\nLastVersion=503447552\nEnableAutoUpdates=false\n\n[Basic]\nProfile=DashOS\nProfileDir=DashOS\n"
            "SceneCollection=DashOS\nSceneCollectionFile=DashOS\nConfigOnNewProfile=false\n",
        "./home/caja/.config/obs-studio/basic/profiles/DashOS/basic.ini":
            "[General]\nName=DashOS\n\n[Video]\nBaseCX=1280\nBaseCY=720\nOutputCX=1280\nOutputCY=720\nFPSType=0\nFPSCommon=30\n\n"
            "[Output]\nMode=Simple\n\n[SimpleOutput]\nFilePath=/home/caja\nRecFormat2=mkv\nRecEncoder=x264\nStreamEncoder=x264\n",
        "./home/caja/.config/obs-studio/basic/scenes/DashOS.json":
            '{"name": "DashOS", "current_scene": "Color", "current_program_scene": "Color", "scene_order": [{"name": "Color"}],'
            ' "sources": [{"id": "scene", "versioned_id": "scene", "name": "Color", "settings": {"id_counter": 1, "items": ['
            '{"name": "Fondo de DashOS", "id": 1, "visible": true, "locked": false, "pos": {"x": 0.0, "y": 0.0}, "scale": {"x": 1.0, "y": 1.0},'
            ' "rot": 0.0, "align": 5, "bounds_type": 0, "bounds": {"x": 0.0, "y": 0.0}}]}},'
            ' {"id": "color_source", "versioned_id": "color_source_v3", "name": "Fondo de DashOS",'
            ' "settings": {"color": 4290799679, "width": 1280, "height": 720}}], "transitions": [], "current_transition": "Fade",'
            ' "transition_duration": 300}\n',
        "./home/caja/imagen.png": png_prueba(),
    })
    ARCH_GUIONES.update({
        # Un programa gráfico como el usuario de la caja, por Wayland (el puente).
        "./usr/local/bin/como-caja":
            "#!/bin/sh\n# Un programa como el usuario de la caja (no root), con su sesión: Wayland por el puente.\n"
            "install -d -m 700 -o caja -g caja /run/user/1100\n"
            "# En su carpeta: lanzado desde la terminal de root, se quedaba en /root, que no puede leer (soffice hace `cd`\n"
            "# a la carpeta de donde lo lanzan y moría con \"cd: /root: Permission denied\").\n"
            "cd /home/caja\n"
            "exec runuser -u caja -- env HOME=/home/caja USER=caja LOGNAME=caja XDG_RUNTIME_DIR=/run/user/1100 "
            "WAYLAND_DISPLAY=/run/wayland-0 LANG=C.UTF-8 \"$@\"\n",
        # Blender y OBS: del contenedor de Debian (caja_linux_programas), con bwrap, como el usuario de la caja.
        "./usr/local/bin/debian-caja":
            "#!/bin/sh\n# Un programa del contenedor de Debian testing (/opt/debian): ve un Debian, con /dev, /proc, /sys, /run (el\n"
            "# socket de Wayland), /tmp y /home de la caja, y sus ficheros de usuarios y de red.\n"
            "exec bwrap --ro-bind /opt/debian / --dev-bind /dev /dev --proc /proc --ro-bind /sys /sys --bind /run /run "
            "--bind /tmp /tmp --bind /home /home --ro-bind /etc/passwd /etc/passwd --ro-bind /etc/group /etc/group "
            "--ro-bind-try /etc/resolv.conf /etc/resolv.conf --ro-bind-try /etc/hosts /etc/hosts "
            "--ro-bind-try /etc/localtime /etc/localtime --ro-bind-try /etc/machine-id /etc/machine-id "
            "--ro-bind /usr/local/share/dashos /usr/local/share/dashos --die-with-parent -- \"$@\"\n",
        # La memoria de lo que corre como el usuario de la caja (los programas gráficos): PSS sumada (lo compartido entre
        # sus procesos, repartido) y lo que queda en la caja, en una línea por hvc0.
        "./usr/local/bin/prueba-memoria-caja":
            "#!/bin/sh\n# La memoria que gastan los programas del usuario de la caja: PSS de sus procesos, en una línea por hvc0.\n"
            "p=0; n=0\nfor d in /proc/[0-9]*; do\n  [ \"$(stat -c %u $d 2>/dev/null)\" = 1100 ] || continue\n"
            "  v=$(awk '/^Pss:/ {print $2}' $d/smaps_rollup 2>/dev/null)\n  [ -n \"$v\" ] || continue\n"
            "  p=$((p + v)); n=$((n + 1))\ndone\n"
            "echo \"memoria $1: $((p / 1024)) MB (PSS) en $n procesos; $(free -m | awk '/^Mem:/ {printf \"RAM %d de %d MB\", $3, $2} "
            "/^Swap:/ {printf \", intercambio %d de %d MB\", $3, $2}')\" > /dev/hvc0\n",
        # Cada programa: dice que empieza (el guion mide desde ahí hasta su primera ventana en DashOS) y lo abre con su acción.
        "./usr/local/bin/prueba-chrome":
            "#!/bin/sh\n# Google Chrome por Wayland (Ozone), dibujando por la CPU, con una página local.\n"
            "echo \"chrome: empieza\" > /dev/hvc0\n"
            "exec como-caja google-chrome-stable --ozone-platform=wayland --no-first-run --no-default-browser-check "
            "--password-store=basic --disable-gpu --user-data-dir=/home/caja/.config/chrome-dashos "
            "\"${1:-${PAGINA_CHROME:-file:///usr/local/share/dashos/pagina.html}}\" > /tmp/chrome.log 2>&1\n",
        "./usr/local/bin/prueba-code":
            "#!/bin/sh\n# Visual Studio Code (Electron) por Wayland, con un fichero de C.\n"
            "echo \"code: empieza\" > /dev/hvc0\n"
            "exec como-caja env ELECTRON_OZONE_PLATFORM_HINT=wayland /usr/share/code/code --ozone-platform=wayland --disable-gpu --password-store=basic "
            "\"${1:-/usr/local/share/dashos/ejemplo.c}\" > /tmp/code.log 2>&1\n",
        "./usr/local/bin/prueba-claude":
            "#!/bin/sh\n# Claude Desktop (Electron, el .deb oficial de Anthropic para arm64) por Wayland. Sin iniciar sesión.\n"
            "echo \"claude: empieza\" > /dev/hvc0\n"
            "exec como-caja env ELECTRON_OZONE_PLATFORM_HINT=wayland claude-desktop --ozone-platform=wayland --disable-gpu --password-store=basic > /tmp/claude.log 2>&1\n",
        "./usr/local/bin/prueba-libreoffice":
            "#!/bin/sh\n# LibreOffice Writer con su VCL de GTK 3 por Wayland, con un documento local.\n"
            "echo \"libreoffice: empieza\" > /dev/hvc0\n"
            "exec como-caja env SAL_USE_VCLPLUGIN=gtk3 GDK_BACKEND=wayland NO_AT_BRIDGE=1 soffice --nologo --norestore "
            "--writer \"${1:-/usr/local/share/dashos/carta.fodt}\" > /tmp/libreoffice.log 2>&1\n",
        "./usr/local/bin/prueba-gimp":
            "#!/bin/sh\n# GIMP 3 (GTK 3) por Wayland, con una imagen local.\n"
            "echo \"gimp: empieza\" > /dev/hvc0\n"
            "exec como-caja env GDK_BACKEND=wayland NO_AT_BRIDGE=1 gimp --no-splash \"${1:-/home/caja/imagen.png}\" > /tmp/gimp.log 2>&1\n",
        "./usr/local/bin/prueba-blender":
            "#!/bin/sh\n# Blender (Debian, en su contenedor) por Wayland, OpenGL con Mesa por software (llvmpipe), con su cubo.\n"
            "echo \"blender: empieza\" > /dev/hvc0\n"
            ": > /tmp/blender.log\n"
            "como-caja debian-caja blender --factory-startup --python-expr \"import bpy; print('blender: escena con ' + "
            "', '.join(o.name for o in bpy.data.objects), flush=True)\" > /tmp/blender.log 2>&1 &\n"
            "p=$!\ntail --pid=$p -F /tmp/blender.log 2>/dev/null | grep --line-buffered '^blender:' > /dev/hvc0 &\nwait $p\n",
        "./usr/local/bin/prueba-obs":
            "#!/bin/sh\n# OBS Studio (Debian, en su contenedor) por Wayland (Qt), con una escena de color.\n"
            "echo \"obs: empieza\" > /dev/hvc0\n"
            "exec como-caja env QT_QPA_PLATFORM=wayland debian-caja obs --disable-shutdown-check --collection DashOS "
            "--profile DashOS --scene Color > /tmp/obs.log 2>&1\n",
        # Varios a la vez (la captura con varios programas de Linux junto a los de DashOS): los abre, espera sus títulos,
        # deja $PAUSA s, dice la memoria de todos y los cierra.
        "./usr/local/bin/prueba-varios":
            "#!/bin/sh\n# Varios programas grandes a la vez: abrirlos, esperar sus ventanas, memoria, cerrarlos.\n"
            "PAUSA=${PAUSA:-240}; t0=$(date +%s); k=0\n"
            "for p in ${@:-chrome libreoffice gimp}; do prueba-$p & k=$((k + 1)); done\n"
            "n=0\nwhile [ $n -lt 1200 ] && [ $(journalctl -u dashos-puente -o cat --since @$t0 2>/dev/null | grep -c 'título') -lt $k ]; do sleep 2; n=$((n + 2)); done\n"
            "echo \"varios: $k títulos a los $(( $(date +%s) - t0 )) s\" > /dev/hvc0\nsleep $PAUSA\nprueba-memoria-caja varios\n"
            "pkill -u caja; sleep 10; pkill -9 -u caja\necho \"varios: hecho\" > /dev/hvc0\n",
        # La red de la caja, de punta a punta (make arranque-virt-programas, con `tools/red_aislada.py`: sin Internet): la
        # dirección y la puerta por DHCP, un nombre por el DNS y una descarga de 64 MB por HTTP, con lo que tarda.
        "./usr/local/bin/prueba-red":
            "#!/bin/sh\n# La red de la caja: DHCP, DNS y una descarga, en líneas por hvc0.\n"
            "for i in $(seq 90); do ip route | grep -q '^default' && break; sleep 1; done\n"
            "echo \"red: eth0 $(ip -4 -o addr show eth0 | awk '{print $4}'), puerta $(ip route | awk '/^default/ {print $3; exit}')\" > /dev/hvc0\n"
            "n=${1:-web.prueba}\necho \"red: $n es $(getent ahostsv4 $n | awk '{print $1; exit}')\" > /dev/hvc0\n"
            "curl -s -o /dev/null -w 'red: %{http_code}, %{size_download} bytes en %{time_total} s, %{speed_download} B/s\\n' "
            "\"${2:-http://$n/grande.bin}\" > /dev/hvc0 2>&1\n",
        # El director de la prueba (make arranque-virt-programas): cada programa por turno. Dice que empieza, lo abre, espera
        # a que el puente vea su título (su primera ventana), deja $ESPERA s para que se asiente, dice su memoria y espera a
        # que el guion lo cierre como una persona (atajo o botón), como mucho $PAUSA s; si no, lo cierra él.
        "./usr/local/bin/prueba-programas":
            "#!/bin/sh\n# Los programas grandes uno a uno (para el guion): abrir, esperar la ventana, memoria, cerrar.\n"
            "ESPERA=${ESPERA:-30}; PAUSA=${PAUSA:-400}; T0=$(date +%s)\n"
            "for p in ${@:-chrome code claude libreoffice gimp blender obs}; do\n"
            "  t0=$(date +%s)\n  prueba-$p &\n"
            "  n=0\n  while [ $n -lt 900 ] && ! journalctl -u dashos-puente -o cat --since @$t0 2>/dev/null | grep -q 'título'; do\n"
            "    sleep 2; n=$((n + 2))\n    [ $n -gt 10 ] && ! pgrep -u caja > /dev/null && break\n  done\n"
            "  if pgrep -u caja > /dev/null; then echo \"programas: $p tiene título a los $(( $(date +%s) - t0 )) s\" > /dev/hvc0\n"
            "  else echo \"programas: $p acabó sin ventana a los $n s; su salida:\" > /dev/hvc0; tail -n 25 /tmp/$p.log | sed \"s/^/$p dice: /\" > /dev/hvc0; fi\n"
            "  sleep $ESPERA\n  prueba-memoria-caja $p\n"
            "  # Si ya no corre (murió con su ventana abierta), lo que dijo: para saber de qué.\n"
            "  pgrep -u caja > /dev/null || { echo \"programas: $p ya no corre; su salida:\" > /dev/hvc0; "
            "tail -n 25 /tmp/$p.log | sed \"s/^/$p dice: /\" > /dev/hvc0; }\n"
            "  n=0\n  while [ $n -lt $PAUSA ] && pgrep -u caja > /dev/null; do sleep 2; n=$((n + 2)); done\n"
            "  if pgrep -u caja > /dev/null; then echo \"programas: $p sigue abierto a los $PAUSA s: se cierra\" > /dev/hvc0; "
            "pkill -u caja; sleep 10; pkill -9 -u caja; else echo \"programas: $p cerrado a los $n s\" > /dev/hvc0; fi\n"
            "  sleep 3\ndone\n"
            "# Lo que dijo el puente de cada uno (sus cuadros, con o sin copia, y su CPU), al acabar.\n"
            "journalctl -u dashos-puente -o cat --no-pager --since @$T0 | grep -E 'título|cuadros' | sed 's/^/puente dice: /' > /dev/hvc0\n"
            "# Y lo demás que dijo (avisos y errores), las últimas 60 líneas, sin lo que se repite.\n"
            "journalctl -u dashos-puente -o cat --no-pager --since @$T0 | grep -vE 'título|cuadros|no hizo la vista|un pool crece' | tail -n 60 | sed 's/^/puente avisa: /' > /dev/hvc0\n"
            "echo \"programas: hecho\" > /dev/hvc0\n",
    })
# S48, paso 1: las claves de pacman. La imagen se hace sin pacman (los paquetes se meten en el PC), así que el anillo de
# claves del invitado está sin crear y `pacman -S` no podría comprobar ninguna firma. Al primer arranque, una vez.
ARCH_FICHEROS["./etc/systemd/system/dashos-pacman-claves.service"] = (
    "[Unit]\nDescription=Las claves de pacman de la caja Linux de DashOS (una vez)\n"
    "ConditionPathExists=!/etc/pacman.d/gnupg/trustdb.gpg\n\n"
    "[Service]\nType=oneshot\nExecStart=/usr/bin/pacman-key --init\n"
    f"ExecStart=/usr/bin/pacman-key --populate {'archlinux' if X86 else 'archlinuxarm'}\n\n"
    "[Install]\nWantedBy=multi-user.target\n")
# Los usuarios y grupos que piden los paquetes (sysusers.d: polkitd, flatpak...): la imagen se hace sin pacman y lleva
# /etc/.updated, así que systemd-sysusers no se ejecutaba (ConditionNeedsUpdate): sin polkitd, polkit no arrancaba.
ARCH_FICHEROS["./etc/systemd/system/systemd-sysusers.service.d/dashos.conf"] = "[Unit]\nConditionNeedsUpdate=\n"
# S7 y S48: Flathub, el repositorio de Flatpak, de serie (para todos: --system). Su fichero (con su clave) se baja en el
# PC al hacer la imagen (`flathub_repo`); se pone al arrancar si falta, sin red.
ARCH_FICHEROS["./etc/systemd/system/dashos-flathub.service"] = (
    "[Unit]\nDescription=Flathub en la caja Linux de DashOS\nConditionPathExists=/usr/share/dashos/flathub.flatpakrepo\n"
    "After=local-fs.target\n\n"
    "[Service]\nType=oneshot\n"
    "ExecStart=/usr/bin/flatpak remote-add --system --if-not-exists flathub /usr/share/dashos/flathub.flatpakrepo\n\n"
    "[Install]\nWantedBy=multi-user.target\n")
ARCH_ENLACES = {"./etc/systemd/system/multi-user.target.wants/dashos-pacman-claves.service":
                "/etc/systemd/system/dashos-pacman-claves.service",
                "./etc/systemd/system/multi-user.target.wants/dashos-puente.service":
                "/etc/systemd/system/dashos-puente.service",
                "./etc/systemd/system/multi-user.target.wants/dashos-agente.service":
                "/etc/systemd/system/dashos-agente.service",
                "./etc/systemd/system/swap.target.wants/dashos-zram.service":
                "/etc/systemd/system/dashos-zram.service"}
ARCH_ENLACES.update(ARCH_ENLACES_X86)
if X86 and APPS:
    ARCH_ENLACES["./etc/systemd/system/multi-user.target.wants/dashos-flathub.service"] = \
        "/etc/systemd/system/dashos-flathub.service"
# Lo que se lleva ya instalado en la imagen (bajado de los servidores de Arch Linux ARM en el PC, con su firma
# comprobada): libwayland para el cliente de prueba y foot, una terminal de Wayland de verdad, con una letra.
# Con GL y Vulkan por software (Mesa: llvmpipe y lavapipe) y sus programas de prueba (es2gears_wayland, vkcube), para
# medir los gráficos de la caja (S25). Con DASHOS_CAJA_APPS=1 (H9, caja-linux-apps), GTK4 con sus demos (gtk4-demo,
# gtk4-widget-factory) y Firefox.
ARCH_PAQUETES = ["wayland", "foot", "ttf-dejavu", "mesa-utils", "vulkan-swrast", "vulkan-tools"] + (["gtk4-demos", "firefox", "strace"] if APPS else [])
# linux-apps-grandes: LibreOffice (con su VCL de GTK 3, que va por Wayland) y GIMP 3 de Arch Linux ARM, bwrap para el
# contenedor de Debian y lo que piden los .deb oficiales (`caja_linux_programas.ARCH_PARA_DEBS`).
if PROGRAMAS:
    import caja_linux_programas as programas_grandes
    ARCH_PAQUETES += ["libreoffice-fresh", "gimp", "bubblewrap", "procps-ng"] + programas_grandes.ARCH_PARA_DEBS
ARCH_REPO = "http://mirror.archlinuxarm.org/aarch64"
ARCH_REPOS = ["core", "extra", "alarm"]
# L2: Arch Linux de x86-64. El espejo de Arch (geo.mirror.pkgbuild.com), sus repositorios y su anillo de claves.
ESPEJO_X86 = "https://geo.mirror.pkgbuild.com"
if X86:
    ARCH_REPOS = ["core", "extra"]
    # `base` (systemd, el shell, coreutils...): el rootfs de x86 es el de arranque de Arch (bootstrap), que solo trae
    # pacman y lo suyo. El sonido (tarea 4): PipeWire con WirePlumber, pipewire-pulse y pipewire-alsa; alsa-utils
    # (aplay, speaker-test) para probarlo.
    # sudo: lo confirma un administrador de DashOS (`sudo-pregunta`).
    ARCH_PAQUETES = ["base"] + ARCH_PAQUETES + ["alsa-utils", "pipewire", "wireplumber", "pipewire-pulse", "pipewire-alsa", "sudo"]
    # S7 y S48: Flatpak de serie, con Flathub (`dashos-flathub.service`), para los programas con ventana que instala
    # Paq (o quien lo use a mano en foot).
    if APPS:
        ARCH_PAQUETES.append("flatpak")
ANILLO = "archlinux" if X86 else "archlinuxarm"


def url_repo(repo, fichero):
    """Dónde está `fichero` del repositorio `repo` (la base de datos o un paquete)."""
    return f"{ESPEJO_X86}/{repo}/os/x86_64/{fichero}" if X86 else f"{ARCH_REPO}/{repo}/{fichero}"
PAQUETES = ARCH / "paquetes"
SYSROOT = ARCH / "sysroot"


def arch_bajar_x86():
    """L2: el rootfs de arranque de Arch Linux de x86-64 (archlinux-bootstrap), con su firma comprobada con el anillo de
    claves de Arch del PC (una clave de las de confianza, no revocada). Se vuelve a empaquetar como el de ARM (nombres
    con "./" delante, sin comprimir), para que lo demás valga igual."""
    ARCH.mkdir(parents=True, exist_ok=True)
    destino = ARCH / "rootfs-x86_64.tar"
    zst = ARCH / "archlinux-bootstrap-x86_64.tar.zst"
    if destino.exists():
        return destino
    for ext in (".sig", ""):
        bajar(f"{ESPEJO_X86}/iso/latest/{zst.name}{ext}", ARCH / (zst.name + ext))
    anillos = Path("/usr/share/pacman/keyrings")
    confianza = [l.split(":")[0] for l in (anillos / "archlinux-trusted").read_text().splitlines() if l and not l.startswith("#")]
    revocadas = (anillos / "archlinux-revoked").read_text().split()
    # Como pacman-key: vale la clave que firma si está firmada por una de las maestras de Arch (archlinux-trusted, que
    # pacman-key pone con confianza plena) y no está revocada.
    with tempfile.TemporaryDirectory() as gpg:
        entorno = dict(os.environ, GNUPGHOME=gpg)
        subprocess.run(["gpg", "-q", "--import", anillos / "archlinux.gpg"], env=entorno, check=True, capture_output=True)
        r = subprocess.run(["gpg", "--status-fd", "1", "--verify", str(zst) + ".sig", zst], env=entorno,
                           capture_output=True, text=True)
        validas = [l.split() for l in r.stdout.splitlines() if l.startswith("[GNUPG:] VALIDSIG")]
        firmantes = set()
        if validas:
            sigs = subprocess.run(["gpg", "--with-colons", "--list-sigs", validas[0][-1]], env=entorno,
                                  capture_output=True, text=True).stdout
            firmantes = {l.split(":")[4] for l in sigs.splitlines() if l.startswith("sig:")}
    maestra = any(h[-16:] in firmantes for h in confianza)
    # VALIDSIG <huella de la subclave> ... <huella de la principal> (la última).
    if not validas or not maestra or validas[0][2] in revocadas or validas[0][-1] in revocadas:
        raise SystemExit("la firma del rootfs de Arch no es de una clave de confianza:\n" + r.stdout + r.stderr)
    print("rootfs de arranque de Arch Linux (x86-64): firma bien (clave", validas[0][-1] + ")")
    tmp = destino.with_suffix(".part")
    with tarfile.open(zst, "r:zst") as t, tarfile.open(tmp, "w", format=tarfile.PAX_FORMAT) as o:
        for m in t:
            n = m.name
            if not n.startswith("root.x86_64"):
                continue
            m.name = "." + n[len("root.x86_64"):] if n != "root.x86_64" else "."
            if m.islnk():
                m.linkname = "./" + m.linkname[len("root.x86_64/"):]
            o.addfile(m, t.extractfile(m) if m.isreg() else None)
    tmp.rename(destino)
    return destino


def arch_bajar():
    if X86:
        return arch_bajar_x86()
    ARCH.mkdir(parents=True, exist_ok=True)
    tar = ARCH / "ArchLinuxARM-aarch64-latest.tar.gz"
    for ext in (".md5", ".sig", ""):
        bajar(ARCH_URL + ext, ARCH / (tar.name + ext))
    md5 = hashlib.md5()
    with open(tar, "rb") as f:
        while b := f.read(1 << 20):
            md5.update(b)
    esperado = (ARCH / (tar.name + ".md5")).read_text().split()[0]
    if md5.hexdigest() != esperado:
        raise SystemExit(f"el MD5 del rootfs no casa ({md5.hexdigest()} y no {esperado}): bórralo y vuelve a bajarlo")
    # La firma, con la clave pública que trae el rootfs; vale si la huella es la que publica Arch Linux ARM.
    with tempfile.TemporaryDirectory() as gpg:
        with tarfile.open(tar) as t:
            clave = t.extractfile("./usr/share/pacman/keyrings/archlinuxarm.gpg").read()
        (Path(gpg) / "clave.gpg").write_bytes(clave)
        entorno = dict(os.environ, GNUPGHOME=gpg)
        subprocess.run(["gpg", "-q", "--import", Path(gpg) / "clave.gpg"], env=entorno, check=True,
                       capture_output=True)
        r = subprocess.run(["gpg", "--status-fd", "1", "--verify", str(tar) + ".sig", tar], env=entorno,
                           capture_output=True, text=True)
        if f"VALIDSIG {ARCH_HUELLA}" not in r.stdout:
            raise SystemExit("la firma del rootfs no es de la clave de Arch Linux ARM:\n" + r.stdout + r.stderr)
    print("rootfs de Arch Linux ARM: MD5 y firma bien (clave", ARCH_HUELLA + ")")
    return tar


# Lo que hacen los ganchos de pacman al instalar y aquí se hace en el PC (los paquetes se meten sin pacman): las
# cachés que los programas grandes (GTK4, H9) necesitan o tardan en hacer en QEMU sin aceleración. Las carpetas de
# donde salen, que se copian aparte al hacer el tar.
CACHES = ("./usr/share/glib-2.0/schemas/", "./usr/share/fonts/", "./etc/fonts/", "./usr/share/fontconfig/",
          "./usr/share/mime/packages/")


def arch_caches(dentro, poner):
    """Con lo copiado de `CACHES` en `dentro`: los esquemas de GSettings compilados (sin ellos, GTK aborta), la caché
    de fontconfig (con --sysroot: los nombres, los del invitado; el formato, el mismo en aarch64 y x86_64, little-endian
    de 64 bits) y la base de tipos MIME. `poner(ruta, datos)` los mete en el tar."""
    esquemas = dentro / "usr/share/glib-2.0/schemas"
    if esquemas.is_dir():
        run("glib-compile-schemas", f"--targetdir={dentro}", esquemas)
        if (dentro / "gschemas.compiled").exists():
            poner("./usr/share/glib-2.0/schemas/gschemas.compiled", (dentro / "gschemas.compiled").read_bytes())
    if (dentro / "etc/fonts/fonts.conf").exists():
        subprocess.run(["fc-cache", "-s", "-f", f"--sysroot={dentro}"], check=False, capture_output=True)
        for f in sorted((dentro / "var/cache/fontconfig").glob("*")):
            poner(f"./var/cache/fontconfig/{f.name}", f.read_bytes())
    mime = dentro / "usr/share/mime"
    if (mime / "packages").is_dir() and shutil.which("update-mime-database"):
        subprocess.run(["update-mime-database", mime], check=False, capture_output=True,
                       env=dict(os.environ, PKGSYSTEM_ENABLE_FSYNC="0"))
        for f in sorted(mime.glob("*")):
            if f.is_file():
                poner(f"./usr/share/mime/{f.name}", f.read_bytes())


def arch_tar(origen, destino, paquetes=(), propios=(), anadidos=()):
    """El tar del rootfs con los cambios de ARCH_FICHEROS, ARCH_MASCARAS y ARCH_QUITAR, los paquetes de `paquetes`
    (instalados a mano: sus ficheros y su entrada en la base de pacman) y los ficheros `propios` (ruta del invitado,
    fichero del PC); sin comprimir, para mke2fs. Con las cachés de `arch_caches`. linux-apps-grandes: las líneas de
    `ARCH_ANADIR` al final de esos ficheros del rootfs (el usuario de la caja), lo de `ARCH_DE_CAJA` en su carpeta y
    suyo, y lo de los tar de `anadidos` (lo que no es de Arch: `caja_linux_programas.hacer_tar`)."""
    hecho = set()
    nombres = set()
    mtime_usr = 0
    tmp = destino.with_suffix(".part")
    copia = Path(tempfile.mkdtemp(prefix="caja-caches-"))
    mtimes = {}

    def copiar(m, f):
        """Copia en `copia` lo que va a las cachés (con la hora de su carpeta: fontconfig la mira)."""
        if not m.name.startswith(CACHES) and m.name.rstrip("/") + "/" not in CACHES:
            return
        d = copia / m.name.lstrip("./")
        if m.isdir():
            d.mkdir(parents=True, exist_ok=True)
            mtimes[d] = m.mtime
        elif m.isreg():
            d.parent.mkdir(parents=True, exist_ok=True)
            d.write_bytes(f.read())
        elif m.issym():
            d.parent.mkdir(parents=True, exist_ok=True)
            if not d.is_symlink():
                d.symlink_to(m.linkname)

    # Los paquetes que ponen al día uno del rootfs: sus ficheros pisan los de él, y su entrada vieja no va.
    pisar, viejos = set(), []
    for pk in paquetes:
        if str(pk) in ACTUALIZAR:
            viejos.append(re.compile(r"^\./var/lib/pacman/local/" + re.escape(ACTUALIZAR[str(pk)]) + r"-[0-9]"))
            with tarfile.open(pk) as t:
                pisar.update("./" + m.name.lstrip("./").rstrip("/") for m in t if not m.isdir())
    with tarfile.open(origen) as ent, tarfile.open(tmp, "w", format=tarfile.PAX_FORMAT) as sal:
        for m in ent:
            if m.name in ARCH_QUITAR or (not m.isdir() and m.name in pisar) or any(v.match(m.name) for v in viejos):
                continue
            if m.name == "./usr":
                mtime_usr = m.mtime
            nombres.add(m.name.rstrip("/"))
            if m.name in ARCH_ANADIR:
                datos = ent.extractfile(m).read() + ARCH_ANADIR[m.name].encode()
                m.size = len(datos)
                sal.addfile(m, io.BytesIO(datos))
                continue
            if m.name in ARCH_FICHEROS:
                datos = ARCH_FICHEROS[m.name].encode()
                m.size = len(datos)
                sal.addfile(m, io.BytesIO(datos))
                hecho.add(m.name)
                continue
            if m.isreg() and m.name.startswith(CACHES):
                datos = ent.extractfile(m).read()
                copiar(m, io.BytesIO(datos))
                sal.addfile(m, io.BytesIO(datos))
                continue
            copiar(m, None)
            sal.addfile(m, ent.extractfile(m) if m.isreg() else None)
        ahora = int(time.time())

        def poner(nombre, tipo=tarfile.REGTYPE, datos=b"", enlace="", modo=0o644, uid=0):
            i = tarfile.TarInfo(nombre)
            i.type, i.mode, i.mtime, i.uid, i.gid = tipo, modo, ahora, uid, uid
            i.uname = i.gname = "root" if uid == 0 else "caja"
            i.linkname, i.size = enlace, len(datos)
            sal.addfile(i, io.BytesIO(datos) if tipo == tarfile.REGTYPE else None)
            nombres.add(nombre)

        nuevos = [n for n in ARCH_FICHEROS if n not in hecho]
        # Las carpetas que no traiga el rootfs, de arriba abajo (también las de los enlaces y los guiones).
        carpetas = set()
        for n in [*nuevos, *ARCH_ENLACES, *ARCH_GUIONES, *(d for d, _ in propios)]:
            partes = n.split("/")
            carpetas.update("/".join(partes[:k]) for k in range(2, len(partes)))
        for c in sorted(carpetas, key=lambda c: c.count("/")):
            if c not in nombres:
                poner(c, tarfile.DIRTYPE, modo=0o755)
        for n in nuevos:
            poner(n, datos=ARCH_FICHEROS[n].encode())
        for s in ARCH_MASCARAS:
            poner(f"./etc/systemd/system/{s}", tarfile.SYMTYPE, enlace="/dev/null", modo=0o777)
        for n, e in ARCH_ENLACES.items():
            poner(n, tarfile.SYMTYPE, enlace=e, modo=0o777)
        for n, d in ARCH_GUIONES.items():
            poner(n, datos=d.encode(), modo=0o755)
        # Los paquetes: sus ficheros (sin repetir lo que ya hay) y su entrada en /var/lib/pacman/local.
        for pk in paquetes:
            with tarfile.open(pk) as t:
                info = {}
                ficheros = []
                for m in t:
                    if m.name in (".PKGINFO", ".BUILDINFO", ".MTREE", ".INSTALL", ".CHANGELOG"):
                        if m.name == ".PKGINFO":
                            for l in t.extractfile(m).read().decode().splitlines():
                                if " = " in l and not l.startswith("#"):
                                    k, v = l.split(" = ", 1)
                                    info.setdefault(k, []).append(v)
                        continue
                    nombre = "./" + m.name.lstrip("./").rstrip("/")
                    ficheros.append(m.name.rstrip("/") + ("/" if m.isdir() else ""))
                    if nombre in nombres:
                        continue
                    nombres.add(nombre)
                    m.name = nombre
                    m.uid = m.gid = 0
                    m.uname = m.gname = "root"
                    if m.isreg() and nombre.startswith(CACHES):
                        datos = t.extractfile(m).read()
                        copiar(m, io.BytesIO(datos))
                        sal.addfile(m, io.BytesIO(datos))
                        continue
                    copiar(m, None)
                    sal.addfile(m, t.extractfile(m) if m.isreg() else None)
            nv = f"{info['pkgname'][0]}-{info['pkgver'][0]}"
            desc = [("NAME", info["pkgname"]), ("VERSION", info["pkgver"]), ("BASE", info.get("pkgbase", [])),
                    ("DESC", info.get("pkgdesc", [])), ("URL", info.get("url", [])), ("ARCH", info.get("arch", [])),
                    ("BUILDDATE", info.get("builddate", [])), ("INSTALLDATE", [str(ahora)]),
                    ("PACKAGER", info.get("packager", [])), ("SIZE", info.get("size", [])), ("REASON", ["1"]),
                    ("LICENSE", info.get("license", [])), ("DEPENDS", info.get("depend", [])),
                    ("PROVIDES", info.get("provides", []))]
            texto = "".join(f"%{k}%\n" + "".join(x + "\n" for x in v) + "\n" for k, v in desc if v)
            poner(f"./var/lib/pacman/local/{nv}", tarfile.DIRTYPE, modo=0o755)
            poner(f"./var/lib/pacman/local/{nv}/desc", datos=texto.encode())
            poner(f"./var/lib/pacman/local/{nv}/files",
                  datos=("%FILES%\n" + "".join(f + "\n" for f in sorted(ficheros)) + "\n").encode())
        for destino_inv, fichero in propios:
            poner(destino_inv, datos=Path(fichero).read_bytes(), modo=0o755)
        # linux-apps-grandes: lo de fuera de Arch (los .deb oficiales y el contenedor de Debian), sin pisar lo que hay.
        for extra in anadidos:
            with tarfile.open(extra) as t:
                for m in t:
                    if m.name in nombres:
                        continue
                    nombres.add(m.name)
                    sal.addfile(m, t.extractfile(m) if m.isreg() else None)
        # La carpeta del usuario de la caja y lo suyo (configuración de los programas), suyo.
        if ARCH_DE_CAJA:
            carpetas = set()
            for n in ARCH_DE_CAJA:
                partes = n.split("/")
                carpetas.update("/".join(partes[:k]) for k in range(3, len(partes)))
            for c in sorted(carpetas, key=lambda c: c.count("/")):
                if c not in nombres:
                    poner(c, tarfile.DIRTYPE, modo=0o700 if c == "./home/caja" else 0o755, uid=1100)
            for n, d in ARCH_DE_CAJA.items():
                poner(n, datos=d if isinstance(d, bytes) else d.encode(), uid=1100)
        # Las cachés (H9): las carpetas copiadas, con la hora que tienen en el tar.
        for d, t in sorted(mtimes.items(), key=lambda x: -len(str(x[0]))):
            os.utime(d, (t, t))
        if APPS:
            if "./var/cache/fontconfig" not in nombres:
                poner("./var/cache/fontconfig", tarfile.DIRTYPE, modo=0o755)
            # Lo que hace el gancho de fontconfig de pacman (40-fontconfig-config): /etc/fonts/conf.d/<x> apunta a
            # /usr/share/fontconfig/conf.default/<x>. Sin esas reglas, "sans-serif" no era ninguna fuente y Firefox
            # pintaba las páginas con una de máquina de escribir (lo contó el usuario, 2026-12-03). En la copia, con
            # enlaces relativos: fc-cache --sysroot las lee antes de hacer la caché.
            confd = copia / "etc/fonts/conf.d"
            for regla in sorted((copia / "usr/share/fontconfig/conf.default").glob("*.conf")):
                nombre = f"./etc/fonts/conf.d/{regla.name}"
                if confd.is_dir() and not (confd / regla.name).exists() and nombre not in nombres:
                    (confd / regla.name).symlink_to(f"../../../usr/share/fontconfig/conf.default/{regla.name}")
                    poner(nombre, tarfile.SYMTYPE, enlace=f"/usr/share/fontconfig/conf.default/{regla.name}", modo=0o777)
            arch_caches(copia, lambda ruta, datos: poner(ruta, datos=datos))
        shutil.rmtree(copia, ignore_errors=True)
        # /etc y /var al día respecto de /usr (ConditionNeedsUpdate): sin ldconfig, hwdb ni catálogo en el primer
        # arranque (el rootfs ya los trae hechos).
        marca = (f"TIMESTAMP_NSEC={mtime_usr * 1_000_000_000}\n").encode()
        poner("./etc/.updated", datos=marca)
        poner("./var/.updated", datos=marca)
    tmp.rename(destino)


def arch_disco(tar, paquetes=(), propios=(), anadidos=()):
    raiz = ARCH / "raiz.tar"
    # Se rehace si cambia lo que lleva (los paquetes, lo propio, este fichero) o el rootfs.
    huella = hashlib.sha256(json.dumps([str(tar), tar.stat().st_mtime, [str(p) for p in paquetes],
                                        [(d, str(f), Path(f).stat().st_mtime) for d, f in propios],
                                        [(str(a), Path(a).stat().st_mtime) for a in anadidos],
                                        Path(__file__).read_text(),
                                        (Path(__file__).parent / "caja_linux_programas.py").read_text() if PROGRAMAS else ""]).encode()).hexdigest()
    marca = raiz.with_suffix(".huella")
    if not raiz.exists() or not marca.exists() or marca.read_text() != huella:
        print("haciendo", raiz, flush=True)
        arch_tar(tar, raiz, paquetes, propios, anadidos)
        marca.write_text(huella)
    tmp = DISCO_ARCH.with_suffix(".part")
    if tmp.exists():
        tmp.unlink()
    with open(tmp, "wb") as f:
        f.truncate(TAM_DISCO_ARCH)
    primero = INICIO_PARTICION // 512
    ultimo = primero + TAM_PARTICION_ARCH // 512 - 1
    # El mke2fs del sistema (el del SDK de Android, si va antes en el PATH, no sabe leer un tar).
    mke2fs = next((m for m in ("/usr/bin/mke2fs", "/usr/sbin/mke2fs", "/sbin/mke2fs") if Path(m).exists()), "mke2fs")
    run(mke2fs, "-q", "-F", "-t", "ext4", "-L", "caja-arch", "-E", f"offset={INICIO_PARTICION},nodiscard", "-d", raiz, tmp,
        f"{TAM_PARTICION_ARCH // 1024}k")
    # La GPT, después: mke2fs con offset borra el principio del fichero (lo de otros sistemas de archivos).
    d0, d1 = INICIO_DASHOS // 512, (INICIO_DASHOS + TAM_DASHOS) // 512 - 1
    run("sgdisk", "-o", "-n", f"1:{d0}:{d1}", "-t", f"1:{TIPO_DASHOS}", "-c", "1:DashOS",
        "-n", f"2:{primero}:{ultimo}", "-t", f"2:{TIPO_CAJA_LINUX}", "-c", "2:caja Linux", tmp)
    tmp.rename(DISCO_ARCH)
    print("disco de Arch:", DISCO_ARCH, f"{TAM_DISCO_ARCH >> 30} GB: DashOS del MB 1 al 8, la caja Linux desde el 8")


def poner_dashos(args):
    """Copia el RedoxFS del disco de las pruebas (`nvme.img`: MBR y una partición de DashOS desde el MB 1) en la partición
    de DashOS del disco de Arch. Lo hace `make arranque-virt-arch` (y las de las apps y los programas) antes de cada prueba,
    sobre su copia (QEMU usa el disco con snapshot=on: nada de lo que escriban DashOS o Arch se queda).

    El disco de Arch deja sitio para 7 MB (del MB 1 al 8). Si el RedoxFS ya no cabe (el disco de las pruebas crece con lo
    que lleva: los programas de POSIX, los iconos de Linux...), la copia se rehace como la de x86: DashOS entero desde el MB
    1 y la partición de la caja Linux detrás, en el MB siguiente, con el ext4 copiado sin los huecos. El de `~/.cache` no
    se toca."""
    nvme, disco = Path(args.nvme), Path(args.disco)
    datos = nvme.read_bytes()
    if len(datos) < 512 or datos[510:512] != b"\x55\xaa":
        raise SystemExit(f"{nvme} no es el disco de las pruebas (sin MBR)")
    inicio = int.from_bytes(datos[0x1be + 8:0x1be + 12], "little") * 512
    tam = int.from_bytes(datos[0x1be + 12:0x1be + 16], "little") * 512
    if inicio != INICIO_DASHOS or tam == 0 or inicio + tam > len(datos):
        raise SystemExit(f"{nvme}: la partición de DashOS no empieza en el MB 1 ({inicio} bytes, {tam} de largo)")
    redox = datos[inicio:inicio + tam]
    if tam <= TAM_DASHOS:
        with open(disco, "r+b") as f:
            f.seek(INICIO_DASHOS)
            f.write(redox)
        print(f"RedoxFS de {nvme} en la partición de DashOS de {disco}")
        return
    # No cabe: se rehace la copia con la partición de DashOS a su medida.
    tabla = subprocess.run(["sgdisk", "-p", disco], capture_output=True, text=True, check=True).stdout
    filas = [l.split() for l in tabla.splitlines() if l.strip()[:1].isdigit() and len(l.split()) >= 6]
    linux = [f for f in filas if f[0] == "2"]
    if len(linux) != 1:
        raise SystemExit(f"{disco}: no tiene la partición de la caja Linux (la 2)")
    l0, l1 = int(linux[0][1]), int(linux[0][2])
    tam_linux = (l1 - l0 + 1) * 512
    d0, d1 = INICIO_DASHOS // 512, (INICIO_DASHOS + tam) // 512 - 1
    primero = (d1 + 1 + 2047) // 2048 * 2048
    total = primero * 512 + tam_linux + (1 << 20)
    tmp = disco.with_suffix(".part")
    if tmp.exists():
        tmp.unlink()
    with open(tmp, "wb") as f:
        f.truncate(total)
        f.seek(INICIO_DASHOS)
        f.write(redox)
    run("dd", f"if={disco}", f"of={tmp}", "bs=1M", f"skip={l0 * 512 >> 20}", f"seek={primero * 512 >> 20}",
        f"count={tam_linux >> 20}", "conv=sparse,notrunc", "status=none")
    run("sgdisk", "-Z", tmp, capture_output=True)
    run("sgdisk", "-o", "-n", f"1:{d0}:{d1}", "-t", f"1:{TIPO_DASHOS}", "-c", "1:DashOS",
        "-n", f"2:{primero}:{primero + tam_linux // 512 - 1}", "-t", f"2:{TIPO_CAJA_LINUX}", "-c", "2:caja Linux", tmp,
        capture_output=True)
    tmp.rename(disco)
    print(f"RedoxFS de {nvme} ({tam >> 20} MB, no cabe en los 7 del disco de Arch): {disco} rehecho, con la caja Linux "
          f"desde el MB {primero * 512 >> 20}")


def disco_x86(args):
    """L4 (docs/CAJA_LINUX_X86_LOOP.md): el disco de la imagen de usar de x86 con la caja Linux: la GPT del disco de serie
    (`target/nvme-x86.img`, su partición de DashOS tal cual, en su sitio) y, detrás, la partición de la caja Linux con el
    ext4 de Arch de x86-64 (el de `disco-arch.img`, copiado sin los huecos). El de serie y el de Arch no se tocan.

    S29 y S48: la partición lleva detrás del ext4 el sitio para la instantánea de la caja (`ZONA_INSTANTANEA`: el mapa,
    la zona de copias y la cabecera en su último sector; `caja-linux/vmm/src/instantanea.rs`). El invitado no lo ve."""
    nvme, salida = Path(args.nvme), Path(args.salida)
    arch = Path(args.arch) if args.arch else DISCO_ARCH
    tabla = subprocess.run(["sgdisk", "-p", nvme], capture_output=True, text=True, check=True).stdout
    filas = [l.split() for l in tabla.splitlines() if l.strip()[:1].isdigit() and len(l.split()) >= 6]
    if len(filas) != 1:
        raise SystemExit(f"{nvme}: se esperaba una partición (la de DashOS)")
    d0, d1 = int(filas[0][1]), int(filas[0][2])
    primero = (d1 + 1 + 2047) // 2048 * 2048
    tam = TAM_PARTICION_ARCH
    if tam % (TROZO_INSTANTANEA * 512):
        raise SystemExit("el ext4 de Arch no mide un múltiplo de 64 KB: la instantánea no cabe")
    particion = tam + ZONA_INSTANTANEA
    total = primero * 512 + particion + (1 << 20)
    tmp = salida.with_suffix(".part")
    with open(tmp, "wb") as f:
        f.truncate(total)
    run("dd", f"if={nvme}", f"of={tmp}", "bs=1M", "conv=sparse,notrunc", "status=none")
    run("dd", f"if={arch}", f"of={tmp}", "bs=1M", f"skip={INICIO_PARTICION >> 20}", f"seek={primero * 512 >> 20}",
        f"count={tam >> 20}", "conv=sparse,notrunc", "status=none")
    # La cabecera de la instantánea (sin ninguna tomada); el mapa, a cero por ser el fichero con huecos.
    cabecera = MARCA_INSTANTANEA + struct.pack("<QIIQQ", tam // 512, 0, 0, 0, 0)
    with open(tmp, "r+b") as f:
        f.seek(primero * 512 + particion - 512)
        f.write(cabecera.ljust(512, b"\0"))
    run("sgdisk", "-Z", tmp, capture_output=True)
    run("sgdisk", "-o", "-n", f"1:{d0}:{d1}", "-t", f"1:{TIPO_DASHOS}", "-c", "1:DashOS",
        "-n", f"2:{primero}:{primero + particion // 512 - 1}", "-t", f"2:{TIPO_CAJA_LINUX}", "-c", "2:caja Linux", tmp,
        capture_output=True)
    tmp.rename(salida)
    print(f"disco de x86 con la caja Linux: {salida}, {total >> 20} MB (DashOS {(d1 - d0 + 1) >> 11} MB, caja Linux "
          f"{tam >> 20} MB y {ZONA_INSTANTANEA >> 20} MB para su instantánea)")


def arch_bases():
    """Las bases de datos de los repositorios de Arch Linux ARM: nombre → (repo, desc) y lo que da cada paquete."""
    PAQUETES.mkdir(parents=True, exist_ok=True)
    por_nombre, da = {}, {}
    for repo in ARCH_REPOS:
        db = PAQUETES / f"{repo}.db"
        # Las bases cambian a diario: se bajan si tienen más de un día.
        if db.exists() and time.time() - db.stat().st_mtime > 86400:
            db.unlink()
        bajar(url_repo(repo, f"{repo}.db"), db)
        # Cada paquete es una carpeta con `desc` y, en algunas bases, `depends` aparte: se juntan.
        carpetas = {}
        with tarfile.open(db) as t:
            for m in t:
                if not m.isreg() or "/" not in m.name:
                    continue
                campos, clave = carpetas.setdefault(m.name.rsplit("/", 1)[0], {}), None
                for l in t.extractfile(m).read().decode().splitlines():
                    if l.startswith("%") and l.endswith("%"):
                        clave = l.strip("%")
                        campos[clave] = []
                    elif l and clave:
                        campos[clave].append(l)
        for campos in carpetas.values():
            if "NAME" in campos:
                nombre = campos["NAME"][0]
                por_nombre.setdefault(nombre, (repo, campos))
                for x in campos.get("PROVIDES", []):
                    da.setdefault(x.split("=")[0], nombre)
    return por_nombre, da


def arch_instalados(tar):
    """Lo que ya trae el rootfs: nombres de paquete y lo que dan."""
    cache = ARCH / "instalados.json"
    if cache.exists() and cache.stat().st_mtime > tar.stat().st_mtime:
        return set(json.loads(cache.read_text()))
    hay = set()
    with tarfile.open(tar) as t:
        for m in t:
            if m.name.startswith("./var/lib/pacman/local/") and m.name.endswith("/desc"):
                clave = None
                for l in t.extractfile(m).read().decode().splitlines():
                    if l.startswith("%") and l.endswith("%"):
                        clave = l.strip("%")
                    elif l and clave in ("NAME", "PROVIDES"):
                        hay.add(l.split("=")[0])
    cache.write_text(json.dumps(sorted(hay)))
    return hay


def _segmentos(v):
    return re.findall(r"\d+|[a-zA-Z]+", v)


def vercmp(a, b):
    """Compara versiones de pacman (época:versión-revisión), como su `vercmp`: -1, 0 o 1."""
    def partes(v):
        e, _, resto = v.rpartition(":") if ":" in v else ("0", "", v)
        ver, _, rel = resto.partition("-")
        return int(e or 0), ver, rel
    def cmp(x, y):
        sx, sy = _segmentos(x), _segmentos(y)
        for p, q in zip(sx, sy):
            if p.isdigit() and q.isdigit():
                d = (int(p) > int(q)) - (int(p) < int(q))
            elif p.isdigit() != q.isdigit():
                d = 1 if p.isdigit() else -1
            else:
                d = (p > q) - (p < q)
            if d:
                return d
        return (len(sx) > len(sy)) - (len(sx) < len(sy))
    (ea, va, ra), (eb, vb, rb) = partes(a), partes(b)
    if ea != eb:
        return (ea > eb) - (ea < eb)
    d = cmp(va, vb)
    if d or not ra or not rb:
        return d
    return cmp(ra, rb)


def arch_versiones(tar):
    """Las versiones de los paquetes que trae el rootfs: nombre → versión."""
    cache = ARCH / "versiones.json"
    if cache.exists() and cache.stat().st_mtime > tar.stat().st_mtime:
        return json.loads(cache.read_text())
    v = {}
    with tarfile.open(tar) as t:
        for m in t:
            if m.name.startswith("./var/lib/pacman/local/") and m.name.endswith("/desc"):
                campos, clave = {}, None
                for l in t.extractfile(m).read().decode().splitlines():
                    if l.startswith("%") and l.endswith("%"):
                        clave = l.strip("%")
                    elif l and clave:
                        campos.setdefault(clave, []).append(l)
                if "NAME" in campos and "VERSION" in campos:
                    v[campos["NAME"][0]] = campos["VERSION"][0]
    cache.write_text(json.dumps(v))
    return v


# Los paquetes del rootfs que hay que poner al día porque lo nuevo los necesita y el repositorio los tiene más nuevos
# (GTK4 pide un glib2 más nuevo que el del rootfs): fichero → nombre. Sus ficheros pisan los del rootfs y su entrada vieja en la base de
# pacman no se copia (lo hace `arch_tar`).
ACTUALIZAR = {}
# Lo que no se pone al día así: el arranque y los programas de base (con sus bibliotecas nuevas siguen funcionando).
NO_ACTUALIZAR = {"systemd", "dbus", "bash", "coreutils", "pam", "util-linux", "kmod", "cryptsetup", "device-mapper",
                 "linux-api-headers", "hwdata", "tzdata", "glibc"}


def arch_paquetes(tar):
    """Baja `ARCH_PAQUETES` y lo que necesiten que no traiga el rootfs, con su suma y su firma comprobadas (la firma,
    con el anillo de claves de Arch Linux ARM que trae el propio rootfs). Devuelve los ficheros, en orden."""
    por_nombre, da = arch_bases()
    hay = arch_instalados(tar)
    versiones = arch_versiones(tar)
    quiero, cola = [], list(ARCH_PAQUETES)
    actualizar = set()
    while cola:
        dep = cola.pop(0)
        nombre = dep
        for op in (">=", "<=", "=", ">", "<"):
            nombre = nombre.split(op)[0]
        if nombre in hay:
            # Del rootfs, pero quizá viejo: Arch Linux ARM no dice en sus dependencias qué versión hace falta (se pone
            # todo al día a la vez), así que lo que piden los paquetes nuevos y en el repositorio es más nuevo, se pone al
            # día (GTK 4.24 necesita el glib2 2.90 del repositorio; el rootfs trae el 2.88).
            if not APPS or nombre not in versiones or nombre not in por_nombre or nombre in actualizar or nombre in NO_ACTUALIZAR:
                continue
            if vercmp(por_nombre[nombre][1]["VERSION"][0], versiones[nombre]) <= 0:
                continue
            actualizar.add(nombre)
            quiero.append(nombre)
            cola.extend(por_nombre[nombre][1].get("DEPENDS", []))
            continue
        real = nombre if nombre in por_nombre else da.get(nombre)
        if real is None:
            raise SystemExit(f"el paquete {nombre} no está en {ARCH_REPOS}")
        if real in quiero:
            continue
        quiero.append(real)
        hay.add(real)
        cola.extend(por_nombre[real][1].get("DEPENDS", []))
    print("paquetes de Arch Linux ARM para la imagen:", " ".join(quiero), flush=True)
    if actualizar:
        print("del rootfs, puestos al día:", " ".join(sorted(f"{n} {versiones[n]} → {por_nombre[n][1]['VERSION'][0]}" for n in actualizar)), flush=True)
    with tempfile.TemporaryDirectory() as gpg:
        entorno = dict(os.environ, GNUPGHOME=gpg)
        with tarfile.open(tar) as t:
            (Path(gpg) / "anillo.gpg").write_bytes(t.extractfile(f"./usr/share/pacman/keyrings/{ANILLO}.gpg").read())
            revocadas = t.extractfile(f"./usr/share/pacman/keyrings/{ANILLO}-revoked").read().decode().split()
        subprocess.run(["gpg", "-q", "--import", Path(gpg) / "anillo.gpg"], env=entorno, check=True, capture_output=True)
        ficheros = []
        for n in quiero:
            repo, d = por_nombre[n]
            f = PAQUETES / d["FILENAME"][0]
            bajar(url_repo(repo, f.name), f)
            bajar(url_repo(repo, f.name + ".sig"), Path(str(f) + ".sig"))
            if hashlib.sha256(f.read_bytes()).hexdigest() != d["SHA256SUM"][0]:
                f.unlink()
                raise SystemExit(f"la suma de {f.name} no casa con la de la base de {repo}: borrado, vuelve a probar")
            r = subprocess.run(["gpg", "--status-fd", "1", "--verify", str(f) + ".sig", f], env=entorno,
                               capture_output=True, text=True)
            firma = [l.split()[2] for l in r.stdout.splitlines() if l.startswith("[GNUPG:] VALIDSIG")]
            if not firma or firma[0] in revocadas:
                raise SystemExit(f"la firma de {f.name} no es de una clave de Arch Linux ARM:\n{r.stdout}{r.stderr}")
            ficheros.append(f)
            if n in actualizar:
                ACTUALIZAR[str(f)] = n
    print(f"{len(ficheros)} paquetes: suma y firma bien", flush=True)
    return ficheros


def arch_sysroot(tar, paquetes):
    """Lo justo para compilar en el PC un programa de C para Arch Linux ARM: las cabeceras y las bibliotecas de
    /usr/lib del rootfs y de los paquetes."""
    hecho = SYSROOT / ".hecho"
    if hecho.exists() and hecho.stat().st_mtime > tar.stat().st_mtime:
        return SYSROOT
    if SYSROOT.exists():
        shutil.rmtree(SYSROOT)
    SYSROOT.mkdir(parents=True)

    def sirve(nombre):
        n = nombre.lstrip("./")
        return n.startswith("usr/include/") or (n.startswith("usr/lib/") and "/" not in n[len("usr/lib/"):])

    for origen in [tar, *paquetes]:
        with tarfile.open(origen) as t:
            t.extractall(SYSROOT, members=[m for m in t if sirve(m.name) and (m.isreg() or m.issym() or m.isdir())],
                         filter="tar")
    # Como en Arch: /lib es /usr/lib (así sirve también para probar con qemu-aarch64 -L).
    (SYSROOT / "lib").symlink_to("usr/lib")
    hecho.write_text("")
    return SYSROOT


def arch_ventana(sysroot):
    """El cliente de prueba (caja-linux/invitado/ventana_wayland.c), para aarch64 con el libwayland de Arch."""
    sal = ARCH / "ventana_wayland"
    fuente = RAIZ / "caja-linux/invitado/ventana_wayland.c"
    gen = ARCH / "gen"
    gen.mkdir(exist_ok=True)
    # Los XML, los del repositorio (wayland/protocolos): xdg-shell y la decoración del compositor (H9).
    codigo = []
    for xml in ["xdg-shell", "xdg-decoration-unstable-v1"]:
        x = RAIZ / "wayland/protocolos" / f"{xml}.xml"
        run("wayland-scanner", "client-header", x, gen / f"{xml}-client-protocol.h")
        run("wayland-scanner", "private-code", x, gen / f"{xml}-protocol.c")
        codigo.append(gen / f"{xml}-protocol.c")
    lib = sysroot / "usr/lib"
    run("clang", f"--target={TRIPLETE}", f"--sysroot={sysroot}", "-fuse-ld=lld", "-O2", "-Wall", "-nostdlib",
        f"-I{gen}", "-o", sal, lib / "Scrt1.o", lib / "crti.o", fuente, *codigo,
        "-lwayland-client", "-lc", lib / "crtn.o")
    return sal


def arch_cuadros(sysroot):
    """El programa de GL de la medida (caja-linux/invitado/cuadros_gl.c, S25): por Wayland y por KMS."""
    sal = ARCH / "cuadros_gl"
    fuente = RAIZ / "caja-linux/invitado/cuadros_gl.c"
    gen = ARCH / "gen"
    lib = sysroot / "usr/lib"
    run("clang", f"--target={TRIPLETE}", f"--sysroot={sysroot}", "-fuse-ld=lld", "-O2", "-Wall", "-nostdlib",
        f"-I{gen}", f"-I{sysroot}/usr/include/libdrm", "-o", sal, lib / "Scrt1.o", lib / "crti.o", fuente,
        gen / "xdg-shell-protocol.c", "-lEGL", "-lGLESv2", "-lgbm", "-ldrm", "-lwayland-client", "-lwayland-egl", "-lm",
        "-lc", lib / "crtn.o")
    return sal


def arch_puente():
    """El puente de Wayland (puente/, Rust) para aarch64, estático (musl)."""
    run("cargo", "build", "--release", "--quiet", "--offline", "--manifest-path", RAIZ / "puente/Cargo.toml",
        "--target", RUST_MUSL, "--bin", "puente",
        env=dict(os.environ, CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="rust-lld", CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER="rust-lld"))
    return RAIZ / f"puente/target/{RUST_MUSL}/release/puente"


def arch_aspecto():
    """S26: el agente del aspecto (caja-linux/aspecto, Rust), estático (musl): pone los colores, el modo y la letra de
    DashOS en GTK, Qt y foot. Lo lanza `dashos-como`, uno por persona (pruebas de uso, 2026-12-11)."""
    run("cargo", "build", "--release", "--quiet", "--offline", "--manifest-path", RAIZ / "caja-linux/aspecto/Cargo.toml",
        "--target", RUST_MUSL,
        env=dict(os.environ, CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="rust-lld", CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER="rust-lld"))
    return RAIZ / f"caja-linux/aspecto/target/{RUST_MUSL}/release/dashos-aspecto"


def arch_iconos(paquetes):
    """L7 (docs/CAJA_LINUX_X86_LOOP.md): el icono de cada programa instalado (su .desktop y su Icon=, el PNG de 48 o el
    más parecido del tema hicolor de los paquetes), en CACHE/iconos/<id>.png, para el disco de DashOS
    (`SYS:Icons/Linux`, DASHOS_ICONOS_LINUX en disco_archivos.py): el dock los pinta junto a sus programas fijados.
    S43 (docs/diseño/S43-menu.md): y al lado, `Programas`, la lista de los que se ven en un menú, para el de la barra."""
    destino = CACHE / "iconos"
    destino.mkdir(parents=True, exist_ok=True)
    escritorios, pngs, menu = {}, {}, {}
    for pk in paquetes:
        with tarfile.open(pk) as t:
            for m in t:
                n = m.name.lstrip("./")
                if not m.isreg():
                    continue
                if n.startswith("usr/share/applications/") and n.endswith(".desktop") and n.count("/") == 3:
                    texto = t.extractfile(m).read().decode(errors="replace")
                    icono = next((l[5:].strip() for l in texto.splitlines() if l.startswith("Icon=")), "")
                    if icono:
                        escritorios[n.rsplit("/", 1)[1][:-8]] = icono
                    linea = linea_menu(n.rsplit("/", 1)[1][:-8], texto)
                    if linea:
                        menu[n.rsplit("/", 1)[1][:-8]] = linea
                elif n.startswith("usr/share/icons/hicolor/") and n.endswith(".png") and "/apps/" in n:
                    tam = n.split("/")[4].split("x")[0]
                    if tam.isdigit():
                        pngs.setdefault(n.rsplit("/", 1)[1][:-4], []).append((int(tam), pk, m.name))
    hechos = 0
    for ident, icono in sorted(escritorios.items()):
        opciones = pngs.get(icono)
        if not opciones:
            continue
        # El de 48, o el más pequeño de los de más de 48, o el más grande.
        mayores = sorted(o for o in opciones if o[0] >= 48)
        tam, pk, nombre = mayores[0] if mayores else max(opciones)
        with tarfile.open(pk) as t:
            (destino / f"{ident}.png").write_bytes(t.extractfile(nombre).read())
        hechos += 1
    (destino / "Programas").write_text("".join(menu[k] for k in sorted(menu)))
    print(f"iconos de los programas de Linux: {hechos} en {destino}; en el menú, {len(menu)}")


def linea_menu(ident, texto):
    """S43: la línea de un .desktop en `SYS:Icons/Linux/Programas`: su nombre (sin ".desktop"), lo que se ve y su
    comentario, separados por tabuladores (en español si lo trae). Nada si no es una aplicación que se ve en un menú
    (Type=Application, sin NoDisplay ni Hidden)."""
    campos, dentro = {}, False
    for l in texto.splitlines():
        l = l.strip()
        if l.startswith("["):
            dentro = l == "[Desktop Entry]"
            continue
        if dentro and "=" in l:
            k, v = l.split("=", 1)
            campos.setdefault(k.strip(), v.strip())
    if campos.get("Type") != "Application" or campos.get("NoDisplay") == "true" or campos.get("Hidden") == "true":
        return ""
    limpio = lambda t: " ".join(t.replace("\t", " ").split())[:128]
    nombre = limpio(campos.get("Name", ""))
    comentario = limpio(campos.get("Comment") or campos.get("GenericName", ""))
    # S51: y sus categorías de freedesktop, tal cual (el menú por secciones las reparte).
    categorias = limpio(campos.get("Categories", ""))
    # Y, si los trae, su nombre y su comentario en castellano, como los manda el agente (dashos-programas).
    es = ""
    if any(k in campos for k in ("Name[es]", "Comment[es]", "GenericName[es]")):
        ne = limpio(campos.get("Name[es]") or campos.get("Name", "")).replace("\x1f", " ")
        me = limpio(campos.get("Comment[es]") or campos.get("GenericName[es]") or comentario).replace("\x1f", " ")
        es = f"\tes\x1f{ne}\x1f{me}"
    return f"{ident}\t{nombre}\t{comentario}\t{categorias}{es}\n"


FLATHUB_URL = "https://dl.flathub.org/repo/flathub.flatpakrepo"


def flathub_repo():
    """S48: el fichero de Flathub (su dirección y su clave pública), bajado una vez. Se comprueba que es eso y que su
    dirección es la de Flathub."""
    f = ARCH / "flathub.flatpakrepo"
    bajar(FLATHUB_URL, f)
    t = f.read_text()
    if not t.startswith("[Flatpak Repo]") or "\nUrl=https://dl.flathub.org/repo/" not in t or "\nGPGKey=" not in t:
        f.unlink()
        raise SystemExit(f"{FLATHUB_URL} no es el fichero de Flathub: borrado, vuelve a probar")
    return f


def preparar_arch(_args):
    """Image-arch (el kernel) y el disco de Arch Linux ARM, en ~/.cache/dashos-caja-linux, con el puente de Wayland,
    el cliente de prueba y los paquetes de `ARCH_PAQUETES` ya dentro."""
    CACHE.mkdir(parents=True, exist_ok=True)
    if X86:
        kernel_pequeno("bzImage-arch", FRAGMENTO_ARCH_X86, "linux-build-arch")
    else:
        kernel_pequeno("Image-arch", FRAGMENTO_ARCH, "linux-build-arch")
    tar = arch_bajar()
    paquetes = arch_paquetes(tar)
    sysroot = arch_sysroot(tar, paquetes)
    ventana = arch_ventana(sysroot)
    cuadros = arch_cuadros(sysroot)
    puente = arch_puente()
    aspecto = arch_aspecto()
    arch_iconos(paquetes)
    propios = [("./usr/local/bin/puente", puente), ("./usr/local/bin/ventana_wayland", ventana),
               ("./usr/local/bin/cuadros_gl", cuadros), ("./usr/local/bin/dashos-aspecto", aspecto)]
    # Las letras de DashOS (Roboto y Roboto Mono, OFL, las del kit): las del tema de GTK y de foot.
    for f in ("Roboto-Regular.ttf", "Roboto-Medium.ttf", "RobotoMono-Regular.ttf", "OFL.txt", "OFL-RobotoMono.txt"):
        propios.append((f"./usr/local/share/fonts/dashos/{f}", RAIZ / "kit" / "fuentes" / f))
    if X86 and APPS:
        propios.append(("./usr/share/dashos/flathub.flatpakrepo", flathub_repo()))
    fuentes = [tar, Path(__file__), puente, ventana, cuadros, aspecto, *paquetes]
    anadidos = []
    if PROGRAMAS:
        # Lo de fuera de Arch Linux ARM (linux-apps-grandes): los .deb oficiales y el contenedor de Debian, en un tar.
        extra = ARCH / "programas.tar"
        modulo = Path(__file__).parent / "caja_linux_programas.py"
        if not extra.exists() or extra.stat().st_mtime < modulo.stat().st_mtime or time.time() - extra.stat().st_mtime > 7 * 86400:
            for v in programas_grandes.hacer_tar(CACHE, extra):
                print("  ", v)
        anadidos.append(extra)
        fuentes += [extra, modulo]
    if DISCO_ARCH.exists() and DISCO_ARCH.stat().st_mtime > max(f.stat().st_mtime for f in fuentes):
        print("ya está", DISCO_ARCH)
    else:
        arch_disco(tar, paquetes, propios, anadidos)
    if PROGRAMAS:
        falta = programas_grandes.faltan(ARCH / "raiz.tar")
        for so, quien in sorted(falta.items()):
            print(f"falta {so} (lo pide {quien[0]}{' y otros' if len(quien) > 1 else ''})")
        print("bibliotecas de los programas de fuera:", "todas" if not falta else f"faltan {len(falta)}")


# La placa virt de QEMU, sacada de su DTB (qemu-system-aarch64 -M virt,dumpdtb=x.dtb): GICv2 en 0x08000000 (CPU en
# 0x08010000), PL011 en 0x09000000 con la SPI 1, transportes virtio-mmio en 0x0a000000 + 0x200·i con la SPI 16+i.
# Con -device virtio-*-device QEMU ocupa primero el transporte de número más alto.
QEMU_VIRT = {
    "gic": "v2:0x08000000:0x08010000",
    "uart": "0x09000000:1",
    "virtio": ["0x0a003e00:47", "0x0a003c00:46", "0x0a003a00:45"],
}


def probar(args, vhost=False):
    for f in ("Image", "initramfs.cpio.gz", "disco.img"):
        if not (CACHE / f).exists():
            raise SystemExit(f"falta {CACHE / f}: ejecuta antes 'preparar'")
    run("cargo", "build", "--release", "--quiet", "--manifest-path", RAIZ / "caja-linux/vmm/Cargo.toml",
        "--bin", "caja-vmm")
    herramienta = RAIZ / "caja-linux/vmm/target/release/caja-vmm"
    sal = CACHE / "prueba"
    if sal.exists():
        shutil.rmtree(sal)
    sal.mkdir()
    # QEMU sin -kernel deja su propio DTB en el primer MiB de la RAM: al invitado se le dan los 2 MiB siguientes en
    # adelante (el DTB nuestro dice que la RAM empieza ahí).
    base = 0x4000_0000 + (2 << 20)
    memoria = args.memoria * (1 << 20) - (2 << 20)
    cmd = [herramienta, "preparar", "--kernel", CACHE / "Image", "--initrd", CACHE / "initramfs.cpio.gz",
           "--memoria", f"{base:#x}:{memoria:#x}", "--cpus", str(args.cpus), "--gic", QEMU_VIRT["gic"],
           "--uart", QEMU_VIRT["uart"], "--bootargs", args.bootargs, "--salida", sal]
    for v in QEMU_VIRT["virtio"]:
        cmd += ["--virtio", v]
    run(*cmd)
    plan = json.loads((sal / "plan.json").read_text())
    run("dtc", "-I", "dtb", "-O", "dts", "-o", sal / "invitado.dts", sal / "invitado.dtb")
    qemu = ["qemu-system-aarch64", "-M", "virt,gic-version=2", "-cpu", "cortex-a72", "-smp", str(args.cpus),
            "-m", f"{args.memoria}M", "-display", "none", "-monitor", "none", "-no-reboot",
            # virtio-mmio moderno (versión 2), el mismo transporte que da caja-linux/vmm.
            "-global", "virtio-mmio.force-legacy=false",
            "-serial", f"file:{sal / 'pl011.log'}",
            "-device", "virtio-serial-device", "-chardev", f"file,id=hvc,path={sal / 'hvc0.log'}",
            "-device", "virtconsole,chardev=hvc",
            ]
    vhost_proc = None
    if vhost:
        # Memoria compartida para que el proceso de vhost-user vea la del invitado.
        qemu[2] = "virt,gic-version=2,memory-backend=ram"
        qemu += ["-object", f"memory-backend-memfd,id=ram,size={args.memoria}M,share=on",
                 "-chardev", f"socket,id=vu,path={sal / 'vhost.sock'}",
                 "-device", "vhost-user-blk,chardev=vu,num-queues=1",
                 "-chardev", f"socket,id=vn,path={sal / 'red.sock'}",
                 "-netdev", "vhost-user,id=n0,chardev=vn",
                 "-device", "virtio-net-device,netdev=n0,mac=52:54:00:12:34:56"]
        run("cargo", "build", "--release", "--quiet", "--manifest-path",
            RAIZ / "caja-linux/vhost-prueba/Cargo.toml")
        imagen = sal / "disco-vhost.img"
        # 8 MiB de bytes conocidos (seudoaleatorios, repetibles).
        bloque = hashlib.sha256(b"caja-linux").digest() * (8 << 20 >> 5)
        imagen.write_bytes(bloque[: 8 << 20])
        md5_original = hashlib.md5(imagen.read_bytes()).hexdigest()
        md5_primer_mib = hashlib.md5(imagen.read_bytes()[: 1 << 20]).hexdigest()
        binario = str(RAIZ / "caja-linux/vhost-prueba/target/release/vhost-blk")
        vhost_proc = [subprocess.Popen([binario, "blk", str(sal / "vhost.sock"), str(imagen)]),
                      subprocess.Popen([binario, "red", str(sal / "red.sock")])]
        for _ in range(100):
            if (sal / "vhost.sock").exists() and (sal / "red.sock").exists():
                break
            time.sleep(0.05)
    else:
        qemu += ["-drive", f"if=none,id=d0,format=raw,file={CACHE / 'disco.img'},readonly=on",
                 "-device", "virtio-blk-device,drive=d0"]
    for trozo in plan["trozos"]:
        qemu += ["-device", f"loader,file={sal / trozo['fichero']},addr={trozo['direccion']:#x},force-raw=on"]
    qemu += ["-device", f"loader,addr={plan['pc']:#x},cpu-num=0"]
    print("+", " ".join(str(c) for c in qemu), flush=True)
    try:
        subprocess.run([str(c) for c in qemu], timeout=args.tiempo, check=False)
    except subprocess.TimeoutExpired:
        print("QEMU no acabó en", args.tiempo, "s")
    for p in vhost_proc or []:
        try:
            p.wait(timeout=10)
        except subprocess.TimeoutExpired:
            p.kill()
    for nombre in ("pl011.log", "hvc0.log"):
        f = sal / nombre
        print(f"===== {nombre} =====")
        if f.exists():
            print(f.read_text(errors="replace"))
    hvc = (sal / "hvc0.log").read_text(errors="replace") if (sal / "hvc0.log").exists() else ""
    if "caja-linux: fin de la prueba" not in hvc:
        raise SystemExit("PRUEBA MAL: no llegó al final de init")
    if not vhost:
        if "DISCO-CAJA-LINUX" not in hvc:
            raise SystemExit("PRUEBA MAL: no leyó el disco")
        print("PRUEBA BIEN: Linux arrancó con el DTB y la carga de caja-linux/vmm")
        return
    datos = imagen.read_bytes()
    bien = (f"md5 vda {md5_original}" in hvc and f"md5 4M {md5_primer_mib}" in hvc
            and datos[4 << 20: 5 << 20] == datos[: 1 << 20])
    if not bien:
        raise SystemExit(f"PRUEBA MAL: se esperaba md5 {md5_original} del disco y {md5_primer_mib} de la copia")
    if "3 packets received" not in hvc:
        raise SystemExit("PRUEBA MAL: el ping por la red del crate no volvió")
    print("PRUEBA BIEN: los controladores virtio-blk y virtio-net de Linux usaron el disco y la red de caja-linux/vmm")


def probar_arch(args):
    """Image-arch con el disco de Arch en qemu-system-aarch64 -M virt, con el DTB y la carga del crate (como `probar`):
    la consola hvc0 por un socket, donde se espera el prompt de root y se teclean unas órdenes."""
    import socket
    for f in (CACHE / "Image-arch", DISCO_ARCH):
        if not f.exists():
            raise SystemExit(f"falta {f}: ejecuta antes 'preparar-arch'")
    run("cargo", "build", "--release", "--quiet", "--manifest-path", RAIZ / "caja-linux/vmm/Cargo.toml",
        "--bin", "caja-vmm")
    sal = CACHE / "prueba-arch"
    if sal.exists():
        shutil.rmtree(sal)
    sal.mkdir()
    base = 0x4000_0000 + (2 << 20)
    memoria = args.memoria * (1 << 20) - (2 << 20)
    cmd = [RAIZ / "caja-linux/vmm/target/release/caja-vmm", "preparar", "--kernel", CACHE / "Image-arch",
           "--memoria", f"{base:#x}:{memoria:#x}", "--cpus", str(args.cpus), "--gic", QEMU_VIRT["gic"],
           "--uart", QEMU_VIRT["uart"], "--rtc", "0x09010000:2", "--bootargs", args.bootargs, "--salida", sal]
    for v in QEMU_VIRT["virtio"]:
        cmd += ["--virtio", v]
    run(*cmd)
    plan = json.loads((sal / "plan.json").read_text())
    sock = sal / "hvc0.sock"
    qemu = ["qemu-system-aarch64", "-M", "virt,gic-version=2", "-cpu", "cortex-a72", "-smp", str(args.cpus),
            "-m", f"{args.memoria}M", "-display", "none", "-monitor", "none", "-no-reboot",
            "-global", "virtio-mmio.force-legacy=false", "-serial", f"file:{sal / 'pl011.log'}",
            "-device", "virtio-serial-device", "-chardev", f"socket,id=hvc,path={sock},server=on,wait=on",
            "-device", "virtconsole,chardev=hvc",
            # La partición de la caja, como disco entero (lo mismo que le da el servicio de disco de DashOS).
            "-drive", f"if=none,id=d0,format=raw,file={DISCO_ARCH},offset={INICIO_PARTICION},"
                      f"size={TAM_PARTICION_ARCH},snapshot=on",
            "-device", "virtio-blk-device,drive=d0",
            "-netdev", "user,id=n0", "-device", "virtio-net-device,netdev=n0,mac=02:da:50:00:00:01"]
    for trozo in plan["trozos"]:
        qemu += ["-device", f"loader,file={sal / trozo['fichero']},addr={trozo['direccion']:#x},force-raw=on"]
    qemu += ["-device", f"loader,addr={plan['pc']:#x},cpu-num=0"]
    print("+", " ".join(str(c) for c in qemu), flush=True)
    proc = subprocess.Popen([str(c) for c in qemu])
    for _ in range(200):
        if sock.exists():
            break
        time.sleep(0.05)
    s = socket.socket(socket.AF_UNIX)
    s.connect(str(sock))
    s.settimeout(1)
    visto = bytearray()
    log = open(sal / "hvc0.log", "wb")

    def esperar(texto, segundos):
        fin = time.time() + segundos
        while time.time() < fin:
            if texto.encode() in visto:
                return True
            try:
                d = s.recv(65536)
            except socket.timeout:
                continue
            if not d:
                break
            visto.extend(d)
            log.write(d)
            log.flush()
            sys.stdout.write(d.decode(errors="replace"))
            sys.stdout.flush()
        return texto.encode() in visto

    t0 = time.time()
    bien = esperar("]# ", args.tiempo)
    print(f"\n== prompt de root a los {time.time() - t0:.1f} s: {'sí' if bien else 'no'}", flush=True)
    if bien:
        for orden in args.ordenes or ["uname -a", "systemctl is-system-running --wait", "networkctl --no-pager",
                                    "ip -4 addr show", "date", "pacman -Sy --noconfirm", "echo FIN-ARCH"]:
            del visto[:]
            s.sendall(orden.encode() + b"\r")
            esperar("]# ", args.tiempo)
        s.sendall(b"poweroff\r")
    try:
        proc.wait(timeout=120)
    except subprocess.TimeoutExpired:
        proc.kill()
    if not bien:
        raise SystemExit("PRUEBA MAL: sin prompt de root")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="orden", required=True)
    sub.add_parser("preparar").set_defaults(f=preparar)
    sub.add_parser("preparar-arch").set_defaults(f=preparar_arch)
    pd = sub.add_parser("poner-dashos")
    pd.add_argument("nvme")
    pd.add_argument("disco", nargs="?", default=str(DISCO_ARCH))
    pd.set_defaults(f=poner_dashos)
    dx = sub.add_parser("disco-x86")
    dx.add_argument("nvme")
    dx.add_argument("salida")
    dx.add_argument("--arch")
    dx.set_defaults(f=disco_x86)
    pa = sub.add_parser("probar-arch")
    pa.add_argument("--cpus", type=int, default=1)
    pa.add_argument("--memoria", type=int, default=256, help="MiB")
    pa.add_argument("--tiempo", type=int, default=300, help="segundos de espera para cada cosa")
    pa.add_argument("--bootargs", default="root=/dev/vda rw rootwait console=hvc0 earlycon panic=-1")
    pa.add_argument("--orden", dest="ordenes", action="append", help="órdenes para la shell (si no, unas de serie)")
    pa.set_defaults(f=probar_arch)
    pr = sub.add_parser("probar")
    pr.add_argument("--cpus", type=int, default=2)
    pr.add_argument("--memoria", type=int, default=512, help="MiB")
    pr.add_argument("--tiempo", type=int, default=120, help="segundos antes de cortar QEMU")
    pr.add_argument("--bootargs", default="console=hvc0 earlycon panic=-1")
    pr.set_defaults(f=probar)
    pv = sub.add_parser("probar-vhost")
    for a in pr._actions[1:]:
        pv._add_action(a)
    pv.set_defaults(f=lambda a: probar(a, vhost=True))
    a = p.parse_args()
    a.f(a)


if __name__ == "__main__":
    main()
