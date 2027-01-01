#!/usr/bin/env python3
"""DashOS: que las líneas largas de dos programas que escriben a la vez salgan enteras.

    tools/lineas_enteras.py SALIDA

`lineas-a` y `lineas-b` (usuario/src/lineas.rs) escriben 40 líneas de 600 letras cada uno, a la misma hora. Tienen que
estar todas, enteras. Y tienen que ir mezcladas unas con otras: si un programa acabó antes de que empezara el otro, no se
ha probado nada.
"""
import re
import sys

VUELTAS, LETRAS = 40, 600


def main():
    texto = open(sys.argv[1], encoding="utf-8", errors="replace").read().replace("\r", "")
    enteras = re.findall(r"^│   \[lineas-([ab])\] (\d+) (?:a{%d}|b{%d}) fin$" % (LETRAS, LETRAS), texto, re.M)
    mal = []
    for c in "ab":
        faltan = VUELTAS - len({n for cual, n in enteras if cual == c})
        if faltan:
            mal.append("de lineas-%s, %d de %d no salen enteras" % (c, faltan, VUELTAS))
    cambios = sum(x[0] != y[0] for x, y in zip(enteras, enteras[1:]))
    if not mal and cambios < VUELTAS // 2:
        mal.append("no han escrito a la vez (%d cambios de uno a otro): no se ha probado nada" % cambios)
    if mal:
        print("MAL: líneas largas: " + "; ".join(mal))
        return 1
    print("BIEN: las líneas largas de dos programas a la vez, enteras (%d, con %d cambios de uno a otro)" % (len(enteras), cambios))
    return 0


if __name__ == "__main__":
    sys.exit(main())
