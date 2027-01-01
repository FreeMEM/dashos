#!/usr/bin/env python3
"""Comprueba el WAV que escribe QEMU con lo que sonó en DashOS (S19).

A4: dos programas suenan a la vez por el servicio "sonido": `tono-a`, 1 kHz a 0,25 de la escala (mono de 16 bits a
48 kHz), y `tono-b`, 600 Hz a 0,4 con el volumen a la mitad (0,2) durante 2 s (estéreo de coma flotante a 44,1 kHz,
remuestreado). A5: `tono-a` muere a los 1,5 s escritos, a mitad de un ciclo; el servicio lo nota cuando su anillo
baja de la mitad y lo quita con un fundido, sin sonar lo que quedaba (unos 85 ms): suena unos 1,42 s. Se mide cada
tono en ventanas de 0,1 s (las dos frecuencias caben enteras): `tono-a` con su nivel unas 13 a 15 ventanas, `tono-b` unas 20, juntos al menos 13, sin
huecos y sin saltos entre muestras más grandes que los que dan los dos senos (el fundido no chasca).

La prueba reinicia la máquina al final, y en el segundo arranque los dos programas vuelven a sonar hasta que se para
QEMU: esos tonos quedan cortados en cualquier sitio, así que de ellos solo se mira que no chasquen (`tandas`).
"""

import math
import struct
import sys


def leer(ruta):
    # QEMU escribe los tamaños de la cabecera al cerrar el WAV, y al pararlo con una señal no los escribe (quedan a
    # cero): se lee la cabecera a mano y los datos hasta el final del fichero.
    with open(ruta, "rb") as f:
        b = f.read()
    if b[:4] != b"RIFF" or b[8:12] != b"WAVE" or b[12:16] != b"fmt ":
        raise SystemExit(f"MAL: {ruta} no es un WAV")
    _, canales, ritmo, _, _, bits = struct.unpack("<HHIIHH", b[20:36])
    ancho = bits // 8
    i = 12
    while i + 8 <= len(b) and b[i : i + 4] != b"data":
        i += 8 + struct.unpack("<I", b[i + 4 : i + 8])[0]
    datos = b[i + 8 :]
    datos = datos[: len(datos) - len(datos) % (2 * canales)]
    if ancho != 2:
        raise SystemExit(f"MAL: el WAV es de {8 * ancho} bits, no de 16")
    muestras = struct.unpack(f"<{len(datos) // 2}h", datos)
    izquierda = muestras[::canales]
    derecha = muestras[1::canales] if canales > 1 else izquierda
    return ritmo, izquierda, derecha


TABLAS = {}


def nivel(x, hz, ritmo):
    """La amplitud del componente de `hz` en `x` (que contiene un número entero de sus ciclos)."""
    if (hz, len(x)) not in TABLAS:
        w = [2 * math.pi * hz * i / ritmo for i in range(len(x))]
        TABLAS[hz, len(x)] = ([math.cos(a) for a in w], [math.sin(a) for a in w])
    c, s = TABLAS[hz, len(x)]
    if not any(x):
        return 0.0
    re = sum(map(lambda a, b: a * b, x, c))
    im = sum(map(lambda a, b: a * b, x, s))
    return 2 * math.hypot(re, im) / len(x) / 32768


# Entre los tonos de un arranque y los del siguiente hay minutos: con más de 5 s sin ninguno (en ventanas de 0,1 s), es
# otra tanda. Un hueco así dentro de un arranque no se escapa: la primera tanda tiene que traer los tonos enteros.
SEPARACION = 50


def tandas(ventanas):
    """Los números de ventana (en orden) en grupos: uno por arranque."""
    grupos = []
    for i in ventanas:
        if not grupos or i - grupos[-1][-1] > SEPARACION:
            grupos.append([])
        grupos[-1].append(i)
    return grupos


def limite_tonos(ritmo):
    return 2 * math.pi * (1000 * 0.25 + 600 * 0.2) / ritmo * 32768 * 1.15


def sonidos_del_sistema(x, ritmo):
    """Rama sonido-pro: tras los tonos, lo que suene son sonidos del sistema (sintetizados en `sonido/src/sonidos.rs`).
    Cada uno empieza y acaba en silencio y no salta más que la suma de las pendientes de sus parciales (12.000, como
    su prueba de PC); el limitador no los deja pasar de -1 dB. Devuelve cuántos y los fallos."""
    fallos, n, dentro, k, ultimo = [], 0, False, 0, 0
    for i in range(1, len(x)):
        if x[i] != 0:
            if not dentro:
                n += 1
                dentro = True
                if abs(x[i]) > 2000:
                    fallos.append(f"un sonido del sistema empieza de golpe ({x[i]}) en {i / ritmo:.2f} s tras los tonos")
            ultimo = i
            if abs(x[i] - x[i - 1]) > 12000:
                k += 1
            if abs(x[i]) > 29300:
                fallos.append(f"un sonido del sistema pasa de -1 dB ({x[i]}) en {i / ritmo:.2f} s tras los tonos")
                break
        elif dentro and i - ultimo > ritmo // 20:
            dentro = False
    if k:
        fallos.append(f"{k} saltos de más de 12.000 en los sonidos del sistema")
    return n, fallos


def comprobar(ruta):
    ritmo, izq, der = leer(ruta)
    fallos = []
    if ritmo != 48000:
        return ritmo, [f"el WAV va a {ritmo} Hz, no a 48000"], ""
    v = ritmo // 10
    ventanas = [(nivel(izq[i : i + v], 1000, ritmo), nivel(izq[i : i + v], 600, ritmo)) for i in range(0, len(izq) - v + 1, v)]
    con_a = [i for i, (a, _) in enumerate(ventanas) if abs(a - 0.25) < 0.01]
    con_b = [i for i, (_, b) in enumerate(ventanas) if abs(b - 0.2) < 0.01]
    por_arranque = tandas(sorted(set(con_a) | set(con_b)))
    if por_arranque:
        con_a = [i for i in con_a if i <= por_arranque[0][-1]]
        con_b = [i for i in con_b if i <= por_arranque[0][-1]]
    if len(por_arranque) > 2:
        fallos.append(f"los tonos suenan {len(por_arranque)} veces y la máquina solo reinicia una")
    juntos = set(con_a) & set(con_b)
    if not 12 <= len(con_a) <= 16:
        fallos.append(f"el tono de 1 kHz suena con su nivel {len(con_a)} ventanas de 0,1 s, no unas 14")
    if not 18 <= len(con_b) <= 21:
        fallos.append(f"el tono de 600 Hz suena con su nivel {len(con_b)} ventanas de 0,1 s, no unas 20")
    if con_a and con_b and con_a[-1] >= con_b[-1]:
        fallos.append("el tono de 1 kHz no acaba antes que el de 600 Hz: el programa muerto sigue sonando")
    if len(juntos) < 12:
        fallos.append(f"los dos tonos suenan juntos solo {len(juntos)} ventanas")
    # El principio del tono de 600 Hz, en trozos de 5 ms: con su volumen desde la primera muestra (docs/bitacoras/sonido-volumen.md). Solo
    # donde el de 1 kHz está quieto: si empieza a mitad de un trozo, ensucia la medida del otro.
    c = ritmo // 200
    for t in por_arranque:
        for i in range(max(t[0] - 2, 0) * v, (t[0] + 2) * v, c // 4):
            a, b = nivel(izq[i : i + c], 1000, ritmo), nivel(izq[i : i + c], 600, ritmo)
            if b > 0.23 and (a < 0.01 or abs(a - 0.25) < 0.01):
                fallos.append(f"el tono de 600 Hz empieza a {b:.2f}, no a 0,2: su volumen llega tarde (cuadro {i})")
                break
    for nombre, lista in (("1 kHz", con_a), ("600 Hz", con_b)):
        if lista and lista[-1] - lista[0] + 1 != len(lista):
            fallos.append(f"el tono de {nombre} tiene huecos: ventanas {lista}")
    if any(abs(x - y) > 2 for x, y in zip(izq, der)):
        fallos.append("la izquierda y la derecha no son iguales")
    # El salto más grande de una suma de senos: 2π(f1·A1 + f2·A2)/ritmo, en muestras de 16 bits, con margen. Rama
    # sonido-pro: solo donde suenan los tonos (y medio segundo más, por el fundido): después pueden sonar los sonidos del
    # sistema (avisos, bloqueo), que se miden aparte, hasta los tonos del arranque siguiente.
    zonas = [(max(t[0] - 1, 0) * v, min((t[-1] + 6) * v, len(izq))) for t in por_arranque] or [(0, len(izq))]
    zonas[0] = (0, zonas[0][1])
    saltos = [i for a, b in zonas for i in range(a + 1, b) if abs(izq[i] - izq[i - 1]) > limite_tonos(ritmo)]
    if saltos:
        fallos.append(f"{len(saltos)} saltos (chasquidos), el primero en el cuadro {saltos[0]}")
    sistema = 0
    for (_, a), (b, _) in zip(zonas, zonas[1:] + [(len(izq), 0)]):
        n, fallos_sistema = sonidos_del_sistema(izq[a:b], ritmo)
        sistema += n
        fallos += fallos_sistema
    resumen = f"1 kHz en {len(con_a)} ventanas, 600 Hz en {len(con_b)}, juntos en {len(juntos)}, sin huecos ni chasquidos; {sistema} sonidos del sistema después, sin chasquidos"
    if len(por_arranque) > 1:
        resumen += f"; los tonos suenan otra vez tras reiniciar ({len(por_arranque) - 1}), sin chasquidos"
    return ritmo, fallos, resumen


def comprobar_paula(ruta):
    """S19, fase 2 (`usuario/src/bin/paula_prueba.rs`): audio.device nativo. A la izquierda, 439,8 Hz durante 1 s; a
    la derecha, 659,8 Hz 0,5 s y, tras robarle el canal, 879,7 Hz otros 0,5 s. Cada lado solo con lo suyo."""
    ritmo, izq, der = leer(ruta)
    if ritmo != 48000:
        return ritmo, [f"el WAV va a {ritmo} Hz, no a 48000"], ""
    reloj = 3546895
    f440, f660, f880 = reloj / 252 / 32, reloj / 168 / 32, reloj / 126 / 32
    v = ritmo // 10
    fallos = []
    trozos = range(0, len(izq) - v + 1, v)
    i440 = [i for i, k in enumerate(trozos) if nivel(izq[k : k + v], f440, ritmo) > 0.3]
    d660 = [i for i, k in enumerate(trozos) if nivel(der[k : k + v], f660, ritmo) > 0.2]
    d880 = [i for i, k in enumerate(trozos) if nivel(der[k : k + v], f880, ritmo) > 0.2]
    if not 9 <= len(i440) <= 11:
        fallos.append(f"440 Hz a la izquierda en {len(i440)} ventanas de 0,1 s, no unas 10")
    if not 4 <= len(d660) <= 6:
        fallos.append(f"660 Hz a la derecha en {len(d660)} ventanas, no unas 5")
    if not 4 <= len(d880) <= 6:
        fallos.append(f"880 Hz a la derecha en {len(d880)} ventanas, no unas 5")
    if d660 and d880 and d880[0] <= d660[-1]:
        fallos.append("el 880 Hz empieza antes de que se robe el canal del 660")
    for nombre, lista in (("440 Hz", i440), ("660 Hz", d660), ("880 Hz", d880)):
        if lista and lista[-1] - lista[0] + 1 != len(lista):
            fallos.append(f"el tono de {nombre} tiene huecos: ventanas {lista}")
    cruzado = [k for k in trozos if nivel(izq[k : k + v], f660, ritmo) > 0.02 or nivel(izq[k : k + v], f880, ritmo) > 0.02 or nivel(der[k : k + v], f440, ritmo) > 0.02]
    if cruzado:
        fallos.append(f"un lado suena con lo del otro en {len(cruzado)} ventanas")
    resumen = f"440 Hz a la izquierda en {len(i440)} ventanas; a la derecha 660 Hz en {len(d660)} y 880 Hz en {len(d880)}"
    return ritmo, fallos, resumen


def main():
    if sys.argv[1] == "--paula":
        ritmo, fallos, resumen = comprobar_paula(sys.argv[2])
    else:
        ritmo, fallos, resumen = comprobar(sys.argv[1])
    if fallos:
        print("MAL: el sonido:")
        for f in fallos:
            print("  " + f)
        sys.exit(1)
    print(f"BIEN: el sonido ({resumen})")


if __name__ == "__main__":
    main()
