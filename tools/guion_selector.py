#!/usr/bin/env python3
"""S57: el selector de fondos (`wallpapers`, Amiga+W) en pantalla y con capturas, por el monitor de QEMU, con la imagen
de usar (`virt-uso`), como lo haría una persona (`make arranque-virt-selector`; lo pidió el usuario).

Uso (lo lanza `tools/prueba_uefi.sh` con SELECTOR_CAPTURAS=prefijo): guion_selector.py MONITOR SEGUNDOS SERIE PREFIJO

1. Entra Ana. Espera a que el selector esté listo y vigile `ENV:Desktop`.
2. Amiga+W: el selector, en franjas (PREFIJO.1-franjas). Una flecha: la vista previa detrás (PREFIJO.2-vista-NN).
3. Tab: la cuadrícula (PREFIJO.3-cuadricula); Tab: el panal (PREFIJO.4-panal).
4. El punto de color de uno de los fondos: el filtro por color (PREFIJO.5-color); otra vez, sin filtro.
5. "/mar": la búsqueda (PREFIJO.6-buscar); Esc la quita.
6. F: favorito. Otra flecha, la vista previa, e Intro: se queda con él (PREFIJO.7-elegido): `ENV:Desktop/wallpaper`
   cambia (lo dice el selector) y `fondo` lo pinta y se queda con él al acabar la vista previa.
7. Otra vez Amiga+W, una flecha y Esc: vuelve al de antes sin cambiar nada (PREFIJO.8-vuelve).
8. Desde Ajustes no (lo prueba la fila de Apariencia en otra prueba): la orden `Wallpaper SELECTOR` desde un Shell lo
   abre (PREFIJO.9-desde-shell) y R pone uno al azar en vista previa; Esc.

Lo que hace, con la hora, en PREFIJO.guion.txt. Las capturas, en PNG.
"""
import os
import re
import socket
import sys
import time

ruta, total, serie, prefijo = sys.argv[1], float(sys.argv[2]), sys.argv[3], sys.argv[4]
inicio = time.time()
ANCHO = int(os.environ.get("SELECTOR_ANCHO", "1280"))
ESPECIALES = {" ": "spc", "-": "slash", ".": "dot", ",": "comma", "/": "shift-7", "=": "shift-0", ":": "shift-dot",
              "_": "shift-slash", '"': "shift-2", ">": "shift-less"}


def apuntar(texto_):
    with open(prefijo + ".guion.txt", "a") as f:
        f.write(f"{time.time() - inicio:6.1f} s: {texto_}\n")


def mandar(*ordenes, pausa=0.05):
    s = socket.socket(socket.AF_UNIX)
    s.connect(ruta)
    for o in ordenes:
        s.sendall(o.encode() + b"\n")
        time.sleep(pausa)
    s.close()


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
        time.sleep(0.2)
    apuntar(f"no sale: {patron}")
    return None


def teclear(orden, intro=True):
    teclas = []
    for c in orden:
        if c in ESPECIALES:
            teclas.append("sendkey " + ESPECIALES[c])
        elif c.isupper():
            teclas.append("sendkey shift-" + c.lower())
        else:
            teclas.append("sendkey " + c)
    if intro:
        teclas.append("sendkey ret")
    mandar(*teclas, pausa=0.12)


def ir_a(x, y):
    mandar(*["mouse_move -100 -100"] * 30, pausa=0.03)
    pasos = []
    while x > 0 or y > 0:
        dx, dy = min(x, 100), min(y, 100)
        pasos.append(f"mouse_move {dx} {dy}")
        x, y = x - dx, y - dy
    mandar(*pasos, pausa=0.05)
    time.sleep(0.3)


def clic(x, y):
    ir_a(x, y)
    mandar("mouse_button 1", "mouse_button 0", pausa=0.1)


def capturar(nombre, espera=1.0):
    time.sleep(espera)
    ppm = f"{prefijo}.{nombre}.ppm"
    mandar("screendump " + ppm)
    time.sleep(0.6)
    try:
        from PIL import Image
        Image.open(ppm).save(ppm[:-4] + ".png")
        os.remove(ppm)
    except Exception as e:
        apuntar(f"sin PNG de {nombre}: {e}")
    apuntar(f"captura {nombre}")


def rafaga(nombre, n, cada=0.2):
    hechas = []
    for k in range(n):
        ppm = f"{prefijo}.{nombre}-{k:02d}.ppm"
        mandar("screendump " + ppm)
        hechas.append(ppm)
        time.sleep(cada)
    time.sleep(1)
    try:
        from PIL import Image
        for p in hechas:
            if os.path.exists(p):
                Image.open(p).save(p[:-4] + ".png")
                os.remove(p)
    except Exception as e:
        apuntar(f"sin PNG: {e}")
    apuntar(f"ráfaga {nombre}: {n}")


def lanzar(nombre):
    """Abre el lanzador de la barra, busca `nombre` y lo lanza con Intro."""
    bb = esperar(r"\[barra\] botones: lanzador en \((\d+), (\d+)\)", 10)
    if not bb:
        return False
    abiertos = texto().count("[barra] lanzador abierto")
    clic(int(bb[-1][0]), int(bb[-1][1]))
    hasta = time.time() + 10
    while time.time() < hasta and texto().count("[barra] lanzador abierto") <= abiertos:
        time.sleep(0.25)
    time.sleep(0.5)
    mandar(*["sendkey " + c for c in nombre], pausa=0.25)
    esperar(r'\[barra\] busca "%s": ' % nombre, 15)
    time.sleep(0.5)
    mandar("sendkey ret")
    return True


def sitios(desde, vista):
    """Lo que dice el selector de la vista (la última vez desde `desde`): las miniaturas y los botones."""
    m = esperar(r"\[wallpapers\] view %s: ([^\n]*)" % vista, 30, desde)
    if not m:
        return {}
    linea = m[-1]
    d = {f"m{n}": (int(x), int(y)) for n, x, y in re.findall(r" (\d+) at \((\d+), (\d+)\)", linea)}
    d.update({n: (int(x), int(y)) for n, x, y in re.findall(r"(\w+) at \((\d+), (\d+)\)", linea) if not n.isdigit()})
    return d


def colores(desde):
    m = esperar(r"\[wallpapers\] colours:([^\n]*)", 30, desde)
    if not m:
        return {}
    return {n: (int(x), int(y)) for n, x, y in re.findall(r"(\w+) \((\d+), (\d+)\)", m[-1])}


def principal():
    time.sleep(3)
    if not esperar(r"\[guardian\] pantalla de entrada pintada", 240):
        return
    ir_a(ANCHO - 10, 10)
    teclear("Ana")
    time.sleep(0.5)
    teclear("clave de Ana")
    if not esperar(r"\[guardian\] entra Ana", 60):
        return
    apuntar("entra Ana")
    esperar(r"\[wallpapers\] vigila ENV:Desktop", 30)
    time.sleep(6)
    ir_a(ANCHO - 10, 5)
    capturar("0-escritorio", 1)
    # 2. Amiga+W: el selector, en franjas.
    marca = len(texto())
    mandar("sendkey meta_l-w")
    if not esperar(r"\[wallpapers\] open on", 20, marca):
        return
    s = sitios(marca, "strips")
    cols = colores(marca)
    esperar(r"\[wallpapers\] thumbnails: \d+ made", 120, marca)
    capturar("1-franjas", 1.5)
    marca = len(texto())
    mandar("sendkey right")
    if esperar(r"\[wallpapers\] preview ", 10, marca):
        rafaga("2-vista", 6, 0.15)
        esperar(r"\[fondo\] vista previa del selector: ", 10, marca)
        capturar("2-vista-fin", 2)
    # 3. La cuadrícula y el panal.
    marca = len(texto())
    mandar("sendkey tab")
    sitios(marca, "grid")
    capturar("3-cuadricula", 1.5)
    marca = len(texto())
    mandar("sendkey tab")
    s = sitios(marca, "honeycomb") or s
    capturar("4-panal", 1.5)
    # 4. El filtro por color: el de atardecer.png (o el primero que salga).
    m = re.findall(r"\[wallpapers\] thumbnail of [^:]*atardecer\.png: \d+ × \d+, (\w+)", texto())
    grupos = re.findall(r"\[wallpapers\] thumbnail of [^:]*: \d+ × \d+, (\w+)", texto())
    grupo = (m or grupos or ["red"])[-1]
    if grupo in cols:
        marca = len(texto())
        clic(*cols[grupo])
        esperar(r"\[wallpapers\] filter: group=%s" % grupo, 10, marca)
        capturar("5-color", 1.5)
        marca = len(texto())
        clic(*cols[grupo])
        esperar(r"\[wallpapers\] filter: none", 10, marca)
    ir_a(ANCHO - 10, 5)
    # 5. La búsqueda: "/" y "mar".
    marca = len(texto())
    teclear("/mar", intro=False)
    esperar(r"\[wallpapers\] filter: search=mar", 10, marca)
    capturar("6-buscar", 1.5)
    marca = len(texto())
    mandar("sendkey esc")
    esperar(r"\[wallpapers\] filter: none", 10, marca)
    # 6. F (favorito), otra flecha, la vista previa e Intro.
    marca = len(texto())
    mandar("sendkey f")
    esperar(r"\[wallpapers\] favourite ", 10, marca)
    mandar("sendkey right")
    time.sleep(0.4)
    mandar("sendkey right")
    esperar(r"\[wallpapers\] preview ", 10, marca)
    esperar(r"\[fondo\] vista previa del selector: ", 10, marca)
    time.sleep(2.5)
    marca = len(texto())
    mandar("sendkey ret")
    esperar(r"\[wallpapers\] kept ", 10, marca)
    esperar(r"\[fondo\] vista previa del selector: acabada; se queda", 15, marca)
    esperar(r"\[wallpapers\] closed", 10, marca)
    capturar("7-elegido", 2)
    # 7. Otra vez, una flecha y Esc: vuelve al de antes.
    marca = len(texto())
    mandar("sendkey meta_l-w")
    esperar(r"\[wallpapers\] view \w+:", 20, marca)
    time.sleep(1)
    mandar("sendkey left")
    esperar(r"\[wallpapers\] preview ", 10, marca)
    esperar(r"\[fondo\] vista previa del selector: ", 10, marca)
    time.sleep(2.5)
    marca = len(texto())
    mandar("sendkey esc")
    esperar(r"\[wallpapers\] back, nothing changed", 10, marca)
    esperar(r"\[fondo\] vista previa del selector: acabada; se queda", 15, marca)
    capturar("8-vuelve", 2.5)
    # 8. Desde el Shell: `Wallpaper SELECTOR`, y R (al azar).
    marca = len(texto())
    if lanzar("shell") and esperar(r"\[shell\] ventana en pantalla", 60, marca):
        time.sleep(2)
        marca = len(texto())
        teclear("Wallpaper SELECTOR")
        if esperar(r"\[wallpapers\] asked to open", 20, marca):
            esperar(r"\[wallpapers\] view \w+:", 20, marca)
            capturar("9-desde-shell", 1.5)
            marca = len(texto())
            mandar("sendkey r")
            esperar(r"\[wallpapers\] random: ", 10, marca)
            esperar(r"\[fondo\] vista previa del selector: ", 10, marca)
            capturar("9-azar", 2.5)
            mandar("sendkey esc")
            esperar(r"\[wallpapers\] closed", 10, marca)
    time.sleep(2)
    apuntar("fin")


try:
    principal()
except Exception as e:  # noqa: BLE001
    apuntar(f"el guion se cae: {e!r}")
