#!/usr/bin/env python3
"""S32 en ARM (docs/bitacoras/pi5-instalador.md): el pendrive (o la tarjeta) en vivo de la Raspberry Pi 5.

    tools/pendrive_pi5.py SALIDA.img KERNEL DISCO_DE_SERIE [--instalado KERNEL] [--dominio IMAGE INITRAMFS] [--sin-manos PLAN]

Hace SALIDA.img, una imagen para grabar tal cual: MBR con una FAT32 de arranque y en ella:

- config.txt: el firmware carga kernel_2712.img (KERNEL: `make -C kernel pi5-vivo`, el escritorio con `vivo`), enciende
  el conector PCIe externo (`dtparam=pciex1`: el SSD NVMe, que DashOS lee sin escribir) y deja vivo.img en 0x10000000 (`initramfs vivo.img 0x10000000`; `memoria::VIVO_PI5` en el kernel). Si además lo dice en
  `/chosen` del árbol, el kernel lo toma de ahí; si no, lo busca en esa dirección con su marca, su tamaño y su CRC;
- vivo.img: la zona en vivo, con la cabecera de `uefi/src/x86_64/vivo.rs` ("DashVivo"): el sistema (el DashFS de
  DISCO_DE_SERIE), sin cargador de UEFI, el plan sin manos si se da, el dominio Linux de ARM (e2fsck y resize2fs,
  `tools/dominio_ext4.py`) si se da, y ARRANQUE.PI (`tools/arranque_pi.py`: lo que el instalador pone en la partición
  de arranque de DashOS; con KERNEL, o con el de --instalado). Tamaño (byte 128) y CRC-32 (byte 136). El GUID de
  arranque (byte 64) es "DashMBR\0" y la firma del MBR del pendrive, que se elige al azar: el instalador no lo ofrece;
- los árboles oficiales de la Pi 5 (bajados con `preparar_pi5.py`) y LEEME.txt.

En la Pi 5 nada de esto escribe en el NVMe ni toca la EEPROM: DashOS arranca con el sistema en memoria y lee el NVMe
en solo lectura (el servicio `nvme` rechaza escribir, vaciar y descartar).
"""
import importlib.util
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib

AQUI = os.path.dirname(os.path.abspath(__file__))
MB = 1 << 20
TAM_FAT = 256 * MB
CABECERA = 4096
PAGINA = 4096
DIRECCION = 0x1000_0000


def modulo(nombre):
    spec = importlib.util.spec_from_file_location(nombre, os.path.join(AQUI, nombre + ".py"))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def zona_vivo(sistema, cargador=b"", plan=b"", guid=bytes(16), dominio=(b"", b""), pi=b""):
    """La zona en vivo, como la arma el cargador UEFI, con el tamaño total y el CRC-32 de lo que va tras la cabecera."""
    pag = lambda n: (n + PAGINA - 1) // PAGINA * PAGINA
    trozos = [sistema, cargador, plan, dominio[0], dominio[1], pi]
    sitios, o = [], CABECERA
    for t in trozos:
        sitios.append(o)
        o += pag(len(t))
    total = o
    z = bytearray(total)
    for t, s in zip(trozos, sitios):
        z[s:s + len(t)] = t
    cab = bytearray(CABECERA)
    cab[0:8] = b"DashVivo"
    struct.pack_into("<Q", cab, 8, 1)
    for (t, s), o in zip(zip(trozos[:3], sitios[:3]), (16, 32, 48)):
        struct.pack_into("<QQ", cab, o, s, len(t))
    cab[64:80] = guid
    for (t, s), o in zip(zip(trozos[3:], sitios[3:]), (80, 96, 112)):
        struct.pack_into("<QQ", cab, o, s, len(t))
    struct.pack_into("<Q", cab, 128, total)
    struct.pack_into("<Q", cab, 136, zlib.crc32(bytes(z[CABECERA:])) or 1)
    z[:CABECERA] = cab
    return bytes(z)


CONFIG = """\
# DashOS en vivo en la Raspberry Pi 5 (docs/bitacoras/pi5-instalador.md del repositorio de DashOS).
# El sistema entero va en memoria (vivo.img): no se toca ningún disco. Nada de aquí cambia la EEPROM.
[pi5]
kernel=kernel_2712.img
arm_64bit=1
kernel_address=0x80000
os_check=0
# El sistema en vivo, en una dirección fija (DashOS lo busca ahí si el firmware no lo dice en el árbol).
initramfs vivo.img 0x10000000
enable_uart=1
uart_2ndstage=1
disable_fw_kms_setup=1
hdmi_force_hotplug=1
pciex4_reset=0
# El conector PCIe externo (donde va el SSD NVMe del HAT): que el árbol lo diga encendido arranque de donde arranque.
# Sin esto, su nodo dice "disabled" salvo que el firmware detecte un HAT+ o arranque del NVMe
# (docs/spec/hw/pcie-bcm2712.md §2.4). DashOS lee el SSD sin escribir en él.
dtparam=pciex1
[all]
"""

LEEME = """\
DashOS en vivo para la Raspberry Pi 5.

El firmware carga kernel_2712.img (DashOS) y vivo.img (el sistema entero, en memoria). DashOS arranca sin escribir
en ningun disco: el SSD NVMe lo lee (su tabla de particiones), en solo lectura; esta tarjeta, ni eso.

Que mirar: el escritorio en la pantalla (HDMI 0), y en el registro del puerto serie las lineas "vivo:", "pcie1:",
"[nvme]" e "[instalador]". Hacer una foto de la pantalla. Si el NVMe no sale, la tarjeta de diagnostico
(dashos-nvme.img) dice en que paso se para.

Nada de esto cambia la EEPROM de la Pi. Para volver a lo de antes, quitar el pendrive o la tarjeta.
Los .dtb son los oficiales de Raspberry Pi (github.com/raspberrypi/firmware).
"""


def main():
    a = sys.argv[1:]
    if len(a) < 3:
        sys.exit(__doc__)
    salida, kernel, disco = os.path.expanduser(a[0]), a[1], a[2]

    def opcion(nombre, n):
        if nombre not in a:
            return None
        i = a.index(nombre)
        return a[i + 1:i + 1 + n]

    instalado = (opcion("--instalado", 1) or [kernel])[0]
    dominio = opcion("--dominio", 2)
    plan = opcion("--sin-manos", 1)
    for f in [kernel, disco, instalado] + (dominio or []) + (plan or []):
        if not os.path.exists(f):
            sys.exit(f"falta {f}")
    for programa in ("mkfs.fat", "mcopy", "sfdisk"):
        if shutil.which(programa) is None:
            sys.exit(f"falta {programa} (dosfstools, mtools, util-linux)")
    pendrive_x86, preparar, arranque_pi = modulo("pendrive_x86"), modulo("preparar_pi5"), modulo("arranque_pi")
    sistema = pendrive_x86.dashfs_de(disco)
    arboles = [preparar.bajar(n) for n in preparar.ARBOLES]
    pi = arranque_pi.empaquetar([("config.txt", arranque_pi.CONFIG.encode()), ("kernel_2712.img", open(instalado, "rb").read())]
                                + [(os.path.basename(r), open(r, "rb").read()) for r in arboles])
    dom = tuple(open(f, "rb").read() for f in dominio) if dominio else (b"", b"")
    # La firma del disco (MBR, bytes 440 a 443), al azar, y en la zona como GUID de arranque ("DashMBR\0" y la firma,
    # `aplicar::MARCA_MBR`): así el instalador sabe que este pendrive es del que arrancó y no lo ofrece.
    firma = int.from_bytes(os.urandom(4), "little") or 1
    guid = b"DashMBR\0" + firma.to_bytes(4, "little") + bytes(4)
    zona = zona_vivo(sistema, plan=open(plan[0], "rb").read() if plan else b"", guid=guid, dominio=dom, pi=pi)
    os.makedirs(os.path.dirname(os.path.abspath(salida)), exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        for nombre, texto in (("config.txt", CONFIG), ("LEEME.txt", LEEME)):
            with open(os.path.join(tmp, nombre), "w", newline="\r\n") as f:
                f.write(texto)
        shutil.copyfile(kernel, os.path.join(tmp, "kernel_2712.img"))
        with open(os.path.join(tmp, "vivo.img"), "wb") as f:
            f.write(zona)
        if len(zona) + 32 * MB > TAM_FAT:
            sys.exit(f"vivo.img ({len(zona) // MB} MB) no cabe en la FAT de {TAM_FAT // MB} MB")
        fat = os.path.join(tmp, "fat.img")
        subprocess.run(["mkfs.fat", "-F", "32", "-n", "DASHVIVO", "-C", fat, str(TAM_FAT // 1024)], check=True, stdout=subprocess.DEVNULL)
        ficheros = [os.path.join(tmp, n) for n in ("config.txt", "kernel_2712.img", "vivo.img", "LEEME.txt")] + arboles
        subprocess.run(["mcopy", "-i", fat] + ficheros + ["::"], check=True)
        parcial = salida + ".parte"
        with open(parcial, "wb") as d:
            d.truncate(MB + TAM_FAT)
        subprocess.run(["sfdisk", "--quiet", parcial], input=f"label: dos\nlabel-id: 0x{firma:08x}\nstart=2048, size={TAM_FAT // 512}, type=c, bootable\n",
                       text=True, check=True)
        with open(parcial, "r+b") as d, open(fat, "rb") as f:
            d.seek(MB)
            shutil.copyfileobj(f, d)
        os.replace(parcial, salida)
    print(f"{salida}: {os.path.getsize(salida) // MB} MB; vivo.img de {len(zona) // 1024} KB (sistema {len(sistema) // 1024} KB, "
          f"dominio {sum(map(len, dom)) // 1024} KB, ARRANQUE.PI {len(pi) // 1024} KB), en {DIRECCION:#x}")
    print("Grabar en un pendrive o una microSD, por ejemplo:")
    print(f"  sudo dd if={salida} of=/dev/sdX bs=4M conv=fsync status=progress   (sdX: mirar antes con lsblk)")


if __name__ == "__main__":
    main()
