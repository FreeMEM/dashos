#!/usr/bin/env bash
# DashOS de x86-64 en QEMU q35 con ventana, para usarlo a mano (no es una prueba: nada comprueba la salida). Lo lanza
# `make -C kernel x86-uso`, que antes compila la imagen de usar de x86 y su disco; como `tools/qemu_a_mano.sh` en ARM.
#
# Variables:
#   ACCEL=kvm          con KVM y la CPU del PC (lo pone el Makefile si hay /dev/kvm); vacío, TCG con -cpu max (lento).
#   PANTALLA=AxB       el modo del GOP que pide el cargador (por omisión 1920x1080; OVMF da los de la VGA de QEMU).
#   VENTANA=gtk|sdl    la ventana de QEMU (por omisión gtk); none, sin ventana (para capturas por QMP).
#   GTK_AJUSTAR=on     con GTK, la imagen se escala a la ventana (off: la ventana mide lo que la pantalla).
#   SONIDO_X86=hda     Intel HDA con hda-duplex (por omisión) o virtio (virtio-sound).
#   GPU_X86=virtio     la tarjeta gráfica: virtio (por omisión), `virtio-vga`, la virtio-gpu con la VGA de siempre
#                      delante (el GOP de OVMF va por ella; DashOS pasa a la virtio-gpu, que no se ve a medias); vga, la
#                      VGA de QEMU sola (solo el GOP, como un PC sin controlador de su tarjeta).
#   AUDIO=pipewire     el sonido del PC (por omisión pipewire; none, en silencio).
#   QMP=ruta           un socket de QMP en esa ruta (para capturas y entrada por guion, `tools/x86_uso_capturas.py`).
#   DISCO=fichero      otro disco en vez del de serie (L4: el de la caja Linux, `caja_linux_invitado.py disco-x86`).
#   CARPETA_X86=target/x86-uso-2  otra carpeta (la serie, el disco...) para tener dos sesiones a la vez.
#   MEMORIA=4G         la RAM de la máquina (de serie, 2G; la caja Linux con Firefox pide 4G o más).
#   RED_VOLCADO=f.pcap lo que pasa por la tarjeta de red, en ese fichero (para Wireshark o tcpdump -r).
#
# El ratón es una tableta USB (posición absoluta): va donde esté el del PC, sin capturarlo. El disco es una copia del de
# serie (`target/nvme-x86.img`): lo que se haga en DashOS se pierde al volver a lanzarlo. Lo que dice DashOS por el puerto
# serie queda en kernel/target/x86-uso/serie.txt (el de las 10 veces anteriores, en kernel/target/registros-x86). Usuarios: Ana ("clave de Ana") y Carla ("clave de Carla").
# Con la caja Amiga de usar (A1, docs/CAJA_LINUX_X86_LOOP.md); sin la caja Linux: aún no va en x86.
set -eu
cd "$(dirname "$0")/../kernel"
PANTALLA=${PANTALLA:-1920x1080}
NUCLEO=$(realpath target/kernel-x86-uso.elf)
# El cargador UEFI con la imagen dentro; el modo de pantalla va en él al compilar (DASHOS_PANTALLA).
(cd ../uefi && DASHOS_PANTALLA="$PANTALLA" DASHOS_NUCLEO="$NUCLEO" cargo build --release --target x86_64-unknown-uefi)
# CARPETA_X86: otra carpeta de trabajo bajo kernel/ (para un guion mientras hay otra sesión abierta a mano).
D=${CARPETA_X86:-target/x86-uso}
# El registro serie de la vez anterior se guarda en target/registros-x86 (los 10 últimos), antes de vaciar $D.
R=target/registros-x86
if [ -s "$D/serie.txt" ]; then
    mkdir -p "$R"
    mv "$D/serie.txt" "$R/serie-$(date -r "$D/serie.txt" +%Y%m%d-%H%M%S).txt"
    ls -1t "$R" | tail -n +11 | while read -r viejo; do rm -f "$R/$viejo"; done
fi
rm -rf "$D"
mkdir -p "$D/arranque/EFI/BOOT"
cp ../uefi/target/x86_64-unknown-uefi/release/dashos-uefi.efi "$D/arranque/EFI/BOOT/BOOTX64.EFI"
cp --reflink=auto "${DISCO:-target/nvme-x86.img}" "$D/disco.img"
OVMF=${OVMF:-/usr/share/edk2/x64/OVMF_CODE.4m.fd}
cp "${OVMF_VARS:-/usr/share/edk2/x64/OVMF_VARS.4m.fd}" "$D/vars.fd"
if [ "${ACCEL:-}" = kvm ]; then
    CPU="-accel kvm -cpu host"
else
    CPU="-cpu max"
fi
case "${VENTANA:-gtk}" in
    gtk) PANTALLA_QEMU="-display gtk,zoom-to-fit=${GTK_AJUSTAR:-on}" ;;
    sdl) PANTALLA_QEMU="-display sdl" ;;
    none) PANTALLA_QEMU="-display none" ;;
    *) echo "VENTANA tiene que ser gtk, sdl o none" >&2; exit 1 ;;
esac
W=${PANTALLA%x*}
H=${PANTALLA#*x}
# La VGA de virtio-vga tiene 8 MB, y OVMF solo da los modos que caben (hasta 1920x1080): para más (los 2560x1440 de
# las pruebas de uso, 2026-12-11), la VGA de siempre con 32 MB, que llega a 2560x1600 (DashOS usa la pantalla de UEFI).
if [ "${GPU_X86:-virtio}" = virtio ] && [ $((W * H * 4)) -gt $((8 * 1024 * 1024)) ]; then
    echo "qemu_x86_a_mano: ${PANTALLA} no cabe en la VGA de virtio-vga; con GPU_X86=vga" >&2
    GPU_X86=vga
fi
case "${GPU_X86:-virtio}" in
    virtio) GPU="-vga none -device virtio-vga,xres=$W,yres=$H" ;;
    vga) GPU="-vga none -device VGA,vgamem_mb=32" ;;
    *) echo "GPU_X86 tiene que ser virtio o vga" >&2; exit 1 ;;
esac
case "${SONIDO_X86:-hda}" in
    hda) SONIDO="-device intel-hda -device hda-duplex,audiodev=snd0" ;;
    virtio) SONIDO="-device virtio-sound-pci,audiodev=snd0" ;;
    *) echo "SONIDO_X86 tiene que ser hda o virtio" >&2; exit 1 ;;
esac
# shellcheck disable=SC2086 # CPU, PANTALLA_QEMU, GPU y SONIDO son varias opciones de QEMU.
# SECTORES_MALOS: sitios del disco (en bytes, separados por espacios) que dan un error cada vez que se leen o se escriben,
# como los de un disco estropeado (docs/bitacoras/reparar-disco-falla.md).
UNIDAD="file=$D/disco.img"
if [ -n "${SECTORES_MALOS:-}" ]; then
    UNIDAD="file.driver=blkdebug,file.image.driver=file,file.image.filename=$D/disco.img"
    n=0
    for sitio in $SECTORES_MALOS; do
        UNIDAD="$UNIDAD,file.inject-error.$n.event=none,file.inject-error.$n.sector=$((sitio / 512)),file.inject-error.$n.errno=5"
        n=$((n + 1))
    done
fi
exec qemu-system-x86_64 -name DashOS -M q35 $CPU -smp 4 -m "${MEMORIA:-2G}" \
    -drive if=pflash,format=raw,readonly=on,file="$OVMF" -drive if=pflash,format=raw,file="$D/vars.fd" \
    -drive file=fat:rw:"$D/arranque",format=raw,if=virtio \
    $PANTALLA_QEMU $GPU -serial file:"$D/serie.txt" ${QMP:+-qmp unix:"$QMP",server,nowait} \
    -device qemu-xhci,id=xhci -device usb-hub,bus=xhci.0,port=1 -device usb-kbd,bus=xhci.0,port=1.1 \
    -device usb-tablet,bus=xhci.0,port=2 \
    -drive "$UNIDAD,if=none,id=nv,format=raw,discard=unmap" -device nvme,serial=dashos,drive=nv \
    -audiodev "${AUDIO:-pipewire}",id=snd0 $SONIDO \
    -netdev user,id=red0 ${RED_VOLCADO:+-object filter-dump,id=volcado,netdev=red0,file="$RED_VOLCADO"} -device virtio-net-pci,netdev=red0,disable-legacy=on,mac=52:54:00:12:34:56,romfile=
