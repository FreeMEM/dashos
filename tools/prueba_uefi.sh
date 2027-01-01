#!/usr/bin/env bash
# DashOS: arranca un programa de UEFI en QEMU `virt` con el firmware EDK2 y comprueba la salida del puerto serie.
#
#   tools/prueba_uefi.sh <programa.efi> <fichero de esperados> [segundos]
#
# El programa va como EFI/BOOT/BOOTAA64.EFI en un disco FAT (el directorio que QEMU presenta como disco), que EDK2
# arranca solo. Mismo formato de esperados que prueba_qemu.sh: líneas en orden, "~" en cualquier sitio, "#" ignoradas.
#
# Con ARQ=x86_64 (S30, X1), en QEMU q35 con OVMF, como EFI/BOOT/BOOTX64.EFI, con una copia de las variables de OVMF.
# Con ACCEL_X86=kvm y CPU_X86=host (X10), con KVM en vez de TCG.
set -u
EFI=$1
ESPERADOS=$2
SEGUNDOS=${3:-30}
ARQ=${ARQ:-aarch64}
FIRMWARE=${EDK2:-/usr/share/edk2/aarch64/QEMU_EFI.fd}
DISCO=$(mktemp -d)
mkdir -p "$DISCO/EFI/BOOT"
if [ "$ARQ" = x86_64 ]; then
    cp "$EFI" "$DISCO/EFI/BOOT/BOOTX64.EFI"
else
    cp "$EFI" "$DISCO/EFI/BOOT/BOOTAA64.EFI"
fi
# S32: con VIVO_IMG, el sistema en vivo junto al cargador, como en el pendrive (EFI/DashOS/VIVO.IMG).
if [ -n "${VIVO_IMG:-}" ]; then
    mkdir -p "$DISCO/EFI/DashOS"
    cp "$VIVO_IMG" "$DISCO/EFI/DashOS/VIVO.IMG"
    # Y con VIVO_EXTRA (rutas separadas por espacios), esos ficheros a su lado, con su nombre: SINMANOS.TXT,
    # DOMINIO.BZI, DOMINIO.CPI, ARRANQUE.PI (`tools/prueba_instalador_arm.py`).
    for f in ${VIVO_EXTRA:-}; do
        cp "$f" "$DISCO/EFI/DashOS/"
    done
fi
SALIDA=$(mktemp)
# GIC=2 por ahora (el kernel maneja el GICv2 desde U3); con GIC=3, el de los portátiles con Snapdragon y las placas de
# servidor (los Mac usan el AIC de Apple). acpi=off: así EDK2 da el árbol de dispositivos (como U-Boot en los Mac).
# Los portátiles dan ACPI: queda para después. CPU=cortex-a76 (linux-apps-grandes): la de la Pi 5 (ARMv8.2), que piden
# algunos programas de Linux (Blender 5 se compila para ARMv8.2-A con LSE, dotprod y fp16); la de serie, la de la Pi 4.
MONITOR=$SALIDA.mon
# El segundo monitor es para que QEMU no se duerma con las contestaciones de los discos sin entregar.
DESPERTAR=$SALIDA.despertar
if [ "$ARQ" = x86_64 ]; then
    OVMF=${OVMF:-/usr/share/edk2/x64/OVMF_CODE.4m.fd}
    VARS=$SALIDA.vars
    cp "${OVMF_VARS:-/usr/share/edk2/x64/OVMF_VARS.4m.fd}" "$VARS"
    # X10: con ACCEL_X86=kvm, KVM (y CPU_X86=host): así se prueba el hipervisor de verdad (AMD-V o VT-x anidados).
    timeout "$SEGUNDOS" qemu-system-x86_64 -monitor unix:"$MONITOR",server,nowait -monitor unix:"$DESPERTAR",server,nowait -M q35${MAQUINA:+,$MAQUINA} ${ACCEL_X86:+-accel $ACCEL_X86} -cpu ${CPU_X86:-max} -smp 4 -m 2G \
        -drive if=pflash,format=raw,readonly=on,file="$OVMF" -drive if=pflash,format=raw,file="$VARS" \
        -drive file=fat:rw:"$DISCO",format=raw,if=virtio \
        -display none -serial file:"$SALIDA" -net none ${QEMU_EXTRA:-} >/dev/null 2>&1 &
else
    timeout "$SEGUNDOS" qemu-system-aarch64 -monitor unix:"$MONITOR",server,nowait -monitor unix:"$DESPERTAR",server,nowait -M virt,gic-version=${GIC:-2},acpi=${ACPI:-off}${MAQUINA:+,$MAQUINA} -cpu ${CPU:-cortex-a72} -smp 4 -m ${MEMORIA:-2G} \
        -bios "$FIRMWARE" -drive file=fat:rw:"$DISCO",format=raw,if=virtio \
        -display none -serial file:"$SALIDA" -net none ${QEMU_EXTRA:-} >/dev/null 2>&1 &
fi
QEMU=$!
python3 -I "$(dirname "$0")/despertar_qemu.py" "$DESPERTAR" &
# Con TECLAS=1, una "a" y un movimiento del ratón (10, 5) cada medio segundo desde el segundo 3 (U6: el xHCI). Desde
# el paso 15 también un clic (W8): el cursor del compositor, que empieza en (0, 0), ya está en (150, 75), sobre la
# ventana de prueba de arriba, que se lleva el teclado sin cambiar el orden de las ventanas.
# Ajustes sale cuando ya se está tecleando en otra ventana, así que no se lleva el teclado al salir (S8,
# docs/REVISION_LOOP.md). Cuando la salida serie dice que está en pantalla, el cursor va a la esquina y de ahí a
# (400, 130), donde solo está ella (junto a su título); un clic le da el teclado, el cursor sigue en (300, 300), y
# Super+Arriba la maximiza y Super+Abajo la devuelve.
# Cuando `guardian` pregunta por un permiso (U4), se contesta: a `pide`, sí; a otro, una "s" antes de tiempo, que no
# debe contar, y después no. S28: a `actualiza.exe` de la caja Amiga, "e" (solo esta vez) y luego "s" (siempre).
# Cuando `guardian` pone la pantalla de bloqueo (U3), se dejan de mandar esas teclas y se teclea una contraseña mala
# y la buena, con Intro tras cada una; al desbloquear, sigue lo de antes. Igual con la pantalla de entrada y, tras
# ella, con el bloqueo por tiempo: 3 s después de que `guardian` pida el aviso, nada hasta que bloquea.
# U6, el cambio rápido de usuario: tras entrar Ana, en las dos pantallas de bloqueo siguientes, Esc y otra persona
# (Carla, y luego otra vez Ana) con su contraseña. Con CAPTURA_CAMBIO=fichero.ppm, la primera de esas dos pantallas
# (fichero.ppm) y la de "Cambiar de usuario" con el nombre ya puesto (fichero.nombre.ppm).
# U6, paso 2: con CAPTURA_U6=prefijo, la pantalla con la ventana de `cambio` de Ana delante (prefijo.ana.ppm) y la de la
# sesión de Carla, con Ana detrás (prefijo.carla.ppm): ahí no tiene que estar (lo mira `tools/captura_cambio.py`).
# Con REINICIO=fichero (make arranque-virt): cuando ya salió todo lo esperado, el guion pulsa Reiniciar en el menú de
# apagado del panel (decisión del usuario del 2026-11-13) y se espera a que la máquina vuelva a arrancar (otro "DashOS en
# marcha") y a las líneas de ese fichero, en orden. La señal para el guion es un fichero junto a la salida.
export REINICIO_SENAL="${REINICIO:+$SALIDA.reiniciar}"
if [ -n "${TECLAS:-}" ]; then
    ESPERADOS_GUION="$ESPERADOS" python3 -I - "$MONITOR" "$SEGUNDOS" "$SALIDA" "${CAPTURA_PREGUNTA:-}" "${DIAG_REGISTROS:-}" "${CAPTURA_SELECTOR:-}" "${CAPTURA_CENTRO:-}" <<'PY' >/dev/null 2>"${GUION_ERRORES:-/dev/null}" &
import os, shutil, socket, sys, time
ruta, total, serie, captura_pregunta, diag_registros, captura_selector, captura_centro = sys.argv[1], float(sys.argv[2]), sys.argv[3], sys.argv[4], sys.argv[5], sys.argv[6], sys.argv[7]
diag_hecho = False

def preguntar_monitor(orden):
    s = socket.socket(socket.AF_UNIX)
    s.connect(ruta)
    s.settimeout(1.0)
    s.sendall(orden.encode() + b"\n")
    datos = b""
    try:
        while True:
            t = s.recv(65536)
            if not t:
                break
            datos += t
    except OSError:
        pass
    s.close()
    return datos.decode(errors="replace")
inicio = time.time()
time.sleep(3)
paso = 0
ajustes = False
bloqueo = 0

def teclear(texto):
    ordenes = []
    for ch in texto:
        if ch == " ":
            ordenes.append("sendkey spc")
        elif ch.isupper():
            ordenes.append("sendkey shift-" + ch.lower())
        else:
            ordenes.append("sendkey " + ch)
    ordenes.append("sendkey ret")
    mandar(*ordenes, pausa=0.15)

TRAZA = os.environ.get("GUION_TRAZA")

# guion-panel: mientras `guardian` pregunta algo (una pregunta de permisos, una tanda de administrador, el código de
# recuperación, el cambio de contraseña), ningún paso del guion teclea ni pulsa: su ventana va encima y tiene el teclado,
# y lo que mandara otro paso le llegaría a ella (una "s" de "avisa" contestaría que sí) o abriría algo encima (el panel
# con Super+A se llevó el teclado y la tanda se contestó que no). Solo los pasos que le contestan (`contestando`), y esos,
# cuando su ventana ya tiene el teclado. Con la sesión bloqueada no cuenta: lo de guardian que haya queda detrás.
contestando = False

def bloqueada(t):
    b = max(t.rfind("[guardian] sesión bloqueada"), t.rfind("pantalla de bloqueo pintada"), t.rfind("pantalla de entrada pintada"))
    return b > max(t.rfind("[guardian] desbloqueado"), t.rfind("[guardian] entra "))

def guardian_pendiente(t):
    return not bloqueada(t) and (t.count("[guardian] pregunta en pantalla: ") > t.count("El usuario dice ") or ventana_de_guardian(t))

# S53: las teclas de las preguntas de `guardian`, las de sus palabras en el idioma en que las enseña: el último que dijo
# ("[guardian] idioma: X", que dice al cambiar, antes de pintar la pregunta) o, sin ninguno, el de serie (inglés). En
# inglés, Mayús+Y "Yes", Mayús+A "Always" y O "Only this time"; en castellano, Mayús+S "Sí" y "Siempre" y E "Esta vez". N
# y D, en los dos. Antes de que entre Ana, las preguntas salen en inglés (nadie delante, o Carla).
def teclas_guardian(t):
    import re
    idiomas = re.findall(r"\[guardian\] idioma: (\S+)", t)
    es = bool(idiomas) and idiomas[-1] == "español"
    return {"si": "shift-s" if es else "shift-y", "siempre": "shift-s" if es else "shift-a", "esta_vez": "e" if es else "o", "no": "n", "detalles": "d"}

GUARDIAN_EN_PANTALLA = ("[guardian] pregunta en pantalla: ", "[guardian] tanda en pantalla: ", "[guardian] confirmación en pantalla: ",
                        "[guardian] código de recuperación en pantalla: ", "[guardian] cambio de contraseña en pantalla: ")

def guardian_con_teclado(t):
    # Lo último que dijo `guardian` del teclado tras sacar su última ventana (lo dice siempre detrás de esa línea).
    desde = max(t.rfind(x) for x in GUARDIAN_EN_PANTALLA)
    if desde < 0:
        return False
    return t.rfind("[guardian] ventana del sistema: tiene el teclado") > max(desde, t.rfind("[guardian] ventana del sistema: pierde el teclado"))

def esperar_teclado_guardian(plazo=10):
    fin = time.time() + plazo
    while time.time() < fin:
        if guardian_con_teclado(open(serie, errors="replace").read()):
            return True
        time.sleep(0.1)
    return False

# guion-firme: la ventana que tiene el teclado, según la barra de DashOS (nombra la ventana con el teclado cada vez que
# cambia: la última que nombró; "" si aún ninguna). Las capas (las de `guardian`, el panel) no la cambian.
def teclado_en(t):
    i = t.rfind("[barra] título: ")
    if i < 0:
        return ""
    j = t.find("\n", i)
    return t[i + len("[barra] título: "):j if j >= 0 else len(t)].strip()

# guion-firme: un paso que escribe en una ventana durante varias vueltas (el selector del hostil) la pone aquí, con su
# título; mientras, lo de fondo (el clic y la "a" de cada vuelta) no se manda: le llegaría a ella, a media secuencia.
escribiendo = None

# S53, fase 3: el título del centro de control en la barra. El inglés es el idioma de serie, y el centro arranca antes
# de que entre nadie (sin el castellano de Ana): sale "Settings". Con el castellano, "Ajustes" (hasta el 2026-12-10,
# "Centro de control", como una de sus categorías). La ventana de prueba del kit se llama "Ajustes del kit".
TITULOS_CENTRO = ("Ajustes", "Settings")


def mandar(*ordenes, pausa=0.0, para=None):
    # guion-firme: con `para` (el título de una ventana), las teclas solo salen si la barra dice que esa ventana tiene el
    # teclado; si no, se retienen (otra ventana que salió encima, o un clic de otro paso, se lo llevó: le llegarían a
    # ella, como el Intro del selector que acabó en el campo de Ajustes, "Nombre guardado"). El paso lo ve (devuelve
    # False) y trae su ventana delante antes de repetir.
    # `para` puede ser una tupla: el título en cada idioma (S53: el centro, sin sesión, ya sale en inglés).
    if para is not None and not contestando and any(o.startswith("sendkey ") for o in ordenes):
        quien = teclado_en(open(serie, errors="replace").read())
        if quien not in (para if isinstance(para, tuple) else (para,)):
            retenidas = [o for o in ordenes if o.startswith("sendkey ")]
            ordenes = tuple(o for o in ordenes if not o.startswith("sendkey "))
            if TRAZA:
                try:
                    with open(TRAZA, "a") as f:
                        f.write("%.2f %d RETENIDO (el teclado lo tiene %r, no %r): %s\n" % (time.time(), os.path.getsize(serie), quien, para, " | ".join(retenidas)))
                except OSError:
                    pass
            if ordenes:
                mandar(*ordenes, pausa=pausa)
            return False
    if not contestando and any(o.startswith("sendkey ") or (o.startswith("mouse_button ") and o != "mouse_button 0") for o in ordenes) \
            and guardian_pendiente(open(serie, errors="replace").read()):
        retenidas = [o for o in ordenes if o.startswith("sendkey ") or o.startswith("mouse_button ")]
        ordenes = tuple(o for o in ordenes if o not in retenidas)
        if TRAZA:
            try:
                with open(TRAZA, "a") as f:
                    f.write("%.2f %d RETENIDO (guardian pregunta): %s\n" % (time.time(), os.path.getsize(serie), " | ".join(retenidas)))
            except OSError:
                pass
        if not ordenes:
            return False
    if TRAZA:
        # Con GUION_TRAZA=fichero: cada envío, con la hora y el largo de la salida serie en ese momento (para ponerlo
        # junto a lo que dijo el sistema).
        try:
            with open(TRAZA, "a") as f:
                f.write("%.2f %d %s\n" % (time.time(), os.path.getsize(serie), " | ".join(ordenes)))
        except OSError:
            pass
    s = socket.socket(socket.AF_UNIX)
    s.connect(ruta)
    for o in ordenes:
        s.sendall(o.encode() + b"\n")
        time.sleep(pausa)
    s.close()
    return True

def ir_a(x, y):
    # El cursor a (x, y) de la pantalla: primero a la esquina, y de ahí en pasos de 100 como mucho.
    mandar(*["mouse_move -100 -100"] * 12, pausa=0.05)
    pasos = []
    while x > 0 or y > 0:
        dx, dy = min(x, 100), min(y, 100)
        pasos.append(f"mouse_move {dx} {dy}")
        x, y = x - dx, y - dy
    mandar(*pasos, pausa=0.05)

def cerrar_amiga(x, y, m):
    # Dónde se pulsa para cerrar una ventana Amiga en (x, y) de la pantalla. Con la barra de DashOS (la caja dice
    # "con la barra de DashOS"), su botón de cerrar: encima de la ventana (40 de alto), a 4 + 16 del borde derecho
    # (`wayland/src/decoracion.rs`). Si no, el gadget de cerrar de intuition, arriba a la izquierda (20 x 11).
    if m and m.group(3):
        return (x + int(m.group(1)) * int(m.group(2) or 1) - 4 - 16, y - 20)
    return (x + 10, y + 5)

# guion-firme: lo que se ha dicho de la ventana del selector que está en pantalla (la última que sacó): su sitio, que
# dice el compositor, y lo de dentro (lista, campo, botones), que dice él. El compositor lo dice un poco después: antes,
# con lo que había hasta entonces, se usaba el sitio de la ventana de antes. Así, en `guarda`, el clic en "Guardar" de la
# segunda ventana cayó 224 px a la derecha, en el sitio de la primera (ya cerrada), y la prueba se quedó ahí.
def selector_aqui(t):
    i = t.rfind("[selector] ventana de ")
    if i < 0:
        return ""
    # El compositor puede decir dónde puso la ventana justo antes que el selector la anuncie (se vio en x86: el guion no
    # supo dónde hacer doble clic y usó el teclado). Si su línea va pegada antes, cuenta.
    c = t.rfind("[compositor] ventana de selector en", 0, i)
    if "[compositor] ventana de selector en" not in t[i:] and c >= 0 and i - c < 200:
        return t[c:]
    return t[i:]

# El alto de las filas de la lista de `quien` (selector, centro), como lo dice al decir dónde está; 56 si no lo dijo.
def fila_de(quien):
    import re
    m = re.findall(r"\[%s\] lista en \(\d+, \d+\), filas de (\d+)" % quien, texto)
    return int(m[-1]) if m else 56

selector_foco = 0.0
centro_sin_teclado = 0
selector_sitio = 0

def traer_selector(titulo, plazo=0.0):
    # guion-firme: si la ventana del selector (`titulo`: "Abrir", "Elegir carpeta") tiene el teclado, según la barra.
    # Si no, un clic en su cabecera (como mucho uno cada 1,5 s; alterna la derecha, que Ajustes no tapa, y la
    # izquierda, que no tapa el centro de control), que la trae delante y le da el teclado, y espera hasta `plazo` s a
    # que la barra lo diga. Sus teclas van con `para`: si entre medias otra se lo lleva, se retienen.
    global selector_foco, selector_sitio
    import re
    fin = time.time() + plazo
    while True:
        t = open(serie, errors="replace").read()
        if teclado_en(t) == titulo:
            return True
        vs = re.findall(r"\[compositor\] ventana de selector en \((\d+), (\d+)\)", selector_aqui(t))
        if vs and time.time() > selector_foco:
            selector_foco = time.time() + 1.5
            dx, dy = ((440, 20), (20, 30))[selector_sitio % 2]
            selector_sitio += 1
            ir_a(int(vs[-1][0]) + dx, int(vs[-1][1]) + dy)
            time.sleep(0.3)
            mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
        if time.time() >= fin:
            return False
        time.sleep(0.2)

menu = 0
preguntas = 0
selector = 0
entradas_antes = 0
menu_intentos = 0
menu_veces = 0
menu_marca = 0
menu_desde = 0
ajustes_intentos = 0
ajustes_desde = 0
menus_antes = 0
espera_carpeta = 0
centro = 0
panel = 0
barra = 0
dock_paso = 0
desde_dock = 0
avisos_paso = 0
reintento_avisos = 0
reintento_dock = 0
pos_dock = (0, 0)
wb = 0
wb_ventana = {}
ex = 0
# guion-esperas: lo que espera cada paso del explorador a lo suyo antes de rendirse. Eran 20 s, y con la máquina cargada
# no bastaban: el paso se rendía con la ventana abierta, y la "a" de fondo de cada vuelta, que vuelve entonces, le
# llegaba a ella ("busca aaaa..."): faltaban sus líneas de ahí en adelante ("por Tamano"). Solo cuesta cuando va lento.
ESPERA_EX = 45
ex_repetido = 0
ex_mov = {}
bloqueo_capturado = False
cambio = 0
captura_u6_hecha = 0
amiga = 0
amiga_desde = 0
v_amiga = None
dash_amiga = 0
dash_nativo = 0
dash_desde = 0
dash_intentos = 0
guardian_visto = 0.0
panel_desde = 0.0

def clave_de_ana(texto):
    # La contraseña de Ana ahora: el guion del Shell la cambia a "otra de Ana" y luego la devuelve (los pasos de
    # `claves_vistas`). Los bloqueos de `guardian` van a su ritmo y pueden caer en medio (tecla-pegada: el bloqueo por
    # tiempo salió entre los dos cambios y "clave de Ana" ya no valía; la sesión se quedó bloqueada).
    return "otra de Ana" if texto.count("[guardian] cambio de contraseña de Ana: cambiada") % 2 == 1 else "clave de Ana"

def ventana_de_guardian(texto):
    # Si hay en pantalla una ventana del sistema de `guardian` (una tanda de administrador del Shell, el código de
    # recuperación, el cambio de contraseña): cada una dice cuándo sale y cuándo se va. Van encima, con el teclado.
    return any(texto.count("[guardian] " + q + " en pantalla: ") > texto.count("[guardian] " + q + " de ")
               for q in ("tanda", "código de recuperación", "cambio de contraseña"))
dash_entradas = 0
dash_fila_n = 2
dash_subidas = 0
gt_amiga = 0
gt_dash = 0
ra_capturas = 0
gt_mirado = 0
gt_movida = 0
req_dash = 0
# El selector de ficheros desde un programa del disco (`Programs/guarda`): lo último de la prueba. Sus líneas esperadas
# (las que llevan alguna de estas marcas) y las demás, que tienen que haber salido antes de empezar.
MARCAS_GUARDA = ("[guarda]", "para guarda", "Programs/guarda", "[selector] guarda ", "el usuario guarda ", "informe.txt", "el nombre del campo",
                 # S10, Commodities: su atajo se pulsa tras guarda (abajo), así que guarda no las espera.
                 "[commodity-prueba]", "commodity Prueba se va")
# S10, Commodities: cuántas veces se pulsó Ctrl+Alt+K (una por cada "pulsa" de la prueba, hasta 6).
commodity_pulsadas = 0
guarda_paso = 0
guarda_desde = 0
guarda_mirado = 0
guarda_abiertos = 0
guarda_suyas, guarda_otras = [], []
if os.environ.get("ESPERADOS_GUION"):
    try:
        for l in open(os.environ["ESPERADOS_GUION"], errors="replace").read().splitlines():
            if l and not l.startswith("#"):
                l = l[1:] if l.startswith("~") else l
                (guarda_suyas if any(m in l for m in MARCAS_GUARDA) else guarda_otras).append(l)
    except OSError:
        pass
reinicio = 0
reinicio_hasta = 0
reinicio_abiertos = 0
reinicio_menus = 0

while time.time() - inicio < total:
    try:
        contestando = False
        texto = open(serie, errors="replace").read()
        # Con DISCO_MAL=origen:copia: si el comprobador ve mal la foto (A15), una copia del disco como está en ese momento,
        # con la máquina parada; al acabar la vuelta ya se habría reescrito lo que estaba mal.
        if os.environ.get("DISCO_MAL") and "[comprobador] A15 la foto: MAL" in texto:
            origen, copia = os.environ.pop("DISCO_MAL").split(":")
            mandar("stop")
            shutil.copyfile(origen, copia)
            mandar("cont")
        # Con ESTADO_GUION=fichero: el estado del guion cada 2 s (para ver en qué paso se queda).
        if os.environ.get("ESTADO_GUION") and time.time() - globals().get("estado_dicho", 0) > 2:
            estado_dicho = time.time()
            with open(os.environ["ESTADO_GUION"], "a") as f:
                f.write(f"{time.time() - inicio:.0f} s: paso {paso} ajustes {ajustes} menu {menu} selector {selector} preguntas {preguntas} centro {centro} bloqueo {bloqueo} cambio {cambio} panel {panel} barra {barra} avisos {avisos_paso} caja {amiga}/{dash_amiga}/{gt_amiga}/{gt_dash}/{req_dash}\n")
        # R6 (docs/RUST_STD_LOOP.md): con CAPTURA_RUST=fichero.ppm, la pantalla con la ventana de egui de `C:rust-ventana`,
        # una vez, tras su primer cuadro. Solo mira: no mueve el cursor ni pulsa nada.
        if os.environ.get("CAPTURA_RUST") and not globals().get("rust_capturada") and "rust-ventana: primer cuadro" in texto:
            rust_capturada = True
            mandar("screendump " + os.environ["CAPTURA_RUST"])
        # Con REINICIO: cuando ya salió todo lo esperado (la señal), Super+A, el botón de apagado del panel y Reiniciar.
        # Con otras sesiones abiertas (Carla sigue detrás de Ana), `guardian` lo pregunta: S, pasado su segundo. Lo demás
        # del guion ya no se hace (sus clics caerían en el panel).
        senal = os.environ.get("REINICIO_SENAL")
        if senal and os.path.exists(senal):
            import re
            def clic_panel(x, y):
                # Los sitios, como en el paso del panel: desde la esquina de arriba a la derecha, bajo la barra.
                capa = re.findall(r"\[compositor\] capa de panel en \((\d+), (\d+)\)", texto)
                y += int(capa[-1][1]) - 8 if capa else 0
                ir_a(800 - x, y)
                time.sleep(0.3)
                mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
            if reinicio == 0:
                reinicio_abiertos = texto.count("[panel] botón de apagado a (")
                mandar("sendkey meta_l-a")
                reinicio, reinicio_hasta = 1, time.time() + 8
            elif reinicio == 1:
                b = re.findall(r"\[panel\] botón de apagado a \((\d+), (\d+)\)", texto)
                if len(b) > reinicio_abiertos:
                    time.sleep(0.5)
                    reinicio_menus = texto.count("[panel] menú de apagado: ")
                    clic_panel(int(b[-1][0]), int(b[-1][1]))
                    reinicio, reinicio_hasta = 2, time.time() + 8
                elif time.time() > reinicio_hasta:
                    # No se abrió (o ya estaba abierto y Super+A lo cerró): otra vez.
                    reinicio = 0
            elif reinicio == 2:
                m = re.findall(r"\[panel\] menú de apagado: .*reiniciar \((\d+), (\d+)\)", texto)
                if len(m) > reinicio_menus:
                    time.sleep(0.5)
                    clic_panel(int(m[-1][0]), int(m[-1][1]))
                    reinicio = 3
                elif time.time() > reinicio_hasta:
                    mandar("sendkey meta_l-a")
                    time.sleep(1)
                    reinicio = 0
            elif reinicio == 3 and "[guardian] confirmación en pantalla: ¿reiniciar?" in texto:
                # Sí pide Mayúsculas y su letra, como los permisos (cuando su ventana tenga el teclado).
                time.sleep(1.3)
                contestando = True
                esperar_teclado_guardian()
                mandar("sendkey " + teclas_guardian(open(serie, errors="replace").read())["si"])
                reinicio = 4
            time.sleep(0.25)
            continue
        # "Guardar como" desde un programa del disco: cuando ya salió todo lo demás que se espera (así no se cruza con
        # los otros pasos ni con el selector del hostil o de dash-ventana), el lanzador de la barra (1), "guarda" (2) e
        # Intro (3): `sesiones` lo lanza como Ana, con la llave del selector. Pide guardar "informe.txt": un clic en
        # "Guardar" (4). Pide otra vez: clic en el campo, Fin, se borra el nombre e Intro (5: vacío no vale); se teclea
        # otra vez e Intro (6: ya existe, se pregunta) y un clic en "Sustituir" (7). Y pide abrir con un patrón: un
        # clic en la ventana, Fin e Intro (8). Cada paso, como mucho 40 s.
        if guarda_paso == 0 and guarda_suyas and time.time() - guarda_mirado > 2:
            import re
            guarda_mirado = time.time()
            limpio = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", texto).replace("\r", "")
            guarda_otras = [l for l in guarda_otras if l not in limpio]
            if not guarda_otras:
                guarda_paso, guarda_desde = 1, time.time()
        if 1 <= guarda_paso <= 8:
            import re
            if time.time() - guarda_desde > 40:
                guarda_paso = 99                 # (no siguió: faltarán sus líneas)
                continue
            def clic_guarda(x, y):
                ir_a(x, y)
                time.sleep(0.3)
                mandar("mouse_button 1", "mouse_button 0", pausa=0.1)
                ir_a(790, 590)
            def en_selector(patron):
                # El último sitio que dijo el selector (dentro de su ventana), ya en la pantalla.
                v = re.findall(r"\[compositor\] ventana de selector en \((\d+), (\d+)\)", selector_aqui(texto))
                s = re.findall(patron, texto)
                return (int(v[-1][0]) + int(s[-1][0]), int(v[-1][1]) + int(s[-1][1])) if v and s else None
            con_nombre = texto.count("[selector] campo Nombre en (") - texto.count("), con 0 letras")
            hecho = False
            if guarda_paso == 1:
                bb = re.search(r"\[barra\] botones: lanzador en \((\d+), (\d+)\)", texto)
                if bb:
                    guarda_abiertos = texto.count("[barra] lanzador abierto")
                    clic_guarda(int(bb.group(1)), int(bb.group(2)))
                    hecho = True
            elif guarda_paso == 2 and texto.count("[barra] lanzador abierto") > guarda_abiertos:
                time.sleep(0.5)
                mandar(*["sendkey " + c for c in "guarda"], pausa=0.3)
                hecho = True
            elif guarda_paso == 3 and '[barra] busca "guarda": guarda' in texto:
                time.sleep(0.5)
                mandar("sendkey ret")
                hecho = True
            elif guarda_paso == 4 and con_nombre >= 1:
                time.sleep(1)
                sitio = en_selector(r"\[selector\] botón Guardar en \((\d+), (\d+)\)")
                if sitio:
                    clic_guarda(*sitio)
                    hecho = True
            elif guarda_paso == 5 and con_nombre >= 2 and "[guarda] guardar: " in texto:
                time.sleep(1)
                sitio = en_selector(r"\[selector\] campo Nombre en \((\d+), (\d+)\)")
                if sitio:
                    clic_guarda(*sitio)
                    time.sleep(0.5)
                    # guion-firme: solo con el teclado en el selector (si no, en otra vuelta, con otro clic).
                    hecho = mandar("sendkey end", *["sendkey backspace"] * 11, "sendkey ret", pausa=0.2, para="Guardar como")
            elif guarda_paso == 6 and "[selector] el nombre del campo no vale" in texto:
                time.sleep(0.5)
                hecho = mandar(*["sendkey " + ("dot" if c == "." else c) for c in "informe.txt"], "sendkey ret", pausa=0.2, para="Guardar como")
            elif guarda_paso == 7 and "[selector] botón Sustituir en (" in texto:
                time.sleep(0.7)
                sitio = en_selector(r"\[selector\] botón Sustituir en \((\d+), (\d+)\)")
                if sitio:
                    clic_guarda(*sitio)
                    hecho = True
            elif guarda_paso == 8 and "[selector] ventana de abrir en pantalla, para guarda" in texto:
                time.sleep(1)
                v = re.findall(r"\[compositor\] ventana de selector en \((\d+), (\d+)\)", selector_aqui(texto))
                if v:
                    # Un clic en el título de la ventana (no en la lista), para que tenga el teclado.
                    clic_guarda(int(v[-1][0]) + 230, int(v[-1][1]) + 36)
                    time.sleep(0.5)
                    hecho = mandar("sendkey end", "sendkey ret", pausa=0.4, para="Abrir")
            if hecho:
                guarda_paso, guarda_desde = guarda_paso + 1, time.time()
            time.sleep(0.25)
            continue
        # S10, Commodities: acabado guarda (o sin él), cada vez que `commodity-prueba` pide su atajo, Ctrl+Alt+K. Si el
        # atajo funciona no llega a ninguna ventana; si no, a la que tenga el teclado (y la prueba lo dirá).
        if (guarda_paso >= 9 or not guarda_suyas) and commodity_pulsadas < 6 and texto.count("[commodity-prueba] pulsa Ctrl+Alt+K") > commodity_pulsadas:
            commodity_pulsadas += 1
            time.sleep(0.5)
            mandar("sendkey ctrl-alt-k")
        # Los pasos de las capturas de la caja Amiga (GadTools, el ejemplo de Dash y el requester), al principio de la
        # vuelta: los pasos de más abajo esperan con "continue" y no se llegaría a ellos.
        libre_caja = texto.count("[guardian] pregunta en pantalla: ") <= texto.count("El usuario dice ")
        # Ni con la sesión bloqueada: la captura saldría de la pantalla de bloqueo (lo mismo que `bloqueado_ahora`, abajo).
        bloqueo_caja = max(texto.rfind("[guardian] sesión bloqueada"), texto.rfind("pantalla de bloqueo pintada"),
                           texto.rfind("pantalla de entrada pintada"))
        libre_caja = libre_caja and bloqueo_caja <= max(texto.rfind("[guardian] desbloqueado"), texto.rfind("[guardian] entra "))
        # Las ventanas de Dash en DashOS (kit-c): el programa de Dash `dash-ventana` (`kit-c/pruebas/ventana.dash`) dice
        # cuándo está en pantalla y dónde están sus botones, y el compositor dónde está la ventana. Con CAPTURA_DASHOS=
        # fichero.ppm, la pantalla así (tras un clic en su margen, que la trae delante); luego un clic en su botón
        # "Añadir" (1). El programa pregunta si guardar (mui_request): con la captura (fichero-pregunta.ppm), un clic en
        # "Guardar" (2); guarda en su cajón y pide al selector un fichero: doble clic en Privado y en nota.txt (3 y 4); y
        # una carpeta: "Elegir esta carpeta", Pruebas (5). Luego acaba (6). Cuando `guardian` acabó su prueba (sus bloqueos se
        # llevarían los clics y las teclas), tras el selector del hostil y el desplegable de Ajustes, sin el centro de
        # control, sin preguntas ni bloqueo. Al principio de la vuelta: mientras dura, los pasos de abajo esperan (con
        # "continue"), y cada paso, como mucho 30 s.
        import re
        centro_fuera = "[guardian] el centro de control abrirá" not in texto or "[centro] cerrado" in texto
        # tecla-pegada: tampoco con una ventana del sistema de `guardian` (las tandas de administrador del Shell, el
        # código de recuperación, el cambio de contraseña) ni hasta 4 s después de la última: salen en ráfaga y van
        # encima, con el teclado; el clic en la ventana de Dash les llegaba a ellas (los tres intentos caían en la
        # tanda de cuentas del Shell y el paso se rendía: "FALTA: [dash-ventana] pulsado").
        ventana_guardian = guardian_pendiente(texto)
        if ventana_guardian:
            guardian_visto = time.time()
        # Si el clic no llegó (una pregunta de `guardian` salió encima mientras), otra vez, hasta tres; si fue una
        # ventana del sistema de `guardian`, ese intento no cuenta.
        if dash_nativo == 1 and "[dash-ventana] pulsado" not in texto and time.time() - dash_desde > 8 \
                and dash_intentos < 3:
            dash_nativo = 0
            if guardian_visto >= dash_desde:
                dash_intentos -= 1
        # Tampoco con la ventana Amiga de H5 esperando su clic: delante, la de Dash la taparía.
        amiga_fuera = amiga >= 2 or "[caja-amiga] ventana Amiga en pantalla" not in texto
        # union-tres: ni a la vez que el paso del panel (Super+A y sus clics): con las tandas del Shell hasta tarde, los
        # dos pasos quedaban libres en la misma vuelta, el panel salía encima y se llevaba el clic de "Añadir"
        # ("FALTA: [dash-ventana] pulsado"). El que empieza antes, acaba antes de que empiece el otro.
        if dash_nativo == 0 and menu == 2 and centro_fuera and amiga_fuera and libre_caja and not 1 <= panel <= 14 and \
                not ventana_guardian and time.time() - guardian_visto > 4 and \
                "[guardian] prueba acabada" in texto and "[hostil] selector:" in texto and \
                selector not in (1, 2, 4, 5, 17, 18):
            d = re.search(r'\[dash-ui\] ventana "Dash (?:en|on) DashOS" en pantalla \((\d+)x\d+\).*?"Añadir" en \((\d+), (\d+)\)', texto)
            v = re.search(r"\[compositor\] ventana de dash-ventana en \((\d+), (\d+)\)", texto)
            if d and v:
                dash_nativo, dash_desde, dash_intentos = 1, time.time(), dash_intentos + 1
                vx, vy = int(v.group(1)), int(v.group(2))
                # Delante primero: un clic en su margen de arriba a la derecha (sale detrás de Ajustes y de otras).
                ir_a(vx + int(d.group(1)) - 12, vy + 10)
                mandar("mouse_button 1", "mouse_button 0", pausa=0.1)
                time.sleep(0.5)
                if os.environ.get("CAPTURA_DASHOS"):
                    ir_a(790, 590)
                    time.sleep(0.5)
                    mandar("screendump " + os.environ["CAPTURA_DASHOS"])
                    time.sleep(0.5)
                ir_a(vx + int(d.group(2)), vy + int(d.group(3)))
                mandar("mouse_button 1", "mouse_button 0", pausa=0.1)
                ir_a(790, 590)
                continue
        if dash_nativo in (1, 2, 3, 31, 4, 5) and time.time() - dash_desde > 30:
            dash_nativo = 9                      # (no siguió: faltarán sus líneas)
        if dash_nativo == 1 and "[dash-ventana] pulsado" in texto:
            # La pregunta: su ventana es la última de dash-ventana que pone el compositor.
            dp = re.search(r'\[dash-ui\] ventana "Guardar" en pantalla \(\d+x\d+\); "Guardar" en \((\d+), (\d+)\)', texto)
            vs = re.findall(r"\[compositor\] ventana de dash-ventana en \((\d+), (\d+)\)", texto)
            if dp and len(vs) >= 2:
                time.sleep(0.5)
                if os.environ.get("CAPTURA_DASHOS"):
                    mandar("screendump " + os.environ["CAPTURA_DASHOS"].replace(".ppm", "-pregunta.ppm"))
                    time.sleep(0.5)
                ir_a(int(vs[-1][0]) + int(dp.group(1)), int(vs[-1][1]) + int(dp.group(2)))
                mandar("mouse_button 1", "mouse_button 0", pausa=0.1)
                ir_a(790, 590)
                dash_nativo, dash_desde = 2, time.time()
            time.sleep(0.25)
            continue
        # El selector, para dash-ventana: dónde está (el compositor) y su lista (él). Doble clic en la fila de Privado y,
        # dentro, en la 2 (nota.txt; la primera es "../"). Las filas miden lo que dice el selector (56 con las medidas de
        # Material 3, 30 con las compactas: `fila_de`). Privado es la primera (S44, 2d: el único cajón de `Pruebas`): si
        # entra en otro, Retroceso y la fila siguiente.
        def dash_fila(fila):
            vs = re.findall(r"\[compositor\] ventana de selector en \((\d+), (\d+)\)", selector_aqui(texto))
            ls = re.findall(r"\[selector\] lista en \((\d+), (\d+)\)", selector_aqui(texto))
            if not vs or not ls:
                return False
            f = fila_de("selector")
            ir_a(int(vs[-1][0]) + int(ls[-1][0]) + 60, int(vs[-1][1]) + int(ls[-1][1]) + f // 2 + f * fila)
            time.sleep(0.3)
            mandar("mouse_button 1", "mouse_button 0", "mouse_button 1", "mouse_button 0", pausa=0.08)
            ir_a(790, 590)
            return True
        if dash_nativo == 2 and "[selector] ventana de abrir en pantalla, para dash-ventana" in texto:
            time.sleep(0.8)
            dash_entradas, dash_fila_n = texto.count("[selector] entra en Pruebas/"), 0
            if dash_fila(dash_fila_n):
                dash_nativo, dash_desde = 3, time.time()
            continue
        if dash_nativo == 3 and texto.count("[selector] entra en Pruebas/") > dash_entradas:
            time.sleep(0.8)
            if re.findall(r"\[selector\] entra en (Pruebas/[^,]+),", texto)[-1] == "Pruebas/Privado":
                if dash_fila(1):
                    dash_nativo, dash_desde = 4, time.time()
            elif dash_fila_n < 8:
                dash_subidas = texto.count("[selector] sube a Pruebas,")
                mandar("sendkey backspace")
                dash_nativo = 31
            continue
        if dash_nativo == 31 and texto.count("[selector] sube a Pruebas,") > dash_subidas:
            time.sleep(0.8)
            dash_entradas, dash_fila_n = texto.count("[selector] entra en Pruebas/"), dash_fila_n + 1
            if dash_fila(dash_fila_n):
                dash_nativo = 3
            continue
        if dash_nativo == 4 and "[selector] ventana de elegir carpeta en pantalla, para dash-ventana" in texto:
            time.sleep(0.8)
            vs = re.findall(r"\[compositor\] ventana de selector en \((\d+), (\d+)\)", selector_aqui(texto))
            bs = re.findall(r"\[selector\] botón Elegir en \((\d+), (\d+)\)", selector_aqui(texto))
            if vs and bs:
                ir_a(int(vs[-1][0]) + int(bs[-1][0]), int(vs[-1][1]) + int(bs[-1][1]))
                time.sleep(0.3)
                mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
                ir_a(790, 590)
                dash_nativo, dash_desde = 5, time.time()
            continue
        if dash_nativo == 5 and "[dash-ventana] fin" in texto:
            dash_nativo = 6
        if dash_nativo in (2, 3, 31, 4, 5):
            # (El programa acaba y su ventana se va: hasta entonces, nada más: taparía lo que se pulse.)
            time.sleep(0.25)
            continue
        # La ventana de GadTools (`caja/pruebas68k/gadtools.c`), tras la de Dash: cuando se ve entera (una captura
        # comprueba que sus cuatro esquinas y un sitio vacío de dentro son de los colores del Workbench: si otra ventana
        # del arranque la tapa, los clics irían a esa; se mira otra vez en la vuelta siguiente), la captura
        # (CAPTURA_GT), clics en la casilla, el ciclo, la tercera opción del mx, el tercer elemento de la lista y
        # "Aceptar", y el menú con el botón derecho: sobre "Proyecto", abajo hasta "Salir" (la captura con el menú
        # abierto, CAPTURA_GT_MENU) y soltar, que cierra el programa. Las posiciones, las de gadtools.c.
        if dash_amiga == 1 and gt_amiga == 0 and libre_caja and time.time() > gt_mirado + 2:
            import re
            gt_mirado = time.time()
            corte = texto.find("[caja-amiga] gadtools-90: ")   # (solo con CAJA_INTERACTIVA=1: si no, 5 s)
            if corte >= 0 and "[caja-amiga] gadtools: ventana abierta y dibujada" in texto[corte:] \
                    and "[caja-amiga] gadtools.exe acabó" not in texto[corte:]:
                v_gt = list(re.finditer(r"\[compositor\] ventana de caja-amiga en \((\d+), (\d+)\)", texto[corte:]))
                if v_gt:
                    x0, y0 = int(v_gt[-1].group(1)), int(v_gt[-1].group(2))
                    # Con escala (pantallas grandes), la caja dice "a 2x": las posiciones de gadtools.c, por el factor.
                    m_f = list(re.finditer(r"ventana Amiga en pantalla \(\d+x\d+(?:, a (\d+)x)?(?:, con la barra de DashOS)?\)", texto[corte:]))
                    f_gt = int(m_f[-1].group(1) or 1) if m_f else 1
                    x, y = x0, y0
                    foto = os.environ.get("CAPTURA_GT") or "/tmp/dashos-gt-mira.ppm"
                    mandar("screendump " + foto)
                    time.sleep(0.7)
                    def pixeles(ruta, puntos):
                        try:
                            d = open(ruta, "rb").read()
                            cab = d.split(b"\n", 3)
                            an = int(cab[1].split()[0])
                            datos = cab[3]
                            return [tuple(datos[3 * (py * an + px):3 * (py * an + px) + 3]) for px, py in puntos]
                        except Exception:
                            return []
                    wb = {(0xAA, 0xAA, 0xAA), (0, 0, 0), (0xFF, 0xFF, 0xFF), (0x66, 0x88, 0xBB)}
                    # (A 3 del borde: la marca de la caja Amiga, S29, ocupa los 3 píxeles de fuera.)
                    vistos = pixeles(foto, [(x + 3 * f_gt, y + 3 * f_gt), (x + 406 * f_gt, y + 3 * f_gt), (x + 3 * f_gt, y + 188 * f_gt), (x + 406 * f_gt, y + 188 * f_gt)])
                    vacio = pixeles(foto, [(x + 200 * f_gt, y + 183 * f_gt)])
                    # Con la barra de DashOS (rama amiga-integrada): las esquinas de abajo las redondea el compositor y
                    # arriba no hay barra de intuition. Se miran un poco más dentro, y la barra de DashOS encima.
                    con_barra = bool(m_f) and "con la barra de DashOS" in m_f[-1].group(0)
                    if con_barra:
                        vistos = pixeles(foto, [(x + 6 * f_gt, y + 1 * f_gt), (x + 403 * f_gt, y + 1 * f_gt), (x + 6 * f_gt, y + 186 * f_gt), (x + 403 * f_gt, y + 186 * f_gt)])
                        barra_d = pixeles(foto, [(x + 100 * f_gt, y - 30), (x + 300 * f_gt, y - 30)])
                    ancho_pantalla = 0
                    try:
                        ancho_pantalla = int(open(foto, "rb").read().split(b"\n", 3)[1].split()[0])
                    except Exception:
                        pass
                    clasica = len(vistos) == 4 and all(c in wb for c in vistos) and vacio == [(0xAA, 0xAA, 0xAA)]
                    # Con el aspecto de DashOS (S26): las dos esquinas de arriba, de la barra; las de abajo y el sitio
                    # vacío, de la superficie (otra ventana encima no da eso).
                    # Y la casilla marcada, del primario: no es la barra ni la superficie (una ventana del kit encima
                    # tiene la misma superficie). En (100, 21), dentro de la casilla y fuera de la marca blanca (en
                    # (103, 25), donde se pulsa, ya está la marca).
                    casilla = pixeles(foto, [(x + 100 * f_gt, y + 21 * f_gt)])
                    material = len(vistos) == 4 and len(vacio) == 1 and vistos[0] == vistos[1] != vistos[2] \
                        and vistos[2] == vistos[3] == vacio[0] and len(casilla) == 1 and casilla[0] not in (vistos[0], vacio[0]) \
                        and max(casilla[0]) - min(casilla[0]) > 40
                    if con_barra:
                        # Las cuatro esquinas y el sitio vacío, de la superficie; la barra de DashOS, de otro color (el
                        # contenedor) e igual en los dos sitios; la casilla, del primario.
                        material = len(vistos) == 4 and len(vacio) == 1 and len(set(vistos + vacio)) == 1 \
                            and len(barra_d) == 2 and barra_d[0] == barra_d[1] != vacio[0] \
                            and len(casilla) == 1 and casilla[0] != vacio[0] and max(casilla[0]) - min(casilla[0]) > 40
                    tapada = not (clasica or material)
                    if tapada and gt_movida < 3:
                        # Un clic en su borde izquierdo (no es ningún gadget; suele verse: las otras ventanas salen más a
                        # la derecha) la sube encima de las demás; se mira otra vez en la vuelta siguiente.
                        gt_movida += 1
                        ir_a(x + 2 * f_gt, y + 100 * f_gt)
                        time.sleep(0.3)
                        mandar("mouse_button 1", "mouse_button 0", pausa=0.15)
                        time.sleep(0.5)
                        continue
                    if not tapada:
                        gt_amiga = 1
                        # En una pantalla grande y con la barra de DashOS, se arrastra por su barra hasta la derecha de
                        # Ajustes (en la cascada quedan una encima de la otra): así la captura con el menú las enseña a
                        # las dos, una al lado de la otra.
                        if con_barra and ancho_pantalla >= 1600:
                            w_aj = re.search(r"\[compositor\] ventana de ajustes en \((\d+), (\d+)\)", texto)
                            destino = (int(w_aj.group(1)) + 360 + 40) if w_aj else 600
                            if destino > x:
                                ir_a(x + 200 * f_gt, y - 20)
                                time.sleep(0.3)
                                mandar("mouse_button 1", pausa=0.3)
                                dx_t = destino - x
                                while dx_t > 0:
                                    mandar(f"mouse_move {min(dx_t, 50)} 0", pausa=0.08)
                                    dx_t -= 50
                                mandar("mouse_button 0", pausa=0.5)
                                x = destino
                        for dx, dy in [(103, 25), (140, 43), (98, 82), (300, 54), (290, 168)]:
                            ir_a(x + dx * f_gt, y + dy * f_gt)
                            time.sleep(0.3)
                            mandar("mouse_button 1", "mouse_button 0", pausa=0.15)
                            time.sleep(0.4)
                        ir_a(x + 25 * f_gt, y + 5 * f_gt)
                        time.sleep(0.3)
                        mandar("mouse_button 2", pausa=0.3)
                        mandar(f"mouse_move 0 {15 * f_gt}", f"mouse_move 0 {14 * f_gt}", pausa=0.3)
                        time.sleep(0.5)
                        if os.environ.get("CAPTURA_GT_MENU"):
                            mandar("screendump " + os.environ["CAPTURA_GT_MENU"])
                            time.sleep(0.5)
                        mandar("mouse_button 0", pausa=0.2)
                        w = re.search(r"\[compositor\] ventana de ajustes en \((\d+), (\d+)\)", texto)
                        if menu == 2:
                            ir_a(790, 590)
                        elif ajustes and w:
                            ir_a(int(w.group(1)) + 196, int(w.group(2)) + 196)
                        else:
                            ir_a(10 * paso, 5 * paso)
        # BOOPSI y ReAction (`caja/pruebas68k/boopsi.c`, solo con CAJA_INTERACTIVA=1): sus dos ventanas de ReAction, la
        # de "como DashOS" (boopsi-20) y la original (boopsi-orig-20, con la excepción de DASHOS_PREFS): una captura de
        # cada una (CAPTURA_RA.ppm y CAPTURA_RA.orig.ppm) con su sitio y su tamaño al lado (.txt: x y ancho alto
        # escala), para ponerlas lado a lado. Se cierran solas a los 20 s.
        if libre_caja and ra_capturas < 2 and os.environ.get("CAPTURA_RA"):
            import re
            nombre_ra = "boopsi-20" if ra_capturas == 0 else "boopsi-orig-20"
            corte = texto.find("[caja-amiga] " + nombre_ra + ": ")
            if corte >= 0:
                m_ra = list(re.finditer(r"ventana Amiga en pantalla \((\d+)x(\d+)(?:, a (\d+)x)?(?:, con la barra de DashOS)?\): ReAction", texto[corte:]))
                v_ra = list(re.finditer(r"\[compositor\] ventana de caja-amiga en \((\d+), (\d+)\)", texto[corte:]))
                if m_ra and v_ra:
                    # Delante de las demás: un clic dentro, en el margen del grupo (nada que pulsar ahí).
                    time.sleep(1.5)
                    f_ra = int(m_ra[-1].group(3) or 1)
                    ir_a(int(v_ra[-1].group(1)) + 6 * f_ra, int(v_ra[-1].group(2)) + 16 * f_ra)
                    time.sleep(0.3)
                    mandar("mouse_button 1", "mouse_button 0", pausa=0.15)
                    time.sleep(1.0)
                    foto = os.environ["CAPTURA_RA"] + (".orig" if ra_capturas else "") + ".ppm"
                    mandar("screendump " + foto)
                    with open(foto + ".txt", "w") as f:
                        f.write(f"{v_ra[-1].group(1)} {v_ra[-1].group(2)} {m_ra[-1].group(1)} {m_ra[-1].group(2)} {m_ra[-1].group(3) or 1}\n")
                    ra_capturas += 1
        # El ejemplo de GadTools de FreeMEMLang (`examples/test_gadtools.dash`): la captura (CAPTURA_GT_DASH) y un clic en
        # su "Cancel" (gt_button(120, 20, 80, 20) en una ventana GIMMEZEROZERO: desde la esquina de dentro, 4 y 11).
        if dash_amiga == 1 and gt_dash == 0 and libre_caja:
            import re
            corte = texto.find("[caja-amiga] test_gadtools: ")
            if corte >= 0:
                v_gd = list(re.finditer(r"\[compositor\] ventana de caja-amiga en \((\d+), (\d+)\)", texto[corte:]))
                if v_gd:
                    gt_dash = 1
                    x, y = int(v_gd[-1].group(1)), int(v_gd[-1].group(2))
                    time.sleep(1.0)
                    if os.environ.get("CAPTURA_GT_DASH"):
                        mandar("screendump " + os.environ["CAPTURA_GT_DASH"])
                        time.sleep(0.5)
                    m_f = list(re.finditer(r"ventana Amiga en pantalla \(\d+x\d+(?:, a (\d+)x)?(?:, con la barra de DashOS)?\)", texto[corte:]))
                    f_gd = int(m_f[-1].group(1) or 1) if m_f else 1
                    ir_a(x + 164 * f_gd, y + 41 * f_gd)
                    time.sleep(0.3)
                    mandar("mouse_button 1", "mouse_button 0", pausa=0.15)
                    w = re.search(r"\[compositor\] ventana de ajustes en \((\d+), (\d+)\)", texto)
                    if menu == 2:
                        ir_a(790, 590)
                    elif ajustes and w:
                        ir_a(int(w.group(1)) + 196, int(w.group(2)) + 196)
                    else:
                        ir_a(10 * paso, 5 * paso)
        # El error de Dash en un requester (solo con la caja hecha con CAJA_INTERACTIVA=1, para las capturas): su
        # captura (CAPTURA_REQ) y un clic en su botón, centrado abajo.
        if req_dash == 0 and os.environ.get("CAPTURA_REQ"):
            import re
            corte = texto.find("[caja-amiga] test_trap_illegal (sin consola)")
            if corte >= 0:
                m_r = re.search(r"ventana Amiga en pantalla \((\d+)x(\d+)(?:, a (\d+)x)?(?:, con la barra de DashOS)?\): Dash", texto[corte:])
                v_r = list(re.finditer(r"\[compositor\] ventana de caja-amiga en \((\d+), (\d+)\)", texto[corte:]))
                if m_r and v_r:
                    req_dash = 1
                    x, y = int(v_r[-1].group(1)), int(v_r[-1].group(2))
                    an, al = int(m_r.group(1)), int(m_r.group(2))
                    f_r = int(m_r.group(3) or 1)
                    time.sleep(1.0)
                    mandar("screendump " + os.environ["CAPTURA_REQ"])
                    time.sleep(0.5)
                    ir_a(x + an // 2 * f_r, y + (al - 12) * f_r)
                    time.sleep(0.3)
                    mandar("mouse_button 1", "mouse_button 0", pausa=0.15)
        # Diagnóstico: con DIAG_REGISTROS=fichero, si el compositor suelta a alguien, los registros de los núcleos (tres
        # veces, para ver si se mueven).
        if diag_registros and not diag_hecho and os.environ.get("DIAG_TEXTO", "se le suelta") in texto:
            diag_hecho = True
            time.sleep(float(os.environ.get("DIAG_ESPERA", "0")))
            with open(diag_registros, "w") as f:
                for _ in range(3):
                    f.write(preguntar_monitor("info registers -a"))
                    f.write("\n=====\n")
                    time.sleep(0.5)
        # Con CAPTURA_BLOQUEO=fichero.ppm, la primera pantalla de bloqueo o de entrada de `guardian`, ya pintada.
        if os.environ.get("CAPTURA_BLOQUEO") and not bloqueo_capturado and "[guardian] pantalla de " in texto:
            bloqueo_capturado = True
            time.sleep(0.5)
            mandar("screendump " + os.environ["CAPTURA_BLOQUEO"])
        # U6, paso 2: las dos capturas de la ventana de `cambio` (no mandan teclas).
        captura_u6 = os.environ.get("CAPTURA_U6")
        if captura_u6 and captura_u6_hecha == 0 and "[cambio] Ana: ventana en pantalla: true" in texto:
            captura_u6_hecha = 1
            time.sleep(0.3)
            mandar("screendump " + captura_u6 + ".ana.ppm")
        # La de Carla, al acabar la espía: `guardian` deja la sesión de Carla 3 s más sin bloquear.
        if captura_u6 and captura_u6_hecha == 1 and "[cambio] Carla delante (" in texto:
            captura_u6_hecha = 2
            time.sleep(0.3)
            mandar("screendump " + captura_u6 + ".carla.ppm")
        # S36, decisión 1 (rama admin-desarrollo): la tanda de acciones de administrador del guion del Shell: `guardian`
        # enseña la lista y pide la contraseña. A las tres primeras, la de Ana; a la cuarta (la de la prueba hostil), una
        # mala.
        tandas_en = texto.count("[guardian] tanda en pantalla: ")
        if tandas_en > globals().get("tandas_vistas", 0):
            globals()["tandas_vistas"] = globals().get("tandas_vistas", 0) + 1
            time.sleep(1.3)
            contestando = True
            esperar_teclado_guardian()
            # S6b, rama cuentas: la que crea una cuenta pide además su contraseña (Intro en una caja vacía pasa a la
            # siguiente). A Berta, la de Ana y la suya; a Dora, primero una mala de administrador, luego la buena de
            # Carla (que no lo es) y luego la de Ana con una corta para Dora: ninguna se crea.
            import re
            linea_t = [l for l in texto.splitlines() if "[guardian] tanda en pantalla: " in l][tandas_vistas - 1]
            nueva = re.search(r"\(y la contraseña de la cuenta nueva (\w+)\)", linea_t)
            if nueva and nueva.group(1) == "Dora":
                globals()["doras"] = globals().get("doras", 0) + 1
                if doras == 1:
                    teclear("no es esta")
                    teclear("clave de Dora")
                elif doras == 2:
                    mandar("sendkey shift-tab", "sendkey backspace", "sendkey backspace", "sendkey backspace", pausa=0.15)
                    teclear("Carla")
                    teclear("clave de Carla")
                    teclear("clave de Dora")
                else:
                    teclear("clave de Ana")
                    teclear("corta")
            elif nueva:
                if os.environ.get("CAPTURA_CUENTAS"):
                    mandar("screendump " + os.environ["CAPTURA_CUENTAS"] + ".tanda.ppm")
                    time.sleep(0.5)
                teclear("clave de Ana")
                teclear("clave de " + nueva.group(1))
            else:
                # S8 (rama paq): a la de instalar letras para todos sola, una mala (Paq no hace nada).
                teclear("no es esta" if tandas_vistas == 4 or "letras 1.0 (from prueba)" in linea_t else "clave de Ana")
            time.sleep(0.5)
            continue
        # S6b, rama cuentas: el código de recuperación de la cuenta nueva, en la ventana del sistema: Intro (con
        # CAPTURA_CUENTAS, antes, su captura).
        codigos_en = texto.count("[guardian] código de recuperación en pantalla: ")
        if codigos_en > globals().get("codigos_vistos", 0):
            globals()["codigos_vistos"] = globals().get("codigos_vistos", 0) + 1
            time.sleep(1.3)
            contestando = True
            esperar_teclado_guardian()
            if os.environ.get("CAPTURA_CUENTAS"):
                mandar("screendump " + os.environ["CAPTURA_CUENTAS"] + ".codigo.ppm")
                time.sleep(0.5)
            mandar("sendkey ret")
            time.sleep(0.5)
            continue
        # Rama cuentas-2: cambiar la propia contraseña desde el Shell (`Usuario CLAVE`), en la ventana del sistema (la de
        # ahora, la nueva y repítela). La 1.ª, con la de ahora mal (vuelve a salir con el aviso, y las nuevas, "otra de
        # Ana", siguen puestas); la 2.ª, solo la de ahora, bien; la 3.ª, de vuelta a "clave de Ana"; la 4.ª, dos nuevas
        # distintas y, cuando guardian lo dice, Esc.
        claves_en = texto.count("[guardian] cambio de contraseña en pantalla: ")
        if claves_en > globals().get("claves_vistas", 0):
            globals()["claves_vistas"] = globals().get("claves_vistas", 0) + 1
            time.sleep(1.3)
            contestando = True
            esperar_teclado_guardian()
            if claves_vistas == 1:
                for t in ("no es esta", "otra de Ana", "otra de Ana"):
                    teclear(t)
            elif claves_vistas == 2:
                teclear("clave de Ana")
            elif claves_vistas == 3:
                for t in ("otra de Ana", "clave de Ana", "clave de Ana"):
                    teclear(t)
            else:
                antes = texto.count("las dos nuevas no son iguales")
                for t in ("clave de Ana", "una nueva", "otra nueva"):
                    teclear(t)
                for _ in range(40):
                    time.sleep(0.25)
                    if open(serie, errors="replace").read().count("las dos nuevas no son iguales") > antes:
                        break
                time.sleep(1.3)
                mandar("sendkey esc")
            time.sleep(0.5)
            continue
        # U4: las preguntas de permisos de `guardian`. A `pide`, que sí; a los demás, una "s" enseguida (en el primer
        # segundo no cuenta) y luego que no.
        vistas = [l for l in texto.splitlines() if "[guardian] pregunta en pantalla: " in l]
        if len(vistas) > preguntas:
            linea = vistas[preguntas]
            preguntas += 1
            contestando = True
            # A la ventana de la pregunta, no a la que tenga el teclado (guion-panel); la "s" a destiempo de abajo, también
            # ya con el teclado: así cae en su primer segundo, que es lo que se prueba.
            esperar_teclado_guardian()
            # Con CAPTURA_PREGUNTA=fichero.ppm, la pantalla con la primera pregunta.
            if preguntas == 1 and captura_pregunta:
                time.sleep(0.3)
                mandar("screendump " + captura_pregunta)
            # S28: la guardia de ficheros de la caja Amiga. A `actualiza.exe` (un programa honrado que actualiza
            # otro), "solo esta vez" la primera vez y "siempre" la segunda; a los virus de laboratorio, "N". Con
            # CAPTURA_PREGUNTA_CAJA=fichero.ppm, la primera de actualiza.
            caja_actualiza = " quiere cambiar " in linea and "actualiza.exe" in linea
            if caja_actualiza:
                globals()["actualiza_vistas"] = globals().get("actualiza_vistas", 0) + 1
                if actualiza_vistas == 1 and os.environ.get("CAPTURA_PREGUNTA_CAJA"):
                    time.sleep(0.3)
                    mandar("screendump " + os.environ["CAPTURA_PREGUNTA_CAJA"])
            # Las de la caja, sin la "s" a destiempo: con el guion lento (los movimientos del ratón de otros pasos tardan),
            # llegaba pasado el primer segundo y valía como "siempre". Y la tecla, solo si la pregunta sigue en pantalla:
            # si no, se la llevaría la ventana de debajo (Ajustes, que espera su texto).
            def sigue_preguntando():
                t = open(serie, errors="replace").read()
                return t.count("[guardian] pregunta en pantalla: ") > t.count("El usuario dice ")
            k = teclas_guardian(texto)
            if "¿pide " in linea:
                time.sleep(1.3)
                mandar("sendkey " + k["si"])
            elif "¿Shell puede usar red" in linea:
                # P3 de POSIX (docs/POSIX_LOOP.md): `C:posix-red`, un programa de C que lanza el Shell (y que pregunta con
                # su nombre: un ayudante lleva la identidad de quien lo lanza), pide la red y escuchar: sí (Mayús+S, con
                # Ana).
                time.sleep(1.3)
                mandar("sendkey " + k["si"])
            elif "pregunta en pantalla: cambiar permiso: " in linea:
                # S6b, S36: la orden `Permiso` del Shell: a `pide`, que sí; a otro, que no. La primera vez, antes, la D
                # (los detalles: el nombre interno del permiso).
                time.sleep(1.3)
                globals()["cambios_vistos"] = globals().get("cambios_vistos", 0) + 1
                if cambios_vistos == 1 and sigue_preguntando():
                    mandar("sendkey " + k["detalles"])
                    time.sleep(0.5)
                if sigue_preguntando():
                    # S6b, S36: y a `espera`, el modo de desarrollo (dar y quitar).
                    mandar("sendkey " + (k["si"] if " a pide " in linea or " a espera " in linea else k["no"]))
            elif " quiere cambiar " in linea:
                # Antes de que entre Ana: en inglés, O "Only this time" y Mayús+A "Always".
                time.sleep(1.3)
                if sigue_preguntando():
                    mandar("sendkey " + (k["no"] if not caja_actualiza else k["esta_vez"] if actualiza_vistas == 1 else k["siempre"]))
            else:
                mandar("sendkey s")
                time.sleep(1.3)
                mandar("sendkey n")
            time.sleep(0.5)
            continue
        # Mientras el selector espera teclas, el centro no teclea: si los dos tecleaban a la vez, las teclas se las llevaba
        # la ventana que tuviera el teclado y el selector caducaba al minuto. El selector va primero (caduca); el centro
        # sigue después.
        selector_espera = selector in (1, 2, 4, 5, 17, 18)
        # S10c: el centro de control. `guardian` avisa 3 s antes de pedirle que abra Permisos: se deja de teclear, para que
        # su ventana se lleve el teclado (S8: 2 s sin teclas). Dentro, flecha abajo (pide · eco) y Supr para quitarlo;
        # luego Tab (a la lista de categorías) y flecha abajo (Seguridad), y Esc para cerrar. Con CAPTURA_CENTRO=fichero.ppm,
        # la ventana con la fila marcada, y en fichero.ppm.seg.ppm, la de Seguridad.
        if not selector_espera and centro == 0 and "[guardian] el centro de control abrirá Permisos" in texto:
            centro = 1
        # Rama cuentas-2: en medio del tramo del centro, si otra ventana se llevó el teclado (con la máquina cargada, la de
        # Dash o las de la caja Amiga salen a esta hora), Ajustes vuelve delante con un clic dentro, en su borde derecho
        # (donde no la tapa ninguna, y no hay nada que pulsar), antes de seguir con sus teclas. Solo con su tamaño de siempre (luego se maximiza) y sin bloqueo.
        if not selector_espera and 2 <= centro and centro != 12 and "[centro] cerrado" not in texto and not bloqueado_ahora \
                and time.time() > globals().get("centro_foco", 0):
            import re
            titulos = re.findall(r"\[barra\] título: ([^\n]*)", texto)
            vc = re.findall(r"\[compositor\] ventana de centro en \((\d+), (\d+)\) de 560x420", texto)
            if titulos and vc and titulos[-1].strip() not in TITULOS_CENTRO and "[centro] el compositor pide " not in texto:
                globals()["centro_foco"] = time.time() + 3
                ir_a(int(vc[-1][0]) + 546, int(vc[-1][1]) + 40)
                mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
                time.sleep(0.4)
        # guion-firme: las teclas del centro, solo con el teclado en su ventana (lo dice la barra); si no, se retienen y
        # el paso no sigue (el clic de arriba lo trae delante cada 3 s, y se repite). Antes le podían llegar a otra
        # ventana que saliera encima (Inicio y flechas a un campo de Ajustes, por ejemplo). Si en 20 s no lo recupera
        # (maximizado, el clic de arriba ya no se da), se mandan como antes, a ciegas: el guion no se queda parado aquí.
        def tc(*o, pausa=0.0):
            global centro_sin_teclado
            if centro_sin_teclado and time.time() - centro_sin_teclado > 20:
                centro_sin_teclado = 0
                return mandar(*o, pausa=pausa)
            if mandar(*o, pausa=pausa, para=TITULOS_CENTRO):
                centro_sin_teclado = 0
                return True
            centro_sin_teclado = centro_sin_teclado or time.time()
            return False
        if not selector_espera and centro == 1:
            # Con todo lo que hace falta para el clic ya leído: el centro dice dónde están la lista y el botón, y el
            # compositor, dónde está la ventana, cada uno por su lado. Si se seguía con solo lo primero, a veces la línea
            # del compositor aún no había llegado y se quitaba con Supr en vez de con el botón (fallaba la prueba).
            if "[centro] Permisos en pantalla" not in texto or "[centro] botón Quitar en (" not in texto \
                    or "[compositor] ventana de centro en (" not in texto:
                time.sleep(0.25)
                continue
            centro = 2
            time.sleep(0.5)
            # Con el ratón: clic en la primera fila (pide · eco) y en el botón Quitar. Si no se sabe dónde, Supr.
            import re
            v = re.search(r"\[compositor\] ventana de centro en \((\d+), (\d+)\)", texto)
            l = re.search(r"\[centro\] lista en \((\d+), (\d+)\)", texto)
            b = re.search(r"\[centro\] botón Quitar en \((\d+), (\d+)\)", texto)
            def ir(x, y):
                mandar(*["mouse_move -100 -100"] * 12, pausa=0.05)
                pasos = []
                while x > 0 or y > 0:
                    dx, dy = min(x, 100), min(y, 100)
                    pasos.append(f"mouse_move {dx} {dy}")
                    x, y = x - dx, y - dy
                mandar(*pasos, pausa=0.05)
                time.sleep(0.3)
            if v and l and b:
                vx, vy = int(v.group(1)), int(v.group(2))
                # Rama cuentas-2: antes, delante de todo, con un clic dentro, en su borde derecho (donde no la tapa ninguna
                # y no hay nada que pulsar): si a esta hora sale otra ventana encima (las de la caja Amiga, o la de Dash),
                # los clics de abajo le llegaban a ella y la prueba se quedaba aquí.
                ir(vx + 546, vy + 40)
                mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
                time.sleep(0.4)
                ir(vx + int(l.group(1)) + 60, vy + int(l.group(2)) + fila_de("centro") // 2)
                mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
                if captura_centro:
                    time.sleep(0.6)
                    mandar("screendump " + captura_centro)
                time.sleep(0.6)
                ir(vx + int(b.group(1)), vy + int(b.group(2)))
                mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
            else:
                tc("sendkey down")
                time.sleep(0.3)
                tc("sendkey delete")
            reintento = time.time() + 4
        if not selector_espera and centro == 2:
            if "[centro] quita a " not in texto:
                if time.time() > reintento:
                    reintento = time.time() + 4
                    # Rama cuentas-2: otra ventana pudo salir encima y llevarse los clics: Ajustes delante con un clic en
                    # su borde derecho, y otra vez la fila y el botón.
                    import re
                    v = re.search(r"\[compositor\] ventana de centro en \((\d+), (\d+)\)", texto)
                    l = re.search(r"\[centro\] lista en \((\d+), (\d+)\)", texto)
                    b = re.search(r"\[centro\] botón Quitar en \((\d+), (\d+)\)", texto)
                    if v and l and b:
                        vx, vy = int(v.group(1)), int(v.group(2))
                        for x, y in ((vx + 546, vy + 40), (vx + int(l.group(1)) + 60, vy + int(l.group(2)) + fila_de("centro") // 2), (vx + int(b.group(1)), vy + int(b.group(2)))):
                            ir_a(x, y)
                            time.sleep(0.3)
                            mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
                            time.sleep(0.5)
                        time.sleep(0.25)
                        continue
                    tc("sendkey down")
                    time.sleep(0.3)
                    tc("sendkey delete")
                time.sleep(0.25)
                continue
            centro = 5
            time.sleep(0.5)
            if not tc("sendkey shift-tab"):
                centro = 2
                time.sleep(0.25)
                continue
            time.sleep(0.3)
            tc("sendkey down")
            reintento = time.time() + 4
        if not selector_espera and centro == 5:
            if "[centro] Seguridad, " not in texto:
                if time.time() > reintento:
                    reintento = time.time() + 4
                    tc("sendkey shift-tab")
                    time.sleep(0.3)
                    tc("sendkey down")
                time.sleep(0.25)
                continue
            centro = 6
            if captura_centro:
                time.sleep(0.8)
                mandar("screendump " + captura_centro + ".seg.ppm")
            time.sleep(0.5)
            if not tc("sendkey down"):
                centro = 5
                time.sleep(0.25)
                continue
            reintento = time.time() + 4
        # Y una más abajo, Discos; otra, Acerca de; después, Esc.
        if not selector_espera and centro == 6:
            if "[centro] Discos: " not in texto:
                if time.time() > reintento:
                    reintento = time.time() + 4
                    tc("sendkey down")
                time.sleep(0.25)
                continue
            centro = 14
            time.sleep(0.5)
            # Comprobar el disco: Tab a la lista, Fin (la última fila) e Intro; `guardian` contesta como administradora.
            if not tc("sendkey tab", "sendkey end", "sendkey ret", pausa=0.3):
                centro = 6
                time.sleep(0.25)
                continue
            reintento = time.time() + 30
        if not selector_espera and centro == 14:
            if "[centro] Comprobar el disco: " not in texto and time.time() < reintento:
                time.sleep(0.25)
                continue
            centro = 11
            if captura_centro:
                time.sleep(0.8)
                mandar("screendump " + captura_centro + ".discos.ppm")
            time.sleep(0.5)
            if not tc("sendkey shift-tab", "sendkey down", pausa=0.3):
                centro = 14
                time.sleep(0.25)
                continue
            reintento = time.time() + 4
        # Pantallas; y otra abajo, Apariencia.
        if not selector_espera and centro == 11:
            if "[centro] Pantallas: " not in texto:
                if time.time() > reintento:
                    reintento = time.time() + 4
                    tc("sendkey down")
                time.sleep(0.25)
                continue
            centro = 8
            time.sleep(0.5)
            if not tc("sendkey down"):
                centro = 11
                time.sleep(0.25)
                continue
            reintento = time.time() + 4
        # Apariencia (con controles desde el 2026-12-01: modo, color, paleta del fondo, el cursor y su tamaño (desde el
        # 2026-12-09), cajas, escala, memoria, tope de la caja Linux y la lista de los fondos, en ese orden para Tab): Tab
        # al modo y la flecha a la derecha (modo oscuro).
        if not selector_espera and centro == 8:
            if "[centro] Apariencia: Fondo: " not in texto and "[centro] Apariencia: Wallpaper: " not in texto:
                if time.time() > reintento:
                    reintento = time.time() + 4
                    tc("sendkey down")
                time.sleep(0.25)
                continue
            centro = 9
            time.sleep(0.5)
            if not tc("sendkey tab", "sendkey right", pausa=0.3):
                centro = 8
                time.sleep(0.25)
                continue
            reintento = time.time() + 4
        if not selector_espera and centro == 9:
            if "[centro] Apariencia: oscuro" not in texto:
                time.sleep(0.25)
                continue
            centro = 10
            if captura_centro:
                time.sleep(0.8)
                mandar("screendump " + captura_centro + ".apariencia.ppm")
            # El color: Tab a las muestras, Inicio (violeta) y a la derecha (azul).
            tc("sendkey tab", "sendkey home", "sendkey right", pausa=0.3)
            reintento = time.time() + 5
        # C3: los fondos y el color del fondo. Con el teclado en la lista de Apariencia (Inicio, abajo hasta la fila,
        # Intro): poner ondas.png (en el disco, el guardado es el enorme, que no se pone), elegir "Paleta del fondo",
        # poner rota.png (no se pone: se quedan el fondo y el tema) y poner atardecer.png (el tema sale del nuevo).
        # Las filas, de lo que dice el centro al entrar en Apariencia. Con CAPTURA_CENTRO, fichero.fondo-ondas.ppm,
        # fichero.fondo-color.ppm y fichero.fondo-atardecer.ppm.
        def fila_apariencia(empieza):
            import re
            # S53: sin sesión, el centro va en inglés: "Wallpaper: ondas.png" en vez de "Fondo: ondas.png".
            m = re.search(r"\[centro\] Apariencia: ((?:Fondo|Wallpaper): [^\n]*)", texto)
            filas = m.group(1).split("; ") if m else []
            nombres = (empieza, empieza.replace("Fondo: ", "Wallpaper: ", 1))
            return next((k for k, f in enumerate(filas) if f.startswith(nombres)), None)
        def elegir_fila(empieza, antes=()):
            k = fila_apariencia(empieza)
            return k is None or tc(*antes, "sendkey home", *["sendkey down"] * k, "sendkey ret", pausa=0.2)
        if not selector_espera and centro == 10:
            if "[centro] Apariencia: oscuro, color Azul" not in texto and time.time() < reintento:
                time.sleep(0.25)
                continue
            centro = 15
            time.sleep(0.5)
            # De las muestras a la lista de los fondos: ocho Tab.
            if not elegir_fila("Fondo: ondas.png", ["sendkey tab"] * 8):
                centro = 10
                time.sleep(0.25)
                continue
            reintento = time.time() + 30
        if not selector_espera and centro == 15:
            if "[centro] Fondo ondas.png: " not in texto and time.time() < reintento:
                time.sleep(0.25)
                continue
            centro = 16
            if captura_centro:
                time.sleep(0.8)
                mandar("screendump " + captura_centro + ".fondo-ondas.ppm")
            time.sleep(0.5)
            # La paleta del fondo, su interruptor: de la lista, siete atrás, y espacio.
            if not tc(*["sendkey shift-tab"] * 7, "sendkey spc", pausa=0.2):
                centro = 15
                time.sleep(0.25)
                continue
            reintento = time.time() + 30
        if not selector_espera and centro == 16:
            if "[centro] Apariencia: oscuro, color Del fondo" not in texto and time.time() < reintento:
                time.sleep(0.25)
                continue
            centro = 17
            if captura_centro:
                time.sleep(0.8)
                mandar("screendump " + captura_centro + ".fondo-color.ppm")
            time.sleep(0.5)
            if not elegir_fila("Fondo: rota.png", ["sendkey tab"] * 7):
                centro = 16
                time.sleep(0.25)
                continue
            reintento = time.time() + 30
        if not selector_espera and centro == 17:
            if "[centro] Fondo rota.png: " not in texto and time.time() < reintento:
                time.sleep(0.25)
                continue
            centro = 18
            time.sleep(0.5)
            if not elegir_fila("Fondo: atardecer.png"):
                centro = 17
                time.sleep(0.25)
                continue
            reintento = time.time() + 30
        if not selector_espera and centro == 18:
            if texto.count("[centro] Apariencia: oscuro, color Del fondo") < 2 and time.time() < reintento:
                time.sleep(0.25)
                continue
            centro = 19
            if captura_centro:
                time.sleep(0.8)
                mandar("screendump " + captura_centro + ".fondo-atardecer.ppm")
            time.sleep(0.5)
            # Decisión del usuario del 2026-11-13: la fila "Ampliar ventanas Amiga", de automático a 1x (en 800 x 600
            # la automática ya es 1x: la caja Amiga se ve igual). Por su nombre, como los fondos.
            # Su desplegable: de la lista, tres atrás (el tope de la caja Linux y la memoria), y abajo (de automático a 1x).
            if not tc("sendkey shift-tab", "sendkey shift-tab", "sendkey shift-tab", "sendkey down", pausa=0.2):
                centro = 18
                time.sleep(0.25)
                continue
            reintento = time.time() + 15
        if not selector_espera and centro == 19:
            if "[centro] Ampliar ventanas Amiga: 1x" not in texto and time.time() < reintento:
                time.sleep(0.25)
                continue
            # Decisión del usuario del 2026-11-13: la memoria de la caja Amiga, de 256 MB (de serie) a 512.
            time.sleep(0.5)
            # El desplegable de al lado (de 256 a 512).
            if not tc("sendkey tab", "sendkey down", pausa=0.2):
                centro = 19
                time.sleep(0.25)
                continue
            reintento = time.time() + 15
            centro = 20
        if not selector_espera and centro == 20:
            if "[centro] Memoria de la caja Amiga: 512 MB" not in texto and time.time() < reintento:
                time.sleep(0.25)
                continue
            centro = 7
            time.sleep(0.5)
            # De la memoria a las categorías (escala, cajas, tamaño del cursor, cursor, paleta, color, modo y la lista de
            # la izquierda) y abajo.
            if not tc(*["sendkey shift-tab"] * 8, "sendkey down", pausa=0.3):
                centro = 20
                time.sleep(0.25)
                continue
            reintento = time.time() + 4
        if not selector_espera and centro == 7:
            if "[centro] Acerca de: " not in texto:
                if time.time() > reintento:
                    reintento = time.time() + 4
                    # Rama cuentas-2: la flecha, a Ajustes: delante antes (una ventana de la caja Amiga o la de Dash pudo
                    # salir encima y llevarse el teclado), con un clic en su borde derecho.
                    import re
                    v = re.search(r"\[compositor\] ventana de centro en \((\d+), (\d+)\)", texto)
                    if v:
                        ir_a(int(v.group(1)) + 546, int(v.group(2)) + 40)
                        mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
                        time.sleep(0.3)
                    tc("sendkey down")
                time.sleep(0.25)
                continue
            centro = 12
            if captura_centro:
                time.sleep(0.8)
                mandar("screendump " + captura_centro + ".acerca.ppm")
            time.sleep(0.5)
            # Super+Arriba la maximiza y Super+Abajo la devuelve; luego, Esc.
            if not tc("sendkey meta_l-up"):
                centro = 7
                time.sleep(0.25)
                continue
            reintento = time.time() + 4
        if not selector_espera and centro == 12:
            if "[centro] el compositor pide " not in texto:
                time.sleep(0.25)
                if time.time() < reintento:
                    continue
            centro = 13
            if captura_centro:
                time.sleep(0.8)
                mandar("screendump " + captura_centro + ".max.ppm")
                # La barra de DMS (docs/bitacoras/dms-barra.md): Ajustes > Barra, maximizada (dos más abajo, tras
                # Cuentas), y vuelta.
                tc("sendkey down", "sendkey down", pausa=0.3)
                time.sleep(2)
                mandar("screendump " + captura_centro + ".barra.ppm")
                time.sleep(0.5)
                tc("sendkey up", "sendkey up", pausa=0.3)
                time.sleep(0.8)
            time.sleep(0.5)
            if not tc("sendkey meta_l-down"):
                centro = 12
                time.sleep(0.25)
                continue
            reintento = time.time() + 4
        if not selector_espera and centro == 13:
            if "[centro] vuelve a " not in texto:
                time.sleep(0.25)
                if time.time() < reintento:
                    continue
            centro = 3
            time.sleep(0.5)
            if not tc("sendkey esc"):
                centro = 13
                time.sleep(0.25)
                continue
            reintento = time.time() + 4
        if not selector_espera and centro == 3:
            if "[centro] cerrado" not in texto:
                if time.time() > reintento:
                    reintento = time.time() + 4
                    tc("sendkey esc")
                time.sleep(0.25)
                continue
            centro = 4
        # C2 y S27 (oleada 3): el panel rápido, que es el centro de control de DMS (una rejilla configurable). Cuando
        # `guardian` acaba sus bloqueos (con la sesión bloqueada, Super+A no hace nada): Super+A lo abre; un clic en el
        # mosaico del modo oscuro lo apaga y otro lo vuelve a encender (lo pone el centro, que lo guarda); la pista del
        # volumen, al 90 % y al 100 %. Luego el modo de edición: Editar, quitar Bloquear, Terminar (el centro lo guarda en
        # ENV: y ENVARC:, y el panel ya no lo enseña); otra vez Editar, Añadir, Bloquear (va al final), moverlo uno antes y
        # Terminar. Super+A lo cierra. La pantalla mide 800 de ancho; los sitios los dice el panel, desde la esquina de
        # arriba a la derecha. Con CAPTURA_CENTRO, también fichero.panel.ppm (abierto, en oscuro), fichero.panel-claro.ppm,
        # fichero.panel-edicion.ppm (en edición, Bloquear quitado), fichero.panel-sin.ppm (sin Bloquear) y
        # fichero.panel-anadir.ppm (la lista para añadir).
        # (Ni con guardian preguntando: el panel saldría encima de su ventana y se llevaría el teclado; `mandar` no deja
        # pasar Super+A entonces, y el paso espera.)
        # Ni con el desplegable de Ajustes abriéndose o recién elegido: con el PC cargado, los dos pasos quedaban libres a la vez, el panel
        # salía encima y se llevaba el clic de la opción (batería de 27beda3c: faltaba "el desplegable dice: Destello").
        if panel == 0 and not (menu in (1, 2) and "[ajustes] el desplegable dice: " not in texto) \
                and "[guardian] bloqueo con la tecla: " in texto and dash_nativo not in (1, 2, 3, 31, 4, 5) \
                and not guardian_pendiente(texto) and time.time() - guardian_visto > 4:
            time.sleep(0.5)
            if mandar("sendkey meta_l-a"):
                panel = 1
                reintento = time.time() + 6
        if 1 <= panel <= 14:
            import re
            # tecla-pegada: como el paso de Dash, nada con una ventana de `guardian` delante ni hasta 4 s después (sus
            # tandas del Shell salen a la vez que esto y se llevan el clic del mosaico).
            if guardian_pendiente(texto):
                guardian_visto = time.time()
            if time.time() - guardian_visto < 4:
                reintento = max(reintento, time.time() + 6)
                time.sleep(0.25)
                continue
            def ir_panel(x, y):
                # El panel dice sus sitios como si estuviera a 8 del borde de arriba; con la barra (S10) sale más abajo:
                # dónde, lo dice el compositor.
                capa = re.findall(r"\[compositor\] capa de panel en \((\d+), (\d+)\)", texto)
                y += int(capa[-1][1]) - 8 if capa else 0
                mandar(*["mouse_move -100 -100"] * 12, pausa=0.05)
                pasos = []
                while x > 0 or y > 0:
                    dx, dy = min(x, 100), min(y, 100)
                    pasos.append(f"mouse_move {dx} {dy}")
                    x, y = x - dx, y - dy
                mandar(*pasos, pausa=0.05)
                time.sleep(0.3)
                mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
            def ultima(patron):
                todas_ = re.findall(patron, texto)
                return todas_[-1] if todas_ else None
            def clic_en(sitio):
                if sitio:
                    ir_panel(800 - int(sitio[0]), int(sitio[1]))
            m = re.search(r"\[panel\] abierto; mosaico a \((\d+), (\d+)\)", texto)
            vol = re.search(r"\[panel\] volumen: menos a \((\d+), (\d+)\), más a \((\d+), (\d+)\)", texto)
            editar = ultima(r"\[panel\] se ven: [a-z_ ]+; editar a \((\d+), (\d+)\)")
            # Cada vez que pinta en edición, el panel dice dónde está cada botón, una línea por mosaico con el número de la vez.
            veces = [(int(k), l) for k, l in re.findall(r"\[panel\] edición (\d+): (.*)", texto)]
            edicion = sorted({k for k, _ in veces})
            QUITAR_BLOQUEAR = r"bloquear: subir \(\d+, \d+\) bajar \(\d+, \d+\) quitar"
            def en_edicion(que):
                ultima_vez = "\n".join(l for k, l in veces if edicion and k == edicion[-1])
                g = re.search(que + r" \((\d+), (\d+)\)", ultima_vez)
                return g.groups() if g else None
            espera = {1: m is not None and vol is not None and "[compositor] capa de panel en" in texto, 2: "[centro] modo claro (lo pide el panel)" in texto,
                      3: "[centro] modo oscuro (lo pide el panel)" in texto,
                      4: "[sonido] volumen general: 90 % (lo pide panel)" in texto,
                      5: "[sonido] volumen general: 100 % (lo pide panel)" in texto,
                      6: len(edicion) >= 1 and en_edicion(QUITAR_BLOQUEAR) is not None,
                      7: "[panel] quita bloquear" in texto and len(edicion) >= 2 and en_edicion("hecho") is not None,
                      8: "[panel] hecho: " in texto and "[panel] se ven: " in texto[texto.rfind("[panel] hecho: "):],
                      9: len(edicion) >= 3 and en_edicion("añadir") is not None,
                      10: len(edicion) >= 4 and en_edicion("bloquear: poner") is not None,
                      11: "[panel] pone bloquear" in texto and len(edicion) >= 5 and en_edicion("bloquear: subir") is not None,
                      12: "[panel] sube bloquear" in texto and len(edicion) >= 6 and en_edicion("hecho") is not None,
                      13: texto.count("[panel] hecho: ") >= 2,
                      14: "[panel] cerrado" in texto}[panel]
            if not espera and 2 <= panel <= 14 and guardian_visto >= panel_desde:
                # Salió una ventana de `guardian` tras lo último que se hizo y no llegó lo que se esperaba: se repite.
                panel -= 1
                panel_desde = time.time()
                continue
            if not espera:
                if time.time() > reintento and panel < 14:
                    # No llegó: se cierra el panel (las líneas que falten lo dirán).
                    mandar("sendkey meta_l-a")
                    panel = 14
                    reintento = time.time() + 6
                time.sleep(0.25)
                continue
            if panel in (1, 2) and m:
                if captura_centro:
                    time.sleep(0.6)
                    mandar("screendump " + captura_centro + (".panel.ppm" if panel == 1 else ".panel-claro.ppm"))
                ir_panel(800 - int(m.group(1)), int(m.group(2)))
            elif panel == 3:
                # El volumen general: la pista al 90 % y luego al 100 % (como estaba).
                ir_panel(800 - int(vol.group(1)), int(vol.group(2)))
            elif panel == 4:
                ir_panel(800 - int(vol.group(3)), int(vol.group(4)))
            elif panel in (5, 8):
                if panel == 8 and captura_centro:
                    time.sleep(0.6)
                    mandar("screendump " + captura_centro + ".panel-sin.ppm")
                clic_en(editar)
            elif panel == 6:
                clic_en(en_edicion(QUITAR_BLOQUEAR))
            elif panel == 7:
                if captura_centro:
                    time.sleep(0.6)
                    mandar("screendump " + captura_centro + ".panel-edicion.ppm")
                clic_en(en_edicion("hecho"))
            elif panel == 9:
                clic_en(en_edicion("añadir"))
            elif panel == 10:
                if captura_centro:
                    time.sleep(0.6)
                    mandar("screendump " + captura_centro + ".panel-anadir.ppm")
                clic_en(en_edicion("bloquear: poner"))
            elif panel == 11:
                clic_en(en_edicion("bloquear: subir"))
            elif panel == 12:
                clic_en(en_edicion("hecho"))
            elif panel == 13:
                time.sleep(0.5)
                mandar("sendkey meta_l-a")
            panel += 1
            reintento = time.time() + 6
            panel_desde = time.time()
            # Sin lo de siempre (un clic de más daría otra vuelta al modo) hasta acabar.
            continue
        # S10: la barra y el lanzador, tras el panel (con la sesión de Ana delante, desbloqueada). Un clic en el botón del
        # lanzador lo abre; "ho" busca (queda hola) e Intro lo lanza por `sesiones`. Super sola lo vuelve a abrir y Esc lo
        # cierra. El botón del panel lo abre (la segunda vez que se abre) y otro clic lo cierra. Los botones los dice la
        # barra, que está en (0, 0). Con CAPTURA_BARRA=fichero.ppm: el lanzador abierto (fichero.ppm), con la búsqueda
        # (fichero.busca.ppm) y la barra con el panel (fichero.panel.ppm).
        # La barra de DMS (docs/bitacoras/dms-barra.md), solo para capturas: con CAPTURA_AJUSTES_BARRA=fichero.ppm, la barra
        # al empezar (fichero.sola.ppm) y Ajustes > Barra, que abre el botón derecho sobre la barra (fichero.ppm); Esc la
        # cierra. Pronto (antes de lo demás): la prueba no sale bien así, es solo para ver.
        if os.environ.get("CAPTURA_AJUSTES_BARRA") and not globals().get("ajustes_barra_hecho") and "[barra] botones: " in texto \
                and "[barra] CPU y memoria: " in texto:
            import re
            globals()["ajustes_barra_hecho"] = True
            cab = os.environ["CAPTURA_AJUSTES_BARRA"]
            time.sleep(2)
            mandar("screendump " + cab[:-4] + ".sola.ppm")
            bb = re.search(r"\[barra\] botones: lanzador en \((\d+), (\d+)\)", texto)
            mandar(*["mouse_move -100 -100"] * 20, pausa=0.05)
            mandar(*["mouse_move 100 0"] * 5, f"mouse_move 0 {bb.group(2)}", pausa=0.05)
            mandar("mouse_button 2", "mouse_button 0", pausa=0.1)
            time.sleep(4)
            mandar("sendkey meta_l-up")
            time.sleep(3)
            mandar("screendump " + cab)
            time.sleep(1)
            mandar("sendkey esc")
        if barra == 0 and panel == 15 and "[barra] botones: " in texto:
            barra = 1
            import re
            bb = re.search(r"\[barra\] botones: lanzador en \((\d+), (\d+)\), panel en \((\d+), (\d+)\)", texto)
            def ir_barra(x, y):
                mandar(*["mouse_move -100 -100"] * 20, pausa=0.05)
                pasos = []
                while x > 0 or y > 0:
                    dx, dy = min(x, 100), min(y, 100)
                    pasos.append(f"mouse_move {dx} {dy}")
                    x, y = x - dx, y - dy
                mandar(*pasos, pausa=0.05)
                time.sleep(0.3)
                mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
            time.sleep(0.5)
            ir_barra(int(bb.group(1)), int(bb.group(2)))
            reintento = time.time() + 8
        if 1 <= barra <= 10:
            captura_barra = os.environ.get("CAPTURA_BARRA")
            espera = {1: texto.count("[barra] lanzador abierto") >= 1,
                      2: '[barra] busca "ho": hola' in texto,
                      3: "[sesiones] barra lanza Programs/hola: 0" in texto,
                      4: texto.count("[barra] lanzador abierto") >= 2,
                      5: texto.count("[barra] lanzador cerrado") >= 2,
                      6: "[panel] abierto por 2.ª vez" in texto and texto.count("[compositor] capa de panel en") >= 2,
                      7: texto.count("[panel] cerrado") >= 2,
                      # S27: Super+2 (se ve el 2), el clic en el 1 de la barra (se ve el 1) y las teclas del volumen
                      # en ráfaga: un solo OSD que las junta.
                      8: "[barra] espacios: se ve el 2" in texto,
                      9: "[barra] espacios: se ve el 1" in texto[texto.find("[barra] espacios: se ve el 2"):],
                      10: "[dock] OSD cerrado: " in texto}[barra]
            if barra == 10 and captura_barra and "[dock] OSD volumen" in texto and not globals().get("osd_capturado"):
                globals()["osd_capturado"] = True
                mandar("screendump " + captura_barra[:-4] + ".osd.ppm")
            if not espera:
                if time.time() > reintento:
                    # No llegó: se deja (las líneas que falten lo dirán).
                    barra = 11
                time.sleep(0.25)
                continue
            time.sleep(0.6)
            if barra == 1:
                if captura_barra:
                    mandar("screendump " + captura_barra)
                    time.sleep(0.5)
                mandar("sendkey h", "sendkey o", pausa=0.3)
            elif barra == 2:
                if captura_barra:
                    mandar("screendump " + captura_barra[:-4] + ".busca.ppm")
                    time.sleep(0.5)
                mandar("sendkey ret")
            elif barra == 3:
                mandar("sendkey meta_l")
            elif barra == 4:
                # R4 de docs/RUST_STD_LOOP.md: un programa de Rust con std desde el lanzador (`SYS:Programs/posix-rust`,
                # sin argumentos ni Shell). Lanzarlo cierra el lanzador, como el Esc de antes. Sin él en el disco, Esc.
                if "Programs/posix-rust" in open(os.environ.get("ESPERADOS_GUION", "/dev/null"), errors="replace").read():
                    mandar(*["sendkey " + c for c in "posix"], pausa=0.3)
                    time.sleep(0.8)
                    mandar("sendkey ret")
                else:
                    mandar("sendkey esc")
            elif barra == 5:
                ir_barra(int(bb.group(3)), int(bb.group(4)))
            elif barra == 6:
                if captura_barra:
                    mandar("screendump " + captura_barra[:-4] + ".panel.ppm")
                    time.sleep(0.5)
                ir_barra(int(bb.group(3)), int(bb.group(4)))
            elif barra == 7:
                mandar("sendkey meta_l-2")
            elif barra == 8:
                if captura_barra:
                    mandar("screendump " + captura_barra[:-4] + ".espacio2.ppm")
                    time.sleep(0.5)
                uno = re.findall(r"\[barra\] espacios: se ve el 2 de \d+; el 1 en \((\d+), (\d+)\)", texto)
                if uno:
                    ir_barra(int(uno[-1][0]), int(uno[-1][1]))
            elif barra == 9:
                mandar(*["sendkey volumedown"] * 6, "sendkey volumeup", pausa=0.05)
            barra += 1
            reintento = time.time() + 8
            continue
        # S27: el dock (escondido, abajo en el centro): el ratón en el borde de abajo lo saca; un clic en el primer
        # programa trae su ventana; el botón derecho abre su menú y "Fijar en el dock" lo fija (y lo guarda); el ratón
        # fuera lo esconde. Bloq Mayús dos veces: su OSD (y se queda como estaba). Los sitios los dice el dock. Con
        # CAPTURA_BARRA=fichero.ppm: fichero.dock.ppm (visto), .dock-menu.ppm y .osd-mayus.ppm.
        if dock_paso == 0 and barra == 11 and "[dock] en " in texto:
            import re
            # Hasta el borde de abajo desde la esquina; después, solo movimientos relativos desde donde está (salir del
            # dock lo escondería a los 250 ms).
            def ir_dock(x, y, boton=None):
                global pos_dock
                mandar(*["mouse_move -100 -100"] * 20, pausa=0.05)
                pasos = []
                x0, y0 = x, y
                while x > 0 or y > 0:
                    dx, dy = min(x, 100), min(y, 100)
                    pasos.append(f"mouse_move {dx} {dy}")
                    x, y = x - dx, y - dy
                mandar(*pasos, pausa=0.05)
                pos_dock = (x0, y0)
                time.sleep(0.3)
                if boton:
                    mandar(f"mouse_button {boton}", "mouse_button 0", pausa=0.08)
            def mover_dock(x, y, boton=None):
                global pos_dock
                mandar(f"mouse_move {x - pos_dock[0]} {y - pos_dock[1]}")
                pos_dock = (x, y)
                time.sleep(0.3)
                if boton:
                    mandar(f"mouse_button {boton}", "mouse_button 0", pausa=0.08)
            ancho_dock = int(re.search(r"\[dock\] en [^ ]+ \((\d+)x(\d+)\)", texto).group(1))
            alto_dock = int(re.search(r"\[dock\] en [^ ]+ \((\d+)x(\d+)\)", texto).group(2))
            # Al arrancar el escritorio el dock se ve 5 s y ya dijo "se ve" (con los sitios de entonces): solo cuenta lo que
            # diga desde aquí.
            desde_dock = len(texto)
            ir_dock(ancho_dock // 2, alto_dock + 50)
            pos_dock = (ancho_dock // 2, alto_dock - 1)
            dock_paso = 1
            reintento_dock = time.time() + 8
        if 1 <= dock_paso <= 6:
            captura_barra = os.environ.get("CAPTURA_BARRA")
            desde_mayus = texto.find("[dock] OSD mayusculas")
            espera = {1: "[dock] se ve: " in texto[desde_dock:],
                      2: "[dock] trae la ventana" in texto,
                      3: "[dock] menú de " in texto,
                      4: "[dock] fija " in texto,
                      5: "[dock] se esconde" in texto[texto.find("[dock] fija "):],
                      6: desde_mayus >= 0 and "[dock] OSD cerrado" in texto[desde_mayus:]}[dock_paso]
            if dock_paso == 6 and captura_barra and desde_mayus >= 0 and not globals().get("mayus_capturado"):
                globals()["mayus_capturado"] = True
                mandar("screendump " + captura_barra[:-4] + ".osd-mayus.ppm")
                mandar("sendkey caps_lock")
            if not espera:
                if time.time() > reintento_dock:
                    dock_paso = 7
                time.sleep(0.25)
                continue
            time.sleep(0.6)
            primero = re.search(r"\[dock\] se ve: lanzador en \((\d+), (\d+)\), [^,]+ en \((\d+), (\d+)\)", texto[desde_dock:])
            if dock_paso == 1:
                if captura_barra:
                    mandar("screendump " + captura_barra[:-4] + ".dock.ppm")
                    time.sleep(0.5)
                if primero:
                    mover_dock(int(primero.group(3)), int(primero.group(4)), 1)
            elif dock_paso == 2:
                # El botón derecho en el mismo (el dock va por encima de las ventanas).
                if primero:
                    mover_dock(int(primero.group(3)), int(primero.group(4)), 2)
            elif dock_paso == 3:
                if captura_barra:
                    mandar("screendump " + captura_barra[:-4] + ".dock-menu.ppm")
                    time.sleep(0.5)
                fijar = re.search(r"\[dock\] menú de .*; fijar en \((\d+), (\d+)\)", texto)
                if fijar:
                    mover_dock(int(fijar.group(1)), int(fijar.group(2)), 1)
            elif dock_paso == 4:
                mover_dock(ancho_dock // 2, alto_dock // 2)
            elif dock_paso == 5:
                mandar("sendkey caps_lock")
            dock_paso += 1
            reintento_dock = time.time() + 10
            continue
        # S10, S27 (oleada 3): los avisos, tras la barra (con Ana delante). Se abre el lanzador y se lanza `avisa`, que avisa
        # con acciones: sale el emergente (arriba en el centro, como en el DMS de shiva) y se pulsa su botón "Deshacer", que
        # le llega a `avisa`. La campana abre el centro de avisos; se pasa a la pestaña Historial, "Borrar todo" lo vacía y
        # la campana lo cierra. Con la sesión bloqueada, se espera. Los sitios los dicen la barra (en su capa) y el
        # compositor (dónde sale cada capa). Con CAPTURA_AVISOS=fichero.ppm: el emergente (fichero.ppm), el centro
        # (fichero.centro.ppm), el historial (fichero.hist.ppm) y vacío (fichero.vacio.ppm).
        if avisos_paso == 0 and barra == 11 and dock_paso >= 7 and "[barra] campana en (" in texto and "[avisador] inundar" in texto:
            avisos_paso = 1
            reintento_avisos = time.time() + 10
        if 1 <= avisos_paso <= 12:
            import re
            def ultimo_a(t):
                return texto.rfind(t)
            if ultimo_a("[guardian] sesión bloqueada") > max(ultimo_a("[guardian] desbloqueado"), ultimo_a("[guardian] entra ")):
                time.sleep(0.25)
                reintento_avisos = time.time() + 10
                continue
            captura_avisos = os.environ.get("CAPTURA_AVISOS")
            bb = re.search(r"\[barra\] botones: lanzador en \((\d+), (\d+)\)", texto)
            ca = re.search(r"\[barra\] campana en \((\d+), (\d+)\)", texto)
            rl = re.search(r"\[barra\] reloj en \((\d+), (\d+)\)", texto)
            # El compositor dice dónde sale cada capa con el nombre de su cliente (la barra): la del emergente es la primera
            # tras su línea, y la del centro, igual. (Unión de union-dms: definida antes de usarla; si no, la primera
            # vuelta de este paso paraba el guion con un NameError y no se llegaba ni a los avisos ni al explorador.)
            def capa_tras(marca):
                i = texto.rfind(marca)
                return re.findall(r"\[compositor\] capa de barra en \((-?\d+), (-?\d+)\)", texto[i:]) if i >= 0 else []
            capa_dash = capa_tras("[barra] Dash abierto")
            dash_sitios = re.findall(r"\[barra\] Dash: tarjeta de .*siguiente \((\d+), (\d+)\)", texto)
            emergente = re.findall(r'\[barra\] emergente \d+ de avisa: "Copia terminada".*Deshacer \((\d+), (\d+)\)', texto)
            capa_aviso = capa_tras('de avisa: "Copia terminada"')
            capa_centro = capa_tras("[barra] centro de avisos abierto")
            def sitio_centro(nombre, linea):
                m = re.findall(r"%s.*: %s \((\d+), (\d+)\)" % (re.escape(linea), nombre), texto)
                return m[-1] if m else None
            def clic_en(x, y):
                mandar(*["mouse_move -100 -100"] * 20, pausa=0.05)
                pasos = []
                while x > 0 or y > 0:
                    dx, dy = min(x, 100), min(y, 100)
                    pasos.append(f"mouse_move {dx} {dy}")
                    x, y = x - dx, y - dy
                mandar(*pasos, pausa=0.05)
                time.sleep(0.3)
                mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
            def en_centro(nombre, linea):
                s_ = sitio_centro(nombre, linea)
                x0, y0 = capa_centro[0]
                clic_en(int(x0) + int(s_[0]), int(y0) + int(s_[1]))
            # Lo que se espera antes de cada paso: 1 nada; 2 el lanzador abierto; 3 la búsqueda; 4 el emergente de `avisa`
            # en pantalla; 5 su acción, en `avisa`; 6 el centro abierto; 7 en la pestaña Historial; 8 borrado; 9 cerrado.
            espera = {1: True,
                      2: texto.count("[barra] lanzador abierto") >= 3,
                      3: '[barra] busca "avisa": avisa' in texto,
                      4: len(emergente) >= 1 and len(capa_aviso) >= 1,
                      5: "[avisa] acción pulsada: deshacer" in texto,
                      6: "[barra] centro de avisos abierto" in texto and len(capa_centro) >= 1,
                      7: "[barra] centro de avisos: pestaña Historial" in texto,
                      8: "[barra] centro de avisos: Borrar todo (historial)" in texto,
                      9: "[barra] centro de avisos cerrado" in texto,
                      # S27: el Dash del reloj: el reloj lo abre; el mes siguiente; Esc lo cierra.
                      10: "[barra] Dash abierto" in texto and len(capa_dash) >= 1 and len(dash_sitios) >= 1,
                      11: "[barra] Dash: el calendario va al" in texto,
                      12: "[barra] Dash cerrado" in texto}[avisos_paso]
            if not espera:
                if time.time() > reintento_avisos:
                    # No llegó: se deja (las líneas que falten lo dirán). Sin dejar nada abierto ni el cursor encima de la
                    # barra: los clics de siempre volvían a abrir el centro de avisos, que tapaba Ajustes, y el paso del
                    # desplegable no podía abrir su menú.
                    avisos_paso = 99
                    mandar("sendkey esc")
                    ir_a(790, 590)
                time.sleep(0.25)
                continue
            time.sleep(0.6)
            if avisos_paso == 1:
                clic_en(int(bb.group(1)), int(bb.group(2)))
            elif avisos_paso == 2:
                mandar("sendkey a", "sendkey v", "sendkey i", "sendkey s", "sendkey a", pausa=0.3)
            elif avisos_paso == 3:
                mandar("sendkey ret")
            elif avisos_paso == 4:
                # La animación de entrada (350 ms) y la captura; el ratón encima para el tiempo del emergente.
                time.sleep(0.6)
                if captura_avisos:
                    mandar("screendump " + captura_avisos)
                    time.sleep(0.5)
                x0, y0 = capa_aviso[0]
                bx, by = emergente[-1]
                clic_en(int(x0) + int(bx), int(y0) + int(by))
            elif avisos_paso == 5:
                clic_en(int(ca.group(1)), int(ca.group(2)))
            elif avisos_paso == 6:
                time.sleep(0.6)
                if captura_avisos:
                    mandar("screendump " + captura_avisos[:-4] + ".centro.ppm")
                    time.sleep(0.5)
                en_centro("Historial", "[barra] centro de avisos abierto")
            elif avisos_paso == 7:
                time.sleep(0.4)
                if captura_avisos:
                    mandar("screendump " + captura_avisos[:-4] + ".hist.ppm")
                    time.sleep(0.5)
                en_centro("Borrar todo", "[barra] centro de avisos: pestaña Historial")
            elif avisos_paso == 8:
                time.sleep(0.4)
                if captura_avisos:
                    mandar("screendump " + captura_avisos[:-4] + ".vacio.ppm")
                    time.sleep(0.5)
                clic_en(int(ca.group(1)), int(ca.group(2)))
            elif avisos_paso == 9:
                clic_en(int(rl.group(1)), int(rl.group(2)))
            elif avisos_paso == 10:
                time.sleep(0.6)
                if captura_avisos:
                    mandar("screendump " + captura_avisos[:-4] + ".dash.ppm")
                    time.sleep(0.5)
                x0, y0 = capa_dash[0]
                sx, sy = dash_sitios[-1]
                clic_en(int(x0) + int(sx), int(y0) + int(sy))
            elif avisos_paso == 11:
                time.sleep(0.4)
                if captura_avisos:
                    mandar("screendump " + captura_avisos[:-4] + ".dash-mes.ppm")
                    time.sleep(0.5)
                mandar("sendkey esc")
            elif avisos_paso == 12:
                # El cursor, abajo a la derecha, donde los clics de siempre (que siguen, hacia abajo a la derecha) no dan
                # en nada: desde la campana volverían a abrir el centro y el panel.
                ir_a(790, 590)
                avisos_paso = 99
                continue
            avisos_paso += 1
            reintento_avisos = time.time() + 10
            continue
        # Con una sesión bloqueada, el teclado es de la pantalla de bloqueo: lo del selector espera (si no, sus Intro
        # de reintento caían allí como contraseñas vacías).
        def ultimo(t):
            return texto.rfind(t)
        # Bloqueada desde cualquiera de sus avisos hasta que se desbloquea o entra alguien. El bloqueo que pide `pide` ("se
        # bloquea la sesión de ...") no cuenta hasta que se cumple: guardian lo deja pendiente hasta acabar sus 40 s de
        # preguntas, y contarlo antes dejaba el selector un minuto sin teclas, encima del menú de Ajustes.
        bloqueo_desde = max(ultimo("[guardian] sesión bloqueada"), ultimo("pantalla de bloqueo pintada"),
                            ultimo("pantalla de entrada pintada"))
        bloqueado_ahora = bloqueo_desde > max(ultimo("[guardian] desbloqueado"), ultimo("[guardian] entra "))
        # El explorador de archivos, al final (tras la barra), con la sesión de Ana delante y sin bloquear: el doble clic
        # en el icono de SYS: del Workbench lo abre; luego DeCarla (no se lista), Atrás, Programs, hola (lo lanza
        # `sesiones`), sus Propiedades (por SYS: no se cambian), la carpeta personal, Privado como lista, las
        # Propiedades de nota.txt (comentario y Archivado), buscar escribiendo, carpeta nueva (y un nombre que no vale),
        # copiar y pegar, cambiar el nombre (F2), la papelera y restaurar, las miniaturas de Wallpapers, una pestaña, otra
        # ventana con el camino escrito (Ctrl+L), moverla por su barra y arrastrar un fichero a la primera. Los sitios
        # los dicen el compositor (dónde salió cada ventana) y el explorador (dónde quedó cada cosa dentro). Con
        # CAPTURA_EXPLORADOR=prefijo: prefijo.ppm (Wallpapers con miniaturas), .lista, .info, .copia y .dos.
        if ex == 0 and barra == 11 and not bloqueado_ahora and "[workbench] icono de Home en (" in texto and "[compositor] capa de workbench en (" in texto and "[explorador] listo" in texto:
            ex = 1
            reintento = time.time() + ESPERA_EX
        if 1 <= ex < 90:
            import re
            captura_ex = os.environ.get("CAPTURA_EXPLORADOR")
            def ultima(patron):
                t = re.findall(patron, texto)
                return t[-1] if t else None
            def ir_ex(x, y):
                mandar(*["mouse_move -100 -100"] * 22, pausa=0.02)
                pasos = []
                while x > 0 or y > 0:
                    dx, dy = min(x, 100), min(y, 100)
                    pasos.append(f"mouse_move {dx} {dy}")
                    x, y = x - dx, y - dy
                mandar(*pasos, pausa=0.03)
                time.sleep(0.3)
            def clic_ex():
                mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
            def doble_ex():
                mandar("mouse_button 1", "mouse_button 0", "mouse_button 1", "mouse_button 0", pausa=0.08)
            def escribir_ex(t):
                # Como `teclear`, sin el Intro del final.
                mandar(*[("sendkey spc" if c == " " else "sendkey shift-" + c.lower() if c.isupper() else "sendkey shift-7" if c == "/" else "sendkey shift-dot" if c == ":" else "sendkey " + c) for c in t], pausa=0.15)
            def tecla_ex(*t):
                mandar(*["sendkey " + x for x in t], pausa=0.25)
            def capa_ex():
                c = ultima(r"\[compositor\] capa de workbench en \((\d+), (\d+)\)")
                return (int(c[0]), int(c[1])) if c else (0, 40)
            def icono_ex(nombre):
                c = ultima(r"\[workbench\] (?:en pantalla: \d+x\d+, )?icono de " + nombre + r" en \((\d+), (\d+)\)")
                cx, cy = capa_ex()
                return (cx + int(c[0]), cy + int(c[1])) if c else None
            def origen_ex(n):
                t = re.findall(r"\[compositor\] ventana de explorador en \((\d+), (\d+)\)", texto)
                if len(t) < n:
                    return None
                dx, dy = ex_mov.get(n, (0, 0))
                return (int(t[n - 1][0]) + dx, int(t[n - 1][1]) + dy)
            def en_ex(n, que, linea=r"(?:rejilla|lista)"):
                o = origen_ex(n)
                g = ultima(r"\[explorador\] ventana " + str(n) + r", " + linea + r": (?:[^\n]*?; )?" + re.escape(que) + r" en \((\d+), (\d+)\)")
                return (o[0] + int(g[0]), o[1] + int(g[1])) if o and g else None
            def en_menu(n, que):
                return en_ex(n, que, "menú")
            def cuenta(t):
                return texto.count(t)
            espera = {1: "[explorador] ventana 1 en SYS:," in texto and origen_ex(1),
                      2: "[explorador] no abre SYS:DeCarla: -12" in texto,
                      3: cuenta("[explorador] ventana 1 en SYS:,") >= 2,
                      4: "[explorador] ventana 1 en SYS:Programs," in texto,
                      5: "[explorador] lanza Programs/hola" in texto,
                      6: "[explorador] ventana 1, menú:" in texto,
                      7: "[explorador] ventana 1, propiedades:" in texto,
                      8: "[explorador] ventana 1: diálogo cancelado" in texto,
                      9: "[explorador] ventana 1 en Home:," in texto,
                      10: "[explorador] ventana 1 en Home:Privado," in texto,
                      11: "[explorador] ventana 1 como lista" in texto,
                      12: "[explorador] ventana 1: por Tamano" in texto,
                      13: "[explorador] Propiedades de Home:Privado/nota.txt" in texto and cuenta("[explorador] ventana 1, propiedades:") >= 2,
                      14: "[explorador] guarda Home:Privado/nota.txt" in texto,
                      15: cuenta("[explorador] ventana 1 en Home:,") >= 2,
                      16: "[explorador] búsqueda de \"nota\" acabada" in texto,
                      17: cuenta("[explorador] ventana 1 en Home:,") >= 3,
                      18: "[explorador] crea la carpeta Home:Viaje: 0" in texto,
                      19: "[explorador] ventana 1: el nombre \"..\" no vale" in texto,
                      20: "[explorador] copia 2 elementos" in texto,
                      21: "[explorador] ventana 1 en Home:Viaje," in texto,
                      22: "[explorador] acabado: Copiar 2 elementos a Viaje" in texto,
                      23: "[explorador] cambia el nombre de Home:Viaje/grande.txt a \"texto grande.txt\": 0" in texto,
                      24: "[explorador] acabado: Mover \"texto grande.txt\" a la papelera" in texto,
                      25: "[explorador] ventana 1 en Papelera," in texto,
                      26: cuenta("[explorador] ventana 1, menú:") >= 2,
                      27: "[explorador] acabado: Restaurar" in texto,
                      28: "[explorador] ventana 1 en Home:Wallpapers," in texto,
                      29: "[explorador] miniatura de Home:Wallpapers/" in texto,
                      30: "[explorador] ventana 1: pestaña nueva (2 pestañas)" in texto,
                      31: "[explorador] ventana 1: cierra una pestaña (1 quedan)" in texto,
                      32: cuenta("[explorador] ventana 1 en Home:Privado,") >= 2,
                      33: "[explorador] ventana 2 en pantalla" in texto and origen_ex(2),
                      34: "[explorador] ventana 2: camino escrito \"Home/../DeCarla\": no vale" in texto,
                      35: "[explorador] ventana 2 en Home:Viaje," in texto,
                      36: True,
                      37: "[explorador] acabado: Mover \"datos.bin\" a Privado" in texto,
                      38: "[explorador] cierra la ventana 2" in texto,
                      39: "[explorador] sin ventanas abiertas" in texto,
                      # S43: buscar en los archivos desde el menú de la barra (Super, "nota", Intro en la última fila).
                      40: texto.count("[barra] lanzador abierto") > globals().get("lanzador_ex", 1 << 30),
                      41: '[barra] busca "nota": ' in texto,
                      42: '[explorador] buscar "nota" desde el menú: en la ventana 3' in texto and origen_ex(3),
                      43: cuenta("[explorador] sin ventanas abiertas") >= 2}
            if ex > 1 and not espera.get(ex - 1, True):
                if time.time() > reintento:
                    if ex - 1 in (2, 3, 5, 9, 10) and ex_repetido != ex:
                        # Los de un clic en la rejilla, una vez más: con el PC a carga 80 se perdió el de "Atrás" (27beda3c).
                        ex_repetido = ex
                        ex -= 1
                        continue
                    # No llegó: se deja (las líneas que falten lo dirán).
                    ex = 99
                time.sleep(0.25)
                continue
            time.sleep(0.6)
            sitio = None
            if ex == 1:
                sitio = icono_ex("SYS")
                if sitio:
                    ir_ex(*sitio)
                    doble_ex()
            elif ex in (2, 5, 10):
                sitio = en_ex(1, {2: "DeCarla", 5: "hola", 10: "Privado"}[ex])
                if sitio:
                    ir_ex(*sitio)
                    doble_ex()
            elif ex == 4:
                # Paso 2 de las asignaciones: SYS: tiene ya todos sus cajones y Programs no cabe a la vista; se va por su
                # nombre, como en el Amiga (Ctrl+L y "SYS:Programs").
                sitio = True
                tecla_ex("ctrl-l")
                time.sleep(0.4)
                tecla_ex("ctrl-a")
                escribir_ex("SYS:Programs")
                tecla_ex("ret")
            elif ex == 3:
                sitio = en_ex(1, "Atrás")
                if sitio:
                    ir_ex(*sitio)
                    clic_ex()
            elif ex == 6:
                sitio = en_ex(1, "hola")
                if sitio:
                    ir_ex(*sitio)
                    mandar("mouse_button 2", "mouse_button 0", pausa=0.08)
            elif ex == 7:
                sitio = en_menu(1, "Propiedades")
                if sitio:
                    ir_ex(*sitio)
                    clic_ex()
            elif ex == 8:
                sitio = en_ex(1, "Cerrar", "propiedades")
                if sitio:
                    ir_ex(*sitio)
                    clic_ex()
            elif ex == 9:
                sitio = en_ex(1, "lugar Home")
                if sitio:
                    ir_ex(*sitio)
                    clic_ex()
            elif ex == 11:
                sitio = en_ex(1, "Vista")
                if sitio:
                    ir_ex(*sitio)
                    clic_ex()
            elif ex == 12:
                if captura_ex:
                    mandar("screendump " + captura_ex + ".lista.ppm")
                    time.sleep(0.5)
                sitio = en_ex(1, "columna Tamano")
                if sitio:
                    ir_ex(*sitio)
                    clic_ex()
            elif ex == 13:
                # Otra vez por nombre (la columna Nombre), y Ctrl+I en nota.txt.
                nombre = en_ex(1, "columna Nombre")
                if nombre:
                    ir_ex(*nombre)
                    clic_ex()
                    time.sleep(0.6)
                sitio = en_ex(1, "nota.txt")
                if sitio:
                    ir_ex(*sitio)
                    clic_ex()
                    time.sleep(0.4)
                    tecla_ex("ctrl-i")
            elif ex == 14:
                sitio = en_ex(1, "campo", "propiedades")
                if sitio:
                    ir_ex(*sitio)
                    clic_ex()
                    time.sleep(0.4)
                    escribir_ex("nota de Ana")
                    time.sleep(0.4)
                    archivado = en_ex(1, "Archivado", "propiedades")
                    if archivado:
                        ir_ex(*archivado)
                        clic_ex()
                    time.sleep(0.4)
                    if captura_ex:
                        mandar("screendump " + captura_ex + ".info.ppm")
                        time.sleep(0.5)
                    guardar = en_ex(1, "Guardar", "propiedades")
                    if guardar:
                        ir_ex(*guardar)
                        clic_ex()
            elif ex == 15:
                sitio = True
                tecla_ex("backspace")
            elif ex == 16:
                sitio = True
                escribir_ex("nota")
            elif ex == 17:
                sitio = True
                tecla_ex("esc")
            elif ex == 18:
                sitio = True
                tecla_ex("ctrl-shift-n")
                time.sleep(0.6)
                tecla_ex("ctrl-a")
                escribir_ex("Viaje")
                tecla_ex("ret")
            elif ex == 19:
                sitio = True
                tecla_ex("ctrl-shift-n")
                time.sleep(0.6)
                tecla_ex("ctrl-a", "dot", "dot", "ret")
                time.sleep(0.6)
                tecla_ex("esc")
            elif ex == 20:
                sitio = en_ex(1, "datos.bin")
                if sitio:
                    ir_ex(*sitio)
                    clic_ex()
                    time.sleep(0.4)
                    # Ctrl+abajo mueve sin elegir, Ctrl+espacio elige: datos.bin y grande.txt (frio.bin va en medio).
                    tecla_ex("ctrl-down", "ctrl-down", "ctrl-spc", "ctrl-c")
            elif ex == 21:
                sitio = en_ex(1, "Viaje")
                if sitio:
                    ir_ex(*sitio)
                    doble_ex()
            elif ex == 22:
                sitio = True
                tecla_ex("ctrl-v")
                if captura_ex:
                    time.sleep(0.2)
                    mandar("screendump " + captura_ex + ".copia.ppm")
            elif ex == 23:
                sitio = en_ex(1, "grande.txt")
                if sitio:
                    ir_ex(*sitio)
                    clic_ex()
                    time.sleep(0.4)
                    tecla_ex("f2")
                    time.sleep(0.6)
                    escribir_ex("texto grande")
                    tecla_ex("ret")
            elif ex == 24:
                sitio = True
                tecla_ex("delete")
            elif ex == 25:
                if captura_ex:
                    time.sleep(0.3)
                    mandar("screendump " + captura_ex + ".papelera.ppm")
                    time.sleep(0.5)
                sitio = en_ex(1, "lugar Papelera")
                if sitio:
                    ir_ex(*sitio)
                    clic_ex()
            elif ex == 26:
                sitio = en_ex(1, "texto grande.txt")
                if sitio:
                    ir_ex(*sitio)
                    mandar("mouse_button 2", "mouse_button 0", pausa=0.08)
            elif ex == 27:
                sitio = en_menu(1, "Restaurar")
                if sitio:
                    ir_ex(*sitio)
                    clic_ex()
            elif ex == 28:
                sitio = True
                tecla_ex("ctrl-l")
                time.sleep(0.4)
                tecla_ex("ctrl-a")
                escribir_ex("Home/Wallpapers")
                tecla_ex("ret", "ctrl-1")
            elif ex == 29:
                # Las miniaturas, una a una: se espera a la primera y un poco más.
                sitio = True
                time.sleep(4)
                if captura_ex:
                    mandar("screendump " + captura_ex + ".ppm")
                    time.sleep(0.5)
                tecla_ex("ctrl-t")
            elif ex == 30:
                sitio = True
                # Plan de iconos, parte 3: en la pestaña nueva, los `.info` de la caja Amiga (uno de cada formato y uno
                # roto) y el volumen con su `Disk.info`. Con CAPTURA_EXPLORADOR: .amiga y .amiga-raiz.
                tecla_ex("ctrl-l")
                time.sleep(0.4)
                tecla_ex("ctrl-a")
                escribir_ex("Amiga:Iconos")
                tecla_ex("ret")
                fin_iconos = time.time() + 10
                while time.time() < fin_iconos and "[explorador] icono de Amiga:Iconos/Roto.info" not in open(serie, errors="replace").read():
                    time.sleep(0.3)
                time.sleep(0.6)
                if captura_ex:
                    mandar("screendump " + captura_ex + ".amiga.ppm")
                    time.sleep(0.5)
                tecla_ex("ctrl-l")
                time.sleep(0.4)
                tecla_ex("ctrl-a")
                escribir_ex("Amiga:")
                tecla_ex("ret")
                time.sleep(2)
                if captura_ex:
                    mandar("screendump " + captura_ex + ".amiga-raiz.ppm")
                    time.sleep(0.5)
                tecla_ex("ctrl-w")
            elif ex == 31:
                sitio = True
                tecla_ex("ctrl-l")
                time.sleep(0.4)
                tecla_ex("ctrl-a")
                escribir_ex("Home/Privado")
                tecla_ex("ret")
            elif ex == 32:
                sitio = True
                tecla_ex("ctrl-n")
            elif ex == 33:
                sitio = True
                tecla_ex("ctrl-l")
                time.sleep(0.4)
                tecla_ex("ctrl-a")
                escribir_ex("Home/")
                tecla_ex("dot", "dot")
                escribir_ex("/DeCarla")
                tecla_ex("ret")
            elif ex == 34:
                sitio = True
                tecla_ex("ctrl-l")
                time.sleep(0.4)
                tecla_ex("ctrl-a")
                # Paso 2 de las asignaciones: con su nombre, como en el Amiga (lo resuelve su tabla de nombres).
                escribir_ex("Home:Viaje")
                tecla_ex("ret")
            elif ex == 35:
                # La segunda ventana, por su barra (el título "Archivos"), 300 a la derecha.
                o = origen_ex(2)
                if o:
                    sitio = True
                    ir_ex(o[0] + 120, o[1] + 26)
                    mandar("mouse_button 1")
                    time.sleep(0.6)
                    mandar(*["mouse_move 30 0"] * 10, pausa=0.05)
                    time.sleep(0.3)
                    mandar("mouse_button 0")
                    # Dónde acabó de verdad (lo dice el compositor al soltar): si empezó a arrastrar tarde, se movió
                    # menos de 300, y suponer 300 dejaba el arrastre siguiente encima de la segunda ventana ("aquí no").
                    ex_mov[2] = (300, 0)
                    fin_mov = time.time() + 5
                    while time.time() < fin_mov:
                        texto = open(serie, errors="replace").read()
                        m = re.findall(r"\[compositor\] arrastre: [^\n]*; acaba en \((-?\d+), (-?\d+)\)", texto)
                        t2 = re.findall(r"\[compositor\] ventana de explorador en \((\d+), (\d+)\)", texto)
                        if m and len(t2) >= 2:
                            ex_mov[2] = (int(m[-1][0]) - int(t2[1][0]), int(m[-1][1]) - int(t2[1][1]))
                            break
                        time.sleep(0.2)
            elif ex == 36:
                # Arrastrar datos.bin de la segunda ventana a la carpeta de la primera (Privado), por la parte que se ve.
                desde = en_ex(2, "datos.bin")
                o1 = origen_ex(1)
                if desde and o1:
                    sitio = True
                    ir_ex(*desde)
                    mandar("mouse_button 1")
                    time.sleep(0.3)
                    x, y = desde
                    hx, hy = o1[0] + 290, o1[1] + 330
                    # Lejos del borde de la segunda ventana (su sombra y el borde de redimensionar se llevan el soltar):
                    # a 30 px de ella como poco, sin salir de la zona de ficheros de la primera (desde +240).
                    o2 = origen_ex(2)
                    if o2 and hx > o2[0] - 30:
                        hx = max(o1[0] + 240, o2[0] - 30)
                    pasos = []
                    while (x, y) != (hx, hy):
                        dx = max(-25, min(25, hx - x))
                        dy = max(-25, min(25, hy - y))
                        pasos.append(f"mouse_move {dx} {dy}")
                        x, y = x + dx, y + dy
                    mandar(*pasos, pausa=0.05)
                    time.sleep(0.4)
                    if captura_ex:
                        mandar("screendump " + captura_ex + ".arrastre.ppm")
                        time.sleep(0.5)
                    mandar("mouse_button 0")
            elif ex == 37:
                sitio = True
                if captura_ex:
                    time.sleep(0.5)
                    mandar("screendump " + captura_ex + ".dos.ppm")
                    time.sleep(0.5)
                tecla_ex("ctrl-w")
            elif ex == 38:
                o1 = origen_ex(1)
                if o1:
                    sitio = True
                    ir_ex(o1[0] + 560, o1[1] + 380)
                    clic_ex()
                    time.sleep(0.4)
                    tecla_ex("ctrl-w")
            elif ex == 39:
                sitio = True
            elif ex == 40:
                # S43: el menú de la barra con Super; "nota" deja solo la fila de buscarlo en los archivos.
                sitio = True
                globals()["lanzador_ex"] = texto.count("[barra] lanzador abierto")
                tecla_ex("meta_l")
            elif ex == 41:
                sitio = True
                escribir_ex("nota")
            elif ex == 42:
                sitio = True
                tecla_ex("ret")
            elif ex == 43:
                # La ventana de la búsqueda, cerrada (un clic en ella para darle el teclado y Ctrl+W).
                o3 = origen_ex(3)
                if o3:
                    sitio = True
                    ir_ex(o3[0] + 300, o3[1] + 300)
                    clic_ex()
                    time.sleep(0.4)
                    tecla_ex("ctrl-w")
            elif ex == 44:
                # Cerrada la ventana de la búsqueda, el foco vuelve a Ventana A o a Ventana B (según cuál arrancó antes):
                # su "a" (la de fondo no se manda mientras van estos pasos, y al acabar llegaba tarde: Ajustes ya se había
                # llevado el foco). Si no, un clic en (80, 100), donde solo están ellas dos, se lo da a una.
                sitio = True
                tras = texto[texto.rfind("[explorador] sin ventanas abiertas"):]
                if "[barra] título: Ventana A" not in tras and "[barra] título: Ventana B" not in tras:
                    ir_ex(80, 100)
                    clic_ex()
                    time.sleep(0.4)
                tecla_ex("a")
            if sitio is None:
                # No se sabe dónde: se deja.
                ex = 99
                continue
            ex += 1
            reintento = time.time() + ESPERA_EX
            continue
        # Si el selector ya se rindió (un minuto sin elegir: con el PC cargado, la sesión siguió bloqueada todo ese rato),
        # el guion no le espera más: si no, sus pasos hacían `continue` para siempre y no llegaba ni a Super+L. Sus líneas
        # faltarán y lo dirán.
        if selector in (1, 2, 17, 18) and "[selector] el usuario no elige nada" in texto:
            selector, espera_carpeta, escribiendo = 3, time.time() + 15, "Elegir carpeta"
        if selector in (4, 5) and "[selector] el usuario no elige carpeta" in texto:
            selector, escribiendo = 6, None
        if bloqueado_ahora and selector in (1, 2, 4, 5, 17, 18):
            reintento = max(reintento, time.time() + 4)
        # U5: la ventana del selector. Mientras está, nada de lo de siempre (un clic podría caer en Cancelar). Primero un
        # Intro sin nada elegido, que no debe abrir nada; luego flecha abajo hasta Privado (el primer cajón) e Intro para
        # entrar; dentro, Fin (el último, nota.txt; el primero es "../") e Intro.
        if not bloqueado_ahora and selector == 0 and "[selector] ventana de abrir en pantalla" in texto:
            time.sleep(0.5)
            # Antes, que tenga el teclado: si no lo dice la barra, un clic en su cabecera (`traer_selector`). Si el paso de
            # Ajustes pulsó en Ajustes justo después de salir el selector, se lo quitó; con la máquina cargada, una
            # ventana de la caja Amiga también (guion-firme: las flechas le llegaban a ella y entraba en otro cajón). Sin
            # el teclado en 6 s, sigue con el reintento de abajo (el Intro sin nada elegido no se habrá probado: faltará).
            selector = 1
            escribiendo = "Abrir"
            if not traer_selector("Abrir", 6):
                reintento = 0
                time.sleep(0.25)
                continue
            time.sleep(0.3)
            mandar("sendkey ret", para="Abrir")
            time.sleep(0.5)
            # Uno abajo: los cajones van primero, y `Privado` es el único de `Pruebas` (S44, parte 2d).
            mandar("sendkey down", para="Abrir")
            time.sleep(0.3)
            mandar("sendkey ret", para="Abrir")
            reintento = time.time() + 4
        if not bloqueado_ahora and selector == 1:
            if "[selector] entra en Pruebas/Privado" not in texto:
                # Si una pregunta de `guardian` (que toma el teclado) o la ventana del centro de control (sale en (168, 180),
                # encima) se llevó las teclas, otra vez: antes, un clic arriba a la izquierda del selector, que el centro
                # no tapa (empieza 32 más a la derecha), para devolverle el teclado; Inicio (el primero) y uno abajo
                # hasta Privado.
                if time.time() > reintento:
                    reintento = time.time() + 4
                    if traer_selector("Abrir", 3):
                        time.sleep(0.3)
                        mandar("sendkey home", para="Abrir")
                        time.sleep(0.3)
                        mandar("sendkey down", pausa=0.3, para="Abrir")
                        time.sleep(0.3)
                        mandar("sendkey ret", para="Abrir")
                time.sleep(0.25)
                continue
            # Dentro, Retroceso sube a Pruebas; y otra vez abajo e Intro para volver a entrar.
            if not bloqueado_ahora and selector == 1 and "[selector] sube a Pruebas," not in texto:
                time.sleep(0.5)
                if not (traer_selector("Abrir", 3) and mandar("sendkey backspace", para="Abrir")):
                    time.sleep(0.25)
                    continue
                selector = 17
                reintento = time.time() + 4
        if not bloqueado_ahora and selector == 17:
            if "[selector] sube a Pruebas," not in texto and time.time() < reintento:
                time.sleep(0.25)
                continue
            time.sleep(0.5)
            if not (traer_selector("Abrir", 3) and mandar("sendkey down", "sendkey ret", pausa=0.3, para="Abrir")):
                reintento = time.time() + 4
                time.sleep(0.25)
                continue
            selector = 18
            reintento = time.time() + 4
        if not bloqueado_ahora and selector == 18:
            if texto.count("[selector] entra en Pruebas/Privado") < 2 and time.time() < reintento:
                time.sleep(0.25)
                continue
            selector = 2
            time.sleep(0.5)
            # Dentro, con el ratón: doble clic en la segunda fila (nota.txt; la primera es "../"). Dónde: lo dicen el
            # compositor (la ventana) y el selector (su lista). Si no se sabe, con el teclado: Fin e Intro.
            import re
            v = re.search(r"\[compositor\] ventana de selector en \((\d+), (\d+)\)", selector_aqui(texto))
            l = re.search(r"\[selector\] lista en \((\d+), (\d+)\)", selector_aqui(texto))
            if v and l:
                f = fila_de("selector")
                x, y = int(v.group(1)) + int(l.group(1)) + 60, int(v.group(2)) + int(l.group(2)) + f + f // 2
                mandar(*["mouse_move -100 -100"] * 12, pausa=0.05)
                pasos = []
                while x > 0 or y > 0:
                    dx, dy = min(x, 100), min(y, 100)
                    pasos.append(f"mouse_move {dx} {dy}")
                    x, y = x - dx, y - dy
                mandar(*pasos, pausa=0.05)
                time.sleep(0.3)
                # Un clic solo marca la fila; con la captura, la ventana así.
                mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
                if captura_selector:
                    time.sleep(0.7)
                    mandar("screendump " + captura_selector)
                time.sleep(0.8)
                mandar("mouse_button 1", "mouse_button 0", "mouse_button 1", "mouse_button 0", pausa=0.08)
            elif traer_selector("Abrir", 3):
                mandar("sendkey end", para="Abrir")
                time.sleep(0.3)
                mandar("sendkey ret", para="Abrir")
            reintento = time.time() + 4
        if not bloqueado_ahora and selector == 2:
            if "[selector] el usuario " not in texto:
                if time.time() > reintento:
                    reintento = time.time() + 4
                    if traer_selector("Abrir", 3):
                        mandar("sendkey end", para="Abrir")
                        time.sleep(0.3)
                        mandar("sendkey ret", para="Abrir")
                time.sleep(0.25)
                continue
            selector = 3
            espera_carpeta = time.time() + 15
            # Lo de fondo, callado hasta que salga la de elegir carpeta (un clic de fondo caería en su Cancelar), o 45 s
            # más tras los 15 de esperarla sin hacer nada más.
            escribiendo = "Elegir carpeta"
        # U5: la carpeta para guardar (el hostil pide "carpeta"): abajo una vez (Privado, el único cajón), Intro para entrar y, ya
        # dentro, clic en "Elegir esta carpeta" (los botones del kit no toman el teclado).
        # El hostil la pide justo después de lo de antes: hasta que sale, nada de lo de siempre (un clic caería en Cancelar).
        if not bloqueado_ahora and selector == 3 and "[selector] ventana de elegir carpeta en pantalla" not in texto and time.time() < espera_carpeta:
            time.sleep(0.25)
            continue
        if selector == 3 and escribiendo and "[selector] ventana de elegir carpeta en pantalla" not in texto and time.time() > espera_carpeta + 45:
            escribiendo = None
        if not bloqueado_ahora and selector == 3 and "[selector] ventana de elegir carpeta en pantalla" in texto:
            # guion-firme: antes, que tenga el teclado (si no, un clic en su cabecera). Con la máquina cargada, el clic
            # del paso de la ventana Amiga (que corre cuando esto deja de esperar) se lo llevó: las flechas e Intro
            # fueron a la ventana Amiga, y luego los Intro de cada reintento, a Ajustes ("Nombre guardado"); el selector
            # se rindió al minuto.
            # Sin el teclado en 6 s, sigue con el reintento de abajo.
            selector = 4
            escribiendo = "Elegir carpeta"
            # Las veces que ya entró en Pruebas/Privado (el flujo de antes también entra): hace falta una más.
            entradas_antes = texto.count("[selector] entra en Pruebas/Privado")
            if not traer_selector("Elegir carpeta", 6):
                reintento = 0
                time.sleep(0.25)
                continue
            time.sleep(0.5)
            # Inicio primero: la fila marcada, la primera, aunque algo la moviera.
            mandar("sendkey home", "sendkey down", pausa=0.3, para="Elegir carpeta")
            time.sleep(0.3)
            mandar("sendkey ret", para="Elegir carpeta")
            reintento = time.time() + 4
        if not bloqueado_ahora and selector == 4:
            if texto.count("[selector] entra en Pruebas/Privado") <= entradas_antes:
                if time.time() > reintento:
                    reintento = time.time() + 4
                    # Otra vez entera (si se perdieron las flechas, Intro solo entraría en otro cajón), con el teclado.
                    if traer_selector("Elegir carpeta", 3):
                        mandar("sendkey home", "sendkey down", pausa=0.3, para="Elegir carpeta")
                        time.sleep(0.3)
                        mandar("sendkey ret", para="Elegir carpeta")
                time.sleep(0.25)
                continue
            selector = 5
            import re
            v = re.findall(r"\[compositor\] ventana de selector en \((\d+), (\d+)\)", selector_aqui(texto))
            b = re.search(r"\[selector\] botón Elegir en \((\d+), (\d+)\)", selector_aqui(texto))
            if v and b:
                x, y = int(v[-1][0]) + int(b.group(1)), int(v[-1][1]) + int(b.group(2))
                time.sleep(0.5)
                if captura_selector:
                    mandar("screendump " + captura_selector + ".carpeta.ppm")
                    time.sleep(0.5)
                mandar(*["mouse_move -100 -100"] * 12, pausa=0.05)
                pasos = []
                while x > 0 or y > 0:
                    dx, dy = min(x, 100), min(y, 100)
                    pasos.append(f"mouse_move {dx} {dy}")
                    x, y = x - dx, y - dy
                mandar(*pasos, pausa=0.05)
                time.sleep(0.3)
                mandar("mouse_button 1", "mouse_button 0", pausa=0.08)
            reintento = time.time() + 4
        if not bloqueado_ahora and selector == 5:
            if "[selector] el usuario elige la carpeta" not in texto and "[selector] el usuario no elige carpeta" not in texto:
                time.sleep(0.25)
                if time.time() < reintento:
                    continue
            selector = 6
            escribiendo = None
        if bloqueo == 0 and "[guardian] pantalla de bloqueo pintada" in texto:
            bloqueo = 1
            time.sleep(0.5)
            teclear("mala")
            # La segunda, cuando `guardian` ya dijo que la primera era mala (no a ciegas: se perdían teclas).
            for _ in range(40):
                time.sleep(0.25)
                if "contraseña mala en la pantalla de bloqueo" in open(serie, errors="replace").read():
                    break
            time.sleep(0.3)
            teclear("clave de Carla")
        if bloqueo == 1:
            if "[guardian] desbloqueado" not in texto:
                time.sleep(0.5)
                continue
            bloqueo = 2
        # Después, la pantalla de entrada (U3): el nombre y la contraseña de Ana.
        if bloqueo == 2 and "[guardian] pantalla de entrada pintada" in texto:
            bloqueo = 3
            time.sleep(0.5)
            # Primero alguien que no existe; cuando `guardian` dice que no, Ana con su contraseña.
            antes = open(serie, errors="replace").read().count("contraseña mala en la pantalla")
            teclear("Nadie")
            time.sleep(0.5)
            teclear("x")
            for _ in range(40):
                time.sleep(0.25)
                if open(serie, errors="replace").read().count("contraseña mala en la pantalla") > antes:
                    break
            time.sleep(0.3)
            teclear("Ana")
            time.sleep(0.5)
            teclear("clave de Ana")
        if bloqueo == 3:
            if "[guardian] entra " not in texto:
                time.sleep(0.5)
                continue
            bloqueo = 4
        # U6: el cambio rápido de usuario. Tras entrar Ana, `guardian` bloquea su sesión: Esc, "Carla" y su contraseña
        # (entra Carla con Ana detrás). Luego bloquea la de Carla: Esc, "Ana" y la suya (vuelve Ana). Mientras se teclea
        # y hasta que entra, nada de lo de siempre.
        if cambio in (0, 1) and bloqueo == 4 and texto.count("pantalla de bloqueo pintada") >= 2 + cambio:
            quien, clave = (("Carla", "clave de Carla"), ("Ana", "clave de Ana"))[cambio]
            captura_cambio = os.environ.get("CAPTURA_CAMBIO") if cambio == 0 else None
            time.sleep(0.5)
            if captura_cambio:
                mandar("screendump " + captura_cambio)
                time.sleep(0.5)
            mandar("sendkey esc")
            for _ in range(40):
                time.sleep(0.25)
                if open(serie, errors="replace").read().count("[guardian] cambio de usuario: se pide el nombre") > cambio:
                    break
            time.sleep(0.3)
            teclear(quien)
            time.sleep(0.8)
            if captura_cambio:
                mandar("screendump " + captura_cambio[:-4] + ".nombre.ppm")
                time.sleep(0.5)
            teclear(clave)
            cambio += 1
        if cambio in (1, 2) and texto.count("[guardian] cambio de usuario: entra ") < cambio:
            time.sleep(0.25)
            continue
        # Y el bloqueo por tiempo (U3): 3 s más de teclas tras pedir `guardian` el aviso, y luego nada hasta que bloquea;
        # entonces, una contraseña mala y la de Ana.
        if bloqueo == 4 and "[guardian] esperando " in texto:
            bloqueo, quieto = 5, time.time() + 3
        if bloqueo == 5 and time.time() >= quieto:
            # La cuarta: antes, la de Carla y las dos del cambio de usuario (U6).
            if texto.count("pantalla de bloqueo pintada") < 4:
                time.sleep(0.25)
                continue
            bloqueo = 6
            time.sleep(0.5)
            antes = texto.count("contraseña mala en la pantalla de bloqueo")
            teclear("mala")
            for _ in range(40):
                time.sleep(0.25)
                if open(serie, errors="replace").read().count("contraseña mala en la pantalla de bloqueo") > antes:
                    break
            time.sleep(0.3)
            teclear(clave_de_ana(open(serie, errors="replace").read()))
        if bloqueo == 6:
            if texto.count("[guardian] desbloqueado") < 2:
                time.sleep(0.5)
                continue
            bloqueo = 7
        # U3: bloquear con la tecla. `guardian` espera un aviso de 60 s; Super+L lo da ya. Con la pantalla de bloqueo,
        # una mala y la de Ana (y nada de las teclas de siempre, que irían a ella).
        if bloqueo == 7 and "[guardian] esperando 60000 ms" in texto:
            bloqueo = 8
            time.sleep(1)
            mandar("sendkey meta_l-alt-l")
        if bloqueo == 8:
            if texto.count("pantalla de bloqueo pintada") < 5:
                time.sleep(0.25)
                continue
            bloqueo = 9
            time.sleep(0.5)
            antes = texto.count("contraseña mala en la pantalla de bloqueo")
            teclear("mala")
            for _ in range(40):
                time.sleep(0.25)
                if open(serie, errors="replace").read().count("contraseña mala en la pantalla de bloqueo") > antes:
                    break
            time.sleep(0.3)
            teclear(clave_de_ana(open(serie, errors="replace").read()))
        if bloqueo == 9:
            if texto.count("[guardian] desbloqueado") < 3:
                time.sleep(0.5)
                continue
            bloqueo = 10
        # H5: la ventana Amiga de la caja (`caja/pruebas68k/ventana.c`). Cuando la caja dice que está en pantalla y el
        # compositor dónde, con CAPTURA_AMIGA=fichero.ppm la pantalla así (sin preguntas encima), y después un clic en su
        # gadget de cerrar, que Intuition dibuja dentro del búfer, arriba a la izquierda (20 x 11: se pulsa en (10, 5)):
        # la ventana recibe IDCMP_CLOSEWINDOW de verdad. Después el cursor vuelve a donde lo tenían los pasos de siempre. Nunca con una
        # pregunta de `guardian` en pantalla, y antes, a que se conteste la de `pide` (sale mientras la ventana está
        # abierta): el clic le quitaría el teclado y su "s" no llegaría. Si no se contesta en 30 s, sin esperarla (la
        # ventana se cierra sola a los 40). Tampoco con el menú de Ajustes abriéndose. Sin esperar dentro de la vuelta.
        pregunta_abierta = texto.count("[guardian] pregunta en pantalla: ") > texto.count("El usuario dice ")
        libre_para_amiga = not bloqueado_ahora and menu != 1 and not pregunta_abierta
        if amiga == 0 and "[caja-amiga] ventana Amiga en pantalla" in texto and not pregunta_abierta:
            import re
            v_amiga = re.search(r"\[compositor\] ventana de caja-amiga en \((\d+), (\d+)\)", texto)
            if v_amiga:
                amiga, amiga_desde = 1, time.time()
                # La captura, enseguida: luego sale Ajustes encima.
                if os.environ.get("CAPTURA_AMIGA"):
                    time.sleep(0.3)
                    mandar("screendump " + os.environ["CAPTURA_AMIGA"])
        elif amiga == 1 and libre_para_amiga and (
                "¿pide puede usar eco? El usuario dice" in texto or time.time() - amiga_desde > 30):
            import re
            amiga = 2
            ir_a(*cerrar_amiga(int(v_amiga.group(1)), int(v_amiga.group(2)),
                               re.search(r"ventana Amiga en pantalla \((\d+)x\d+(?:, a (\d+)x)?(, con la barra de DashOS)?\)", texto)))
            mandar("mouse_button 1", "mouse_button 0", pausa=0.1)
            w = re.search(r"\[compositor\] ventana de ajustes en \((\d+), (\d+)\)", texto)
            if menu == 2:
                ir_a(790, 590)
            elif ajustes and w:
                ir_a(int(w.group(1)) + 196, int(w.group(2)) + 196)
            else:
                ir_a(10 * paso, 5 * paso)
        # La ventana del programa de Dash (`caja/pruebas68k/dash/caja_ventana.dash`), después de la de ventana.exe y de
        # hola.exe: cuando dice que está dibujada, la captura (CAPTURA_DASH=fichero.ppm) y un clic en su gadget de cerrar,
        # que el programa mira con window_check_close() cada décima de segundo. Dónde está: lo último que dice el
        # compositor de una ventana de la caja desde que acabó hola.exe.
        if amiga == 2 and dash_amiga == 0 and libre_para_amiga:
            import re
            corte = texto.find("[caja-amiga] Dash hola.exe acabó")
            if corte >= 0 and "[caja-amiga] dash: ventana abierta y dibujada" in texto[corte:]:
                v_dash = list(re.finditer(r"\[compositor\] ventana de caja-amiga en \((\d+), (\d+)\)", texto[corte:]))
                if v_dash:
                    dash_amiga = 1
                    x, y = int(v_dash[-1].group(1)), int(v_dash[-1].group(2))
                    if os.environ.get("CAPTURA_DASH"):
                        time.sleep(0.5)
                        mandar("screendump " + os.environ["CAPTURA_DASH"])
                        time.sleep(0.5)
                    ir_a(*cerrar_amiga(x, y, list(re.finditer(r"ventana Amiga en pantalla \((\d+)x\d+(?:, a (\d+)x)?(, con la barra de DashOS)?\)", texto[corte:]))[-1]))
                    mandar("mouse_button 1", "mouse_button 0", pausa=0.1)
                    w = re.search(r"\[compositor\] ventana de ajustes en \((\d+), (\d+)\)", texto)
                    if menu == 2:
                        ir_a(790, 590)
                    elif ajustes and w:
                        ir_a(int(w.group(1)) + 196, int(w.group(2)) + 196)
                    else:
                        ir_a(10 * paso, 5 * paso)
        # Mientras el selector espera teclas, no: el clic en Ajustes le quitaría el teclado y sus teclas irían a
        # Ajustes (con el PC lento, Ajustes sale después del selector).
        # S28: ni con una pregunta de `guardian` en pantalla (las de la caja Amiga salen a esta hora) ni con la sesión
        # bloqueada: se llevarían el teclado, también Super+Arriba. Si sale una pregunta mientras, se repite.
        # Con el sitio que le dio el compositor ya dicho (con más programas al arrancar, como el explorador, esa línea
        # puede salir después que la de Ajustes, y el clic iba al sitio de siempre: encima de su campo).
        # firefox-firme: si Super+Arriba no maximizó Ajustes (con el PC cargado, una ventana de la caja Amiga sale a esta
        # hora y se lleva el teclado, y con él el atajo), otra vez, hasta tres.
        if ajustes and ajustes_desde and "[ajustes] el compositor pide 800x560" not in texto \
                and time.time() - ajustes_desde > 8 and ajustes_intentos < 3:
            ajustes, ajustes_intentos = False, ajustes_intentos + 1
        if not ajustes and "[ajustes] ventana del kit en pantalla" in texto and "[compositor] ventana de ajustes en (" in texto and selector not in (1, 2, 4, 5, 17, 18) and libre_caja and not bloqueado_ahora:
            ajustes = True
            preguntas_antes = texto.count("[guardian] pregunta en pantalla: ")
            # El clic, a (296, 26) de la esquina de Ajustes (en (400, 130) con la ventana en (104, 104)): a la derecha de su
            # título, donde no hay nada que pulsar (el foco sigue en su campo; a (196, 196) está su Cancelar). Después, el
            # cursor vuelve a (196, 196) de su esquina, como antes. Dónde está la ventana lo dice el compositor (con la
            # barra de la pantalla, S10, la cascada empieza más abajo).
            import re
            v = re.search(r"\[compositor\] ventana de ajustes en \((\d+), (\d+)\)", texto)
            vx, vy = (int(v.group(1)), int(v.group(2))) if v else (104, 104)
            def ir_a(x, y):
                mandar(*["mouse_move -100 -100"] * 12, pausa=0.05)
                pasos = []
                while x > 0 or y > 0:
                    dx, dy = min(x, 100), min(y, 100)
                    pasos.append(f"mouse_move {dx} {dy}")
                    x, y = x - dx, y - dy
                mandar(*pasos, pausa=0.05)
            ir_a(vx + 296, vy + 26)
            mandar("mouse_button 1", "mouse_button 0", pausa=0.1)
            ir_a(vx + 196, vy + 196)
            # guion-firme: sus teclas, solo con el teclado en Ajustes (lo dice la barra; hasta 3 s tras el clic). Si no le
            # llega (otra ventana salió encima), otra vuelta, hasta tres. Y la "a" de su campo la manda este paso, ya con
            # el teclado: antes era la de fondo, que le llegaba cuando le tocara (con la máquina cargada, después de
            # otras teclas que no eran para ella).
            def teclado_ajustes(plazo):
                fin = time.time() + plazo
                while teclado_en(open(serie, errors="replace").read()) != "Ajustes del kit":
                    if time.time() >= fin:
                        return False
                    time.sleep(0.2)
                return True
            if not teclado_ajustes(3):
                if ajustes_intentos < 3:
                    ajustes, ajustes_intentos = False, ajustes_intentos + 1
            else:
                if "[ajustes] el campo dice: " not in texto:
                    mandar("sendkey a", para="Ajustes del kit")
                time.sleep(0.5)
                if mandar("sendkey meta_l-up", para="Ajustes del kit"):
                    time.sleep(2)
                    teclado_ajustes(3)
                    mandar("sendkey meta_l-down", para="Ajustes del kit")
                ajustes_desde = time.time()
                time.sleep(1)
                if open(serie, errors="replace").read().count("[guardian] pregunta en pantalla: ") > preguntas_antes:
                    ajustes = False
        # El desplegable de Ajustes, cuando su campo ya tiene su "a" (antes, un clic en él se llevaría las "a"): el cursor
        # a la esquina y al desplegable (donde lo dicen el compositor y Ajustes), un clic abre el menú; con
        # CAPTURA_MENU=fichero.ppm, la pantalla así; un clic en la segunda opción la elige. El cursor va después abajo a la
        # derecha: desde (300, 300), los clics de siempre (+10, +5 cada medio segundo) caían en el desplegable, lo abrían
        # y lo cerraban, y la captura final podía salir con el menú abierto.
        # Sin el centro de control encima (sale en (200, 200) y taparía el desplegable): antes de que se anuncie, o ya
        # cerrado. Tampoco con la ventana del selector esperando teclas: también lo taparía.
        sin_centro = "[guardian] el centro de control abrirá" not in texto or "[centro] cerrado" in texto
        # Sin esperar dentro de la vuelta (antes se esperaba hasta 10 s aquí, y con reintentos 30: el guion no atendía
        # nada más y, con el PC lento, Super+L llegaba tarde): menu 1 = clic dado, esperando el menú; 2 = elegida.
        # Ni con una pregunta de `guardian` en pantalla (`libre_caja`): sale encima y se lleva el teclado, y el menú se
        # cierra (firefox-firme: con el PC cargado, las de la caja Amiga salían justo entre abrir el menú y elegir).
        # Ni con una ventana de la caja Amiga en pantalla (las pruebas de Dash de ARM): con el kit compacto, el desplegable
        # queda donde sale la suya (264, 344) y el clic le llegaba a ella. Lo dice la última lista de ventanas del dock.
        sin_amiga = "amiga:" not in texto[texto.rfind("[dock] ventanas: "):].split("\n", 1)[0]
        # Un bloqueo de la sesión (U6: lo piden `cambio` y `guardian`, no el guion) con el menú abierto o recién elegido lo
        # cierra, y el clic en la opción cae en la pantalla de bloqueo: otra vez al desbloquear, sin contarlo.
        if menu in (1, 2) and bloqueo_desde > menu_marca and "[ajustes] el desplegable dice: " not in texto:
            menu = 0
        # S58: ni durante la prueba de `cambio` (U6: desde que `guardian` desbloquea y la lanza hasta su captura con
        # Carla delante): el reintento, que sube Ajustes, tapaba su ventana, y mientras el guion movía el cursor (unos
        # 2,5 s) la captura de Ana llegaba tarde, con su sesión ya bloqueada.
        sin_cambio = "[guardian] desbloqueado con la contraseña buena" not in texto or "[cambio] Carla delante (" in texto
        # Ni mientras la caja Amiga pasa sus pruebas: abre y cierra ventanas una tras otra, y con el menú ya abierto una
        # salía encima justo al elegir; el clic le llegaba a ella y el paso no volvía a intentarse (faltaba "el
        # desplegable dice" y todo lo que el guion hace después: unas 80 líneas). Su última prueba es la de fuera de su
        # memoria; tras ella no abre más ventanas.
        caja_quieta = "[inicio] caja-amiga lanzado" not in texto or "programas caen y la caja sigue" in texto
        # Ni con el centro de avisos o el Dash de la barra abiertos: son capas encima de todo y se llevan los clics.
        sin_capas_barra = texto.rfind("[barra] centro de avisos abierto") <= texto.rfind("[barra] centro de avisos cerrado") \
            and texto.rfind("[barra] Dash abierto") <= texto.rfind("[barra] Dash cerrado")
        # Ni con el panel, al revés.
        if ajustes and menu == 0 and not 1 <= panel <= 14 and sin_centro and sin_amiga and sin_cambio and caja_quieta and sin_capas_barra and libre_caja and not bloqueado_ahora and not selector_espera and "[ajustes] el campo dice: DashOSa" in texto:
            import re
            v = re.search(r"\[compositor\] ventana de ajustes en \((\d+), (\d+)\)", texto)
            d = re.search(r"\[ajustes\] desplegable en \((\d+), (\d+)\)", texto)
            if v and d:
                menu = 1
                menu_desde = time.time()
                menu_marca = len(texto)
                menus_antes = texto.count("[ajustes] menú abierto; la segunda opción en (")
                # S58: al reintentar, antes un clic donde no hay nada que pulsar (a (296, 26) de su esquina, como al
                # principio): sube Ajustes. Las ventanas que salieron mientras tanto podían taparla: la de Dash, en
                # cascada, caía justo encima del desplegable y de sus opciones, y los tres intentos le llegaban a ella.
                if menu_veces:
                    ir_a(int(v.group(1)) + 296, int(v.group(2)) + 26)
                    mandar("mouse_button 1", "mouse_button 0", pausa=0.1)
                    time.sleep(0.5)
                menu_veces += 1
                ir_a(int(v.group(1)) + int(d.group(1)), int(v.group(2)) + int(d.group(2)))
                if os.environ.get("CAPTURA_MENU"):
                    mandar("screendump " + os.environ["CAPTURA_MENU"].replace(".ppm", f"-abrir{menu_intentos}-{int(time.time()) % 1000}.ppm"))
                mandar("mouse_button 1", "mouse_button 0", pausa=0.1)
                ir_a(790, 590)
        elif menu == 1 and not bloqueado_ahora:
            import re
            abiertos = re.findall(r"\[ajustes\] menú abierto; la segunda opción en \((\d+), (\d+)\)", texto)
            if len(abiertos) > menus_antes and not libre_caja:
                # Una pregunta salió con el menú abierto: se cierra; otra vez cuando se conteste.
                menu_intentos += 1
                menu = 0
            elif len(abiertos) > menus_antes and sin_amiga:
                v = re.search(r"\[compositor\] ventana de ajustes en \((\d+), (\d+)\)", texto)
                o = abiertos[-1]
                if os.environ.get("CAPTURA_MENU"):
                    mandar("screendump " + os.environ["CAPTURA_MENU"])
                ir_a(int(v.group(1)) + int(o[0]), int(v.group(2)) + int(o[1]))
                if os.environ.get("CAPTURA_MENU"):
                    mandar("screendump " + os.environ["CAPTURA_MENU"].replace(".ppm", "-encima.ppm"))
                mandar("mouse_button 1", "mouse_button 0", pausa=0.1)
                if os.environ.get("CAPTURA_MENU"):
                    time.sleep(0.5)
                    mandar("screendump " + os.environ["CAPTURA_MENU"].replace(".ppm", "-despues.ppm"))
                ir_a(790, 590)
                menu = 2
                menu_desde = time.time()
            elif len(abiertos) > menus_antes and time.time() - menu_desde < 90:
                # Abierto, con una ventana de la caja Amiga en pantalla: se espera a que se vaya, con el menú abierto
                # (pulsar otra vez el desplegable lo cerraría).
                pass
            elif time.time() - menu_desde > 6 and menu_intentos < 3:
                # No se abrió (algo lo tapaba, o el PC va lento): otra vez, hasta tres. Si lo tapaba una ventana de la
                # caja Amiga, no cuenta (el clic le llegó a ella).
                menu_intentos += 0 if not sin_amiga else 1
                menu = 0
            elif time.time() - menu_desde > 6:
                # Tres veces sin abrirse: se deja (faltará "el desplegable dice"). Antes se quedaba aquí, con el menú
                # "por abrirse", y el guion ya no hacía nada más: faltaban también el explorador, dash-ventana y lo demás.
                menu = 3
                mandar("sendkey esc")
                ir_a(790, 590)
            if menu == 1:
                # Con el menú abierto o por abrirse, nada de lo de siempre: un clic fuera lo cierra sin elegir.
                time.sleep(0.25)
                continue
        elif menu == 2 and "[ajustes] el desplegable dice: " not in texto and time.time() - menu_desde > 6 and menu_intentos < 3:
            # El clic en la segunda opción no la eligió (otra ventana o una pregunta lo tapó): otra vez, desde abrirlo
            # (sin contarlo si salió una ventana de la caja Amiga).
            menu_intentos += 0 if not sin_amiga else 1
            menu = 0
        elif menu == 2 and "[ajustes] el desplegable dice: " not in texto and time.time() - menu_desde > 6:
            # Tres veces sin elegirse: se deja, como arriba.
            menu = 3
        paso += 1
        ordenes = ["mouse_move 10 5"]
        # guion-firme: con un paso escribiendo en una ventana (`escribiendo`), ni el clic ni la "a": le llegarían a ella.
        if paso >= 15 and not escribiendo:
            ordenes += ["mouse_button 1", "mouse_button 0"]
        # Ni la "a" con el teclado en la ventana de `dash-ventana`, que lo coge al abrirse: iba a su campo, y con él a
        # lista.txt, que salía con más bytes de los que se esperan.
        # Ni en la del explorador: si su paso se rindió, cada "a" era una búsqueda más en todo el disco, y el resto iba más lento.
        if not escribiendo and teclado_en(open(serie, errors="replace").read()) not in ("Dash en DashOS", "Dash on DashOS", "Archivos", "Files"):
            ordenes.append("sendkey a")
        mandar(*ordenes, pausa=0.05)
    except OSError:
        pass
    time.sleep(0.5)
PY
    TECLAS_PID=$!
fi
# Con GUION=programa.py, ese guion con el monitor, los segundos y la salida serie (`tools/guion_instalar.py`: pulsa un
# botón de la ventana "Instalar DashOS").
if [ -n "${GUION:-}" ]; then
    python3 -I "$GUION" "$MONITOR" "$SEGUNDOS" "$SALIDA" >/dev/null 2>"${GUION_ERRORES:-/dev/null}" &
    GUION_PID=$!
fi
# Multimonitor: con MULTI=prefijo, `tools/guion_multimonitor.py` (las teclas y el ratón de `make arranque-virt-2`, sin
# el guion de arriba).
if [ -n "${MULTI:-}" ]; then
    python3 -I "$(dirname "$0")/guion_multimonitor.py" "$MONITOR" "$SEGUNDOS" "$SALIDA" "$MULTI" >/dev/null 2>&1 &
    MULTI_PID=$!
fi
# La terminal de la caja Linux (H9): con CAJA_LINUX=prefijo, `tools/guion_caja_linux.py` teclea en ella (y la captura
# en prefijo.ppm y prefijo.png). CAJA_MODO=arch: el guion de Arch Linux ARM (systemd, red por DHCP, pacman).
if [ -n "${CAJA_LINUX:-}" ]; then
    rm -f "$CAJA_LINUX.fallo"
    python3 -I "$(dirname "$0")/guion_caja_linux.py" "$MONITOR" "$SEGUNDOS" "$SALIDA" "$CAJA_LINUX" "${CAJA_MODO:-busybox}" >/dev/null 2>&1 &
    CAJA_PID=$!
fi
# S27, oleada 3: con DMS_CAPTURAS=prefijo, `tools/guion_dms.py` entra, avisa, abre el centro de avisos, el Dash y el
# centro de control, y los captura (docs/bitacoras/dms-avisos.md).
if [ -n "${DMS_CAPTURAS:-}" ]; then
    python3 -I "$(dirname "$0")/guion_dms.py" "$MONITOR" "$SEGUNDOS" "$SALIDA" "$DMS_CAPTURAS" >/dev/null 2>&1 &
fi
# Los discos del escritorio (rama dock-discos): con DISCOS_CAPTURAS=prefijo, `tools/guion_discos.py` entra y los
# captura (quietos, el ratón encima, la onda, el menú, Información, el explorador y los ajustes en marcha).
if [ -n "${DISCOS_CAPTURAS:-}" ]; then
    python3 -I "$(dirname "$0")/guion_discos.py" "$MONITOR" "$SEGUNDOS" "$SALIDA" "$DISCOS_CAPTURAS" >/dev/null 2>&1 &
fi
# Rama `fondos`: con FONDOS_CAPTURAS=prefijo, `tools/guion_fondos.py` entra, cambia de fondo con cada transición, abre la
# herramienta de fondos y pone cada fondo animado, con capturas y lo que gasta cada uno (`make arranque-virt-fondos`).
if [ -n "${FONDOS_CAPTURAS:-}" ]; then
    python3 -I "$(dirname "$0")/guion_fondos.py" "$MONITOR" "$SEGUNDOS" "$SALIDA" "$FONDOS_CAPTURAS" >/dev/null 2>&1 &
fi
# S57: con SELECTOR_CAPTURAS=prefijo, `tools/guion_selector.py` entra y usa el selector de fondos (Amiga+W): las tres
# vistas, la vista previa, el color, buscar, quedarse con uno y volver (`make arranque-virt-selector`).
if [ -n "${SELECTOR_CAPTURAS:-}" ]; then
    python3 -I "$(dirname "$0")/guion_selector.py" "$MONITOR" "$SEGUNDOS" "$SALIDA" "$SELECTOR_CAPTURAS" >/dev/null 2>&1 &
fi
# El Shell nativo en pantalla: con SHELL_CAPTURAS=prefijo, `tools/guion_shell.py` entra, abre el Shell desde el
# lanzador, teclea en él y lo captura en cada momento (`make arranque-virt-shell`).
if [ -n "${SHELL_CAPTURAS:-}" ]; then
    python3 -I "$(dirname "$0")/guion_shell.py" "$MONITOR" "$SEGUNDOS" "$SALIDA" "$SHELL_CAPTURAS" >/dev/null 2>&1 &
    SHELL_PID=$!
fi
# S35, el dominio con un aparato USB: con DOMINIO_USB=<el -device del adaptador>, `tools/guion_dominio_usb.py` lo
# desenchufa y lo enchufa cuando lo pide la prueba (`make arranque-virt-dominio`).
if [ -n "${DOMINIO_USB:-}" ]; then
    python3 -I "$(dirname "$0")/guion_dominio_usb.py" "$MONITOR" "$SEGUNDOS" "$SALIDA" "$DOMINIO_USB" >/dev/null 2>"${GUION_ERRORES:-/dev/null}" &
    DOMINIO_USB_PID=$!
fi
# Plan de iconos, parte 3: con ICONOS_CAPTURAS=prefijo, `tools/guion_iconos.py` (`make arranque-virt-iconos`).
if [ -n "${ICONOS_CAPTURAS:-}" ]; then
    python3 -I "$(dirname "$0")/guion_iconos.py" "$MONITOR" "$SEGUNDOS" "$SALIDA" "$ICONOS_CAPTURAS" >/dev/null 2>&1 &
    ICONOS_PID=$!
fi
# S10, los menús: con MENUS_CAPTURAS=prefijo, `tools/guion_menus.py` (`make arranque-virt-menus`).
if [ -n "${MENUS_CAPTURAS:-}" ]; then
    python3 -I "$(dirname "$0")/guion_menus.py" "$MONITOR" "$SEGUNDOS" "$SALIDA" "$MENUS_CAPTURAS" >/dev/null 2>&1 &
    MENUS_PID=$!
fi
# Rama sonido-pro: con SONIDO_CAPTURAS=prefijo, `tools/guion_sonido.py` (`make arranque-virt-sonido`): el mezclador,
# el visualizador y los controles de medios, con capturas.
if [ -n "${SONIDO_CAPTURAS:-}" ]; then
    python3 -I "$(dirname "$0")/guion_sonido.py" "$MONITOR" "$SEGUNDOS" "$SALIDA" "$SONIDO_CAPTURAS" >/dev/null 2>&1 &
    SONIDO_PID=$!
fi
# Rama cuentas-2: con CUENTAS_CAPTURAS=prefijo, `tools/guion_cuentas.py` (`make arranque-virt-cuentas`).
if [ -n "${CUENTAS_CAPTURAS:-}" ]; then
    python3 -I "$(dirname "$0")/guion_cuentas.py" "$MONITOR" "$SEGUNDOS" "$SALIDA" "$CUENTAS_CAPTURAS" >/dev/null 2>&1 &
    CUENTAS_PID=$!
fi
# Se para en cuanto han salido todas las líneas esperadas, en cualquier orden (o al acabar el tiempo); el orden se
# mira después. Antes se paraba en la última del fichero, y con procesos que acaban a su ritmo (W8, K7) la última en
# el fichero no siempre es la última en salir. Con CAPTURA=fichero.ppm, antes guarda la pantalla (U4).
LINEAS=$(mktemp)
grep -v '^#' "$ESPERADOS" | grep -v '^$' | sed 's/^~//' > "$LINEAS"
todas() {
    local texto
    texto=$(sed -e 's/\x1b\[[0-9;]*[A-Za-z]//g' -e 's/\r//g' "$SALIDA")
    while IFS= read -r l; do
        grep -qF -- "$l" <<< "$texto" || return 1
    done < "$LINEAS"
}
# Con REINICIO, lo que tiene que salir tras pulsar Reiniciar, y otro arranque del kernel.
reiniciada() {
    local texto
    texto=$(sed -e 's/\x1b\[[0-9;]*[A-Za-z]//g' -e 's/\r//g' "$SALIDA")
    [ "$(grep -cF -- "DashOS en marcha con" <<< "$texto")" -ge 2 ] || return 1
    grep -v '^#' "$REINICIO" | grep -v '^$' | sed 's/^~//' | while IFS= read -r l; do
        grep -qF -- "$l" <<< "$texto" || exit 1
    done
}
CAPTURADA=
# Con el guion de la caja Linux (CAJA_LINUX): cuando acaba, lo que falta ya no va a salir. Se espera un poco por las
# últimas líneas (las del apagado de la caja) y se para, en vez de seguir hasta el tope (con el de Wayland, 75 minutos):
# GRACIA_GUION segundos (300 de serie), o 30 si el guion dejó dicho que algo falló (PREFIJO.fallo, con el motivo).
GUION_ACABO=
while kill -0 "$QEMU" 2>/dev/null; do
    if [ -n "${CAJA_PID:-}" ] && [ -z "$GUION_ACABO" ] && ! kill -0 "$CAJA_PID" 2>/dev/null; then
        GUION_ACABO=$SECONDS
    fi
    if [ -n "$GUION_ACABO" ]; then
        GRACIA=${GRACIA_GUION:-300}
        [ -s "$CAJA_LINUX.fallo" ] && GRACIA=30
        if [ $((SECONDS - GUION_ACABO)) -ge "$GRACIA" ] && ! todas; then
            echo "El guion de la caja Linux acabó hace $GRACIA s y faltan líneas: se para la prueba (a los $SECONDS s)"
            kill "$QEMU" 2>/dev/null
            break
        fi
    fi
    # Con REINICIO, tras la captura se da la señal al guion y se espera al segundo arranque (`todas` ya no se mira).
    if [ -n "$CAPTURADA" ] && [ -n "${REINICIO:-}" ]; then
        [ -e "$REINICIO_SENAL" ] || touch "$REINICIO_SENAL"
        if reiniciada; then
            kill "$QEMU" 2>/dev/null
            break
        fi
    elif todas; then
        # ESPERA_FIN (segundos, 0,5 de serie): lo que se deja correr la máquina tras la última línea esperada antes de
        # pararla (`prueba_instalador_arm.py`, escenario moviendo: el corte cae a mitad de resize2fs).
        sleep "${ESPERA_FIN:-0.5}"
        if [ -n "${CAPTURA:-}" ]; then
            # Un segundo para que el compositor pinte lo último (tras desbloquear, U3, vuelve a componer todo).
            sleep 1
            python3 -I -c 'import socket,sys,time; s=socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); s.sendall(("screendump "+sys.argv[2]+"\n").encode()); time.sleep(1)' "$MONITOR" "$CAPTURA"
        fi
        CAPTURADA=1
        if [ -z "${REINICIO:-}" ]; then
            kill "$QEMU" 2>/dev/null
            break
        fi
    fi
    sleep 0.5
done
wait "$QEMU" 2>/dev/null
[ -n "${TECLAS_PID:-}" ] && kill "$TECLAS_PID" 2>/dev/null
[ -n "${DOMINIO_USB_PID:-}" ] && kill "$DOMINIO_USB_PID" 2>/dev/null
[ -n "${MULTI_PID:-}" ] && kill "$MULTI_PID" 2>/dev/null
[ -n "${GUION_PID:-}" ] && kill "$GUION_PID" 2>/dev/null
[ -n "${CAJA_PID:-}" ] && kill "$CAJA_PID" 2>/dev/null
[ -n "${SHELL_PID:-}" ] && kill "$SHELL_PID" 2>/dev/null
[ -n "${MENUS_PID:-}" ] && kill "$MENUS_PID" 2>/dev/null
[ -n "${CUENTAS_PID:-}" ] && kill "$CUENTAS_PID" 2>/dev/null
# Lo que escribe EDK2 lleva secuencias de escape de terminal: fuera, para comparar el texto.
sed -e 's/\x1b\[[0-9;]*[A-Za-z]//g' -e 's/\r//g' "$SALIDA" > "$SALIDA.txt"

FALLO=0
DESDE=1
while IFS= read -r ESPERADO; do
    [ -z "$ESPERADO" ] && continue
    case "$ESPERADO" in \#*) continue;; esac
    case "$ESPERADO" in
        \~*)
            if ! grep -qF -- "${ESPERADO#\~}" "$SALIDA.txt"; then
                echo "FALTA: ${ESPERADO#\~}"; FALLO=1; break
            fi
            continue;;
    esac
    N=$(tail -n +"$DESDE" "$SALIDA.txt" | grep -nF -m1 -- "$ESPERADO" | cut -d: -f1)
    if [ -z "$N" ]; then
        echo "FALTA: $ESPERADO"
        FALLO=1
        break
    fi
    DESDE=$((DESDE + N))
done < "$ESPERADOS"

# Con REINICIO: sus líneas, en orden, tras la última de los esperados; y el segundo arranque del kernel, después.
if [ "$FALLO" = 0 ] && [ -n "${REINICIO:-}" ]; then
    while IFS= read -r ESPERADO; do
        [ -z "$ESPERADO" ] && continue
        case "$ESPERADO" in \#*) continue;; esac
        ESPERADO=${ESPERADO#\~}
        N=$(tail -n +"$DESDE" "$SALIDA.txt" | grep -nF -m1 -- "$ESPERADO" | cut -d: -f1)
        if [ -z "$N" ]; then
            echo "FALTA (reinicio): $ESPERADO"
            FALLO=1
            break
        fi
        DESDE=$((DESDE + N))
    done < "$REINICIO"
    if [ "$FALLO" = 0 ] && ! tail -n +"$DESDE" "$SALIDA.txt" | grep -qF "DashOS en marcha con"; then
        echo "FALTA (reinicio): el segundo arranque"
        FALLO=1
    fi
    [ "$FALLO" = 0 ] && echo "BIEN: $(basename "$REINICIO")"
fi
if [ -n "${CAJA_LINUX:-}" ] && [ -s "$CAJA_LINUX.fallo" ]; then
    echo "--- lo que dice el guion de la caja Linux que falló ---"
    cat "$CAJA_LINUX.fallo"
fi
if [ "$FALLO" = 0 ]; then
    echo "BIEN: $(basename "$ESPERADOS")"
else
    echo "--- salida del puerto serie (final) ---"
    tail -40 "$SALIDA.txt"
fi
[ -n "${GUARDAR:-}" ] && cp "$SALIDA.txt" "$GUARDAR"
rm -rf "$DISCO" "$SALIDA" "$SALIDA.txt" "$SALIDA.vars" "$MONITOR" "$DESPERTAR" "$LINEAS" "$SALIDA.reiniciar"
exit $FALLO
