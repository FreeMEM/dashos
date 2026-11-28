#!/usr/bin/env python3
"""S32 en ARM (docs/bitacoras/pi5-instalador.md): pulsa "Encoger Linux" en la ventana "Instalar DashOS" con el ratón de
QEMU (`make -C kernel arranque-virt-vivo-escritorio`, por `GUION` de `tools/prueba_uefi.sh`).

    guion_instalar.py MONITOR SEGUNDOS SALIDA_SERIE

Espera a que el compositor diga dónde está la ventana ("ventana de instalar en (x, y)"), la ventana dónde está el botón
("se ofrece encoger la partición N (...) en (x, y)") y el xHCI que ya tiene el ratón ("HID de arranque: ... 1 ratón").
El ratón de QEMU es relativo: primero a la esquina de arriba a la izquierda (muchos pasos negativos, que se quedan en
el borde) y luego al botón a pasos de 10. Clic (hasta tres, por si el primero llega antes de que la ventana atienda al
ratón): la ventana escribe "[instalar] plan de ... en pantalla" (o "No se puede", si el plan se niega).
"""
import re
import socket
import sys
import time

monitor, segundos, serie = sys.argv[1], float(sys.argv[2]), sys.argv[3]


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


inicio = time.time()
ventana = boton = raton = None
while time.time() - inicio < segundos and (ventana is None or boton is None or raton is None):
    texto = leer()
    v = re.search(r"ventana de instalar en \((\d+), (\d+)\)", texto)
    b = re.search(r"\[instalar\] se ofrece encoger la partición \d+ \(\w+\) en \((\d+), (\d+)\)", texto)
    raton = re.search(r"\[xhci\d?\] .*HID de arranque: \d+ teclado y [1-9]\d* ratón", texto)
    ventana = (int(v[1]), int(v[2])) if v else None
    boton = (int(b[1]), int(b[2])) if b else None
    time.sleep(0.5)
if ventana is None or boton is None or raton is None:
    sys.exit("no salen la ventana, el botón o el ratón")
time.sleep(2)
destino = (ventana[0] + boton[0], ventana[1] + boton[1])
mandar(*(["mouse_move -50 -50"] * 30))
x = y = 0
pasos = []
while (x, y) != destino:
    dx, dy = max(-10, min(10, destino[0] - x)), max(-10, min(10, destino[1] - y))
    pasos.append(f"mouse_move {dx} {dy}")
    x, y = x + dx, y + dy
mandar(*pasos)
time.sleep(1)
for vez in range(3):
    mandar("mouse_button 1")
    time.sleep(0.3)
    mandar("mouse_button 0")
    print(f"clic en {destino}", file=sys.stderr)
    limite = time.time() + 20
    while time.time() < limite:
        texto = leer()
        if "[instalar] plan de " in texto:
            sys.exit(0)
        time.sleep(0.5)
