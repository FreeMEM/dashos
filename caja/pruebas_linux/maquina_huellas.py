#!/usr/bin/env python3
"""M2 (docs/CHIPS_LOOP.md): las huellas de las capturas de FS-UAE de maquina_oraculo.sh.

    python3 -I maquina_huellas.py DIR

De cada captura "full" de DIR (752 x 572, las líneas 26 a 311 dobladas y las posiciones horizontales $5C a $1D3, en
píxeles de alta: lo mismo que la imagen de Denise de caja/chips) toma las filas pares, comprueba que cada impar es
igual a la de encima, y saca la huella de la imagen de 752 x 286: FNV-1a de 64 bits de los bytes R, G, B de cada
píxel, fila a fila. Es la que escribe caja-amiga --maquina con --captura ("cuadro N guardado, huella ..."). Escribe
una línea por captura, en orden, y al final las huellas distintas con cuántas capturas tiene cada una.

M3: con entrelazado (la pantalla de AROS), las filas impares son el otro campo y no son iguales a las pares. Entonces
la línea dice también la huella de las impares ("impares ..."), que se compara con la del cuadro siguiente de
caja-amiga (que da un campo por cuadro).
"""
import sys
from collections import Counter
from pathlib import Path

from PIL import Image

ANCHO, ALTO = 752, 286
cuenta = Counter()
for f in sorted(Path(sys.argv[1]).glob("fs-uae-full-*.png")):
    datos = Image.open(f).convert("RGB").tobytes()
    assert len(datos) == ANCHO * 2 * ALTO * 3, f"{f.name}: no es de {ANCHO} x {2 * ALTO}"
    fila = ANCHO * 3
    h = hi = 0xCBF29CE484222325
    dobladas = True
    for y in range(ALTO):
        par = datos[2 * y * fila:(2 * y + 1) * fila]
        impar = datos[(2 * y + 1) * fila:(2 * y + 2) * fila]
        dobladas &= par == impar
        for b in par:
            h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
        for b in impar:
            hi = ((hi ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    cuenta[h] += 1
    print(f"{f.name} {h:016x}{'' if dobladas else f' (líneas sin doblar; impares {hi:016x})'}")
for h, n in cuenta.most_common():
    print(f"huella {h:016x}: {n} capturas")
