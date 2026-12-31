#!/usr/bin/env python3
"""DashOS: mantiene despierto el QEMU de una prueba.

    qemu-system-x86_64 -monitor unix:RUTA,server,nowait ... &
    tools/despertar_qemu.py RUTA &

En QEMU 11.2.0 el hilo que reparte las contestaciones de los discos se queda dormido a veces con trabajo pendiente, y no
despierta hasta que le llega otra cosa. DashOS ve entonces que el NVMe y los SATA dejan de contestar a la vez, o el firmware se
queda parado antes de cargarlo. Aquí se le pregunta algo a su monitor diez veces por segundo; la respuesta se tira. Medido con
los discos frenados (docs/bitacoras/disco-tardio.md): sin esto, en 120 arranques, 38 paradas del firmware y 6 discos mudos; con
esto, en otros 120, nada.

Acaba solo cuando QEMU cierra, o si en 10 s no ha abierto su monitor. Un monitor atiende a uno solo: este tiene que ser suyo.
"""
import socket
import sys
import time


def abrir(ruta):
    fin = time.monotonic() + 10
    while time.monotonic() < fin:
        s = socket.socket(socket.AF_UNIX)
        try:
            s.connect(ruta)
            return s
        except OSError:
            s.close()
            time.sleep(0.05)
    return None


def main():
    s = abrir(sys.argv[1])
    if s is None:
        print(f"despertar_qemu: no se abre {sys.argv[1]}", file=sys.stderr)
        return 1
    try:
        while True:
            s.sendall(b"info status\n")
            if not s.recv(65536):
                return 0
            time.sleep(0.1)
    except OSError:
        return 0


if __name__ == "__main__":
    sys.exit(main())
