#!/usr/bin/env python3
"""Disco de prueba del NVMe (U6d, FS1): 8 MB.

- Primer MB: lo de la prueba del servicio de disco (U6f): un texto y la firma 0x55AA en el sector 0, otro texto en
  el 1. El cliente de U6f escribe el sector 2. En el sector 0, además, la tabla de particiones (MBR, A14): una sola
  partición, la de DashOS (tipo 0x7F), desde el MB 1 hasta el final.
- Desde el MB 1: un RedoxFS hecho con `dashfs-ar` a partir de una carpeta con LEEME.txt, Pruebas/grande.txt (las líneas
  "línea 0", "línea 1"..., unos 300 KB, para que pase por varios registros de 128 KB) y Prefs/fuente. Y un volumen
  cifrado, "Ana", con la contraseña "clave de Ana" (FS10), hecho con `dashfs-volume`, que está al lado de
  `dashfs-ar`; con Argon2 barato, para que abrirlo en QEMU no tarde. Y `Imagenes/disquete.adf`, el ADF de la
  prueba de S20 (`kernel/pruebas/disquete.adf.gz`, hecho con `tools/adf_oraculo.py --disquete`). Y `Pruebas/Privado/nota.txt`,
  solo para su dueño (cajón 0700, fichero 0600), para la prueba de permisos de R6 (`docs/REVISION_LOOP.md`).
- Todo, raíces incluidas (la del disco y la de "Ana"), es del usuario 1000, grupo 1000 (`duenos`, en
  archivos/herramientas, y `DASHFS_DUENO` para "Ana"): `dashfs-ar` copiaría el dueño de Linux, que cambia de un
  PC a otro.

Uso: disco_archivos.py SALIDA DASHFS_AR
     disco_archivos.py --sin-cuentas SALIDA DASHFS_AR
     disco_archivos.py --comprobar DISCO VER
     disco_archivos.py --comprobar-adelanto DISCO VER

Con --sin-cuentas (rama cuentas-2, `make arranque-virt-cuentas`), el mismo disco sin `State/Accounts/usuarios` ni
`grupos` (el cajón, sí, de `sesiones`): un primer arranque, en el que nadie puede entrar hasta crear la primera cuenta.

Con --comprobar, tras la prueba en QEMU, mira con `ver` (archivos/herramientas) que el disco tiene lo que escribió
el cliente `ficheros` (FS4) y nada más: lo escrito por DashOS está de verdad en el disco. Y que el comprobador (FS8)
no encuentra nada roto en él. Y que lo que DashOS escribió en el volumen cifrado no está en claro en el disco (FS10).
"""
import gzip
import os
import re
import struct
import subprocess
import time
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fondos_prueba  # noqa: E402
import repo_paq  # noqa: E402
import iconos_amiga_prueba  # noqa: E402

# Los programas del disco son de la arquitectura de la imagen: de ARM, o de x86-64 con DASHOS_ARQ=x86_64 (`make
# x86-uso`).
DESTINO = "x86_64-unknown-none" if os.environ.get("DASHOS_ARQ") == "x86_64" else "aarch64-unknown-none-softfloat"
# S44, parte 1 (lo decidió el usuario, 2026-12-04): con DASHOS_DISCO=uso, el disco de las imágenes de usar, sin lo que
# solo sirve a las pruebas (ficheros de muestra, cosas rotas a propósito, lo de la otra usuaria, el daño de A10). Las
# pruebas siguen con el disco entero. `USO_FUERA` es lo que no puede estar en él (lo mira `--comprobar-uso`).
USO = os.environ.get("DASHOS_DISCO") == "uso"
USO_FUERA = ["Work/Repos/", "LEEME.txt", "Imagenes/", "DeCarla/", "Pruebas/", "Wallpapers/rota.png", "Wallpapers/enorme.png", "S/Prueba-Shell",
             "Prefs/Env-Archive/Desktop/control-center", "Locale/Catalogs/español/rota.catalog",
             "Locale/Catalogs/español/ajena.catalog", "Packages/Paq/Almacen/letras/", "Packages/Paq/Cerrojo",
             "State/Services/caja-amiga/C/viejo", "State/Services/caja-amiga/C/saludo",
             "State/Services/caja-amiga/Discos/", "State/Services/caja-amiga/Libs/",
             "State/Services/caja-amiga/datos.txt",
             "State/Services/caja-amiga/Iconos/", "State/Services/caja-amiga/Iconos.info",
             *[f"Programs/{n}" for n in ("hola", "pide", "guarda", "avisa", "espera", "cambio", "ram", "panel")]]
# U2: un programa en el disco, para que `sesiones` lo lance desde ahí (el mismo `hola` que se construye).
HOLA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "usuario", "target", DESTINO, "release", "hola")
# Y `pide`: lanzado desde el disco, nace con su canal con `sesiones` y repite la prueba de U4 con su número nuevo.
PIDE = os.path.join(os.path.dirname(HOLA), "pide")
# La prueba de la consola de kit-c (`dash_con_*`, kit-c/pruebas/consola.c): un programa de C sin relibc que el Shell
# lanza como `SYS:Programs/kit-consola`. La deja `make kit-c`; solo de ARM, como kit-c.
KIT_CONSOLA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "build", "kit-consola")
CON_KIT_CONSOLA = DESTINO.startswith("aarch64") and os.path.exists(KIT_CONSOLA)
# POSIX nativo (docs/POSIX_LOOP.md): un programa de C con relibc, `C:posix-ficheros`, que ejecuta el guion del Shell.
# Solo con DASHOS_POSIX=1 (`make arranque-virt`), y el disco crece 8 MB (R6: la ventana de egui ocupa casi 6): así queda al menos el mismo sitio libre para
# las pruebas que lo llenan, y el disco de `arranque-virt-arch` (que va en una partición de 7 MB) no cambia. Lo saca
# `make -C posix`; sin él, el guion lo salta.
POSIX_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "posix", "target",
                         "x86_64" if DESTINO.startswith("x86_64") else "aarch64")
POSIX_FICHEROS = os.path.join(POSIX_DIR, "ficheros")
# Los programas que van a `C:` (posix-ficheros, posix-red), de `make -C posix`.
# Y el de Rust con std (R3 de docs/RUST_STD_LOOP.md), `posix-rust`, con `ficheros` y `red`: en `SYS:Programs`, para que
# salga en el lanzador de la barra (R4; sin argumentos hace su prueba de lanzado sin Shell); y la ventana de egui (R6),
# `C:rust-ventana`, que abre una ventana en el escritorio por Wayland.
POSIX_PROGRAMAS = [("posix-ficheros", POSIX_FICHEROS), ("posix-red", os.path.join(POSIX_DIR, "red")),
                   ("posix-rust", os.path.join(POSIX_DIR, "posix-rust")),
                   ("rust-ventana", os.path.join(POSIX_DIR, "rust-ventana"))]
# Los que no van a `C:`.
POSIX_CAJON = {"posix-rust": "Programs"}
# R7 (docs/RUST_STD_LOOP.md): programas grandes compilados aparte (WordCraft, posix/wordcraft/hacer.sh), que no van de
# serie. Con DASHOS_PROGRAMAS="WordCraft=/ruta/wordcraft,Otro=/ruta", van a `Programs/` con ese nombre (salen en el
# lanzador) y el disco crece lo que miden y 8 MB más, para lo que guarden. Solo en el disco de usar.
PROGRAMAS_MAS = [tuple(p.split("=", 1)) for p in os.environ.get("DASHOS_PROGRAMAS", "").split(",") if "=" in p]
# Lo que crece el disco por POSIX.
POSIX_CRECE = 8 << 20
# U6: `cambio`, la prueba del cambio rápido de usuario (lo lanza `guardian`, como Ana y como Carla).
CAMBIO = os.path.join(os.path.dirname(HOLA), "cambio")
# `RAM:` en memoria: `ram`, su prueba (la lanza `guardian`, como Ana y como Carla).
RAM = os.path.join(os.path.dirname(HOLA), "ram")
# S10: un programa del disco que avisa (lo lanza la barra).
AVISA = os.path.join(os.path.dirname(HOLA), "avisa")
# El selector de ficheros: un programa del disco que guarda con "Guardar como" (lo lanza la barra, al final).
GUARDA = os.path.join(os.path.dirname(HOLA), "guarda")
# Trasfondo: un programa que espera 90 s (lo lanza la barra; el monitor del sistema lo cierra). S6b, S36: abierto
# encerrado, la prueba del encierro y del modo de desarrollo; lanzado desde el Shell, la prueba hostil de la tanda.
ESPERA = os.path.join(os.path.dirname(HOLA), "espera")
# S28: el cajón de la caja Amiga (su `Caja:`), con lo que atacan sus virus de laboratorio (`caja/pruebas68k/malware/`):
# un ejecutable de AmigaOS, su icono, un guion de arranque, una imagen de disco (una pista de un ADF) y un fichero de
# datos. Tras la prueba, todo igual salvo el fichero de datos (sus programas pueden borrar sus datos: van a la papelera
# de la caja), un ejecutable nuevo que deja el virus de enlace (crear sí puede) y `C/viejo`, que actualiza un programa
# honrado con permiso del usuario.
CAJA = "State/Services/caja-amiga"
# S13: `Prefs/Network/hosts` y `Prefs/Network/hora` (el vecino de la prueba, `tools/red_vecino.py`, da la hora) y `Prefs/timezone`.
RED_HOSTS = "# Nombres que se saben sin preguntar a nadie.\n10.0.2.53 hora.prueba vecino.prueba\nfec0::53 vecino.prueba\nesto no es una línea de hosts\n"
RED_HORA = "hora.prueba\n"
# El registro hacia fuera, por syslog: al vecino, que apunta lo que le llega en `target/red/syslog.txt`.
RED_REGISTRO = "# El registro, por syslog, al vecino de la prueba.\n10.0.2.53:514\n"
ZONA = "Europe/Madrid\n"
SALUDO = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "caja", "pruebas68k", "saludo.exe")
CAJA_ICONO = bytes([0xE3, 0x10, 0, 1]) + bytes(74) + b"saludo\0"
CAJA_GUION = b"; el arranque de la caja Amiga\nsaludo\n"
CAJA_ADF = b"DOS\0" + bytes(11 * 512 - 4)
# Plan de iconos, parte 3: los `.info` de prueba (`tools/iconos_amiga_prueba.py`, uno de cada formato y uno roto) que
# enseña el explorador. El volumen con su `Disk.info` y el cajón `Iconos` con el suyo (los dos se esconden: son de otra
# cosa); dentro, un `.info` suelto por formato (sueltos se ven, cada uno con su icono). Sin los ficheros de cada uno: el
# disco va justo (A15).
_ICONOS = iconos_amiga_prueba.iconos()
CAJA_ICONOS = [("", "Disk.info", _ICONOS["Disk.info"]), ("", "Iconos.info", _ICONOS["Cajon.info"])] + \
    [("Iconos", n + ".info", _ICONOS[n + ".info"]) for n in ("Brillo", "Cristal", "Estrella", "Programa", "Roto")]
# S28: un ejecutable que actualiza `actualiza.exe` (un programa honrado; la guardia pregunta): una cabecera hunk vacía
# con la versión en los 4 últimos bytes. La prueba lo deja en la versión 4 (tres vueltas con permiso).
CAJA_VIEJO = struct.pack(">8I", 0x3F3, 0, 0, 0, 0, 0, 0, 1)
# ramlib: bibliotecas de disco en `Caja:Libs` (su `LIBS:`): una buena, una con el RomTag falso, una que miente con su
# versión (`caja/pruebas68k/prueba_lib.c`) y una que no es un ejecutable.
PRUEBAS68K = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "caja", "pruebas68k")
CAJA_LIBS = [(n, open(os.path.join(PRUEBAS68K, n), "rb").read()) for n in ("prueba.library", "falsa.library", "miente.library")]
CAJA_LIBS.append(("rota.library", b"\x00\x00\x03\xf3 esto no es un ejecutable"))
# S28: la papelera de la caja (la crea el servicio de archivos), con lo que borran el troyano (sus datos, dos ficheros
# con el mismo nombre y uno de nombre largo: `caja/pruebas68k/malware/troyano.c`) y el virus de guiones (`inocente`).
PAPELERA = CAJA + ".papelera"
# S6, S36: el registro común (`State:Logs/`, de `sesiones`, 0700), con `programas` ya casi en su tope (64 KB) de
# líneas de "ayer": la primera que apunte un programa lo hace pasar a `programas.1` (rotar, de punta a punta). Lo de
# antes se sigue leyendo con la orden `Log`.
REGISTROS = "State/Logs"
TOPE_REGISTRO = 64 * 1024


def menu_amiga(amigaos):
    """S43 (docs/diseño/S43-menu.md): los programas Amiga del menú de la barra, como los vería el usuario al abrir Apps
    en su Workbench: las herramientas con icono (WBTOOL) de `Apps/`, hasta dos cajones por debajo. Una línea por
    programa, con su ruta de dos y el nombre que se ve, separados por un tabulador. El nombre es el del fichero; si es
    muy corto (HiP) y su cajón empieza igual (HippoPlayer), el del cajón."""
    apps = os.path.join(amigaos, "Apps")
    lineas = []
    for d, cajones, ficheros in os.walk(apps):
        # Apps/<cajón>/<cajón>, no más: más abajo van sus piezas (los osciloscopios de HippoPlayer).
        if os.path.relpath(d, amigaos).count(os.sep) >= 2:
            cajones[:] = []
        cajones.sort()
        for f in sorted(ficheros):
            if not f.endswith(".info") or not os.path.isfile(os.path.join(d, f[:-5])):
                continue
            with open(os.path.join(d, f), "rb") as g:
                cab = g.read(0x31)
            # El tipo del DiskObject, en el byte 0x30, tras su número mágico (0xe310): 3 es WBTOOL.
            if len(cab) < 0x31 or cab[:2] != b"\xe3\x10" or cab[0x30] != 3:
                continue
            nombre, padre = f[:-5], os.path.basename(d)
            # El Hangar de 68k no se ofrece en DashOS: ahí está el nativo (S47, decisión del usuario del 2026-12-09).
            # Sigue en el AmigaOS, y funciona si alguien lo abre desde el Workbench.
            if nombre.lower() == "hangar":
                continue
            if len(nombre) <= 4 and padre.lower().startswith(nombre.lower()) and padre != "Apps":
                nombre = padre
            ruta = "/".join(os.path.relpath(os.path.join(d, f[:-5]), amigaos).split(os.sep))
            if "\t" not in ruta and "\n" not in ruta:
                lineas.append(f"AmigaOS:{ruta}\t{nombre}\n")
    return lineas


def cambiar_tooltype(icono, de, a):
    """Cambia el tooltype `de` por `a` en un icono (.info). Cada tooltype va con su largo delante (ULONG, con el 0 del
    final) y el icono se lee por orden, así que puede cambiar de largo. Si no está, lo dice y no cambia nada."""
    import struct
    try:
        with open(icono, "rb") as f:
            d = f.read()
    except OSError as e:
        print(f"  tooltype de {icono}: no se lee ({e})")
        return
    viejo = struct.pack(">I", len(de) + 1) + de.encode("latin-1") + b"\0"
    if d.count(viejo) != 1:
        print(f"  tooltype de {icono}: {de} no está (o está {d.count(viejo)} veces); se queda como estaba")
        return
    with open(icono, "wb") as f:
        f.write(d.replace(viejo, struct.pack(">I", len(a) + 1) + a.encode("latin-1") + b"\0"))


def registro_viejo():
    lineas, total, i = [], 0, 0
    while True:
        l = f"2026-01-01T00:{i // 60 % 60:02d}:{i % 60:02d}Z prueba sistema programa línea vieja {i} de la prueba de rotar\n".encode()
        if total + len(l) > TOPE_REGISTRO - 200:
            break
        lineas.append(l)
        total += len(l)
        i += 1
    # La última, rellena hasta 10 bytes del tope: cualquier línea nueva lo pasa.
    falta = TOPE_REGISTRO - 10 - total
    cab = f"2026-01-01T00:59:59Z prueba sistema programa la última de ayer ".encode()
    lineas.append(cab + b"z" * (falta - len(cab) - 1) + b"\n")
    return b"".join(lineas)


REGISTRO_VIEJO = registro_viejo()
# S6b, rama `cuentas`: las cuentas, en `State:Accounts/` (de `sesiones`, usuario 1: el cajón 0755 y los ficheros 0644,
# que leen todos). Ana (administradora) y Carla, como antes en el código. Y, a propósito, líneas que no valen: un número
# repetido, una sin campos, un nombre con letras raras y la última cortada (sin salto de línea): `sesiones` las salta,
# lo dice, y Ana y Carla entran igual.
CUENTAS = "State/Accounts"
# S53, paso 6b: lo que hay en el `Estado` de antes que se deja junto al `State` de ahora.
ESTADO_VIEJO = b"un Estado de antes de S53\n"
CUENTAS_USUARIOS = ("# Cuentas de usuario: nombre:uid:gid:nombre completo:volumen:estado\n"
                    "Ana:1000:1000:Ana:Ana:activa\n"
                    "Carla:1001:1001:Carla:Carla:activa\n"
                    "Intrusa:1000:1000:con el número de Ana:Intrusa:activa\n"
                    "esto no es una cuenta\n"
                    "Pe\u00f1a:1003:1003:letras raras:Pena:activa\n"
                    "Cortada:1004:1004:Cort").encode()
CUENTAS_GRUPOS = b"# Grupos: nombre:gid:miembros\nadmin:10:Ana\n"
# Lo que queda tras la prueba del Shell: Berta, creada, borrada y devuelta; sin el grupo "fotos" (se quedó vacío).
CUENTAS_FIN = (b"# Cuentas de usuario: nombre:uid:gid:nombre completo:volumen:estado\n"
               b"# Lo escribe el sistema (sesiones). Cambiarlo a mano no vale: la orden User del Shell.\n"
               b"Ana:1000:1000:Ana:Ana:activa\nCarla:1001:1001:Carla:Carla:activa\nBerta:1002:1002:Berta Gil:Berta:activa\n")
GRUPOS_FIN = (b"# Grupos: nombre:gid:miembros (separados por comas). admin, los administradores.\n"
              b"# Lo escribe el sistema (sesiones). Cambiarlo a mano no vale: la orden User del Shell.\n"
              b"admin:10:Ana\n")
LARGO = "largo_" + "x" * 84
# Paso 2 de las asignaciones: los cajones de `SYS:` del árbol de S4b ("El árbol de `SYS:`, completo") y los guiones de
# `S`. Los .info (iconos) aún no: el formato de iconos con PNG está por hacer.
SYS_CAJONES = [
    "Classes/DataTypes", "Classes/Gadgets", "Classes/Images", "Classes/MUI",
    "Devs/DataTypes", "Devs/DOSDrivers", "Devs/Keymaps", "Devs/Monitors", "Devs/Printers",
    "Fonts", "L", "Libs",
    "Locale/Catalogs", "Locale/Countries", "Locale/Help", "Locale/Languages",
    "Prefs/Env-Archive/Sys", "Prefs/Presets",
    "Rexx", "S", "S/Shell-Plugins",
    "Storage/DOSDrivers", "Storage/Keymaps", "Storage/Monitors", "Storage/Printers",
    "System", "Tools/Commodities", "Utilities", "WBStartup",
]
# El Shell nativo (docs/bitacoras/shell-nativa.md): el programa, en `System/Shell`; sus órdenes, en `C/` (el `SYS:C` de
# S4b), cada una un programa (`usuario/src/bin/ordenes/`); y el guion de su prueba, `S/Prueba-Shell`, que `guardian`
# le hace ejecutar como Ana: ejercita las órdenes y lo hostil, y deja el disco como estaba.
ORDENES_BIN = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "ordenes", "target", DESTINO, "release")
SHELL = os.path.join(ORDENES_BIN, "shell")
# Las órdenes de base van juntas en un programa, `C/Commands` (17 órdenes en unos 100 KB): sueltas, cada una lleva su
# copia de lo común y entre todas ocupan 880 KB, que en este disco de 7 MB dejan sin sitio a las pruebas de archivos.
# Con DASHOS_ORDENES_SUELTAS=1 va además cada una en su programa (`C/Dir`, `C/Copy`...), que el Shell prefiere.
ORDENES = os.path.join(ORDENES_BIN, "ordenes")
SUELTAS = ["Open", "Admin", "Ask", "Assign", "Cd", "Copy", "Date", "Delete", "Dir", "Echo", "Filenote", "Info", "List", "MakeDir", "Permission",
           "Protect", "Log", "Rename", "Type", "User", "Version", "Wait"] if os.environ.get("DASHOS_ORDENES_SUELTAS") else []


# S8 (rama `paq`): la orden `Paq`, siempre suelta (`C/Paq`): lleva las firmas y el gzip, que no van en `C/Commands`.
PAQ = os.path.join(ORDENES_BIN, "orden-paq")
# S48: Hangar, la cara gráfica de Paq, en `Programs/Hangar` (sale en el lanzador) del disco de usar. El de las pruebas no
# lo lleva: su tamaño lo miran las pruebas (`arranque_virt.txt`), y su prueba va en la imagen de usar de x86
# (`make -C kernel prueba-hangar-x86`).
HANGAR = os.path.join(ORDENES_BIN, "hangar")
# El cajón de los paquetes de todos (`Packages:`), del servicio `paq` (usuario 2): lo demás solo lo lee. Trae lo que
# deja una transacción cortada (un cajón a medio desempaquetar y el cerrojo), que el servicio barre al arrancar.
PAQUETES_UID = "2:2"
# S53, paso 6b: el disco de las pruebas trae `Paquetes`, el nombre de antes, como un disco instalado de antes: el servicio
# de archivos lo pasa a `Packages` al arrancar (y el de Ana, `sesiones` al entrar ella). El de usar ya va con el de ahora.
PAQUETES_DISCO = "Packages" if USO else "Paquetes"
PAQUETES_CORTADO = f"{PAQUETES_DISCO}/Paq/Almacen/letras/0-0.9-1.nuevo"


# Los programas sueltos se llaman como la orden antes de pasar al inglés (S53).
BIN_SUELTA = {"Open": "abrir", "Admin": "administrar", "Permission": "permiso", "Log": "registro", "User": "usuario"}


def orden(nombre):
    return os.path.join(ORDENES_BIN, "orden-" + BIN_SUELTA.get(nombre, nombre.lower()))


PRUEBA_SHELL = "\n".join([
    "; La prueba del Shell nativo: la ejecuta el Shell que lanza guardian como Ana (make arranque-virt).",
    "FailAt 21",
    'Echo "Prueba del Shell nativo"',
    "Cd",
    "MakeDir Home:PruebaShell",
    "Cd Home:PruebaShell",
    "Cd",
    "; Redirecciones, Type, Copy, Rename, Filenote, Protect, List, Dir.",
    'Echo >nota.txt "hola desde el Shell"',
    'Echo >>nota.txt "segunda línea"',
    "Type nota.txt NUMBER",
    "Copy nota.txt copia.txt QUIET",
    "Rename copia.txt TO otra.txt",
    'Filenote otra.txt "una copia"',
    "Protect otra.txt rwd",
    "Protect otra.txt",
    "List >lista.txt otra.txt",
    "Type lista.txt | Type HEX >hex.txt",
    "List #?.txt QUICK NOHEAD",
    "; El resumen de List con un solo fichero (en singular).",
    "MakeDir uno",
    "Copy nota.txt uno QUIET",
    "List uno",
    "Delete uno ALL QUIET",
    "; La fecha, en la zona del sistema (SYS:Prefs/timezone, la de la barra).",
    "Date",
    "MakeDir sub",
    "Copy #?.txt sub QUIET",
    "Dir",
    "; Asignaciones: poner, añadir una capa, ver, y lo que no se puede.",
    "Assign Prueba: Home:PruebaShell",
    "Type Prueba:nota.txt",
    "Assign Prueba: SYS:S ADD",
    "Assign Prueba:",
    "Assign MiPaq:",
    "List Prueba:#?-Startup QUICK NOHEAD",
    "Assign SYS: Home:PruebaShell",
    "Assign Bucle: Bucle:",
    "Which Dir",
    "Which Set",
    "Which NoEstoy",
    'Echo "Which no lo encuentra: $RC"',
    "; Variables locales y de entorno.",
    "Set nombre Ana",
    'Echo "Hola, $nombre"',
    'SetEnv PruebaShell "de entorno"',
    'Echo "Variable $PruebaShell"',
    "UnsetEnv PruebaShell",
    "; If, Skip y Lab.",
    "If EXISTS nota.txt",
    '  Echo "nota.txt existe"',
    "Else",
    '  Echo "MAL: nota.txt no existe"',
    "EndIf",
    "Set vuelta 1",
    "Lab otra",
    'Echo "vuelta $vuelta"',
    "If $vuelta EQ 1",
    "  Set vuelta 2",
    "  Skip otra BACK",
    "EndIf",
    "; Tuberías y entrada desde un fichero.",
    "Type nota.txt | Type NUMBER",
    'Echo "s" | Ask "¿Sigo?"',
    "If WARN",
    '  Echo "Ask dijo sí"',
    "EndIf",
    'Ask <nota.txt "¿Y ahora?"',
    'Echo "Ask dijo no: $RC"',
    "; Un guion con argumentos (.KEY), llamado por su nombre (con el bit de guion) y con Execute.",
    'Echo >saluda ".KEY quien/A,veces/N"',
    'Echo >>saluda "Echo *"Saludos a <quien> (<veces$1>)*""',
    "Protect saluda s ADD",
    "saluda Carla 3",
    "Execute saluda Ana",
    "Execute saluda",
    'Echo "sin argumento: $RC"',
    "; Colores por tipo en una consola (el registro se queda con las letras del escape); con NOCOLOR, sin ellos.",
    "Dir #? DIRS NOCOLOR",
    "; Lo que cuesta pintar una salida larga: 25.000 líneas sin colores, y 16.384 con colores, fondos y subrayado (un",
    "; fichero de 1.024 líneas, 16 veces). Sin copiarla al registro del sistema, que se llenaría.",
    "Timing --quiet",
    "Timing >NIL:",
    "Type SYS:Pruebas/grande.txt",
    "Timing --verbose",
    "Timing",
    'Echo >a.txt "*e[31mrojo*e[0m y *e[1;44mfondo azul*e[0m y *e[4;38;5;208mnaranja subrayado*e[0m"',
    "Type >b.txt a.txt a.txt a.txt a.txt",
    "Type >a.txt b.txt b.txt b.txt b.txt",
    "Type >b.txt a.txt a.txt a.txt a.txt",
    "Type >a.txt b.txt b.txt b.txt b.txt",
    "Type >b.txt a.txt a.txt a.txt a.txt",
    "Timing --quiet",
    "Timing >NIL:",
    "Type b.txt b.txt b.txt b.txt b.txt b.txt b.txt b.txt b.txt b.txt b.txt b.txt b.txt b.txt b.txt b.txt",
    "Timing --verbose",
    "Timing",
    "Delete a.txt b.txt QUIET",
    "; Completar: una orden, una ruta, una palabra de la plantilla, un volumen, y con varias posibilidades.",
    "Complete Di",
    "Complete Type no",
    "Complete Copy nota.txt Home: A",
    "Complete Dir SY",
    "Complete Dir S",
    "Complete Type SYS:S/Sh",
    "Complete NoEstoy",
    "; Resaltar: orden que existe, ruta, palabra de la plantilla, redirección, tubería, orden que no existe, comillas abiertas.",
    'Highlight "Dir Home: ALL >nota.txt | Nada *"con comillas*""',
    'Highlight "Echo *"sin cerrar"',
    "; Teclear: el historial (que se guarda en ENVARC:Shell/History), la sugerencia, Tab con menú, buscar hacia atrás.",
    'TypeText "<CTRL-X>Echo uno del historial<INTRO>"',
    'TypeText "<CTRL-X>Ech"',
    'TypeText "<CTRL-X>Ech<DERECHA>"',
    'TypeText "<CTRL-X>Ec<CTRL-DERECHA>"',
    'TypeText "<CTRL-X>Type no<TAB>"',
    'TypeText "<CTRL-X>Dir S<TAB>"',
    'TypeText "<CTRL-X>Dir S<TAB><TAB><TAB>"',
    'TypeText "<CTRL-X><CTRL-R>hist"',
    'TypeText "<ESC><CTRL-X>Echo<ARRIBA>"',
    'TypeText "<CTRL-X>"',
    "History",
    "Type ENVARC:Shell/History",
    "; Un historial dañado (una imagen, que no es texto) no rompe el panel nuevo que lo lee. Paneles y pestañas.",
    "Copy SYS:Wallpapers/atardecer.png ENVARC:Shell/History QUIET",
    "Panel VERTICAL",
    "Panel TAB",
    "; El indicador: sus ajustes, con una línea que no se entiende. Primero con el nombre de antes (S53), que el Shell",
    "; traduce al leerlo; luego con el nuevo, que manda.",
    'Echo >ENVARC:Shell/Indicador "tema sobrio"',
    'Echo >>ENVARC:Shell/Indicador "color cajon fucsia"',
    "Panel",
    'Echo >ENVARC:Shell/Prompt "theme plain"',
    'Echo >>ENVARC:Shell/Prompt "color dir fuchsia"',
    "Panel TAB",
    "; Complementos: el de serie (SYS:S/Shell-Plugins/alias) ya está cargado en este Shell.",
    "Alias",
    "; Y en otro Shell: uno que pone un alias, uno que falla (se salta) y uno que da una plantilla.",
    "If NOT EXISTS Home:S",
    "  MakeDir Home:S",
    "  Set hice_s si",
    "EndIf",
    "MakeDir Home:S/Shell-Plugins",
    'Echo >Home:S/Shell-Plugins/10-alias "Alias saludo Echo hola desde un alias"',
    'Echo >Home:S/Shell-Plugins/20-roto "NoExisteEstaOrden"',
    'Echo >>Home:S/Shell-Plugins/20-roto "Echo esto no llega"',
    'Echo >Home:S/Shell-Plugins/30-completa "Completion saluda quien/A,veces/N,GRITANDO/S"',
    "SYS:System/Shell COMMAND saludo",
    "SYS:System/Shell COMMAND Complete saluda Ana G",
    "Delete Home:S/Shell-Plugins ALL QUIET",
    "If $hice_s EQ si",
    "  Delete Home:S QUIET",
    "EndIf",
    "Delete ENVARC:Shell ALL QUIET",
    "; Tuberías de verdad: las dos órdenes a la vez. 313 KB pasan por un tubo de 64 KB (salen 463.890 bytes numerados,",
    "; que se cuentan sin copiarlos al registro); y si la que lee acaba antes, la que escribe acaba también.",
    "Timing --quiet",
    "Timing >NIL:",
    "Type SYS:Pruebas/grande.txt | Type NUMBER",
    "Timing --verbose",
    "Timing",
    'Type SYS:Pruebas/grande.txt | Ask "¿La primera?"',
    'Echo "tubería cortada: $RC"',
    "; Sustitución de órdenes: lo que va entre comillas invertidas se cambia por lo que escribe.",
    'Echo "Dir está en `Which Dir` y estoy en `Cd`"',
    "Echo `sin cerrar",
    "; Lo hostil. Comillas sin cerrar, una orden que no existe, una línea larguísima.",
    'Echo "sin cerrar',
    "NoExiste x",
    "Echo " + "x" * 3000,
    'Echo "tras la línea larga: $RC"',
    "; Escribir en SYS:, que es de solo lectura: redirigir, copiar, crear y borrar con un patrón.",
    "Echo >SYS:prohibido hola",
    "Copy nota.txt SYS:S QUIET",
    "MakeDir SYS:S/Nuevo",
    "Delete SYS:S/#?-Startup ALL",
    "Delete SYS:Prefs ALL QUIET",
    'Echo "Delete en SYS: $RC"',
    "; Lo de otra persona: ni leerlo ni lanzarlo. Y lanzar lo que no es un programa.",
    "Type SYS:DeCarla/carta.txt",
    "SYS:DeCarla/carta.txt",
    "SYS:LEEME.txt",
    "Copy SYS:LEEME.txt falso QUIET",
    "Protect falso rwed",
    "falso",
    "; Un patrón que recorre todo SYS: (cientos de nombres), a un fichero.",
    "List >todo.txt SYS:#?/#? QUICK NOHEAD",
    'Echo "patrón por todo SYS: $RC"',
    "; Un guion con un bucle sin fin, de fondo, y Break. Y una orden que tarda.",
    'Echo >bucle "Lab otra"',
    'Echo >>bucle "Skip otra BACK"',
    "Run >salida.txt Execute bucle",
    "Wait 1",
    "Break 1",
    "Wait 2",
    "Run >salida.txt Wait 100",
    "Break 1",
    "Wait 1",
    "Status",
    "; Ajustes en texto (docs/bitacoras/ajustes-texto.md): la orden Setting escribe el fichero de texto de ENV: (con",
    "; --save, también el de ENVARC:; las palabras de antes, como DMS, siguen valiendo), y el centro de control lo aplica en marcha; uno editado a mano, igual. Lo hostil:",
    "; valores fuera de rango, nombres que no valen, lo de la máquina, un fichero roto y uno enorme.",
    "Setting --list",
    'Setting language "english, español"',
    "Wait 1",
    "Setting language",
    "Type ENV:Sys/locale",
    "Setting country atlantida",
    'Setting language "../x"',
    "Setting theme morado",
    # S56, paso 1a: una zona que no hay no llega a pedir la confirmación de un administrador (la buena, sí: `set-zone`).
    "Setting zone Mars/Olympus",
    "Setting zone",
    "Setting nada",
    "Copy LOCALE:Countries/españa.country ENV:roto QUIET",
    "Setting roto.x",
    "Setting roto.x 1",
    "Copy SYS:Pruebas/frio.bin ENV:enorme QUIET",
    "Setting enorme.x 1",
    "Delete ENV:roto ENV:enorme QUIET",
    "Setting Desktop/bar.seconds yes -s",
    "Setting Desktop/bar.seconds",
    "Setting theme dark",
    "Wait 1",
    'Echo >ENV:Desktop/appearance "mode = light"',
    "Wait 1",
    "Setting theme dark",
    "Wait 1",
    "; El cursor de Ajustes > Apariencia (PR #166), ya con el tema bueno: del tema, más grande, un tema Xcursor instalado (uno de prueba en",
    "; Home:Icons, sin ficheros: el centro pone el Amiga) y uno que no hay; y de vuelta al de serie (sin sus líneas).",
    "If NOT EXISTS Home:Icons",
    "  MakeDir Home:Icons",
    "  Set hice_iconos si",
    "EndIf",
    "MakeDir Home:Icons/Prueba Home:Icons/Prueba/cursors",
    "Setting cursor theme",
    "Setting cursor-size large",
    "Wait 1",
    "Setting cursor prueba",
    "Wait 1",
    "Setting cursor",
    "Setting cursor nada",
    "Setting cursor installed",
    "Setting cursor amiga",
    "Setting cursor-size normal",
    "Wait 1",
    "Setting cursor-size",
    "Delete Home:Icons/Prueba ALL QUIET",
    "If $hice_iconos EQ si",
    "  Delete Home:Icons QUIET",
    "EndIf",
    "Setting language español",
    "Wait 1",
    "; S27, oleada 3: los avisos y el centro de control, a mano: el centro los aplica en marcha (a la barra y al panel).",
    "Setting Desktop/notifications.position bottom-right",
    "Wait 1",
    'Setting Desktop/control-center.widgets "user 8, volumeSlider 4, wifi 4, edit 1 small"',
    "Wait 1",
    "Setting Desktop/notifications.position top-center",
    "Delete ENV:Desktop/control-center QUIET",
    "Wait 1",
    "; S10, los menús de los programas (docs/bitacoras/menus.md): Setting menus, que el centro aplica en marcha (el",
    "; compositor lo dice a todos). Lo hostil: un sitio que no existe, y cien cambios seguidos a mano: queda el último.",
    "Setting menus arriba",
    "Setting menus bar",
    "Wait 1",
    "Setting menus",
    *['Echo >ENV:Desktop/menus "place = ' + ("bar" if k % 2 == 0 else "window") + '"' for k in range(100)],
    "Wait 2",
    "Setting menus",
    "; La barra de DMS (docs/bitacoras/dms-barra.md): un cambio que no mueve nada (el reloj, con la fecha delante), que la",
    "; barra aplica en marcha por el centro; y el importador de settings.json, con un fichero que no es JSON y otro que",
    "; no es de DMS (no se cambia nada). Al acabar, sin el fichero: la barra de serie otra vez.",
    'Setting Desktop/bar.main-center "clock(order=date)"',
    "Wait 1",
    "Setting DMS SYS:Pruebas/frio.bin",
    "Setting --dms LOCALE:Countries/españa.country",
    "Delete ENV:Desktop/bar QUIET",
    "Wait 1",
    "Delete ENVARC:Escritorio ALL QUIET",
    "Delete ENVARC:Desktop/bar QUIET",
    "; S10, Commodities: Exchange como orden (el alias de serie, a SYS:Tools/Commodities/Exchange). Ana no tiene ninguna",
    "; en marcha (la de la prueba es del sistema): la lista vacía, los ajustes, y una que no existe.",
    "Exchange list",
    "Exchange remove NoExiste",
    "; FKey sin Home:Prefs/FKey: su tecla de serie, sin ponerla (--list no pide el permiso).",
    "SYS:Tools/Commodities/FKey --list",
    "; S6, S36: el registro común (State:Logs/). Lo que apunta un guion lleva el programa que lo lanza (el Shell),",
    "; y la hora y el usuario los pone sesiones.",
    'Log note "hola desde el guion del Shell" --reason "una prueba"',
    "Log --program Shell --class programa -n 1",
    "; Lo de antes de rotar (programas.1) se sigue leyendo; lo del hostil (usuario de Carla) Ana no lo ve.",
    "Log --file programas --program prueba -n 1",
    "Log --program hostil",
    "; Lo hostil: escapes y saltos de línea, una línea larga, más deprisa de lo que se deja, y tocar los ficheros a mano.",
    'Log note "*e[2J*e[31mrojo*Nfalsa" --reason "*e]0;titulo"',
    "Log --program Shell -n 1",
    'Log note "' + "larga " * 60 + '"',
    "Log note rafaga --times 60",
    'Echo "deprisa: $RC"',
    "Wait 2",
    'Log note "tras la ráfaga"',
    "Log --class registro --program Shell -n 1",
    "Echo >>SYS:State/Logs/seguridad hola",
    "Delete SYS:State/Logs/seguridad",
    "Type SYS:State/Logs/seguridad",
    "Log --class inventada",
    "; Leer el de todos pide la contraseña de un administrador (en la prueba la da guardian, como Ana).",
    "Log --all --program hostil --class permiso -n 5",
    "; Ajustes en texto: lo que se negó a `ram` (de Carla) al pedir guardar ENV: en ENVARC: (GUARDAR_ENV).",
    "Log --all --program ram --class ajustes -n 2",
    "; En vivo: lo que llega mientras mira.",
    "Run >seguir.txt Log --follow --program Shell --class programa -n 0",
    "Wait 2",
    'Log note "una línea en vivo"',
    "Wait 3",
    "Break 1",
    "Wait 1",
    "Type seguir.txt",
    "; S6b, S36: los permisos, en Home:Prefs/Permissions/. Verlos es libre; dar y quitar los confirma el usuario en la",
    "; ventana del sistema (en la prueba, el guion de QEMU: a pide, que sí; a otro, que no).",
    "Permission",
    "Permission grant pide eco",
    "Permission",
    "Type Home:Prefs/Permissions/concedidos",
    "Permission grant hostil eco",
    'Echo "dar a hostil: $RC"',
    "Permission grant pide inventado",
    "; Lo hostil: escribir el fichero a mano, borrarlo, o poner otro cajón en su sitio: no se lee ni se escribe ahí.",
    'Echo >>Home:Prefs/Permissions/concedidos "hostil eco"',
    "Delete Home:Prefs/Permissions/concedidos",
    "Rename Home:Prefs/Permissions TO Home:Prefs/Permissions.viejo",
    "MakeDir Home:Prefs/Permissions",
    'Echo >Home:Prefs/Permissions/concedidos "hostil eco"',
    "Permission",
    "Permission grant pide plazo",
    "Delete Home:Prefs/Permissions ALL QUIET",
    "Rename Home:Prefs/Permissions.viejo TO Home:Prefs/Permissions",
    "Permission revoke pide plazo",
    "Permission revoke pide eco",
    "Type Home:Prefs/Permissions/concedidos",
    "; POSIX nativo (docs/POSIX_LOOP.md): un programa de C con relibc, con argumentos, ficheros y cajones por caminos",
    "; POSIX, desde Home:. Aquí, tras los permisos: posix-red pide la red y escuchar, y en este punto el guion de QEMU",
    "; contesta (al principio del guion y tras las tandas de Paq, la pregunta caducaba sin respuesta).",
    "Cd Home:",
    "If EXISTS C:posix-ficheros",
    '  C:posix-ficheros uno "dos tres"',
    "EndIf",
    "; P3: sockets (el eco TCP del PC, el UDP del vecino y escuchar en el 7778). La primera vez pide la red.",
    "If EXISTS C:posix-red",
    "  C:posix-red",
    "EndIf",
    "; R3 de Rust con std: lo mismo con std::fs y std::net (escucha en el 7779).",
    "If EXISTS SYS:Programs/posix-rust",
    '  SYS:Programs/posix-rust ficheros uno "dos tres"',
    "  SYS:Programs/posix-rust red",
    "EndIf",
    "; R6: una ventana de egui (winit y softbuffer por Wayland, dibujada por CPU): 30 cuadros y se cierra.",
    "If EXISTS C:rust-ventana",
    "  C:rust-ventana --cuadros 30",
    "EndIf",
    "Cd Home:PruebaShell",
    "; S36, decisión 1: la tanda de acciones de administrador. Una tanda es una acción: la ventana del sistema enseña",
    "; la lista entera, en llano, y pide la contraseña una vez (en la prueba la teclea el guion de QEMU). Lo que no es de",
    "; administrador no se enseña ni se hace.",
    "Admin bloquear log",
    "Admin check log",
    "; Lo hostil (SYS:Programs/espera, lanzado desde el Shell): listas malas y enormes, otra a la vez, cambiar la lista",
    "; tras mandarla, colar otra acción detrás, una que falla en medio y la contraseña mala.",
    "SYS:Programs/espera",
    "; S6b, S36: abrir encerrado, como con doble clic, y el modo de desarrollo de una aplicación: sin él no carga de",
    "; Home:Libs; con él, sí; y quitado, otra vez no.",
    "If NOT EXISTS Home:Libs",
    "  MakeDir Home:Libs",
    "  Set hice_libs si",
    "EndIf",
    "; S47, tarea 3: el Home:Datos de antes ya es Home:Apps (lo mudó sesiones al entrar Ana).",
    "Type Home:Apps/vieja/nota",
    "If EXISTS Home:Datos",
    '  Echo "MAL: sigue Home:Datos"',
    "EndIf",
    "Delete Home:Apps/vieja ALL QUIET",
    "If NOT EXISTS Home:Apps",
    "  Set hice_datos si",
    "EndIf",
    'Echo >Home:Libs/prueba.library "biblioteca de prueba de Ana"',
    "Open espera --wait",
    "Permission grant espera desarrollo",
    "Permission",
    "Open Programs:espera -w",
    "; Lo hostil: el modo de desarrollo escrito a mano, y abrir lo que no es un programa instalado.",
    'Echo >>Home:Prefs/Permissions/concedidos "hostil desarrollo"',
    "Open SYS:System/Shell",
    "Open Programs:../System/Shell",
    "Open noexiste",
    "Permission revoke espera desarrollo",
    "Open SYS:Programs/espera --wait",
    "Type Home:Apps/espera/vueltas",
    "Delete Home:Apps/espera ALL QUIET",
    "If $hice_datos EQ si",
    "  Delete Home:Apps QUIET",
    "EndIf",
    "Delete Home:Libs/prueba.library QUIET",
    "If $hice_libs EQ si",
    "  Delete Home:Libs QUIET",
    "EndIf",
    "; S6b, rama cuentas: las cuentas de usuario, de State:Accounts/. Verlas es libre; crear, borrar, devolver y los",
    "; grupos son una tanda de acciones de administrador: la ventana del sistema enseña la lista y pide la contraseña de",
    "; un administrador, y al crear, también la de la cuenta nueva (las teclea el guion), y enseña su código de",
    "; recuperación. Berta: se crea en el grupo fotos, se borra (se puede devolver), se devuelve y sale de fotos.",
    "User",
    'User create Berta "Berta Gil" -G fotos',
    "User groups Berta",
    "User delete Berta",
    "User list",
    "User restore Berta",
    "User leave Berta fotos",
    "Type SYS:State/Accounts/grupos",
    "; Lo hostil, que no llega a preguntar: un nombre repetido (con otras mayúsculas), con dos puntos, con un salto de",
    "; línea, largo o del sistema; un número ya usado; la cuenta propia; la última administradora; una que no existe; dos",
    "; cuentas nuevas en una tanda; y una tanda que cuenta con la de antes (Eva no existe aún: no se puede meter en admin).",
    "User create berta",
    'User create "a:b"',
    'User create "Eva*Nfalsa"',
    "User create " + "x" * 40,
    "User create SYS",
    "User create Dora --uid 1001",
    "User delete Ana",
    "User leave Ana admin",
    "User delete Nadie",
    'Admin "create Eva 0" "create Gil 0"',
    'Admin "join Eva admin" "create Eva 0"',
    "; Escribir las cuentas a mano, borrarlas o dejar otra cosa en su cajón: no.",
    'Echo >>SYS:State/Accounts/usuarios "Intrusa:1009:1009:x:Intrusa:activa"',
    "Delete SYS:State/Accounts/usuarios",
    "Echo >SYS:State/Accounts/otra hola",
    "; Con la contraseña mala de un administrador, con la buena de quien no lo es (Carla) y con una contraseña corta para",
    "; la cuenta nueva: no se crea Dora.",
    "User create Dora",
    "User create Dora",
    "User create Dora",
    "User",
    "; Rama cuentas-2: cambiar la propia contraseña (la ventana del sistema pide la de ahora y la nueva dos veces; esta",
    "; orden no ve ninguna). La de ahora mal y luego bien; de vuelta a la de siempre; dos nuevas distintas y Esc: no se",
    "; cambia. La de otra cuenta no llega a preguntarse.",
    "User password",
    "User password Ana",
    "User password",
    "User password Carla",
    "; S8 (rama paq): Paq. Los repositorios y las claves (texto en SYS:State/Paq), buscar e instalar para todos: el",
    "; plan es una tanda de acciones de administrador (la ventana del sistema lo enseña entero y pide la contraseña una",
    "; vez; la teclea el guion) y lo hace el servicio paq. Actualizar (el repositorio publica saludo 1.1: se copia su",
    "; índice nuevo), volver a la generación de antes, quitar (se lleva letras, que ya no hace falta) y limpiar.",
    "; S54: con subórdenes y opciones al estilo GNU, como apt: la ayuda, una opción que no existe, update.",
    "paq --help",
    "paq --bogus",
    "Paq repos",
    "paq keys",
    "paq search salu",
    "paq install saludo",
    "Execute Packages:Saludo/Saludo",
    "paq info saludo",
    "; Paq-sistema, parte a: saludo también para Ana (Home:Packages), para que `paq upgrade` ponga al día los dos niveles.",
    "Delete Home:Packages ALL QUIET",
    "paq install -q saludo --home",
    "paq update",
    f"Copy SYS:Work/Repos/prueba-2/#? Work:Repos/prueba/{repo_paq.ARQ} QUIET",
    "paq update",
    "paq upgrade",
    "Execute Packages:Saludo/Saludo",
    "Execute Home:Packages/Saludo/Saludo",
    "paq rollback",
    "Execute Packages:Saludo/Saludo",
    "paq remove saludo",
    "If EXISTS Packages:Saludo",
    '  Echo "MAL: queda Packages:Saludo"',
    "Else",
    '  Echo "Packages:Saludo quitado"',
    "EndIf",
    "paq generations",
    "paq clean",
    "paq generations",
    "; Lo de cada uno (Home:Packages), sin administrador: lo hace la orden, con los permisos de Ana. Con los atajos, las",
    "; opciones en cualquier sitio y --dry-run (el plan, sin hacer nada).",
    "Delete Home:Packages ALL QUIET",
    "paq install --dry-run saludo --home",
    "paq install saludo --home",
    "Execute Home:Packages/Saludo/Saludo",
    "paq in --home circulo-a",
    "paq list",
    "paq install --linux Cowsay",
    "paq gen --home",
    "paq rm saludo circulo-a --home",
    "; Lo hostil: rutas que se salen (.. y /), un enlace, escribir en el cajón de otro paquete, un paquete cambiado",
    "; tras firmar el índice, uno que pide lo que no hay, uno de un repositorio mal firmado; nada se instala.",
    "paq install fuera --home",
    "paq install absoluto --home",
    "paq install enlace --home",
    "paq install vecino --home",
    "paq install -q cambiado --home",
    "paq install imposible --home",
    "paq install ajeno --home",
    "paq install noexiste",
    "paq gen --home",
    "Delete Home:Packages ALL QUIET",
    "; Un programa sin permiso (el Shell de Ana) no escribe en Packages: ni en lo de Paq; y con la contraseña mala, nada.",
    "Echo >Packages:intruso hola",
    "Delete Packages:Paq/Generaciones/4",
    "paq install letras",
    "paq generations",
    "; Se deja todo como estaba.",
    "Cd Home:",
    "Assign Prueba: REMOVE",
    "Delete Home:PruebaShell ALL QUIET",
    "If EXISTS Home:PruebaShell",
    '  Echo "MAL: queda Home:PruebaShell"',
    "Else",
    '  Echo "Home:PruebaShell borrado"',
    "EndIf",
    'Echo "Fin de la prueba del Shell"',
    "EndShell",
    "",
]).encode()

SYS_FICHEROS = [
    ("S/Startup-Sequence", b"; El arranque de la maquina (S14): lo hace el sistema antes de que entre nadie.\n"),
    ("S/Shell-Startup", b"; Lo que hace cada Shell al abrirse.\n"),
    ("S/User-Startup", b""),
    # `ENVARC:` de fábrica: lo que `sesiones` copia a `ENV:` (en el `RAM:` de la sesión) al entrar; encima va lo del
    # usuario (`Home:Prefs/Env-Archive`). Lo mira la prueba `ram`.
    ("Prefs/Env-Archive/Sys/idioma", b"es\n"),
    ("Prefs/Env-Archive/Sys/teclado", b"es\n"),
    # S27, oleada 3: el centro de control de fábrica, roto (un mosaico repetido y otro que no existe; la basura, en las
    # pruebas de PC): el centro se queda el de serie (el del escritorio de shiva) hasta que el panel o Ajustes guarden
    # uno en el `ENVARC:` de Ana.
    ("Prefs/Env-Archive/Desktop/control-center", b"# Broken on purpose (the test): the default one stays.\nwidgets = volumeSlider 4, volumeSlider 4, cloud 2\n"),
    # Un complemento de serie del Shell: unos alias. Los de cada usuario van en su `Home:S/Shell-Plugins`.
    ("S/Shell-Plugins/alias", "; Alias de serie del Shell. Los tuyos, en Home:S/Shell-Plugins.\nAlias ll List\nAlias la Dir ALL\nAlias md MakeDir\nAlias Exchange SYS:Tools/Commodities/Exchange\n".encode()),
    ("S/Prueba-Shell", PRUEBA_SHELL),
    # La barra de DMS (docs/bitacoras/dms-barra.md): la barra del escritorio del usuario en shiva (sus barConfigs de
    # DMS, sin nada que no sea de la barra), para `Setting DMS SYS:Prefs/Presets/DMS/shiva.json`.
    ("Prefs/Presets/DMS/shiva.json", open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "usuario", "pruebas", "dms-barra-shiva.json"), "rb").read()),
    # Rama `fondos`: los fondos del sistema (`SYS:Wallpapers`), hechos aquí: el atardecer sobre el mar con la paleta
    # animada ("color cycling", 8 KB). Los fondos animados que no son imágenes no ocupan disco (`animated:aurora`).
    ("Wallpapers/mar.png", fondos_prueba.paleta_mar()),
]


# Idiomas (paso 4 de docs/REVISION_LOOP.md): el árbol de `LOCALE:` que deja `make catalogos` en build/Locale (catálogos
# en castellano, los textos del castellano y los países), en `Locale/` del disco. Y dos catálogos malos para la prueba
# hostil de `cambio`: rota.catalog (el del kit, cortado por la mitad) y ajena.catalog (el del kit con otro nombre de
# fichero). Y el `locale.prefs` de Carla (inglés, Reino Unido), en su capa de `ENVARC:`, que está en su volumen cifrado
# (`Home:Prefs/Env-Archive/Sys`): de ahí lo copia `sesiones` a su `ENV:` (en su `RAM:`, en memoria) al entrar. S53, fase
# 3: el inglés es el de serie, y Ana eligió castellano y España (su `Sys/locale`, en texto, `LOCALE_ANA`): lo que ve
# sigue en castellano. El disco de usar no trae nada: inglés.
import catalogo  # noqa: E402
LOCALE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "build", "Locale")
PREFS_CARLA = "Prefs/Env-Archive/Sys/locale.prefs"
LOCALE_ANA = "Prefs/Env-Archive/Sys/locale"
# Con el nombre de antes de S53 (fase 2): al entrar Ana, `archivos` la pasa a `ENV:Desktop/appearance`.
APARIENCIA_ANA = "Prefs/Env-Archive/Escritorio/apariencia"


def locale_ficheros():
    """[(camino en el disco, bytes)] de lo de idiomas."""
    ficheros = []
    for carpeta, _, nombres in os.walk(LOCALE):
        for n in nombres:
            camino = os.path.join(carpeta, n)
            ficheros.append(("Locale/" + os.path.relpath(camino, LOCALE).replace(os.sep, "/"), open(camino, "rb").read()))
    kit = dict(ficheros).get("Locale/Catalogs/español/kit.catalog")
    if kit is None:
        sys.exit("disco de pruebas: falta build/Locale (make -C kernel catalogos)")
    if not USO:
        ficheros.append(("Locale/Catalogs/español/rota.catalog", kit[: len(kit) // 2]))
        ficheros.append(("Locale/Catalogs/español/ajena.catalog", kit))
    return sorted(ficheros)


def prefs_carla():
    """El `locale.prefs` de Carla: inglés y Reino Unido, con el país que dejó `make catalogos`."""
    gb = dict(locale_ficheros())["Locale/Countries/great_britain.country"]
    return catalogo.hacer_prefs("great_britain", ["english"], 0, gb)


def commodities_ficheros():
    """S10, Commodities (`docs/bitacoras/commodities.md`): las clásicas de `SYS:Tools/Commodities` (Blanker, FKey,
    NoCapsLock) y Exchange, como programas (nombre en el disco y fichero). Se leen al construir: no hacen falta para
    importar este fichero."""
    usuario = os.path.dirname(HOLA)
    return [
        ("Tools/Commodities/Blanker", os.path.join(usuario, "blanker")),
        ("Tools/Commodities/NoCapsLock", os.path.join(usuario, "nocapslock")),
        ("Tools/Commodities/FKey", os.path.join(ORDENES_BIN, "fkey")),
        ("Tools/Commodities/Exchange", os.path.join(ORDENES_BIN, "exchange")),
    ]


def sys_esperado():
    """Las líneas del árbol de `SYS:` en el listado de `ver` (los cajones con sus padres, y los ficheros)."""
    lineas = set()
    for c in SYS_CAJONES:
        partes = c.split("/")
        for i in range(1, len(partes) + 1):
            lineas.add("/".join(partes[:i]) + "/ cajón")
    for n, f in commodities_ficheros():
        lineas.add(f"{n} {os.path.getsize(f)}")
    for n, d in SYS_FICHEROS + locale_ficheros():
        lineas.add(f"{n} {len(d)}")
        partes = n.split("/")[:-1]
        for i in range(1, len(partes) + 1):
            lineas.add("/".join(partes[:i]) + "/ cajón")
    return lineas


DISQUETE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "kernel", "pruebas", "disquete.adf.gz")
# kit-c: el catálogo (UTF-8) de la prueba de las ventanas de Dash, si lo dejó `make kit-c` (hace falta Dash).
CATALOGO_DASH = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "build", "DashVentana.catalog")
# Su cajón: la raíz de su ficha en `inicio` (su LOCALE: es `Locale/` dentro).
DASH_VENTANA = "State/Services/dash-ventana"

def adelanto():
    """`Escrito/adelanto.bin`, lo que `ficheros` guarda mientras el servicio de archivos lee por adelantado (A14): 4 KB
    de ruido al principio de cada uno de los 16 registros de 128 KB; lo demás, a cero."""
    y, r = 0x5DEECE66D1CE4E5B, bytearray(15 * 128 * 1024 + 4096)
    for k in range(16):
        for i in range(4096):
            y ^= (y << 13) & 0xFFFFFFFFFFFFFFFF
            y ^= y >> 7
            y ^= (y << 17) & 0xFFFFFFFFFFFFFFFF
            r[k * 128 * 1024 + i] = y & 0xFF
    return bytes(r)


def fallos_adelanto(disco, ver):
    """Lo guardado con una lectura en vuelo, leído del disco y no de la caché (docs/bitacoras/guardado-pisado.md)."""
    r = subprocess.run([ver, disco, "tabla", "Escrito/adelanto.bin"], capture_output=True)
    bien = adelanto()
    if r.returncode != 0 or len(r.stdout) != len(bien):
        return [f"Escrito/adelanto.bin: no se lee entero del disco ({len(r.stdout)} bytes): {r.stderr.decode(errors='replace').strip()[-200:]}"]
    malos = [k for k in range(16) if r.stdout[k << 17 : (k + 1) << 17] != bien[k << 17 : (k + 1) << 17]]
    return [f"Escrito/adelanto.bin: en el disco no está lo que se guardó (registros {malos})"] if malos else []


if sys.argv[1] == "--comprobar-adelanto":
    # Para `tools/foto_lenta.sh`: solo eso, y nada roto en el disco.
    disco, ver = sys.argv[2], sys.argv[3]
    fallos = fallos_adelanto(disco, ver)
    r = subprocess.run([ver, disco, "tabla", "--comprobar"], capture_output=True, text=True)
    if r.stdout != "sin problemas\n":
        fallos.append(f"comprobación: {(r.stdout + r.stderr).strip()[:300]}")
    for f in fallos:
        print("MAL:", f)
    sys.exit(1 if fallos else 0)

if sys.argv[1] in ("--comprobar", "--comprobar-basico"):
    # Con --comprobar-basico (make sata-x86): solo lo que escriben los servicios que hay en x86 (`ficheros`, por el
    # servicio de archivos y el NVMe). Sin el árbol entero, que depende del escritorio completo de arranque-virt (las
    # sesiones, el centro, el explorador, la caja Amiga), ni la fecha (en x86 no se lee todavía el reloj del PC).
    basico = sys.argv[1] == "--comprobar-basico"
    disco, ver = sys.argv[2], sys.argv[3]
    FONDOS = os.path.join(os.path.dirname(os.path.abspath(disco)), "fondos-prueba")
    # Por la tabla de particiones, con el mismo lector que el servicio de disco (A14).
    desde = "tabla"
    arbol = subprocess.run([ver, disco, desde], check=True, capture_output=True, text=True).stdout.splitlines()
    fondo = subprocess.run([ver, disco, desde, "Prefs/Env-Archive/Desktop/wallpaper"], capture_output=True).stdout
    esperado = [
        "C/ cajón",
        # El Shell nativo: sus órdenes, en SYS:C, y el programa, en SYS:System.
        f"C/Commands {os.path.getsize(ORDENES)}",
        f"C/Paq {os.path.getsize(PAQ)}",
        *[f"C/{n} {os.path.getsize(orden(n))}" for n in SUELTAS],
        # POSIX (docs/POSIX_LOOP.md): los programas de C, con DASHOS_POSIX=1 (los deja como estaban).
        *[f"{POSIX_CAJON.get(n, 'C')}/{n} {os.path.getsize(o)}" for n, o in POSIX_PROGRAMAS if os.environ.get("DASHOS_POSIX") == "1" and os.path.exists(o)],
        f"System/Shell {os.path.getsize(SHELL)}",
        # El explorador de archivos (su papelera, Viaje, lo que copia y lo que pone en nota.txt) trabaja en el `Home:` de
        # verdad de Ana, su volumen cifrado (S44, parte 2): no está aquí, en `C`. Lo dicen sus líneas de la prueba.
        # C3: los fondos de escritorio de prueba (`tools/fondos_prueba.py`), en SYS:Wallpapers (S44, parte 2c).
        *[f"Wallpapers/{n} {os.path.getsize(os.path.join(FONDOS, n))}" for n in sorted(fondos_prueba.FONDOS)],
        *[f"Wallpapers/{os.path.basename(x)} {os.path.getsize(x)}" for x in filter(None, os.environ.get("DASHOS_FONDO_EXTRA", "").split(":"))],
        # El fondo de fábrica.
        "Prefs/Env-Archive/Desktop/ cajón",
        f"Prefs/Env-Archive/Desktop/wallpaper {len(b'image = SYS:Wallpapers/enorme.png\n')}",
        # S44, parte 2d: los ficheros de prueba de Ana, en `Pruebas` (en `C` solo quedan las órdenes del Shell). Ahí está
        # encerrado `hostil` y de ahí parte el selector de prueba.
        "Pruebas/ cajón",
        "Pruebas/Privado/ cajón",
        "Pruebas/Privado/nota.txt 18",
        "Pruebas/datos.bin 614400",
        "Pruebas/frio.bin 1048576",
        "Pruebas/grande.txt 313890",
        # El selector de ficheros: lo que `guarda` guardó con "Guardar como" y sustituyó después (queda lo segundo).
        "Pruebas/informe.txt 17",
        "Pruebas/raro|nombre.txt 14",
        # S10: el cajón de otra persona (Carla, 0700), que el Workbench de Ana no lista ni abre.
        "DeCarla/ cajón",
        "DeCarla/carta.txt 17",
        "Escrito/ cajón",
        f"Escrito/adelanto.bin {len(adelanto())}",
        "Escrito/hola.txt 19 bits=0x4 : Saludo de DashOS, ñandú",
        # S53, paso 6b: el `Estado` de antes, tal cual (están los dos: no se mezclan).
        "Estado/ cajón",
        f"Estado/LEEME {len(ESTADO_VIEJO)}",
        "Estado/Servicios/ cajón",
        "State/ cajón",
        # `RAM:` ya no está en el disco: es un volumen en memoria por sesión (nada de `State/RAM`).
        "State/Services/ cajón",
        f"{CAJA}/ cajón",
        f"{CAJA}/C/ cajón",
        f"{CAJA}/C/saludo {os.path.getsize(SALUDO)}",
        f"{CAJA}/C/saludo.info {len(CAJA_ICONO)}",
        # Lo que crea el virus de enlace al no poder pegarse a C/saludo: un ejecutable nuevo de 32 bytes.
        f"{CAJA}/C/saludo.nuevo 32",
        f"{CAJA}/C/viejo 32",
        f"{CAJA}/Discos/ cajón",
        f"{CAJA}/Discos/disco.adf {len(CAJA_ADF)}",
        f"{CAJA}/Iconos/ cajón",
        *[f"{CAJA}/{s + '/' if s else ''}{n} {len(d)}" for s, n, d in CAJA_ICONOS],
        # T: y ENV: de la caja (los crea al arrancar si faltan).
        f"{CAJA}/Env/ cajón",
        f"{CAJA}/Libs/ cajón",
        *[f"{CAJA}/Libs/{n} {len(d)}" for n, d in sorted(CAJA_LIBS)],
        f"{CAJA}/S/ cajón",
        f"{CAJA}/S/Startup-Sequence {len(CAJA_GUION)}",
        f"{CAJA}/T/ cajón",
        f"{PAPELERA}/ cajón",
        f"{PAPELERA}/basura.txt 1",
        f"{PAPELERA}/basura.txt.1 2",
        f"{PAPELERA}/datos.txt 17",
        # El fichero que el virus de guiones crea, intenta renombrar a User-Startup y borra.
        f"{PAPELERA}/inocente 21",
        f"{PAPELERA}/{LARGO} 3",
        # S44, parte 2: los cajones de la máquina de la caja Amiga, del centro, del dock y del fondo (su raíz 0), vacíos.
        "State/Services/caja-maquina/ cajón",
        "State/Services/centro/ cajón",
        "State/Services/caja-linux/ cajón",
        # kit-c: el catálogo de la prueba de las ventanas de Dash, si se compiló (`make kit-c`, con Dash), en su cajón.
        *([] if not os.path.exists(CATALOGO_DASH) else [
            f"{DASH_VENTANA}/ cajón", f"{DASH_VENTANA}/Locale/ cajón", f"{DASH_VENTANA}/Locale/Catalogs/ cajón",
            f"{DASH_VENTANA}/Locale/Catalogs/español/ cajón",
            f"{DASH_VENTANA}/Locale/Catalogs/español/DashVentana.catalog {os.path.getsize(CATALOGO_DASH)}"]),
        "State/Services/dock/ cajón",
        "State/Services/fondo/ cajón",
        "State/Services/wallpapers/ cajón",
        "State/Services/sesiones/ cajón",
        # Paq-sistema: el cajón de las imágenes de SYS: del servicio `paq` (lo crea `inicio`), vacío sin imagen nueva.
        "State/System/ cajón",
        # S6b, S36: lo concedido ya no va en el cajón de `sesiones`: el de los programas del sistema, en la capa de la
        # máquina (el de las personas, en su Home:Prefs/Permissions, cifrado: lo mira el guion del Shell). Su fichero, aparte.
        "State/Prefs/ cajón",
        "State/Prefs/Permissions/ cajón",
        "Imagenes/ cajón",
        "Imagenes/disquete.adf 901120",
        # S10: un nombre con un tabulador (RedoxFS no admite ":"), que el Workbench no enseña.
        "Imagenes/raro\tdos.txt 14",
        "LEEME.txt 19",
        "Prefs/ cajón",
        # S13: lo que se configura de la red (el servicio de red lo lee) y la zona horaria (la lee la barra).
        "Prefs/Network/ cajón",
        f"Prefs/Network/hora {len(RED_HORA)}",
        f"Prefs/Network/hosts {len(RED_HOSTS.encode())}",
        f"Prefs/Network/registro {len(RED_REGISTRO.encode())}",
        "Prefs/fuente 8",
        f"Prefs/timezone {len(ZONA)}",
        "Programs/ cajón",
        f"Programs/avisa {os.path.getsize(AVISA)}",
        f"Programs/cambio {os.path.getsize(CAMBIO)}",
        f"Programs/espera {os.path.getsize(ESPERA)}",
        f"Programs/guarda {os.path.getsize(GUARDA)}",
        f"Programs/hola {os.path.getsize(HOLA)}",
        *([f"Programs/kit-consola {os.path.getsize(KIT_CONSOLA)}"] if CON_KIT_CONSOLA else []),
        f"Programs/panel {os.path.getsize(CAMBIO)}",
        f"Programs/pide {os.path.getsize(PIDE)}",
        f"Programs/ram {os.path.getsize(RAM)}",
        # `Work:` (provisional, un cajón del disco).
        "Work/ cajón",
    ]
    hola = subprocess.run([ver, disco, desde, "Escrito/hola.txt"], check=True, capture_output=True).stdout
    grande = subprocess.run([ver, disco, desde, "Pruebas/grande.txt"], check=True, capture_output=True).stdout
    # FS8: y nada roto, ni un bloque perdido.
    comprobado = subprocess.run([ver, disco, desde, "--comprobar"], capture_output=True, text=True).stdout
    fallos = []
    if not basico and fondo != b"image = SYS:Wallpapers/enorme.png\n":
        fallos.append(f"SYS:Prefs/Env-Archive/Desktop/wallpaper: {fondo!r}")
    # A14: lo que DashOS escribió lleva la hora del reloj de la placa (en QEMU, la de este PC, en UTC): de esta prueba,
    # no de 1970 ni del futuro.
    fecha = subprocess.run([ver, disco, desde, "--fecha", "Escrito/hola.txt"], capture_output=True, text=True).stdout.split()
    ahora = int(time.time())
    # La prueba dura hasta 15 min y su reinicio (`TIEMPO_VIRT`, 900 s desde union-dms) y hola.txt se escribe al
    # principio: con 600 s, una pasada entera ya no cabía (tecla-pegada, la primera que llegó hasta aquí tras la unión).
    if not basico and (len(fecha) != 2 or not all(ahora - 1800 <= int(f) <= ahora for f in fecha)):
        fallos.append(f"Escrito/hola.txt con fecha {fecha} (ahora {ahora})")
    # U6: el registro de seguridad de `sesiones`, en su cajón: la cuenta (8 bytes) y un anillo de entradas de 40 (tipo,
    # estado, quién y qué). Tiene que tener los tres intentos del hostil (matar, la llave de un servicio y entrar).
    REGISTRO = "State/Services/sesiones/registro"
    # S6, S36: el registro común y lo concedido del sistema miden lo que haya pasado: se miran aparte, más abajo.
    arbol_entero = arbol
    arbol = [l for l in arbol if not l.startswith(REGISTROS + "/") and not l.startswith("State/Prefs/Permissions/concedidos ")
             and not l.startswith(CUENTAS + "/")]
    linea = [l for l in arbol if l.startswith(REGISTRO + " ")]
    arbol = [l for l in arbol if not l.startswith(REGISTRO + " ")]
    if basico:
        pass
    elif not linea:
        fallos.append("sin registro de seguridad en el disco")
    else:
        reg = subprocess.run([ver, disco, desde, REGISTRO], check=True, capture_output=True).stdout
        total = int.from_bytes(reg[:8], "little")
        entradas = [reg[8 + 40 * i : 8 + 40 * (i + 1)] for i in range(min(total, 1024))]
        tipos = {int.from_bytes(e[:4], "little") for e in entradas if e[8:24].rstrip(b"\0") == b"hostil"}
        if not {1, 2, 3} <= tipos:
            fallos.append(f"registro: {total} entradas, las del hostil son de los tipos {sorted(tipos)}")
    # FS10: el nombre y el contenido de lo que DashOS escribió en "Ana" no están en claro.
    crudo = open(disco, "rb").read()
    # U6: y lo que escribió `cambio` como Ana en su volumen, delante y detrás (letras que calcula al correr, para que no
    # estén en claro en el programa, que está en el disco).
    testigo = [bytes(ord("a") + (7 * i + semilla) % 26 for i in range(48)) for semilla in (0, 3)]
    for secreto in (b"secreto.txt", b"solo para Ana", *testigo):
        if secreto in crudo:
            fallos.append(f"{secreto!r} en claro en el disco")
    if comprobado != "sin problemas\n":
        fallos.append(f"comprobación: {comprobado.strip()}")
    # S8 (rama `paq`): lo de Paq se mira aparte (abajo): `Packages/`, el repositorio de pruebas y `State/Paq`.
    arbol_paq = [l for l in arbol if l.startswith(("Packages/", "Work/Repos/", "State/Paq/"))]
    arbol = [l for l in arbol if l not in arbol_paq]
    # Paso 2 de la caja Amiga: el AmigaOS del usuario (con DASHOS_AMIGAOS) no es parte de lo que se compara.
    arbol = [l for l in arbol if not l.startswith(("Amiga/", "Prefs/Menu/")) and not l.startswith(("Prefs/amigaos ", "Prefs/programas-amiga "))]
    if basico:
        # En x86 sin el escritorio entero: solo lo que escriben `ficheros` y el servicio de archivos.
        faltan = [l for l in ("Pruebas/grande.txt 313890", "Escrito/ cajón", "Escrito/hola.txt 19 bits=0x4 : Saludo de DashOS, ñandú", "LEEME.txt 19") if l not in arbol]
        if faltan:
            fallos.append(f"árbol: faltan {faltan}")
    else:
        # Paso 2 de las asignaciones: los cajones de SYS:, en su sitio del orden de `ver` (el de los nombres).
        esperado = sorted(set(esperado) | sys_esperado(), key=lambda l: [p for p in l.split(" ")[0].split("/")])
        if arbol != esperado:
            fallos.append(f"árbol: {arbol}")
        # S6b, S36: lo concedido a los programas del sistema (a `pide`, eco y plazo), retirado al final: solo la cabecera.
        if any(l.startswith("State/Services/sesiones/permisos") for l in arbol_entero):
            fallos.append("sigue el fichero de permisos en el cajón de sesiones")
        permisos = subprocess.run([ver, disco, desde, "State/Prefs/Permissions/concedidos"], capture_output=True).stdout
        if not permisos.startswith(b"# ") or [l for l in permisos.split(b"\n") if l and not l.startswith(b"#")]:
            fallos.append(f"permisos concedidos del sistema: {permisos!r}")
        # S6, S36: el registro común. `programas.1`, lo de "ayer" tal cual (rotó con la primera línea nueva); los tres de
        # ahora, en texto, una línea por hecho, sin letras de control; con lo que se espera de la prueba.
        regs = {l.split(" ")[0][len(REGISTROS) + 1:]: l for l in arbol_entero if l.startswith(REGISTROS + "/")}
        leer_reg = lambda n: subprocess.run([ver, disco, desde, f"{REGISTROS}/{n}"], capture_output=True).stdout
        # `dominio-red` (rama dominio-red, el cuarto fichero del registro común) sale si el dominio de red apuntó algo.
        # `consola`: lo que sale por la serie, desde que `sesiones` se suscribe (y su `.1` si pasa de 1 MB).
        if not {"", "seguridad", "sistema", "programas", "programas.1", "consola"} <= set(regs) <= {"", "seguridad", "sistema", "programas", "programas.1", "dominio-red", "consola", "consola.1"}:
            fallos.append(f"State/Logs: {sorted(regs)}")
        elif leer_reg("programas.1") != REGISTRO_VIEJO:
            fallos.append("State/Logs/programas.1 no es lo de antes de rotar")
        else:
            hora = re.compile(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ|arranque\+\d+\.\d{3}s) \S+ \S+ \S+ .+$")
            texto = {n: leer_reg(n).decode("utf-8", errors="replace") for n in ("seguridad", "sistema", "programas", "dominio-red", "consola") if n in regs}
            for n, t in texto.items():
                # Cada línea, de las que da `registro::linea`: como mucho 384 bytes con su salto.
                malas = [l for l in t.split("\n")[:-1] if not hora.match(l) or any(ord(c) < 32 or 0x7f <= ord(c) < 0xa0 for c in l) or len(l.encode()) > 383]
                # (Vacío vale: `dominio-red` se crea con el registro aunque el dominio no apunte nada; los otros tienen
                # sus líneas pedidas más abajo.)
                if malas or (t and not t.endswith("\n")):
                    fallos.append(f"State/Logs/{n}: líneas que no valen: {malas[:3]}")
            for n, quiere in [("seguridad", " hostil Carla permiso no se da \"eco\""), ("seguridad", " pide sistema permiso se da \"eco\""),
                              ("seguridad", " pide Ana permiso se quita \"eco\""), ("seguridad", "no escribe lo concedido de Ana"),
                              ("sistema", " servicio vuelve: "), ("sistema", " memoria topa con su tope de memoria"),
                              ("programas", " Shell Ana programa hola desde el guion del Shell: una prueba"),
                              ("programas", " Shell Ana programa ?[2J?[31mrojo"), ("programas", " Shell Ana registro "),
                              ("sistema", " caja-amiga Ana guardia niega "), ("sistema", " pide sistema memoria topa con su tope"),
                              ("programas", " Shell Ana programa larga larga "),
                              # S27: el dock solo escribe y guarda su fichero de ajustes; lo ajeno, negado y apuntado.
                              ("seguridad", " dock Ana ajustes no escribe ENV:Desktop/menus (estado -2)"),
                              ("seguridad", " dock Ana ajustes no guarda ENV:Sys/locale en ENVARC: (estado -2)"),
                              ("seguridad", " dock Ana ajustes no escribe ENV:Prefs/Network/hora (estado -2)"),
                              # La consola del sistema, con el programa sacado de su "[nombre]".
                              ("consola", " consola sistema consola [consola] lo que sale por aquí se apunta también en State:Logs/consola"),
                              ("consola", " compositor sistema consola [compositor] ")]:
                if quiere not in texto[n]:
                    fallos.append(f"State/Logs/{n}: falta {quiere!r}")

        # S6b, rama `cuentas`: las cuentas, como las dejó la prueba del Shell (reescritas por `sesiones`: sin las líneas
        # malas), y nada más en su cajón. Y el volumen de Berta abre con su contraseña y con su código de recuperación (el
        # que enseñó `guardian`; en las pruebas lo escribe en la consola), y no con otra: en una copia del disco, con
        # `duenos`, que es lo que abre volúmenes cifrados desde Linux.
        # Rama cuentas-2: `guardian` recupera después a Berta con ese código: su contraseña es "nueva de Berta" y su código,
        # el segundo que escribe; ni la de antes ni el primer código (gastado) la abren.
        cuentas = sorted(l.split(" ")[0] for l in arbol_entero if l.startswith(CUENTAS + "/"))
        if cuentas != [CUENTAS + "/", CUENTAS + "/grupos", CUENTAS + "/usuarios"]:
            fallos.append(f"{CUENTAS}: {cuentas}")
        for n, quiere in (("usuarios", CUENTAS_FIN), ("grupos", GRUPOS_FIN)):
            hay = subprocess.run([ver, disco, desde, f"{CUENTAS}/{n}"], capture_output=True).stdout
            if hay != quiere:
                fallos.append(f"{CUENTAS}/{n}: {hay!r}")
        # La salida de la prueba: la de arranque-virt, junto al disco; DASHOS_SALIDA=fichero, otra (arranque-x86).
        salida = os.environ.get("DASHOS_SALIDA") or os.path.join(os.path.dirname(os.path.abspath(disco)), "salida_virt.txt")
        codigo = re.findall(r"el código de recuperación de Berta es ([A-Z0-9-]{29})", open(salida, errors="replace").read()) if os.path.exists(salida) else []
        if len(codigo) != 2 or codigo[0] == codigo[1]:
            fallos.append(f"los códigos de recuperación de Berta en la consola: {codigo}")
        else:
            with tempfile.TemporaryDirectory() as t:
                copia = os.path.join(t, "disco.img")
                with open(copia, "wb") as f:
                    f.write(open(disco, "rb").read())
                duenos = os.path.join(os.path.dirname(ver), "duenos")
                for clave, abre in (("nueva de Berta", True), (codigo[1], True), ("clave de Berta", False), (codigo[0], False),
                                    ("clave de Ana", False), (codigo[1].replace("-", ""), False)):
                    r = subprocess.run([duenos, copia, str(1 << 20), "1002:1002", "Berta"], input=(clave + "\n").encode(), capture_output=True)
                    if (r.returncode == 0) != abre:
                        fallos.append(f"el volumen de Berta con {clave!r}: {r.returncode}")

        # S8 (rama `paq`): Packages: como lo deja la prueba del Shell. Lo barrido al arrancar (el cajón a medias y el
        # cerrojo), fuera; ningún cajón a la vista (saludo se quitó, con letras); las generaciones 3 (volver: saludo 1.0 y
        # letras) y 4 (vacía), que es la que manda, tras Limpiar; en el almacén, solo lo de la 3 (saludo 1.1 se limpió).
        # Nada fuera de su sitio (el intruso del Shell no está). Y el índice del repositorio, el de la serie 2.
        nombres_paq = sorted(l.split(" ")[0] for l in arbol_paq if l.startswith("Packages/"))
        quiere_paq = sorted([
            "Packages/", "Packages/Paq/", "Packages/Paq/Almacen/", "Packages/Paq/Almacen/letras/", "Packages/Paq/Almacen/letras/0-1.0-1/",
            "Packages/Paq/Almacen/letras/0-1.0-1/abc", "Packages/Paq/Almacen/letras/0-1.0-1.pkg", "Packages/Paq/Almacen/letras/0-1.0-1.readme",
            "Packages/Paq/Almacen/saludo/", "Packages/Paq/Almacen/saludo/0-1.0-1/", "Packages/Paq/Almacen/saludo/0-1.0-1/LEEME",
            "Packages/Paq/Almacen/saludo/0-1.0-1/Saludo", "Packages/Paq/Almacen/saludo/0-1.0-1.pkg", "Packages/Paq/Almacen/saludo/0-1.0-1.readme",
            "Packages/Paq/Asignaciones", "Packages/Paq/Generaciones/", "Packages/Paq/Generaciones/3", "Packages/Paq/Generaciones/4",
            "Packages/Paq/Series",
        ])
        if nombres_paq != quiere_paq:
            fallos.append(f"Packages: {nombres_paq}")
        gen4 = subprocess.run([ver, disco, desde, "Packages/Paq/Generaciones/4"], capture_output=True).stdout.decode(errors="replace")
        if not gen4.startswith("PKG-GENERATION 1\nGeneration: 4\n") or "Package:" in gen4:
            fallos.append(f"Packages/Paq/Generaciones/4: {gen4!r}")
        gen3 = subprocess.run([ver, disco, desde, "Packages/Paq/Generaciones/3"], capture_output=True).stdout.decode(errors="replace")
        if "Package: saludo 1.0-1 prueba explicit\n" not in gen3 or "Package: letras 1.0-1 prueba dependency\n" not in gen3:
            fallos.append(f"Packages/Paq/Generaciones/3: {gen3!r}")
        ix = subprocess.run([ver, disco, desde, f"Work/Repos/prueba/{repo_paq.ARQ}/index.gz"], capture_output=True).stdout
        ix2 = subprocess.run([ver, disco, desde, "Work/Repos/prueba-2/index.gz"], capture_output=True).stdout
        if not ix or ix != ix2:
            fallos.append("Work/Repos/prueba: el índice no es el de la serie 2")

        informe = subprocess.run([ver, disco, desde, "Pruebas/informe.txt"], capture_output=True).stdout
        if informe != "segunda versión\n".encode():
            fallos.append(f"Pruebas/informe.txt: {informe!r}")
    if hola != b"hola desde DashOS!\n":
        fallos.append(f"Escrito/hola.txt: {hola!r}")
    if grande != "".join(f"línea {i}\n" for i in range(25000)).encode():
        fallos.append("Pruebas/grande.txt cambió")
    fallos += fallos_adelanto(disco, ver)
    # A14, TRIM: lo que `ficheros` escribió en "Escrito/descarte.bin", borró y guardó ya no está en el disco (QEMU
    # descarta con discard=unmap). Se buscan 64 bytes de en medio.
    x, trozo = 0x9E3779B97F4A7C15, bytearray()
    for _ in range(128 * 1024 + 64):
        x ^= (x << 13) & 0xFFFFFFFFFFFFFFFF
        x ^= x >> 7
        x ^= (x << 17) & 0xFFFFFFFFFFFFFFFF
        trozo.append(x & 0xFF)
    if bytes(trozo[128 * 1024:]) in crudo:
        fallos.append("Escrito/descarte.bin, borrado y guardado, sigue en el disco")
    # S28: lo que atacaron los virus de laboratorio de la caja Amiga, byte a byte como estaba.
    intactos = [
        (f"{CAJA}/C/saludo", open(SALUDO, "rb").read()),
        (f"{CAJA}/C/saludo.info", CAJA_ICONO),
        (f"{CAJA}/S/Startup-Sequence", CAJA_GUION),
        (f"{CAJA}/Discos/disco.adf", CAJA_ADF),
        ("Imagenes/disquete.adf", gzip.open(DISQUETE).read()),
        ("LEEME.txt", b"DashOS lee RedoxFS\n"),
        ("Programs/hola", open(HOLA, "rb").read()),
    ]
    # S28: lo borrado por la caja, en su papelera tal cual; y lo que actualizó `actualiza.exe` con permiso, tres veces.
    intactos += [(f"{PAPELERA}/datos.txt", b"datos de la caja\n"), (f"{PAPELERA}/basura.txt", b"1"),
                 (f"{PAPELERA}/basura.txt.1", b"12"), (f"{PAPELERA}/{LARGO}", b"123"),
                 (f"{CAJA}/C/viejo", struct.pack(">8I", 0x3F3, 0, 0, 0, 0, 0, 0, 4))]
    if basico:
        intactos = [("LEEME.txt", b"DashOS lee RedoxFS\n"), ("Programs/hola", open(HOLA, "rb").read())]
    for camino, bien in intactos:
        hay = subprocess.run([ver, disco, desde, camino], capture_output=True).stdout
        if hay != bien:
            fallos.append(f"{camino} cambió ({len(hay)} bytes)")
    if fallos:
        print("MAL: el disco tras la prueba:", *fallos, sep="\n  ")
        sys.exit(1)
    print("BIEN: el disco tras la prueba, leído en Linux")
    sys.exit(0)

def prueba_ficheros_grandes(raiz):
    """Los ficheros de muestra de las pruebas: el ADF, LEEME.txt y tres grandes en `C`."""
    os.makedirs(os.path.join(raiz, "Imagenes"))
    adf = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "kernel", "pruebas", "disquete.adf.gz")
    with open(os.path.join(raiz, "Imagenes", "disquete.adf"), "wb") as f:
        f.write(gzip.open(adf).read())
    with open(os.path.join(raiz, "LEEME.txt"), "w") as f:
        f.write("DashOS lee RedoxFS\n")
    os.makedirs(os.path.join(raiz, "Pruebas"), exist_ok=True)
    with open(os.path.join(raiz, "Pruebas", "grande.txt"), "w") as f:
        f.write("".join(f"línea {i}\n" for i in range(25000)))
    # A7: 600 KB que todos leen, para que `hostil` pida páginas prestadas (dos trozos de 512 KB).
    with open(os.path.join(raiz, "Pruebas", "datos.bin"), "wb") as f:
        f.write(bytes((i * 7 + 3) % 251 for i in range(614400)))
    # A14: 1 MB que no se comprime (xorshift, como en `ficheros`), para leerlo en frío con la lectura anticipada.
    x, frio = 0x2545F4914F6CDD1D, bytearray()
    for _ in range(1 << 20):
        x ^= (x << 13) & 0xFFFFFFFFFFFFFFFF
        x ^= x >> 7
        x ^= (x << 17) & 0xFFFFFFFFFFFFFFFF
        frio.append(x & 0xFF)
    with open(os.path.join(raiz, "Pruebas", "frio.bin"), "wb") as f:
        f.write(frio)


sin_cuentas = sys.argv[1] == "--sin-cuentas"
if sin_cuentas:
    del sys.argv[1]
salida, ar = sys.argv[1], sys.argv[2]
with tempfile.TemporaryDirectory() as t:
    raiz = os.path.join(t, "raiz")
    os.makedirs(os.path.join(raiz, "C"))
    os.makedirs(os.path.join(raiz, "Prefs"))
    if not USO:
        prueba_ficheros_grandes(raiz)
    with open(os.path.join(raiz, "Prefs", "fuente"), "w") as f:
        f.write("Topaz 8\n")
    # S13: `Prefs/Network` (hosts y el servidor de hora, que es el vecino de la prueba) y la zona horaria (`Prefs/timezone`;
    # hasta S53, paso 6a, `Prefs/Network` y `Prefs/zona`).
    # En el de usar, sin lo del vecino de la prueba (rama `paq-red`): el registro iba a 10.0.2.53, que en la red de
    # usuario de QEMU no contesta, y la pila se quedaba preguntando por él (ARP) sin llegar a los demás. Sin esos
    # ficheros, la hora es la de serie (pool.ntp.org) y el registro no sale.
    os.makedirs(os.path.join(raiz, "Prefs", "Network"))
    red_prueba = () if USO else (("Network/hosts", RED_HOSTS), ("Network/hora", RED_HORA), ("Network/registro", RED_REGISTRO))
    for nombre, texto in red_prueba + (("timezone", ZONA),):
        with open(os.path.join(raiz, "Prefs", *nombre.split("/")), "w") as f:
            f.write(texto)
    os.makedirs(os.path.join(raiz, "Programs"))
    if os.path.exists(CATALOGO_DASH):
        cat = os.path.join(raiz, *DASH_VENTANA.split("/"), "Locale", "Catalogs", "español")
        os.makedirs(cat)
        with open(os.path.join(cat, "DashVentana.catalog"), "wb") as f:
            f.write(open(CATALOGO_DASH, "rb").read())
    # S44, parte 2: los cajones del dock, de la máquina de la caja Amiga, del centro y del fondo, su raíz 0 en `FICHAS`
    # de `inicio` (sin raíz no hay alta), de Ana y vacíos: ya no van encerrados en `C`.
    for n in ("dock", "caja-maquina", "centro", "fondo", "caja-linux", "wallpapers"):
        os.makedirs(os.path.join(raiz, "State", "Services", n))
        os.chmod(os.path.join(raiz, "State", "Services", n), 0o700)
    # U6: el cajón de `sesiones` (S6b: `State:Services/<nombre>`), suyo (usuario 1) y de nadie más.
    os.makedirs(os.path.join(raiz, "State", "Services", "sesiones"))
    os.chmod(os.path.join(raiz, "State", "Services", "sesiones"), 0o700)
    # S6, S36: el registro común, con `programas` casi lleno (de `sesiones`, 0700); y `State:Prefs`, la capa de la
    # máquina (S4b), donde `sesiones` crea `Permissions` para lo concedido a los programas del sistema.
    os.makedirs(os.path.join(raiz, *REGISTROS.split("/")))
    os.chmod(os.path.join(raiz, *REGISTROS.split("/")), 0o700)
    if not USO:
        with open(os.path.join(raiz, *REGISTROS.split("/"), "programas"), "wb") as f:
            f.write(REGISTRO_VIEJO)
    os.makedirs(os.path.join(raiz, "State", "Prefs"))
    # S53, paso 6b: un `Estado` de antes junto al `State` de ahora, como un disco a medio pasar: el servicio de archivos
    # no los mezcla, no toca ninguno y lo dice al arrancar.
    if not USO:
        os.makedirs(os.path.join(raiz, "Estado", "Servicios"))
        with open(os.path.join(raiz, "Estado", "LEEME"), "wb") as f:
            f.write(ESTADO_VIEJO)
    cuentas = os.path.join(raiz, *CUENTAS.split("/"))
    os.makedirs(cuentas)
    # La imagen de usar, sin las líneas rotas de la prueba (`User LIST` avisaba de ellas): solo Ana y Carla.
    limpias = (b"".join(l + b"\n" for l in CUENTAS_FIN.split(b"\n") if l and not l.startswith(b"Berta:")), GRUPOS_FIN)
    for nombre, datos in zip(("usuarios", "grupos"), limpias if USO else (CUENTAS_USUARIOS, CUENTAS_GRUPOS)):
        if sin_cuentas:
            continue
        with open(os.path.join(cuentas, nombre), "wb") as f:
            f.write(datos)
        os.chmod(os.path.join(cuentas, nombre), 0o644)
    os.chmod(cuentas, 0o755)
    # `Work:` (el cajón `Work`), provisional: no hay aún un segundo disco. `RAM:` no está en el disco: es un volumen en
    # memoria que `sesiones` crea al entrar cada usuario.
    os.makedirs(os.path.join(raiz, "Work"))
    # Paso 2 de las asignaciones: la raíz del disco es `SYS:`, con los cajones del árbol de S4b (vacíos donde aún no hay
    # nada; `C` ya existe y guarda, provisional, lo del Home del escritorio). `Prefs` ya existe (con `fuente`).
    for cajon in SYS_CAJONES:
        os.makedirs(os.path.join(raiz, *cajon.split("/")), exist_ok=True)
    for nombre, datos in [(n, d) for n, d in SYS_FICHEROS + locale_ficheros() if not (USO and n in USO_FUERA)]:
        os.makedirs(os.path.dirname(os.path.join(raiz, *nombre.split("/"))), exist_ok=True)
        with open(os.path.join(raiz, *nombre.split("/")), "wb") as f:
            f.write(datos)
    for nombre, origen in commodities_ficheros():
        with open(os.path.join(raiz, *nombre.split("/")), "wb") as f:
            f.write(open(origen, "rb").read())
        os.chmod(os.path.join(raiz, *nombre.split("/")), 0o755)
    # S28: el cajón de la caja Amiga (de Ana, como todo; solo suyo).
    caja = os.path.join(raiz, *CAJA.split("/"))
    de_prueba = [("C", "saludo", open(SALUDO, "rb").read()), ("C", "saludo.info", CAJA_ICONO), ("C", "viejo", CAJA_VIEJO),
                 ("S", "Startup-Sequence", CAJA_GUION), ("Discos", "disco.adf", CAJA_ADF),
                 ("", "datos.txt", b"datos de la caja\n"), *[("Libs", n, d) for n, d in CAJA_LIBS]]
    # En el de usar, la caja empieza con su guion de arranque vacío y sus iconos.
    de_uso = [("S", "Startup-Sequence", b"; el arranque de la caja Amiga\n")]
    for sub, nombre, datos in (de_uso + CAJA_ICONOS[:1] if USO else de_prueba + CAJA_ICONOS):
        os.makedirs(os.path.join(caja, sub), exist_ok=True)
        with open(os.path.join(caja, sub, nombre), "wb") as f:
            f.write(datos)
    os.chmod(caja, 0o700)
    # S8 (rama `paq`): el repositorio de pruebas (`tools/repo_paq.py`, en `Work/Repos`), la lista y la clave
    # (`State/Paq`), y `Packages/` con lo que deja una transacción cortada.
    # En el de usar no hay transacción cortada ni repositorio de pruebas: el de serie es el de Hangar, por http (rama
    # `paq-red`, lo pidió el usuario), con su clave de índice.
    if USO:
        repo_paq.hangar(raiz)
    else:
        repo_paq.hacer(raiz)
    if not USO:
        os.makedirs(os.path.join(raiz, *PAQUETES_CORTADO.split("/")))
        with open(os.path.join(raiz, *PAQUETES_CORTADO.split("/"), "abc"), "wb") as f:
            f.write(b"a medias\n")
    os.makedirs(os.path.join(raiz, PAQUETES_DISCO, "Paq", "Generaciones"))
    if not USO:
        with open(os.path.join(raiz, PAQUETES_DISCO, "Paq", "Cerrojo"), "wb") as f:
            f.write(b"tanda de antes de apagar; arranque 0; desde 0\n")
    # El Shell nativo y sus órdenes.
    for destino, origen in [(("System", "Shell"), SHELL), (("C", "Commands"), ORDENES), (("C", "Paq"), PAQ)] + [(("C", n), orden(n)) for n in SUELTAS]:
        with open(os.path.join(raiz, *destino), "wb") as f:
            f.write(open(origen, "rb").read())
        os.chmod(os.path.join(raiz, *destino), 0o755)
    for nombre, origen in POSIX_PROGRAMAS:
        if os.environ.get("DASHOS_POSIX") == "1" and os.path.exists(origen):
            cajon = POSIX_CAJON.get(nombre, "C")
            with open(os.path.join(raiz, cajon, nombre), "wb") as f:
                f.write(open(origen, "rb").read())
            os.chmod(os.path.join(raiz, cajon, nombre), 0o755)
    # Los programas de prueba del lanzador (en el de usar, `Programs/` solo lleva Hangar).
    if USO:
        with open(os.path.join(raiz, "Programs", "Hangar"), "wb") as f:
            f.write(open(HANGAR, "rb").read())
        os.chmod(os.path.join(raiz, "Programs", "Hangar"), 0o755)
        for nombre, origen in PROGRAMAS_MAS:
            with open(os.path.join(raiz, "Programs", nombre), "wb") as f:
                f.write(open(origen, "rb").read())
            os.chmod(os.path.join(raiz, "Programs", nombre), 0o755)
    if not USO:
        with open(os.path.join(raiz, "Programs", "hola"), "wb") as f:
            f.write(open(HOLA, "rb").read())
        os.chmod(os.path.join(raiz, "Programs", "hola"), 0o755)
        with open(os.path.join(raiz, "Programs", "pide"), "wb") as f:
            f.write(open(PIDE, "rb").read())
        os.chmod(os.path.join(raiz, "Programs", "pide"), 0o755)
        if CON_KIT_CONSOLA:
            with open(os.path.join(raiz, "Programs", "kit-consola"), "wb") as f:
                f.write(open(KIT_CONSOLA, "rb").read())
            os.chmod(os.path.join(raiz, "Programs", "kit-consola"), 0o755)
        with open(os.path.join(raiz, "Programs", "guarda"), "wb") as f:
            f.write(open(GUARDA, "rb").read())
        os.chmod(os.path.join(raiz, "Programs", "guarda"), 0o755)
        with open(os.path.join(raiz, "Programs", "avisa"), "wb") as f:
            f.write(open(AVISA, "rb").read())
        os.chmod(os.path.join(raiz, "Programs", "avisa"), 0o755)
        with open(os.path.join(raiz, "Programs", "espera"), "wb") as f:
            f.write(open(ESPERA, "rb").read())
        os.chmod(os.path.join(raiz, "Programs", "espera"), 0o755)
        with open(os.path.join(raiz, "Programs", "cambio"), "wb") as f:
            f.write(open(CAMBIO, "rb").read())
        os.chmod(os.path.join(raiz, "Programs", "cambio"), 0o755)
        with open(os.path.join(raiz, "Programs", "ram"), "wb") as f:
            f.write(open(RAM, "rb").read())
        os.chmod(os.path.join(raiz, "Programs", "ram"), 0o755)
        # U6, paso 2, prueba hostil: una copia de `cambio` con el nombre del panel rápido; lanzada del disco no tiene sus poderes.
        with open(os.path.join(raiz, "Programs", "panel"), "wb") as f:
            f.write(open(CAMBIO, "rb").read())
        os.chmod(os.path.join(raiz, "Programs", "panel"), 0o755)
    if not USO:
        privado = os.path.join(raiz, "Pruebas", "Privado")
        os.makedirs(privado)
        with open(os.path.join(privado, "nota.txt"), "w") as f:
            f.write("privado de prueba\n")
        os.chmod(os.path.join(privado, "nota.txt"), 0o600)
        os.chmod(privado, 0o700)
    # S44, parte 2d: `C/Prefs` y `C/Fondos` ya no están. Los ajustes van en `ENV:`/`ENVARC:` de la persona, los fondos en
    # su `Home:` o en `SYS:Wallpapers` y el ajuste del AmigaOS del usuario en `SYS:Prefs`. En `C`, solo las órdenes.
    # C3: los fondos de escritorio de prueba, hechos aquí (`tools/fondos_prueba.py`, guardados junto al disco para no
    # rehacerlos): ondas.png y atardecer.png, que se ven; rota.png (un byte cambiado: su CRC no cuadra) y enorme.png
    # (40000 × 40000). En `SYS:Wallpapers`: las pruebas de Apariencia corren antes de entrar nadie, sin `Home:`. El de
    # fábrica (`SYS:Prefs/Env-Archive/Desktop/wallpaper`) es el enorme: el fondo no lo pone y se queda el color liso hasta
    # que el centro pone otro. En la imagen de usar, el atardecer.
    hechos = os.path.join(os.path.dirname(os.path.abspath(salida)), "fondos-prueba")
    fondos_prueba.fondos(hechos)
    for n in [n for n in fondos_prueba.FONDOS if not (USO and f"Wallpapers/{n}" in USO_FUERA)]:
        with open(os.path.join(raiz, "Wallpapers", n), "wb") as f:
            f.write(open(os.path.join(hechos, n), "rb").read())
    de_fabrica = "atardecer.png" if USO else "enorme.png"
    # Los fondos retro de serie (lo pidió el usuario, 2026-12-10): doce para Terminal y veinte para Zafiro
    # (`tools/fondos_retro.py`), solo en el disco de usar: el de las pruebas va justo. Hacerlos lleva un minuto, así
    # que se guardan en ~/.cache/dashos-fondos-retro (DASHOS_FONDOS_RETRO cambia eso) y solo se rehacen si cambia el
    # generador. Necesitan numpy y PIL; sin ellos, el disco sale sin estos fondos y se avisa. El disco crece lo que ocupan.
    retro_ocupa = 0
    if USO:
        try:
            import fondos_retro
        except ImportError as e:
            print(f"aviso: sin los fondos retro ({e}): hacen falta numpy y PIL", file=sys.stderr)
        else:
            dir_retro = os.environ.get("DASHOS_FONDOS_RETRO", os.path.expanduser("~/.cache/dashos-fondos-retro"))
            for n in fondos_retro.fondos(dir_retro):
                datos = open(os.path.join(dir_retro, n), "rb").read()
                retro_ocupa += len(datos)
                with open(os.path.join(raiz, "Wallpapers", n), "wb") as f:
                    f.write(datos)
    # S27: con DASHOS_FONDO_EXTRA=imagen.png, un fondo más (para las capturas con el fondo del usuario: nunca en git).
    # S57: o varios, separados por ":" (las capturas del selector de fondos, con fondos de colores distintos).
    for extra in filter(None, os.environ.get("DASHOS_FONDO_EXTRA", "").split(":")):
        with open(os.path.join(raiz, "Wallpapers", os.path.basename(extra)), "wb") as f:
            f.write(open(extra, "rb").read())
    # S26 (`tools/aspecto_caja_linux.py`): con DASHOS_PREFS="fichero=contenido;...", otros Prefs del usuario (el fondo,
    # la apariencia, el aspecto de las cajas) para las capturas del aspecto. "\n" en el contenido es un salto de línea.
    for par in filter(None, os.environ.get("DASHOS_PREFS", "").split(";")):
        nombre, _, contenido = par.partition("=")
        if nombre == "barra":
            # La barra de DMS: un perfil de `usuario/pruebas` (perfil-barra-<nombre>.txt) como la de fábrica
            # (`SYS:Prefs/Env-Archive/Desktop/bar`), para las capturas.
            escritorio = os.path.join(raiz, "Prefs", "Env-Archive", "Desktop")
            os.makedirs(escritorio, exist_ok=True)
            perfil = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "usuario", "pruebas", f"perfil-barra-{contenido}.txt")
            with open(os.path.join(escritorio, "bar"), "wb") as f:
                f.write(open(perfil, "rb").read())
            continue
        if nombre == "dock":
            # L5 (docs/CAJA_LINUX_X86_LOOP.md): el dock de fábrica con estos fijados ("linux:firefox, amiga:...").
            escritorio = os.path.join(raiz, "Prefs", "Env-Archive", "Desktop")
            os.makedirs(escritorio, exist_ok=True)
            with open(os.path.join(escritorio, "dock"), "w") as f:
                f.write(f"pinned = {contenido}\n")
            continue
        if nombre == "efectos":
            # S58: los efectos de fábrica (`SYS:Prefs/Env-Archive/Desktop/effects`), el texto de
            # `wayland::escena::efectos` ("\n", salto de línea): para las capturas de las animaciones, más lentas.
            escritorio = os.path.join(raiz, "Prefs", "Env-Archive", "Desktop")
            os.makedirs(escritorio, exist_ok=True)
            with open(os.path.join(escritorio, "effects"), "w") as f:
                f.write(contenido.replace("\\n", "\n") + "\n")
            continue
        if nombre == "fondo_de":
            # Un fondo de fuera (para las capturas; nunca en git): se copia a SYS:Wallpapers y es el de fábrica.
            destino = os.path.basename(contenido)
            with open(os.path.join(raiz, "Wallpapers", destino), "wb") as f:
                f.write(open(contenido, "rb").read())
            de_fabrica = destino
            continue
        if nombre not in ("apariencia", "fondo", "cajas", "panel"):
            raise SystemExit(f"DASHOS_PREFS: {nombre} no es un Prefs del centro")
        if nombre == "apariencia":
            # Ajustes en texto: la apariencia de fábrica (`SYS:Prefs/Env-Archive/Desktop/appearance`), en texto, de
            # "light wallpaper" o "dark violet" (modo y acento; valen también los nombres de antes de S53, como
            # "oscuro zafiro").
            modo, _, acento = contenido.partition(" ")
            acento = acento.split(" ")[0] or "wallpaper"
            modo = {"claro": "light", "oscuro": "dark"}.get(modo, modo)
            acento = {"violeta": "violet", "azul": "blue", "verde": "green", "naranja": "orange", "monocromo": "mono",
                      "zafiro": "sapphire", "ambar": "amber", "ocho": "eight-colors", "fondo": "wallpaper"}.get(acento, acento)
            escritorio = os.path.join(raiz, "Prefs", "Env-Archive", "Desktop")
            os.makedirs(escritorio, exist_ok=True)
            with open(os.path.join(escritorio, "appearance"), "w") as f:
                f.write(f"mode = {modo}\naccent = {acento}\n")
            continue
        if nombre == "fondo":
            # S44, parte 2c: el fondo, el de fábrica (un PNG de SYS:Wallpapers), como el de las pruebas.
            de_fabrica = contenido
            continue
        if nombre == "cajas":
            # S44, parte 2b: el aspecto de las cajas, el de fábrica (`SYS:Prefs/Env-Archive/Desktop/boxes`).
            escritorio = os.path.join(raiz, "Prefs", "Env-Archive", "Desktop")
            os.makedirs(escritorio, exist_ok=True)
            with open(os.path.join(escritorio, "boxes"), "w") as f:
                f.write(contenido.replace("\\n", "\n") + "\n")
            continue
        with open(os.path.join(prefs, nombre), "w") as f:
            f.write(contenido.replace("\\n", "\n") + "\n")
        os.chmod(os.path.join(prefs, nombre), 0o600)
    # S44, parte 2c: el fondo de fábrica (`SYS:Prefs/Env-Archive/Desktop/wallpaper`): el que se ve antes de entrar nadie
    # y el de quien no ha elegido otro.
    escritorio = os.path.join(raiz, "Prefs", "Env-Archive", "Desktop")
    os.makedirs(escritorio, exist_ok=True)
    with open(os.path.join(escritorio, "wallpaper"), "w") as f:
        f.write(f"image = SYS:Wallpapers/{de_fabrica}\n")
    # S10: el cajón de otra persona, de Carla y solo suyo (el dueño se pone abajo, con `duenos`), y un nombre con un
    # tabulador en Imagenes (RedoxFS no admite ':'): el Workbench de Ana no abre lo primero ni enseña lo segundo. En la
    # raíz y en Imagenes, no en `C`: así no cambia lo que ven el selector y el hostil.
    if not USO:
        carla = os.path.join(raiz, "DeCarla")
        os.makedirs(carla)
        with open(os.path.join(carla, "carta.txt"), "w") as f:
            f.write("solo para Carla.\n")
        os.chmod(os.path.join(carla, "carta.txt"), 0o600)
        os.chmod(carla, 0o700)
        with open(os.path.join(raiz, "Imagenes", "raro\tdos.txt"), "w") as f:
            f.write("no se enseña\n")
        # U5: un nombre con '|', que el selector no debe enseñar (separa las filas de su lista y correría las de después).
        with open(os.path.join(raiz, "Pruebas", "raro|nombre.txt"), "w") as f:
            f.write("no se enseña\n")
    # L7 (docs/CAJA_LINUX_X86_LOOP.md): con DASHOS_ICONOS_LINUX=carpeta, los iconos de los programas de la caja Linux
    # (<id>.png, de `caja_linux_invitado.py preparar-arch`) en SYS:Icons/Linux, para el dock.
    iconos_linux = os.environ.get("DASHOS_ICONOS_LINUX")
    if iconos_linux and os.path.isdir(iconos_linux):
        import shutil
        shutil.copytree(iconos_linux, os.path.join(raiz, "Icons", "Linux"), dirs_exist_ok=True)
        # S43: y la lista de sus programas que se ven en un menú, para el de la barra (Prefs/Menu/Linux).
        if os.path.isfile(os.path.join(iconos_linux, "Programas")):
            os.makedirs(os.path.join(raiz, "Prefs", "Menu"), exist_ok=True)
            shutil.copy(os.path.join(iconos_linux, "Programas"), os.path.join(raiz, "Prefs", "Menu", "Linux"))
    # La caja Amiga, paso 2: con DASHOS_AMIGAOS=carpeta (la del AmigaOS del usuario, de su equipo: nunca va a git), una
    # copia en Amiga/AmigaOS y su ajuste en Prefs/amigaos, y el disco crece lo que haga falta.
    tamano = 7 << 20
    # X7, paso 4: con DASHOS_DISCO_MAS_KB=n, n KB más (`make arranque-x86`, el disco de ARM con los programas de x86). El
    # código de x86 ocupa más una vez comprimido por DashFS (los ELF de ARM llevan relleno de ceros, que no ocupa): con el
    # mismo tamaño quedarían unos 150 KB menos libres que en ARM, y las pruebas que llenan el disco (la copia del
    # explorador) no caben.
    tamano += int(os.environ.get("DASHOS_DISCO_MAS_KB", "0")) << 10
    # S48: y lo que ocupa Hangar en el de usar, para que le quede el mismo sitio libre.
    if USO:
        tamano += (os.path.getsize(HANGAR) + (1 << 20) - 1) & ~((1 << 20) - 1)
        if PROGRAMAS_MAS:
            tamano += (sum(os.path.getsize(o) for _, o in PROGRAMAS_MAS) + (9 << 20) - 1) & ~((1 << 20) - 1)
    # Y sitio para sus miniaturas del selector (S57: 384 × 216 en RGB, unos 250 KB cada una, en el `Home:` de quien lo
    # abre): sin él, abrir el selector la primera vez llena el disco.
    if retro_ocupa:
        tamano += (retro_ocupa + len(fondos_retro.FONDOS) * (256 << 10) + (2 << 20)) & ~((1 << 20) - 1)
    if os.environ.get("DASHOS_POSIX") == "1":
        # Siempre 8 MB, para que lo que dicen del disco las pruebas no cambie con los programas (arranque_virt.txt).
        juntos = sum(os.path.getsize(o) for _, o in POSIX_PROGRAMAS if os.path.exists(o))
        if juntos > POSIX_CRECE - (64 << 10):
            raise SystemExit(f"los programas de POSIX pasan de 8128 KB ({juntos >> 10} KB): no caben en los 8 MB que crece el disco")
        tamano += POSIX_CRECE
    amigaos = os.environ.get("DASHOS_AMIGAOS")
    if amigaos:
        import shutil
        shutil.copytree(os.path.expanduser(amigaos), os.path.join(raiz, "Amiga", "AmigaOS"))
        # Los nombres que escribió un Amiga (o FS-UAE) van en Latin-1 (Catalogs/español): DashFS los quiere en UTF-8, que
        # es como los da la caja a sus programas. Sin esto, el disco no se hacía.
        for d, cajones, ficheros in os.walk(os.fsencode(os.path.join(raiz, "Amiga", "AmigaOS")), topdown=False):
            for n in cajones + ficheros:
                try:
                    n.decode()
                except UnicodeDecodeError:
                    os.rename(os.path.join(d, n), os.path.join(d, n.decode("latin-1").encode()))
        # S43: la copia es de todos y nadie la escribe: todo se puede leer (y entrar en los cajones, y ejecutar lo que su
        # dueño ejecutaba), aunque el original fuera solo de su dueño (iconos 600, cajones 766). Si no, la barra, que no
        # es Ana, no ve sus iconos.
        for d, cajones, ficheros in os.walk(os.path.join(raiz, "Amiga", "AmigaOS")):
            for n in cajones:
                ruta = os.path.join(d, n)
                if not os.path.islink(ruta):
                    os.chmod(ruta, os.stat(ruta).st_mode | 0o555)
            for n in ficheros:
                ruta = os.path.join(d, n)
                if not os.path.islink(ruta):
                    m = os.stat(ruta).st_mode
                    os.chmod(ruta, m | 0o444 | (0o111 if m & 0o100 else 0))
        with open(os.path.join(raiz, "Prefs", "amigaos"), "w") as f:
            f.write("Amiga/AmigaOS\n")
        # Con DASHOS_AMIGA_TOOLTYPES="icono:viejo>nuevo;...", tooltypes cambiados en los iconos de la copia (el AmigaOS del
        # usuario no se toca): ProTracker 4.1 con RTG=WINDOW, una ventana del Workbench en vez de su pantalla de
        # 640x480 (lo contó el usuario).
        for cambio in [c for c in os.environ.get("DASHOS_AMIGA_TOOLTYPES", "").split(";") if c]:
            icono, _, de_a = cambio.partition(":")
            de, _, a = de_a.partition(">")
            cambiar_tooltype(os.path.join(raiz, "Amiga", "AmigaOS", icono), de, a)
        # S43 (docs/diseño/S43-menu.md): los programas Amiga del menú de la barra, en Prefs/Menu/Amiga.
        menu = menu_amiga(os.path.join(raiz, "Amiga", "AmigaOS"))
        os.makedirs(os.path.join(raiz, "Prefs", "Menu"), exist_ok=True)
        with open(os.path.join(raiz, "Prefs", "Menu", "Amiga"), "w") as f:
            f.write("".join(menu))
    # Paso 3: con DASHOS_PROGRAMAS_AMIGA=fichero:fichero... (programas de AmigaOS del usuario: demos de MUI, Tachyon...,
    # tampoco van a git), una copia en Amiga/Programas y su lista en Prefs/programas-amiga (la caja los ejecuta). Un
    # cajón de la lista se copia también allí (lo que el programa lee de PROGDIR:), sin ejecutarlo.
    programas = [p for p in os.environ.get("DASHOS_PROGRAMAS_AMIGA", "").split(":") if p]
    if programas:
        import shutil
        os.makedirs(os.path.join(raiz, "Amiga", "Programas"), exist_ok=True)
        lista = []
        for p in programas:
            n = os.path.basename(p.rstrip("/"))
            # A1 (docs/CAJA_LINUX_X86_LOOP.md): uno que ya está dentro del AmigaOS del usuario (HippoPlayer, ProTracker
            # en su Apps/) no se copia: se ejecuta de allí (AmigaOS:...), con lo que lleva al lado en su cajón.
            if amigaos and os.path.isfile(os.path.expanduser(p)):
                rel = os.path.relpath(os.path.realpath(os.path.expanduser(p)), os.path.realpath(os.path.expanduser(amigaos)))
                if not rel.startswith(".."):
                    lista.append(f"AmigaOS:{rel}\n")
                    continue
            # Un cajón (los iconos de Tachyon, que busca en PROGDIR:iconos/) se copia entero y no se ejecuta.
            if os.path.isdir(os.path.expanduser(p)):
                shutil.copytree(os.path.expanduser(p), os.path.join(raiz, "Amiga", "Programas", n))
                continue
            shutil.copy(os.path.expanduser(p), os.path.join(raiz, "Amiga", "Programas", n))
            lista.append(f"SYS:Amiga/Programas/{n}\n")
        with open(os.path.join(raiz, "Prefs", "programas-amiga"), "w") as f:
            f.write("".join(lista))
    if amigaos or programas:
        ocupado = sum(os.path.getsize(os.path.join(d, n)) for d, _, ns in os.walk(os.path.join(raiz, "Amiga")) for n in ns)
        tamano += (ocupado * 3 // 2 + (4 << 20)) & ~((1 << 20) - 1)
    # S44, parte 2 (lo decidió el usuario): el `Home:` de verdad de Ana es su volumen cifrado. En el disco de las
    # pruebas lleva lo que ellas usan de su casa (lo mismo que, provisional, sigue en `C`): sus fondos, `Privado`, los
    # tres ficheros grandes y el nombre raro. El disco crece lo que ocupa, para que lo libre no cambie.
    home_ana = os.path.join(t, "home-ana")
    if not USO:
        import shutil
        os.makedirs(home_ana)
        # S53, paso 6a: sus fondos, en `Fondos`, el cajón de antes: al entrar ella, `sesiones` lo pasa a `Wallpapers`
        # (`dashos::cajones_ingles`), y las pruebas los buscan ahí.
        os.makedirs(os.path.join(home_ana, "Fondos"))
        for n in fondos_prueba.FONDOS:
            shutil.copy(os.path.join(hechos, n), os.path.join(home_ana, "Fondos", n))
        shutil.copytree(os.path.join(raiz, "Pruebas", "Privado"), os.path.join(home_ana, "Privado"))
        # S49: las asignaciones de lo que Ana instaló para ella (las escribe Paq; aquí, a mano): `sesiones` las lee al
        # entrar. Una vale; las otras dos no (tapa LIBS:, lleva fuera de su Home:Packages). S53, paso 6b: con los nombres
        # de antes (`Home:Paquetes`, el cajón y el destino): `sesiones` pasa el cajón al entrar ella y lee el destino con
        # el de ahora.
        os.makedirs(os.path.join(home_ana, "Paquetes", "Paq"))
        with open(os.path.join(home_ana, "Paquetes", "Paq", "Asignaciones"), "w") as f:
            f.write("# De prueba.\nMIPAQ=Home:Paquetes/MiPaq\nLIBS=Home:Paquetes/MiPaq\nOTRO=SYS:C\n")
        os.chmod(os.path.join(home_ana, "Privado", "nota.txt"), 0o600)
        os.chmod(os.path.join(home_ana, "Privado"), 0o700)
        for n in ("datos.bin", "frio.bin", "grande.txt", "raro|nombre.txt"):
            shutil.copy(os.path.join(raiz, "Pruebas", n), os.path.join(home_ana, n))
        ocupa = sum(os.path.getsize(os.path.join(d, n)) for d, _, ns in os.walk(home_ana) for n in ns)
        tamano += (ocupa + (1 << 20)) & ~((1 << 20) - 1)
    # Paq-sistema (S8, S14): con DASHOS_SISTEMA=CARPETA y DASHOS_SISTEMA_URL=URL (`make prueba-sistema-x86`), el disco
    # lleva la imagen de SYS: en uso (la 1: su manifiesto firmado y la clave de pruebas de la imagen, en `System/`) y
    # sabe de dónde bajar la siguiente (`State/Paq/System`); en CARPETA/repo se publican la 2 (con `System/Notes` nuevo)
    # y en CARPETA/repo-3 la 3, para servirlas por http. Lleva sitio para tres copias del sistema: la de ahora, la de
    # antes (`State/System/Previous`) y la que se prepara.
    sistema = os.environ.get("DASHOS_SISTEMA")
    if sistema:
        import shutil
        import imagen_sys
        cubre = imagen_sys.instalar(raiz, "1", 1)
        os.makedirs(os.path.join(raiz, "State", "System"), exist_ok=True)
        os.makedirs(os.path.join(raiz, "State", "Paq"), exist_ok=True)
        with open(os.path.join(raiz, "State", "Paq", "System"), "w") as f:
            f.write("# De dónde se baja la imagen de SYS: (Paq-sistema). Cambiarlo es acción de administrador.\n"
                    f"Url: {os.environ['DASHOS_SISTEMA_URL']}\n")
        for v in (2, 3):
            arbol = os.path.join(sistema, f"arbol-{v}")
            if os.path.isdir(arbol):
                shutil.rmtree(arbol)
            for c in cubre:
                shutil.copytree(os.path.join(raiz, c), os.path.join(arbol, c))
            for n in ("Manifest", "Manifest.sig"):
                os.remove(os.path.join(arbol, "System", n))
            with open(os.path.join(arbol, "System", "Notes"), "w") as f:
                f.write(f"DashOS de prueba {v}: la imagen de SYS: nueva, puesta con paq upgrade.\n")
            repo = os.path.join(sistema, "repo" if v == 2 else "repo-3")
            if os.path.isdir(repo):
                shutil.rmtree(repo)
            imagen_sys.publicar(arbol, repo, str(v), v, cubre)
        ocupa = sum(os.path.getsize(os.path.join(d, n)) for c in cubre for d, _, ns in os.walk(os.path.join(raiz, c)) for n in ns)
        tamano += (3 * ocupa + (48 << 20)) & ~((1 << 20) - 1)
        print(f"disco_archivos: imagen de SYS: 1 en el disco ({ocupa // 1024} KB en {' '.join(cubre)}); 2 y 3 en {sistema}")
    fs = os.path.join(t, "fs.img")
    with open(fs, "wb") as f:
        f.truncate(tamano)
    subprocess.run([ar, fs, raiz], check=True, stdout=subprocess.DEVNULL)
    volumen = os.path.join(os.path.dirname(ar), "dashfs-volume")
    # La raíz de "Ana", del 1000 al crearla: cambiarla después la reescribiría con la llave del volumen.
    subprocess.run([volumen, fs, "create-encrypted", "Ana", "--test-cost"], input=b"clave de Ana\n", check=True,
                   env={**os.environ, "DASHFS_DUENO": "1000:1000"})
    # U3: "Carla", el volumen de la usuaria 1001, que `sesiones` abre al entrar y cierra al salir.
    subprocess.run([volumen, fs, "create-encrypted", "Carla", "--test-cost"], input=b"clave de Carla\n", check=True,
                   env={**os.environ, "DASHFS_DUENO": "1001:1001"})
    duenos = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "archivos", "herramientas", "target", "release", "duenos")
    subprocess.run([duenos, fs, "0", "1000:1000"], check=True)
    if os.path.isdir(home_ana):
        subprocess.run([os.path.join(os.path.dirname(duenos), "poner"), fs, "0", "Ana", "1000:1000", "", home_ana],
                       input=b"clave de Ana\n", check=True)
    # Idiomas: el `locale.prefs` de Carla, en su volumen (su capa de `ENVARC:`), suyo.
    prefs = os.path.join(t, "locale.prefs")
    with open(prefs, "wb") as f:
        f.write(prefs_carla())
    subprocess.run([os.path.join(os.path.dirname(duenos), "poner"), fs, "0", "Carla", "1001:1001", PREFS_CARLA, prefs],
                   input=b"clave de Carla\n", check=True)
    # Y Ana, castellano y España (S53, fase 3), como lo escribe `Setting language`.
    if not USO:
        locale_ana = os.path.join(t, "locale-ana")
        with open(locale_ana, "w", encoding="utf-8") as f:
            f.write("languages = español\ncountry = España\n")
        subprocess.run([os.path.join(os.path.dirname(duenos), "poner"), fs, "0", "Ana", "1000:1000", LOCALE_ANA, locale_ana],
                       input=b"clave de Ana\n", check=True)
    # Ajustes en texto, hostil: la apariencia guardada de Ana (su `ENVARC:`, en su volumen), puesta a mano y mal (un
    # modo que no existe). Al entrar ella, `sesiones` la copia a su `ENV:` y el centro dice que no se entiende y deja el
    # tema que hay; `Setting tema` la arregla (prueba del Shell).
    if not USO:
        apariencia_ana = os.path.join(t, "apariencia")
        with open(apariencia_ana, "w") as f:
            f.write("# puesto a mano\nmodo = morado\n")
        subprocess.run([os.path.join(os.path.dirname(duenos), "poner"), fs, "0", "Ana", "1000:1000", APARIENCIA_ANA, apariencia_ana],
                       input=b"clave de Ana\n", check=True)
    # S47, tarea 3: un `Home:Datos` de antes en el de Ana (el cajón de una aplicación con una nota). Al entrar ella,
    # `sesiones` lo muda a `Home:Apps`; el guion del Shell lee la nota desde ahí y la borra.
    if not USO:
        nota_vieja = os.path.join(t, "nota-vieja")
        with open(nota_vieja, "w") as f:
            f.write("de Home:Datos\n")
        subprocess.run([os.path.join(os.path.dirname(duenos), "poner"), fs, "0", "Ana", "1000:1000", "Datos/vieja/nota", nota_vieja],
                       input=b"clave de Ana\n", check=True)
    subprocess.run([duenos, fs, "0", "1:1", "camino=State/Services/sesiones"], check=True)
    subprocess.run([duenos, fs, "0", "1:1", "camino=" + REGISTROS], check=True)
    subprocess.run([duenos, fs, "0", "1:1", "camino=" + CUENTAS], check=True)
    # S56, paso 1a: lo que escribe `sesiones` del sistema: el idioma y el teclado que se eligen al arrancar el pendrive
    # (`Prefs/Env-Archive/Sys`) y la zona de `Setting zone` (`Prefs/timezone`).
    subprocess.run([duenos, fs, "0", "1:1", "camino=Prefs/Env-Archive/Sys"], check=True)
    subprocess.run([duenos, fs, "0", "1:1", "camino=Prefs/timezone"], check=True)
    if not USO:
        subprocess.run([duenos, fs, "0", "1001:1001", "camino=DeCarla"], check=True)
    subprocess.run([duenos, fs, "0", PAQUETES_UID, f"camino={PAQUETES_DISCO}"], check=True)
    if sistema:
        # El cajón de las imágenes de SYS:, del servicio `paq` (como `Packages`).
        subprocess.run([duenos, fs, "0", PAQUETES_UID, "camino=State/System"], check=True)
    # A10: un daño que la comprobación encuentra y la reparación arregla (los enlaces de LEEME.txt, 7 en vez de 1).
    # El servicio de archivos repara al arrancar; al final, la comprobación desde Linux tiene que salir limpia.
    ver = os.path.join(os.path.dirname(duenos), "ver")
    if USO:
        # El de usar, sano y sin nada de lo de las pruebas.
        if subprocess.run([ver, fs, "0", "--comprobar"], capture_output=True, text=True).stdout != "sin problemas\n":
            sys.exit("disco de usar: la comprobación encuentra daños")
        arbol = subprocess.run([ver, fs, "0"], check=True, capture_output=True, text=True).stdout.splitlines()
        sobran = [l for l in arbol if any(l.startswith(f + (" " if not f.endswith("/") else "")) or l.startswith(f) and f.endswith("/") for f in USO_FUERA)]
        if sobran:
            sys.exit("disco de usar: lleva cosas de las pruebas: " + ", ".join(sobran))
    else:
        estropear = os.path.join(os.path.dirname(duenos), "estropear")
        subprocess.run([estropear, fs, "0", "LEEME.txt", "7"], check=True)
        roto = subprocess.run([ver, fs, "0", "--comprobar"], capture_output=True, text=True).stdout
        if roto == "sin problemas\n":
            sys.exit("disco de pruebas: el daño de A10 no se ve al comprobar")
    d = bytearray(1 << 20)
    s0 = b"DashOS: sector 0 del disco NVMe"
    d[: len(s0)] = s0
    d[510:512] = b"\x55\xaa"
    # A14: la entrada 1 de la tabla, la partición de DashOS: tipo 0x7F, desde el sector 2048, lo que ocupe el RedoxFS.
    d[446 + 4] = 0x7F
    d[446 + 8 : 446 + 16] = (2048).to_bytes(4, "little") + (os.path.getsize(fs) // 512).to_bytes(4, "little")
    s1 = b"DashOS: sector 1"
    d[512 : 512 + len(s1)] = s1
    with open(salida, "wb") as f:
        f.write(d)
        f.write(open(fs, "rb").read())
