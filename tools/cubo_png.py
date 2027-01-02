#!/usr/bin/env python3
"""G6 de docs/GPU_NATIVA_LOOP.md: saca del registro del serie la imagen que pinta la prueba de Vulkan en la GPU (las líneas
"cubo:" de posix/mesa/pruebas/vulkan.c) y la guarda en PNG. Vale también para las fotos de la pantalla que saca el banco
con el escritorio (las líneas "foto:", kernel/src/banco.rs).

    tools/cubo_png.py REGISTRO SALIDA.png [--ampliar N]
"""
import argparse
import re
import sys

from PIL import Image


def leer(texto):
    """(ancho, alto, píxeles en RGB) de la última imagen entera del registro."""
    ancho = alto = 0
    filas, buena = [], None
    for linea in re.findall(r"(?:cubo|foto): ?([^\r\n]*)", texto):
        if linea == "fin":
            if len(filas) == alto and all(len(f) == ancho * 3 for f in filas):
                buena = (ancho, alto, b"".join(filas))
            filas = []
        elif m := re.fullmatch(r"(\d+) (\d+)", linea):
            ancho, alto, filas = int(m[1]), int(m[2]), []
        else:
            tramos = re.findall(r"\b([0-9a-f]{6}|[0-9a-f]{3})\*(\d+)", linea)   # RRGGBB, o RGB con un dígito por color
            filas.append(b"".join(bytes.fromhex(c if len(c) == 6 else c[0] * 2 + c[1] * 2 + c[2] * 2) * int(n) for c, n in tramos))
    return buena


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("registro")
    a.add_argument("salida")
    a.add_argument("--ampliar", type=int, default=1)
    o = a.parse_args()
    with open(o.registro, encoding="utf-8", errors="replace") as f:
        r = leer(f.read())
    if r is None:
        sys.exit("no hay ninguna imagen entera en " + o.registro)
    im = Image.frombytes("RGB", r[:2], r[2])
    im.resize((im.width * o.ampliar, im.height * o.ampliar), Image.NEAREST).save(o.salida)
    print("%s: %d x %d" % (o.salida, im.width, im.height))


if __name__ == "__main__":
    main()
