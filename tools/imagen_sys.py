#!/usr/bin/env python3
"""La imagen de `SYS:` (Paq-sistema; S8 "Dos niveles, como Silverblue", S14): el manifiesto firmado y el contenido de
cada fichero por su SHA-256, como lo lee `paq/src/sistema.rs`.

    imagen_sys.py publicar ARBOL REPO --version V --serie N [--cubre C ...] [--clave SEMILLA_HEX]
    imagen_sys.py clave [--clave SEMILLA_HEX]     la pública (el fichero de SYS:System/Keys)

`publicar` lee los cajones `--cubre` de ARBOL (de serie, todos los de su raíz menos los de la máquina y de la gente,
`FUERA`) y deja en REPO/<arquitectura>/:

- `system`: el manifiesto (`DASHOS-SYSTEM 1`: versión, arquitectura, serie, fecha y `Covers`; tras una línea en
  blanco, `D\\truta\\tmodo` y `F\\truta\\tmodo\\ttamaño\\tsha256`, cajón antes que lo de dentro);
- `system.sig`: su firma, Ed25519 sobre `DASHOS-SYSTEM-1`, un 0 y el manifiesto (`ed25519 <id> <firma>`);
- `objects/<sha256>.gz`: el contenido de cada fichero, con gzip (los que ya estén no se rehacen).

La clave es **de pruebas** si no se da otra: su semilla está aquí, a la vista, y no vale para nada más. No es la de
Paq (S6, S8: la clave de la imagen va fuera de la lista de claves de Paq). La de verdad de DashOS no está en el
repositorio: se da con `--clave` (o `DASHOS_CLAVE_SYS`), en hexadecimal.

Como módulo (`tools/disco_archivos.py`): `instalar(arbol, ...)` deja en el árbol del disco la imagen en uso
(`System/Manifest` y su firma) y la clave (`System/Keys/dashos`).

La arquitectura, la de la imagen: `aarch64-dashos`, o `x86_64-dashos` con DASHOS_ARQ=x86_64.
"""
import argparse
import gzip
import hashlib
import os
import stat
import sys

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives import serialization

ARQ = "x86_64-dashos" if os.environ.get("DASHOS_ARQ") == "x86_64" else "aarch64-dashos"
FORMATO = "DASHOS-SYSTEM 1"
ETIQUETA = b"DASHOS-SYSTEM-1"
# La semilla de la clave de pruebas de la imagen (no es la de Paq: `repo_paq.SEMILLA`).
SEMILLA_PRUEBAS = bytes(range(201, 233))
# Lo que nunca es de la imagen (lo mismo que `paq::sistema::FUERA`), y lo que solo está en los discos de las pruebas.
FUERA = ["State", "Estado", "Packages", "Paquetes", "Prefs", "Work", "Amiga", "Users", "Usuarios", "Home", "Perdidos"]
DE_PRUEBAS = ["Imagenes", "Pruebas", "DeCarla", "Escrito"]
# Lo pone Paq al preparar la imagen: no va en la lista.
MANIFIESTO = ("System/Manifest", "System/Manifest.sig")


def clave(semilla_hex=None):
    s = semilla_hex or os.environ.get("DASHOS_CLAVE_SYS")
    return Ed25519PrivateKey.from_private_bytes(bytes.fromhex(s) if s else SEMILLA_PRUEBAS)


def publica(k):
    return k.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)


def firmar(k, datos):
    pub = publica(k)
    return f"ed25519 {hashlib.sha256(pub).hexdigest()[:16]} {k.sign(ETIQUETA + b'\0' + datos).hex()}\n".encode()


def fichero_clave(k):
    return (f"# La clave que firma la imagen de SYS: (no es de Paq: no se cambia con paq keys).\n"
            f"Key: {publica(k).hex()}\n").encode()


def cubre_de_serie(arbol):
    return sorted(n for n in os.listdir(arbol)
                  if os.path.isdir(os.path.join(arbol, n)) and n not in FUERA and n not in DE_PRUEBAS)


def manifiesto(arbol, cubre, version, serie, fecha="2026-12-10"):
    """El manifiesto de la imagen hecha con los cajones `cubre` de `arbol`, y sus ficheros: [(sha256, ruta en disco)]."""
    lineas = []
    ficheros = []
    for c in cubre:
        base = os.path.join(arbol, c)
        for d, cajones, nombres in os.walk(base):
            cajones.sort()
            rel = os.path.relpath(d, arbol).replace(os.sep, "/")
            lineas.append(f"D\t{rel}\t{stat.S_IMODE(os.stat(d).st_mode) & 0o777:o}")
            for n in sorted(nombres):
                r = f"{rel}/{n}"
                if r in MANIFIESTO:
                    continue
                if "\t" in r or "\n" in r or ":" in r:
                    raise SystemExit(f"imagen_sys: {r}: un nombre que no puede ir en la imagen")
                p = os.path.join(d, n)
                if os.path.islink(p) or not os.path.isfile(p):
                    raise SystemExit(f"imagen_sys: {r}: solo ficheros y cajones")
                datos = open(p, "rb").read()
                h = hashlib.sha256(datos).hexdigest()
                lineas.append(f"F\t{r}\t{stat.S_IMODE(os.stat(p).st_mode) & 0o777:o}\t{len(datos)}\t{h}")
                ficheros.append((h, p))
    cabecera = (f"{FORMATO}\nVersion: {version}\nArchitecture: {ARQ}\nSerial: {serie}\nDate: {fecha}\n"
                f"Covers: {' '.join(cubre)}\n")
    return (cabecera + "\n" + "\n".join(lineas) + "\n").encode(), ficheros


def publicar(arbol, repo, version, serie, cubre=None, k=None):
    """Publica la imagen de `arbol` en `repo`. Devuelve (manifiesto, firma)."""
    k = k or clave()
    cubre = cubre or cubre_de_serie(arbol)
    texto, ficheros = manifiesto(arbol, cubre, version, serie)
    dir_ = os.path.join(repo, ARQ)
    os.makedirs(os.path.join(dir_, "objects"), exist_ok=True)
    for h, p in ficheros:
        o = os.path.join(dir_, "objects", f"{h}.gz")
        if not os.path.exists(o):
            with open(o, "wb") as f:
                f.write(gzip.compress(open(p, "rb").read(), mtime=0))
    sig = firmar(k, texto)
    with open(os.path.join(dir_, "system"), "wb") as f:
        f.write(texto)
    with open(os.path.join(dir_, "system.sig"), "wb") as f:
        f.write(sig)
    return texto, sig


def instalar(arbol, version, serie, cubre=None, k=None):
    """Deja en `arbol` (el de un disco) la imagen en uso: su manifiesto, su firma y la clave que firma las siguientes."""
    k = k or clave()
    cubre = cubre or cubre_de_serie(arbol)
    os.makedirs(os.path.join(arbol, "System", "Keys"), exist_ok=True)
    with open(os.path.join(arbol, "System", "Keys", "dashos"), "wb") as f:
        f.write(fichero_clave(k))
    texto, _ = manifiesto(arbol, cubre, version, serie)
    with open(os.path.join(arbol, *MANIFIESTO[0].split("/")), "wb") as f:
        f.write(texto)
    with open(os.path.join(arbol, *MANIFIESTO[1].split("/")), "wb") as f:
        f.write(firmar(k, texto))
    return cubre


def main():
    a = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    s = a.add_subparsers(dest="que", required=True)
    p = s.add_parser("publicar")
    p.add_argument("arbol")
    p.add_argument("repo")
    p.add_argument("--version", required=True)
    p.add_argument("--serie", type=int, required=True)
    p.add_argument("--cubre", nargs="*")
    p.add_argument("--clave")
    c = s.add_parser("clave")
    c.add_argument("--clave")
    x = a.parse_args()
    if x.que == "publicar":
        texto, _ = publicar(x.arbol, x.repo, x.version, x.serie, x.cubre, clave(x.clave))
        print(f"imagen {x.version} (serie {x.serie}): {texto.count(b'\nF\t')} ficheros, en {x.repo}/{ARQ}")
    else:
        sys.stdout.buffer.write(fichero_clave(clave(x.clave)))


if __name__ == "__main__":
    main()
