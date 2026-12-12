#!/usr/bin/env python3
"""G1 de docs/GPU_NATIVA_LOOP.md: el banco de la Raspberry Pi 5. DashOS arranca una vez por tryboot desde el Linux de
la Pi, que se maneja por SSH; lo que escribe sale por el serie. La Pi vuelve sola a su Linux: tryboot vale para un
arranque y la imagen `make -C kernel pi5-banco` reinicia a los 120 s (o vence su perro guardián si se cuelga).

    tools/banco_pi5.py preparar IMAGEN [--vivo SISTEMA]
                                           copia la imagen (y el sistema en memoria, vivo.img, que el firmware deja
                                           en 0x10000000) y escribe tryboot.txt; no reinicia
    tools/banco_pi5.py probar [--espera S] reinicia por tryboot, guarda el serie y espera a que vuelva su Linux
    tools/banco_pi5.py quitar              borra tryboot.txt y /boot/firmware/dashos/
    tools/banco_pi5.py estado              qué hay en la Pi

Permiso del usuario (2026-12-12): en el NVMe de la Pi solo se escriben /boot/firmware/tryboot.txt y
/boot/firmware/dashos/. config.txt, la partición del sistema y la EEPROM no se tocan. Y antes de reiniciar la Pi, se
le avisa: `probar` no lo hace sin --si.

El serie pide el grupo uucp: si la sesión no lo tiene, `printf 'tools/banco_pi5.py probar --si\\n' | newgrp uucp`.
Puertos: /dev/ttyUSB0 (pines 6/8/10, el uart0 del RP1: el Linux de la Pi) y, si está, /dev/ttyACM0 (Debug Probe en
el conector de depuración, el UART10: el kernel de DashOS). Los registros, en ~/.cache/dashos-gpu/banco/.
"""
import argparse
import datetime
import os
import subprocess
import sys
import threading
import time

PI = os.environ.get("DASHOS_PI5", "javier@10.42.0.211")
PUERTOS = ["/dev/ttyUSB0", "/dev/ttyACM0"]
REGISTROS = os.path.expanduser("~/.cache/dashos-gpu/banco")

# Como el config.txt de DashOS en la Pi 5 (tools/arranque_pi.py), sin el PCIe externo: el NVMe no se toca.
TRYBOOT = """\
# DashOS, banco de gráficas (tools/banco_pi5.py). Lo lee el firmware solo en un arranque con tryboot.
[all]
kernel=dashos/kernel_2712.img
arm_64bit=1
kernel_address=0x80000
os_check=0
enable_uart=1
uart_2ndstage=1
disable_fw_kms_setup=1
hdmi_force_hotplug=1
# La pantalla del firmware a 32 bits: si no, en la Pi 5 da 16 aunque el buzón pida 32 (medido con el banco).
framebuffer_depth=32
framebuffer_ignore_alpha=1
# Que el firmware no reinicie el PCIe del RP1 al saltar a DashOS (el USB lo usa tal cual, como en la tarjeta).
pciex4_reset=0
"""


def ssh(orden, entrada=None, tiempo=60):
    return subprocess.run(["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=5", PI, orden], input=entrada,
                          capture_output=True, timeout=tiempo)


def preparar(imagen, vivo=None):
    if vivo:
        zona = open(vivo, "rb").read()
        # Un DashFS suelto (el de `make pi5-entero`) va dentro de la zona en vivo, con su cabecera "DashVivo": sin
        # ella el kernel no lo reconoce (`vivo_fijo`) y arranca sin sistema en memoria.
        if zona[:6] == b"DashFS":
            sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
            import pendrive_pi5
            zona = pendrive_pi5.zona_vivo(zona)
        r = ssh("cat > /tmp/dashos-vivo.img && sudo -n install -D -m 644 /tmp/dashos-vivo.img "
                "/boot/firmware/dashos/vivo.img && rm /tmp/dashos-vivo.img", entrada=zona, tiempo=600)
        if r.returncode != 0:
            sys.exit("preparar vivo.img: " + r.stderr.decode(errors="replace"))
    else:
        ssh("sudo -n rm -f /boot/firmware/dashos/vivo.img")
    datos = open(imagen, "rb").read()
    r = ssh("cat > /tmp/dashos-banco.img && sudo -n install -D -m 644 /tmp/dashos-banco.img "
            "/boot/firmware/dashos/kernel_2712.img && rm /tmp/dashos-banco.img", entrada=datos, tiempo=120)
    if r.returncode != 0:
        sys.exit("preparar: " + r.stderr.decode(errors="replace"))
    texto = TRYBOOT + ("initramfs dashos/vivo.img 0x10000000\n" if vivo else "")
    r = ssh("sudo -n tee /boot/firmware/tryboot.txt >/dev/null && sync", entrada=texto.encode())
    if r.returncode != 0:
        sys.exit("tryboot.txt: " + r.stderr.decode(errors="replace"))
    print("preparado: %s (%d bytes) en /boot/firmware/dashos/kernel_2712.img, %stryboot.txt"
          % (imagen, len(datos), "vivo.img (%s) y " % vivo if vivo else ""))


def quitar():
    r = ssh("sudo -n rm -f /boot/firmware/tryboot.txt /boot/firmware/dashos/kernel_2712.img /boot/firmware/dashos/vivo.img && "
            "sudo -n rmdir /boot/firmware/dashos 2>/dev/null; sync; ls /boot/firmware | grep -c dashos || true")
    print(r.stdout.decode().strip() or r.stderr.decode())


def estado():
    r = ssh("uptime; ls -l /boot/firmware/tryboot.txt /boot/firmware/dashos/ 2>&1")
    print(r.stdout.decode(), r.stderr.decode())


REINICIO = []   # cuándo dijo el Linux de la Pi por el serie que se reiniciaba


def leer_serie(puerto, fichero, parar):
    import serial
    try:
        s = serial.Serial(puerto, 115200, timeout=0.5)
    except Exception as e:
        print("serie %s: %s" % (puerto, e))
        return
    with open(fichero, "wb") as f:
        while not parar.is_set():
            b = s.read(4096)
            if b:
                if not REINICIO and b"Restarting system" in b:
                    REINICIO.append(time.time())
                f.write(b)
                f.flush()
                sys.stdout.write(b.decode(errors="replace"))
                sys.stdout.flush()


def probar(espera, normal=False):
    os.makedirs(REGISTROS, exist_ok=True)
    marca = datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    parar = threading.Event()
    hilos = []
    for p in PUERTOS:
        if os.path.exists(p):
            f = os.path.join(REGISTROS, "%s-%s.txt" % (marca, os.path.basename(p)))
            h = threading.Thread(target=leer_serie, args=(p, f, parar), daemon=True)
            h.start()
            hilos.append((p, f))
    print("serie: %s" % ", ".join(p for p, _ in hilos) or "ninguno")
    if not normal:
        r = ssh("test -f /boot/firmware/tryboot.txt && test -f /boot/firmware/dashos/kernel_2712.img")
        if r.returncode != 0:
            sys.exit("falta preparar")
    print("reinicio normal" if normal else "reinicio con tryboot")
    antes = time.time()
    try:
        ssh("sudo -n systemd-run --on-active=1 /sbin/reboot" + ("" if normal else " '0 tryboot'"), tiempo=20)
    except subprocess.TimeoutExpired:
        pass
    time.sleep(20)
    hasta = time.time() + espera
    vuelto = False
    while time.time() < hasta:
        try:
            r = ssh("cat /proc/uptime", tiempo=10)
            if r.returncode == 0:
                vuelto = True
                arranque = time.time() - float(r.stdout.split()[0])
                desde = REINICIO[0] if REINICIO else antes
                print("\nfuera de Linux: %.1f s (del reinicio%s al arranque de su kernel)" %
                      (arranque - desde, "" if REINICIO else ", contado desde la orden"))
                break
        except subprocess.TimeoutExpired:
            pass
        time.sleep(5)
    time.sleep(2)
    parar.set()
    print("\nla Pi %s" % ("volvió a su Linux" if vuelto else "NO volvió en %d s" % espera))
    for p, f in hilos:
        print("registro de %s: %s" % (p, f))
    return 0 if vuelto else 1


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = a.add_subparsers(dest="orden", required=True)
    p = sub.add_parser("preparar")
    p.add_argument("imagen")
    p.add_argument("--vivo", help="el sistema en memoria (vivo.img): el firmware lo deja en 0x10000000")
    p = sub.add_parser("probar")
    p.add_argument("--espera", type=int, default=300, help="segundos que se espera a que vuelva su Linux")
    p.add_argument("--si", action="store_true", help="el usuario dijo que sí al reinicio")
    p.add_argument("--normal", action="store_true", help="un reinicio normal, sin tryboot: para comparar tiempos")
    sub.add_parser("quitar")
    sub.add_parser("estado")
    o = a.parse_args()
    if o.orden == "preparar":
        preparar(o.imagen, o.vivo)
    elif o.orden == "probar":
        if not o.si:
            sys.exit("probar reinicia la Pi: hace falta el sí del usuario (--si)")
        sys.exit(probar(o.espera, o.normal))
    elif o.orden == "quitar":
        quitar()
    else:
        estado()


if __name__ == "__main__":
    main()
