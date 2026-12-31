#!/usr/bin/env bash
# DashOS: lo que se guarda y las órdenes que vencen su plazo, con los discos lentos, en QEMU q35 con KVM.
#
#   tools/foto_lenta.sh <dashos-uefi.efi> <disco NVMe> <SATA 0> <SATA 1> <ver> [vueltas] [lecturas por segundo]
#
# Arranca la imagen de pruebas con las lecturas del NVMe frenadas (`throttling.iops-read`) hasta que el comprobador dice
# cómo está el disco (A15) y `ficheros` acaba de guardar mientras lee por adelantado (A14), unos 20 s. Entonces apaga,
# relee del disco, desde Linux, lo que `ficheros` guardó (`disco_archivos.py --comprobar-adelanto`) y vuelve a empezar
# con el disco nuevo. Con el disco rápido, lo que se guarda y lo que se lee por adelantado casi nunca coinciden;
# frenado, en casi todas las vueltas. Así salió que un guardado se escribía con datos de otro fichero: cuántas vueltas
# fallan sin aquel arreglo está en docs/bitacoras/guardado-pisado.md.
#
# Las lecturas de los dos SATA van a 40 por segundo. Con los tres frenados, una orden que vence su plazo acaba siempre
# después de que el cliente tenga su error: `disco` y `disco-sata` miran que ya no toque la ventana, y `disco-tarde`, que
# la caja Linux no se líe con una respuesta tardía (docs/bitacoras/disco-tardio.md).
#
# Una vuelta en la que el firmware de QEMU se queda parado antes de cargar DashOS no cuenta y se repite (hasta 10). Si el
# disco sale mal, deja la salida y el disco en target/foto-lenta-mal/ y termina con error.
set -u
EFI=$1 NVME=$2 SATA0=$3 SATA1=$4 VER=$5 VUELTAS=${6:-8} LECTURAS=${7:-1500}
AQUI=$(dirname "$0")
MAL=$PWD/target/foto-lenta-mal
for f in "$EFI" "$NVME" "$SATA0" "$SATA1" "$VER"; do
    [ -s "$f" ] || { echo "falta $f: no se ha probado nada"; exit 2; }
done
# Lo que tiene que salir de las órdenes vencidas; la última línea de cada programa va aquí.
VENCIDAS=(
    "disco\] tras vencer el plazo, la ventana no se toca: "
    "disco\] tras vencer el plazo en el anillo, la ventana no se toca: "
    "disco-sata\] disco 0: tras vencer el plazo, la ventana no se toca: "
    "disco-sata\] disco 1: tras vencer el plazo, la ventana no se toca: "
    "disco-tarde\] leer: "
    "disco-tarde\] vence: .*lo escrito después"
    "disco-tarde\] vence: .*mientras no contesta"
)
dichas() { for l in "${VENCIDAS[@]}"; do grep -aq "$l" "$D/serie.txt" || return 1; done; }
D=$(mktemp -d)
Q=
trap '[ -n "$Q" ] && kill "$Q" 2>/dev/null; rm -rf "$D"' EXIT
mkdir -p "$D/esp/EFI/BOOT"
cp "$EFI" "$D/esp/EFI/BOOT/BOOTX64.EFI"
v=1 paradas=0
while [ "$v" -le "$VUELTAS" ]; do
    { cp "$NVME" "$D/nvme.img" && cp "$SATA0" "$D/sata0.img" && cp "$SATA1" "$D/sata1.img"; } || exit 2
    cp "${OVMF_VARS:-/usr/share/edk2/x64/OVMF_VARS.4m.fd}" "$D/vars.fd"
    : > "$D/serie.txt"
    timeout 90 qemu-system-x86_64 -M q35 -accel "${ACCEL_X86:-kvm}" -cpu "${CPU_X86:-host}" -smp 4 -m 2G \
        -drive if=pflash,format=raw,readonly=on,file="${OVMF:-/usr/share/edk2/x64/OVMF_CODE.4m.fd}" \
        -drive if=pflash,format=raw,file="$D/vars.fd" -drive file=fat:rw:"$D/esp",format=raw,if=virtio \
        -display none -serial file:"$D/serie.txt" -net none -monitor unix:"$D/despertar",server,nowait \
        -device qemu-xhci,id=xhci -device usb-kbd,bus=xhci.0 -device usb-mouse,bus=xhci.0 \
        -drive file="$D/nvme.img",if=none,id=nv,format=raw,discard=unmap,throttling.iops-read="$LECTURAS" \
        -device nvme,serial=dashos,drive=nv \
        -drive file="$D/sata0.img",if=none,id=s0,format=raw,throttling.iops-read=40 -device ide-hd,drive=s0,bus=ide.0 \
        -drive file="$D/sata1.img",if=none,id=s1,format=raw,throttling.iops-read=40 -device ide-hd,drive=s1,bus=ide.1 \
        >/dev/null 2>&1 &
    Q=$!
    python3 -I "$AQUI/despertar_qemu.py" "$D/despertar" &
    desde=$SECONDS parada=
    while kill -0 "$Q" 2>/dev/null; do
        # Las líneas, en el orden que salgan.
        dichas && grep -aq "ficheros\] A14 lectura anticipada: " "$D/serie.txt" &&
            grep -aq "comprobador\] A15 la foto: \|comprobador\] A15 interrumpido" "$D/serie.txt" && break
        # Con el firmware en marcha, la serie solo lleva sus órdenes de pantalla (menos de 200 bytes).
        [ $((SECONDS - desde)) -ge 10 ] && [ "$(stat -c %s "$D/serie.txt")" -lt 200 ] && { parada=1; break; }
        sleep 0.3
    done
    kill "$Q" 2>/dev/null
    wait "$Q" 2>/dev/null
    rm -f "$D/despertar"
    Q=
    if [ -n "$parada" ]; then
        paradas=$((paradas + 1))
        [ "$paradas" -gt 10 ] && { echo "MAL: el firmware de QEMU se queda parado"; exit 1; }
        continue
    fi
    BIEN=1
    grep -aq "comprobador\] A15 la foto: bien" "$D/serie.txt" || BIEN=0
    grep -aq "ficheros\] A14 lectura anticipada: bien" "$D/serie.txt" || BIEN=0
    python3 "$AQUI/disco_archivos.py" --comprobar-adelanto "$D/nvme.img" "$VER" || BIEN=0
    for l in "${VENCIDAS[@]}"; do
        # Sin su línea, o con algo MAL en ella.
        [ "$(grep -a "$l" "$D/serie.txt" | grep -avc MAL)" = 1 ] || { BIEN=0; echo "falta o está MAL: $l"; }
    done
    # Con `ANULAR` (kernel/Makefile), el NVMe anula las vencidas con la orden aún viva: cómo acabó cada una.
    grep -aq "disco perdido" "$D/serie.txt" && { BIEN=0; echo "el NVMe se ha dado por perdido"; }
    # ANULAR=perder: tras cada vez que se da por perdido, tiene que volver.
    [ "${DASHOS_ANULAR:-}" = perder ] && { n=$(grep -ac "nvme\] el controlador ha vuelto" "$D/serie.txt"); echo "vuelta $v: el controlador vuelve $n veces"; [ "$n" -gt 0 ] || BIEN=0; }
    echo "vuelta $v: $(grep -a "nvme\] una orden venció" "$D/serie.txt" | sed 's/.*su plazo:* *//' | sort | uniq -c | tr -s ' ' | paste -sd ';')"
    # Si no venció ninguna, no se ha probado nada.
    grep -aq "vencidas 0;\|vencidas 0 y\|vencidas [0-9]* y 0;" "$D/serie.txt" && { BIEN=0; echo "no ha vencido ninguna orden"; }
    if [ "$BIEN" = 0 ]; then
        mkdir -p "$MAL"
        cp "$D/serie.txt" "$D/nvme.img" "$MAL/"
        echo "MAL: lo guardado en el disco, en la vuelta $v de $VUELTAS (salida y disco en $MAL)"
        grep -a "comprobador\]\|ficheros\] A14 lectura\|vencidas\|disco-tarde\]" "$D/serie.txt" | tail -15
        exit 1
    fi
    v=$((v + 1))
done
echo "BIEN: lo guardado en el disco y las órdenes vencidas con $LECTURAS lecturas por segundo, $VUELTAS vueltas"
