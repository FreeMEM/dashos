#!/usr/bin/env python3
"""Mide la grabación cruda (s16le, estéreo, 48 kHz) de pruebas68k/tono.exe: cuánto suena, a qué frecuencia y si tiene
huecos. Dice "bien" si es un segundo de 440 Hz sin huecos (con un poco de margen)."""
import struct
import sys

d = open(sys.argv[1], "rb").read()
s = struct.unpack("<%dh" % (len(d) // 2), d[: len(d) // 2 * 2])
iz = s[0::2]
nz = [i for i, x in enumerate(iz) if abs(x) > 100]
if not nz:
    print("tono: no suena")
    sys.exit()
seg = iz[nz[0] : nz[-1]]
dur = (nz[-1] - nz[0]) / 48000
frec = sum(1 for a, b in zip(seg, seg[1:]) if a < 0 <= b) / dur
huecos, seguidos = 0, 0
for x in seg:
    seguidos = seguidos + 1 if abs(x) <= 100 else 0
    if seguidos == 480:
        huecos += 1
bien = abs(dur - 1) < 0.02 and abs(frec - 440) < 5 and huecos == 0
print("tono: %.2f s a %.0f Hz, %d huecos: %s" % (dur, frec, huecos, "bien" if bien else "mal"))
