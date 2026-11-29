#!/bin/sh
# M3 (docs/CHIPS_LOOP.md): baja la ROM libre de AROS para el Amiga 68k a una caché fuera de git y comprueba su huella.
# La usa la máquina entera (caja-amiga --maquina sin ROM) cuando no hay Kickstart. Nunca va en git (AGENTS.md, regla 2);
# su código no se lee (regla 1): solo se ejecuta.
#
#   tools/rom_aros.sh            baja lo que falte y lo comprueba todo; dice dónde está
#   tools/rom_aros.sh --mirar    solo comprueba lo que hay (no baja nada); 1 si falta o no cuadra
#
# La caché: $DASHOS_ROM_AROS, o ~/.cache/dashos-rom-aros (compartida por todos los worktrees). Dos ficheros, como los
# reparte AROS (y como los pide FS-UAE: kickstart_file y kickstart_ext_file):
#   aros-rom.bin  512 KB, la ROM principal, en $F80000
#   aros-ext.bin  512 KB, la ROM de extensión, en $E00000
#
# Qué ROM es: la compilación de AROS del 13.10.2026 (exec 51.10, "Version Git e46ecb2e00"), para amiga-m68k. AROS no
# publica versiones fijas de la ROM de 68k: solo compilaciones de cada noche, que en SourceForge duran unos días
# (aros.sourceforge.io/nightly1.html, nightly2/AAAAMMDD/Binaries/AROS-AAAAMMDD-amiga-m68k-boot-floppy.lha). Por eso se
# baja la que trae Amiberry en su repositorio, fijada por commit (la versión 8.5.0): esa URL no cambia. Solo se bajan
# los dos binarios de AROS; del repositorio de Amiberry no se lee nada más. Si cambiaran los bytes, la huella falla.
#
# Licencia: AROS Public License 1.1 (APL, basada en la MPL), https://aros.sourceforge.io/license.html. Se puede
# repartir el binario; hay que decir dónde está su código fuente:
#   https://github.com/aros-development-team/AROS, commit e46ecb2e00aca13c2ce28d31463868467a6ff85c (2026-10-13).
set -eu

DESTINO=${DASHOS_ROM_AROS:-$HOME/.cache/dashos-rom-aros}
ORIGEN=https://raw.githubusercontent.com/BlitterStudio/amiberry/2a622d2674c4114d3600c4cda004c857d4878bdf/roms
FUENTE="https://github.com/aros-development-team/AROS (commit e46ecb2e00aca13c2ce28d31463868467a6ff85c, 2026-10-13)"

# fichero huella
FICHEROS="aros-rom.bin 5de61cb512f15dee5a144a0d95d23ca1cda8a85502dd3163a3a46879347031fb
aros-ext.bin 29f8e1ffa0a72c14e1fa0c4bc61c491dc4cefb696016ff4b2640d80895cbedbe"

mirar=0
[ "${1:-}" = --mirar ] && mirar=1

huella() { sha256sum "$1" | cut -d' ' -f1; }

fallos=0
echo "$FICHEROS" | while read -r f h; do
    if [ ! -f "$DESTINO/$f" ]; then
        if [ $mirar = 1 ]; then
            echo "rom_aros: falta $DESTINO/$f (tools/rom_aros.sh la baja)" >&2
            exit 1
        fi
        mkdir -p "$DESTINO"
        echo "rom_aros: bajando $f de $ORIGEN" >&2
        if ! curl -fsSL --retry 2 -o "$DESTINO/$f.bajando" "$ORIGEN/$f"; then
            rm -f "$DESTINO/$f.bajando"
            echo "rom_aros: no se pudo bajar $ORIGEN/$f" >&2
            exit 1
        fi
        visto=$(huella "$DESTINO/$f.bajando")
        if [ "$visto" != "$h" ]; then
            rm -f "$DESTINO/$f.bajando"
            echo "rom_aros: $f no tiene la huella esperada" >&2
            echo "  esperada: $h" >&2
            echo "  bajada:   $visto" >&2
            exit 1
        fi
        mv "$DESTINO/$f.bajando" "$DESTINO/$f"
    fi
    visto=$(huella "$DESTINO/$f")
    if [ "$visto" != "$h" ]; then
        echo "rom_aros: $DESTINO/$f no tiene la huella esperada ($visto, y debería ser $h); bórrala y vuelve a bajarla" >&2
        exit 1
    fi
done || fallos=1
[ $fallos = 0 ] || exit 1

if [ $mirar = 0 ]; then
    cat > "$DESTINO/LEEME" <<EOF
La ROM libre de AROS para el Amiga 68k (DashOS, tools/rom_aros.sh). No va en git.
  aros-rom.bin  la ROM principal, en \$F80000
  aros-ext.bin  la ROM de extensión, en \$E00000
Compilación del 13.10.2026 (exec 51.10), bajada de $ORIGEN.
Licencia: AROS Public License, https://aros.sourceforge.io/license.html
Código fuente: $FUENTE
EOF
fi
echo "$DESTINO"
