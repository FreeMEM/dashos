#!/bin/sh
# La caja Amiga en Linux (docs/CAJA_LINUX_LOOP.md): sus pruebas, con las dos cajas (make -C caja linux linux-x86): la
# de x86-64, nativa si el PC lo es, y la de AArch64, con qemu-aarch64 si no lo es. Escribe "BIEN" o "MAL" por cada una
# y acaba con el número de fallos.
cd "$(dirname "$0")" || exit 1
AQUI=$(pwd)
fallos=0
# Sin el escritorio de quien la lanza: con su distribución de teclado (una española), cx.exe daba otra cosa. Las que
# abren ventanas llevan su compositor de mentira.
unset WAYLAND_DISPLAY

comprueba() {   # nombre, código esperado, salida, código, texto que tiene que salir
    if [ "$4" = "$2" ] && printf '%s\n' "$3" | grep -qF -- "$5"; then
        echo "  BIEN $1"
    else
        echo "  MAL  $1 (código $4, esperado $2)"; printf '%s\n' "$3" | sed 's/^/      /'
        fallos=$((fallos + 1))
    fi
}

prueba() {   # cómo lanzar la caja
    echo "$*"
    t=$(mktemp -d) || exit 1
    s=$(cd "$t" && CAJA_AMIGA_SYS="$t/sys" "$@" "$AQUI/../pruebas68k/saludo.exe" 2>&1); r=$?
    comprueba "saludo.exe (m68k-amigaos-gcc, por la dos.library)" 0 "$s" $r "Write() en Output(): bien"
    s=$(cd "$t" && mkdir -p sub && echo hola > hola.txt && CAJA_AMIGA_SYS="$t/sys" "$@" "$AQUI/cajones.exe" 2>&1); r=$?
    comprueba "cajones.exe: crear, escribir, renombrar y borrar" 0 "$s" $r "crear, escribir, renombrar y borrar: bien"
    comprueba "cajones.exe: el cajón actual es el de Linux" 0 "$s" $r "cajon actual: Linux:${t#/}"
    comprueba "cajones.exe: lista el cajón" 0 "$s" $r "fichero      5 hola.txt"
    s=$(cd "$t" && printf 'hola, caja\nañoranza\n' | CAJA_AMIGA_SYS="$t/sys" "$@" "$AQUI/consola.exe" 2>&1); r=$?
    comprueba "consola.exe: lee la entrada estándar (UTF-8 a Latin-1 y vuelta)" 0 "$s" $r "AÑORANZA"
    comprueba "consola.exe: cuenta los bytes en Latin-1" 0 "$s" $r "20 bytes leidos"
    s=$(cd "$t" && { CAJA_AMIGA_SYS="$t/sys" "$@" "$AQUI/consola.exe" espera & p=$!; sleep 2; kill -INT $p; wait $p; } 2>&1); r=$?
    comprueba "consola.exe espera: Ctrl-C llega como SIGBREAKF_CTRL_C" 5 "$s" $r "***Break"
    # Sin servidor de sonido, callada: el CMD_WRITE de AHI acaba igual, al ritmo del reloj (antes no volvía nunca).
    s=$(cd "$t" && env -u PULSE_SERVER XDG_RUNTIME_DIR="$t" CAJA_AMIGA_SYS="$t/sys" timeout 20 "$@" "$AQUI/../pruebas68k/tono.exe" 2>&1); r=$?
    comprueba "tono.exe sin servidor de sonido: el CMD_WRITE de 1 s acaba" 0 "$s" $r "tono: CMD_WRITE de 1 s: 0"
    mkdir -p "$t/con espacio" && printf 'texto con ñ\n' > "$t/con espacio/año.txt"
    s=$(cd / && CAJA_AMIGA_SYS="$t/sys" "$@" "$AQUI/tipo.exe" "$t/con espacio/año.txt" 2>&1); r=$?
    comprueba "tipo.exe: una ruta absoluta de Linux pasa a Linux:, con comillas" 0 "$s" $r "args: [\"Linux:${t#/}/con espacio/año.txt\"]"
    comprueba "tipo.exe: el texto UTF-8 del fichero sale tal cual" 0 "$s" $r "texto con ñ"
    # Los nombres, sin distinguir mayúsculas de minúsculas, como en un disco del Amiga.
    s=$(cd "$t" && CAJA_AMIGA_SYS="$t/sys" "$@" "$AQUI/tipo.exe" "Linux:${t#/}/CON ESPACIO/AÑO.TXT" 2>&1); r=$?
    comprueba "tipo.exe: otras mayúsculas en el camino, el mismo fichero" 0 "$s" $r "texto con ñ"
    s=$(cd "$t" && CAJA_AMIGA_SYS="$t/sys" "$@" "$AQUI/tipo.exe" /no/existe 2>&1); r=$?
    comprueba "tipo.exe: lo que no existe en Linux queda como está" 10 "$s" $r "object not found"
    # Pruebas del oráculo: la salida de FS-UAE con el Kickstart (tools/emu_run.py de Dash), guardada en *.esperado.
    # Sin la guardia de ficheros (CAJA_AMIGA_PROTEGER=no): en un Amiga no la hay.
    # ramlib2.exe abre manual.library de LIBS: (el SYS de la prueba).
    mkdir -p "$t/sys/Libs" && cp "$AQUI/../pruebas68k/manual.library" "$t/sys/Libs/"
    # sistema.exe y guion.exe lanzan eco.exe del cajón de la prueba.
    cp "$AQUI/../pruebas68k/eco.exe" "$t/"
    for p in dosasl patron formato supervisor icono dos2 imagen ramlib2 dos3 cx fuente2 notify escala sistema clase guion notas enlace paquete cx2 dos4 ganchos fpu040; do
        s=$(cd "$t" && CAJA_AMIGA_PROTEGER=no CAJA_AMIGA_SYS="$t/sys" "$@" "$AQUI/../pruebas68k/$p.exe" 2>&1); r=$?
        if [ $r = 0 ] && [ "$s" = "$(cat "$AQUI/$p.esperado")" ]; then echo "  BIEN $p.exe: como el oráculo"
        else echo "  MAL  $p.exe (código $r): no es como el oráculo"; printf '%s\n' "$s" | diff "$AQUI/$p.esperado" - | sed 's/^/      /'
            fallos=$((fallos + 1)); fi
    done
    # Las del oráculo que abren ventanas, con el compositor de Wayland de mentira (sin tocar el escritorio).
    for p in gfx2 intui2 capa2 clip gadget video generico activa; do
        (cd "$t" && exec timeout 60 python3 "$AQUI/compositor_falso.py" wl.sock "$p.png" esperar:50 > "comp-$p.txt" 2>&1) &
        cp=$!
        sleep 0.5
        s=$(cd "$t" && XDG_RUNTIME_DIR=. WAYLAND_DISPLAY=wl.sock CAJA_AMIGA_PROTEGER=no CAJA_AMIGA_SYS="$t/sys" timeout 60 "$@" "$AQUI/../pruebas68k/$p.exe" 2>&1); r=$?
        kill $cp 2>/dev/null
        rm -f "$t/wl.sock"
        if [ $r = 0 ] && [ "$s" = "$(cat "$AQUI/$p.esperado")" ]; then echo "  BIEN $p.exe: como el oráculo"
        else echo "  MAL  $p.exe (código $r): no es como el oráculo"; printf '%s\n' "$s" | diff "$AQUI/$p.esperado" - | sed 's/^/      /'
            fallos=$((fallos + 1)); fi
    done
    # La red (bsdsocket sobre zócalos de Linux), contra servidor_red.py en 127.0.0.1: sin oráculo (el Amiga de FS-UAE
    # no tiene red); red2.esperado, escrito a mano. P, un puerto libre (P+1 escucha la caja, P+2 nadie).
    # (Con P, P+1 y P+2 libres a la vez: si otro programa tenía P+2 abierto, "un puerto cerrado" ya no lo estaba.)
    P=$(python3 -c '
import socket, random
for _ in range(200):
    p = random.randint(20000, 60000)
    try:
        ss = [socket.socket() for _ in range(3)]
        for k, x in enumerate(ss):
            x.bind(("127.0.0.1", p + k))
        print(p)
        break
    except OSError:
        pass
    finally:
        for x in ss:
            x.close()
')
    python3 "$AQUI/servidor_red.py" "$P" > "$t/servidor_red.txt" 2>&1 & srv=$!
    i=0; while [ $i -lt 50 ] && ! grep -q listo "$t/servidor_red.txt" 2>/dev/null; do sleep 0.1; i=$((i + 1)); done
    s=$(cd "$t" && CAJA_AMIGA_SYS="$t/sys" "$@" "$AQUI/../pruebas68k/red2.exe" "$P" 2>&1 | sed "s/:$P\$/:P/"); r=$?
    kill $srv 2>/dev/null; wait $srv 2>/dev/null
    if [ "$s" = "$(cat "$AQUI/red2.esperado")" ]; then echo "  BIEN red2.exe: TCP, UDP, escuchar y aceptar"
    else echo "  MAL  red2.exe: no es lo esperado"; printf '%s\n' "$s" | diff "$AQUI/red2.esperado" - | sed 's/^/      /'
        fallos=$((fallos + 1)); fi
    # El sonido, por el servidor del escritorio (PipeWire o PulseAudio): tono.exe (un segundo de 440 Hz por
    # ahi.device) en una salida nula de prueba, que se graba y se quita al acabar. Sin servidor, se salta.
    if command -v pactl >/dev/null && command -v parecord >/dev/null && pactl info >/dev/null 2>&1; then
        nula=caja_prueba_$$
        m=$(pactl load-module module-null-sink sink_name=$nula 2>/dev/null)
        # parecord solo escribe todo lo grabado si acaba solo (parado con una señal, se queda en sus primeros 64 KB).
        timeout 5 parecord --raw --device=$nula.monitor --format=s16le --rate=48000 --channels=2 "$t/tono.raw" & rec=$!
        sleep 0.5
        s=$(cd "$t" && CAJA_AMIGA_SONIDO=$nula "$@" "$AQUI/../pruebas68k/tono.exe" 2>&1); r=$?
        wait $rec 2>/dev/null
        [ -n "$m" ] && pactl unload-module "$m"
        s="$s
$(python3 "$AQUI/medir_tono.py" "$t/tono.raw")"
        comprueba "tono.exe: suena por el servidor de sonido, un segundo de 440 Hz sin huecos" 0 "$s" $r "huecos: bien"
    else
        echo "  SALTA tono.exe: no hay servidor de sonido"
    fi
    # El arranque (S:Caja-Startup del SYS: de la caja, por Execute antes del programa, como la Startup-Sequence), y
    # CAJA_AMIGA_SIN_ARRANQUE=1, que se lo salta.
    a=$(mktemp -d) && mkdir -p "$a/sys/S" && cp "$AQUI/../pruebas68k/eco.exe" "$a/" \
        && printf '; prueba\neco.exe desde el arranque\n' > "$a/sys/S/Caja-Startup"
    s=$(cd "$a" && CAJA_AMIGA_SYS="$a/sys" "$@" "$AQUI/../pruebas68k/saludo.exe" 2>&1); r=$?
    comprueba "arranque: S:Caja-Startup corre antes del programa" 0 "$s" $r "eco: GetArgStr 17 [desde el arranque]"
    s=$(cd "$a" && CAJA_AMIGA_SIN_ARRANQUE=1 CAJA_AMIGA_SYS="$a/sys" "$@" "$AQUI/../pruebas68k/saludo.exe" 2>&1); r=$?
    if printf '%s\n' "$s" | grep -q "desde el arranque"; then r=99; fi
    comprueba "arranque: CAJA_AMIGA_SIN_ARRANQUE=1 se lo salta" 0 "$s" $r "Write() en Output(): bien"
    rm -r -- "$a"
    # Con la guardia y sin terminal a quien preguntar: borrar un icono que ya estaba se niega.
    s=$(cd "$t" && CAJA_AMIGA_SYS="$t/sys" setsid "$@" "$AQUI/../pruebas68k/icono.exe" < /dev/null 2>&1); r=$?
    comprueba "icono.exe con la guardia y sin terminal: no borra el icono" 0 "$s" $r "DeleteDiskObject: 0"
    rm -f "$t/prueba_icono.info"
    # Hostil: el programa sale de su memoria; cae el programa (una excepción del 68k), no la caja.
    for m in salta lee escribe pila cero; do
        s=$(cd "$t" && CAJA_AMIGA_SYS="$t/sys" "$@" "$AQUI/../pruebas68k/perdido.exe" $m 2>&1); r=$?
        if printf '%s\n' "$s" | grep -q "MAL: sigue"; then r=99; fi
        comprueba "perdido.exe $m: sale de su memoria y cae el programa" 3 "$s" $r "el programa acabó por la excepción del 68k"
    done
    # El ratón, con el compositor de Wayland de mentira (compositor_falso.py; sin tocar el escritorio): un clic en el
    # gadget de cerrar de ventana.exe le llega como IDCMP_CLOSEWINDOW. El socket, relativo (la ruta de $t es larga).
    mkdir -p "$t/sys" && echo "hola" > "$t/sys/LEEME.txt"
    (cd "$t" && timeout 60 python3 "$AQUI/compositor_falso.py" wl.sock ventana.png esperar:0.5 mover:100,80 clic:6,5 > comp.txt 2>&1 &)
    sleep 0.5
    s=$(cd "$t" && XDG_RUNTIME_DIR=. WAYLAND_DISPLAY=wl.sock CAJA_AMIGA_SYS="$t/sys" timeout 60 "$@" -v "$AQUI/../pruebas68k/ventana.exe" 2>&1); r=$?
    comprueba "ventana.exe: un clic de ratón en su gadget de cerrar la cierra" 0 "$s" $r "IDCMP_CLOSEWINDOW recibido"
    rm -f "$t/wl.sock"
    # La cadena de entrada de input.device: un manejador de prioridad 51 ve el clic y el movimiento (con su is_Data) y
    # se come el clic, que no llega a la ventana (sin oráculo: en FS-UAE no hay quien haga el clic).
    (cd "$t" && exec timeout 60 python3 "$AQUI/compositor_falso.py" wl.sock manejador.png esperar:0.5 mover:60,50 mover:80,60 clic:100,70 mover:120,80 > comp-manejador.txt 2>&1) &
    cp=$!
    sleep 0.5
    s=$(cd "$t" && XDG_RUNTIME_DIR=. WAYLAND_DISPLAY=wl.sock CAJA_AMIGA_SYS="$t/sys" timeout 60 "$@" "$AQUI/../pruebas68k/manejador.exe" 2>&1); r=$?
    kill $cp 2>/dev/null
    rm -f "$t/wl.sock"
    comprueba "manejador.exe: el manejador de input.device ve el clic y el movimiento" 0 "$s" $r "vio 2 botones, 1 movimientos y 0 teclas; is_Data bien 1"
    comprueba "manejador.exe: el botón izquierdo, al pulsar y al soltar" 0 "$s" $r "código 68, calificador C000"
    comprueba "manejador.exe: el clic que se comió no llega a la ventana; el movimiento, sí" 0 "$s" $r "0 IDCMP_MOUSEBUTTONS (el manejador se los comió), IDCMP_MOUSEMOVE 1"
    s=$(cd "$t" && "$@" no-existe.exe 2>&1); r=$?
    comprueba "un programa que no está" 2 "$s" $r "no se puede leer"
    s=$(cd "$t" && "$@" "$AQUI/../pruebas68k/sistema.s" 2>&1); r=$?
    comprueba "algo que no es un ejecutable de AmigaOS" 2 "$s" $r "no es un ejecutable de AmigaOS"
    rm -rf "$t"
}

case "$(uname -m)" in
    x86_64) X86="" ; A64="qemu-aarch64" ;;
    aarch64) X86="qemu-x86_64" ; A64="" ;;
    *) X86="qemu-x86_64" ; A64="qemu-aarch64" ;;
esac
# SOLO=x86, SOLO=arm o SOLO=maquina: una de las tres partes (para lanzarlas a la vez).
toca() { [ -z "${SOLO:-}" ] || [ "$SOLO" = "$1" ]; }
toca x86 && [ -x ../build-linux-x86/caja-amiga ] && prueba $X86 "$AQUI/../build-linux-x86/caja-amiga"
toca arm && [ -x ../build-linux/caja-amiga ] && prueba $A64 "$AQUI/../build-linux/caja-amiga"
# M1: la máquina entera, solo en la de x86-64 (maquina.sh).
toca maquina && [ -x ../build-linux-x86/caja-amiga ] && { sh "$AQUI/maquina.sh" $X86 "$AQUI/../build-linux-x86/caja-amiga"; fallos=$((fallos + $?)); }
echo "fallos: $fallos"
exit $fallos
