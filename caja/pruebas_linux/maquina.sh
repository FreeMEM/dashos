#!/bin/sh
# M1 (docs/CHIPS_LOOP.md): la máquina entera (caja-amiga --maquina), en la caja de x86-64. La lanza prueba.sh:
#   maquina.sh [qemu-x86_64] .../build-linux-x86/caja-amiga
# Con la traza (CAJA_AMIGA_TRAZA=maquina):
# - La ROM de prueba propia (maquina.s, en maquina.bin, rellena hasta 256 KB), con el JIT y con el intérprete: tiene
#   que acabar en COLOR00 $0F0, con un RESET, las interrupciones de nivel 3 y 2, y 50 cuadros (de COLOR00 $003 a $004)
#   en un segundo de hora del Amiga.
# - El Kickstart 3.1 de A500 del usuario (nunca en git), si está: $CAJA_KICKSTART_A500 (la ROM, 512 KB) o el zip de
#   siempre en ~/Descargas/Telegram Desktop/. 20 s de hora del Amiga sin que caiga la CPU, y la espera del disco: DF0
#   sondeada (pasos del cabezal) desde los 5 s. Sin él, esta parte se salta.
# - M2, con el mismo Kickstart: la pantalla de "inserta un disco" tiene que ser la del oráculo, píxel a píxel. Se
#   guardan los cuadros 300 a 1000, de 25 en 25 (--capturas), con el JIT y con el intérprete, y se compara la huella
#   de cada uno (FNV-1a de 64 bits de sus bytes R, G, B; la escribe la caja) con la de la pantalla quieta de FS-UAE
#   (maquina_oraculo.sh, A500 de OCS, 512 KB de chip RAM, sin disco). La pantalla tiene una animación que se repite
#   cada 4 s y ocupa unos 80 cuadros de cada 200: un tercio de los cuadros, por lo menos, tienen que ser la quieta
#   (con el Kickstart 3.1 salen 15 o 16 de 29; una imagen mal pintada no da ninguno). La imagen de FS-UAE no va en
#   git (la pinta la ROM): solo su huella, que no deja sacar nada de la ROM.
# - M2, el Kickstart 1.3 de A500 del usuario, si está ($CAJA_KICKSTART_13 o ~/Descargas/Telegram Desktop/
#   Kick34005.a500): igual, contra la huella de su pantalla en FS-UAE (no tiene animación).
# - M2, la ROM de prueba de la ventana (ventana.s, en ventana.bin, rellena hasta 256 KB), siempre: sus nueve escenas,
#   cada una en el cuadro 75 de los suyos (75, 225, 375...), contra las huellas de FS-UAE con esa misma ROM.
# - M3, la ROM de AROS de la caché de tools/rom_aros.sh, si está (aquí no se baja): 20 s sin caer, la espera del disco
#   y su pantalla de arranque (entrelazada), contra las huellas de FS-UAE con esas mismas dos ROM (ver abajo).
# - M4: al acabar con la de x86, lo mismo con la caja de ARM (Emu68; build-linux/caja-amiga, con qemu-aarch64 si el PC
#   no es ARM), si está: las mismas pruebas y las mismas huellas. Emu68 no tiene intérprete: en ARM, solo el JIT
#   (MAQUINA_ARM=1).
# - M6: mixto.sh, los chips en la caja nativa (el modo mixto), con cada una de las dos cajas.
# - M6b: modulo.sh, HippoPlayer toca el módulo de prueba (modulo.py) por Paula, con cada una de las dos cajas.
# - M6c: protracker.sh, ProTracker 4.1 lo carga y lo toca con los clics del compositor de mentira, con las dos cajas.
# - forzar.sh: cerrar dos veces ProTracker 4.1, que no escucha CLOSEWINDOW, lo cierra a la fuerza; la caja sigue.
# - N1: disco.sh, el disco ADF por DMA (--df0, con los ADF propios de tools/adf_propio.py), con las dos cajas.
# Escribe "BIEN", "MAL" o "SALTA" por cada una y acaba con el número de fallos.
AQUI=$(cd "$(dirname "$0")" && pwd)
fallos=0
# Los motores de la CPU: el JIT ("") y, en x86, el intérprete de RelevoJIT.
if [ -n "$MAQUINA_ARM" ]; then MOTORES="jit"; else MOTORES="jit interprete"; fi
opcion() { [ "$1" = interprete ] && echo --interprete; }

bien() { echo "  BIEN $1"; }
mal() { echo "  MAL  $1"; printf '%s\n' "$2" | tail -40 | sed 's/^/      /'; fallos=$((fallos + 1)); }

# La hora (en segundos) de la primera línea de la traza que lleva el texto $2.
hora_de() { printf '%s\n' "$1" | grep -F -- "$2" | head -1 | sed 's/.*\[ *\([0-9.]*\) s,.*/\1/'; }

# M2: pantalla NOMBRE ROM HUELLA CAJA...: los cuadros 300 a 1000 de la ROM, de 25 en 25, con el JIT y con el
# intérprete; un tercio, por lo menos, con la huella de la pantalla quieta de FS-UAE. CAJA...: como se lanza la caja.
pantalla() {
    nombre=$1 rom=$2 huella=$3
    shift 3
    for m in $MOTORES; do
        motor=$(opcion $m)
        n="$nombre${motor:+ ($motor)}"
        s=$(CAJA_AMIGA_TRAZA= "$@" --maquina "$rom" $motor --capturas "$(seq -s, 300 25 1000)" "$t/c" 2>&1); r=$?
        total=$(printf '%s\n' "$s" | grep -c 'guardado, huella')
        iguales=$(printf '%s\n' "$s" | grep -c "guardado, huella $huella\$")
        if [ $r = 0 ] && [ "$total" = 29 ] && [ $((3 * iguales)) -ge "$total" ]; then
            bien "$n: la pantalla de \"inserta un disco\", igual a la de FS-UAE ($iguales de $total cuadros)"
        else mal "$n: la pantalla no es la de FS-UAE ($iguales de $total cuadros con la huella $huella; código $r)" \
            "$(printf '%s\n' "$s" | grep 'huella\|maquina:' )"; fi
        for c in $(seq 300 25 1000); do rm -f "$t/c$c.png"; done
    done
}

echo "$* --maquina"
t=$(mktemp -d) || exit 1

cp "$AQUI/maquina.bin" "$t/prueba.rom" && truncate -s 262144 "$t/prueba.rom"
for m in $MOTORES; do
    motor=$(opcion $m)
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

    # M2: la pantalla, contra la huella de FS-UAE.
    pantalla "Kickstart 3.1 de A500" "$kick" 9068373f35aaa127 "$@"
else
    echo "  SALTA Kickstart 3.1 de A500: no está (CAJA_KICKSTART_A500 o $zip)"
fi

# M2: el Kickstart 1.3.
k13="${CAJA_KICKSTART_13:-$HOME/Descargas/Telegram Desktop/Kick34005.a500}"
if [ -f "$k13" ]; then pantalla "Kickstart 1.3 de A500" "$k13" ac42ef311c631637 "$@"
else echo "  SALTA Kickstart 1.3 de A500: no está (CAJA_KICKSTART_13 o $k13)"; fi

# M2: la ROM de la ventana, escena a escena, contra FS-UAE (A500 de OCS, maquina_oraculo.sh con ventana.bin).
VENTANA_HUELLAS="36292d6e60b0b9e5 6569c0e6e6539065 39dc328fb280689d 024d0c4ba7dcb305 70921efab2cf51c5
d8d793835670b125 5dbb9a2f01de38ed 5dd103c04d8c9985 79c49fd4fd6a909d"
cp "$AQUI/ventana.bin" "$t/ventana.rom" && truncate -s 262144 "$t/ventana.rom"
for m in $MOTORES; do
    motor=$(opcion $m)
    n="ROM de la ventana${motor:+ ($motor)}"
    s=$(CAJA_AMIGA_TRAZA= "$@" --maquina "$t/ventana.rom" $motor --capturas 75,225,375,525,675,825,975,1125,1275 \
        "$t/v" 2>&1); r=$?
    vistas=$(printf '%s\n' "$s" | sed -n 's/^maquina: cuadro [0-9]* guardado, huella //p' | tr '\n' ' ')
    if [ $r = 0 ] && [ "$(echo $vistas)" = "$(echo $VENTANA_HUELLAS)" ]; then
        bien "$n: las nueve escenas de la ventana vertical y de DDF, iguales a las de FS-UAE"
    else mal "$n: las escenas no son las de FS-UAE (código $r)" "$(printf 'vistas:   %s\nesperadas: %s' "$vistas" "$(echo $VENTANA_HUELLAS)")"; fi
    for c in 75 225 375 525 675 825 975 1125 1275; do rm -f "$t/v$c.png"; done
done
# M3: la ROM de AROS (la principal y la de extensión), de la caché de tools/rom_aros.sh: aquí no se baja nada; si no
# está o su huella no cuadra, SALTA. Sin ROM, --maquina toma esa. 20 s de hora del Amiga sin caer y con DF0 sondeada
# (la espera del disco), con el registro de AROS por el puerto serie; y su pantalla de arranque, "Waiting for bootable
# media", contra FS-UAE (maquina_oraculo.sh con ORACULO_EXT, la misma máquina: A500 de OCS, 512 KB de chip RAM, sin
# disco). La pantalla es entrelazada: cada cuadro nuestro es un campo (la caja dice si es el del cuadro largo o el del
# corto), y FS-UAE junta los dos: las filas pares son el campo largo y las impares el corto. Se toman pares de cuadros
# seguidos (N y N + 1) del 600 al 1000, y un par vale si su campo largo y su campo corto son las filas pares y las
# impares de una captura de FS-UAE (AROS_PARES: "pares:impares"). El texto y los iconos parpadean (medio segundo con
# ellos y medio sin ellos, aquí y en FS-UAE): hay dos imágenes, y los pares del cambio no valen. Un tercio de los
# pares, por lo menos, tiene que valer (salen 16 o 17 de 17).
AROS_PARES="e59e268de4a3bd97:f75a3e437a0ee86b f2fa394a20f7b84c:52dc3cfb74a71374"
# pares_iguales SALIDA: de las capturas de la caja (cada una con su huella y su campo), cuántos pares de cuadros
# seguidos hay (total) y cuántos son, campo largo y campo corto, los de una captura de FS-UAE (iguales).
pares_iguales() {
    total=0 iguales=0
    set -- $(printf '%s\n' "$1" | sed -n 's/^maquina: cuadro [0-9]* guardado, huella \([0-9a-f]*\)$/\1/p
        s/^maquina: cuadro [0-9]*: campo \([a-z]*\) (entrelazado)$/\1/p')
    while [ $# -ge 4 ]; do
        total=$((total + 1))
        if [ "$2" = largo ] && [ "$4" = corto ]; then par="$1:$3"
        elif [ "$2" = corto ] && [ "$4" = largo ]; then par="$3:$1"
        else par=; fi
        case " $AROS_PARES " in *" $par "*) [ -n "$par" ] && iguales=$((iguales + 1)) ;; esac
        shift 4
    done
}
if sh "$AQUI/../../tools/rom_aros.sh" --mirar > /dev/null 2>&1; then
    s=$(CAJA_AMIGA_TRAZA=maquina,serie "$@" --maquina --segundos 20 2>&1); r=$?
    if [ $r = 0 ] && printf '%s\n' "$s" | grep -q '^maquina: 20\.0[0-9]* s de hora del Amiga' &&
        printf '%s\n' "$s" | grep -q 'serie: ROMInfo: 1MiB ROM detected'; then
        bien "ROM de AROS: 20 s de hora del Amiga sin caer, con su registro por el puerto serie"
    else mal "ROM de AROS: no llega a 20 s, o no escribe su registro (código $r)" "$s"; fi
    p=$(printf '%s\n' "$s" | grep 'DF0: paso' | sed 's/.*\[ *\([0-9]*\)\..*/\1/' | awk '$1 >= 5' | wc -l)
    if [ "$p" -ge 4 ]; then bien "ROM de AROS: espera el disco (DF0 sondeada $p veces desde los 5 s)"
    else mal "ROM de AROS: no llega a la espera del disco ($p pasos de DF0 desde los 5 s)" "$s"; fi
    cuadros=$(for c in $(seq 600 25 1000); do printf '%s,%s,' $c $((c + 1)); done)
    for m in $MOTORES; do
        motor=$(opcion $m)
        n="ROM de AROS${motor:+ ($motor)}"
        s=$(CAJA_AMIGA_TRAZA= "$@" --maquina $motor --capturas "${cuadros%,}" "$t/a" 2>&1); r=$?
        pares_iguales "$s"
        if [ $r = 0 ] && [ $total = 17 ] && [ $((3 * iguales)) -ge $total ]; then
            bien "$n: la pantalla de arranque, igual a la de FS-UAE ($iguales de $total pares de campos)"
        else mal "$n: la pantalla de arranque no es la de FS-UAE ($iguales de $total pares; código $r)" \
            "$(printf '%s\n' "$s" | grep 'huella\|maquina:')"; fi
        for c in $(seq 600 25 1000); do rm -f "$t/a$c.png" "$t/a$((c + 1)).png"; done
    done
else
    echo "  SALTA ROM de AROS: no está en la caché (la baja tools/rom_aros.sh; aquí no se baja nada)"
fi

rm -f "$t/prueba.rom" "$t/kick.rom" "$t/ventana.rom"
rmdir "$t"

# N1: el disco ADF por DMA, con esta misma caja.
sh "$AQUI/disco.sh" "$@"
fallos=$((fallos + $?))

# M6: los chips en la caja nativa (el modo mixto), con esta misma caja.
sh "$AQUI/mixto.sh" "$@"
fallos=$((fallos + $?))
# M6b: un reproductor de módulos de verdad (HippoPlayer, del AmigaOS del usuario; sin él, se salta) toca el módulo de
# prueba por Paula, con esta misma caja.
sh "$AQUI/modulo.sh" "$@"
fallos=$((fallos + $?))
# M6c: ProTracker 4.1 (del AmigaOS del usuario; sin él, se salta) carga y toca el módulo de prueba con los clics del
# compositor de mentira (el ratón en su manejador de input.device y los botones en los chips).
sh "$AQUI/protracker.sh" "$@"
fallos=$((fallos + $?))
# Cerrar a la fuerza un programa que no escucha CLOSEWINDOW (ProTracker 4.1; sin él, se salta), y la caja sigue.
sh "$AQUI/forzar.sh" "$@"
fallos=$((fallos + $?))

# M4: la caja de ARM, con las mismas pruebas (una vez, desde la de x86).
if [ -z "$MAQUINA_ARM" ] && [ -x "$AQUI/../build-linux/caja-amiga" ]; then
    case $(uname -m) in aarch64) A64= ;; *) A64=qemu-aarch64 ;; esac
    MAQUINA_ARM=1 sh "$0" $A64 "$AQUI/../build-linux/caja-amiga"
    fallos=$((fallos + $?))
fi
exit $fallos
