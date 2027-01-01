#!/usr/bin/env python3
"""El guion de la caja Amiga y la caja Linux en la imagen de usar de x86 (`docs/CAJA_LINUX_X86_LOOP.md`). No es una
prueba que pase o falle sola: hace lo que diga la lista de pasos, como una persona, y deja capturas y lo que vio.

    guion_caja_x86.py CARPETA PASO [PASO...]

Arranca `tools/qemu_x86_a_mano.sh` sin ventana (VENTANA=none, con QMP; PANTALLA, de serie 1920x1080), con lo que ya
haya compilado `make -C kernel x86-uso-imagen target/nvme-x86.img`, y sigue los pasos en orden:

    entrar                     espera la pantalla de entrada y entra Ana
    espera SEG                 espera SEG segundos
    hasta TEXTO SEG            espera, como mucho SEG segundos, una línea de la serie que lleve TEXTO (expresión regular)
    captura NOMBRE             CARPETA/NOMBRE.png
    clic X Y [derecho|centro]  un clic en (X, Y)
    doble X Y                  un doble clic en (X, Y)
    ir X Y                     lleva el ratón a (X, Y)
    teclea TEXTO               teclea TEXTO (teclado español) sin Intro
    tecla A [B...]             una combinación (nombres de QMP: ret, esc, meta_l...)
    manten TECLA MS            TECLA (nombre de QMP) pulsada MS milisegundos y soltada
    dock TEXTO [derecho|centro] un clic en el icono del dock cuyo programa lleve TEXTO (lo que dice el dock por la serie)
    menu fijar                 en el menú abierto del dock, un clic en "Fijar" o "Quitar"
    ajustes                    abre Ajustes (el centro de control) desde el desplegable de procesos de la barra
    arrastra X1 Y1 X2 Y2       arrastra con el botón izquierdo
    sys                        abre el explorador en SYS: (doble clic en su disco del Workbench)
    cosa NOMBRE [uno]          doble clic (o uno) en NOMBRE del explorador (lo que dice de sus sitios)
    shell                      abre el Shell desde el lanzador de la barra ("shell" e Intro) y le da el teclado
    lanza NOMBRE               abre un programa desde el lanzador de la barra (su nombre e Intro) y espera su ventana
    pulsa PROGRAMA COSA        un clic en COSA de la ventana de PROGRAMA: lo que dice "[programa] sitios: COSA en (x, y)"
                               más dónde puso el compositor su ventana (Hangar lo dice así)
    pregunta SEG               espera, como mucho SEG segundos, una pregunta de permisos de `guardian` y dice que
                               sí o siempre, con la tecla de su idioma (S53: Mayús+Y "Yes" o Mayús+A "Always" en
                               inglés; Mayús+S en castellano)
    tanda SEG CLAVE            espera, como mucho SEG segundos, una tanda de administrador de `guardian` y teclea CLAVE
                               (con Intro)
    apagar                     apaga QEMU

Con INTERACTIVO=TUBERIA (una tubería de `mkfifo`), tras los pasos de la orden sigue con los que se escriban en ella, uno
por línea, hasta "apagar": para probar a mano. Cada paso queda en guion.txt, y "hecho" al acabarlo.

La salida serie queda en CARPETA/serie.txt; lo que hace el guion, en CARPETA/guion.txt. Con ACCEL=kvm si hay /dev/kvm.
"""
import json
import os
import re
import socket
import subprocess
import sys
import time

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
carpeta = os.path.abspath(sys.argv[1])
pasos = sys.argv[2:]
os.makedirs(carpeta, exist_ok=True)
PANTALLA = os.environ.get("PANTALLA", "1920x1080")
ANCHO, ALTO = map(int, PANTALLA.split("x"))
# ARQ=arm: la imagen de usar de ARM (`tools/qemu_a_mano.sh`, que la compila), en TCG.
ARM = os.environ.get("ARQ") == "arm"
serie = os.path.join(RAIZ, "kernel/target/a-mano/serie.txt" if ARM else os.path.join("kernel", os.environ.get("CARPETA_X86", "target/x86-uso"), "serie.txt"))
# Corto: la ruta de un socket de Unix no pasa de 108 bytes (la de la carpeta temporal puede pasar).
qmp_ruta = os.path.join(RAIZ, "kernel/target/qmp-guion.sock")
inicio = time.time()


def apuntar(t):
    print(f"{time.time() - inicio:6.1f} s: {t}", flush=True)
    with open(os.path.join(carpeta, "guion.txt"), "a") as f:
        f.write(f"{time.time() - inicio:6.1f} s: {t}\n")


class Qmp:
    def __init__(self, ruta):
        # Hasta 15 minutos: en ARM, `qemu_a_mano.sh` compila antes de arrancar QEMU.
        for _ in range(4500):
            try:
                self.s = socket.socket(socket.AF_UNIX)
                self.s.connect(ruta)
                break
            except OSError:
                time.sleep(0.2)
        else:
            raise SystemExit("QEMU no abrió su QMP")
        self.f = self.s.makefile("rwb")
        self.f.readline()
        self.orden("qmp_capabilities")

    def orden(self, nombre, **argumentos):
        m = {"execute": nombre}
        if argumentos:
            m["arguments"] = argumentos
        self.f.write(json.dumps(m).encode() + b"\n")
        self.f.flush()
        while True:
            r = json.loads(self.f.readline())
            if "return" in r or "error" in r:
                if "error" in r:
                    apuntar(f"QMP {nombre}: {r['error']}")
                return r


def texto():
    try:
        return re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", open(serie, errors="replace").read())
    except OSError:
        return ""


def hasta(patron, segundos, desde=0):
    fin = time.time() + segundos
    while time.time() < fin:
        m = re.findall(patron, texto()[desde:])
        if m:
            return m
        time.sleep(0.25)
    apuntar(f"no sale: {patron}")
    return None


def ir(x, y):
    q.orden("input-send-event", events=[
        {"type": "abs", "data": {"axis": "x", "value": int(x * 32767 / (ANCHO - 1))}},
        {"type": "abs", "data": {"axis": "y", "value": int(y * 32767 / (ALTO - 1))}}])
    time.sleep(0.15)


def clic(x, y, boton="left"):
    ir(x, y)
    q.orden("input-send-event", events=[{"type": "btn", "data": {"down": True, "button": boton}}])
    time.sleep(0.08)
    q.orden("input-send-event", events=[{"type": "btn", "data": {"down": False, "button": boton}}])
    time.sleep(0.12)


def tecla(*nombres):
    q.orden("send-key", keys=[{"type": "qcode", "data": n} for n in nombres])
    time.sleep(0.12)


ESPECIALES = {" ": ("spc",), "-": ("slash",), ".": ("dot",), ",": ("comma",), "/": ("shift", "7"), "=": ("shift", "0"),
              ":": ("shift", "dot"), "_": ("shift", "slash"), '"': ("shift", "2"), "?": ("shift", "minus"),
              ">": ("shift", "less"), "<": ("less",), "!": ("shift", "1"), "$": ("shift", "4"), "%": ("shift", "5"),
              "&": ("shift", "6"), "(": ("shift", "8"), ")": ("shift", "9"), "'": ("minus",), "+": ("bracket_right",),
              "*": ("shift", "bracket_right"), ";": ("shift", "comma"), "|": ("alt_r", "1"), "@": ("alt_r", "2"),
              "#": ("alt_r", "3"), "~": ("alt_r", "4"), "\\": ("alt_r", "grave_accent"), "[": ("alt_r", "bracket_left"),
              "]": ("alt_r", "bracket_right"), "{": ("alt_r", "apostrophe"), "}": ("alt_r", "backslash"),
              "ñ": ("semicolon",), "Ñ": ("shift", "semicolon"), "ç": ("backslash",), "Ç": ("shift", "backslash"),
              "¡": ("equal",), "¿": ("shift", "equal"), "º": ("grave_accent",), "ª": ("shift", "grave_accent")}


def teclear(t):
    for c in t:
        if c in ESPECIALES:
            tecla(*ESPECIALES[c])
        elif c.isupper():
            tecla("shift", c.lower())
        else:
            tecla(c)


def captura(nombre):
    ruta = os.path.join(carpeta, nombre + ".png")
    r = q.orden("screendump", filename=ruta, format="png")
    apuntar(f"captura {nombre}" + ("" if "return" in r else " MAL"))


def icono_dock(que):
    """Dónde está el icono del dock de un programa (por su nombre visible): la última línea "[dock] se ve: ..."."""
    lineas = re.findall(r"\[dock\] se ve: ([^\n]*)", texto())
    if not lineas:
        return None
    for n, x, y in re.findall(r"(?:^|, )(.+?) en \((\d+), (\d+)\)", lineas[-1]):
        if re.search(que, n):
            return int(x), int(y)
    return None


def todos_los_pasos():
    """Los pasos de la orden y, con INTERACTIVO=TUBERIA, después los que lleguen por esa tubería (una línea cada uno; el
    guion espera el siguiente hasta "apagar"). Para probar a mano, paso a paso: `mkfifo t` y `echo "captura a" > t`."""
    yield from pasos
    tuberia = os.environ.get("INTERACTIVO")
    if not tuberia:
        return
    apuntar(f"esperando pasos por {tuberia}")
    while True:
        with open(tuberia) as f:
            for linea in f:
                yield linea.strip()
                apuntar("hecho")


entorno = dict(os.environ, VENTANA="none", QMP=qmp_ruta, PANTALLA=PANTALLA)
if os.path.exists("/dev/kvm") and "ACCEL" not in os.environ and not ARM:
    entorno["ACCEL"] = "kvm"
if os.path.exists(qmp_ruta):
    os.unlink(qmp_ruta)
orden = [os.path.join(RAIZ, "tools/qemu_a_mano.sh"), PANTALLA] if ARM else [os.path.join(RAIZ, "tools/qemu_x86_a_mano.sh")]
qemu = subprocess.Popen(orden, env=entorno, stdout=subprocess.DEVNULL,
                        stderr=open(os.path.join(carpeta, "qemu.err"), "w"))
apuntar(f"QEMU en marcha (proceso {qemu.pid})")
q = Qmp(qmp_ruta)
# Las preguntas y las tandas de `guardian` ya contestadas por el guion.
contestadas = {"pregunta": 0, "tanda": 0}
try:
    for paso in todos_los_pasos():
        p = paso.split()
        if not p:
            continue
        apuntar(f"paso: {paso}")
        o, a = p[0], p[1:]
        if o == "entrar":
            if not hasta(r"\[guardian\] pantalla de entrada pintada", 300):
                captura("sin-entrada")
                break
            teclear("Ana")
            tecla("ret")
            time.sleep(1.0)
            teclear("clave de Ana")
            tecla("ret")
            if hasta(r"\[guardian\] entra Ana", 60):
                apuntar("entra Ana")
        elif o == "espera":
            time.sleep(float(a[0]))
        elif o == "hasta":
            r = hasta(" ".join(a[:-1]), float(a[-1]))
            if r:
                apuntar(f"sale: {' '.join(a[:-1])}")
        elif o == "captura":
            captura(a[0])
        elif o == "clic":
            clic(int(a[0]), int(a[1]), {"derecho": "right", "centro": "middle"}.get(a[2] if a[2:] else "", "left"))
        elif o == "der":
            # der X Y [X2 Y2 ...]: botón derecho apretado en X Y, pasa por los demás puntos y deja apretado; "suelta" lo suelta
            v = list(map(int, a)); ir(v[0], v[1]); time.sleep(0.2)
            q.orden("input-send-event", events=[{"type": "btn", "data": {"down": True, "button": "right"}}])
            time.sleep(0.4)
            for k in range(2, len(v), 2):
                ir(v[k], v[k + 1]); time.sleep(0.35)
        elif o == "suelta":
            q.orden("input-send-event", events=[{"type": "btn", "data": {"down": False, "button": "right"}}])
        elif o == "doble":
            clic(int(a[0]), int(a[1]))
            time.sleep(0.05)
            clic(int(a[0]), int(a[1]))
        elif o == "arrastra":
            # Pulsa en (X1, Y1), lleva el ratón a (X2, Y2) en pasos y suelta.
            x1, y1, x2, y2 = map(int, a[:4])
            ir(x1, y1)
            q.orden("input-send-event", events=[{"type": "btn", "data": {"down": True, "button": "left"}}])
            for k in range(1, 11):
                ir(x1 + (x2 - x1) * k // 10, y1 + (y2 - y1) * k // 10)
            q.orden("input-send-event", events=[{"type": "btn", "data": {"down": False, "button": "left"}}])
            apuntar(f"arrastra de ({x1}, {y1}) a ({x2}, {y2})")
        elif o == "ir":
            ir(int(a[0]), int(a[1]))
        elif o == "teclea":
            teclear(" ".join(a))
        elif o == "tecla":
            tecla(*a)
        elif o == "manten":
            # Una tecla (nombre de QMP) pulsada MS milisegundos y soltada.
            q.orden("send-key", keys=[{"type": "qcode", "data": a[0]}], **{"hold-time": int(a[1])})
            time.sleep(int(a[1]) / 1000 + 0.2)
        elif o == "dock":
            ir(ANCHO // 2, ALTO - 1)
            time.sleep(1.5)
            s = icono_dock(a[0])
            if not s:
                apuntar(f"el dock no tiene {a[0]}")
                continue
            ir(s[0], s[1])
            time.sleep(0.5)
            clic(s[0], s[1], {"derecho": "right", "centro": "middle"}.get(a[1] if a[1:] else "", "left"))
            apuntar(f"clic en {a[0]} del dock, en {s}")
        elif o == "menu":
            m = re.findall(r"\[dock\] menú de [^\n]*; fijar en \((\d+), (\d+)\)", texto())
            if m:
                clic(int(m[-1][0]), int(m[-1][1]))
                apuntar(f"menú: {a[0]}")
            else:
                apuntar(f"menú sin {a[0]}")
        elif o == "ajustes":
            # Ajustes (el centro, en el monitor del sistema), desde el pie del desplegable de procesos de la barra.
            desde = len(texto())
            p_ = re.findall(r"\[barra\] CPU y memoria: [^\n]*; en \((\d+), (\d+)\)", texto())
            if not p_:
                apuntar("sin el botón de CPU y memoria de la barra")
                continue
            clic(int(p_[-1][0]), int(p_[-1][1]))
            d = hasta(r"\[barra\] procesos abiertos: [^\n]*abrir el monitor en \((\d+), (\d+)\)", 15, desde)
            esquina = re.findall(r"\[compositor\] capa de (?:barra|procesos)[^\n]* en \((\d+), (\d+)\)", texto())
            if d:
                ex, ey = (int(esquina[-1][0]), int(esquina[-1][1])) if esquina else (0, 0)
                clic(ex + int(d[-1][0]), ey + int(d[-1][1]))
                apuntar(f"Ajustes desde el desplegable ({ex + int(d[-1][0])}, {ey + int(d[-1][1])})")
            hasta(r"\[compositor\] ventana de centro en", 20, desde)
        elif o == "sys":
            # El explorador en SYS:, con un doble clic en su disco del Workbench (su capa y el sitio del icono).
            c = re.findall(r"\[compositor\] capa de workbench en \((\d+), (\d+)\)", texto())
            ic = re.findall(r"icono de SYS en \((\d+), (\d+)\)", texto())
            if not c or not ic:
                apuntar("sin el disco SYS: del Workbench")
                continue
            x, y = int(c[-1][0]) + int(ic[-1][0]), int(c[-1][1]) + int(ic[-1][1])
            clic(x, y)
            time.sleep(0.05)
            clic(x, y)
            apuntar(f"doble clic en SYS: del Workbench, en ({x}, {y})")
        elif o == "cosa":
            # Un doble clic (o uno, con "uno") en lo que el explorador dice que está en NOMBRE: su última línea de sitios.
            lineas = re.findall(r"\[explorador\] ventana \d+, (?:lista|rejilla): ([^\n]*)", texto())
            sitio = None
            for n, x, y in re.findall(r"(?:^|; )(.+?) en \((\d+), (\d+)\)", lineas[-1] if lineas else ""):
                if re.fullmatch(a[0], n):
                    sitio = (int(x), int(y))
            if not sitio:
                apuntar(f"el explorador no enseña {a[0]}")
                continue
            w = re.findall(r"\[compositor\] ventana de explorador en \((-?\d+), (-?\d+)\)", texto())
            if w:
                sitio = (sitio[0] + int(w[-1][0]), sitio[1] + int(w[-1][1]))
            clic(*sitio)
            if a[1:] != ["uno"]:
                time.sleep(0.05)
                clic(*sitio)
            apuntar(f"clic en {a[0]} del explorador, en {sitio}")
        elif o == "lanza":
            # Como "shell", con otro nombre: el lanzador de la barra, el nombre e Intro; espera su ventana.
            bb = hasta(r"\[barra\] botones: lanzador en \((\d+), (\d+)\)", 60)
            if not bb:
                continue
            abiertos = texto().count("[barra] lanzador abierto")
            time.sleep(1)
            clic(int(bb[-1][0]), int(bb[-1][1]))
            fin = time.time() + 10
            while time.time() < fin and texto().count("[barra] lanzador abierto") <= abiertos:
                time.sleep(0.25)
            time.sleep(0.5)
            desde = len(texto())
            teclear(a[0].lower())
            hasta(r'\[barra\] busca "%s": ' % re.escape(a[0].lower()), 15, desde)
            time.sleep(0.5)
            tecla("ret")
            if hasta(r"\[compositor\] ventana de %s en" % re.escape(a[0]), 60, desde):
                apuntar(f"{a[0]}, abierto")
            else:
                apuntar(f"{a[0]} no abre su ventana")
        elif o == "pulsa":
            # Un clic en una cosa de la ventana de un programa (lo que dice de sus sitios, sobre su ventana).
            prog, cosa = a[0], a[1]
            sitios = re.findall(r"\[%s\] sitios: ([^\n]*)" % re.escape(prog.lower()), texto())
            m = re.search(r"(?:^|; )%s en \((-?\d+), (-?\d+)\)" % re.escape(cosa), sitios[-1]) if sitios else None
            w = re.findall(r"\[compositor\] ventana de %s en \((-?\d+), (-?\d+)\)" % re.escape(prog), texto(), re.I)
            if not m or not w:
                apuntar(f"{prog} no dice dónde está {cosa}")
                continue
            x, y = int(w[-1][0]) + int(m.group(1)), int(w[-1][1]) + int(m.group(2))
            clic(x, y)
            apuntar(f"clic en {cosa} de {prog}, en ({x}, {y})")
        elif o == "shell":
            # Como `tools/guion_shell.py`: el botón del lanzador de la barra, "shell" e Intro; un clic en su título.
            for vez in range(3):
                bb = hasta(r"\[barra\] botones: lanzador en \((\d+), (\d+)\)", 60)
                if not bb:
                    break
                abiertos = texto().count("[barra] lanzador abierto")
                time.sleep(1)
                clic(int(bb[-1][0]), int(bb[-1][1]))
                fin = time.time() + 10
                while time.time() < fin and texto().count("[barra] lanzador abierto") <= abiertos:
                    time.sleep(0.25)
                if texto().count("[barra] lanzador abierto") > abiertos:
                    break
                apuntar("el lanzador no se abre: otra vez")
            time.sleep(0.5)
            desde = len(texto())
            teclear("shell")
            hasta(r'\[barra\] busca "shell": ', 15, desde)
            time.sleep(0.5)
            tecla("ret")
            if hasta(r"\[shell\] ventana en pantalla", 60, desde):
                v = hasta(r"\[compositor\] ventana de [Ss]hell en \((-?\d+), (-?\d+)\)", 10, desde)
                time.sleep(2)
                if v:
                    clic(int(v[-1][0]) + 120, max(int(v[-1][1]) - 20, 1))
                apuntar("el Shell, abierto")
        elif o in ("pregunta", "tanda"):
            # La siguiente que salga (contando las ya contestadas), si sale a tiempo.
            linea = "[guardian] pregunta en pantalla: " if o == "pregunta" else "[guardian] tanda en pantalla: "
            fin = time.time() + float(a[0])
            while time.time() < fin and texto().count(linea) <= contestadas[o]:
                time.sleep(0.25)
            if texto().count(linea) <= contestadas[o]:
                apuntar(f"sin {o} de guardian")
                continue
            contestadas[o] = texto().count(linea)
            time.sleep(1.3)
            if o == "pregunta":
                # S53: la tecla de la palabra en el idioma en que la enseña `guardian` (el último que dijo; sin ninguno,
                # inglés), y "Always" si es de un fichero de la caja Amiga.
                t = texto()
                idiomas = re.findall(r"\[guardian\] idioma: (\S+)", t)
                fichero = " quiere cambiar " in t[t.rfind(linea):].split("\n", 1)[0]
                tecla("shift", "s" if idiomas and idiomas[-1] == "español" else "a" if fichero else "y")
            else:
                teclear(" ".join(a[1:]))
                tecla("ret")
            apuntar(f"{o} de guardian contestada")
        elif o == "apagar":
            break
        else:
            apuntar(f"paso desconocido: {paso}")
finally:
    try:
        q.orden("quit")
    except Exception:
        pass
    try:
        qemu.wait(20)
    except subprocess.TimeoutExpired:
        qemu.kill()
    subprocess.run(["cp", serie, os.path.join(carpeta, "serie.txt")])
    apuntar("fin")
