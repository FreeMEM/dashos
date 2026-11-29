#!/usr/bin/env python3
"""M5 (docs/CHIPS_LOOP.md): mira la ventana de la máquina entera en la captura de QEMU (`make arranque-virt-amiga`).

Uso: captura_maquina.py CAPTURA.ppm SALIDA.txt [CAPTURA.png]

De la salida serie toma dónde puso el compositor la ventana ("[compositor] ventana de caja-maquina en (X, Y)"), dónde
va la imagen en su búfer ("en x = M": 752 x 572 desde (M, 0)) y las huellas que dice la caja de lo que dejó en pantalla
("los campos A (largo, filas pares) y B (corto, filas impares)", o "el cuadro A con las líneas dobladas"). Recorta la
imagen de la captura, separa las filas pares y las impares (los dos campos tejidos) y les saca la huella de
`caja/pegamento/src/maquina.rs` (FNV-1a de 64 bits de los bytes R, G, B, fila a fila). Tienen que ser las mismas: lo
que se ve en la pantalla de DashOS es lo que pintó Denise. Que esos campos sean los de FS-UAE lo dice la caja ("la
pantalla de FS-UAE, tejida: bien", en las líneas esperadas). Con CAPTURA.png, guarda también la captura como PNG.
"""
import re
import sys

ANCHO, ALTO = 752, 572


def leer_ppm(ruta):
    datos = open(ruta, "rb").read()
    partes = []
    i = 0
    while len(partes) < 4:
        while datos[i : i + 1].isspace():
            i += 1
        if datos[i : i + 1] == b"#":
            while datos[i : i + 1] != b"\n":
                i += 1
            continue
        j = i
        while not datos[j : j + 1].isspace():
            j += 1
        partes.append(datos[i:j])
        i = j
    i += 1
    assert partes[0] == b"P6" and partes[3] == b"255", "no es un PPM de 8 bits"
    return int(partes[1]), int(partes[2]), datos[i:]


def huella(filas):
    h = 0xCBF29CE484222325
    for f in filas:
        for b in f:
            h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


def main():
    if len(sys.argv) < 3:
        print(__doc__)
        return 2
    ancho, alto, px = leer_ppm(sys.argv[1])
    salida = open(sys.argv[2], errors="replace").read()
    sitio = re.findall(r"\[compositor\] ventana de caja-maquina en \((-?\d+), (-?\d+)\)", salida)
    margen = re.findall(r"ventana: abierta, \"Amiga\", de \d+x\d+ \(la imagen, de 752x572, en x = (\d+)\)", salida)
    tejida = re.findall(r"ventana: en pantalla, los campos ([0-9a-f]{16}) \(largo, filas pares\) y ([0-9a-f]{16})", salida)
    doblada = re.findall(r"ventana: en pantalla, el cuadro ([0-9a-f]{16}) con las líneas dobladas", salida)
    if not sitio or not margen or not (tejida or doblada):
        print("MAL: la ventana de la máquina: faltan en la salida su sitio, su margen o sus huellas")
        return 1
    x, y = int(sitio[-1][0]) + int(margen[-1]), int(sitio[-1][1])
    pares, impares = (int(tejida[-1][0], 16), int(tejida[-1][1], 16)) if tejida else (int(doblada[-1], 16),) * 2
    if x < 0 or y < 0 or x + ANCHO > ancho or y + ALTO > alto:
        print(f"MAL: la ventana de la máquina: la imagen, en ({x}, {y}), no cabe entera en la captura de {ancho}x{alto}")
        return 1
    filas = [px[((y + f) * ancho + x) * 3 : ((y + f) * ancho + x + ANCHO) * 3] for f in range(ALTO)]
    vistas = (huella(filas[0::2]), huella(filas[1::2]))
    if len(sys.argv) > 3:
        try:
            from PIL import Image

            Image.frombytes("RGB", (ancho, alto), px[: ancho * alto * 3]).save(sys.argv[3])
        except ImportError:
            pass
    if vistas != (pares, impares):
        print(f"MAL: la ventana de la máquina en ({x}, {y}): filas pares {vistas[0]:016x} e impares {vistas[1]:016x}; "
              f"la caja dice {pares:016x} y {impares:016x}")
        return 1
    print(f"BIEN: la ventana de la máquina ({ancho}x{alto}, la imagen en ({x}, {y}): campos {pares:016x} y "
          f"{impares:016x}, los que pintó Denise)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
