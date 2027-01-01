#!/usr/bin/env python3
"""Un disco que no contesta al arrancar no puede perder nada (docs/bitacoras/reparar-disco-falla.md). Arranca la imagen de PC en QEMU
con un disco NVMe que sirve este mismo programa (NBD), y desde que `archivos` empieza a comprobarlo, cada lectura de un sitio tarda más
que el plazo del controlador. Luego arranca otra vez con el disco bien y mira desde Linux que esté todo.

    make -C kernel arranque-x86        (o x86 y la imagen UEFI: hace falta kernel/target/nvme.img sin usar)
    (cd archivos/herramientas && cargo build --release)
    tools/disco_mudo.py IMAGEN.efi DISCO.img [SITIO...]

SITIO: un byte del disco, dentro de lo que lee la comprobación. Sin ninguno, arranca una vez sin callar nada y los enseña. DISCO no
cambia: se trabaja con copias. Termina con error si falta algo. Unos 80 s por sitio.
"""
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time

RAIZ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
VER = os.path.join(RAIZ, "archivos", "herramientas", "target", "release", "ver")
OVMF = os.environ.get("OVMF_X64", "/usr/share/edk2/x64")
# Lo que tarda cada lectura del sitio (más que los tres intentos de `archivos`) y durante cuánto, desde la primera.
LENTO, DURANTE = 12.0, 90.0
PARTICION = 1 << 20
LECTURA, ESCRITURA, ADIOS, VACIAR = 0, 1, 2, 3
OPCIONES = 1 | 4 | 32  # con opciones, vaciar y descartar


class Nbd:
    """Un disco por NBD ("fixed newstyle", doc/proto.md del proyecto NBD), con un sitio que puede tardar."""

    def __init__(self, ruta, disco, pausa):
        self.f = os.open(disco, os.O_RDWR)
        self.tam = os.fstat(self.f).st_size
        self.pausa, self.sitio, self.hasta, self.retenidas = pausa, None, None, 0
        self.apunta, self.leidos = False, []
        self.envia = threading.Lock()
        self.oye = socket.socket(socket.AF_UNIX)
        self.oye.bind(ruta)
        self.oye.listen(4)
        threading.Thread(target=self.atender, daemon=True).start()

    def atender(self):
        while True:
            try:
                c, _ = self.oye.accept()
            except OSError:
                return
            threading.Thread(target=self.cliente, args=(c,), daemon=True).start()

    def cliente(self, c):
        def leer(n):
            b = b""
            while len(b) < n:
                x = c.recv(n - len(b))
                if not x:
                    raise EOFError
                b += x
            return b

        def responder(op, tipo, datos=b""):
            c.sendall(struct.pack(">QIII", 0x3E889045565A9, op, tipo, len(datos)) + datos)

        try:
            c.sendall(b"NBDMAGIC" + b"IHAVEOPT" + struct.pack(">H", 3))
            sin_ceros = struct.unpack(">I", leer(4))[0] & 2
            while True:
                _, op, n = struct.unpack(">QII", leer(16))
                leer(n)
                if op == 1:
                    c.sendall(struct.pack(">QH", self.tam, OPCIONES) + (b"" if sin_ceros else bytes(124)))
                    break
                if op in (6, 7):
                    responder(op, 3, struct.pack(">HQH", 0, self.tam, OPCIONES))
                    responder(op, 1)
                    if op == 7:
                        break
                elif op == 2:
                    responder(op, 1)
                    return
                else:
                    responder(op, 0x80000001)
            while True:
                _, _, tipo, ficha, desde, n = struct.unpack(">IHHQQI", leer(28))
                datos = leer(n) if tipo == ESCRITURA else None
                if tipo == ADIOS:
                    return
                if tipo == ESCRITURA:
                    os.pwrite(self.f, datos, desde)
                elif tipo == VACIAR:
                    os.fsync(self.f)
                elif tipo == LECTURA and self.lenta(desde, n):
                    t = threading.Timer(LENTO, self.contestar, (c, ficha, desde, n))
                    t.daemon = True
                    t.start()
                    continue
                self.contestar(c, ficha, desde, n if tipo == LECTURA else 0)
        except (EOFError, OSError):
            pass

    def contestar(self, c, ficha, desde, n):
        with self.envia:
            try:
                c.sendall(struct.pack(">IIQ", 0x67446698, 0, ficha) + (os.pread(self.f, n, desde) if n else b""))
            except OSError:
                pass

    def lenta(self, desde, n):
        time.sleep(self.pausa)
        if self.apunta and desde >= PARTICION:
            self.leidos.append(desde)
        if self.sitio is None or not desde <= self.sitio < desde + n:
            return False
        self.hasta = self.hasta or time.time() + DURANTE
        if time.time() >= self.hasta:
            return False
        self.retenidas += 1
        return True


def arbol(disco):
    """Las rutas de un disco, leídas desde Linux."""
    r = subprocess.run([VER, disco, "tabla"], capture_output=True, text=True, errors="replace", check=True)
    return {re.split(r" (?=cajón|\d+( |$))", l)[0] for l in r.stdout.splitlines()}


def arrancar(d, vuelta, sitio=None, apuntar=False):
    """Un arranque, hasta 6 s después de la comprobación. Devuelve lo que dijo `archivos` de ella y el disco."""
    serie, mon, ruta = (os.path.join(d, n + vuelta) for n in ("serie", "mon", "nbd"))
    open(serie, "w").close()
    # Despacio hasta que empieza la comprobación, para no llegar tarde a callar el sitio.
    nbd = Nbd(ruta, os.path.join(d, "disco.img"), 0.01 if sitio is not None or apuntar else 0)
    q = subprocess.Popen([
        "timeout", "170", "qemu-system-x86_64", "-M", "q35", "-accel", os.environ.get("ACCEL", "kvm"), "-cpu", "host", "-smp", "4", "-m", "2G",
        "-monitor", "unix:%s,server,nowait" % mon, "-serial", "file:" + serie, "-display", "none", "-net", "none",
        "-drive", "if=pflash,format=raw,readonly=on,file=%s/OVMF_CODE.4m.fd" % OVMF, "-drive", "if=pflash,format=raw,file=%s/vars.fd" % d,
        "-drive", "file=fat:rw:%s/esp,format=raw,if=virtio" % d,
        "-drive", "file=nbd:unix:%s,if=none,id=nv,format=raw" % ruta, "-device", "nvme,serial=dashos,drive=nv"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    s = None
    for _ in range(100):
        try:
            s = socket.socket(socket.AF_UNIX)
            s.connect(mon)
            break
        except OSError:
            time.sleep(0.1)
    s.settimeout(0.05)

    def decir(orden):
        try:
            s.sendall(orden + b"\n")
            s.recv(65536)
        except OSError:
            pass

    fin, texto, empieza = None, "", time.time()
    while time.time() - empieza < 150 and q.poll() is None:
        with open(serie, "rb") as f:
            texto = f.read().decode("utf-8", "replace")
        comprobado = "comprobado al arrancar" in texto or "comprobar al arrancar falló" in texto
        nbd.apunta = apuntar and "RedoxFS abierto" in texto and not comprobado
        if "RedoxFS abierto" in texto and nbd.sitio is None:
            nbd.sitio, nbd.pausa = sitio, nbd.pausa if apuntar and not comprobado else 0
        if comprobado:
            fin = fin or time.time()
            if time.time() - fin > 6:
                break
        # Preguntarle algo despierta a QEMU, que a veces se duerme con trabajo pendiente (tools/despertar_qemu.py).
        decir(b"info status")
        time.sleep(0.01)
    decir(b"quit")
    q.wait()
    s.close()
    nbd.oye.close()
    return [l.strip("│ ") for l in texto.splitlines() if "archivos]" in l and "al arrancar" in l], nbd


def preparar(d, imagen, disco):
    os.makedirs(os.path.join(d, "esp", "EFI", "BOOT"))
    shutil.copy(imagen, os.path.join(d, "esp", "EFI", "BOOT", "BOOTX64.EFI"))
    shutil.copy(disco, os.path.join(d, "disco.img"))
    shutil.copy(OVMF + "/OVMF_VARS.4m.fd", os.path.join(d, "vars.fd"))


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    imagen, disco, sitios = sys.argv[1], sys.argv[2], [int(x) for x in sys.argv[3:]]
    # Lo que tiene que haber: lo que queda en un arranque con el disco bien.
    with tempfile.TemporaryDirectory(prefix="disco-mudo.") as d:
        preparar(d, imagen, disco)
        dicho, nbd = arrancar(d, "0", apuntar=True)
        debe = arbol(os.path.join(d, "disco.img"))
    print("con el disco bien: %d entradas; %s" % (len(debe), "; ".join(dicho)))
    if not sitios:
        print("la comprobación lee: " + " ".join(str(x) for x in dict.fromkeys(nbd.leidos)))
        return 0
    mal = 0
    for sitio in sitios:
        with tempfile.TemporaryDirectory(prefix="disco-mudo.") as d:
            preparar(d, imagen, disco)
            callado, nbd = arrancar(d, "1", sitio=sitio)
            despues, _ = arrancar(d, "2")
            faltan = sorted(debe - arbol(os.path.join(d, "disco.img")))
        for l in callado:
            print("    callado: " + l)
        for l in despues:
            print("    después: " + l)
        if not nbd.retenidas:
            print("MAL: sitio %d: la comprobación no lo lee; no prueba nada" % sitio)
        else:
            print("%s: sitio %d, %d lecturas sin contestar: faltan %d de %d %s" % ("MAL" if faltan else "BIEN", sitio, nbd.retenidas, len(faltan), len(debe), ", ".join(faltan[:4])))
        mal += bool(faltan) or not nbd.retenidas
    return 1 if mal else 0


if __name__ == "__main__":
    sys.exit(main())
