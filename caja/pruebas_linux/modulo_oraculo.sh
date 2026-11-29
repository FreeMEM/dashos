#!/bin/bash
# M6b (docs/CHIPS_LOOP.md): el oráculo del módulo de prueba. HippoPlayer (del AmigaOS del usuario) toca modulo.py en
# FS-UAE, un A1200 con el Kickstart 40.68 del usuario, y se graba lo que suena (una salida nula de prueba del servidor
# de sonido, como modulo.sh) y se mide con medir_modulo.py: los tonos en su orden, los huecos y lo que dura una vuelta.
# Es lo mismo que mide modulo.sh en la caja. No va en prueba.sh (necesita el Kickstart y FS-UAE); se corre a mano:
#
#   modulo_oraculo.sh DIR [SEGUNDOS]
#
# En DIR quedan el disco de FS-UAE (con el programa del usuario: fuera del repositorio), la grabación y una foto de la
# pantalla a los 12 s (shot.ppm, con el dash_shot de Dash, el de tools/emu_run.py). FS-UAE es compartido: va con el
# cerrojo /run/user/1000/dash-emu-red.lock (puede haber cola) y solo se mata el FS-UAE propio.
#   $DASH_KICKSTART      el Kickstart (de serie, ~/Descargas/Telegram Desktop/kick40068.A1200)
#   $CAJA_AMIGAOS        el AmigaOS del usuario con HippoPlayer (de serie, ~/.cache/dash-emu/sys32mui-apps)
set -eu
dir=$(mkdir -p "$1" && readlink -f "$1")
seg=${2:-25}
aqui=$(dirname "$(readlink -f "$0")")
os=${CAJA_AMIGAOS:-$HOME/.cache/dash-emu/sys32mui-apps}
rom=${DASH_KICKSTART:-$HOME/Descargas/Telegram Desktop/kick40068.A1200}
shot=$(ls -t "$HOME"/.cache/dash-emu/shot_* 2>/dev/null | head -1)
[ -f "$os/Apps/hippoplayerupdate/HiP" ] || { echo "falta HippoPlayer en $os (CAJA_AMIGAOS)"; exit 2; }
[ -f "$rom" ] || { echo "falta el Kickstart ($rom; DASH_KICKSTART)"; exit 2; }
command -v pactl >/dev/null && pactl info >/dev/null 2>&1 || { echo "falta el servidor de sonido"; exit 2; }

hd=$dir/hd
mkdir -p "$hd/S" "$hd/Libs" "$hd/C"
cp "$os/Apps/hippoplayerupdate/HiP" "$hd/HiP"
cp "$os"/Libs/*.library "$hd/Libs/"
cp "$os/C/Assign" "$os/C/SetPatch" "$os/C/MakeDir" "$hd/C/"
python3 -I "$aqui/modulo.py" "$hd/mod.m6b"
[ -n "$shot" ] && cp "$shot" "$hd/C/dash_shot"
cat > "$hd/S/Startup-Sequence" <<EOS
C:SetPatch QUIET
C:Assign LIBS: DH0:Libs ADD
C:MakeDir RAM:Env RAM:T
C:Assign ENV: RAM:Env
C:Assign T: RAM:T
${shot:+Run >NIL: C:dash_shot 600 DH0:shot.ppm}
DH0:HiP DH0:mod.m6b
EOS
cat > "$dir/a1200.fs-uae" <<EOC
[fs-uae]
amiga_model = A1200
kickstart_file = $rom
fast_memory = 8192
hard_drive_0 = $hd
hard_drive_0_label = DH0
fullscreen = 0
floppy_drive_volume = 0
volume = 100
uae_sound_output = exact
automatic_input_grab = 0
EOC

exec 9>/run/user/1000/dash-emu-red.lock
flock 9
pulso=${PULSE_SERVER:-unix:${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/pulse/native}
nula=modulo_oraculo_$$
m=$(pactl load-module module-null-sink sink_name=$nula)
parecord --raw --device=$nula.monitor --format=s16le --rate=48000 --channels=2 "$dir/fsuae.raw" & rec=$!
# El sonido de FS-UAE (OpenAL) a la salida nula: por PulseAudio, que mira PULSE_SINK.
(cd "$dir" && SDL_VIDEODRIVER=offscreen ALSOFT_DRIVERS=pulse PULSE_SINK=$nula PULSE_SERVER=$pulso \
    exec fs-uae "$dir/a1200.fs-uae" > "$dir/fsuae.txt" 2>&1) & fs=$!
sleep "$seg"
kill $fs 2>/dev/null || true
wait $fs 2>/dev/null || true
kill $rec 2>/dev/null || true
wait $rec 2>/dev/null || true
pactl unload-module "$m"
flock -u 9
python3 -I "$aqui/medir_modulo.py" "$dir/fsuae.raw" 2
