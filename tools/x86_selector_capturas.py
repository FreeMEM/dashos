#!/usr/bin/env python3
"""S57: capturas del selector de fondos (`wallpapers`, Amiga+W) en la imagen de usar de x86, sin ventana, por QMP (lo
pidió el usuario). No es una prueba: dice lo que ve y deja las capturas para mirarlas (la prueba es
`make -C kernel arranque-virt-selector`).

Uso: x86_selector_capturas.py QMP SERIE CARPETA [SEGUNDOS] [FONDO...]

Lo lanza quien arranca `tools/qemu_x86_a_mano.sh` con VENTANA=none, QMP=ruta y PANTALLA=1920x1080, con los FONDO
(nombres de PNG) en `SYS:Wallpapers` (DASHOS_FONDO_EXTRA, separados por ":"): entra Ana, abre un Shell y los copia a
su `Home:Wallpapers`; luego Amiga+W y las capturas: las franjas (01), la vista previa (02), la cuadrícula (03), el panal
(04), el filtro por color (05), buscar (06) y, de nuevo en franjas, otro en vista previa (07).

Lo que hace, con la hora, en CARPETA/guion.txt. Las capturas, en PNG (QEMU 7.1 o más).
"""
import json
import os
import re
import socket
import sys
import time

qmp_ruta, serie, carpeta = sys.argv[1], sys.argv[2], sys.argv[3]
total = float(sys.argv[4]) if len(sys.argv) > 4 else 900
FONDOS = sys.argv[5:]
inicio = time.time()
# El tamaño de la pantalla, el de PANTALLA (como `qemu_x86_a_mano.sh`); los sitios fijos de abajo son de 1280x720.
ANCHO, ALTO = map(int, os.environ.get("PANTALLA", "1920x1080").split("x"))
os.makedirs(carpeta, exist_ok=True)


def apuntar(t):
    with open(os.path.join(carpeta, "guion.txt"), "a") as f:
        f.write(f"{time.time() - inicio:6.1f} s: {t}\n")


class Qmp:
    def __init__(self, ruta):
        for _ in range(100):
            try:
                self.s = socket.socket(socket.AF_UNIX)
                self.s.connect(ruta)
                break
            except OSError:
                time.sleep(0.2)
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


q = None


def texto():
    try:
        return re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", open(serie, errors="replace").read())
    except OSError:
        return ""


def esperar(patron, segundos, desde=0):
    hasta = time.time() + segundos
    while time.time() < hasta and time.time() - inicio < total:
        m = re.findall(patron, texto()[desde:])
        if m:
            return m
        time.sleep(0.25)
    apuntar(f"no sale: {patron}")
    return None


def largo():
    return len(texto())


def ir(x, y):
    q.orden("input-send-event", events=[
        {"type": "abs", "data": {"axis": "x", "value": int(x * 32767 / (ANCHO - 1))}},
        {"type": "abs", "data": {"axis": "y", "value": int(y * 32767 / (ALTO - 1))}}])
    time.sleep(0.15)


def clic(x, y, veces=1, boton="left"):
    ir(x, y)
    for _ in range(veces):
        q.orden("input-send-event", events=[{"type": "btn", "data": {"down": True, "button": boton}}])
        time.sleep(0.08)
        q.orden("input-send-event", events=[{"type": "btn", "data": {"down": False, "button": boton}}])
        time.sleep(0.12)


def tecla(*nombres):
    """Una combinación, con los nombres de QMP ("ctrl", "shift", "meta_l", "ret", "a"...)."""
    q.orden("send-key", keys=[{"type": "qcode", "data": n} for n in nombres])
    time.sleep(0.12)


# Teclado español: lo que hay que pulsar (posición de EE. UU.) para cada letra, como en `tools/guion_shell.py`.
ESPECIALES = {" ": ("spc",), "-": ("slash",), ".": ("dot",), ",": ("comma",), "/": ("shift", "7"), "=": ("shift", "0"),
              ":": ("shift", "dot"), "_": ("shift", "slash"), '"': ("shift", "2"), "?": ("shift", "minus")}


def teclear(t, intro=True):
    for c in t:
        if c in ESPECIALES:
            tecla(*ESPECIALES[c])
        elif c.isupper():
            tecla("shift", c.lower())
        else:
            tecla(c)
    if intro:
        tecla("ret")


def capturar(nombre, espera=2.0):
    time.sleep(espera)
    ruta = os.path.join(carpeta, nombre + ".png")
    r = q.orden("screendump", filename=os.path.abspath(ruta), format="png")
    apuntar(f"captura {nombre}" + ("" if "return" in r else " MAL"))




def lanzar(nombre):
    bb = esperar(r"\[barra\] botones: lanzador en \((\d+), (\d+)\)", 30)
    if not bb:
        return False
    for _ in range(3):
        abiertos = texto().count("[barra] lanzador abierto")
        clic(int(bb[-1][0]), int(bb[-1][1]))
        hasta = time.time() + 10
        while time.time() < hasta and texto().count("[barra] lanzador abierto") <= abiertos:
            time.sleep(0.25)
        if texto().count("[barra] lanzador abierto") > abiertos:
            break
    time.sleep(0.5)
    for c in nombre:
        tecla(c)
        time.sleep(0.15)
    esperar(r'\[barra\] busca "%s": ' % nombre, 15)
    time.sleep(0.5)
    tecla("ret")
    return True


def sitios_vista(desde, vista):
    m = esperar(r"\[wallpapers\] view %s: ([^\n]*)" % vista, 30, desde)
    if not m:
        return {}
    return {f"m{n}": (int(x), int(y)) for n, x, y in re.findall(r" (\d+) at \((\d+), (\d+)\)", m[-1])}


def colores(desde):
    m = esperar(r"\[wallpapers\] colours:([^\n]*)", 30, desde)
    return {n: (int(x), int(y)) for n, x, y in re.findall(r"(\w+) \((\d+), (\d+)\)", m[-1])} if m else {}


def principal():
    global q
    q = Qmp(qmp_ruta)
    apuntar("QMP en marcha")
    if not esperar(r"\[guardian\] pantalla de entrada pintada", 300):
        capturar("00-sin-entrada", 0)
        return
    teclear("Ana")
    time.sleep(0.5)
    teclear("clave de Ana")
    if not esperar(r"\[guardian\] entra Ana", 60):
        return
    esperar(r"\[wallpapers\] vigila ENV:Desktop", 60)
    # Los fondos de colores, a su Home:Wallpapers, desde un Shell.
    if FONDOS:
        desde = largo()
        if lanzar("shell") and esperar(r"\[shell\] menús de la ventana: ", 60, desde):
            time.sleep(2)
            v = re.findall(r"\[compositor\] ventana de [Ss]hell en \((-?\d+), (-?\d+)\)", texto()[desde:])
            if v:
                clic(int(v[-1][0]) + 120, max(int(v[-1][1]) - 20, 1))
            teclear("MakeDir Home:Wallpapers")
            time.sleep(1)
            for n in FONDOS:
                teclear(f"Copy SYS:Wallpapers/{n} Home:Wallpapers/{n}")
                time.sleep(1.5)
            teclear("List Home:Wallpapers")
            time.sleep(2)
            capturar("00-copiados", 0.5)
            # Fuera el Shell (Amiga+Q no: su botón de cerrar), para que el escritorio se vea.
            if v:
                w = re.findall(r"\[compositor\] ventana de [Ss]hell en \((-?\d+), (-?\d+)\)(?: geometría \([^)]*\))? de (\d+)x(\d+)", texto()[desde:])
                if w:
                    sx, sy, sw, _ = map(int, w[-1])
                    clic(sx + sw - 20, max(sy - 20, 1))
                    time.sleep(1.5)
    ir(ANCHO - 40, 8)
    desde = largo()
    tecla("meta_l", "w")
    if not esperar(r"\[wallpapers\] open on", 20, desde):
        capturar("01-sin-selector", 0)
        return
    cols = colores(desde)
    sitios_vista(desde, "strips")
    esperar(r"\[wallpapers\] thumbnails: \d+ made", 180, desde)
    capturar("01-franjas", 2)
    desde = largo()
    tecla("right")
    esperar(r"\[fondo\] vista previa del selector: ", 15, desde)
    capturar("02-vista-previa", 0.6)
    capturar("02-vista-previa-fin", 2)
    desde = largo()
    tecla("tab")
    sitios_vista(desde, "grid")
    capturar("03-cuadricula", 1.5)
    desde = largo()
    tecla("tab")
    s = sitios_vista(desde, "honeycomb")
    if "m2" in s:
        ir(*s["m2"])
        esperar(r"\[fondo\] vista previa del selector: ", 10, desde)
    capturar("04-panal", 2.5)
    grupos = re.findall(r"\[wallpapers\] thumbnail of [^:]*: \d+ × \d+, (\w+)", texto())
    grupo = next((g for g in ("blue", "green", "red", "violet", "orange") if g in grupos), grupos[0] if grupos else "blue")
    if grupo in cols:
        desde = largo()
        clic(*cols[grupo])
        esperar(r"\[wallpapers\] filter: group=%s" % grupo, 10, desde)
        ir(ANCHO - 40, 8)
        capturar("05-color", 2)
        clic(*cols[grupo])
        ir(ANCHO - 40, 8)
        time.sleep(1)
    desde = largo()
    teclear("/la", intro=False)
    esperar(r"\[wallpapers\] filter: search=la", 10, desde)
    capturar("06-buscar", 1.5)
    tecla("esc")
    time.sleep(1)
    tecla("tab")
    time.sleep(1)
    desde = largo()
    for _ in range(3):
        tecla("right")
        time.sleep(0.5)
    esperar(r"\[fondo\] vista previa del selector: ", 15, desde)
    capturar("07-franjas-vista", 2.5)
    tecla("esc")
    esperar(r"\[wallpapers\] closed", 10, desde)
    capturar("08-cerrado", 2)
    apuntar("hecho")


try:
    principal()
except Exception as e:
    apuntar(f"falla el guion: {e!r}")
