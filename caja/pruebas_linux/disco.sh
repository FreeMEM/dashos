#!/bin/sh
# N1 (docs/CHIPS_LOOP.md, fase 3): el disco ADF por DMA, en la máquina entera (caja-amiga --maquina --df0). La lanza
# maquina.sh con cada una de las dos cajas:
#   disco.sh [qemu-...] .../caja-amiga
# Los dos ADF propios los hace tools/adf_propio.py al probar (el de arranque, con el bloque de arranque de disco.bin):
# - El de arranque, con el Kickstart 3.1 de A500 del usuario (si está; como en maquina.sh) y con la ROM de AROS (si está
#   en la caché de tools/rom_aros.sh): el bloque de arranque escribe por el puerto serie lo que le dice trackdisk.device
#   (TD_CHANGESTATE, TD_PROTSTATUS, el bloque de los colores, nueve bloques sueltos por todo el disco con su suma y
#   TD_MOTOR) y pinta la pantalla con 16 barras del Copper. Las líneas "N1:" del puerto serie tienen que ser las de
#   FS-UAE con ese mismo ADF en DF0 (maquina_oraculo.sh con ORACULO_DF0 y ORACULO_SERIE), y la pantalla, su huella.
# - El de datos (formateado y sin instalar: no arranca), con el Kickstart 3.1: ve el disco (sube /CHNG con el primer paso
#   y deja de buscarlo), lee la pista 0 por DMA, y sigue en su pantalla de "inserta un disco", la de FS-UAE con ese ADF.
#   Con la ROM de AROS: lo lee y su pantalla es la de FS-UAE con ese ADF.
# Con el JIT y, en x86, con el intérprete. Escribe "BIEN", "MAL" o "SALTA" por cada una y acaba con el número de fallos.
AQUI=$(cd "$(dirname "$0")" && pwd)
RAIZ="$AQUI/../.."
fallos=0
if [ -n "$MAQUINA_ARM" ]; then MOTORES="jit"; else MOTORES="jit interprete"; fi
opcion() { [ "$1" = interprete ] && echo --interprete; }
bien() { echo "  BIEN $1"; }
mal() { echo "  MAL  $1"; printf '%s\n' "$2" | tail -40 | sed 's/^/      /'; fallos=$((fallos + 1)); }

# Lo que escribe el bloque de arranque por el puerto serie en FS-UAE (A500 de OCS, 512 KB de chip RAM, el ADF de
# arranque en DF0), con cada ROM. Lo que cambia entre las dos es lo que dice trackdisk.device de TD_PROTSTATUS y de
# TD_MOTOR (io_Actual: el Kickstart da $FF y AROS 1 y $200). Los espacios del final de línea no cuentan.
SERIE_COMUN='N1: bloque 0002 bien, los colores
N1: bloque 0003 bien 61DC5491
N1: bloque 000A bien 0981FC3F
N1: bloque 000B bien 69E45CA1
N1: bloque 0015 bien 34AD2575
N1: bloque 001B bien 79F46CC1
N1: bloque 036F bien 4DC843E9
N1: bloque 0371 bien 108904AD
N1: bloque 06D5 bien F46CEBF5
N1: bloque 06DF bien BE38B7C9'
SERIE_K31="N1: arranca el bloque de arranque del ADF propio
N1: TD_CHANGESTATE 00000000 error 00
N1: TD_PROTSTATUS 000000FF error 00
$SERIE_COMUN
N1: TD_MOTOR 000000FF error 00
N1: todo bien
N1: la pantalla, pintada"
SERIE_AROS="N1: arranca el bloque de arranque del ADF propio
N1: TD_CHANGESTATE 00000000 error 00
N1: TD_PROTSTATUS 00000001 error 00
$SERIE_COMUN
N1: TD_MOTOR 00000200 error 00
N1: todo bien
N1: la pantalla, pintada"
# La pantalla pintada (la misma con las dos ROM: solo la pinta el bloque de arranque), la huella de FS-UAE.
HUELLA_BARRAS=977e431fa9acf425
# El Kickstart 3.1 con el ADF de datos: la pantalla quieta de "inserta un disco" (la de M2, igual en FS-UAE con el ADF).
HUELLA_K31_INSERTA=9068373f35aaa127
# AROS con el ADF de datos: la pantalla de FS-UAE con ese ADF. Tiene animación (unas ocho imágenes que se repiten), así
# que, como en M2, se miran 200 cuadros (del 1200 al 2195, de 5 en 5) y por lo menos 15 tienen que ser esta (salen 26
# con el JIT y 32 con el intérprete; una pantalla mal pintada, o la de un disco que no se lee, no da ninguno).
HUELLA_AROS_DATOS=92bf518356f13aa5

echo "$* --maquina --df0"
t=$(mktemp -d) || exit 1
python3 -I "$RAIZ/tools/adf_propio.py" arranque "$AQUI/disco.bin" "$t/arranque.adf" &&
    python3 -I "$RAIZ/tools/adf_propio.py" datos "$t/datos.adf" || { echo "  MAL  adf_propio.py"; exit 1; }

kick="$CAJA_KICKSTART_A500"
zip="$HOME/Descargas/Telegram Desktop/Kickstart_v3_1_r40_63_1993CommodoreA500_A600_A2000!.zip"
if [ -z "$kick" ] && [ -f "$zip" ] && command -v unzip > /dev/null; then
    unzip -p "$zip" '*.rom' > "$t/kick.rom" 2> /dev/null && kick="$t/kick.rom"
fi
[ -n "$kick" ] && [ -f "$kick" ] || kick=
aros=
sh "$RAIZ/tools/rom_aros.sh" --mirar > /dev/null 2>&1 && aros=1

# arranca NOMBRE SERIE_ESPERADA ROM...: el ADF de arranque, 11 s (13 con AROS); las líneas "N1:" del puerto serie y la
# pantalla en los cuadros 450, 470 y 490 (de 9 a 9,8 s; con AROS, 550 a 590, de 11 a 11,8 s): ya pintada.
arranca() {
    nombre=$1 esperada=$2
    shift 2
    case $nombre in *AROS*) seg=13 c=550 ;; *) seg=11 c=450 ;; esac
    for m in $MOTORES; do
        motor=$(opcion $m)
        n="$nombre, ADF de arranque${motor:+ ($motor)}"
        rm -f "$t/serie.txt"
        s=$(CAJA_AMIGA_TRAZA= $CAJA --maquina "$@" --df0 "$t/arranque.adf" --segundos $seg $motor --serie "$t/serie.txt" \
            --huellas $c,$((c + 20)),$((c + 40)) 2>&1); r=$?
        vista=$(tr -d '\r' < "$t/serie.txt" 2> /dev/null | grep '^N1:' | sed 's/ *$//')
        if [ $r = 0 ] && [ "$vista" = "$esperada" ]; then
            bien "$n: el bloque de arranque lee con trackdisk.device lo mismo que en FS-UAE (puerto serie)"
        else mal "$n: el puerto serie no es el de FS-UAE (código $r)" "$(printf 'visto:\n%s\nesperado:\n%s\n%s' "$vista" "$esperada" "$s")"; fi
        iguales=$(printf '%s\n' "$s" | grep -c "visto, huella $HUELLA_BARRAS\$")
        if [ "$iguales" = 3 ]; then bien "$n: la pantalla que pinta, igual a la de FS-UAE"
        else mal "$n: la pantalla no es la de FS-UAE ($iguales de 3 cuadros con $HUELLA_BARRAS)" "$(printf '%s\n' "$s" | grep 'huella\|maquina:')"; fi
    done
}

CAJA="$*"
if [ -n "$kick" ]; then
    arranca "Kickstart 3.1 de A500" "$SERIE_K31" "$kick"
    # El ADF de datos: lo ve (sin más pasos de búsqueda tras los 5 s), lo lee por DMA, y la pantalla de "inserta un
    # disco" sale en un tercio de los cuadros (tiene una animación, como en maquina.sh).
    for m in $MOTORES; do
        motor=$(opcion $m)
        n="Kickstart 3.1 de A500, ADF de datos${motor:+ ($motor)}"
        s=$(CAJA_AMIGA_TRAZA=df0 $CAJA --maquina "$kick" --df0 "$t/datos.adf" $motor --segundos 18 \
            --huellas "$(seq -s, 400 25 875)" 2>&1); r=$?
        dma=$(printf '%s\n' "$s" | grep -c 'DMA del disco acabado (')
        tarde=$(printf '%s\n' "$s" | grep 'DF0: paso' | sed 's/.*\[ *\([0-9]*\)\..*/\1/' | awk '$1 >= 5' | wc -l)
        total=$(printf '%s\n' "$s" | grep -c 'visto, huella')
        iguales=$(printf '%s\n' "$s" | grep -c "visto, huella $HUELLA_K31_INSERTA\$")
        if [ $r = 0 ] && [ "$dma" -ge 1 ] && [ "$tarde" = 0 ]; then
            bien "$n: ve el disco y lee la pista 0 por DMA ($dma DMA del disco), y deja de buscarlo"
        else mal "$n: no ve el disco o no lo lee ($dma DMA del disco, $tarde pasos tras los 5 s; código $r)" "$s"; fi
        if [ "$total" = 20 ] && [ $((3 * iguales)) -ge "$total" ]; then
            bien "$n: sigue en la pantalla de \"inserta un disco\", la de FS-UAE ($iguales de $total cuadros)"
        else mal "$n: la pantalla no es la de FS-UAE ($iguales de $total cuadros)" "$(printf '%s\n' "$s" | grep 'huella')"; fi
    done
else
    echo "  SALTA Kickstart 3.1 de A500: no está (CAJA_KICKSTART_A500 o $zip)"
fi
if [ -n "$aros" ]; then
    arranca "ROM de AROS" "$SERIE_AROS"
    for m in $MOTORES; do
        motor=$(opcion $m)
        n="ROM de AROS, ADF de datos${motor:+ ($motor)}"
        s=$(CAJA_AMIGA_TRAZA=df0 $CAJA --maquina --df0 "$t/datos.adf" $motor --segundos 46 --huellas "$(seq -s, 1200 5 2195)" 2>&1); r=$?
        dma=$(printf '%s\n' "$s" | grep -c 'DMA del disco acabado (')
        iguales=$(printf '%s\n' "$s" | grep -c "visto, huella $HUELLA_AROS_DATOS\$")
        if [ $r = 0 ] && [ "$dma" -ge 1 ] && [ "$iguales" -ge 15 ]; then
            bien "$n: lo lee por DMA ($dma DMA del disco) y su pantalla es la de FS-UAE ($iguales de 200 cuadros)"
        else mal "$n: no lo lee o la pantalla no es la de FS-UAE ($dma DMA, $iguales de 200 cuadros; código $r)" "$s"; fi
    done
else
    echo "  SALTA ROM de AROS: no está en la caché (la baja tools/rom_aros.sh; aquí no se baja nada)"
fi

rm -f "$t/arranque.adf" "$t/datos.adf" "$t/serie.txt" "$t/kick.rom"
rmdir "$t"
exit $fallos
