#!/usr/bin/env python3
"""S32 en ARM (docs/bitacoras/pi5-instalador.md): recorre con el ratón de QEMU el asistente "Instalar DashOS"
(`make -C kernel arranque-virt-vivo-escritorio`, por `GUION` de `tools/prueba_uefi.sh`): "Empezar", "Siguiente" en el
disco, la tarjeta "Junto a Linux", un clic en medio del deslizador (cuánto para cada uno) y "Siguiente" hasta el
resumen.

    guion_instalar.py MONITOR SEGUNDOS SALIDA_SERIE

La ventana dice en el registro cada página con dónde está lo que se puede pulsar ("página disco: siguiente en (x, y)")
y el compositor dónde está la ventana ("ventana de instalar en (x, y)"). El ratón de QEMU es relativo: para cada clic,
primero a la esquina de arriba a la izquierda (muchos pasos negativos, que se quedan en el borde) y luego al sitio a
pasos de 10. Espera también al xHCI con el ratón ("HID de arranque: ... 1 ratón").

Con GUION_CAPTURAS=directorio, una captura de cada página (bienvenida.ppm, disco.ppm, donde.ppm, resumen.ppm).

Con GUION_INSTALAR=1 (`make -C kernel prueba-instalar-arm-ventana`, la imagen de uso de `virt`), además: primero entra
Ana en la pantalla de entrada (su nombre y "clave de Ana", con el teclado de QEMU); y tras el resumen marca "He hecho
una copia de seguridad", pulsa "Instalar ahora", escribe la contraseña de Ana en la ventana del sistema (`guardian`)
y espera al final (capturas instalando.ppm y listo.ppm).

S56, paso 1a: con GUION_INSTALAR=1, antes de entrar, la primera pantalla del pendrive (`guardian`): elige "español" y el
teclado "es" y escribe en la línea de prueba (capturas idioma.ppm y teclado.ppm). Y en el asistente, tras "dónde": la
zona (busca "Madrid" y la elige; zona.ppm) y la cuenta (Rosa Muñoz, "rosa", el nombre del equipo que propone y la
contraseña dos veces; cuenta.ppm vacía, nombre.ppm escrita).

Con GUION_ENTRAR="cuenta:contraseña" (el disco ya instalado), solo entra con esa cuenta en la pantalla de entrada y
saca escritorio.ppm cuando el centro dice su idioma.
"""
import os
import re
import socket
import sys
import time

monitor, segundos, serie = sys.argv[1], float(sys.argv[2]), sys.argv[3]
capturas = os.environ.get("GUION_CAPTURAS")
inicio = time.time()

# (nombre de la captura, lo que hay que esperar con el sitio del clic, lo que dice que el clic llegó)
PASOS = [
    ("bienvenida", r"\[instalar\] página bienvenida: .*?empezar en \((\d+), (\d+)\)", r"\[instalar\] página disco:"),
    ("disco", r"\[instalar\] página disco: .*?siguiente en \((\d+), (\d+)\)", r"\[instalar\] página dónde:"),
    (None, r"\[instalar\] se ofrece encoger la partición \d+ \(\w+\) en \((\d+), (\d+)\)", r"\[instalar\] plan de "),
    # Un clic en medio del deslizador: la frontera ahí, y el plan con ese tamaño para DashOS.
    (None, r"\[instalar\] página dónde: .*?deslizador en \((\d+), (\d+)\)", r"\[instalar\] .* para DashOS en "),
    ("donde", r"\[instalar\] página dónde: .*?siguiente en \((\d+), (\d+)\)", r"\[instalar\] página zona:"),
]


def mandar(*ordenes, pausa=0.03):
    s = socket.socket(socket.AF_UNIX)
    s.connect(monitor)
    for o in ordenes:
        s.sendall((o + "\n").encode())
        time.sleep(pausa)
    time.sleep(0.2)
    s.close()


def leer():
    try:
        return open(serie, errors="replace").read()
    except OSError:
        return ""


def esperar(patron, desde=0):
    """La última vez que sale `patron` (una página se vuelve a decir con los sitios nuevos si la ventana cambia)."""
    while time.time() - inicio < segundos:
        m = list(re.finditer(patron, leer()[desde:]))
        if m:
            return m[-1]
        time.sleep(0.5)
    sys.exit(f"no sale: {patron}")


# Lo que no es una letra ni un espacio: su tecla de QEMU (con el teclado español, la ñ está donde el ; del de EE. UU.).
TECLAS = {"\t": "tab", "ñ": "semicolon", "-": "slash"}


def teclear(texto, intro=True):
    """Letras, espacios, mayúsculas (el teclado español coincide con el de EE. UU. en esas), tabuladores y ñ, e Intro."""
    teclas = ["sendkey spc" if c == " " else "sendkey " + TECLAS[c] if c in TECLAS else ("sendkey shift-" + c.lower() if c.isupper() else "sendkey " + c) for c in texto]
    mandar(*teclas, *(["sendkey ret"] if intro else []), pausa=0.12)


def origen():
    """Dónde está la ventana: donde la puso el compositor al abrirla ("ventana de instalar en (x, y) de WxH") y, si
    después cambió de tamaño al maximizarse ("[instalar] ventana de W' x H'", al salir la barra de arriba), corrida
    lo que encogió: maximizada, queda en el origen de lo que no tapan las barras (aquí, una arriba)."""
    t = leer()
    v = re.search(r"ventana de instalar en \((\d+), (\d+)\) de (\d+)x(\d+)", t)
    if not v:
        return (0, 0)
    x, y, w, h = (int(g) for g in v.groups())
    cambios = re.findall(r"\[instalar\] ventana de (\d+) x (\d+)", t)
    if cambios:
        w2, h2 = (int(g) for g in cambios[-1])
        return (x + w - w2, y + h - h2)
    return (x, y)


def captura(nombre):
    if capturas and nombre:
        os.makedirs(capturas, exist_ok=True)
        mandar("screendump " + os.path.join(capturas, nombre + ".ppm"))


def clic(destino):
    mandar(*(["mouse_move -50 -50"] * 30))
    x = y = 0
    pasos = []
    while (x, y) != destino:
        dx, dy = max(-10, min(10, destino[0] - x)), max(-10, min(10, destino[1] - y))
        pasos.append(f"mouse_move {dx} {dy}")
        x, y = x + dx, y + dy
    mandar(*pasos)
    time.sleep(0.5)
    mandar("mouse_button 1")
    time.sleep(0.2)
    mandar("mouse_button 0")


def pulsar(patron, cual, llega, desde=0, ventana=(0, 0)):
    """Un clic en `cual` ("idioma 2", "seguir"...) de la última línea que casa con `patron`; hasta tres veces, hasta que
    sale `llega`. Las coordenadas de la línea, dentro de `ventana`."""
    for vez in range(3):
        m = esperar(patron, desde)
        sitio = re.search(re.escape(cual) + r" en \((\d+), (\d+)\)", m[0])
        if not sitio:
            sys.exit(f"no hay {cual} en: {m[0]}")
        antes = len(leer())
        clic((ventana[0] + int(sitio[1]), ventana[1] + int(sitio[2])))
        print(f"clic en {cual}", file=sys.stderr)
        limite = time.time() + 10
        while time.time() < limite:
            if re.search(llega, leer()[antes:]):
                return
            time.sleep(0.5)
    sys.exit(f"el clic en {cual} no llega: {llega}")


entrar = os.environ.get("GUION_ENTRAR")
if entrar:
    cuenta, clave = entrar.split(":", 1)
    esperar(r"\[xhci\d?\] .*HID de arranque: \d+ teclado y [1-9]\d* ratón")
    esperar(r"\[guardian\] pantalla de entrada pintada")
    time.sleep(1)
    teclear(cuenta)
    time.sleep(0.5)
    teclear(clave)
    esperar(r"\[guardian\] entra " + re.escape(cuenta))
    esperar(r"\[centro\] idioma al empezar:")
    time.sleep(8)
    captura("escritorio")
    sys.exit(0)

instalar = os.environ.get("GUION_INSTALAR") == "1"
if instalar:
    # S56, paso 1a: la primera pantalla del pendrive, antes de la de entrada.
    esperar(r"\[xhci\d?\] .*HID de arranque: \d+ teclado y [1-9]\d* ratón")
    idiomas = esperar(r"\[guardian\] primera pantalla: idioma \S+ y teclado \S+; idiomas: (.*)")[1].split(", ")
    PANTALLA = r"\[guardian\] primera pantalla pintada: .*"
    esperar(PANTALLA)
    time.sleep(1.5)
    captura("idioma")
    desde = len(leer())
    pulsar(PANTALLA, f"idioma {idiomas.index('español')}", r"\[guardian\] primera pantalla: idioma .* \(idioma español,")
    pulsar(PANTALLA, "teclado 0", r"\[guardian\] primera pantalla: teclado 0 \(idioma español, teclado es\)", desde)
    pulsar(PANTALLA, "campo 0", r"\[guardian\] primera pantalla: campo 0", desde)
    teclear("Año pequeño", intro=False)
    time.sleep(1.5)
    captura("teclado")
    pulsar(PANTALLA, "seguir", r"\[guardian\] primera pantalla: elegidos idioma español y teclado es", desde)
    esperar(r"\[guardian\] pantalla de entrada pintada")
    time.sleep(1)
    teclear("Ana")
    time.sleep(0.5)
    teclear("clave de Ana")
    esperar(r"\[guardian\] entra Ana")
v = esperar(r"ventana de instalar en \((\d+), (\d+)\)")
ventana = (int(v[1]), int(v[2]))
esperar(r"\[xhci\d?\] .*HID de arranque: \d+ teclado y [1-9]\d* ratón")
for nombre, patron, llega in PASOS:
    m = esperar(patron)
    time.sleep(1.5)
    captura(nombre)
    ventana = origen()
    destino = (ventana[0] + int(m[1]), ventana[1] + int(m[2]))
    # Hasta tres clics, por si el primero llega antes de que la ventana atienda al ratón.
    for vez in range(3):
        antes = len(leer())
        clic(destino)
        print(f"clic en {destino} ({nombre or 'siguiente'})", file=sys.stderr)
        limite = time.time() + 15
        hecho = False
        while time.time() < limite:
            if re.search(llega, leer()[antes:]):
                hecho = True
                break
            time.sleep(0.5)
        if hecho:
            break

if instalar:
    # S56, paso 1a: la zona (la propuesta para el español, buscada y elegida) y la cuenta.
    ZONA = r"\[instalar\] página zona: .*"
    esperar(ZONA)
    time.sleep(1.5)
    ventana = origen()
    teclear("Madrid", intro=False)
    esperar(r"\[instalar\] página zona: .*")
    time.sleep(1)
    desde = len(leer())
    pulsar(ZONA, "zona 0", r"\[instalar\] zona: Europe/Madrid", ventana=ventana)
    time.sleep(1)
    captura("zona")
    pulsar(ZONA, "siguiente", r"\[instalar\] página cuenta:", desde, ventana)
    esperar(r"\[instalar\] página cuenta: .*")
    time.sleep(1.5)
    captura("cuenta")
    teclear("Rosa Muñoz\t\t\tclave de Rosa\tclave de Rosa", intro=False)
    time.sleep(1.5)
    captura("nombre")
    antes = len(leer())
    teclear("", intro=True)
    esperar(r"\[instalar\] cuenta rosa \(Rosa Muñoz\), equipo dashos-", antes)

esperar(r"\[instalar\] página resumen:")
time.sleep(1.5)
captura("resumen")

if instalar:
    # La copia de seguridad, marcada: "Instalar ahora" se enciende y la página se dice otra vez.
    antes = len(leer())
    m = esperar(r"\[instalar\] página resumen: .*?copia en \((\d+), (\d+)\)")
    ventana = origen()
    clic((ventana[0] + int(m[1]), ventana[1] + int(m[2])))
    m = esperar(r"\[instalar\] página resumen: .*?instalar en \((\d+), (\d+)\)", antes)
    time.sleep(1)
    clic((ventana[0] + int(m[1]), ventana[1] + int(m[2])))
    print("clic en instalar ahora", file=sys.stderr)
    esperar(r"\[guardian\] tanda en pantalla: instalar")
    time.sleep(2)
    teclear("clave de Ana")
    # En cuanto confirma el administrador empieza (lo primero, encoger Linux en el dominio: unos segundos).
    esperar(r"\[instalador\] un administrador confirmó el plan")
    time.sleep(1.5)
    captura("instalando")
    esperar(r"\[instalar\] (DashOS está instalado|No se ha instalado)")
    time.sleep(2)
    captura("listo")
