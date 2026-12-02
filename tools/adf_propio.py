#!/usr/bin/env python3
"""N1 (docs/CHIPS_LOOP.md, fase 3): los ADF propios de la prueba del disco. Nada sale de un disco del Amiga ni de la
ROM: el formato es el de AmigaDOS (el manual de las ROM Kernel, "AmigaDOS" y trackdisk.device).

    adf_propio.py arranque CODIGO SALIDA.adf    el disco de arranque: el bloque de arranque con CODIGO (disco.bin de
                                                caja/pruebas_linux, desde el byte 12) y su suma; el bloque 2 con la
                                                marca "N1CO" y los 16 colores de las barras; los demás, el patrón
    adf_propio.py datos SALIDA.adf              el disco de datos: un disco de AmigaDOS (OFS) formateado y vacío,
                                                "N1 DATOS", sin instalar (el bloque de arranque sin código ni suma: no
                                                arranca); sus bloques libres, con el patrón

El patrón de un bloque b: su primera palabra larga es b, y el byte i (de 4 a 511) es (31 * b + 7 * i) & $FF. El código
del bloque de arranque lo comprueba en unos bloques sueltos (disco.s).

Un ADF es un disco DD: 1760 bloques de 512 bytes (80 cilindros, 2 caras, 11 sectores), 901 120 bytes. Los ADF salen
siempre iguales (sin fechas): pueden ir en git o hacerse al probar.
"""
import struct
import sys

BLOQUES = 1760
RAIZ = 880
MAPA = 881

# Los colores de las barras (12 bits), de arriba abajo: un arco iris y unos grises.
COLORES = [0x444, 0x00F, 0x0F0, 0x0FF, 0xF00, 0xF0F, 0xFF0, 0xFFF,
           0x888, 0x048, 0x480, 0x840, 0x804, 0x408, 0x084, 0xCCC]


def patron(b):
    d = bytearray(struct.pack(">I", b))
    d += bytes((31 * b + 7 * i) & 0xFF for i in range(4, 512))
    return d


def suma_arranque(boot):
    """La suma del bloque de arranque (1024 bytes): la de sus palabras largas con el acarreo vuelto a sumar, negada."""
    s = 0
    for i in range(0, 1024, 4):
        s += struct.unpack_from(">I", boot, i)[0]
        if s > 0xFFFFFFFF:
            s = (s & 0xFFFFFFFF) + 1
    return ~s & 0xFFFFFFFF


def suma_bloque(b, en):
    """La suma de un bloque de AmigaDOS: la palabra larga `en` hace que la suma de todas (sin acarreo) dé 0."""
    struct.pack_into(">I", b, en, 0)
    s = sum(struct.unpack(">128I", b)) & 0xFFFFFFFF
    struct.pack_into(">I", b, en, -s & 0xFFFFFFFF)


def arranque(codigo):
    disco = bytearray()
    for b in range(BLOQUES):
        disco += patron(b)
    boot = bytearray(1024)
    boot[0:4] = b"DOS\0"
    struct.pack_into(">I", boot, 8, RAIZ)
    if len(codigo) > 1024 - 12:
        sys.exit(f"adf_propio.py: el código mide {len(codigo)} bytes y caben {1024 - 12}")
    boot[12:12 + len(codigo)] = codigo
    struct.pack_into(">I", boot, 4, suma_arranque(boot))
    disco[0:1024] = boot
    colores = bytearray(512)
    colores[0:4] = b"N1CO"
    for i, c in enumerate(COLORES):
        struct.pack_into(">H", colores, 4 + 2 * i, c)
    disco[1024:1536] = colores
    return disco


def datos():
    disco = bytearray()
    for b in range(BLOQUES):
        disco += patron(b)
    # El bloque de arranque de un disco formateado y sin instalar: "DOS", 0 y nada más.
    disco[0:1024] = b"DOS\0" + bytes(1020)
    # El bloque raíz (OFS): tipo 2 (T_HEADER), tabla de 72 entradas vacía, el mapa válido en el 881, el nombre y el
    # tipo secundario 1 (ST_ROOT). Las fechas, a 0.
    raiz = bytearray(512)
    struct.pack_into(">I", raiz, 0, 2)
    struct.pack_into(">I", raiz, 12, 72)
    struct.pack_into(">I", raiz, 312, 0xFFFFFFFF)
    struct.pack_into(">I", raiz, 316, MAPA)
    nombre = b"N1 DATOS"
    raiz[432] = len(nombre)
    raiz[433:433 + len(nombre)] = nombre
    struct.pack_into(">I", raiz, 508, 1)
    suma_bloque(raiz, 20)
    disco[RAIZ * 512:(RAIZ + 1) * 512] = raiz
    # El mapa: un bit por bloque desde el 2 (1, libre), salvo el raíz y el propio mapa; la suma en la palabra 0.
    mapa = bytearray(512)
    libres = [b not in (RAIZ, MAPA) for b in range(2, BLOQUES)]
    for n, libre in enumerate(libres):
        if libre:
            p = 4 + (n // 32) * 4
            v = struct.unpack_from(">I", mapa, p)[0] | (1 << (n % 32))
            struct.pack_into(">I", mapa, p, v)
    suma_bloque(mapa, 0)
    disco[MAPA * 512:(MAPA + 1) * 512] = mapa
    return disco


def main():
    if len(sys.argv) == 4 and sys.argv[1] == "arranque":
        disco = arranque(open(sys.argv[2], "rb").read())
        salida = sys.argv[3]
    elif len(sys.argv) == 3 and sys.argv[1] == "datos":
        disco = datos()
        salida = sys.argv[2]
    else:
        sys.exit(__doc__)
    assert len(disco) == BLOQUES * 512
    open(salida, "wb").write(disco)


if __name__ == "__main__":
    main()
