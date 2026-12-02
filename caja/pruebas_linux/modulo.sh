#!/bin/sh
# M6b (docs/CHIPS_LOOP.md): un reproductor de módulos de verdad toca el módulo de prueba (modulo.py) por Paula, con los
# chips del modo mixto, en la caja de Linux. La lanza maquina.sh, con la de x86-64 y con la de ARM:
#   modulo.sh [qemu-x86_64 | qemu-aarch64] .../caja-amiga
# El reproductor es HippoPlayer 2.67 (Aminet), del AmigaOS del usuario: $CAJA_AMIGAOS o ~/.cache/dash-emu/sys32mui-apps
# (como en las escenas; nada de eso va en git), con Apps/hippoplayerupdate/HiP. Sin él, se salta. Se lanza con el
# lanzador de las escenas (pruebas68k/lanzador.exe, un guion propio: el módulo va de argumento) y el compositor de
# mentira (abre su ventana; no toca el escritorio). ProTracker 4.1 no vale para esto: no carga módulos sin el ratón.
# - HippoPlayer no cae, toca unos 10 s y Paula da sonido a la mezcla todo ese tiempo (más de 400.000 cuadros a 48 kHz).
# - Si hay servidor de sonido (PipeWire o PulseAudio): se graba una salida nula de prueba (como mixto.sh) y
#   medir_modulo.py tiene que oír los cinco tonos del módulo en su orden, dos vueltas por lo menos, sin huecos, y cada
#   vuelta en lo que dura con el tempo de la canción (2,88 s, a menos de un 2 %). Sin él, se salta.
# Escribe "BIEN", "MAL" o "SALTA" por cada una y acaba con el número de fallos.
AQUI=$(cd "$(dirname "$0")" && pwd)
fallos=0
bien() { echo "  BIEN $1"; }
mal() { echo "  MAL  $1"; printf '%s\n' "$2" | tail -40 | sed 's/^/      /'; fallos=$((fallos + 1)); }
n="HippoPlayer y el módulo de prueba ($(basename "$(dirname "$(eval echo \$$#)")"))"
AMIGAOS=${CAJA_AMIGAOS:-$HOME/.cache/dash-emu/sys32mui-apps}
if [ ! -f "$AMIGAOS/Apps/hippoplayerupdate/HiP" ]; then
    echo "  SALTA $n: no está el AmigaOS del usuario con HippoPlayer (CAJA_AMIGAOS)"
    exit 0
fi
AMIGAOS=$(cd "$AMIGAOS" && pwd)
# El servidor de sonido, antes de cambiar XDG_RUNTIME_DIR (el compositor de mentira escucha en el cajón de la prueba).
PULSO=${PULSE_SERVER:-unix:${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/pulse/native}
hay_sonido() { command -v pactl >/dev/null && command -v parecord >/dev/null && pactl info >/dev/null 2>&1; }

t=$(mktemp -d) || exit 1
cp "$AQUI/../pruebas68k/lanzador.exe" "$t/hip"
mkdir "$t/lanzador"
python3 -I "$AQUI/modulo.py" "$t/mod.m6b"
cat > "$t/lanzador/hip.txt" <<EOF
cajon AmigaOS:Apps/hippoplayerupdate
lanza AmigaOS:Apps/hippoplayerupdate/HiP Linux:${t#/}/mod.m6b
espera 100
EOF

# toca SALIDA CAJA...: HippoPlayer, con el compositor de mentira y la salida de sonido SALIDA (vacía: la de siempre);
# deja lo que dice la caja en $s y su código en $r.
toca() {
    salida=$1
    shift
    (cd "$t" && python3 -I "$AQUI/compositor_falso.py" "$t/wl.sock" "$t/ventana.png" > "$t/compositor.txt" 2>&1) &
    cp_pid=$!
    sleep 0.5
    s=$(cd "$t" && CAJA_AMIGAOS="$AMIGAOS" CAJA_AMIGA_SONIDO=$salida PULSE_SERVER=$PULSO XDG_RUNTIME_DIR="$t" \
        WAYLAND_DISPLAY="$t/wl.sock" CAJA_AMIGA_SYS="$t/sys" timeout 60 "$@" -v "$t/hip" < /dev/null 2>&1); r=$?
    sleep 0.5
    kill $cp_pid 2>/dev/null
    wait $cp_pid 2>/dev/null
}

CAJA="$*"
if hay_sonido; then
    nula=caja_modulo_$$
    m=$(pactl load-module module-null-sink sink_name=$nula 2>/dev/null)
    parecord --raw --device=$nula.monitor --format=s16le --rate=48000 --channels=2 "$t/modulo.raw" & rec=$!
    sleep 0.5
    set -- "$nula" $CAJA
    toca "$@"
    kill $rec 2>/dev/null
    wait $rec 2>/dev/null
    [ -n "$m" ] && pactl unload-module "$m"
else
    set -- "" $CAJA
    toca "$@"
fi

c=$(printf '%s\n' "$s" | grep 'chips (modo mixto)' | sed 's/.*, \([0-9]*\) cuadros de Paula con sonido.*/\1/')
if [ $r = 0 ] && ! printf '%s\n' "$s" | grep -q 'cae' && [ -n "$c" ] && [ "$c" -gt 400000 ]; then
    bien "$n: toca por Paula sin caer ($c cuadros con sonido hacia la mezcla)"
else
    mal "$n: no toca (código $r, ${c:-ningún} cuadro de Paula con sonido)" "$(printf '%s\n' "$s" | grep 'chips\|cae\|falta\|lanza')"
fi
if [ -f "$t/modulo.raw" ]; then
    v=$(python3 -I "$AQUI/medir_modulo.py" "$t/modulo.raw" 2)
    if [ $? = 0 ]; then bien "$n: suena por el servidor de sonido (${v#modulo: })"
    else mal "$n: no suena bien por el servidor de sonido" "$v"; fi
    rm -f "$t/modulo.raw"
else
    echo "  SALTA $n: no hay servidor de sonido"
fi
case "$t" in /tmp/tmp.*) rm -r -- "$t" ;; esac
exit $fallos
