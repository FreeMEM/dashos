#!/usr/bin/env bash
# DashOS en QEMU con ventana, para usarlo a mano (no es una prueba: nada comprueba la salida).
#
#   tools/qemu_a_mano.sh [ANCHOxALTO]        (por defecto 1920x1080)
#
# Compila la imagen de `virt` y el cargador UEFI de este árbol, copia el disco de prueba (el original no se toca) y
# abre QEMU en una ventana. El ratón es una tableta USB (posición absoluta): va donde esté el del PC, sin capturarlo.
# Cerrar la ventana lo acaba.
# Lo que dice DashOS por el puerto serie queda en target/a-mano/serie.txt.
#
# La imagen es la de usar: sin los programas de prueba, con la pantalla de entrada (PRUEBAS=1 para la de las pruebas).
# Usuarios: Ana ("clave de Ana") y Carla ("clave de Carla"). La caja Amiga es la de usar (A3, docs/CAJA_LINUX_X86_LOOP.md):
# sus programas se abren desde el explorador y el dock. VENTANA=none, sin ventana; QMP=ruta, un socket de QMP (para el
# guion de tools/guion_caja_x86.py con ARQ=arm). AUDIO=none, sin sonido en el PC.
set -eu
cd "$(dirname "$0")/../kernel"
PANTALLA=${1:-1920x1080}
# PRUEBAS=1: la imagen de las pruebas automáticas (con sus programas de prueba); si no, la de usar (`make virt-uso`).
if [ -n "${PRUEBAS:-}" ]; then
    make virt target/nvme.img
    NUCLEO=$(realpath target/kernel8-virt.img)
else
    [ -n "${SIN_COMPILAR:-}" ] || make virt-uso target/nvme.img
    NUCLEO=$(realpath target/kernel8-virt-uso.img)
fi
[ -n "${SIN_COMPILAR:-}" ] || (cd ../uefi && DASHOS_PANTALLA="$PANTALLA" DASHOS_NUCLEO="$NUCLEO" cargo build --release)
D=target/a-mano
rm -rf "$D"
mkdir -p "$D/arranque/EFI/BOOT"
cp ../uefi/target/aarch64-unknown-uefi/release/dashos-uefi.efi "$D/arranque/EFI/BOOT/BOOTAA64.EFI"
cp --reflink=auto target/nvme.img "$D/disco.img"
exec qemu-system-aarch64 -name DashOS -M virt,gic-version=2,acpi=off,highmem=off -cpu cortex-a72 -smp 4 -m 2G \
    -bios /usr/share/edk2/aarch64/QEMU_EFI.fd -drive file=fat:rw:"$D/arranque",format=raw,if=virtio \
    $([ "${VENTANA:-gtk}" = none ] && echo "-display none" || echo "-display gtk,zoom-to-fit=on") -serial file:"$D/serie.txt" -device ramfb \
    ${QMP:+-qmp unix:"$QMP",server,nowait} \
    -device qemu-xhci,id=xhci -device usb-hub,bus=xhci.0,port=1 -device usb-kbd,bus=xhci.0,port=1.1 \
    -device usb-tablet,bus=xhci.0,port=2 \
    -drive file="$D/disco.img",if=none,id=nv,format=raw,discard=unmap -device nvme,serial=dashos,drive=nv \
    -audiodev "${AUDIO:-pipewire}",id=snd0 -device virtio-sound-pci,audiodev=snd0 \
    -netdev user,id=red0 -device virtio-net-pci,netdev=red0,disable-legacy=on,mac=52:54:00:12:34:56,romfile=
