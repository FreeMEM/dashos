#!/usr/bin/env python3
"""Mira la captura de pantalla de QEMU tras la prueba del compositor Wayland (W7 de S10b).

Uso: captura_ventanas.py CAPTURA.ppm [SALIDA.txt] [--sin-barra]

SALIDA.txt es la salida serie de la prueba (si no se da, `salida_virt.txt` junto a la captura). Con `--sin-barra`
(make arranque-x86), no se pide la barra de arriba: el escritorio de x86 no tiene todavía las sesiones ni la barra.

Las dos ventanas de prueba salen en cascada: la primera en (40, 40) y la segunda en (72, 72), encima. Cuál es cuál
depende de quién se conecta antes, así que se aceptan los dos órdenes.

- ventana-a: 160 x 120, roja (0xcc3333, XRGB), con sus últimas 10 líneas blancas tras el último cuadro.
- ventana-b: 120 x 100, ARGB: cuadros de 10 x 10, verdes opacos (0x33cc33) y negros a medias (alfa 128), que dejan ver
  lo de debajo oscurecido a la mitad. Sus 10 primeras líneas no cambian: verde en las columnas pares.

C3 de S10c: debajo de todo, el fondo de escritorio. Si la salida de la prueba (`salida_virt.txt`, junto a la captura)
dice que `fondo` puso una imagen, cada punto del fondo tiene que ser el de esa imagen escalada para cubrir la pantalla
(se calcula como el kit, con `fondos_prueba.cubrir_en`); si no, el color liso del compositor. Y Ajustes sigue el tema
que dijo la última vez (su superficie y su primario, de la misma salida).
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fondos_prueba  # noqa: E402

FONDO = (0x20, 0x40, 0x60)
ROJO = (0xCC, 0x33, 0x33)
BLANCO = (0xFF, 0xFF, 0xFF)
VERDE = (0x33, 0xCC, 0x33)


def leer_ppm(ruta):
    datos = open(ruta, "rb").read()
    partes = []
    i = 0
    while len(partes) < 4:
        while datos[i : i + 1].isspace():
            i += 1
        if datos[i : i + 1] == b"#":
            while datos[i : i + 1] != b"\n":
                i += 1
            continue
        j = i
        while not datos[j : j + 1].isspace():
            j += 1
        partes.append(datos[i:j])
        i = j
    i += 1
    assert partes[0] == b"P6" and partes[3] == b"255", "no es un PPM de 8 bits"
    ancho, alto = int(partes[1]), int(partes[2])
    return ancho, alto, datos[i:]


def mitad(c):
    """Lo de debajo, tapado por negro con alfa 128 premultiplicado (como compone el compositor). Sin lo de debajo
    (`None`: el panel del fondo), nada."""
    if c is None:
        return None
    return tuple((v * 127 + 127) // 255 for v in c)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    sin_barra = "--sin-barra" in sys.argv[1:]
    ancho, alto, px = leer_ppm(args[0])
    dir_ = os.path.dirname(os.path.abspath(args[0]))
    ruta_salida = args[1] if len(args) > 1 else os.path.join(dir_, "salida_virt.txt")
    salida = open(ruta_salida, errors="replace").read() if os.path.exists(ruta_salida) else ""
    # El fondo que se ve: el último que `fondo` dijo que puso. El panel del monitor dice lo mismo ("panel en pantalla") y
    # a veces sale otra vez al final: no es una imagen.
    puestos = [p for p in re.findall(r"\[fondo\] (\S+) en pantalla:", salida) if p != "panel"]
    imagen = fondos_prueba.pixeles(os.path.join(dir_, "fondos-prueba", puestos[-1])) if puestos else None

    # Trasfondo: el panel del monitor, en la capa de fondo, encima de la imagen (su sitio, de la línea del compositor, y
    # su tamaño, de la del fondo). Lo que haya debajo de lo semitransparente ahí es el panel, que cambia con lo medido:
    # esos puntos no se comparan (`None`).
    panel = None
    m_tam = re.findall(r"\[fondo\] panel en pantalla: (\d+) × (\d+)", salida)
    m_sitio = [m for m in re.findall(r"\[compositor\] capa de fondo en \((\d+), (\d+)\)", salida) if m != ("0", "0")]
    if m_tam and m_sitio:
        (pw, ph), (px_, py_) = m_tam[-1], m_sitio[-1]
        panel = (int(px_), int(py_), int(pw), int(ph))

    def fondo_en(x, y):
        if panel and panel[0] <= x < panel[0] + panel[2] and panel[1] <= y < panel[1] + panel[3]:
            return None
        return fondos_prueba.cubrir_en(imagen, ancho, alto, x, y) if imagen else FONDO

    def en(x, y):
        k = 3 * (y * ancho + x)
        return tuple(px[k : k + 3])

    def casi(a, b):
        return all(abs(x - y) <= 2 for x, y in zip(a, b))

    def casi_o_sombra(a, b):
        """El color, o el mismo oscurecido por sombras (Material 3: alfa de 70 cada una; cerca de las dos ventanas de
        prueba se suman dos, hasta un 47 % más oscuro). Sin color esperado (`None`, sobre el panel), vale."""
        if b is None:
            return True
        return casi(a, b) or all(y * 134 // 255 - 3 <= x <= y + 2 for x, y in zip(a, b))

    fallos = []
    # S10: arriba, la barra de la pantalla (40 de alto, con su sombra debajo): ahí no se ve el fondo; más abajo, sí (C3:
    # el fondo de escritorio, o el color liso si no hay).
    if not casi(en(5, 60), fondo_en(5, 60)):
        fallos.append(f"fondo en (5, 60): {en(5, 60)}, y debía ser {fondo_en(5, 60)}")
    # S27: la barra es una tira flotante (de x = 6, y = 4 a 32 de alto): se mira dentro de ella.
    if not sin_barra and (casi(en(8, 20), fondo_en(8, 20)) or casi(en(400, 20), fondo_en(400, 20))):
        fallos.append(f"sin barra arriba: (8, 20) = {en(8, 20)}, (400, 20) = {en(400, 20)}")
    # Orden 1: ventana-a en (40, 40) debajo y ventana-b en (72, 72) encima.
    orden1 = [
        ((45, 45), ROJO),
        ((45, 40 + 115), BLANCO),
        ((75, 75), VERDE),
        ((85, 75), mitad(ROJO)),  # columna impar de b sobre a
        # b por debajo de a (y >= 160), con la fase del último cuadro (29): verde en (75, 165), negro a medias
        # sobre el fondo en (85, 165).
        ((75, 165), VERDE),
        ((85, 165), mitad(fondo_en(85, 165))),
    ]
    # Orden 2: ventana-b en (40, 40) debajo y ventana-a en (72, 72) encima.
    orden2 = [
        ((45, 45), VERDE),
        ((55, 45), mitad(fondo_en(55, 45))),
        ((75, 75), ROJO),
        ((75, 72 + 115), BLANCO),
    ]
    # Un clic (W8) puede subir la de (40, 40) encima de la otra.
    # Orden 3: ventana-a en (40, 40) encima de ventana-b en (72, 72).
    orden3 = [
        ((45, 45), ROJO),
        ((45, 40 + 115), BLANCO),
        ((75, 75), ROJO),
        ((75, 165), VERDE),
        ((85, 165), mitad(fondo_en(85, 165))),
    ]
    # Orden 4: ventana-b en (40, 40) encima de ventana-a en (72, 72): en (75, 75) el negro a medias de b sobre a.
    orden4 = [
        ((45, 45), VERDE),
        ((55, 45), mitad(fondo_en(55, 45))),
        ((75, 75), mitad(ROJO)),
        ((85, 75), VERDE),
        ((75, 165), ROJO),
        ((75, 72 + 115), BLANCO),
    ]
    ordenes = (orden1, orden2, orden3, orden4)
    # Con sombras, los puntos cerca de un borde o bajo lo semitransparente pueden salir oscurecidos.
    vale = [all(casi_o_sombra(en(x, y), c) for (x, y), c in o) for o in ordenes]
    if not any(vale):
        detalle = ", ".join(f"({x}, {y}) = {en(x, y)}" for (x, y), _ in orden1 + orden2 + orden3 + orden4)
        fallos.append(f"las ventanas no están donde deben: {detalle}")
    # La aplicación del kit (K7), en la cascada (en (104, 144) con la barra; desde H5, un sitio más abajo, en (136, 176):
    # antes sale la ventana Amiga de la caja): dónde, lo dice el compositor. Su superficie (Material 3, claro) abajo a
    # la derecha, donde no llega ninguna de las otras (un clic puede subir una de ellas encima), y el primario de sus
    # botones (al menos un botón entero de 40 de alto).
    sitio = re.findall(r"\[compositor\] ventana de ajustes en \((\d+), (\d+)\)", salida)
    ax, ay = (int(sitio[-1][0]), int(sitio[-1][1])) if sitio else (104, 144)
    sx, sy = ax + 346, ay + 126
    # S10c: o con el tema del sistema que puso el centro de control en la prueba (oscuro, azul): Ajustes lo sigue.
    SUPERFICIE = (0xFE, 0xF7, 0xFF)
    PRIMARIO = (0x67, 0x50, 0xA4)
    if casi(en(sx, sy), (0x11, 0x14, 0x18)):
        SUPERFICIE, PRIMARIO = (0x11, 0x14, 0x18), (0x9F, 0xCA, 0xFF)
    # C3: el último tema que dijo Ajustes (el del fondo, en la prueba), con sus colores.
    temas = re.findall(r"\[ajustes\] tema del sistema: .*superficie ([0-9a-f]{6}), primario ([0-9a-f]{6})", salida)
    if temas:
        SUPERFICIE, PRIMARIO = (tuple(bytes.fromhex(c)) for c in temas[-1])
    if not casi(en(sx, sy), SUPERFICIE):
        fallos.append(f"la ventana del kit: superficie en ({sx}, {sy}): {en(sx, sy)}")
    # Abajo a la derecha, lejos de todas las ventanas, el fondo: si no, se ha quedado pintado algo que ya no está
    # (Ajustes, maximizada y devuelta, dejaba su parte de 800x600). En (640, 500): de 696 a la derecha está la columna de
    # iconos del Workbench (S10), una capa translúcida sobre el fondo.
    if not casi(en(640, 500), fondo_en(640, 500)):
        fallos.append(f"restos de una ventana en (640, 500): {en(640, 500)}, y el fondo es {fondo_en(640, 500)}")
    primario = sum(1 for y in range(ay - 40, min(ay + 280, alto)) for x in range(ax, ax + 360) if casi(en(x, y), PRIMARIO))
    if primario < 2000:
        fallos.append(f"la ventana del kit: {primario} píxeles del primario")
    if fallos:
        print("MAL: la captura del compositor:", *fallos, sep="\n  ")
        sys.exit(1)
    con = f", fondo {puestos[-1]}" if puestos else ""
    print(f"BIEN: la captura del compositor ({ancho}x{alto}, orden {vale.index(True) + 1}{con})")


main()
