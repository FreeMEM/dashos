#!/bin/sh
# M6c (docs/CHIPS_LOOP.md): ProTracker 4.1 carga y toca el módulo de prueba (modulo.py) con los clics del compositor de
# mentira, por Paula y los chips del modo mixto, en la caja de Linux. La lanza maquina.sh, con la de x86-64 y con la de
# ARM:
#   protracker.sh [qemu-x86_64 | qemu-aarch64] .../caja-amiga
# ProTracker 4.1 (Aminet) es del AmigaOS del usuario: $CAJA_AMIGAOS o ~/.cache/dash-emu/sys32mui-apps (como en las
# escenas; nada de eso va en git), con Apps/ProTracker41/ProTracker41. Sin él, se salta.
# El guion de la escena es propio (no el de tools/amiga_apps/pt.txt): ST-00: (la ruta de módulos de ProTracker,
# ST-00:MODULES) se asigna al cajón de la prueba, que lleva MODULES/MOD.M6C (en mayúsculas: ProTracker abre el
# fichero con el nombre que enseña, en mayúsculas, y Linux: distingue). Los clics, en la pantalla de ProTracker
# (640x480): ProTracker suma lo que se mueve el ratón (su manejador de input.device) y cuenta la vertical al doble, así
# que el botón de la línea L de la imagen está en la Y 2 * (L - 112). Antes, el ratón a la esquina de abajo y al
# (0, 0), para que su puntero empiece en el (0, 0): DISK OP. (270, 144), READ DIR (230, 10), dos clics en el fichero
# (400, 12), MAIN MENU (50, 10) y PLAY (150, 98).
# - ProTracker no cae y Paula da sonido a la mezcla (más de 200.000 cuadros a 48 kHz).
# - Si hay servidor de sonido (PipeWire o PulseAudio): se graba una salida nula de prueba (como modulo.sh) y
#   medir_modulo.py tiene que oír los cinco tonos del módulo en su orden, dos vueltas por lo menos, sin huecos, y cada
#   vuelta en lo que dura con el tempo de la canción (2,88 s, a menos de un 2 %). Sin él, se salta.
# Con PROTRACKER_FOTOS=<cajón>, deja ahí dos fotos de la pantalla tocando (pt-1.png a los 4 s de PLAY, pt-2.png a los
# 8 s). Escribe "BIEN", "MAL" o "SALTA" por cada una y acaba con el número de fallos.
AQUI=$(cd "$(dirname "$0")" && pwd)
fallos=0
bien() { echo "  BIEN $1"; }
mal() { echo "  MAL  $1"; printf '%s\n' "$2" | tail -40 | sed 's/^/      /'; fallos=$((fallos + 1)); }
n="ProTracker 4.1 y el módulo de prueba, con clics ($(basename "$(dirname "$(eval echo \$$#)")"))"
AMIGAOS=${CAJA_AMIGAOS:-$HOME/.cache/dash-emu/sys32mui-apps}
if [ ! -f "$AMIGAOS/Apps/ProTracker41/ProTracker41" ]; then
    echo "  SALTA $n: no está el AmigaOS del usuario con ProTracker 4.1 (CAJA_AMIGAOS)"
    exit 0
fi
AMIGAOS=$(cd "$AMIGAOS" && pwd)
PULSO=${PULSE_SERVER:-unix:${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/pulse/native}
hay_sonido() { command -v pactl >/dev/null && command -v parecord >/dev/null && pactl info >/dev/null 2>&1; }

t=$(mktemp -d) || exit 1
cp "$AQUI/../pruebas68k/lanzador.exe" "$t/pt"
mkdir "$t/lanzador" "$t/MODULES" "$t/fotos"
python3 -I "$AQUI/modulo.py" "$t/MODULES/MOD.M6C"
cat > "$t/lanzador/pt.txt" <<EOF
asigna ST-00: Linux:${t#/}
cajon Linux:${t#/}
lanza AmigaOS:Apps/ProTracker41/ProTracker41
espera 380
EOF
# Las acciones del compositor de mentira, desde que la pantalla de ProTracker tiene imagen.
ACCIONES="esperar:8 mover:630,470 mover:0,0 mover:270,144 clic:270,144 esperar:3 clic:230,10 esperar:3 \
clic:400,12 esperar:0.5 clic:400,12 esperar:3 clic:50,10 esperar:2 clic:150,98 esperar:4 foto:$t/fotos/pt-1.png \
esperar:4 foto:$t/fotos/pt-2.png"

# toca SALIDA CAJA...: con el compositor de mentira y la salida de sonido SALIDA (vacía: la de siempre); deja lo que
# dice la caja en $s y su código en $r.
toca() {
    salida=$1
    shift
    # shellcheck disable=SC2086
    (cd "$t" && python3 -I "$AQUI/compositor_falso.py" "$t/wl.sock" "$t/ventana.png" $ACCIONES > "$t/compositor.txt" 2>&1) &
    cp_pid=$!
    sleep 0.5
    s=$(cd "$t" && CAJA_AMIGAOS="$AMIGAOS" CAJA_AMIGA_SONIDO=$salida PULSE_SERVER=$PULSO XDG_RUNTIME_DIR="$t" \
        WAYLAND_DISPLAY="$t/wl.sock" CAJA_AMIGA_SYS="$t/sys" CAJA_AMIGA_PROTEGER=no timeout 90 "$@" -v "$t/pt" \
        < /dev/null 2>&1); r=$?
    sleep 0.5
    kill $cp_pid 2>/dev/null
    wait $cp_pid 2>/dev/null
}

CAJA="$*"
if hay_sonido; then
    nula=caja_protracker_$$
    m=$(pactl load-module module-null-sink sink_name=$nula 2>/dev/null)
    parecord --raw --device=$nula.monitor --format=s16le --rate=48000 --channels=2 "$t/pt.raw" & rec=$!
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
if [ $r = 0 ] && ! printf '%s\n' "$s" | grep -q 'cae\|no se puede retomar' && [ -n "$c" ] && [ "$c" -gt 200000 ]; then
    bien "$n: toca por Paula sin caer ($c cuadros con sonido hacia la mezcla)"
else
    mal "$n: no toca (código $r, ${c:-ningún} cuadro de Paula con sonido)" \
        "$(printf '%s\n' "$s" | grep 'chips\|cae\|retomar\|falta\|lanza'; grep 'clic\|foto' "$t/compositor.txt")"
fi
if [ -f "$t/pt.raw" ]; then
    v=$(python3 -I "$AQUI/medir_modulo.py" "$t/pt.raw" 2)
    if [ $? = 0 ]; then bien "$n: suena por el servidor de sonido (${v#modulo: })"
    else mal "$n: no suena bien por el servidor de sonido" "$v"; fi
    rm -f "$t/pt.raw"
else
    echo "  SALTA $n: no hay servidor de sonido"
fi
if [ -n "$PROTRACKER_FOTOS" ]; then
    mkdir -p "$PROTRACKER_FOTOS" && cp "$t"/fotos/pt-*.png "$PROTRACKER_FOTOS"/ 2>/dev/null
fi
case "$t" in /tmp/tmp.*) rm -r -- "$t" ;; esac
exit $fallos
