#!/usr/bin/env python3
"""M6b (docs/CHIPS_LOOP.md): mide la grabación del módulo de prueba (modulo.py) tocado por un programa.

    medir_modulo.py <grabación> [vueltas]

La grabación, cruda (s16le, estéreo, 48 kHz). En trozos de 20 ms (los dos lados sumados) mira
cuáles suenan y, de los que suenan, qué tono de modulo.py domina (el filtro de Goertzel en cada uno). Dice cuántas veces
salen los cinco tonos en su orden, sin otro en medio (las vueltas de la canción), cuántos trozos callan entre el primero
y el último que suenan (los huecos), lo que dura una vuelta (de un comienzo del segundo tono al siguiente; con el
tempo de la canción, 2,88 s) y si va "bien": al menos `vueltas` (1 si no se dice), ningún hueco y la vuelta a menos de
un 2 % de lo que tiene que durar.
"""
import array
import math
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from modulo import TONOS, VUELTA  # noqa: E402

TASA, TROZO = 48000, 960

d = open(sys.argv[1], "rb").read()
a = array.array("h")
a.frombytes(d[: len(d) // 4 * 4])
if sys.byteorder != "little":
    a.byteswap()
mono = [x + y for x, y in zip(a[0::2], a[1::2])]
vueltas_min = int(sys.argv[2]) if len(sys.argv) > 2 else 1

coef = [2 * math.cos(2 * math.pi * f / TASA) for f in TONOS]


def goertzel(xs, c):
    s1 = s2 = 0.0
    for x in xs:
        s1, s2 = x + c * s1 - s2, s1
    return s1 * s1 + s2 * s2 - c * s1 * s2


trozos = []          # (energía, tono o None)
for i in range(0, len(mono) - TROZO + 1, TROZO):
    xs = mono[i:i + TROZO]
    e = sum(x * x for x in xs) / TROZO
    if e < 200 * 200:
        trozos.append((e, None))
        continue
    p = [goertzel(xs, c) for c in coef]
    k = max(range(len(p)), key=lambda j: p[j])
    # Que domine: la potencia del tono (2|X|²/N²) es al menos un tercio de la del trozo; si no, es otro (la subida).
    trozos.append((e, k if 2 * p[k] / (TROZO * TROZO) > e / 3 else -1))

suenan = [i for i, (_, t) in enumerate(trozos) if t is not None]
if not suenan:
    print("modulo: no suena (%d trozos de 20 ms)" % len(trozos))
    sys.exit(1)
huecos = sum(1 for i in range(suenan[0], suenan[-1] + 1) if trozos[i][1] is None)
# La secuencia de tonos, juntando los trozos seguidos con el mismo y quitando los de menos de 3 (las transiciones).
# De cada uno, también el trozo en que empieza.
seq, inicios, n, ant = [], [], 0, None
for i, (_, t) in enumerate(trozos[suenan[0]:suenan[-1] + 1] + [(0, None)]):
    if t == ant:
        n += 1
        continue
    if ant is not None and ant >= 0 and n >= 3 and (not seq or seq[-1] != ant):
        seq.append(ant)
        inicios.append(i - n)
    ant, n = t, 1
orden = list(range(len(TONOS)))
# Cada vuelta se cuenta desde que empieza el segundo tono: el primero se junta con la subida del final de la anterior.
comienzos = [inicios[i + 1] for i in range(len(seq) - len(orden) + 1) if seq[i:i + len(orden)] == orden]
vueltas = len(comienzos)
# Lo que dura una vuelta: entre el primer comienzo y el último, entre las que hay (un trozo de 20 ms de error en cada
# punta: con dos vueltas o más, menos del 2 % de 2,88 s).
vuelta = (comienzos[-1] - comienzos[0]) * TROZO / TASA / (vueltas - 1) if vueltas > 1 else 0
bien = vueltas >= vueltas_min and huecos == 0 and (vueltas < 2 or abs(vuelta - VUELTA) < 0.02 * VUELTA)
print("modulo: %.2f s sonando, %d vueltas de los %d tonos en orden (de %.3f s; %.3f s en la canción), %d huecos de 20 ms: %s (secuencia %s)" % (
    (suenan[-1] - suenan[0] + 1) * TROZO / TASA, vueltas, len(TONOS), vuelta, VUELTA, huecos, "bien" if bien else "mal",
    "".join(str(t) for t in seq[:40])))
sys.exit(0 if bien else 1)
