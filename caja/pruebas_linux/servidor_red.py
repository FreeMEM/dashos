#!/usr/bin/env python3
"""El otro lado de pruebas68k/red2.exe (la red de la caja Amiga en Linux): eco TCP y UDP en 127.0.0.1:P (devuelve lo
que llega en mayúsculas) y un cliente que entra por 127.0.0.1:P+1 cuando red2 escucha, dice "hola" y lee la respuesta.
Uso: servidor_red.py P. Acaba solo a los 30 segundos."""

import socket
import sys
import threading
import time

P = int(sys.argv[1])


def eco_tcp(s):
    while True:
        c, _ = s.accept()
        with c:
            while d := c.recv(256):
                c.sendall(d.upper())


def eco_udp(u):
    while True:
        d, de = u.recvfrom(2048)
        u.sendto(d.upper(), de)


def cliente():
    fin = time.time() + 25
    while time.time() < fin:
        try:
            c = socket.create_connection(("127.0.0.1", P + 1), timeout=10)
        except OSError:
            time.sleep(0.05)
            continue
        with c:
            c.sendall(b"hola\n")
            r = b""
            while not r.endswith(b"\n"):
                d = c.recv(64)
                if not d:
                    break
                r += d
            print("servidor_red: el cliente lee", r, file=sys.stderr)
        return


t = socket.socket()
t.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
t.bind(("127.0.0.1", P))
t.listen(4)
u = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
u.bind(("127.0.0.1", P))
for f, a in ((eco_tcp, t), (eco_udp, u), (cliente, None)):
    threading.Thread(target=f, args=(a,) if a else (), daemon=True).start()
print("listo", flush=True)
time.sleep(30)
