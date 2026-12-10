#!/usr/bin/env python3
"""S59 (lo pidió el usuario): la prueba de los paneles del escritorio en la imagen de usar de x86, como una persona, por
QMP (`make -C kernel arranque-x86-paneles`, desde `kernel/`).

Uso: guion_paneles.py CARPETA [SEGUNDOS]

Arranca `tools/qemu_x86_a_mano.sh` sin ventana (VENTANA=none, PANTALLA=1280x720, sin sonido) con un socket de QMP, y:

1. Entra Ana. Busca los dos paneles: el del sistema (`fondo`, su capa y su tamaño) y el de los discos (`workbench`).
2. Con Amiga (meta_l) y el izquierdo, arrastra el del sistema hacia el centro; con Amiga y el derecho, cerca de su
   esquina de abajo a la derecha, le cambia el tamaño. Comprueba lo que dice el compositor (`panel monitor movido`,
   `redimensionado`, con el tamaño esperado) y que `fondo` lo guarda en `ENV:` y en `ENVARC:` (los dos 0) y se pone ahí.
3. Lo mismo con el de los discos: lo arrastra y le ensancha el borde izquierdo con Amiga y el izquierdo.
4. Captura los dos movidos (01). Abre Ajustes (desde el desplegable de procesos de la barra, como
   `tools/x86_uso_capturas.py`), maximizado, en Escritorio, con los dos movidos (02). Con doble clic en las filas
   (como Intro): vuelve a su sitio los dos, y oculta (03) y vuelve a enseñar el de los discos (04); `fondo` y
   `workbench` lo dicen. Ajustes se cierra: los paneles, donde estaban al entrar (05).

Lo que hace, con la hora, en CARPETA/guion.txt; las capturas, en PNG. Sale con 0 si todo salió, con 1 si no.
"""
import json
import os
import re
import signal
import socket
import subprocess
import sys
import time

carpeta = sys.argv[1]
total = float(sys.argv[2]) if len(sys.argv) > 2 else 900
ANCHO, ALTO = 1280, 720
os.makedirs(carpeta, exist_ok=True)
qmp_ruta = os.path.abspath(os.path.join(carpeta, "qmp.sock"))
serie = os.path.abspath("target/x86-uso/serie.txt")
inicio = time.time()
fallos = []


def apuntar(t):
    print(f"  {t}", flush=True)
    with open(os.path.join(carpeta, "guion.txt"), "a") as f:
        f.write(f"{time.time() - inicio:6.1f} s: {t}\n")


def comprobar(bien, que):
    apuntar(("bien: " if bien else "MAL: ") + que)
    if not bien:
        fallos.append(que)
    return bien


class Qmp:
    def __init__(self, ruta):
        for _ in range(300):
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


def largo():
    return len(texto())


def esperar(patron, segundos, desde=0):
    hasta = time.time() + segundos
    while time.time() < hasta and time.time() - inicio < total:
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
    time.sleep(0.12)


def boton(nombre, abajo):
    q.orden("input-send-event", events=[{"type": "btn", "data": {"down": abajo, "button": nombre}}])
    time.sleep(0.1)


def clic(x, y, veces=1):
    ir(x, y)
    for _ in range(veces):
        boton("left", True)
        boton("left", False)


def tecla(*nombres):
    q.orden("send-key", keys=[{"type": "qcode", "data": n} for n in nombres])
    time.sleep(0.15)


def amiga(abajo):
    q.orden("input-send-event", events=[{"type": "key", "data": {"down": abajo, "key": {"type": "qcode", "data": "meta_l"}}}])
    time.sleep(0.1)


def arrastrar_con_amiga(x, y, dx, dy, cual="left", pasos=12):
    """Amiga, el botón `cual` en (x, y), hasta (x + dx, y + dy) poco a poco, y se sueltan."""
    ir(x, y)
    amiga(True)
    boton(cual, True)
    for k in range(1, pasos + 1):
        ir(x + dx * k // pasos, y + dy * k // pasos)
    time.sleep(0.2)
    boton(cual, False)
    amiga(False)
    time.sleep(0.5)


ESPECIALES = {" ": ("spc",)}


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
    apuntar(f"captura {ruta}" + ("" if "return" in r else " MAL"))


def ventana(de, desde=0):
    w = re.findall(r"\[compositor\] ventana de " + de + r" en \((-?\d+), (-?\d+)\)(?: geometría \([^)]*\))? de (\d+)x(\d+)",
                   texto()[desde:])
    return tuple(map(int, w[-1])) if w else None


def capa(de, desde=0, sin_origen=False):
    c = [(int(x), int(y)) for x, y in re.findall(r"\[compositor\] capa de " + de + r" en \((-?\d+), (-?\d+)\)", texto()[desde:])]
    if sin_origen:
        c = [p for p in c if p != (0, 0)]
    return c[-1] if c else None


def panel_movido(nombre, como, desde):
    m = esperar(r"\[compositor\] panel " + nombre + " " + como + r" a \((-?\d+), (-?\d+)\) de (\d+)x(\d+) \(en (\d+)x(\d+)\)", 10, desde)
    return tuple(map(int, m[-1])) if m else None


def principal():
    global q
    q = Qmp(qmp_ruta)
    apuntar("QMP en marcha")
    # 1. Entra Ana.
    if not comprobar(bool(esperar(r"\[guardian\] pantalla de entrada pintada", 300)), "la pantalla de entrada"):
        return
    teclear("Ana")
    time.sleep(0.5)
    teclear("clave de Ana")
    if not comprobar(bool(esperar(r"\[guardian\] entra Ana", 60)), "entra Ana"):
        return
    esperar(r"\[barra\] botones: lanzador en", 60)
    f = esperar(r"\[fondo\] panel en pantalla: (\d+) × (\d+)", 60)
    w = esperar(r"\[workbench\] en pantalla: (\d+)x(\d+)", 60)
    time.sleep(4)
    ir(ANCHO // 2, ALTO // 2)
    pf, pw = capa("fondo", sin_origen=True), capa("workbench")
    if not comprobar(bool(f and w and pf and pw), f"los dos paneles: el del sistema en {pf}, el de los discos en {pw}"):
        return
    fw, fh = map(int, f[-1])
    ww, wh = map(int, w[-1])
    apuntar(f"el del sistema: {fw}x{fh} en {pf}; el de los discos: {ww}x{wh} en {pw}")
    capturar("00-paneles-de-serie", 1)

    # 2. El del sistema: arrastrado hacia el centro, y más pequeño (o más grande, si ya es de lo mínimo) con el derecho.
    dx = 360 if pf[0] < ANCHO // 2 else -360
    dy = 60 if pf[1] < ALTO // 2 else -60
    desde = largo()
    arrastrar_con_amiga(pf[0] + fw // 2, pf[1] + 30, dx, dy)
    m = panel_movido("monitor", "movido", desde)
    comprobar(m is not None and (m[2], m[3]) == (fw, fh), f"el compositor mueve el del sistema: {m}")
    g = esperar(r"\[fondo\] panel: la persona lo dejó en [^\n]*ENV: (-?\d+), ENVARC: (-?\d+)", 10, desde)
    comprobar(bool(g) and g[-1] == ("0", "0"), f"fondo guarda su sitio en ENV: y ENVARC: {g}")
    esperar(r"\[fondo\] panel en el sitio de la persona", 10, desde)
    time.sleep(1)
    pf2 = capa("fondo", desde, sin_origen=True)
    comprobar(pf2 is not None and pf2 != pf, f"el del sistema, en otro sitio: {pf} -> {pf2}")
    pf2 = pf2 or pf
    dw = -60 if fw - 60 >= 260 else 60
    dh = -50 if fh - 50 >= 220 else 50
    desde = largo()
    arrastrar_con_amiga(pf2[0] + fw - 8, pf2[1] + fh - 8, dw, dh, cual="right")
    m = panel_movido("monitor", "redimensionado", desde)
    comprobar(m is not None and (m[2], m[3]) == (fw + dw, fh + dh), f"el compositor redimensiona el del sistema a {fw + dw}x{fh + dh}: {m}")
    s = esperar(r"\[fondo\] panel en el sitio de la persona: (\d+)x(\d+)", 10, desde)
    comprobar(bool(s) and tuple(map(int, s[-1])) == (fw + dw, fh + dh), f"fondo se pone con ese tamaño: {s}")

    # 3. El de los discos: arrastrado, y más ancho por su borde izquierdo.
    # Hacia dentro, sin taparse con el del sistema (que queda en el centro, a la izquierda).
    dx = -200 if pw[0] > ANCHO // 2 else 200
    dy = 80 if pw[1] + wh + 80 < ALTO else 0
    desde = largo()
    arrastrar_con_amiga(pw[0] + ww // 2, pw[1] + 16, dx, dy)
    m = panel_movido("workbench", "movido", desde)
    # Su alto de verdad, el de la superficie (el de "en pantalla" es del primer cuadro, con las tarjetas entrando).
    comprobar(m is not None and m[2] == ww, f"el compositor mueve el de los discos: {m}")
    g = esperar(r"\[workbench\] discos: la persona los dejó en [^\n]*ENV: (-?\d+), ENVARC: (-?\d+)", 10, desde)
    comprobar(bool(g) and g[-1] == ("0", "0"), f"workbench guarda su sitio en ENV: y ENVARC: {g}")
    time.sleep(1)
    # Dónde quedó: lo que dice el compositor es desde la esquina del hueco que dejan las barras (aquí, la de arriba).
    pw2, wh = ((m[0] + ANCHO - m[4], m[1] + ALTO - m[5]), m[3]) if m else (pw, wh)
    comprobar(pw2 != pw, f"el de los discos, en otro sitio: {pw} -> {pw2}")
    desde = largo()
    arrastrar_con_amiga(pw2[0] + 4, pw2[1] + wh // 2, -80, 0)
    m = panel_movido("workbench", "redimensionado", desde)
    comprobar(m is not None and (m[2], m[3]) == (ww + 80, wh), f"el compositor ensancha el de los discos a {ww + 80}x{wh}: {m}")
    s = esperar(r"\[workbench\] discos en el sitio de la persona: (\d+)x(\d+)", 10, desde)
    comprobar(bool(s) and tuple(map(int, s[-1])) == (ww + 80, wh), f"workbench se pone con ese tamaño: {s}")
    ir(ANCHO // 2, ALTO - 30)
    capturar("01-paneles-movidos", 3)

    # 4. Ajustes > Escritorio, como en `tools/x86_uso_capturas.py`: el desplegable de procesos y su pie.
    abiertos = largo()
    p = esperar(r"\[barra\] CPU y memoria: [^\n]*; en \((\d+), (\d+)\)", 10)
    px, py = (int(p[-1][0]), int(p[-1][1])) if p else (1090, 20)
    clic(px, py)
    d = esperar(r"\[barra\] procesos abiertos: [^\n]*abrir el monitor en \((\d+), (\d+)\)", 15, abiertos)
    e = esperar(r"\[compositor\] capa de barra en \((-?\d+), (-?\d+)\)", 5, abiertos)
    ex, ey = (int(e[-1][0]), int(e[-1][1])) if e else (482, 44)
    centro = largo()
    clic(*((ex + int(d[-1][0]), ey + int(d[-1][1])) if d else (ex + 125, ey + 573)))
    if not comprobar(bool(esperar(r"\[compositor\] ventana de centro en", 20, centro)), "se abre Ajustes"):
        return
    v = ventana("centro", centro)
    if v:
        x, y, an, _ = v
        clic(x + an // 2, max(y - 20, 1))
        tecla("meta_l", "up")
    time.sleep(3)
    # Las categorías, maximizado: una cada 30 desde y = 118; Escritorio es la 7.ª.
    clic(90, 298)
    time.sleep(2)
    capturar("02-ajustes-escritorio", 2)
    # Las filas, maximizado: una cada 30 desde y = 182 (la 0, los menús); doble clic en el nombre, como Intro.
    def fila(v):
        desde = largo()
        clic(400, 182 + 30 * v, veces=2)
        r = esperar(r"\[centro\] Escritorio: ([^\n]*)", 10, desde)
        return desde, r
    desde, r = fila(13)
    comprobar(bool(r) and "disks-place en su sitio; guardado: 0" in r[-1], f"Ajustes vuelve los discos a su sitio: {r}")
    comprobar(bool(esperar(r"\[workbench\] discos: en su sitio de siempre", 10, desde)), "workbench vuelve a su sitio")
    desde, r = fila(12)
    comprobar(bool(r) and "monitor-place en su sitio; guardado: 0" in r[-1], f"Ajustes vuelve el del sistema a su sitio: {r}")
    comprobar(bool(esperar(r"\[fondo\] panel: en su sitio de siempre", 10, desde)), "fondo vuelve a su sitio")
    desde, r = fila(11)
    comprobar(bool(r) and "guardado: 0" in r[-1], f"Ajustes oculta el de los discos: {r}")
    comprobar(bool(esperar(r"\[workbench\] discos: ajustes en marcha: escondidos", 10, desde)), "workbench los esconde")
    capturar("03-ajustes-discos-ocultos", 2)
    desde, r = fila(11)
    comprobar(bool(r) and "guardado: 0" in r[-1], f"Ajustes vuelve a enseñar el de los discos: {r}")
    comprobar(bool(esperar(r"\[workbench\] discos: ajustes en marcha: a la vista", 10, desde)), "workbench los enseña")
    capturar("04-ajustes-en-su-sitio", 2)
    # Ajustes se cierra con el botón de su barra (maximizado: arriba a la derecha, bajo la barra del sistema).
    clic(ANCHO - 20, 59)
    time.sleep(3)
    ir(ANCHO // 2, ALTO - 30)
    pf3, pw3 = capa("fondo", sin_origen=True), capa("workbench")
    comprobar(pf3 == pf, f"el del sistema, donde estaba al entrar: {pf3}")
    comprobar(pw3 == pw, f"el de los discos, donde estaba al entrar: {pw3}")
    capturar("05-paneles-en-su-sitio", 2)


qemu = None
try:
    if os.path.exists(qmp_ruta):
        os.unlink(qmp_ruta)
    entorno = dict(os.environ, VENTANA="none", PANTALLA=f"{ANCHO}x{ALTO}", QMP=qmp_ruta, AUDIO="none")
    qemu = subprocess.Popen(["../tools/qemu_x86_a_mano.sh"], env=entorno, stdout=subprocess.DEVNULL, start_new_session=True)
    principal()
except Exception as e:  # noqa: BLE001: se dice y cuenta como fallo
    comprobar(False, f"falla el guion: {e!r}")
finally:
    if qemu:
        try:
            os.killpg(qemu.pid, signal.SIGTERM)
            qemu.wait(10)
        except (OSError, subprocess.TimeoutExpired):
            os.killpg(qemu.pid, signal.SIGKILL)
    if os.path.exists(qmp_ruta):
        os.unlink(qmp_ruta)
apuntar("paneles: " + ("bien" if not fallos else f"MAL ({len(fallos)}): " + "; ".join(fallos)))
sys.exit(1 if fallos else 0)
