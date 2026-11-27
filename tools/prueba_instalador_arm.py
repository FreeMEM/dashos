#!/usr/bin/env python3
"""S32 en ARM (docs/bitacoras/pi5-instalador.md): la prueba del instalador junto a Raspberry Pi OS, en QEMU virt
(`make -C kernel prueba-instalar-arm`).

1. Un disco como el de Raspberry Pi OS (en el NVMe de QEMU): MBR con su firma, p1 FAT32 de arranque "bootfs" (512 MiB
   desde el sector 8192, con config.txt y cmdline.txt con PARTUUID=<firma>-02) y p2 ext4 "rootfs" hasta el final, hecha
   aquí con mkfs.ext4 y con ficheros dentro (uno de 32 MiB al azar, del que se guarda la huella).
2. DashOS arranca en vivo (el cargador UEFI con VIVO.IMG) con SINMANOS.TXT ("disco nvme0", "pedido encoger 2"), el
   dominio Linux de ARM (DOMINIO.BZI y DOMINIO.CPI, de `tools/dominio_ext4.py preparar`) y ARRANQUE.PI
   (`tools/arranque_pi.py --falso`): el instalador hace el plan de la Pi 5 y lo aplica, encogiendo la ext4 en el dominio
   (e2fsck y resize2fs). En QEMU con virtualization=on: el hipervisor de DashOS en EL2.
3. Desde el PC, después: la firma del disco y p1 como antes; p2 empieza donde empezaba, más pequeña, y su ext4 cabe,
   está limpia (`e2fsck -f -n`) y el fichero tiene la misma huella; p3, la FAT de arranque de DashOS, con config.txt y
   kernel_2712.img; p4, la de DashOS; autoboot.txt en p1, con [all] tryboot_a_b=1 y boot_partition=1 (Linux por
   omisión) y [tryboot] boot_partition=3.

Escenarios (por omisión, todos; o los que se nombren tras los argumentos):
- bueno: lo de arriba.
- errores: la ext4 con un error (los enlaces de un fichero mal, con debugfs): e2fsck -n lo ve, el dominio para en
  "fin prueba" y no se instala. El MBR, p1 y el principio de p2, byte a byte iguales.
- pequeno: un disco de 8 GiB, donde no caben Linux con su margen y DashOS: el plan se niega. Nada cambia.
- corte: se apaga la máquina a mitad de resize2fs. Las tablas y p1 iguales (encoger va antes de tocarlas); se dice cómo
  quedó la ext4. Después, otra vez el mismo pedido: o instala bien, o se niega sin tocar nada (si e2fsck ve algo).

Uso: prueba_instalador_arm.py CARGADOR.efi VIVO.IMG KERNEL_PI [segundos] [escenario...]. Sale con 0 si todo está bien.
Los ficheros, en kernel/target/instalar-arm/.
"""
import hashlib
import json
import os
import shutil
import subprocess
import sys

AQUI = os.path.dirname(os.path.abspath(__file__))
RAIZ = os.path.dirname(AQUI)
KERNEL = os.path.join(RAIZ, "kernel")
T = os.path.join(KERNEL, "target", "instalar-arm")
DOMINIO = os.path.expanduser(os.environ.get("DASHOS_DOMINIO_EXT4", "~/.cache/dashos-dominio-ext4"))
DOMINIO_FICHEROS = (os.path.join(DOMINIO, "Image"), os.path.join(DOMINIO, "initramfs.cpio"))

GIB = 1 << 30
TAM_DISCO = 10 * GIB
FIRMA = 0x2A5F1E70
P1 = (8192, 8192 + 1048576)  # sectores [desde, hasta)
SECTOR = 512

resumen = []


def apuntar(bien, que):
    resumen.append(("BIEN" if bien else "MAL") + ": " + que)
    print(resumen[-1], flush=True)
    return bien


def run(*a, **k):
    return subprocess.run([str(x) for x in a], check=True, **k)


def salida(*a):
    return subprocess.run([str(x) for x in a], check=True, capture_output=True, text=True).stdout


def disco_raspberry(ruta, tam=TAM_DISCO, errores=False):
    """El disco de Raspberry Pi OS (disperso). Devuelve la huella del fichero de datos."""
    if os.path.exists(ruta):
        os.remove(ruta)
    with open(ruta, "wb") as f:
        f.truncate(tam)
    tabla = f"label: dos\nlabel-id: 0x{FIRMA:08x}\nunit: sectors\n\nstart={P1[0]}, size={P1[1] - P1[0]}, type=c\nstart={P1[1]}, type=83\n"
    run("sfdisk", "-q", ruta, input=tabla.encode())
    # p1: FAT32 "bootfs" con lo de Raspberry Pi OS.
    fat = os.path.join(T, "p1.fat")
    if os.path.exists(fat):
        os.remove(fat)
    run("mkfs.fat", "-F", "32", "-n", "bootfs", "-i", "1111beef", "-C", fat, (P1[1] - P1[0]) * SECTOR // 1024, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for nombre, texto in (("config.txt", "[all]\narm_64bit=1\ndtoverlay=vc4-kms-v3d\n"),
                          ("cmdline.txt", f"console=tty1 root=PARTUUID={FIRMA:08x}-02 rootfstype=ext4 rootwait\n")):
        f = os.path.join(T, nombre)
        with open(f, "w") as g:
            g.write(texto)
        run("mcopy", "-i", fat, f, "::" + nombre)
    run("dd", f"if={fat}", f"of={ruta}", "bs=1M", f"seek={P1[0] * SECTOR}", "oflag=seek_bytes", "conv=notrunc,sparse", "status=none")
    os.remove(fat)
    # p2: ext4 "rootfs" hasta el final, con ficheros.
    raiz = os.path.join(T, "rootfs")
    if os.path.exists(raiz):
        shutil.rmtree(raiz)
    os.makedirs(os.path.join(raiz, "etc"))
    os.makedirs(os.path.join(raiz, "datos"))
    with open(os.path.join(raiz, "etc", "hostname"), "w") as g:
        g.write("raspberrypi\n")
    azar = os.urandom(32 << 20)
    with open(os.path.join(raiz, "datos", "azar.bin"), "wb") as g:
        g.write(azar)
    kb = (tam - P1[1] * SECTOR) // 1024
    if not errores:
        run("mkfs.ext4", "-q", "-F", "-L", "rootfs", "-d", raiz, "-E", f"offset={P1[1] * SECTOR}", ruta, f"{kb}k")
    else:
        # Un error que e2fsck -n ve y no arregla: el número de enlaces de /etc/hostname, mal (3 en lugar de 1). La ext4
        # se hace aparte, se estropea con debugfs y se copia a su sitio (dispersa).
        ext = os.path.join(T, "p2-errores.ext4")
        if os.path.exists(ext):
            os.remove(ext)
        run("mkfs.ext4", "-q", "-F", "-L", "rootfs", "-d", raiz, ext, f"{kb}k")
        run("debugfs", "-w", "-R", "sif /etc/hostname links_count 3", ext, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        run("dd", f"if={ext}", f"of={ruta}", "bs=4M", f"seek={P1[1] * SECTOR}", "oflag=seek_bytes", "conv=notrunc,sparse", "status=none")
        os.remove(ext)
    shutil.rmtree(raiz)
    return hashlib.sha256(azar).hexdigest()


def huella_tablas(ruta):
    """La huella de lo que no debe cambiar si no se instala: el MBR, p1 entera y los primeros 64 MiB de p2."""
    h = hashlib.sha256()
    with open(ruta, "rb") as d:
        h.update(d.read(SECTOR))
        d.seek(P1[0] * SECTOR)
        for _ in range((P1[1] - P1[0]) * SECTOR // (4 << 20)):
            h.update(d.read(4 << 20))
        d.seek(P1[1] * SECTOR)
        h.update(d.read(64 << 20))
    return h.hexdigest()


def ext4_limpia(ruta, desde, hasta):
    ext = os.path.join(T, "p2.ext4")
    sacar(ruta, desde, hasta, ext)
    r = subprocess.run(["e2fsck", "-f", "-n", ext], capture_output=True, text=True)
    os.remove(ext)
    return r.returncode, r.stdout + r.stderr


def particiones(ruta):
    d = json.loads(salida("sfdisk", "-J", ruta))["partitiontable"]
    return d.get("id", ""), [(int(p["node"][len(ruta):]), p["start"], p["start"] + p["size"], p["type"]) for p in d["partitions"]]


def sacar(ruta, desde, hasta, destino):
    if os.path.exists(destino):
        os.remove(destino)
    run("dd", f"if={ruta}", f"of={destino}", "bs=4M", f"skip={desde * SECTOR}", f"count={(hasta - desde) * SECTOR}",
        "iflag=skip_bytes,count_bytes", "conv=sparse", "status=none")


def comprobar(ruta, huella):
    ident, ps = particiones(ruta)
    apuntar(ident.lower() == f"0x{FIRMA:08x}", f"la firma del disco sigue ({ident})")
    por = {p[0]: p for p in ps}
    apuntar(sorted(por) == [1, 2, 3, 4], f"cuatro particiones: {ps}")
    if 1 in por:
        apuntar(por[1][1:3] == P1 and por[1][3] == "c", "p1 (la FAT de Linux) igual")
    if 2 not in por:
        return
    p2 = por[2]
    apuntar(p2[1] == P1[1] and p2[2] < TAM_DISCO // SECTOR, f"p2 (Linux) empieza donde empezaba y es más pequeña ({(p2[2] - p2[1]) * SECTOR >> 20} MiB)")
    ext = os.path.join(T, "p2.ext4")
    sacar(ruta, p2[1], p2[2], ext)
    r = subprocess.run(["e2fsck", "-f", "-n", ext], capture_output=True, text=True)
    apuntar(r.returncode == 0, "la ext4 está limpia (e2fsck -f -n)" + ("" if r.returncode == 0 else ":\n" + r.stdout + r.stderr))
    cab = salida("dumpe2fs", "-h", ext)
    campo = lambda n: int(next(l.split(":")[1] for l in cab.splitlines() if l.startswith(n + ":")))
    tam_fs = campo("Block count") * campo("Block size")
    apuntar(tam_fs <= (p2[2] - p2[1]) * SECTOR, f"la ext4 ({tam_fs >> 20} MiB) cabe en su partición")
    datos = subprocess.run(["debugfs", "-R", "cat /datos/azar.bin", ext], capture_output=True).stdout
    apuntar(hashlib.sha256(datos).hexdigest() == huella, "el fichero de Linux, igual")
    os.remove(ext)
    if 3 in por:
        fat = os.path.join(T, "p3.fat")
        sacar(ruta, por[3][1], por[3][2], fat)
        lista = salida("mdir", "-b", "-i", fat, "::/")
        apuntar("config.txt" in lista.lower() and "kernel_2712.img" in lista.lower(), f"p3 (el arranque de DashOS) con config.txt y kernel_2712.img")
        os.remove(fat)
    fat = os.path.join(T, "p1.fat")
    sacar(ruta, P1[0], P1[1], fat)
    auto = subprocess.run(["mtype", "-i", fat, "::autoboot.txt"], capture_output=True, text=True).stdout
    print("autoboot.txt:\n" + auto, flush=True)
    esperado = "[all]\ntryboot_a_b=1\nboot_partition=1\n[tryboot]\nboot_partition=3\n"
    apuntar(auto.replace("\r", "") == esperado, "autoboot.txt en p1: Linux por omisión, DashOS con tryboot (partición 3)")
    os.remove(fat)


def arrancar(cargador, vivo, kernel_pi, disco, esperados, segundos, etiqueta, plan="disco nvme0\npedido encoger 2\n"):
    """DashOS en vivo con `disco` en el NVMe y el plan sin manos. Devuelve (bien según `esperados`, la salida)."""
    extra = []
    for nombre, origen in (("DOMINIO.BZI", DOMINIO_FICHEROS[0]), ("DOMINIO.CPI", DOMINIO_FICHEROS[1])):
        shutil.copy(origen, os.path.join(T, nombre))
        extra.append(os.path.join(T, nombre))
    with open(os.path.join(T, "SINMANOS.TXT"), "w") as g:
        g.write(plan)
    extra.append(os.path.join(T, "SINMANOS.TXT"))
    run(sys.executable, os.path.join(AQUI, "arranque_pi.py"), os.path.join(T, "ARRANQUE.PI"), kernel_pi, "--falso", stdout=subprocess.DEVNULL)
    extra.append(os.path.join(T, "ARRANQUE.PI"))
    guardar = os.path.join(T, f"salida-{etiqueta}.txt")
    env = dict(os.environ, VIVO_IMG=os.path.abspath(vivo), VIVO_EXTRA=" ".join(extra), GUARDAR=guardar,
               MEMORIA="3G", MAQUINA="highmem=off,virtualization=on",
               QEMU_EXTRA=f"-device ramfb -drive file={disco},if=none,id=nv,format=raw -device nvme,serial=raspberry,drive=nv")
    r = subprocess.run([os.path.join(AQUI, "prueba_uefi.sh"), cargador, os.path.join(KERNEL, "pruebas", esperados), segundos], env=env)
    texto = open(guardar, errors="replace").read() if os.path.exists(guardar) else ""
    return r.returncode == 0, texto


def escenario_bueno(a):
    disco = os.path.join(T, "raspberry.img")
    huella = disco_raspberry(disco)
    print(f"bueno: disco de Raspberry Pi OS: {disco}: {particiones(disco)}", flush=True)
    bien, _ = arrancar(*a[:3], disco, "instalar_arm.txt", a[3], "bueno")
    apuntar(bien, f"bueno: DashOS instala sin manos (la salida, en {T}/salida-bueno.txt)")
    comprobar(disco, huella)


def no_instala(a, etiqueta, disco, motivo):
    antes = huella_tablas(disco)
    bien, texto = arrancar(*a[:3], disco, "instalar_arm_no.txt", a[3], etiqueta)
    apuntar(bien and "SIN MANOS: instalado" not in texto, f"{etiqueta}: no se instala")
    apuntar(motivo in texto, f"{etiqueta}: dice por qué ({motivo!r})")
    apuntar(huella_tablas(disco) == antes, f"{etiqueta}: el MBR, p1 y el principio de p2, iguales")
    apuntar(len(particiones(disco)[1]) == 2, f"{etiqueta}: siguen las dos particiones de Linux")


def escenario_errores(a):
    disco = os.path.join(T, "raspberry-errores.img")
    disco_raspberry(disco, errores=True)
    r, _ = ext4_limpia(disco, P1[1], TAM_DISCO // SECTOR)
    apuntar(r != 0, f"errores: la ext4 de partida tiene el error (e2fsck -f -n da {r})")
    no_instala(a, "errores", disco, "dominio: fin prueba")


def escenario_pequeno(a):
    disco = os.path.join(T, "raspberry-pequeno.img")
    disco_raspberry(disco, tam=8 * GIB)
    no_instala(a, "pequeno", disco, "SIN MANOS: no instalado")


def escenario_corte(a):
    disco = os.path.join(T, "raspberry-corte.img")
    huella = disco_raspberry(disco)
    antes = huella_tablas(disco)
    bien, texto = arrancar(*a[:3], disco, "instalar_arm_corte.txt", a[3], "corte")
    apuntar(bien, "corte: se apaga la máquina a mitad de resize2fs")
    ident, ps = particiones(disco)
    apuntar(len(ps) == 2 and ps[0][1:3] == P1 and ps[1][1] == P1[1], f"corte: las tablas como antes ({ps})")
    r, salida = ext4_limpia(disco, P1[1], TAM_DISCO // SECTOR)
    print(f"corte: e2fsck -f -n tras el corte da {r}:\n{salida[-1500:]}", flush=True)
    apuntar(True, f"corte: la ext4 tras el corte, {'limpia' if r == 0 else f'con cosas que arreglar (e2fsck -n da {r})'} (se apunta, no se juzga)")
    # Otra vez el mismo pedido.
    bien, texto = arrancar(*a[:3], disco, "instalar_arm_otra.txt", a[3], "corte-otra")
    if "SIN MANOS: instalado" in texto:
        apuntar(bien, "corte: la segunda vez instala")
        comprobar(disco, huella)
    else:
        apuntar("dominio: fin prueba" in texto or "dominio: fin repaso" in texto, "corte: la segunda vez se niega por lo que ve e2fsck")
        apuntar(len(particiones(disco)[1]) == 2, "corte: y no toca las tablas")


ESCENARIOS = {"bueno": escenario_bueno, "errores": escenario_errores, "pequeno": escenario_pequeno, "corte": escenario_corte}


def main():
    if len(sys.argv) < 4:
        raise SystemExit(__doc__)
    cargador, vivo, kernel_pi = sys.argv[1:4]
    resto = sys.argv[4:]
    segundos = resto.pop(0) if resto and resto[0].isdigit() else "1800"
    nombres = resto or list(ESCENARIOS)
    if not all(os.path.exists(f) for f in DOMINIO_FICHEROS):
        raise SystemExit(f"falta el dominio Linux de ARM en {DOMINIO}: python3 tools/dominio_ext4.py preparar")
    os.makedirs(T, exist_ok=True)
    for n in nombres:
        ESCENARIOS[n]((cargador, vivo, kernel_pi, segundos))
    with open(os.path.join(T, "prueba.txt"), "w") as g:
        g.write("\n".join(resumen) + "\n")
    malas = [l for l in resumen if l.startswith("MAL")]
    print(f"{len(resumen) - len(malas)} bien, {len(malas)} mal", flush=True)
    sys.exit(1 if malas else 0)


if __name__ == "__main__":
    main()
