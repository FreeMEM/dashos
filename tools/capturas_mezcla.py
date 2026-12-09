#!/usr/bin/env python3
"""Capturas del escritorio de DashOS con programas de las tres clases a la vez: nativos (Shell, explorador, monitor del
sistema), de la caja Amiga (Tachyon, Forja, GadTools, ReAction) y de la caja Linux (Firefox, foot, GTK 4).

  capturas_mezcla.py DIR SALIDA [--efi E --disco D]

Arranca la imagen de la demo (hecha antes con `make demo DEMO_GUION=no`: `kernel/target/demo/disco-arch.img` y el EFI
de `uefi/`) con `tools/demo.py grabar --guion no` en DIR, a 1920x1080, y la maneja como una persona: entra como Ana,
abre el explorador y el monitor del sistema, lanza en la terminal de Linux Firefox, foot y GTK 4, abre el Shell (con el
perfil de shiva: `Setting DMS ...`) y lo coloca todo. La caja Amiga va a su ritmo (la batería de las capturas): cuando
sale cada programa suyo, se encoge hacia la esquina de abajo a la derecha (o se lleva allí) y se captura la pantalla con
el dock a la vista. Las capturas van a SALIDA, fuera del repositorio (llevan el fondo y los programas del usuario).

Lo aprendido al hacerlo (docs/bitacoras/capturas-mezcla.md):
- La ventana de Tachyon dura unos 20 s: no da para encogerla y luego moverla. Por eso la zona de la caja Amiga es la
  esquina de abajo a la derecha: las ventanas grandes salen pegadas a ella y basta un tirón de su esquina de arriba a
  la izquierda.
- La guardia pregunta por los virus de laboratorio de la caja al poco de entrar. Una pregunta se lleva el teclado: lo
  que se teclea entonces se pierde, y una "e" o una "s" suelta contestaría. Se teclea letra a letra mirando antes si
  hay una pregunta, y si la hay se repite la orden entera. La pregunta se contesta "no" a los 3 s.
- La terminal de Linux no lee hasta que sale su indicador; y cualquier clic en ella puede caer en una ventana de la caja
  Amiga que acaba de salir encima: se trae antes con el dock.
"""
import os
import re
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import demo  # noqa: E402

RAIZ = Path(__file__).resolve().parent.parent
ANCHO, ALTO = 1920, 1080

# La caja Amiga, en la esquina de abajo a la derecha: marco entero (con la barra de DashOS) de ZONA_AMIGA.
ZONA_AMIGA = (850, 440, 1020, 640)
# Dónde va lo demás: la esquina de arriba a la izquierda del contenido (las de la barra de DashOS la llevan 40 encima).
SITIO = {
    "firefox": (1130, 60),
    "gtk": (1130, 60),
    "foot": (1450, 250),
    "explorador": (20, 50),
    "shell": (20, 730),
    "centro": (60, 560),
}
DOCK = {"firefox": "linux:firefox", "gtk": "linux:org.gtk.WidgetFactory4", "foot": "linux:foot",
        "explorador": "explorador", "shell": "Shell", "centro": "centro", "terminal": "linux:?"}
LINUX = (r"\[compositor\] ventana de caja-linux \(un programa de su puente de Wayland\) en \((-?\d+), (-?\d+)\) "
         r"geometría \((\d+), (\d+), (\d+), (\d+)\) de (\d+)x(\d+)")
AMIGA = r"\[compositor\] ventana de caja-amiga en \((-?\d+), (-?\d+)\) de (\d+)x(\d+)"
PREGUNTA = "[guardian] pregunta en pantalla: "


class Mano(demo.Demo):
    """La Demo de `tools/demo.py` con lo que hace falta aquí: Super, la guardia, el dock y escribir sin que se cuele
    una respuesta."""

    def __init__(self, d, inicio):
        super().__init__(d, inicio, ANCHO, ALTO)
        self.leido, self.limpio = 0, ""
        self.cerrojo_texto = threading.Lock()

    def texto(self):
        """La salida serie sin colores, leyendo solo lo nuevo (hasta el último salto de línea): leerla entera en cada
        letra tecleada hacía que escribir una orden tardara medio minuto."""
        with self.cerrojo_texto:
            try:
                with open(self.d / "serie.txt", "rb") as f:
                    f.seek(self.leido)
                    nuevo = f.read()
            except OSError:
                return self.limpio
            fin = nuevo.rfind(b"\n") + 1
            if fin:
                self.leido += fin
                self.limpio += re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", nuevo[:fin].decode(errors="replace"))
            return self.limpio

    def todo(self, patron):
        return re.findall(patron, self.texto())

    def tecla_qmp(self, nombre, abajo):
        self.qmp.eventos([{"type": "key", "data": {"down": abajo, "key": {"type": "qcode", "data": nombre}}}])

    def mover(self, x0, y0, x1, y1):
        """Super y arrastrar: la ventana de debajo de (x0, y0) va con el cursor hasta (x1, y1)."""
        self.ir(x0, y0, pasos=4, s=0.2)
        self.tecla_qmp("meta_l", True)
        time.sleep(0.15)
        self.arrastrar(x0, y0, x1, y1)
        time.sleep(0.15)
        self.tecla_qmp("meta_l", False)
        time.sleep(0.5)

    # --- La guardia ---

    def preguntas(self):
        t = self.texto()
        return t.count(PREGUNTA), t.count("? El usuario dice ")

    def pendiente(self):
        p, c = self.preguntas()
        return p > c

    def esperar_guardia(self):
        while self.pendiente():
            time.sleep(0.4)

    def escribir(self, texto, foco, borrar="ctrl-u", ventana=None, intentos=6):
        """Teclea `texto` e Intro en la ventana `ventana` (se trae con el dock y se le da un clic en `foco`), letra a
        letra y mirando antes de cada una que la guardia no esté preguntando. Si pregunta a medias, se espera, se vuelve
        a la ventana, se borra la línea y se repite."""
        for _ in range(intentos):
            self.esperar_guardia()
            if ventana and not self.traer(ventana):
                return False  # sin la ventana, las teclas irían a otra
            if foco:
                self.clic(*foco)
                time.sleep(0.5)
            self.tecla(borrar)
            cortada = False
            for c in texto:
                if self.pendiente():
                    cortada = True
                    break
                self.teclear(c, pausa=0.05)
            if not cortada and not self.pendiente():
                self.tecla("ret")
                return True
            self.apuntar(f"una pregunta cortó \"{texto}\": se repite")
            time.sleep(1)
        return False

    # --- El dock ---

    def dock(self):
        lista = self.todo(r"\[dock\] ventanas: \d+ \(([^)]*)\)")
        # El dock pone también su burbuja como capa suya (más arriba): el cuerpo es el que va pegado abajo.
        capa = [c for c in self.todo(r"\[compositor\] capa de dock en \((-?\d+), (-?\d+)\)") if int(c[1]) > ALTO - 80]
        return (lista[-1].split(", ") if lista else []), (tuple(map(int, capa[-1])) if capa else None)

    def ensenar_dock(self):
        self.ir(960, ALTO - 1, pasos=6, s=0.3)
        time.sleep(1.2)

    def traer(self, nombre):
        """Trae al frente la ventana `nombre` (de DOCK) con un clic en su icono del dock."""
        self.esperar_guardia()
        nombre = DOCK.get(nombre, nombre)
        self.ensenar_dock()
        items, capa = self.dock()
        if nombre not in items or not capa:
            self.apuntar(f"el dock no tiene {nombre}: {items}")
            return False
        # Iconos de 40 con relleno 4 y separación 4 (lo de shiva): el lanzador primero.
        i = len(items) - 1 - items[::-1].index(nombre)  # la última, si hay varias (las de la caja Amiga)
        x = capa[0] + 29 + 44 * (1 + i)
        self.ir(x, ALTO - 23, pasos=6, s=0.3)
        time.sleep(0.3)
        self.clic(x, ALTO - 23)
        time.sleep(1.0)
        return True

    def llevar(self, nombre, x, y, punto):
        """Trae `nombre` y la lleva con Super de (x, y) (su contenido) a SITIO; la coge por `punto` (relativo)."""
        if not self.traer(nombre):
            return False
        tx, ty = SITIO[nombre]
        px, py = x + punto[0], y + punto[1]
        self.mover(px, py, px + tx - x, py + ty - y)
        self.apuntar(f"{nombre}: de ({x}, {y}) a ({tx}, {ty})")
        return True

    def captura(self, nombre, salida, dock=True):
        """La pantalla, con el dock a la vista (el ratón en su borde izquierdo, sin burbuja)."""
        if dock:
            self.ensenar_dock()
            _, capa = self.dock()
            if capa:
                self.ir(capa[0] + 5, ALTO - 2, pasos=4, s=0.2)
            time.sleep(1.5)
        ppm = self.d / f"{nombre}.ppm"
        self.mon.orden(f"screendump {ppm}")
        from PIL import Image
        Image.open(ppm).save(Path(salida) / f"{nombre}.png")
        ppm.unlink()
        self.apuntar(f"captura {nombre}")


class Guardia(threading.Thread):
    """Contesta "no" a cada pregunta de la guardia a los 3 s, como quien la lee. Si su ventana ha perdido el teclado
    (un clic de otro sitio), se lo devuelve con un clic en su título."""

    def __init__(self, m):
        super().__init__(daemon=True)
        self.m = m

    def run(self):
        while True:
            antes = self.m.preguntas()
            if antes[0] <= antes[1]:
                time.sleep(0.4)
                continue
            time.sleep(3)
            if self.m.preguntas() != antes:
                continue
            # Si un clic de otro sitio le ha quitado el teclado a la pregunta, se le devuelve; y "no". Si no llega (un
            # clic a la vez), se repite a los 3 s: sin contestar, la pregunta se queda 30 s.
            t = self.m.texto()
            estado = re.findall(r"\[guardian\] ventana del sistema: (tiene|pierde) el teclado", t)
            capa = re.findall(r"\[compositor\] capa de guardian en \((-?\d+), (-?\d+)\)", t)
            if estado and estado[-1] == "pierde" and capa:
                self.m.clic(int(capa[-1][0]) + 60, int(capa[-1][1]) + 40)
                time.sleep(0.5)
            self.m.tecla("n")
            self.m.apuntar(f"pregunta {antes[0]}: no")
            time.sleep(1)


def ventana_amiga(m, titulo, desde):
    """Dónde ha puesto el compositor la ventana Amiga `titulo` que acaba de salir: (x, y del contenido, ancho, alto con
    la barra). La caja dice su tamaño y su escala; el compositor, el sitio (antes o después): se casan por el tamaño."""
    hasta = time.time() + 15
    while time.time() < hasta:
        t = m.texto()
        i = t.find(titulo, desde)
        if i >= 0:
            linea = t[t.rfind("\n", 0, i):i]
            g = re.search(r"\((\d+)x(\d+), a (\d+)x", linea)
            if g:
                an, al, e = map(int, g.groups())
                v = [w for w in re.findall(AMIGA, t[max(0, i - 3000):])
                     if (int(w[2]), int(w[3])) == (an * e, al * e + 40)]
                if v:
                    return tuple(map(int, v[-1]))
        time.sleep(0.2)
    m.apuntar(f"no se sabe dónde está {titulo}")
    return None


def encoger_amiga(m, w):
    """Una ventana Amiga grande pegada a la esquina de abajo a la derecha: un tirón de su esquina de arriba a la
    izquierda la deja del tamaño de ZONA_AMIGA, sin moverla."""
    x, y, an, al = w
    # Delante, por si algo se ha puesto encima al salir (la franja del borde solo es suya si es la de más arriba).
    m.traer("amiga:caja-amiga")
    arriba = y - 40
    zan, zal = ZONA_AMIGA[2:]
    nx, ny = max(x, x + an - zan), max(arriba, arriba + al - zal)
    m.arrastrar(x - 3, arriba - 3, nx - 3, ny - 3)
    m.apuntar(f"Amiga: de ({x}, {arriba}) {an}x{al} a ({nx}, {ny}) {x + an - nx}x{arriba + al - ny}")


def llevar_amiga(m, w):
    """Una ventana Amiga pequeña, por su barra, a la esquina de arriba a la izquierda de ZONA_AMIGA."""
    x, y, an, al = w
    m.traer("amiga:caja-amiga")
    zx, zy = ZONA_AMIGA[:2]
    m.arrastrar(x + 160, y - 20, zx + 160, zy + 20)
    m.apuntar(f"Amiga: de ({x}, {y - 40}) a ({zx}, {zy})")


def colocar_linux(m, hecho):
    """Lleva a su sitio cada ventana de Linux nueva: por su tamaño se sabe cuál es."""
    for v in m.todo(LINUX):
        x, y, gx, gy, gw, gh, an, al = map(int, v)
        cual = "foot" if gw < 700 else ("firefox" if gh >= 940 or gw == 1280 else "gtk")
        if cual in hecho:
            continue
        time.sleep(1.5)
        if m.llevar(cual, x + gx, y + gy, (min(gw // 3, 300), 60)):
            hecho.add(cual)


def correr(m, salida):
    Guardia(m).start()
    if not m.esperar(r"\[guardian\] pantalla de entrada pintada", 600):
        return
    time.sleep(2)
    m.teclear("Ana", intro=True, pausa=0.2)
    time.sleep(1)
    m.teclear("clave de Ana", intro=True, pausa=0.15)
    if not m.esperar(r"\[guardian\] entra Ana", 60):
        return
    m.apuntar("entra Ana")
    time.sleep(2)

    # El explorador, con doble clic en SYS del Workbench (la columna de la derecha), antes de que algo lo tape; y el
    # monitor del sistema: la píldora de la CPU de la barra y, en su desplegable, "Abrir el monitor del sistema". Si
    # no sale a la primera (un clic a destiempo), otra vez.
    explorador = centro = None
    for _ in range(3):
        ic = m.esperar(r"\[workbench\] en pantalla: \d+x\d+, icono de SYS en \((\d+), (\d+)\)", 10)
        wb = m.todo(r"\[compositor\] capa de workbench en \((-?\d+), (-?\d+)\)")
        sysx = (int(wb[-1][0]) if wb else ANCHO - 104) + (int(ic[0]) if ic else 52)
        sysy = (int(wb[-1][1]) if wb else 20) + (int(ic[1]) if ic else 48) + 10
        n = m.cuenta(r"\[compositor\] ventana de explorador en")
        m.esperar_guardia()
        m.ir(sysx, sysy)
        time.sleep(0.5)
        m.clic(sysx, sysy, veces=2)
        explorador = m.esperar(r"\[compositor\] ventana de explorador en \((-?\d+), (-?\d+)\) de (\d+)x(\d+)", 15,
                               desde=n)
        if explorador:
            break
    time.sleep(1.5)
    for _ in range(3):
        pc = m.todo(r"\[barra\] CPU y memoria: [^\n]*; en \((-?\d+), (-?\d+)\)")
        if not pc:
            break
        n = m.cuenta(r"\[compositor\] ventana de centro en")
        m.esperar_guardia()
        marca = len(m.texto())
        m.clic(int(pc[-1][0]), int(pc[-1][1]))
        if not m.esperar(r"\[barra\] procesos abiertos: [^\n]*abrir el monitor en", 10):
            continue
        time.sleep(1.5)
        t = m.texto()
        i = t.rfind("[barra] procesos abiertos")
        b = re.findall(r"abrir el monitor en \((\d+), (\d+)\)", t[i:])
        capa = re.findall(r"\[compositor\] capa de barra en \((-?\d+), (-?\d+)\)", t[max(marca, i - 2000):])
        capa = [c for c in capa if int(c[1]) > 30]  # el desplegable, no la barra (arriba del todo)
        if i < marca or not b or not capa:
            m.tecla("esc")
            continue
        m.esperar_guardia()
        m.clic(int(capa[-1][0]) + int(b[-1][0]), int(capa[-1][1]) + int(b[-1][1]))
        centro = m.esperar(r"\[compositor\] ventana de centro en \((-?\d+), (-?\d+)\) de (\d+)x(\d+)", 15, desde=n)
        if centro:
            break
        m.tecla("esc")

    # La terminal de la caja Linux (cuando ya lee): Firefox, foot y GTK 4, de fondo. Firefox tarda casi un minuto.
    if m.esperar(r"caja-linux\] linux: caja login: root \(automatic login\)", 120):
        time.sleep(2)
    t = m.todo(r"\[compositor\] ventana de caja-linux en \((-?\d+), (-?\d+)\) de (\d+)x(\d+)")
    tx, ty, tan, tal = map(int, t[0]) if t else (72, 112, 656, 416)
    terminal = (tx + tan // 2, ty + tal - 30)
    pide = {"firefox": "firefox: empieza", "foot": "foot: lista", "gtk": "gtk: empieza"}
    lanzados = {}

    def lanzar_linux():
        for prog, dice in pide.items():
            if dice not in m.texto() and time.time() - lanzados.get(prog, 0) > 45:
                m.escribir(f"prueba-{prog} >/dev/null 2>&1 &", terminal, ventana="terminal")
                lanzados[prog] = time.time()
                time.sleep(0.5)
    lanzar_linux()
    m.apuntar("Linux lanzado")

    # El Shell, desde el lanzador: el perfil de shiva (modo oscuro y su barra).
    bb = m.todo(r"\[barra\] botones: lanzador en \((\d+), (\d+)\)")
    lx, ly = (int(bb[-1][0]), int(bb[-1][1])) if bb else (23, 22)
    w = None
    for _ in range(3):
        shells = m.cuenta(r"\[compositor\] ventana de [Ss]hell en")
        abiertos = m.cuenta(r"\[barra\] lanzador abierto")
        buscas = m.cuenta(r'\[barra\] busca "shell": Shell')
        m.esperar_guardia()
        m.clic(lx, ly)
        if not m.esperar(r"\[barra\] lanzador abierto", 10, desde=abiertos):
            continue
        time.sleep(1.5)
        for c in "shell":
            m.teclear(c, pausa=0.3)
        if not m.esperar(r'\[barra\] busca "shell": Shell', 10, desde=buscas):
            m.tecla("esc")
            time.sleep(1)
            continue
        time.sleep(0.8)
        m.tecla("ret")
        w = m.esperar(r"\[compositor\] ventana de [Ss]hell en \((-?\d+), (-?\d+)\) de (\d+)x(\d+)", 30, desde=shells)
        if w:
            break
    sx, sy, san, sal = map(int, w) if w else (40, 120, 656, 496)
    time.sleep(2)
    m.escribir("Setting theme oscuro", (sx + san // 2, sy + 150), borrar="ctrl-x", ventana="shell")
    time.sleep(1.5)
    m.escribir("Setting DMS SYS:Prefs/Presets/DMS/shiva.json SAVE", (sx + san // 2, sy + 150), borrar="ctrl-x",
               ventana="shell")
    m.esperar(r"\[barra\] barras: \d+ configuradas", 15)
    m.apuntar("perfil de shiva")

    # Lo nativo a su sitio; lo de Linux según sale (y otra vez lo que no arrancó).
    hecho = set()
    if centro:
        cx, cy, can, cal = map(int, centro)
        m.llevar("centro", cx, cy, (can // 2, 40))
    if explorador:
        ex, ey, ean, eal = map(int, explorador)
        m.llevar("explorador", ex, ey, (ean // 2, 200))
    m.llevar("shell", sx, sy, (san // 2, 150))
    m.apuntar("nativos colocados")

    # Hasta Tachyon: lo de Linux según sale; cuando acaban las preguntas, algo que leer en el Shell; y, una vez, el
    # orden de atrás adelante.
    ordenado = leido = False
    shell = (SITIO["shell"][0] + san // 2, SITIO["shell"][1] + 150)
    while "): Tachyon" not in m.texto():
        lanzar_linux()
        colocar_linux(m, hecho)
        if not leido and "): Hola Dash" in m.texto() and not m.pendiente():
            m.escribir("Version", shell, borrar="ctrl-x", ventana="shell")
            time.sleep(1)
            m.escribir("Dir SYS:", shell, borrar="ctrl-x", ventana="shell")
            m.escribir("clear", terminal, ventana="terminal")
            # Una "n" de la guardia puede haber caído en la búsqueda del explorador: se vuelve a SYS:.
            if explorador and m.traer("explorador"):
                m.tecla("esc")
                time.sleep(0.5)
                lugar = re.findall(r"\[explorador\] ventana \d+, rejilla: [^\n]*lugar SYS: en \((\d+), (\d+)\)", m.texto())
                ox, oy = SITIO["explorador"]
                m.clic(ox + int(lugar[-1][0]) if lugar else ox + 116, oy + int(lugar[-1][1]) if lugar else oy + 179)
                time.sleep(1)
            leido = True
        if len(hecho) == 3 and (leido or m.t() > 200) and not ordenado:
            for n in ("gtk", "centro", "explorador", "shell", "firefox", "foot"):
                if "): Tachyon" in m.texto():
                    break
                m.traer(n)
            ordenado = True
            m.apuntar("todo en su sitio")
        time.sleep(0.3)
    m.apuntar(f"Linux colocado: {sorted(hecho)}")

    # 1. Tachyon (MUI): en cuanto sale, se encoge y se captura (su ventana dura unos 20 s).
    desde = m.texto().rfind("): Tachyon")
    w = ventana_amiga(m, "): Tachyon", desde - 10)
    if w and "Programas/Tachyon acab" in m.texto():
        m.apuntar("Tachyon ya se fue: tarde")
    elif w:
        encoger_amiga(m, w)
        time.sleep(4)
        m.captura("1-tachyon-firefox-foot-explorador-shell", salida)
    # Para la siguiente: GTK delante en lugar de Firefox, y foot y el monitor encima.
    for n in ("gtk", "foot", "centro"):
        m.traer(n)

    # 2. Forja (MUI).
    if m.esperar(r"ventana Amiga en pantalla \([^)]*\): Forja", 90) and "Programas/Forja acab" not in m.texto():
        desde = m.texto().rfind("): Forja")
        w = ventana_amiga(m, "): Forja", desde - 10)
        if w:
            encoger_amiga(m, w)
            time.sleep(4)
            m.captura("2-forja-gtk-foot-monitor-explorador", salida)
    for n in ("firefox", "explorador", "shell", "foot"):
        m.traer(n)

    # 3. GadTools (90 s), y el desplegable de procesos de la barra, que enseña las dos cajas junto a lo nativo.
    if m.esperar(r"ventana Amiga en pantalla \([^)]*\): GadTools en DashOS", 150):
        desde = m.texto().rfind("): GadTools en DashOS")
        w = ventana_amiga(m, "): GadTools en DashOS", desde - 10)
        if w:
            time.sleep(1)
            llevar_amiga(m, w)
            time.sleep(3)
            m.captura("3-gadtools-firefox-foot-explorador-shell", salida)
            pc = m.todo(r"\[barra\] CPU y memoria: [^\n]*; en \((-?\d+), (-?\d+)\)")
            if pc:
                abiertos = m.cuenta(r"\[barra\] procesos abiertos")
                m.clic(int(pc[-1][0]), int(pc[-1][1]))
                m.esperar(r"\[barra\] procesos abiertos", 10, desde=abiertos)
                m.ir(int(pc[-1][0]) - 700, 30, pasos=4, s=0.2)
                time.sleep(3)
                m.captura("4-gadtools-y-procesos-de-las-tres", salida, dock=False)
                m.tecla("esc")

    # 5. ReAction (la demo de la caja, tras GadTools), si sale.
    if m.esperar(r"ventana Amiga en pantalla \([^)]*\): ReAction Demo", 150):
        desde = m.texto().rfind("): ReAction Demo")
        w = ventana_amiga(m, "): ReAction Demo", desde - 10)
        if w:
            time.sleep(1)
            llevar_amiga(m, w)
            time.sleep(3)
            m.captura("5-reaction-firefox-foot-explorador-shell", salida)
    m.apuntar("fin")


def principal():
    import argparse
    p = argparse.ArgumentParser()
    p.add_argument("dir")
    p.add_argument("salida")
    p.add_argument("--efi", default=str(RAIZ / "uefi/target/aarch64-unknown-uefi/release/dashos-uefi.efi"))
    p.add_argument("--disco", default=str(RAIZ / "kernel/target/demo/disco-arch.img"))
    a = p.parse_args()
    Path(a.salida).mkdir(parents=True, exist_ok=True)
    g = Path(a.dir) / "grabacion"
    if g.exists():
        shutil.rmtree(g)
    # La grabación de la demo, casi sin cuadros (sirven para ver qué pasó si algo sale mal).
    env = dict(os.environ, DEMO_FPS=os.environ.get("DEMO_FPS", "0.2"))
    q = subprocess.Popen([sys.executable, str(RAIZ / "tools/demo.py"), "grabar", "--efi", a.efi, "--disco", a.disco,
                          "--pantalla", f"{ANCHO}x{ALTO}", "--dir", a.dir, "--guion", "no", "--tope", "1500"], env=env)
    try:
        hasta = time.time() + 60
        while not (g / "inicio.txt").exists() and time.time() < hasta:
            time.sleep(0.5)
        time.sleep(2)
        d, _, _, inicio = demo.a_mano(a.dir)
        correr(Mano(d, inicio), a.salida)
    finally:
        try:
            demo.Monitor(str(demo.sockets(g) / "mon.sock")).orden("quit")
        except OSError:
            pass
        q.wait(60)


if __name__ == "__main__":
    principal()
