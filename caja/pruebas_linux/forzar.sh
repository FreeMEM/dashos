#!/bin/sh
# Cerrar a la fuerza (docs/CAJA_LINUX_X86_LOOP.md, 2026-12-03; lo contó el usuario): ProTracker 4.1 en su pantalla no
# escucha IDCMP_CLOSEWINDOW, así que cerrar su ventana una vez no hace nada. Cerrarla otra vez pasados 2 s cierra el
# programa a la fuerza: Ctrl-C a sus tareas y, si siguen, la caja las quita. La caja sigue: el lanzador acaba
# ("todos acabaron") y la caja sale con 0. La lanza maquina.sh, con cada caja:
#   forzar.sh [qemu-x86_64 | qemu-aarch64] .../caja-amiga
# ProTracker 4.1 es del AmigaOS del usuario ($CAJA_AMIGAOS o ~/.cache/dash-emu/sys32mui-apps); sin él, se salta.
# Escribe "BIEN", "MAL" o "SALTA" y acaba con el número de fallos.
AQUI=$(cd "$(dirname "$0")" && pwd)
n="cerrar a la fuerza ProTracker 4.1, que no escucha CLOSEWINDOW ($(basename "$(dirname "$(eval echo \$$#)")"))"
AMIGAOS=${CAJA_AMIGAOS:-$HOME/.cache/dash-emu/sys32mui-apps}
if [ ! -f "$AMIGAOS/Apps/ProTracker41/ProTracker41" ]; then
    echo "  SALTA $n: no está el AmigaOS del usuario con ProTracker 4.1 (CAJA_AMIGAOS)"
    exit 0
fi
AMIGAOS=$(cd "$AMIGAOS" && pwd)
t=$(mktemp -d) || exit 1
cp "$AQUI/../pruebas68k/lanzador.exe" "$t/pt"
mkdir "$t/lanzador"
cat > "$t/lanzador/pt.txt" <<EOF
cajon AmigaOS:Apps/ProTracker41
lanza AmigaOS:Apps/ProTracker41/ProTracker41
espera 200
EOF
# La ventana 2 es la de ProTracker (la 1, su pantalla). Cerrar, y otra vez a los 3 s.
(cd "$t" && python3 -I "$AQUI/compositor_falso.py" "$t/wl.sock" "$t/ventana.png" esperar:8 cerrar@2 esperar:3 cerrar@2 \
    esperar:12 > "$t/compositor.txt" 2>&1) &
cp_pid=$!
sleep 0.5
s=$(cd "$t" && CAJA_AMIGAOS="$AMIGAOS" XDG_RUNTIME_DIR="$t" WAYLAND_DISPLAY="$t/wl.sock" CAJA_AMIGA_SYS="$t/sys" \
    CAJA_AMIGA_PROTEGER=no timeout 90 "$@" -v "$t/pt" 2>&1)
r=$?
kill $cp_pid 2>/dev/null
wait $cp_pid 2>/dev/null
fallos=0
if [ $r -eq 0 ] && printf '%s\n' "$s" | grep -q "todos acabaron"; then
    como=$(printf '%s\n' "$s" | grep -q "a la fuerza" && echo "la caja quitó sus tareas" || echo "acabó con el Ctrl-C")
    echo "  BIEN $n: $como, y la caja sigue"
else
    echo "  MAL  $n: la caja da $r"
    printf '%s\n' "$s" | tail -30 | sed 's/^/      /'
    fallos=1
fi
rm -r "$t"
exit $fallos
