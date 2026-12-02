#!/bin/bash
# M2 (docs/CHIPS_LOOP.md): el oráculo de la pantalla de "inserta un disco". Arranca la ROM en FS-UAE como un A500 de
# OCS con 512 KB de chip RAM, sin slow RAM, sin fast RAM y sin disco, dentro de un Xvfb propio, y pulsa F10
# (action_screenshot) cada segundo desde los 3 s, N veces (como caja/chips/tests/denise_oraculo/captura.sh de B4, con
# su teclas.py). Después saca la huella de cada captura con maquina_huellas.py: la de la imagen de 752 x 286 (las filas
# pares de la captura "full" de FS-UAE, 752 x 572), la misma que da caja-amiga --maquina con --captura.
#
#   maquina_oraculo.sh ROM DIR [N]
#
# M3: con la ROM de AROS hace falta su ROM de extensión ($E00000) y otra máquina. Se dan con variables:
#   ORACULO_EXT=fichero      la ROM de extensión (kickstart_ext_file de FS-UAE)
#   ORACULO_MODELO=A500      amiga_model de FS-UAE (de serie, A500)
#   ORACULO_CHIP=512         chip RAM en KB; ORACULO_SLOW=0 slow RAM en KB; ORACULO_FAST=0 fast RAM en MB
#   ORACULO_ESPERA=3         los segundos antes de la primera captura; ORACULO_CADA=1, los segundos entre capturas
#   ORACULO_SERIE=1          lo que sale por el puerto serie, en DIR/serie.txt (AROS escribe ahí su registro)
# N1: con un disco en DF0:
#   ORACULO_DF0=fichero.adf  el ADF (floppy_drive_0), a la velocidad de una unidad de verdad (floppy_drive_speed =
#                            100). Se copia a DIR sin permiso de escritura: FS-UAE no lo cambia y la unidad lo ve
#                            protegido contra escritura, como caja-amiga --df0
#
# Una ROM de menos de 256 KB (la de prueba, ventana.bin) se rellena hasta 256 KB con la suma de comprobación de una ROM
# del Amiga (la suma con acarreo de todas sus palabras largas da $FFFFFFFF; va 24 bytes antes del final), en DIR.
#
# Las capturas quedan en DIR (fuera del repositorio: son imágenes que pinta la ROM). FS-UAE es compartido: va con el
# cerrojo /run/user/1000/dash-emu-red.lock (puede haber cola) y solo se mata el FS-UAE propio.
set -eu
rom=$(readlink -f "$1")
dir=$(mkdir -p "$2" && readlink -f "$2")
n=${3:-20}
ext=${ORACULO_EXT:+$(readlink -f "$ORACULO_EXT")}
df0=
if [ -n "${ORACULO_DF0:-}" ]; then
    df0="$dir/df0.adf"
    rm -f "$df0"
    cp "$ORACULO_DF0" "$df0"
    chmod a-w "$df0"
fi
aqui=$(dirname "$(readlink -f "$0")")
if [ "$(stat -c %s "$rom")" -lt 262144 ]; then
    python3 -I - "$rom" "$dir/rom256.rom" <<'EOP'
import struct, sys
b = bytearray(open(sys.argv[1], "rb").read())
b += bytes(262144 - len(b))
s = 0
for i in range(0, len(b), 4):
    s += struct.unpack(">I", b[i:i + 4])[0]
    s = (s & 0xFFFFFFFF) + (s >> 32)
b[-24:-20] = struct.pack(">I", ~s & 0xFFFFFFFF)
open(sys.argv[2], "wb").write(b)
EOP
    rom="$dir/rom256.rom"
fi
# N1: FS-UAE abre el fichero del puerto serie sin crearlo: tiene que existir.
[ -n "${ORACULO_SERIE:-}" ] && : > "$dir/serie.txt"
teclas="$aqui/../chips/tests/denise_oraculo/teclas.py"
cat > "$dir/a500.fs-uae" <<EOC
[fs-uae]
amiga_model = ${ORACULO_MODELO:-A500}
kickstart_file = $rom
${ext:+kickstart_ext_file = $ext}
${ORACULO_SERIE:+serial_port = $dir/serie.txt}
chip_memory = ${ORACULO_CHIP:-512}
slow_memory = ${ORACULO_SLOW:-0}
fast_memory = ${ORACULO_FAST:-0}
floppy_drive_0 = $df0
floppy_drive_count = 1
floppy_drive_speed = 100
fullscreen = 0
volume = 0
floppy_drive_volume = 0
automatic_input_grab = 0
keyboard_key_f10 = action_screenshot
screenshots_output_dir = $dir
texture_filter = nearest
scanlines = 0
EOC
cat > "$dir/dentro.sh" <<EOS
#!/bin/bash
unset WAYLAND_DISPLAY
export SDL_VIDEODRIVER=x11 SDL_AUDIODRIVER=dummy ALSOFT_DRIVERS=null
python3 -I "$teclas" ${ORACULO_ESPERA:-3} ${ORACULO_CADA:-1} $n > "$dir/teclas.txt" 2>&1 &
t=\$!
fs-uae "$dir/a500.fs-uae" > "$dir/fsuae.log" 2>&1 &
f=\$!
wait \$t
sleep 1
kill \$f
wait \$f || true
EOS
chmod +x "$dir/dentro.sh"
flock /run/user/1000/dash-emu-red.lock xvfb-run -a -s "-screen 0 1920x1200x24 -nolisten tcp" "$dir/dentro.sh"
python3 -I "$aqui/maquina_huellas.py" "$dir"
