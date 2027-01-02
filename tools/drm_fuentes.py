#!/usr/bin/env python3
"""Gráficas nativas (docs/GPU_NATIVA_LOOP.md): copia al repositorio los ficheros de FreeBSD, drm-kmod y Linux que
compila `drm/` (los que dice `make -C drm deps`), y apunta de dónde salen.

    tools/drm_fuentes.py FREEBSD_SRC DRMKMOD LINUX

- FREEBSD_SRC: un clon de freebsd-src (con `sys/`; vale uno disperso). Va a `third_party/freebsd/`.
- DRMKMOD: un clon de github.com/freebsd/drm-kmod. Va a `third_party/drm-kmod/`.
- LINUX: el árbol de Linux de la versión del núcleo de DRM de drm-kmod (hoy 6.14). Va a `gpl/linux/`: solo lo GPL que
  pide v3d y las cabeceras que no trae drm-kmod.

Borra antes lo que hubiera en esos tres sitios (solo los ficheros que copió la vez anterior, de la lista ORIGEN) y
aplica después los parches de `drm/parches/<destino>/*.patch` (los de Linux, GPL, en `gpl/parches/linux/`). Para añadir un fichero a la compilación: ponerlo en
`drm/Makefile` y volver a pasar este guion con los mismos árboles.
"""
import glob
import os
import shutil
import subprocess
import sys
import tempfile

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# Lo que no sale de las dependencias de la compilación, pero hace falta: los generadores de cabeceras y sus entradas,
# y las licencias.
EXTRA = {
    "freebsd": ["COPYRIGHT", "sys/tools/makeobjops.awk", "sys/tools/vnode_if.awk", "sys/kern/vnode_if.src",
                "sys/kern/device_if.m", "sys/kern/bus_if.m", "sys/dev/pci/pci_if.m", "sys/dev/pci/pcib_if.m",
                "sys/dev/pci/pci_iov_if.m", "sys/dev/backlight/backlight_if.m", "sys/dev/fb/fb_if.m"],
    "drm-kmod": ["README.md"],
    "linux": ["COPYING", "LICENSES/preferred/GPL-2.0", "LICENSES/preferred/MIT",
              "LICENSES/exceptions/Linux-syscall-note"],
}


# De Linux solo se toma esto (lo demás lo dan drm-kmod, la LinuxKPI o drm/incluir): así no se cuela ninguna cabecera
# GPL de Linux por un include. drm.h no: v3d_drm.h tiene que usar el de drm-kmod.
LINUX_PERMITIDOS = ["Makefile", "drivers/gpu/drm/v3d/*", "drivers/gpu/drm/drm_gem_shmem_helper.c",
                    "include/drm/drm_gem_shmem_helper.h", "include/uapi/drm/v3d_drm.h"]


def git_commit(d):
    try:
        return subprocess.check_output(["git", "-C", d, "log", "-1", "--format=%H %cs"], text=True).strip()
    except subprocess.CalledProcessError:
        return "(sin git)"


def main():
    if len(sys.argv) != 4:
        raise SystemExit(__doc__)
    freebsd, drmkmod, linux_entero = (os.path.abspath(a) for a in sys.argv[1:])
    linux = tempfile.mkdtemp(prefix="drm-linux-")
    for patron in LINUX_PERMITIDOS + EXTRA["linux"]:
        for f in glob.glob(os.path.join(linux_entero, patron)):
            d = os.path.join(linux, os.path.relpath(f, linux_entero))
            os.makedirs(os.path.dirname(d), exist_ok=True)
            shutil.copy2(f, d)
    arboles = {
        "freebsd": (freebsd, os.path.join(RAIZ, "third_party/freebsd"), git_commit(freebsd)),
        "drm-kmod": (drmkmod, os.path.join(RAIZ, "third_party/drm-kmod"), git_commit(drmkmod)),
        "linux": (linux, os.path.join(RAIZ, "gpl/linux"), open(os.path.join(linux, "Makefile")).read()),
    }
    v = {k: "" for k in ("VERSION", "PATCHLEVEL", "SUBLEVEL")}
    for linea in arboles["linux"][2].splitlines()[:6]:
        clave, _, valor = linea.partition(" = ")
        if clave in v:
            v[clave] = valor.strip()
    arboles["linux"] = (linux, arboles["linux"][1], "Linux %s.%s.%s" % (v["VERSION"], v["PATCHLEVEL"], v["SUBLEVEL"]))

    # Con su propio directorio de objetos: los enlaces y cabeceras generadas de drm/target apuntan a los árboles copiados.
    with tempfile.TemporaryDirectory() as obj:
        salida = subprocess.check_output(
            ["make", "-s", "-C", os.path.join(RAIZ, "drm"), "deps", "FREEBSD=" + os.path.join(freebsd, "sys"),
             "DRMKMOD=" + drmkmod, "LINUXGPL=" + linux, "OBJ=" + obj], text=True)
    usados = {k: set(EXTRA[k]) for k in arboles}
    for ruta in salida.split():
        for k, (origen, _, _) in arboles.items():
            if ruta.startswith(origen + "/"):
                usados[k].add(os.path.relpath(ruta, origen))
                break
        else:
            raise SystemExit("fuera de los tres árboles: " + ruta)

    for k, (origen, destino, version) in arboles.items():
        lista = os.path.join(destino, "ORIGEN")
        if os.path.exists(lista):
            for linea in open(lista):
                if linea.startswith("fichero "):
                    viejo = os.path.join(destino, linea.split(" ", 1)[1].strip())
                    if os.path.isfile(viejo):
                        os.remove(viejo)
        for rel in sorted(usados[k]):
            d = os.path.join(destino, rel)
            os.makedirs(os.path.dirname(d), exist_ok=True)
            shutil.copy2(os.path.join(origen, rel), d)
        with open(lista, "w") as f:
            f.write("# Copiado por tools/drm_fuentes.py (docs/GPU_NATIVA_LOOP.md). No se cambia a mano: los cambios van\n")
            f.write("# en %s y este guion los aplica.\n" % ("gpl/parches/linux/" if k == "linux" else "drm/parches/%s/" % k))
            f.write("origen %s\n" % version)
            for rel in sorted(usados[k]):
                f.write("fichero %s\n" % rel)
        # Los parches de lo GPL son GPL: van en gpl/parches/linux; los demás, en drm/parches/<destino>.
        parches = os.path.join(RAIZ, "gpl/parches" if k == "linux" else "drm/parches", k)
        if os.path.isdir(parches):
            for p in sorted(os.listdir(parches)):
                if p.endswith(".patch"):
                    subprocess.check_call(["patch", "-p1", "-s", "-d", destino, "-i", os.path.join(parches, p)])
        print("%s: %d ficheros (%s)" % (os.path.relpath(destino, RAIZ), len(usados[k]), version))
    shutil.rmtree(linux)


if __name__ == "__main__":
    main()
