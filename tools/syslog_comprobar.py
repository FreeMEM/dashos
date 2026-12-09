#!/usr/bin/env python3
# DashOS: lo que recibió por syslog el vecino de la prueba (`tools/red_vecino.py`, puerto 514): el registro de la consola
# que manda el servicio de red a la máquina de `Prefs/Network/registro` (`usuario/src/syslog.rs`). Cada línea, un mensaje
# de RFC 5424 como los hace DashOS; y tiene que estar la de la consola al suscribirse.
#
#   tools/syslog_comprobar.py <syslog.txt>
import re
import sys

ruta = sys.argv[1]
try:
    lineas = open(ruta, "rb").read().decode("utf-8", errors="replace").split("\n")[:-1]
except FileNotFoundError:
    lineas = []
forma = re.compile(r"^<14>1 (\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ|-) dashos [!-~]{1,48} - [!-~]{1,32} - .*$")
malas = [l for l in lineas if not forma.match(l)]
quiere = "[consola] lo que sale por aquí se apunta también en Estado:Registros/consola"
if not lineas:
    print("FALTA: el registro por syslog (el vecino no recibió nada)")
    sys.exit(1)
if malas:
    print(f"MAL: el registro por syslog: líneas que no son de RFC 5424: {malas[:3]}")
    sys.exit(1)
if not any(quiere in l for l in lineas):
    print(f"FALTA: el registro por syslog: no está {quiere!r} ({len(lineas)} líneas)")
    sys.exit(1)
print(f"BIEN: el registro por syslog ({len(lineas)} líneas)")
