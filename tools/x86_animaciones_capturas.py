#!/usr/bin/env python3
"""S58: capturas de las animaciones del mosaico y de las ventanas en la imagen de usar de x86, sin ventana, por QMP (lo
pidió el usuario). No es una prueba: deja ráfagas de capturas de cada efecto y, con PIL, un GIF de cada una.

Uso: x86_animaciones_capturas.py QMP SERIE CARPETA [SEGUNDOS]

Lo lanza quien arranca `tools/qemu_x86_a_mano.sh` con VENTANA=none, QMP=ruta y PANTALLA=1920x1080. Para que se vean
bien con capturas cada ~0,1 s, la imagen puede llevar los efectos más lentos (DASHOS_PREFS="efectos=..." al hacer el
disco, `tools/disco_archivos.py`). Entra Ana y abre Shells:

  01-crecer        una Shell flotante sale pequeña desde su centro y crece
  02-encoger       Super+Q: se encoge y se desvanece
  03-mosaico       con el espacio 1 en mosaico (Super+Alt+T), otra: a 1920 x 1080 es demasiado grande para escalarla
                   (`efectos::MAX_PX_ANIMACION`) y se funde; 04-mosaico-segunda, la segunda en la tira
  05-desplazar     la tercera no cabe: la vista del mosaico se desplaza con muelle y rebota
  06-rebote        Super+Inicio y Super+Fin: la vista va de un extremo al otro, rebotando (y 06-rebote-vuelta)
  07-mover         Super+Mayús+Izquierda: la columna cambia de sitio
  08-giro          el borde de la ventana activa da vueltas (un cuadro cada medio segundo)
  09-escritorio    Super+U: al espacio 2, deslizando y fundiendo; 10-escritorio-vuelta, Super+I

Cada ráfaga, un cuadro cada 50 ms (en PNG a la mitad) y su GIF.

Lo que hace, con la hora, en CARPETA/guion.txt.
"""
import glob
import json
import os
import re
import socket
import sys
import time

qmp_ruta, serie, carpeta = sys.argv[1], sys.argv[2], sys.argv[3]
total = float(sys.argv[4]) if len(sys.argv) > 4 else 1200
inicio = time.time()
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


def clic(x, y):
    ir(x, y)
    q.orden("input-send-event", events=[{"type": "btn", "data": {"down": True, "button": "left"}}])
    time.sleep(0.08)
    q.orden("input-send-event", events=[{"type": "btn", "data": {"down": False, "button": "left"}}])
    time.sleep(0.12)


def tecla(*nombres, espera=0.12):
    q.orden("send-key", keys=[{"type": "qcode", "data": n} for n in nombres])
    time.sleep(espera)


ESPECIALES = {" ": ("spc",), "-": ("slash",), ".": ("dot",), ",": ("comma",), "/": ("shift", "7"), ":": ("shift", "dot")}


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


def capturar(nombre, espera=1.0):
    time.sleep(espera)
    ruta = os.path.join(carpeta, nombre + ".png")
    r = q.orden("screendump", filename=os.path.abspath(ruta), format="png")
    apuntar(f"captura {nombre}" + ("" if "return" in r else " MAL"))


def rafaga(nombre, segundos, accion=None, cada=0.05):
    """Capturas cada `cada` s durante `segundos` (en PPM, que sale antes que el PNG), tras hacer `accion`."""
    d = os.path.join(carpeta, nombre)
    os.makedirs(d, exist_ok=True)
    if accion:
        accion()
    t0 = time.time()
    n = 0
    while time.time() - t0 < segundos:
        t = time.time()
        q.orden("screendump", filename=os.path.abspath(os.path.join(d, f"{n:03d}.ppm")), format="ppm")
        n += 1
        time.sleep(max(0.0, cada - (time.time() - t)))
    apuntar(f"ráfaga {nombre}: {n} cuadros en {time.time() - t0:.1f} s")


def a_gif(nombre, escala=2):
    """Los cuadros de la ráfaga `nombre`, en PNG (a la mitad) y en un GIF."""
    try:
        from PIL import Image
    except ImportError:
        apuntar("sin PIL: sin GIF")
        return
    d = os.path.join(carpeta, nombre)
    cuadros = []
    for ppm in sorted(glob.glob(os.path.join(d, "*.ppm"))):
        im = Image.open(ppm).convert("RGB")
        im = im.resize((im.width // escala, im.height // escala), Image.LANCZOS)
        im.save(ppm[:-4] + ".png")
        os.remove(ppm)
        cuadros.append(im)
    # Los repetidos seguidos, fuera (el compositor no pintó entre dos capturas).
    unicos = [c for k, c in enumerate(cuadros) if k == 0 or c.tobytes() != cuadros[k - 1].tobytes()]
    if unicos:
        unicos[0].save(os.path.join(carpeta, nombre + ".gif"), save_all=True, append_images=unicos[1:], duration=80, loop=0)
        apuntar(f"GIF {nombre}: {len(unicos)} cuadros distintos de {len(cuadros)}")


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
    return True


def shell(nombre_rafaga, segundos):
    """Abre un Shell por el lanzador (Intro al final, dentro de la ráfaga) y espera a que salga."""
    desde = largo()
    if not lanzar("shell"):
        return False
    rafaga(nombre_rafaga, segundos, lambda: tecla("ret", espera=0))
    esperar(r"\[shell\] menús de la ventana: ", 60, desde)
    time.sleep(1)
    return True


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
    m = esperar(r"\[compositor\] efectos: ([^\n]*)", 60)
    apuntar(f"efectos: {m[-1] if m else '?'}")
    esperar(r"\[barra\] botones: lanzador en", 60)
    time.sleep(3)
    ir(ANCHO // 2, ALTO - 4)
    capturar("00-escritorio", 1)
    # Una flotante: crece y, con Super+Q, se encoge.
    shell("01-crecer", 2.0)
    rafaga("02-encoger", 2.0, lambda: tecla("meta_l", "q", espera=0))
    time.sleep(1)
    # El espacio 1, en mosaico.
    tecla("meta_l", "alt", "t")
    esperar(r"\[compositor\] mosaico: espacio 1: las nuevas, en mosaico", 10)
    shell("03-mosaico", 2.0)
    shell("04-mosaico-segunda", 3.0)
    shell("05-desplazar", 4.0)
    capturar("05-desplazar-fin", 1)
    rafaga("06-rebote", 4.0, lambda: tecla("meta_l", "home", espera=0))
    rafaga("06-rebote-vuelta", 4.0, lambda: tecla("meta_l", "end", espera=0))
    rafaga("07-mover", 4.0, lambda: tecla("meta_l", "shift", "left", espera=0))
    # El giro: cada medio segundo, 6 s.
    d = os.path.join(carpeta, "08-giro")
    os.makedirs(d, exist_ok=True)
    for n in range(12):
        q.orden("screendump", filename=os.path.abspath(os.path.join(d, f"{n:03d}.ppm")), format="ppm")
        time.sleep(0.5)
    apuntar("giro: 12 cuadros")
    rafaga("09-escritorio", 3.0, lambda: tecla("meta_l", "u", espera=0))
    time.sleep(1)
    rafaga("10-escritorio-vuelta", 3.0, lambda: tecla("meta_l", "i", espera=0))
    capturar("11-fin", 1.5)
    for n in ("01-crecer", "02-encoger", "03-mosaico", "04-mosaico-segunda", "05-desplazar", "06-rebote", "06-rebote-vuelta", "07-mover", "08-giro", "09-escritorio", "10-escritorio-vuelta"):
        a_gif(n)
    apuntar("hecho")


try:
    principal()
except Exception as e:
    apuntar(f"falla el guion: {e!r}")
