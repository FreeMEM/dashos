#!/usr/bin/env python3
"""M7 (docs/CHIPS_LOOP.md): el disco NVMe de `make arranque-virt-amiga`, para la ROM de la máquina elegida en Ajustes.

Uso: disco_rom_amiga.py SALIDA DASHFS_AR CASO

Un disco pequeño (el primer MB con la tabla de particiones, como el de `disco_archivos.py`, y desde el MB 1 un RedoxFS
de 4 MB, todo del usuario 1000) con la ROM de prueba propia de la ventana (`caja/pruebas_linux/ventana.s`, en
`ventana.bin`, rellena con ceros hasta 256 KB, como en `maquina.sh`) en `Amiga/ROM/ventana.rom` del cajón de
`caja-maquina` (`Estado/Servicios/caja-maquina`, que hace de su `Home:` hasta que la lance `sesiones` como la persona;
S44, parte 2). Lo que cambia es el ajuste, `Prefs/Env-Archive/Amiga/machine` de ese cajón (su `ENVARC:`):

- `sin`: no hay ajuste. La máquina arranca la ROM de AROS de la imagen, como antes.
- `rom`: `kickstart = Home:Amiga/ROM/ventana.rom`. La máquina arranca esa y pinta sus escenas.
- `falta`: `kickstart = Home:Amiga/ROM/ya-no-esta.rom`, que no está. La máquina dice que ya no está y arranca la de AROS.
  Este va con el nombre de antes de S53 (`Amiga/maquina`): la máquina lo lee si no está el nuevo.

Ninguna ROM de otros: la de la ventana es nuestra y está en git.
"""
import os
import subprocess
import sys
import tempfile

AQUI = os.path.dirname(os.path.abspath(__file__))
VENTANA = os.path.join(AQUI, "..", "caja", "pruebas_linux", "ventana.bin")
CABECERA = ("# The ROM of the whole machine of the Amiga box (Settings > Amiga Box). This file rules.\n"
            "# Puesto por tools/disco_rom_amiga.py para la prueba.\n")
CASOS = {
    "sin": None,
    "rom": "Home:Amiga/ROM/ventana.rom",
    "falta": "Home:Amiga/ROM/ya-no-esta.rom",
}


def main():
    if len(sys.argv) != 4 or sys.argv[3] not in CASOS:
        print(__doc__)
        return 2
    salida, ar, caso = sys.argv[1:]
    with tempfile.TemporaryDirectory() as t:
        raiz = os.path.join(t, "raiz")
        home = os.path.join(raiz, "Estado", "Servicios", "caja-maquina")
        rom = os.path.join(home, "Amiga", "ROM")
        os.makedirs(rom)
        datos = open(VENTANA, "rb").read()
        with open(os.path.join(rom, "ventana.rom"), "wb") as f:
            f.write(datos + bytes(256 * 1024 - len(datos)))
        # Algo que no es una ROM, para la lista de Ajustes ("no mide lo que una ROM").
        with open(os.path.join(rom, "LEEME.txt"), "w") as f:
            f.write("Las ROM de la caja Amiga: 256 KB, 512 KB o 1 MB.\n")
        if CASOS[caso]:
            amiga = os.path.join(home, "Prefs", "Env-Archive", "Amiga")
            os.makedirs(amiga)
            # S53, paso 4: el nombre nuevo; el caso `falta`, con el de antes.
            with open(os.path.join(amiga, "maquina" if caso == "falta" else "machine"), "w") as f:
                f.write(CABECERA + f"kickstart = {CASOS[caso]}\n")
        fs = os.path.join(t, "fs.img")
        with open(fs, "wb") as f:
            f.truncate(4 << 20)
        subprocess.run([ar, fs, raiz], check=True, stdout=subprocess.DEVNULL)
        duenos = os.path.join(AQUI, "..", "archivos", "herramientas", "target", "release", "duenos")
        subprocess.run([duenos, fs, "0", "1000:1000"], check=True, stdout=subprocess.DEVNULL)
        d = bytearray(1 << 20)
        d[510:512] = b"\x55\xaa"
        # La partición de DashOS: tipo 0x7F, desde el sector 2048, lo que ocupe el RedoxFS (como disco_archivos.py).
        d[446 + 4] = 0x7F
        d[446 + 8: 446 + 16] = (2048).to_bytes(4, "little") + (os.path.getsize(fs) // 512).to_bytes(4, "little")
        with open(salida, "wb") as f:
            f.write(d)
            f.write(open(fs, "rb").read())
    return 0


if __name__ == "__main__":
    sys.exit(main())
