#!/usr/bin/env python3
"""M6b (docs/CHIPS_LOOP.md): un módulo de ProTracker de prueba, hecho aquí, sin nada de nadie (puede ir en git).

    modulo.py <fichero.mod>          escribe el módulo
    modulo.py --tonos                escribe, uno por línea, los tonos en el orden en que suenan (Hz)

El formato es el de ProTracker ("M.K.", 4 canales, 31 muestras): título de 20 bytes; 31 muestras de 30 bytes (nombre
de 22, largo en palabras, ajuste fino, volumen, comienzo y largo de la repetición en palabras, todo big-endian); el largo
de la canción, el byte 127, el orden de 128 patrones y "M.K."; los patrones (64 filas de 4 canales de 4 bytes: la muestra
partida en dos nibbles, el periodo de 12 bits, el efecto y su parámetro) y las muestras (bytes con signo).

Dos muestras sintéticas que se repiten enteras: un seno y una cuadrada, de 32 bytes por ciclo. Así una nota de periodo P
suena a 3546895 / (P * 32) Hz (el reloj de Paula en PAL). Cada canal toca una nota sola durante 4 filas (a velocidad 6 y
125 BPM, 120 ms por fila) y la corta con C00 en la fila en que entra el siguiente, para que no haya silencio entre una
y otra; el orden de los canales es 1, 2, 3, 4, y después dos efectos sencillos: una bajada de volumen (A01) y una subida
del tono (102). La canción vuelve a empezar al acabar (D00 en su último patrón), así suena sin parar.
"""
import math
import struct
import sys

PAULA = 3546895
CICLO = 32
# (fila, canal, muestra, periodo, efecto, parámetro); periodo 0 = sin nota.
C2, E2, G2, A2, C3 = 428, 339, 285, 254, 214
SENO, CUADRADA = 1, 2
FILAS = [
    (0, 0, SENO, C2, 0xF, 6),         # velocidad 6
    (0, 1, 0, 0, 0xC, 0),             # al volver a empezar, calla la subida del final
    (4, 1, CUADRADA, E2, 0, 0), (4, 0, 0, 0, 0xC, 0),
    (8, 2, SENO, G2, 0, 0), (8, 1, 0, 0, 0xC, 0),
    (12, 3, CUADRADA, C3, 0, 0), (12, 2, 0, 0, 0xC, 0),
    (16, 0, SENO, A2, 0, 0), (16, 3, 0, 0, 0xC, 0),
    (17, 0, 0, 0, 0xA, 0x01), (18, 0, 0, 0, 0xA, 0x01), (19, 0, 0, 0, 0xA, 0x01),
    (20, 1, CUADRADA, C2, 0x1, 0x02), (20, 0, 0, 0, 0xC, 0),
    (21, 1, 0, 0, 0x1, 0x02), (22, 1, 0, 0, 0x1, 0x02),
    (23, 1, 0, 0, 0xD, 0),            # fin del patrón: vuelve a empezar
]
# Los tonos que suenan, en orden (los de las notas sin efecto que cambie el tono; la subida no cuenta).
TONOS = [PAULA / (p * CICLO) for p in (C2, E2, G2, C3, A2)]
# Lo que dura una vuelta de la canción: 24 filas de 6 pasos de 20 ms (125 BPM).
VUELTA = 24 * 6 * 0.02


def muestra(forma):
    n = CICLO * 8
    if forma == SENO:
        return bytes(int(round(100 * math.sin(2 * math.pi * i / CICLO))) & 0xFF for i in range(n))
    return bytes((100 if (i % CICLO) < CICLO // 2 else -100) & 0xFF for i in range(n))


def modulo():
    datos = {SENO: muestra(SENO), CUADRADA: muestra(CUADRADA)}
    nombres = {SENO: b"seno", CUADRADA: b"cuadrada"}
    m = b"dashos m6b".ljust(20, b"\0")
    for s in range(1, 32):
        if s in datos:
            w = len(datos[s]) // 2
            m += nombres[s].ljust(22, b"\0") + struct.pack(">HBBHH", w, 0, 64, 0, w)
        else:
            m += b"\0" * 22 + struct.pack(">HBBHH", 0, 0, 0, 0, 1)
    m += bytes([1, 127]) + bytes(128) + b"M.K."
    patron = bytearray(64 * 4 * 4)
    for fila, canal, s, p, ef, par in FILAS:
        i = (fila * 4 + canal) * 4
        patron[i:i + 4] = bytes([(s & 0xF0) | (p >> 8), p & 0xFF, ((s & 0x0F) << 4) | ef, par])
    m += bytes(patron)
    for s in sorted(datos):
        m += datos[s]
    return m


if __name__ == "__main__":
    if sys.argv[1:] == ["--tonos"]:
        print("\n".join("%.1f" % t for t in TONOS))
    elif len(sys.argv) == 2:
        open(sys.argv[1], "wb").write(modulo())
    else:
        sys.exit(__doc__)
