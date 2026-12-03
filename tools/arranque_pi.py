#!/usr/bin/env python3
"""S32 en ARM (docs/bitacoras/pi5-instalador.md): ARRANQUE.PI, los ficheros de la partición de arranque de DashOS en la
Raspberry Pi 5, para el instalador (`Entorno::arranque_pi`, el trozo 112 de la zona en vivo).

    tools/arranque_pi.py SALIDA KERNEL [--arboles] [--falso]

- KERNEL va como kernel_2712.img (el DashOS que arranca desde el disco: `make -C kernel pi5-instalado`).
- config.txt: el de DashOS en la Pi 5 (como el de `preparar_pi5.py`, sin las otras imágenes de diagnóstico).
- --arboles: los árboles oficiales de la Pi 5 (bcm2712-rpi-5-b.dtb y bcm2712d0-rpi-5-b.dtb), de la caché de
  `preparar_pi5.py` (se bajan si faltan).
- --falso: para la prueba en QEMU, sin bajar nada: árboles de mentira (el instalador solo los copia).

Formato: "DashOS-arranque-pi 1\\n" y, por cada fichero, "fichero <nombre> <largo>\\n" seguido de sus bytes. Nombres de la
raíz de la FAT, sin "/".
"""
import importlib.util
import os
import sys

AQUI = os.path.dirname(os.path.abspath(__file__))

CONFIG = """\
# DashOS en la Raspberry Pi 5, instalado junto al sistema que ya había (docs/bitacoras/pi5-instalador.md).
# Esta partición la elige autoboot.txt, en la partición 1. Nada de aquí cambia la EEPROM.
[pi5]
kernel=kernel_2712.img
arm_64bit=1
kernel_address=0x80000
os_check=0
enable_uart=1
uart_2ndstage=1
disable_fw_kms_setup=1
hdmi_force_hotplug=1
# El conector PCIe externo (el SSD NVMe), encendido arranque de donde arranque (si arranca del NVMe, ya lo está):
# DashOS instalado abre su sistema desde la partición de DashOS de ese disco.
dtparam=pciex1
[all]
"""


def empaquetar(ficheros):
    sal = bytearray(b"DashOS-arranque-pi 1\n")
    for nombre, datos in ficheros:
        assert nombre and "/" not in nombre and " " not in nombre, nombre
        sal += f"fichero {nombre} {len(datos)}\n".encode() + datos
    return bytes(sal)


def arboles_oficiales():
    spec = importlib.util.spec_from_file_location("preparar_pi5", os.path.join(AQUI, "preparar_pi5.py"))
    p = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(p)
    rutas = [p.bajar(n) for n in p.ARBOLES]
    return [(os.path.basename(r), open(r, "rb").read()) for r in rutas]


def main():
    args = sys.argv[1:]
    if len(args) < 2:
        raise SystemExit(__doc__)
    salida, kernel = args[0], args[1]
    ficheros = [("config.txt", CONFIG.encode()), ("kernel_2712.img", open(kernel, "rb").read())]
    if "--arboles" in args:
        ficheros += arboles_oficiales()
    elif "--falso" in args:
        ficheros += [("bcm2712-rpi-5-b.dtb", b"\xd0\x0d\xfe\xed" + b"\0" * 4092)]
    datos = empaquetar(ficheros)
    with open(salida, "wb") as f:
        f.write(datos)
    print(f"{salida}: {len(ficheros)} ficheros, {len(datos) // 1024} KB")


if __name__ == "__main__":
    main()
