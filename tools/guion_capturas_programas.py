#!/usr/bin/env python3
"""Las capturas de los programas grandes de Linux con el aspecto del usuario (linux-apps-grandes).

Uso (lo lanza `make capturas-programas`, con QEMU ya en marcha por `tools/demo.py grabar --guion no`):
    guion_capturas_programas.py DIR SALIDA [programas...]

La imagen de usar a 1920x1080, con la red de verdad (la de usuario de QEMU sin `restrict`): entra Ana, abre un Shell
desde el lanzador y pone el tema oscuro y el perfil de shiva de la barra (`Ajuste DMS SYS:Prefs/Presets/DMS/shiva.json
GUARDAR`). Después, en la terminal de la caja Linux, abre cada programa (`prueba-<programa>`, con su acción; Chrome
con una página de verdad de Internet) y captura la pantalla con él delante (SALIDA/<programa>.png); lo cierra y sigue.
Al final, varios a la vez junto al Shell y Ajustes de DashOS (SALIDA/varios.png). Lo que pasa, con la hora, en
SALIDA/guion.txt. El fondo es el del usuario: solo va en el disco de esta prueba, nunca en git.
"""
import os
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import demo  # noqa: E402

carpeta, salida = Path(sys.argv[1]), Path(sys.argv[2])
lista = sys.argv[3:] or ["chrome", "code", "claude", "libreoffice", "gimp", "blender", "obs"]
salida.mkdir(parents=True, exist_ok=True)
d0, ancho, alto, inicio = demo.a_mano(carpeta)
d = demo.Demo(d0, inicio, ancho, alto)
# Chrome con una página de verdad (la red de la caja, de punta a punta: DHCP, DNS, HTTPS).
ACCION = {"chrome": "https://www.wikipedia.org"}
TITULO = {"chrome": r"Wikipedia", "code": r"ejemplo\.c", "claude": r"Claude", "libreoffice": r"carta\.fodt",
          "gimp": r"imagen", "blender": r"Blender", "obs": r"OBS"}


def apuntar(t):
    with open(salida / "guion.txt", "a") as f:
        f.write(f"{d.t():7.1f} s: {t}\n")


def captura(nombre):
    p = d.d / f"{nombre}.ppm"
    d.mon.orden(f"screendump {p}")
    time.sleep(2.5)
    try:
        from PIL import Image
        Image.open(p).save(salida / f"{nombre}.png")
        apuntar(f"captura {nombre}.png")
    except Exception as e:
        apuntar(f"captura {nombre}: {e}")


def terminal():
    """La ventana de la terminal de la caja Linux (nativa): (x, y, ancho, alto)."""
    v = demo_ventanas(r"caja-linux")
    return v[-1] if v else None


def demo_ventanas(de):
    return [tuple(map(int, m)) for m in re.findall(
        r"\[compositor\] ventana de " + de + r" en \((-?\d+), (-?\d+)\)(?: geometría \([^)]*\))? de (\d+)x(\d+)", d.texto())]


def en_terminal(orden):
    t = terminal()
    if t:
        x, y, w, h = t
        d.clic(x + 40, y + h - 30)
        time.sleep(1.0)
    d.teclear(orden, intro=True, pausa=0.1)


def linux(n):
    return len(re.findall(r"\[compositor\] ventana de caja-linux \(un programa de su puente de Wayland\)", d.texto()))


def principal():
    if not d.esperar(r"\[guardian\] pantalla de entrada pintada", 600):
        apuntar("sin pantalla de entrada")
        return
    time.sleep(3)
    d.ir(960, 700)
    d.teclear("Ana", pausa=0.25)
    time.sleep(0.6)
    d.tecla("ret")
    time.sleep(1)
    d.teclear("clave de Ana", pausa=0.2)
    d.tecla("ret")
    if not d.esperar(r"\[guardian\] entra Ana", 90):
        apuntar("Ana no entra")
        return
    apuntar("entra Ana")
    time.sleep(8)
    # Un Shell desde el lanzador de la barra, y el aspecto de shiva.
    bb = d.esperar(r"\[barra\] botones: lanzador en \((\d+), (\d+)\)", 60)
    m = re.findall(r"\[barra\] botones: lanzador en \((\d+), (\d+)\)", d.texto())
    if m:
        d.clic(int(m[-1][0]), int(m[-1][1]))
        time.sleep(2)
        d.teclear("Shell", pausa=0.25)
        time.sleep(1.5)
        d.tecla("ret")
        time.sleep(6)
        d.teclear("Ajuste tema oscuro", intro=True)
        time.sleep(3)
        d.teclear("Ajuste DMS SYS:Prefs/Presets/DMS/shiva.json GUARDAR", intro=True)
        time.sleep(6)
        apuntar("aspecto de shiva puesto" if bb else "sin lanzador")
    # La caja Linux: su terminal y root dentro.
    if not d.esperar(r"linux: caja login: root \(automatic login\)", 900):
        apuntar("la caja Linux no llegó a root")
        return
    time.sleep(10)
    captura("0-escritorio")
    en_terminal("prueba-red www.wikipedia.org https://www.wikipedia.org/")
    if d.esperar(r"linux: red: \d+, \d+ bytes en", 120):
        for l in re.findall(r"linux: (red: [^\n]*)", d.texto()):
            apuntar(l.strip())
    # Uno a uno con el director de la imagen (`prueba-programas`: abre cada uno, dice su memoria y lo cierra solo al cabo
    # de un rato), sin teclear con los programas delante (a 1920x1080 tapan la terminal).
    en_terminal(f"PAGINA_CHROME={ACCION['chrome']} ESPERA=30 PAUSA=50 prueba-programas " + " ".join(lista))
    vistos = {}
    for p in lista:
        vistos[p] = vistos.get(p, 0) + 1
        n = linux(0)
        cerrados = len(re.findall(r"programas: " + p + r" (?:cerrado|sigue abierto|acabó sin ventana)", d.texto()))
        d.esperar(r"linux: " + p + r": empieza", 1800, vistos[p] - 1)
        marca = len(d.texto())
        t0 = time.time()
        while time.time() - t0 < 900 and linux(0) <= n and not re.search(r"programas: " + p + r" acabó sin ventana", d.texto()[marca:]):
            time.sleep(1)
        if linux(0) <= n:
            apuntar(f"{p}: sin ventana")
            d.esperar(r"programas: " + p + r" (?:cerrado|sigue abierto|acabó sin ventana)", 600, cerrados)
            continue
        apuntar(f"{p}: ventana a los {time.time() - t0:.1f} s")
        hasta = time.time() + 120
        while time.time() < hasta and not re.search(r"\[barra\] título: Linux · [^\n]*" + TITULO[p], d.texto()[marca:]):
            time.sleep(1)
        time.sleep(20)
        captura(p)
        d.esperar(r"programas: " + p + r" (?:cerrado|sigue abierto|acabó sin ventana)", 600, cerrados)
    d.esperar(r"linux: programas: hecho", 900)
    time.sleep(5)
    # Varios a la vez, junto a los programas de DashOS (el Shell y la terminal de la caja ya están).
    en_terminal("prueba-varios " + " ".join(os.environ.get("CAPTURAS_VARIOS", "chrome libreoffice gimp").split()))
    if d.esperar(r"linux: varios: \d+ títulos", 1500):
        time.sleep(40)
        captura("varios")
    apuntar("hecho")


principal()
