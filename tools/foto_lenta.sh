#!/usr/bin/env bash
# DashOS: la foto del disco (A15 del comprobador) con un NVMe lento, en QEMU q35 con KVM.
#
#   tools/foto_lenta.sh <dashos-uefi.efi> <disco NVMe> <disco SATA 0> <disco SATA 1> [vueltas] [lecturas por segundo]
#
# Arranca la imagen de pruebas con las lecturas del NVMe frenadas (`throttling.iops-read`) hasta que el comprobador dice
# cómo está el disco, unos 15 s, y vuelta a empezar con el disco nuevo. Con el disco rápido, lo que se guarda y lo que se
# lee por adelantado casi nunca coinciden; frenado, en casi todas las vueltas. Así salió que un guardado se escribía con
# datos de otro fichero (docs/bitacoras/guardado-pisado.md): sin aquel arreglo fallan más o menos la mitad de las vueltas.
#
# Una vuelta en la que el firmware de QEMU se queda parado antes de cargar DashOS no cuenta y se repite (hasta 10). Si el
# disco sale mal, deja la salida y el disco en target/foto-lenta-mal/ y termina con error.
set -u
EFI=$1 NVME=$2 SATA0=$3 SATA1=$4 VUELTAS=${5:-8} LECTURAS=${6:-1500}
MAL=$PWD/target/foto-lenta-mal
D=$(mktemp -d)
Q=
trap '[ -n "$Q" ] && kill "$Q" 2>/dev/null; rm -rf "$D"' EXIT
mkdir -p "$D/esp/EFI/BOOT"
cp "$EFI" "$D/esp/EFI/BOOT/BOOTX64.EFI"
v=1 paradas=0
while [ "$v" -le "$VUELTAS" ]; do
    cp "$NVME" "$D/nvme.img"; cp "$SATA0" "$D/sata0.img"; cp "$SATA1" "$D/sata1.img"
    cp "${OVMF_VARS:-/usr/share/edk2/x64/OVMF_VARS.4m.fd}" "$D/vars.fd"
    : > "$D/serie.txt"
    timeout 90 qemu-system-x86_64 -M q35 -accel "${ACCEL_X86:-kvm}" -cpu "${CPU_X86:-host}" -smp 4 -m 2G \
        -drive if=pflash,format=raw,readonly=on,file="${OVMF:-/usr/share/edk2/x64/OVMF_CODE.4m.fd}" \
        -drive if=pflash,format=raw,file="$D/vars.fd" -drive file=fat:rw:"$D/esp",format=raw,if=virtio \
        -display none -serial file:"$D/serie.txt" -net none \
        -device qemu-xhci,id=xhci -device usb-kbd,bus=xhci.0 -device usb-mouse,bus=xhci.0 \
        -drive file="$D/nvme.img",if=none,id=nv,format=raw,discard=unmap,throttling.iops-read="$LECTURAS" \
        -device nvme,serial=dashos,drive=nv \
        -drive file="$D/sata0.img",if=none,id=s0,format=raw -device ide-hd,drive=s0,bus=ide.0 \
        -drive file="$D/sata1.img",if=none,id=s1,format=raw -device ide-hd,drive=s1,bus=ide.1 >/dev/null 2>&1 &
    Q=$!
    desde=$SECONDS parada=
    while kill -0 "$Q" 2>/dev/null; do
        grep -aq "comprobador\] A15 la foto: \|comprobador\] A15 interrumpido" "$D/serie.txt" && break
        # Con el firmware en marcha, la serie solo lleva sus órdenes de pantalla (menos de 200 bytes).
        [ $((SECONDS - desde)) -ge 10 ] && [ "$(stat -c %s "$D/serie.txt")" -lt 200 ] && { parada=1; break; }
        sleep 0.3
    done
    kill "$Q" 2>/dev/null
    wait "$Q" 2>/dev/null
    Q=
    if [ -n "$parada" ]; then
        paradas=$((paradas + 1))
        [ "$paradas" -gt 10 ] && { echo "MAL: el firmware de QEMU se queda parado"; exit 1; }
        continue
    fi
    if ! grep -aq "comprobador\] A15 la foto: bien" "$D/serie.txt"; then
        mkdir -p "$MAL"
        cp "$D/serie.txt" "$D/nvme.img" "$MAL/"
        echo "MAL: la foto del disco, en la vuelta $v de $VUELTAS (salida y disco en $MAL)"
        grep -a "comprobador\]" "$D/serie.txt" | tail -6
        exit 1
    fi
    v=$((v + 1))
done
echo "BIEN: la foto del disco con $LECTURAS lecturas por segundo, $VUELTAS vueltas"
