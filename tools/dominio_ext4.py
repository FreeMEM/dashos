#!/usr/bin/env python3
"""El dominio Linux mínimo de aarch64 para encoger ext2/3/4 (docs/bitacoras/pi5-instalador.md, 2026-11-27), lado
invitado: su kernel, e2fsck y resize2fs estáticos, su /init y la prueba en QEMU. DashOS lo arrancará en la Pi 5 para
encoger el ext4 de Raspberry Pi OS sobre una partición prestada. Es el gemelo en ARM de tools/dominio_x86.py (NTFS).

Nada de lo que se baja o se compila va a git: se queda en $DASHOS_DOMINIO_EXT4 (por defecto ~/.cache/dashos-dominio-ext4).
El código de Linux es el de medir-linux ($DASHOS_MEDIR_LINUX/linux-<versión>; si no está, se baja de kernel.org con su
suma). e2fsprogs se baja de kernel.org y se comprueba su SHA-256 contra la de aquí, sacada del sha256sums.asc firmado de
su carpeta. Se compila todo con la toolchain de Bootlin de aarch64 con musl (TOOLCHAIN_ARM64 de medir_dominios.py).

    tools/dominio_ext4.py preparar          el kernel (tinyconfig + caja-linux/dominios/arm64_ext4.config): Image;
                                            e2fsck y resize2fs estáticos; el /init (caja-linux/dominios/ext4_dominio.c)
                                            y el initramfs: initramfs.cpio
    tools/dominio_ext4.py qemu              la prueba en qemu-system-aarch64 -M virt -cpu cortex-a72 (TCG) con un ext4
                                            de 2 GB hecho aquí: info, encoger a la mitad (y se comprueba desde el PC con
                                            e2fsck -f -n y dumpe2fs -h), encoger por debajo de lo usado (se niega), el
                                            diario por recuperar, sin hora; tiempos hasta "dominio: fin" y memoria
                                            (128, 96 y 64 MB)
    tools/dominio_ext4.py ver ORDEN [MB]    un arranque con la salida entera (ORDEN: info o encoger:<bytes>)
    tools/dominio_ext4.py minimo            la menor memoria (MB) con la que "info" y "encoger" acaban bien

Cada arranque de QEMU va con el cerrojo compartido del emulador (flock CERROJO): hay otras sesiones usándolo.
La línea del kernel es LINEA (abajo, con el porqué de cada parte).
"""

import hashlib
import os
import re
import select
import statistics
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from medir_dominios import FUENTE, TOOLCHAIN_ARM64, cpio_newc, leer_config, pedido, run  # noqa: E402

RAIZ = Path(__file__).resolve().parent.parent
DOMINIOS = RAIZ / "caja-linux" / "dominios"
TRABAJO = Path(os.environ.get("DASHOS_DOMINIO_EXT4", Path.home() / ".cache" / "dashos-dominio-ext4"))
DESCARGA = TRABAJO / "descarga"
OBJ = TRABAJO / "obj"
IMAGE = TRABAJO / "Image"
INITRD = TRABAJO / "initramfs.cpio"
NUCLEOS = min(os.cpu_count() or 8, 8)  # la máquina es compartida
CC = f"{TOOLCHAIN_ARM64}gcc"
STRIP = f"{TOOLCHAIN_ARM64}strip"
CERROJO = "/run/user/1000/dash-emu-red.lock"

# e2fsprogs, de kernel.org. La suma es la del sha256sums.asc de v1.47.4/, firmado por "Kernel.org checksum autosigner"
# (llave B886 8C80 BA62 A1FF FAF5 FDA9 632D 3A06 589D A6B1, sacada por WKD), firma comprobada el 2026-11-27.
E2FSPROGS = ("e2fsprogs-1.47.4.tar.xz",
             "https://www.kernel.org/pub/linux/kernel/people/tytso/e2fsprogs/v1.47.4/e2fsprogs-1.47.4.tar.xz",
             "fd5bf388cbdbe006a3d3b318d983b2948382440acc85a87f1e7d108653e8db0b")
# El código de Linux, si no está ya en $DASHOS_MEDIR_LINUX (el mismo que en dominio_x86.py).
LINUX = ("linux-7.3.4.tar.xz", "https://cdn.kernel.org/pub/linux/kernel/v7.x/linux-7.3.4.tar.xz",
         "b11b6df8295e8e991ff040b71aaa4994a8b55caa23b6b092907f195b5840fd1f")

# La línea del kernel en la máquina de DashOS. El porqué de cada parte:
#  - earlycon: la consola temprana, sondeada, en la UART que nombra /chosen/stdout-path del árbol de dispositivos (la
#    PL011); sale desde el primer momento, antes de que haya controladores.
#  - console=ttyAMA0: luego, la consola del controlador de la PL011 (la misma UART), que sigue hasta el apagado.
#  - printk.devkmsg=on: lo que escribe el /init en /dev/kmsg no se recorta (de serie, 10 líneas cada 5 s).
#  - dashos.hora=<segundos desde 1970>: la hora de DashOS, para lo que e2fsck y resize2fs apuntan en el superbloque.
#    El dominio no tiene reloj de tiempo real: sin ella empieza en 1970. Es opcional: si falta o va por detrás de la
#    hora más reciente del superbloque, el /init pone el reloj en esa más 1 s. Hace falta porque e2fsck apunta como
#    hora de la comprobación la del reloj, y resize2fs se niega ("Please run 'e2fsck -f' first") si la última
#    comprobación es anterior al último montaje.
#  - dashos.ext4=...: la orden para el /init (info o encoger:<bytes>); el kernel no la entiende y la deja estar.
# El aparato virtio-mmio y la PL011 no van en la línea: los describe el árbol de dispositivos. Sin "quiet": el registro
# entero sale por la UART; con quiet se callarían también las líneas del /init (nivel 5).
LINEA = "earlycon console=ttyAMA0 printk.devkmsg=on dashos.hora={hora} dashos.ext4={orden}"


# ---- preparar ----

def bajar(nombre, url, suma):
    DESCARGA.mkdir(parents=True, exist_ok=True)
    f = DESCARGA / nombre
    if not f.exists():
        print("bajando", url, flush=True)
        with urllib.request.urlopen(url) as r:
            f.write_bytes(r.read())
    h = hashlib.sha256(f.read_bytes()).hexdigest()
    if h != suma:
        raise SystemExit(f"{f}: sha256 {h}, se esperaba {suma}")
    return f


def desempaquetar(tar, nombre):
    destino = OBJ / "fuente" / nombre
    if not destino.exists():
        (OBJ / "fuente").mkdir(parents=True, exist_ok=True)
        run("tar", "-xf", tar, "-C", OBJ / "fuente")
    return destino


def fuente_linux():
    """El código de Linux en FUENTE; si no está, se baja (con su suma) y se descomprime allí."""
    if FUENTE.exists():
        return
    tar = bajar(*LINUX)
    FUENTE.parent.mkdir(parents=True, exist_ok=True)
    run("tar", "-xf", tar, "-C", FUENTE.parent)


def kernel(texto=None, salida=None, destino=IMAGE):
    """El kernel con caja-linux/dominios/arm64_ext4.config (o con `texto` en su lugar, para medir otra cosa)."""
    salida = salida or OBJ / "kernel"
    salida.mkdir(parents=True, exist_ok=True)
    mk = ["make", "-C", FUENTE, f"O={salida}", "ARCH=arm64", f"CROSS_COMPILE={TOOLCHAIN_ARM64}", f"-j{NUCLEOS}"]
    run(*mk, "tinyconfig", stdout=subprocess.DEVNULL)
    texto = texto or (DOMINIOS / "arm64_ext4.config").read_text()
    (salida / "dominio.config").write_text(texto)
    run(FUENTE / "scripts/kconfig/merge_config.sh", "-m", "-O", salida, salida / ".config", salida / "dominio.config",
        cwd=FUENTE, env={**os.environ, "ARCH": "arm64"}, stdout=subprocess.DEVNULL)
    run(*mk, "olddefconfig", stdout=subprocess.DEVNULL)
    hay = leer_config(salida / ".config")
    malas = [f"{k}={v} (queda {hay.get(k, 'n')})" for k, v in pedido(texto).items()
             if hay.get(k, "n") != v and not (v == "n" and k not in hay)]
    if malas:
        print("AVISO, opciones que no quedaron como se pidió:", *malas, sep="\n  ", flush=True)
    run(*mk, "Image", stdout=subprocess.DEVNULL)
    destino.write_bytes((salida / "arch/arm64/boot/Image").read_bytes())
    return destino


def e2fsprogs():
    """Solo e2fsck y resize2fs, de e2fsprogs, estáticos con la musl de la toolchain, sin NLS ni nada de más."""
    fuente = desempaquetar(bajar(*E2FSPROGS), "e2fsprogs-1.47.4")
    build = OBJ / "e2fsprogs"
    e2fsck, resize2fs = build / "e2fsck" / "e2fsck", build / "resize" / "resize2fs"
    if not (e2fsck.exists() and resize2fs.exists()):
        build.mkdir(parents=True, exist_ok=True)
        run(fuente / "configure", "--host=aarch64-buildroot-linux-musl", f"CC={CC}", "CFLAGS=-Os", "LDFLAGS=-static",
            "--disable-nls", "--disable-rpath", "--disable-fuse2fs", "--disable-debugfs", "--disable-imager",
            "--disable-defrag", "--disable-uuidd", "--disable-backtrace", "--disable-tdb", "--without-libarchive",
            "--enable-libuuid", "--enable-libblkid", "--enable-year2038", "--disable-elf-shlibs",
            cwd=build, stdout=subprocess.DEVNULL)
        run("make", f"-j{NUCLEOS}", "libs", cwd=build, stdout=subprocess.DEVNULL)
        run("make", f"-j{NUCLEOS}", "-C", "e2fsck", "e2fsck", cwd=build, stdout=subprocess.DEVNULL)
        run("make", f"-j{NUCLEOS}", "-C", "resize", "resize2fs", cwd=build, stdout=subprocess.DEVNULL)
    limpios = []
    for b in (e2fsck, resize2fs):
        limpio = OBJ / b.name
        run(STRIP, "-o", limpio, b)
        tipo = subprocess.run(["file", "-b", str(limpio)], capture_output=True, text=True).stdout
        if "statically linked" not in tipo or "aarch64" not in tipo.lower():
            raise SystemExit(f"{limpio}: no es un aarch64 estático: {tipo}")
        limpios.append(limpio)
    return limpios


def init():
    binario = OBJ / "ext4_dominio"
    run(CC, "-Os", "-static", "-nostdlib", "-ffreestanding", "-fno-stack-protector", "-fno-builtin", "-Wall",
        "-fno-pie", "-no-pie", "-Wl,--gc-sections", "-s", "-o", binario, DOMINIOS / "ext4_dominio.c")
    return binario


def preparar():
    OBJ.mkdir(parents=True, exist_ok=True)
    fuente_linux()
    kernel()
    (e2fsck, resize2fs), ini = e2fsprogs(), init()
    entradas = [(d, 0o040755, b"", (0, 0)) for d in ("bin", "dev", "proc")]
    entradas.append(("init", 0o100755, ini.read_bytes(), (0, 0)))
    entradas.append(("bin/e2fsck", 0o100755, e2fsck.read_bytes(), (0, 0)))
    entradas.append(("bin/resize2fs", 0o100755, resize2fs.read_bytes(), (0, 0)))
    INITRD.write_bytes(cpio_newc(entradas))
    print(f"kernel: {IMAGE} ({IMAGE.stat().st_size} bytes); initramfs: {INITRD} ({INITRD.stat().st_size} bytes; "
          f"/init {ini.stat().st_size}, e2fsck {e2fsck.stat().st_size}, resize2fs {resize2fs.stat().st_size})",
          flush=True)


# ---- la prueba en QEMU ----

IMAGEN = OBJ / "prueba.ext4"
MB = 1 << 20
GB = 1 << 30


def imagen_nueva(ruta=IMAGEN, tam=2 * GB):
    """Un ext4 de `tam` bytes, entero (sin tabla), con unos 310 MB de ficheros dentro (mkfs.ext4 -d, sin montar). Se
    hace una vez (la plantilla) y cada prueba parte de una copia."""
    plantilla = OBJ / f"plantilla-{tam >> 20}M.ext4"
    if not plantilla.exists():
        datos = OBJ / "datos"
        (datos / "carpeta").mkdir(parents=True, exist_ok=True)
        for i, mb in enumerate((1, 10, 50, 100, 150)):
            d = datos / f"fichero{i}.bin"
            if not d.exists() or d.stat().st_size != mb << 20:
                d.write_bytes(os.urandom(mb << 20))
        for i in range(200):
            (datos / "carpeta" / f"pequeño{i}.txt").write_text(f"fichero pequeño {i}\n" * (i + 1))
        nueva = plantilla.with_suffix(".nueva")
        nueva.unlink(missing_ok=True)
        with open(nueva, "wb") as f:
            f.truncate(tam)
        run("mkfs.ext4", "-q", "-F", "-L", "prueba", "-d", datos, nueva)
        # Como un volumen que se ha montado: la hora del último montaje (la del PC, ahora) después de la de la última
        # comprobación (la de mkfs), y unos cuantos montajes. resize2fs mira esto (ver dashos.hora en LINEA).
        time.sleep(1.1)
        run("debugfs", "-w", "-R", "ssv mtime now", nueva, stderr=subprocess.DEVNULL)
        run("debugfs", "-w", "-R", "ssv mnt_count 5", nueva, stderr=subprocess.DEVNULL)
        nueva.rename(plantilla)
    ruta.unlink(missing_ok=True)
    subprocess.run(["cp", "--sparse=always", "--reflink=auto", str(plantilla), str(ruta)], check=True)


def del_pc(*args):
    """Una herramienta de e2fsprogs del PC sobre la imagen; devuelve (código, salida)."""
    p = subprocess.run([str(a) for a in args], capture_output=True, text=True, env={**os.environ, "LANG": "C"})
    return p.returncode, p.stdout + p.stderr


def superbloque(ruta=IMAGEN):
    """De dumpe2fs -h: {campo: valor}."""
    _, s = del_pc("dumpe2fs", "-h", ruta)
    r = {}
    for linea in s.splitlines():
        if ":" in linea:
            k, v = linea.split(":", 1)
            r[k.strip()] = v.strip()
    return r


def usado_bytes(ruta=IMAGEN):
    sb = superbloque(ruta)
    bloque = int(sb["Block size"])
    return (int(sb["Block count"]) - int(sb["Free blocks"])) * bloque


def orden_qemu(orden, mb=128, disco=IMAGEN, hora=None):
    hora = int(time.time()) if hora is None else hora
    linea = LINEA.format(hora=hora, orden=orden)
    if hora == "":
        linea = linea.replace("dashos.hora= ", "")
    return ["flock", CERROJO,
            "qemu-system-aarch64", "-M", "virt,gic-version=2", "-cpu", "cortex-a72", "-accel", "tcg",
            "-smp", "1", "-m", f"{mb}M", "-nodefaults", "-no-user-config", "-nographic", "-serial", "stdio",
            "-monitor", "none", "-no-reboot",
            "-global", "virtio-mmio.force-legacy=false",
            "-drive", f"id=d0,file={disco},format=raw,if=none,cache=unsafe",
            "-device", "virtio-blk-device,drive=d0",
            "-kernel", str(IMAGE), "-initrd", str(INITRD), "-append", linea]


MALO = re.compile(r"Kernel panic|Out of memory|oom-kill|invoked oom-killer|Oops|BUG:|Unable to handle")


def arrancar(orden, mb=128, espera=600, ver=False, disco=IMAGEN, hora=None):
    """Un arranque. El tiempo "fuera" empieza cuando QEMU saca su primer byte (no al pedir el cerrojo, que puede
    tardar si otra sesión usa el emulador)."""
    o = [str(x) for x in orden_qemu(orden, mb, disco, hora)]
    # En su propio grupo de procesos (flock y su QEMU): al acabar se mata el grupo entero, que es solo nuestro.
    p = subprocess.Popen(o, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                         start_new_session=True)
    texto, t0, t_fin = b"", None, None
    limite = time.monotonic() + espera + 1800  # hasta media hora esperando el cerrojo
    try:
        while time.monotonic() < limite and (t0 is None or time.monotonic() - t0 < espera):
            r, _, _ = select.select([p.stdout], [], [], 0.05)
            if r:
                trozo = os.read(p.stdout.fileno(), 65536)
                if not trozo:
                    break
                if t0 is None:
                    t0 = time.monotonic()
                texto += trozo
                s = texto.decode(errors="replace")
                if t_fin is None and re.search(r"dominio: fin \w+ \d+", s):
                    t_fin = time.monotonic() - t0
                if MALO.search(s):
                    time.sleep(1)
                    break
            elif p.poll() is not None:
                break
    finally:
        if p.poll() is None:
            try:
                os.killpg(p.pid, 9)  # el grupo que se creó arriba: flock y su QEMU
            except ProcessLookupError:
                pass
        p.wait()
    s = texto.decode(errors="replace")
    if ver:
        print(s)
    m = re.search(r"\[\s*([\d.]+)\] dominio: fin (\w+) (\d+)", s)
    r = dict(orden=orden, mb=mb, ok=bool(m) and not MALO.search(s), fuera_s=t_fin,
             paso=m and m.group(2), codigo=m and int(m.group(3)), reloj_s=m and float(m.group(1)),
             apagado=p.returncode == 0 and bool(m))
    mm = re.search(r"dominio: memoria hijo_max_kb=(\d+) total_kb=(\d+) libre_kb=(\d+)", s)
    if mm:
        r.update(max_kb=int(mm.group(1)), total_kb=int(mm.group(2)), libre_kb=int(mm.group(3)))
    r["lineas"] = [x.split("dominio: ", 1)[1].rstrip("\r") for x in s.splitlines() if "dominio: " in x]
    if not r["ok"]:
        r["cola"] = s[-2500:]
    return r


def imprimir(r, todo=False):
    print(f"  {r['orden']} {r['mb']} MB: {'bien' if r['ok'] else 'MAL'} paso={r['paso']} código={r['codigo']} "
          f"fin a {r['fuera_s'] and round(r['fuera_s'], 2)} s desde fuera, {r['reloj_s']} s de reloj del dominio, "
          f"hijo_max={r.get('max_kb')} KB, total={r.get('total_kb')} KB, "
          f"QEMU acabó solo={'sí' if r['apagado'] else 'no'}", flush=True)
    if todo:
        for x in r["lineas"]:
            print("     |", x)
    if not r["ok"]:
        print(r.get("cola", ""))


def comprobar_pc(titulo):
    c, s = del_pc("e2fsck", "-f", "-n", IMAGEN)
    sb = superbloque()
    print(f"  en el PC ({titulo}): e2fsck -f -n código {c}; dumpe2fs -h: {sb.get('Block count')} bloques de "
          f"{sb.get('Block size')} bytes, estado \"{sb.get('Filesystem state')}\", "
          f"características: {sb.get('Filesystem features')}", flush=True)
    if c != 0:
        print("".join(f"     | {x}\n" for x in s.splitlines()), end="")
    return c, sb


def qemu():
    print("== info", flush=True)
    imagen_nueva()
    imprimir(arrancar("info"), todo=True)

    print("== encoger a la mitad (1 GB)", flush=True)
    r = arrancar(f"encoger:{GB}")
    imprimir(r, todo=True)
    c, sb = comprobar_pc("tras encoger")
    esperado = GB // int(sb["Block size"])
    print(f"  bloques: {sb['Block count']}, se esperaban {esperado}: {'bien' if int(sb['Block count']) == esperado else 'MAL'}")
    print("== otra vez info tras encoger", flush=True)
    imprimir(arrancar("info"), todo=True)

    print("== encoger por debajo de lo usado", flush=True)
    imagen_nueva()
    usado = usado_bytes()
    poco = (usado // 2) // MB * MB
    print(f"  usado: {usado} bytes; se pide {poco}")
    imprimir(arrancar(f"encoger:{poco}"), todo=True)
    comprobar_pc("tras negarse")

    print("== orden mala (bytes no múltiplo de 1024)", flush=True)
    imprimir(arrancar(f"encoger:{GB + 512}"), todo=True)

    print("== diario por recuperar (needs_recovery puesto con debugfs)", flush=True)
    imagen_nueva()
    c, s = del_pc("debugfs", "-w", "-R", "feature needs_recovery", IMAGEN)
    print(f"  debugfs: código {c}; {s.strip()}")
    print(f"  dumpe2fs: {superbloque().get('Filesystem features')}")
    for orden in ("info", f"encoger:{GB}"):
        imprimir(arrancar(orden), todo=True)
        comprobar_pc(f"tras {orden}")

    print("== no limpio (estado \"not clean\", ssv state 0 con debugfs)", flush=True)
    imagen_nueva()
    c, s = del_pc("debugfs", "-w", "-R", "ssv state 0", IMAGEN)
    print(f"  debugfs: código {c}; estado: {superbloque().get('Filesystem state')}")
    for orden in ("info", f"encoger:{GB}"):
        imprimir(arrancar(orden), todo=True)
        comprobar_pc(f"tras {orden}")

    print("== sin dashos.hora (el reloj del dominio en 1970: el /init lo adelanta a la del superbloque)", flush=True)
    imagen_nueva()
    for orden in ("info", f"encoger:{GB}"):
        imprimir(arrancar(orden, hora=""), todo=True)
        comprobar_pc(f"tras {orden} sin hora")

    print("== tiempos y memoria (info y encoger, 3 veces cada uno)", flush=True)
    for mb in (128, 96, 64):
        for orden in ("info", f"encoger:{GB}"):
            rs = []
            for _ in range(3):
                imagen_nueva()
                rs.append(arrancar(orden, mb=mb))
            buenos = [x for x in rs if x["ok"] and x["codigo"] == 0]
            for x in rs:
                if not (x["ok"] and x["codigo"] == 0):
                    imprimir(x)
            if buenos:
                print(f"  {orden} {mb} MB: {len(buenos)}/3 bien, fin a "
                      f"{statistics.median(x['fuera_s'] for x in buenos):.2f} s desde fuera (mediana), "
                      f"{statistics.median(x['reloj_s'] for x in buenos):.2f} s de reloj del dominio, "
                      f"hijo hasta {max(x['max_kb'] for x in buenos)} KB, "
                      f"el dominio ve {buenos[0]['total_kb']} KB y le quedan {min(x['libre_kb'] for x in buenos)} "
                      f"KB libres", flush=True)


def minimo():
    for orden in ("info", f"encoger:{GB}"):
        bajo, alto = 8, 64
        imagen_nueva()
        if not arrancar(orden, alto)["ok"]:
            raise SystemExit(f"{orden}: no acaba ni con {alto} MB")
        while alto - bajo > 1:
            medio = (alto + bajo) // 2
            imagen_nueva()
            r = arrancar(orden, medio, espera=60)
            ok = r["ok"] and r["codigo"] == 0
            print(f"  {orden} {medio} MB: {'bien' if ok else 'mal'}", flush=True)
            alto, bajo = (medio, bajo) if ok else (alto, medio)
        print(f"mínimo en QEMU (TCG) para {orden} sobre 2 GB: {alto} MB", flush=True)


def main():
    a = sys.argv[1:]
    if not a:
        print(__doc__)
    elif a[0] == "preparar":
        preparar()
    elif a[0] == "qemu":
        qemu()
    elif a[0] == "ver":
        if not IMAGEN.exists():
            imagen_nueva()
        imprimir(arrancar(a[1] if len(a) > 1 else "info", int(a[2]) if len(a) > 2 else 128, ver=True))
    elif a[0] == "minimo":
        minimo()
    elif a[0] == "imagen":
        imagen_nueva()
    else:
        print(__doc__)


if __name__ == "__main__":
    main()
