#!/bin/sh
# M6 (docs/CHIPS_LOOP.md): los chips en la caja nativa (el modo mixto), con la caja de Linux. La lanza maquina.sh, con
# la de x86-64 y con la de ARM:
#   mixto.sh [qemu-x86_64 | qemu-aarch64] .../caja-amiga
# - mixto.exe (caja/pruebas68k/mixto.c): un temporizador del CIA-B con ciab.resource y sus interrupciones mientras el
#   programa espera, una muestra con Paula (audio.device y SetIntVector de AUD0) y el pie de la ROM ($FFFFEC y
#   $F8000C). Su salida tiene que ser la del oráculo (FS-UAE con el Kickstart 40.68 del usuario, mixto.esperado), sin la
#   línea de medidas. Y la caja dice que Paula dio cuadros con sonido.
# - mixto.exe rom: escribir en la ROM es el Enforcer: cae el programa (no la caja).
# - Si hay servidor de sonido (PipeWire o PulseAudio): la muestra de Paula llega a la salida de sonido (una salida nula
#   de prueba, que se graba y se quita al acabar; como tono.exe en prueba.sh). Sin él, se salta.
# Escribe "BIEN", "MAL" o "SALTA" por cada una y acaba con el número de fallos.
AQUI=$(cd "$(dirname "$0")" && pwd)
fallos=0
bien() { echo "  BIEN $1"; }
mal() { echo "  MAL  $1"; printf '%s\n' "$2" | tail -40 | sed 's/^/      /'; fallos=$((fallos + 1)); }
t=$(mktemp -d) || exit 1
P="$AQUI/../pruebas68k/mixto.exe"
n="mixto.exe ($(basename "$(dirname "$(eval echo \$$#)")"))"

s=$(cd "$t" && CAJA_AMIGA_SYS="$t/sys" timeout 60 "$@" -v "$P" 2>&1); r=$?
p=$(printf '%s\n' "$s" | grep '^mixto: ' | grep -v '^mixto: medidas')
if [ $r = 0 ] && [ "$p" = "$(cat "$AQUI/mixto.esperado")" ]; then
    bien "$n: CIA-B, Paula y el pie de la ROM, como el oráculo ($(printf '%s\n' "$s" | grep '^mixto: medidas' | sed 's/^mixto: medidas: //'))"
else
    mal "$n: no es como el oráculo (código $r)" "$(printf '%s\n' "$p" | diff "$AQUI/mixto.esperado" -; printf '%s\n' "$s" | grep 'chips\|cae')"
fi
c=$(printf '%s\n' "$s" | grep 'chips (modo mixto)' | sed 's/.*, \([0-9]*\) cuadros de Paula con sonido.*/\1/')
if [ -n "$c" ] && [ "$c" -gt 10000 ]; then bien "$n: Paula da $c cuadros con sonido hacia la mezcla"
else mal "$n: Paula no da sonido hacia la mezcla (${c:-nada})" "$(printf '%s\n' "$s" | grep 'chips\|sonido')"; fi

s=$(cd "$t" && CAJA_AMIGA_SYS="$t/sys" timeout 60 "$@" -v "$P" rom 2>&1); r=$?
if [ $r = 3 ] && printf '%s\n' "$s" | grep -q 'escribe en \$f80000' && ! printf '%s\n' "$s" | grep -q 'sigue tras'; then
    bien "$n rom: escribir en la ROM es el Enforcer (cae el programa)"
else mal "$n rom: escribir en la ROM no lo para (código $r)" "$s"; fi

if command -v pactl >/dev/null && command -v parecord >/dev/null && pactl info >/dev/null 2>&1; then
    nula=caja_mixto_$$
    m=$(pactl load-module module-null-sink sink_name=$nula 2>/dev/null)
    timeout 8 parecord --raw --device=$nula.monitor --format=s16le --rate=48000 --channels=2 "$t/paula.raw" & rec=$!
    sleep 0.5
    s=$(cd "$t" && CAJA_AMIGA_SONIDO=$nula CAJA_AMIGA_SYS="$t/sys" timeout 60 "$@" "$P" paula 2>&1); r=$?
    wait $rec 2>/dev/null
    [ -n "$m" ] && pactl unload-module "$m"
    # La onda cuadrada de la muestra (unos 100 Hz, el canal 0 a la izquierda, volumen 64), en trozos de 10 ms: cuántos
    # suenan a la izquierda (más de la mitad de sus cuadros pasan de 2000), cuántos callan en medio (huecos: la salida se
    # quedó sin nada) y cuántos cuadros suenan a la derecha (que tiene que callar).
    v=$(python3 -I -c '
import sys, array
b = open(sys.argv[1], "rb").read()
a = array.array("h"); a.frombytes(b[: len(b) // 4 * 4])
if sys.byteorder != "little": a.byteswap()
izq = a[0::2]
t = [sum(1 for x in izq[i:i + 480] if abs(x) > 2000) > 240 for i in range(0, len(izq) - 479, 480)]
s = [i for i, x in enumerate(t) if x]
print(len(s), (s[-1] - s[0] + 1 - len(s)) if s else 0, sum(1 for x in a[1::2] if abs(x) > 2000))
' "$t/paula.raw" 2>/dev/null)
    set -- $v
    if [ $r = 0 ] && [ -n "$3" ] && [ "$1" -ge 35 ] && [ "$2" = 0 ] && [ "$3" -lt 100 ]; then
        bien "$n: la muestra de Paula suena por el servidor de sonido ($1 trozos de 10 ms seguidos, sin huecos)"
    else mal "$n: la muestra de Paula no suena bien por el servidor de sonido (código $r; ${1:-?} trozos, ${2:-?} huecos, ${3:-?} cuadros a la derecha)" "$s"; fi
    rm -f "$t/paula.raw"
else
    echo "  SALTA $n: no hay servidor de sonido"
fi
rm -rf -- "$t/sys"
rmdir "$t"
exit $fallos
