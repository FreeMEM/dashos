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
fallos=0
# Dos veces: lanzado con su CLI ("lanza") y como el Workbench ("abre", con su WBStartup: al cerrarlo a la fuerza no lo
# devuelve, y el lanzador tiene que soltar su código y su cajón igual).
for como in lanza abre; do
t=$(mktemp -d) || exit 1
cp "$AQUI/../pruebas68k/lanzador.exe" "$t/pt"
mkdir "$t/lanzador"
cat > "$t/lanzador/pt.txt" <<EOF2
cajon AmigaOS:Apps/ProTracker41
$como AmigaOS:Apps/ProTracker41/ProTracker41
espera 200
EOF2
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
forzado=$(printf '%s\n' "$s" | grep -q "a la fuerza (" && echo si)
suelto=$(printf '%s\n' "$s" | grep -q "suelta lo de un programa cerrado a la fuerza" && echo si)
# Soltar su WBStartup sin haberlo cerrado a la fuerza sería soltar el código de un programa que aún corre (pasó con
# ProTracker, que se cambia el nombre de su tarea): entonces cae.
cae=$(printf '%s\n' "$s" | grep -q "cae por la excepción" && echo si)
if [ $r -eq 0 ] && printf '%s\n' "$s" | grep -q "todos acabaron" && [ "$cae" != si ] \
    && { [ "$suelto" != si ] || [ "$forzado" = si ]; } && { [ "$como" = lanza ] || [ "$forzado" != si ] || [ "$suelto" = si ]; }; then
    como_acabo=$([ "$forzado" = si ] && echo "la caja quitó sus tareas" || echo "acabó con el Ctrl-C")
    [ "$suelto" = si ] && como_acabo="$como_acabo y se soltó su WBStartup"
    echo "  BIEN $n, con \"$como\": $como_acabo, y la caja sigue"
else
    echo "  MAL  $n, con \"$como\": la caja da $r (forzado: ${forzado:-no}, WBStartup suelto: ${suelto:-no})"
    printf '%s\n' "$s" | tail -30 | sed 's/^/      /'
    fallos=$((fallos + 1))
fi
rm -r "$t"
done
# Y uno abierto como el Workbench que acaba bien (`wbsale.exe`, con un icono de herramienta prestado): su WBStartup
# vuelve, se suelta una vez, y no se toma por cerrado a la fuerza.
t=$(mktemp -d) || exit 1
cp "$AQUI/../pruebas68k/lanzador.exe" "$t/pt"
cp "$AQUI/../pruebas68k/wbsale.exe" "$t/wbsale"
cp "$AMIGAOS/Apps/Forja/Forja.info" "$t/wbsale.info"
mkdir "$t/lanzador"
printf 'abre PROGDIR:wbsale\nhasta 100\n' > "$t/lanzador/pt.txt"
s=$(cd "$t" && CAJA_AMIGAOS="$AMIGAOS" CAJA_AMIGA_SYS="$t/sys" CAJA_AMIGA_PROTEGER=no timeout 60 "$@" -v "$t/pt" 2>&1)
r=$?
if [ $r -eq 0 ] && printf '%s\n' "$s" | grep -q "(como el Workbench)" && printf '%s\n' "$s" | grep -q "todos acabaron" \
    && ! printf '%s\n' "$s" | grep -q "suelta lo de un programa cerrado a la fuerza"; then
    echo "  BIEN uno abierto como el Workbench que acaba bien devuelve su WBStartup, y se suelta una vez"
else
    echo "  MAL  uno abierto como el Workbench que acaba bien: la caja da $r"
    printf '%s\n' "$s" | tail -30 | sed 's/^/      /'
    fallos=$((fallos + 1))
fi
rm -r "$t"
exit $fallos
