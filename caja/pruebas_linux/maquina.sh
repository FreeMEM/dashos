#!/bin/sh
# M1 (docs/CHIPS_LOOP.md): la máquina entera (caja-amiga --maquina), en la caja de x86-64. La lanza prueba.sh:
#   maquina.sh [qemu-x86_64] .../build-linux-x86/caja-amiga
# Dos partes, con la traza (CAJA_AMIGA_TRAZA=maquina):
# - La ROM de prueba propia (maquina.s, en maquina.bin, rellena hasta 256 KB), con el JIT y con el intérprete: tiene
#   que acabar en COLOR00 $0F0, con un RESET, las interrupciones de nivel 3 y 2, y 50 cuadros (de COLOR00 $003 a $004)
#   en un segundo de hora del Amiga.
# - El Kickstart 3.1 de A500 del usuario (nunca en git), si está: $CAJA_KICKSTART_A500 (la ROM, 512 KB) o el zip de
#   siempre en ~/Descargas/Telegram Desktop/. 20 s de hora del Amiga sin que caiga la CPU, y la espera del disco: DF0
#   sondeada (pasos del cabezal) desde los 5 s. Sin él, esta parte se salta.
# Escribe "BIEN", "MAL" o "SALTA" por cada una y acaba con el número de fallos.
AQUI=$(cd "$(dirname "$0")" && pwd)
fallos=0

bien() { echo "  BIEN $1"; }
mal() { echo "  MAL  $1"; printf '%s\n' "$2" | tail -40 | sed 's/^/      /'; fallos=$((fallos + 1)); }

# La hora (en segundos) de la primera línea de la traza que lleva el texto $2.
hora_de() { printf '%s\n' "$1" | grep -F -- "$2" | head -1 | sed 's/.*\[ *\([0-9.]*\) s,.*/\1/'; }

echo "$* --maquina"
t=$(mktemp -d) || exit 1

cp "$AQUI/maquina.bin" "$t/prueba.rom" && truncate -s 262144 "$t/prueba.rom"
for motor in "" --interprete; do
    n="ROM de prueba${motor:+ ($motor)}"
    s=$(CAJA_AMIGA_TRAZA=maquina "$@" --maquina "$t/prueba.rom" --segundos 3 $motor 2>&1); r=$?
    if [ $r != 0 ] || ! printf '%s\n' "$s" | grep -q 'COLOR00 \$0f0'; then mal "$n: no acaba en COLOR00 \$0F0 (código $r)" "$s"; continue; fi
    bien "$n: ROM de 256 KB repetida, OVL, chip RAM repetida, lo que no hay"
    if printf '%s\n' "$s" | grep -q '] PC \$[0-9a-f]* RESET$' && printf '%s\n' "$s" | grep -q 'OVL a 1'; then
        bien "$n: RESET vuelve a poner OVL"
    else mal "$n: RESET" "$s"; fi
    if printf '%s\n' "$s" | grep -q 'interrupción de nivel 3' && printf '%s\n' "$s" | grep -q 'interrupción de nivel 2'; then
        bien "$n: el IPL de los chips llega al 68000 (niveles 3 y 2, autovectores)"
    else mal "$n: interrupciones" "$s"; fi
    a=$(hora_de "$s" 'COLOR00 $003'); b=$(hora_de "$s" 'COLOR00 $004')
    if awk -v a="$a" -v b="$b" 'BEGIN { d = b - a; exit !(d > 0.98 && d < 1.03) }'; then
        bien "$n: 50 VERTB esperando en STOP en un segundo del Amiga ($a s a $b s)"
    else mal "$n: 50 VERTB en STOP: de $a s a $b s" "$s"; fi
done

kick="$CAJA_KICKSTART_A500"
zip="$HOME/Descargas/Telegram Desktop/Kickstart_v3_1_r40_63_1993CommodoreA500_A600_A2000!.zip"
if [ -z "$kick" ] && [ -f "$zip" ] && command -v unzip > /dev/null; then
    unzip -p "$zip" '*.rom' > "$t/kick.rom" 2> /dev/null && kick="$t/kick.rom"
fi
if [ -n "$kick" ] && [ -f "$kick" ]; then
    s=$(CAJA_AMIGA_TRAZA=maquina "$@" --maquina "$kick" --segundos 20 2>&1); r=$?
    if [ $r = 0 ] && printf '%s\n' "$s" | grep -q '^maquina: 20\.0[0-9]* s de hora del Amiga'; then
        bien "Kickstart 3.1 de A500: 20 s de hora del Amiga sin caer"
    else mal "Kickstart 3.1 de A500: no llega a 20 s (código $r)" "$s"; fi
    p=$(printf '%s\n' "$s" | grep 'DF0: paso' | sed 's/.*\[ *\([0-9]*\)\..*/\1/' | awk '$1 >= 5' | wc -l)
    if [ "$p" -ge 4 ]; then bien "Kickstart 3.1 de A500: espera el disco (DF0 sondeada $p veces desde los 5 s)"
    else mal "Kickstart 3.1 de A500: no llega a la espera del disco ($p pasos de DF0 desde los 5 s)" "$s"; fi
else
    echo "  SALTA Kickstart 3.1 de A500: no está (CAJA_KICKSTART_A500 o $zip)"
fi
rm -f "$t/prueba.rom" "$t/kick.rom"
rmdir "$t"
exit $fallos
