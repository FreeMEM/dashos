#!/usr/bin/env python3
# This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
#
# Compara la ABI de relibc (las cabeceras del sysroot de posix/) con la del crate `libc` para musl, que es la que usa el
# std de Rust para musl (docs/RUST_STD_LOOP.md). Lo que se compara está en lista.txt: tamaños, desplazamientos y
# constantes. No ejecuta nada: cada lado se compila a un objeto con los valores en una tabla, y se leen del ELF.
#
#   posix/rust/abi/abi.py <arch> <sysroot> <dir-de-trabajo>
#
# Sale con 1 si algo difiere (lo que falta en un lado solo se dice). Lo que difiere y se arregla en posix/rust/compat.c
# se apunta en arreglado.txt (una línea por entrada, como en lista.txt) y no cuenta.
import os
import re
import struct
import subprocess
import sys

FALTA = -0x7FFF_FFFF_FFFF_0001

CABECERAS = """stdio.h stdlib.h string.h unistd.h fcntl.h errno.h time.h sys/time.h sys/stat.h sys/types.h dirent.h
sys/socket.h netinet/in.h netinet/tcp.h arpa/inet.h sys/un.h netdb.h poll.h sys/epoll.h signal.h pthread.h spawn.h
sched.h sys/utsname.h sys/resource.h termios.h sys/ioctl.h sys/mman.h sys/wait.h dlfcn.h sys/uio.h sys/auxv.h
sys/random.h sys/syscall.h sys/file.h linux/futex.h sys/memfd.h limits.h pwd.h""".split()


def leer_lista(camino):
    entradas = []
    for linea in open(camino, encoding="utf-8"):
        linea = linea.strip()
        if not linea or linea.startswith("#"):
            continue
        clase, resto = linea.split(" ", 1)
        partes = [p.strip() for p in resto.split("|")]
        entradas.append((clase, partes, linea))
    return entradas


def expr_c(clase, p):
    if clase == "size":
        return f"(long long)sizeof({p[0]})"
    if clase == "off":
        return f"(long long)offsetof({p[0]}, {p[2]})"
    return f"\n#ifdef {p[0]}\n(long long)({p[0]})\n#else\n{FALTA}LL\n#endif\n"


def expr_rust(clase, p):
    if clase == "size":
        return f"core::mem::size_of::<libc::{p[1]}>() as i64"
    if clase == "off":
        return f"core::mem::offset_of!(libc::{p[1]}, {p[2]}) as i64"
    return f"libc::{p[0]} as i64"


def fuente_c(entradas, quitar):
    """El fuente y, por cada línea, la entrada a la que pertenece."""
    s = ["#define _GNU_SOURCE 1", "#include <stddef.h>"]
    for h in CABECERAS:
        s += [f"#if __has_include(<{h}>)", f"#include <{h}>", "#endif"]
    s.append("const long long abi_valores[] = {")
    mapa = {}
    for i, (clase, p, _) in enumerate(entradas):
        trozo = (f"{FALTA}LL" if i in quitar else expr_c(clase, p)).strip("\n").split("\n")
        trozo.append(",")
        for l in trozo:
            s.append(l)
            mapa[len(s)] = i
    s.append("};")
    return "\n".join(s) + "\n", mapa


def fuente_rust(entradas, quitar):
    s = ["#![no_std]", "#[no_mangle]", f"pub static abi_valores: [i64; {len(entradas)}] = ["]
    for i, (clase, p, _) in enumerate(entradas):
        s.append((f"{FALTA}" if i in quitar else expr_rust(clase, p)) + ",")
    s.append("];")
    s.append("#[panic_handler] fn p(_: &core::panic::PanicInfo) -> ! { loop {} }")
    return "\n".join(s) + "\n"


def leer_tabla(objeto, n):
    """La tabla `abi_valores` de un ELF reubicable de 64 bits, little-endian."""
    d = open(objeto, "rb").read()
    assert d[:4] == b"\x7fELF" and d[4] == 2 and d[5] == 1
    shoff, = struct.unpack_from("<Q", d, 0x28)
    shentsize, shnum, shstrndx = struct.unpack_from("<HHH", d, 0x3A)
    secs = [struct.unpack_from("<IIQQQQIIQQ", d, shoff + i * shentsize) for i in range(shnum)]
    for s in secs:
        if s[1] != 2:  # SHT_SYMTAB
            continue
        strtab = secs[s[6]]
        for j in range(s[5] // 24):
            nombre_off, info, other, shndx, valor, tam = struct.unpack_from("<IBBHQQ", d, s[4] + j * 24)
            ini = strtab[4] + nombre_off
            nombre = d[ini:d.index(b"\0", ini)].decode()
            if nombre == "abi_valores":
                sec = secs[shndx]
                return list(struct.unpack_from(f"<{n}q", d, sec[4] + valor))
    raise SystemExit(f"{objeto}: sin abi_valores")


def compilar_c(entradas, arch, sysroot, trabajo):
    quitar = set()
    recurso = subprocess.run(["clang", "-print-resource-dir"], capture_output=True, text=True).stdout.strip()
    while True:
        fuente = os.path.join(trabajo, "abi.c")
        texto, mapa = fuente_c(entradas, quitar)
        open(fuente, "w").write(texto)
        r = subprocess.run(["clang", f"--target={arch}-unknown-linux-gnu", "-nostdinc", "-isystem",
                            os.path.join(sysroot, "include"), "-isystem", os.path.join(recurso, "include"), "-O1",
                            "-c", fuente, "-o", os.path.join(trabajo, "abi_c.o"), "-ferror-limit=0", "-w"],
                           capture_output=True, text=True)
        if r.returncode == 0:
            return leer_tabla(os.path.join(trabajo, "abi_c.o"), len(entradas)), quitar
        nuevas = {mapa[int(m.group(1))] for m in re.finditer(r"abi\.c:(\d+):\d+: error", r.stderr)
                  if int(m.group(1)) in mapa}
        if not nuevas - quitar:
            raise SystemExit("C: no compila\n" + r.stderr[-3000:])
        quitar |= nuevas


def compilar_rust(entradas, arch, trabajo):
    quitar = set()
    cr = os.path.join(trabajo, "rust")
    os.makedirs(os.path.join(cr, "src"), exist_ok=True)
    open(os.path.join(cr, "Cargo.toml"), "w").write(
        '[package]\nname = "abi"\nversion = "0.0.0"\nedition = "2021"\n[lib]\npath = "src/lib.rs"\n'
        '[dependencies]\nlibc = { version = "0.2", default-features = false }\n[workspace]\n')
    destino = f"{arch}-unknown-linux-musl"
    while True:
        open(os.path.join(cr, "src/lib.rs"), "w").write(fuente_rust(entradas, quitar))
        r = subprocess.run(["cargo", "rustc", "-q", "--offline", "--release", "--target", destino, "--", "--emit",
                            f"obj={os.path.join(trabajo, 'abi_rust.o')}"], cwd=cr, capture_output=True, text=True)
        if r.returncode == 0:
            return leer_tabla(os.path.join(trabajo, "abi_rust.o"), len(entradas)), quitar
        nuevas = {int(m.group(1)) - 4 for m in re.finditer(r"src/lib\.rs:(\d+):\d+", r.stderr)}
        if not nuevas - quitar:
            raise SystemExit("Rust: no compila\n" + r.stderr[-3000:])
        quitar |= nuevas


def main():
    arch, sysroot, trabajo = sys.argv[1], os.path.abspath(sys.argv[2]), os.path.abspath(sys.argv[3])
    os.makedirs(trabajo, exist_ok=True)
    aqui = os.path.dirname(os.path.abspath(__file__))
    entradas = leer_lista(os.path.join(aqui, "lista.txt"))
    arreglado = set()
    camino = os.path.join(aqui, "arreglado.txt")
    if os.path.exists(camino):
        for l in open(camino, encoding="utf-8"):
            l = l.strip()
            if l and not l.startswith("#"):
                arreglado.add(" ".join(l.split()[:]))
    c, _ = compilar_c(entradas, arch, sysroot, trabajo)
    r, _ = compilar_rust(entradas, arch, trabajo)
    mal = 0
    for (clase, p, linea), vc, vr in zip(entradas, c, r):
        if vc == vr:
            continue
        nc = "falta" if vc == FALTA else str(vc)
        nr = "falta" if vr == FALTA else str(vr)
        if vr == FALTA:
            continue  # std no lo puede usar
        marca = "arreglado" if linea in arreglado else ("FALTA EN relibc" if vc == FALTA else "DIFIERE")
        if marca == "DIFIERE":
            mal += 1
        print(f"{arch}: {marca:16} {linea:60} relibc={nc} musl={nr}")
    print(f"{arch}: {len(entradas)} entradas, {mal} difieren sin arreglar")
    sys.exit(1 if mal else 0)


if __name__ == "__main__":
    main()
