#!/usr/bin/env python3
"""Una red de pruebas sin Internet, con nombres y una web de mentira (linux-apps-grandes).

Uso: unshare -rn python3 -I tools/red_aislada.py REGISTRO -- orden [argumentos...]

Se corre dentro de un espacio de red nuevo (`unshare -rn`: sin root, solo con la interfaz de bucle). Ahí no hay
camino a ninguna parte: QEMU puede usar su red de usuario sin `restrict=on` (con puerta de enlace y DNS, como en una
casa) y nada de lo que intente la máquina, ni DashOS ni la caja Linux ni sus programas, sale del PC. Dentro:

- Un servidor de nombres en el que tenga /etc/resolv.conf (al que QEMU pasa las preguntas del DNS de su red,
  10.0.2.3): `web.prueba` → 192.0.2.1; lo demás, "no existe". Apunta cada pregunta en REGISTRO.dns (para ver qué
  intentan los programas: Chrome, VS Code, Claude...).
- Una web en 192.0.2.1:80 (una dirección de documentación, que para el cortafuegos de la caja es "de fuera", como
  una web de verdad): `/` (una página), `/grande.bin` (64 MB para medir la velocidad) y el resto 404. Apunta cada
  petición en REGISTRO.web.

Después ejecuta la orden y sale con su código.
"""
import os
import socket
import struct
import subprocess
import sys
import threading
import time

registro = sys.argv[1]
orden = sys.argv[sys.argv.index("--") + 1:]
WEB = "192.0.2.1"
NOMBRES = {"web.prueba": WEB}
GRANDE = 64 << 20
PAGINA = ("<!doctype html><meta charset=utf-8><title>Web de la red de prueba</title>"
          "<body style='font-family:sans-serif;margin:32px'><h1>Hola desde la red de prueba</h1>"
          "<p>Esta página viene de un servidor del PC, por la red de la caja Linux de DashOS, sin Internet.</p>"
          "<p><a href='/grande.bin'>Un fichero de 64 MB</a></p></body>\n").encode()


def apuntar(fichero, texto):
    with open(f"{registro}.{fichero}", "a") as f:
        f.write(f"{time.strftime('%H:%M:%S')} {texto}\n")


def dns(direccion):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind((direccion, 53))
    while True:
        datos, quien = s.recvfrom(4096)
        if len(datos) < 12:
            continue
        ident, _, qd = struct.unpack(">HHH", datos[:6])
        i, partes = 12, []
        while i < len(datos) and datos[i]:
            n = datos[i]
            partes.append(datos[i + 1:i + 1 + n].decode("ascii", "replace"))
            i += 1 + n
        if i + 5 > len(datos):
            continue
        tipo = struct.unpack(">H", datos[i + 1:i + 3])[0]
        pregunta = datos[12:i + 5]
        nombre = ".".join(partes).lower()
        ip = NOMBRES.get(nombre)
        apuntar("dns", f"{nombre} tipo {tipo}: {ip if ip and tipo == 1 else 'nada'}")
        if ip and tipo == 1:
            resp = struct.pack(">HHHHHH", ident, 0x8180, 1, 1, 0, 0) + pregunta
            resp += b"\xc0\x0c" + struct.pack(">HHIH", 1, 1, 60, 4) + socket.inet_aton(ip)
        elif ip:
            resp = struct.pack(">HHHHHH", ident, 0x8180, 1, 0, 0, 0) + pregunta
        else:
            resp = struct.pack(">HHHHHH", ident, 0x8183, 1, 0, 0, 0) + pregunta
        s.sendto(resp, quien)


def atender(c):
    try:
        c.settimeout(30)
        pet = b""
        while b"\r\n\r\n" not in pet and len(pet) < 16384:
            b = c.recv(4096)
            if not b:
                return
            pet += b
        linea = pet.split(b"\r\n", 1)[0].decode("latin-1")
        partes = linea.split()
        ruta = partes[1] if len(partes) > 1 else "/"
        t0 = time.time()
        if ruta in ("/", "/index.html"):
            c.sendall(b"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: %d\r\nConnection: close\r\n\r\n" % len(PAGINA) + PAGINA)
            apuntar("web", f"{linea}: 200, {len(PAGINA)} bytes")
        elif ruta == "/grande.bin":
            c.sendall(b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: %d\r\nConnection: close\r\n\r\n" % GRANDE)
            trozo = bytes((i * 7) & 0xff for i in range(1 << 16))
            for _ in range(GRANDE // len(trozo)):
                c.sendall(trozo)
            apuntar("web", f"{linea}: 200, {GRANDE} bytes en {time.time() - t0:.1f} s")
        else:
            c.sendall(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            apuntar("web", f"{linea}: 404")
    except OSError as e:
        apuntar("web", f"conexión cortada: {e}")
    finally:
        c.close()


def web():
    s = socket.socket()
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind((WEB, 80))
    s.listen(16)
    while True:
        c, _ = s.accept()
        threading.Thread(target=atender, args=(c,), daemon=True).start()


def principal():
    subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
    subprocess.run(["ip", "addr", "add", f"{WEB}/32", "dev", "lo"], check=True)
    servidores = {"127.0.0.53"}
    try:
        for l in open("/etc/resolv.conf"):
            p = l.split()
            if len(p) >= 2 and p[0] == "nameserver" and ":" not in p[1]:
                servidores.add(p[1])
    except OSError:
        pass
    for d in servidores:
        if not d.startswith("127."):
            subprocess.run(["ip", "addr", "add", f"{d}/32", "dev", "lo"], check=False)
        threading.Thread(target=dns, args=(d,), daemon=True).start()
    threading.Thread(target=web, daemon=True).start()
    time.sleep(0.3)
    apuntar("web", f"red aislada: web en {WEB}:80, nombres en {', '.join(sorted(servidores))}")
    sys.exit(subprocess.run(orden).returncode)


principal()
