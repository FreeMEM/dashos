"""Los programas grandes de la caja Linux (rama `linux-apps-grandes`): lo que no sale de los repositorios de Arch Linux
ARM. Lo usa `tools/caja_linux_invitado.py` con `DASHOS_CAJA_APPS=programas` (su propia caché,
`~/.cache/dashos-caja-linux-programas`, y un disco de 16 GB). Nada de lo que baja va a git.

- **De repositorios apt oficiales de quien hace el programa**, con su firma comprobada (la clave, bajada por HTTPS de
  su web, tiene que tener la huella que se fija aquí; el `InRelease` firmado por ella da la suma del índice, y el índice
  la del `.deb`): Google Chrome (Google publica `google-chrome-stable` para arm64), Visual Studio Code (Microsoft,
  arm64) y Claude Desktop (Anthropic, arm64, beta para Debian y Ubuntu). Son programas autocontenidos (Chromium y
  Electron dentro): sus bibliotecas del sistema (GTK 3, NSS, ALSA...) salen de Arch Linux ARM (`ARCH_PARA_DEBS`).
  Su `data.tar` se mete tal cual en la raíz; sus guiones de dpkg no se ejecutan (lo que harían, como el repositorio de
  apt de Chrome en cron, no sirve en Arch).
- **De Debian testing (forky), en un contenedor** (`/opt/debian`): Blender y OBS Studio no tienen versión oficial de
  Linux para arm64 (Blender solo publica x64 y Flathub solo x86_64; OBS, igual) ni paquete en Arch Linux ARM. Debian sí
  los compila para arm64, firmados con la clave de su archivo. Testing y no la estable (trixie): el Blender 4.3 de
  trixie está compilado sin Wayland (solo X11: "failed to initialize display for back-end(s): ['X11']"), y en la caja no
  hay X; el 5.2 de forky lo trae. No se pueden mezclar con las bibliotecas de Arch (otros
  sonames), así que van con las suyas en un árbol de Debian aparte que se usa con bwrap (`debian-caja`), como distrobox o
  toolbox: el programa ve un Debian, con `/run`, `/tmp`, `/home` y `/dev` de la caja (el socket de Wayland incluido).
"""

import hashlib
import io
import lzma
import os
import re
import subprocess
import tarfile
import tempfile
import time
import urllib.error
import urllib.request
import gzip
from pathlib import Path

# Los repositorios: base, suite, componente, la clave (por HTTPS, de la web de quien firma) y su huella. La de Anthropic
# es la que dice su guía (code.claude.com/docs/en/desktop-linux); la de Debian, la de ftp-master.debian.org/keys.html.
REPOS = {
    "google": ("https://dl.google.com/linux/chrome/deb", "stable", "main",
               "https://dl.google.com/linux/linux_signing_key.pub", "EB4C1BFD4F042F6DDDCCEC917721F63BD38B4796"),
    "microsoft": ("https://packages.microsoft.com/repos/code", "stable", "main",
                  "https://packages.microsoft.com/keys/microsoft.asc", "BC528686B50D79E339D3721CEB3E94ADBE1229CF"),
    "anthropic": ("https://downloads.claude.ai/claude-desktop/apt/stable", "stable", "main",
                  "https://downloads.claude.ai/claude-desktop/key.asc", "31DDDE24DDFAB679F42D7BD2BAA929FF1A7ECACE"),
    "debian": ("https://deb.debian.org/debian", "forky", "main",
               "https://ftp-master.debian.org/keys/archive-key-13.asc", "04B54C3CDCA79751B16BC6B5225629DF75B188BD"),
}
# Los .deb oficiales que van en la raíz de Arch: repositorio y paquete.
DEBS = [("google", "google-chrome-stable"), ("microsoft", "code"), ("anthropic", "claude-desktop")]
# Lo que piden esos .deb (sus Depends, en nombres de Arch Linux ARM): libasound2 → alsa-lib, libgbm1 → mesa...
ARCH_PARA_DEBS = ["alsa-lib", "at-spi2-core", "cairo", "libcups", "curl", "dbus", "expat", "mesa", "glib2", "gtk3", "nspr",
                  "nss", "pango", "systemd-libs", "vulkan-icd-loader", "libx11", "libxcb", "libxcomposite", "libxdamage",
                  "libxext", "libxfixes", "libxkbcommon", "libxrandr", "libxkbfile", "libxtst", "libnotify", "libsecret",
                  "libdrm", "util-linux-libs", "libpipewire", "xdg-utils", "ttf-liberation", "ca-certificates"]
# Del contenedor de Debian: los programas y lo que hace falta para que pinten por software por Wayland.
DEBIAN_PAQUETES = ["blender", "obs-studio", "libgl1-mesa-dri", "libegl-mesa0", "fonts-dejavu-core", "libwayland-egl1",
                   "qt6-wayland", "fontconfig"]
# Lo que no se instala aunque se pida (lo de arrancar un sistema: el contenedor no arranca nada).
DEBIAN_NO = {"systemd", "systemd-sysv", "udev", "init-system-helpers", "dbus-system-bus-common", "dbus-daemon",
             "dbus-bin", "dbus", "dbus-user-session", "dbus-session-bus-common", "policykit-1", "polkitd"}
RAIZ_DEBIAN = "./opt/debian"


def _bajar(url, destino):
    destino = Path(destino)
    if destino.exists():
        return destino
    print("bajando", url, flush=True)
    tmp = destino.with_suffix(destino.suffix + ".part")
    peticion = urllib.request.Request(url, headers={"User-Agent": "dashos-caja/1"})
    with urllib.request.urlopen(peticion) as r, open(tmp, "wb") as f:
        while b := r.read(1 << 20):
            f.write(b)
    tmp.rename(destino)
    return destino


# --- Versiones de Debian (dpkg: época, versión, revisión; "~" va antes que nada) ---

def _orden(c):
    if c == "~":
        return -1
    if c.isdigit() or not c:
        return 0
    if c.isalpha():
        return ord(c)
    return ord(c) + 256


def _verrev(a, b):
    i = j = 0
    while i < len(a) or j < len(b):
        while (i < len(a) and not a[i].isdigit()) or (j < len(b) and not b[j].isdigit()):
            ac = _orden(a[i]) if i < len(a) else 0
            bc = _orden(b[j]) if j < len(b) else 0
            if ac != bc:
                return ac - bc
            i += 1
            j += 1
        while i < len(a) and a[i] == "0":
            i += 1
        while j < len(b) and b[j] == "0":
            j += 1
        dif = 0
        while i < len(a) and a[i].isdigit() and j < len(b) and b[j].isdigit():
            if not dif:
                dif = ord(a[i]) - ord(b[j])
            i += 1
            j += 1
        if i < len(a) and a[i].isdigit():
            return 1
        if j < len(b) and b[j].isdigit():
            return -1
        if dif:
            return dif
    return 0


def debcmp(a, b):
    """Compara dos versiones de Debian como dpkg: <0, 0 o >0."""
    def partes(v):
        e, _, resto = v.partition(":") if ":" in v else ("0", "", v)
        ver, _, rev = resto.rpartition("-") if "-" in resto else (resto, "", "0")
        return int(e or 0), ver, rev
    (ea, va, ra), (eb, vb, rb) = partes(a), partes(b)
    if ea != eb:
        return ea - eb
    return _verrev(va, vb) or _verrev(ra, rb)


# --- Repositorios apt ---

def _parrafos(texto):
    """Los párrafos de un índice de Debian (Packages, Release): diccionarios campo → valor (las líneas de continuación,
    juntas con saltos de línea)."""
    out, cur, campo = [], {}, None
    for l in texto.splitlines():
        if not l.strip():
            if cur:
                out.append(cur)
            cur, campo = {}, None
        elif l[0] in " \t" and campo:
            cur[campo] += "\n" + l.strip()
        else:
            campo, _, v = l.partition(":")
            cur[campo] = v.strip()
    if cur:
        out.append(cur)
    return out


class Repo:
    """Un repositorio apt de arm64 comprobado: la clave con su huella, el InRelease firmado por ella y el índice con su
    suma. `paquetes[nombre]` es el párrafo de la versión más nueva."""

    def __init__(self, nombre, cache):
        base, suite, comp, url_clave, huella = REPOS[nombre]
        self.nombre, self.base = nombre, base
        d = Path(cache) / "apt" / f"{nombre}-{suite}"
        d.mkdir(parents=True, exist_ok=True)
        self.dir = d
        clave = _bajar(url_clave, d / "clave.asc")
        inrelease = d / "InRelease"
        # El índice cambia: se baja otra vez si tiene más de un día.
        for f in [d / "InRelease", d / "Release"]:
            if f.exists() and time.time() - f.stat().st_mtime > 86400:
                for g in [*d.glob("InRelease*"), *d.glob("Release*"), *d.glob("Packages*")]:
                    g.unlink()
        # El InRelease (firmado en claro) o, si el repositorio no lo publica (el de Claude Desktop), el Release con su
        # firma aparte en Release.gpg.
        try:
            _bajar(f"{base}/dists/{suite}/InRelease", inrelease)
            firmado, firma = inrelease, None
        except urllib.error.HTTPError as e:
            if e.code != 404:
                raise
            firmado = _bajar(f"{base}/dists/{suite}/Release", d / "Release")
            firma = _bajar(f"{base}/dists/{suite}/Release.gpg", d / "Release.gpg")
        with tempfile.TemporaryDirectory() as gpg:
            entorno = dict(os.environ, GNUPGHOME=gpg)
            subprocess.run(["gpg", "-q", "--import", str(clave)], env=entorno, check=True, capture_output=True)
            orden = ["gpg", "--status-fd", "1", "--verify"] + ([str(firma)] if firma else []) + [str(firmado)]
            r = subprocess.run(orden, env=entorno, capture_output=True, text=True)
            # VALIDSIG <subclave> ... <clave principal>: la principal tiene que ser la fijada.
            validas = [l.split()[-1] for l in r.stdout.splitlines() if l.startswith("[GNUPG:] VALIDSIG")]
            if huella not in validas:
                firmado.unlink()
                raise SystemExit(f"{nombre}: el {firmado.name} no lo firma la clave {huella}:\n{r.stdout}{r.stderr}")
            if firma:
                claro = firmado.read_text()
            else:
                # Lo firmado, sin la firma (gpg --decrypt de un texto firmado en claro). Sale con 2 si alguna otra
                # firma es de una clave que no se importó (Debian firma con las de dos versiones): vale con la
                # VALIDSIG de arriba.
                claro = subprocess.run(["gpg", "-q", "--decrypt", str(inrelease)], env=entorno,
                                       capture_output=True).stdout.decode()
        release = _parrafos(claro)[0]
        sumas = {}
        for l in release.get("SHA256", "").splitlines():
            p = l.split()
            if len(p) == 3:
                sumas[p[2]] = (p[0], int(p[1]))
        texto = None
        for ext, abrir in ((".xz", lzma.decompress), (".gz", gzip.decompress), ("", lambda b: b)):
            ruta = f"{comp}/binary-arm64/Packages{ext}"
            if ruta not in sumas:
                continue
            f = _bajar(f"{base}/dists/{suite}/{ruta}", d / f"Packages{ext}")
            datos = f.read_bytes()
            if hashlib.sha256(datos).hexdigest() != sumas[ruta][0]:
                f.unlink()
                raise SystemExit(f"{nombre}: la suma de {ruta} no casa con la del InRelease firmado")
            texto = abrir(datos).decode("utf-8", "replace")
            break
        if texto is None:
            raise SystemExit(f"{nombre}: el InRelease no tiene índice de arm64")
        self.paquetes, self.da = {}, {}
        for p in _parrafos(texto):
            n = p.get("Package")
            if not n or p.get("Architecture") not in ("arm64", "all"):
                continue
            if n not in self.paquetes or debcmp(p["Version"], self.paquetes[n]["Version"]) > 0:
                self.paquetes[n] = p
        for n, p in self.paquetes.items():
            for x in p.get("Provides", "").split(","):
                x = x.split("(")[0].strip()
                if x:
                    self.da.setdefault(x, n)
        print(f"{nombre}: {len(self.paquetes)} paquetes de arm64, índice firmado por {huella}", flush=True)

    def deb(self, nombre):
        """Baja el .deb de `nombre` y comprueba su suma (la del índice, que da el InRelease firmado)."""
        p = self.paquetes[nombre]
        f = self.dir.parent / "debs" / Path(p["Filename"]).name
        f.parent.mkdir(exist_ok=True)
        _bajar(f"{self.base}/{p['Filename']}", f)
        if hashlib.sha256(f.read_bytes()).hexdigest() != p["SHA256"]:
            f.unlink()
            raise SystemExit(f"{self.nombre}: la suma de {f.name} no casa con la del índice: borrado, vuelve a probar")
        return f

    def resolver(self, quiero):
        """`quiero` y todo lo que piden (Depends y Pre-Depends; de "a | b", el primero que haya), sin `DEBIAN_NO`."""
        hecho, cola = [], list(quiero)
        visto = set()
        while cola:
            dep = cola.pop(0)
            elegido = None
            for alt in dep.split("|"):
                n = alt.split("(")[0].split(":")[0].strip()
                if n in visto:
                    elegido = n
                    break
                real = n if n in self.paquetes else self.da.get(n)
                if real:
                    elegido = real
                    break
            if elegido is None:
                raise SystemExit(f"{self.nombre}: nadie da {dep}")
            if elegido in visto or elegido in DEBIAN_NO:
                visto.add(elegido)
                continue
            visto.add(elegido)
            hecho.append(elegido)
            p = self.paquetes[elegido]
            for campo in ("Pre-Depends", "Depends"):
                cola.extend(d.strip() for d in p.get(campo, "").split(",") if d.strip())
        return hecho


def deb_datos(deb):
    """El `data.tar` de un .deb (un archivo `ar`): un tarfile abierto."""
    datos = Path(deb).read_bytes()
    if not datos.startswith(b"!<arch>\n"):
        raise SystemExit(f"{deb} no es un .deb")
    i = 8
    while i + 60 <= len(datos):
        cab = datos[i:i + 60]
        nombre = cab[:16].decode().strip().rstrip("/")
        tam = int(cab[48:58].decode().strip())
        cuerpo = datos[i + 60:i + 60 + tam]
        if nombre.startswith("data.tar"):
            if nombre.endswith(".zst"):
                cuerpo = subprocess.run(["zstd", "-dc"], input=cuerpo, capture_output=True, check=True).stdout
                return tarfile.open(fileobj=io.BytesIO(cuerpo))
            return tarfile.open(fileobj=io.BytesIO(cuerpo))
        i += 60 + tam + (tam & 1)
    raise SystemExit(f"{deb} no tiene data.tar")


# Las alternativas de Debian que hacen falta (las pone `update-alternatives` al instalar, y aquí no se ejecuta): enlace
# → destino, dentro del contenedor.
DEBIAN_ALTERNATIVAS = {
    "./usr/lib/aarch64-linux-gnu/libblas.so.3": "blas/libblas.so.3",
    "./usr/lib/aarch64-linux-gnu/liblapack.so.3": "lapack/liblapack.so.3",
}


def _nombre_debian(n):
    """La ruta dentro del contenedor, con /bin, /lib y /sbin en /usr (Debian los tiene unidos desde la 12)."""
    n = "./" + n.lstrip("./")
    for d in ("bin", "lib", "sbin"):
        if n == f"./{d}" or n.startswith(f"./{d}/"):
            return "./usr" + n[1:]
    return n


def hacer_tar(cache, salida):
    """Un tar con los programas de fuera de Arch, para meterlo en la raíz: los .deb oficiales (en su sitio) y el
    contenedor de Debian (en `RAIZ_DEBIAN`). Devuelve también un resumen de versiones."""
    cache = Path(cache)
    versiones = []
    tmp = Path(str(salida) + ".part")
    with tarfile.open(tmp, "w", format=tarfile.PAX_FORMAT) as sal:
        puestos = set()

        def meter(m, f, nombre):
            if nombre in puestos:
                return
            puestos.add(nombre)
            m.name = nombre
            m.uid = m.gid = 0
            m.uname = m.gname = "root"
            if m.islnk():
                ln = _nombre_debian(m.linkname)
                m.linkname = RAIZ_DEBIAN + ln[1:] if nombre.startswith(RAIZ_DEBIAN + "/") else ln
            sal.addfile(m, f)

        for repo, paquete in DEBS:
            r = Repo(repo, cache)
            deb = r.deb(paquete)
            versiones.append(f"{paquete} {r.paquetes[paquete]['Version']} ({repo})")
            with deb_datos(deb) as t:
                for m in t:
                    nombre = _nombre_debian(m.name).rstrip("/")
                    if nombre in (".", "./", "") or nombre.startswith("./etc/cron.daily"):
                        continue
                    meter(m, t.extractfile(m) if m.isreg() else None, nombre)
        # El contenedor de Debian.
        r = Repo("debian", cache)
        lista = r.resolver(DEBIAN_PAQUETES)
        print(f"debian: {len(lista)} paquetes para el contenedor", flush=True)
        for d in ("", "/usr", "/usr/bin", "/usr/lib", "/usr/sbin", "/etc", "/tmp", "/run", "/home", "/proc", "/sys",
                  "/dev", "/var", "/var/tmp", "/usr/local", "/usr/local/share", "/usr/local/share/dashos"):
            i = tarfile.TarInfo(RAIZ_DEBIAN + d)
            i.type, i.mode = tarfile.DIRTYPE, 0o1777 if d in ("/tmp", "/var/tmp") else 0o755
            meter(i, None, i.name)
        for d in ("bin", "lib", "sbin"):
            i = tarfile.TarInfo(f"{RAIZ_DEBIAN}/{d}")
            i.type, i.linkname, i.mode = tarfile.SYMTYPE, f"usr/{d}", 0o777
            meter(i, None, i.name)
        for n in lista:
            deb = r.deb(n)
            if n in ("blender", "obs-studio"):
                versiones.append(f"{n} {r.paquetes[n]['Version']} (Debian testing, contenedor)")
            with deb_datos(deb) as t:
                for m in t:
                    rel = _nombre_debian(m.name)
                    if rel in (".", "./"):
                        continue
                    meter(m, t.extractfile(m) if m.isreg() else None, RAIZ_DEBIAN + rel[1:].rstrip("/"))
        # Lo que `debian-caja` monta encima desde la caja (sus usuarios, la red, la hora): con la raíz de solo lectura,
        # bwrap necesita que el sitio exista.
        for f in ("/etc/passwd", "/etc/group", "/etc/resolv.conf", "/etc/hosts", "/etc/localtime", "/etc/machine-id"):
            i = tarfile.TarInfo(RAIZ_DEBIAN + f)
            i.mode = 0o644
            meter(i, io.BytesIO(b""), i.name)
        for enlace, destino in DEBIAN_ALTERNATIVAS.items():
            i = tarfile.TarInfo(RAIZ_DEBIAN + enlace[1:])
            i.type, i.linkname, i.mode = tarfile.SYMTYPE, destino, 0o777
            meter(i, None, i.name)
        # ld.so: con /etc/ld.so.conf.d de Debian y sin caché, busca en lo de serie de su glibc (las carpetas de
        # aarch64-linux-gnu); la caché la hace `debian-caja` la primera vez (ldconfig dentro del contenedor).
    tmp.rename(salida)
    (Path(str(salida) + ".versiones")).write_text("\n".join(versiones) + "\n")
    return versiones


def faltan(tar_raiz):
    """Las bibliotecas (DT_NEEDED) de los programas de fuera que no están en la imagen: en la raíz de Arch para los
    .deb, en el contenedor para lo de Debian. Lee el tar ya hecho; usa `readelf` del PC (lee ELF de aarch64)."""
    nombres_arch, nombres_deb = set(), set()
    elfs = []
    with tarfile.open(tar_raiz) as t:
        for m in t:
            base = m.name.rsplit("/", 1)[-1]
            deb = m.name.startswith(RAIZ_DEBIAN + "/")
            (nombres_deb if deb else nombres_arch).add(base)
            if m.isreg() and m.size > 64 and (m.name.startswith(("./opt/google/", "./usr/share/code/", "./usr/lib/claude-desktop/"))
                                               or (deb and "/usr/bin/" in m.name and base in ("blender", "obs"))):
                cab = t.extractfile(m).read(4)
                if cab == b"\x7fELF":
                    elfs.append(m.name)
    falta = {}
    print(f"bibliotecas: miro {len(elfs)} ELF de los programas de fuera", flush=True)
    if not elfs:
        return falta
    with tempfile.TemporaryDirectory() as d, tarfile.open(tar_raiz) as t:
        for nombre in elfs:
            m = t.getmember(nombre)
            f = Path(d) / "x"
            f.write_bytes(t.extractfile(m).read())
            r = subprocess.run(["readelf", "-d", str(f)], capture_output=True, text=True)
            hay = nombres_deb if nombre.startswith(RAIZ_DEBIAN + "/") else nombres_arch
            for so in re.findall(r"\(NEEDED\)\s+Shared library: \[([^\]]+)\]", r.stdout):
                if so not in hay:
                    falta.setdefault(so, []).append(nombre)
    return falta
