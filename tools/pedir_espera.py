#!/usr/bin/env python3
"""Quien pide algo a otro programa por un canal espera sitio en su cola, con un plazo, y nunca se esperan dos entre sí
(docs/bitacoras/cola-llena.md). Lo que mira, con tools/pedir_espera.txt al lado:

1. Todos los usos de `canal_escribir`. Con la cola llena el mensaje no sale: quien pide algo tiene que esperar sitio
   (`canal_pedir`). Los que hacen bien en no esperar están en la lista, con su motivo.
2. Todas las esperas (`canal_pedir` y los bucles propios), con el servicio al que esperan. Con ellas hace el mapa de quién
   espera a quién y busca vueltas: si A espera a B y B espera a A, se pueden quedar parados los dos.

    tools/pedir_espera.py            termina con error y dice dónde, si algo no está en la lista, sobra, o hay una vuelta
    tools/pedir_espera.py --mapa     quién espera a quién
"""
import collections
import pathlib
import re
import subprocess
import sys

RAIZ = pathlib.Path(__file__).resolve().parent.parent
LISTA = RAIZ / "tools/pedir_espera.txt"
DONDE = ["usuario/*.rs", "ordenes/*.rs", "kit-c/*.rs", "posix/*.rs", "caja/pegamento/*.rs"]
PIDE = r"(?:canal_pedir|canal_pedir_plazo|sonido_cliente::pedir)"


def usos(ficheros, nombre):
    """Cada uso de la función `nombre` (una expresión): (fichero, línea, por qué llave, el texto de la línea)."""
    for f, s in ficheros.items():
        for m in re.finditer(rf"\b{nombre}\s*\(", s):
            linea = s[s.rfind("\n", 0, m.start()) + 1 : (s + "\n").find("\n", m.start())]
            if linea.lstrip().startswith("//") or re.search(r"\bfn\s+\w+\s*[(<]", linea[: linea.find(m[0]) + len(m[0])]):
                continue
            # El primer argumento, hasta su coma.
            i, dentro = m.end(), 0
            while s[i] != "," or dentro:
                dentro += (s[i] in "([{") - (s[i] in ")]}")
                i += 1
            yield f, s.count("\n", 0, m.start()) + 1, " ".join(s[m.end() : i].split()), linea.strip()


def lista():
    """La lista: los servicios (qué programas atienden cada uno), los nombres de llave que siempre son el mismo servicio, las
    excepciones y las esperas de cada fichero."""
    atienden, nombres, fuera, esperas, bucles, motivo = {}, {}, {}, {}, {}, None
    for n, linea in enumerate(LISTA.read_text(encoding="utf8").splitlines(), 1):
        if not linea or linea.startswith("#"):
            continue
        if linea.startswith("["):
            motivo = linea.strip("[]").split(":")[0]
            continue
        a, _, b = linea.partition("  ")
        if motivo is None or not b:
            raise SystemExit(f"MAL: {LISTA.name}:{n}: no se entiende")
        if motivo == "atienden":
            atienden[a] = b.split()
            continue
        if motivo == "nombres":
            nombres.update((x, a) for x in b.split())
            continue
        for x in b.split(" ; "):
            llave, igual, servicio = x.strip().partition(" = ")
            m = re.fullmatch(r"(.+) x(\d+)", llave)
            llave, veces = (m[1], int(m[2])) if m else (llave, None)
            if igual:
                (esperas if motivo == "esperan" else bucles)[a, llave] = servicio
            if motivo != "esperan":
                if (a, llave) in fuera:
                    raise SystemExit(f"MAL: {LISTA.name}:{n}: {a} {llave} está dos veces")
                fuera[a, llave] = veces
                if motivo == "ya esperan con su propio bucle" and not igual:
                    raise SystemExit(f"MAL: {LISTA.name}:{n}: {a} {llave}: falta a quién espera")
    return atienden, nombres, fuera, esperas, bucles


def programas(ficheros):
    """Los ficheros de cada programa: el suyo, los que trae con `#[path]` y los de la biblioteca `dashos` que nombra."""
    trae = {}
    for f, s in ficheros.items():
        d = pathlib.PurePosixPath(f).parent
        v = {str(pathlib.Path(d, x)) for x in re.findall(r'(?:#\[path = |\binclude!\()"([^"]+\.rs)"', s)}
        if not f.startswith("posix/"):
            v |= {f"usuario/src/{x}.rs" for x in re.findall(r"\b(?:dashos|crate)::(\w+)", s)}
            v |= {f"usuario/src/{x}.rs" for grupo in re.findall(r"\b(?:dashos|crate)::\{(.*?)\};", s, re.S) for x in re.findall(r"\w+", grupo)}
        trae[f] = {str((RAIZ / x).resolve().relative_to(RAIZ)) for x in v} & set(ficheros)
    fuera = collections.defaultdict(set)
    for f in ficheros:
        if "/bin/" in f:
            nombre = pathlib.PurePosixPath(f).stem.replace("_", "-")
        else:
            nombre = next((n for d, n in (("ordenes/", "órdenes"), ("kit-c/", "programas de kit-c"), ("posix/", "programas de POSIX"), ("caja/", "caja-amiga")) if f.startswith(d)), None)
        if nombre is None:
            continue
        cola = [f]
        while cola:
            g = cola.pop()
            if g not in fuera[nombre]:
                fuera[nombre].add(g)
                cola += trae[g]
    return fuera


def vueltas(mapa):
    """Los caminos que vuelven a su principio, uno por conjunto de programas."""
    vistas = {}

    def sigue(camino):
        for b in sorted(mapa.get(camino[-1], {})):
            if b == camino[0]:
                vistas.setdefault(frozenset(camino), camino + [b])
            elif b not in camino and b > camino[0]:
                sigue(camino + [b])

    for a in sorted(mapa):
        sigue([a])
    return list(vistas.values())


def main():
    nombres_f = subprocess.run(["git", "ls-files", "--", *DONDE], cwd=RAIZ, capture_output=True, text=True, check=True).stdout.split()
    ficheros = {f: (RAIZ / f).read_text(encoding="utf8") for f in nombres_f if (RAIZ / f).exists()}
    atienden, nombres, fuera, esperas, bucles = lista()
    mal = []

    # 1. Los que no esperan.
    hay = collections.defaultdict(list)
    for f, n, llave, texto in usos(ficheros, "canal_escribir"):
        hay[f, llave].append((n, texto))
    for (f, llave), v in hay.items():
        if (f, llave) not in fuera:
            mal += [f"{f}:{n}: escribe sin esperar sitio. Si pide algo, `canal_pedir`; si hace bien, a {LISTA.name}: {t[:90]}" for n, t in v]
        elif fuera[f, llave] not in (None, len(v)):
            mal.append(f"{f}: por `{llave}` escribe {len(v)} veces (líneas {', '.join(str(n) for n, _ in v)}); la lista dice {fuera[f, llave]}")
    mal += [f"{f}: `{llave}` está en la lista y ya no escribe" for f, llave in fuera if (f, llave) not in hay]

    # 2. Quién espera a quién.
    pide = collections.defaultdict(list)
    for f, n, llave, texto in usos(ficheros, PIDE):
        if f != "usuario/src/lib.rs":
            pide[f, llave].append(n)
    a_quien = [(k, s) for k, s in bucles.items()]
    for (f, llave), v in pide.items():
        servicio = esperas.get((f, llave)) or nombres.get(llave.split("::")[-1].removesuffix("()"))
        if servicio is None:
            mal.append(f"{f}:{v[0]}: espera por `{llave}` y la lista no dice a quién")
        else:
            a_quien.append(((f, llave), servicio))
    mal += [f"{f}: `{llave}` está en las esperas y ya no espera" for f, llave in esperas if (f, llave) not in pide]
    mapa = collections.defaultdict(lambda: collections.defaultdict(set))
    suyos = programas(ficheros)
    for (f, llave), servicio in a_quien:
        servicio, _, aparte = servicio.partition(" (")
        if servicio not in atienden:
            mal.append(f"{f}: `{llave}`: no se sabe quién atiende \"{servicio}\"")
        salvo = re.match(r"salvo ([\w-]+)", aparte)
        if aparte and not salvo:
            # En un hilo aparte: el que atiende el canal del programa no se para.
            continue
        for p, sus in suyos.items():
            if f in sus and not (salvo and salvo[1] == p):
                for q in atienden.get(servicio, []):
                    mapa[p][q].add(f"{f} {llave}")
    if "--mapa" in sys.argv:
        for p in sorted(mapa):
            print(f"{p}: {', '.join(sorted(mapa[p]))}")
        return 0
    for v in vueltas(mapa):
        mal.append("se pueden esperar entre sí: " + " -> ".join(v) + "".join(f"\n    {a} -> {b}: {', '.join(sorted(mapa[a][b]))}" for a, b in zip(v, v[1:])))
    if mal:
        print("MAL: los canales (docs/bitacoras/cola-llena.md):")
        print("\n".join(mal))
    return 1 if mal else 0


if __name__ == "__main__":
    sys.exit(main())
