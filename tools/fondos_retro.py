#!/usr/bin/env python3
"""Los fondos retro de serie (lo pidió el usuario, 2026-12-10): doce para el tema Terminal (oscuro, hacker,
retrocomputing) y veinte para Zafiro (azules hondos con brillo, en la línea de AmigaOS 4). Todo calculado aquí, sin
imágenes de nadie: degradados, rejillas, curvas y texto en Roboto Mono (la del kit). Se calculan al doble y se reducen
al guardar, para que los bordes salgan suaves. Necesita numpy y PIL.

Uso: fondos_retro.py DIR [NOMBRE...]   escribe en DIR los fondos (o solo los que contengan NOMBRE)

`disco_archivos.py` los pone en `SYS:Wallpapers` del disco de usar con `fondos(dir)`, que no los rehace si ya están
y son de este fichero (tardan unos dos minutos)."""
import hashlib
import math
import os
import random
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

SS = 2  # se calcula al doble y se reduce al guardar: bordes suaves
WF, HF = 1920, 1080
W, H = WF * SS, HF * SS
MONO = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "kit", "fuentes", "RobotoMono-Regular.ttf")

yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
U, V = xx / W, yy / H


def col(h):
    return np.array([int(h[i:i + 2], 16) for i in (1, 3, 5)], np.float32)


def mezcla(a, b, t):
    t = np.clip(t, 0, 1)[..., None] if np.ndim(t) else np.clip(t, 0, 1)
    return a * (1 - t) + b * t


def lienzo(c):
    return np.broadcast_to(c, (H, W, 3)).astype(np.float32).copy()


def brillo(img, cx, cy, r, c, fuerza):
    d = np.hypot(xx - cx, yy - cy) / r
    return img + c[None, None, :] * (fuerza * np.exp(-d * d))[..., None]


def barrido(img, cada=3, f=0.22):
    m = (yy.astype(int) % (cada * SS) < SS)
    img[m] *= (1 - f)
    return img


def vineta(img, f=0.55):
    d = np.hypot(U - 0.5, (V - 0.5) * H / W) / 0.75
    return img * (1 - f * np.clip(d, 0, 1) ** 2)[..., None]


def guardar(img, ruta):
    a = np.clip(img, 0, 255).astype(np.uint8)
    Image.fromarray(a, "RGB").resize((WF, HF), Image.LANCZOS).save(ruta, optimize=True)


def capa_texto(dibujar, desenfoque=0):
    """Una capa de texto en escala de grises (0..1) del tamaño de la pantalla."""
    im = Image.new("L", (W, H), 0)
    dibujar(ImageDraw.Draw(im))
    if desenfoque:
        im = im.filter(ImageFilter.GaussianBlur(desenfoque))
    return np.asarray(im, np.float32) / 255


# ---------------------------------------------------------------- Terminal (oscuro)
NEGRO, TINTA, VERDE, AMBAR = col("#0b0b0b"), col("#e2e2e2"), col("#9bff7f"), col("#ffe372")
MAGENTA, CIAN = col("#ff3fa4"), col("#35e0ff")


def rejilla_neon():
    """Horizonte retro: cielo de noche, un sol a franjas, montañas de alambre y el suelo en rejilla que se pierde."""
    hz = H * 0.58
    img = lienzo(NEGRO)
    cielo = V < hz / H
    t = np.clip(yy / hz, 0, 1)
    img[cielo] = mezcla(col("#07060f"), col("#2a0b3a"), t[cielo] ** 1.6)
    # sol a franjas
    cx, cy, r = W * 0.5, hz - H * 0.07, H * 0.2
    d = np.hypot(xx - cx, yy - cy)
    sol = (d < r) & cielo
    franja = ((yy - (cy - r)) / (2 * r))
    hueco = (franja > 0.45) & (((yy - cy) / (r * 0.09)) % 2 < (0.25 + 1.2 * (franja - 0.45)))
    img[sol & ~hueco] = mezcla(AMBAR, MAGENTA, np.clip(franja, 0, 1))[sol & ~hueco]
    img = brillo(img, cx, cy, r * 1.9, MAGENTA * 0.6, 0.35)
    # montañas de alambre
    rng = random.Random(7)
    picos = [(x, hz - rng.uniform(0.02, 0.14) * H) for x in np.linspace(-W * 0.05, W * 1.05, 17)]
    def dib(dr):
        dr.line([(x, y) for x, y in picos] , fill=255, width=2)
        for (x0, y0), (x1, y1) in zip(picos, picos[1:]):
            mx = (x0 + x1) / 2
            dr.line([(x0, y0), (mx, hz), (x1, y1)], fill=140, width=1)
    m = capa_texto(dib)
    img[m > 0] = mezcla(img, CIAN * 0.9, m)[m > 0]
    # suelo: líneas en perspectiva, más gruesas cerca
    suelo = ~cielo
    p = (yy - hz) / (H - hz)
    img[suelo] = mezcla(col("#0b0510"), col("#160818"), p[suelo])
    def dib_suelo(dr):
        z = 1.0
        while z < 22:
            y = hz + (H - hz) / z
            dr.line([(0, y), (W, y)], fill=int(255 * min(1, 1.6 / z ** 0.5)), width=max(1, int(6 * SS / z)))
            z += 0.55
        for k in range(-160, 161):
            xb = W / 2 + k * W * 0.055
            dr.line([(W / 2 + (xb - W / 2) * 0.0, hz), (xb + (xb - W / 2) * 0.0, H)], fill=255, width=max(1, int(2 * SS)))
    rej = capa_texto(dib_suelo) * suelo
    halo = capa_texto(dib_suelo, 6 * SS) * suelo
    lejos = np.clip(p * 5, 0, 1) ** 1.5  # se apaga hacia el horizonte
    img = mezcla(img, VERDE, rej * lejos * (0.35 + 0.65 * np.clip(p, 0, 1)))
    img = img + VERDE[None, None, :] * (halo * 0.35 * lejos)[..., None]
    img = brillo(img, W / 2, hz, W * 0.45, VERDE * 0.5, 0.25)
    img = barrido(img, 3, 0.25)
    return vineta(img, 0.5)


def fosforo():
    """Pantalla de fósforo verde: un volcado hexadecimal que se apaga hacia arriba, un indicador y el cursor."""
    img = lienzo(col("#050a05"))
    f = ImageFont.truetype(MONO, int(H / 54))
    rng = random.Random(3)
    alto_l = int(H / 54 * 1.35)
    lineas = []
    dir_ = 0x0007f000
    for i in range(H // alto_l):
        bs = [rng.randrange(256) for _ in range(16)]
        asc = "".join(chr(b) if 32 <= b < 127 else "." for b in bs)
        lineas.append(f"{dir_:08X}  " + " ".join(f"{b:02X}" for b in bs[:8]) + "  " + " ".join(f"{b:02X}" for b in bs[8:]) + f"  |{asc}|")
        dir_ += 16
    x0 = int(W * 0.06)
    def dib(dr):
        for i, l in enumerate(lineas[:-4]):
            dr.text((x0, i * alto_l + alto_l), l, font=f, fill=int(255 * (0.15 + 0.85 * (i / len(lineas)) ** 1.5)))
        y = (len(lineas) - 3) * alto_l
        dr.text((x0, y), "1.Work:> Execute S:Startup-Sequence", font=f, fill=255)
        dr.text((x0, y + alto_l), "1.Work:> ", font=f, fill=255)
        w = dr.textlength("1.Work:> ", font=f)
        dr.rectangle([x0 + w, y + alto_l + 3, x0 + w + alto_l * 0.55, y + 2 * alto_l - 4], fill=255)
    t = capa_texto(dib)
    halo = capa_texto(dib, 6)
    img = mezcla(img, VERDE, t * 0.9)
    img = img + VERDE[None, None, :] * (halo * 0.5)[..., None]
    # curvatura de tubo: oscurecer bordes y un reflejo
    img = brillo(img, W * 0.3, H * 0.2, W * 0.35, col("#203020"), 0.5)
    img = barrido(img, 3, 0.35)
    return vineta(img, 0.75)


def circuito():
    """Una placa: pistas en ángulo recto y a 45°, vías y un chip, en verde y ámbar sobre negro."""
    img = lienzo(col("#070907"))
    rng = random.Random(11)
    paso = H // 36
    def dib_pistas(dr, color_pista):
        for _ in range(85):
            x = rng.randrange(0, W // paso) * paso
            y = rng.randrange(0, H // paso) * paso
            pts = [(x, y)]
            dirs = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)]
            d = rng.choice([0, 2, 4, 6])
            for _ in range(rng.randrange(2, 5)):
                dx, dy = dirs[d]
                n = (rng.randrange(1, 3) if d % 2 else rng.randrange(3, 12)) * paso
                x, y = x + dx * n, y + dy * n
                pts.append((x, y))
                d = (d + rng.choice([-1, 1])) % 8
            dr.line(pts, fill=color_pista, width=max(2, paso // 6), joint="curve")
            for px, py in (pts[0], pts[-1]):
                r = paso // 3
                dr.ellipse([px - r, py - r, px + r, py + r], outline=255, width=max(2, paso // 8))
    rng_estado = rng.getstate()
    pistas = capa_texto(lambda dr: dib_pistas(dr, 255))
    rng.setstate(rng_estado)
    halo = capa_texto(lambda dr: dib_pistas(dr, 255), 5)
    # chip en el tercio derecho
    cx, cy, cw, ch = W * 0.68, H * 0.42, W * 0.16, H * 0.22
    def dib_chip(dr):
        dr.rectangle([cx - cw / 2, cy - ch / 2, cx + cw / 2, cy + ch / 2], fill=255)
        n = 12
        for i in range(n):
            px = cx - cw / 2 + cw * (i + 0.5) / n
            dr.rectangle([px - paso * 0.15, cy - ch / 2 - paso * 0.8, px + paso * 0.15, cy - ch / 2], fill=200)
            dr.rectangle([px - paso * 0.15, cy + ch / 2, px + paso * 0.15, cy + ch / 2 + paso * 0.8], fill=200)
    chip = capa_texto(dib_chip)
    img = mezcla(img, col("#1d3a1d"), pistas * 0.9)
    img = img + VERDE[None, None, :] * (halo * 0.35)[..., None]
    img = mezcla(img, col("#141414"), chip)
    f = ImageFont.truetype(MONO, int(H / 40))
    rot = capa_texto(lambda dr: (dr.text((cx - cw / 2 + paso * 0.6, cy - paso * 0.6), "DASH-68K", font=f, fill=255),
                                 dr.text((cx - cw / 2 + paso * 0.6, cy + paso * 0.5), "REV 0.1  1985", font=f, fill=150)))
    img = mezcla(img, AMBAR, rot * 0.85)
    img = brillo(img, cx, cy, W * 0.3, AMBAR * 0.4, 0.18)
    img = barrido(img, 4, 0.15)
    return vineta(img, 0.6)


def ciudad():
    """Ciudad de neón bajo lluvia: torres en silueta con ventanas, cielo magenta y cian, reflejo en el suelo mojado."""
    img = lienzo(col("#06040c"))
    img = mezcla(img, col("#3a0a3e"), (V ** 2.2) * 0.9)
    img = brillo(img, W * 0.75, H * 0.7, W * 0.5, MAGENTA * 0.5, 0.5)
    img = brillo(img, W * 0.15, H * 0.65, W * 0.4, CIAN * 0.4, 0.35)
    rng = random.Random(5)
    suelo = H * 0.82
    for capa, (oscuro, ventanas) in enumerate([(col("#140a1c"), 0.10), (col("#0c0612"), 0.22), (col("#050308"), 0.35)]):
        x = -rng.randrange(0, 60)
        while x < W:
            ancho = rng.randrange(W // 40, W // 12)
            alto = rng.uniform(0.25, 0.62 - 0.12 * (2 - capa)) * H
            top = suelo - alto
            m = (xx >= x) & (xx < x + ancho) & (yy >= top) & (yy < suelo)
            img[m] = oscuro
            # ventanas
            vw = max(3, ancho // 9)
            for wy in np.arange(top + vw * 2, suelo - vw, vw * 2.2):
                for wx in np.arange(x + vw, x + ancho - vw, vw * 1.8):
                    if rng.random() < ventanas:
                        c = rng.choice([AMBAR, CIAN, MAGENTA, VERDE])
                        img[int(wy):int(wy + vw), int(wx):int(wx + vw * 0.9)] = c * (0.55 + 0.45 * capa / 2)
            x += ancho + rng.randrange(2, 20)
    # letrero vertical
    f = ImageFont.truetype(MONO, int(H / 30))
    def dib(dr):
        for i, ch in enumerate("DASHOS"):
            dr.text((W * 0.83, H * 0.30 + i * H / 26), ch, font=f, fill=255)
    t = capa_texto(dib)
    halo = capa_texto(dib, 8)
    img = mezcla(img, CIAN, t)
    img = img + CIAN[None, None, :] * (halo * 0.8)[..., None]
    # reflejo
    s0 = int(suelo)
    alto_ref = H - s0
    ref = img[s0 - alto_ref:s0][::-1] * 0.35
    ola = (np.sin(xx[s0:] / 9 + yy[s0:] / 3) * 0.15 + 0.85)[..., None]
    img[s0:] = col("#05030a") + ref * ola
    # lluvia
    lluvia = capa_texto(lambda dr: [dr.line([(x, y), (x - 6, y + 28)], fill=90) for x, y in
                                    ((random.Random(i).randrange(W), random.Random(i * 7).randrange(H)) for i in range(900))])
    img = img + (lluvia * 40)[..., None]
    img = barrido(img, 3, 0.15)
    return vineta(img, 0.5)


# ---------------------------------------------------------------- Zafiro (claro, AmigaOS 4)
NOCHE, AZUL, ACERO, LUZ, NARANJA = col("#0a1833"), col("#244f8a"), col("#8fa8c8"), col("#e8f0fa"), col("#f08a24")


def tablero():
    """Esferas de cristal sobre un tablero de ajedrez que se pierde en el horizonte, cielo acero: el trazado de rayos de
    los ochenta."""
    hz = H * 0.5
    img = mezcla(LUZ, ACERO, np.clip(yy / hz, 0, 1) ** 0.8)
    suelo = yy >= hz
    p = np.clip((yy - hz) / (H - hz), 1e-3, 1)
    z = 1 / p
    xs = (xx - W / 2) * z / (W * 0.09)
    zz = z * 0.9
    casilla = ((np.floor(xs) + np.floor(zz)) % 2 == 0)
    a, b = col("#2a5aa0"), col("#dfe7f2")
    t = np.where(casilla, 1.0, 0.0)
    piso = mezcla(b, a, t)
    niebla = np.clip(1 - p * 2.2, 0, 1) ** 2
    piso = mezcla(piso, LUZ, niebla)
    img[suelo] = piso[suelo]
    # esferas
    for (cx, cy, r, c) in [(W * 0.30, H * 0.62, H * 0.15, col("#3b78c8")), (W * 0.62, H * 0.70, H * 0.21, NARANJA),
                           (W * 0.80, H * 0.57, H * 0.09, col("#b8c8dc"))]:
        # sombra
        sh = np.hypot((xx - cx - r * 0.3) / (r * 1.1), (yy - (cy + r * 0.95)) / (r * 0.25))
        img = img * (1 - 0.35 * np.exp(-sh ** 2 * 2))[..., None]
        d = np.hypot(xx - cx, yy - cy) / r
        dentro = d < 1
        nz = np.sqrt(np.clip(1 - d ** 2, 0, 1))
        nx, ny = (xx - cx) / r, (yy - cy) / r
        lam = np.clip(-0.5 * nx - 0.6 * ny + 0.62 * nz, 0, 1)
        esp = np.clip(-0.4 * nx - 0.55 * ny + 0.73 * nz, 0, 1) ** 40
        ref = mezcla(LUZ, a, np.clip(ny * 0.5 + 0.5, 0, 1))  # el cielo y el suelo reflejados
        s = c * (0.25 + 0.75 * lam)[..., None] * 0.75 + ref * 0.25 + 255 * esp[..., None]
        borde = np.clip((1 - d) * r / 2, 0, 1)
        img[dentro] = mezcla(img, s, borde)[dentro]
    return img


def barras_cobre():
    """Las barras de cobre de las demos: franjas horizontales con brillo cilíndrico en azules, acero y una naranja, que
    ondulan sobre un degradado claro."""
    img = mezcla(col("#dde6f1"), col("#9db3cf"), V)
    colores = [col("#1d4c8f"), col("#3a6fb5"), col("#6f95c9"), NARANJA, col("#2b5d9f"), col("#9fb7d6"), col("#163b70")]
    n = len(colores)
    for i, c in enumerate(colores):
        centro = H * (0.18 + 0.66 * i / (n - 1)) + H * 0.06 * np.sin(xx / W * 2 * math.pi * 1.2 + i * 0.9)
        alto = H * 0.035
        d = (yy - centro) / alto
        m = np.abs(d) < 1
        cil = np.sqrt(np.clip(1 - d ** 2, 0, 1))
        tono = mezcla(c * 0.35, mezcla(c, LUZ, 0.55), cil ** 1.5)
        img[m] = tono[m]
        img = img + (LUZ * 0.15)[None, None, :] * (np.exp(-(d * 0.45) ** 2) * 0.35)[..., None] * (~m)[..., None]
    return img


def cristal():
    """Paneles de cristal esmerilado que se superponen en diagonal sobre azul profundo y acero, con luz naranja de
    fondo: las ventanas translúcidas de AmigaOS 4."""
    img = mezcla(col("#24508f"), col("#d6e4f5"), np.clip(V * 1.1, 0, 1) ** 0.9)
    img = brillo(img, W * 0.8, H * 0.18, W * 0.22, col("#ffc27a"), 0.45)
    rng = random.Random(9)
    for i in range(7):
        cx, cy = rng.uniform(0.05, 0.95) * W, rng.uniform(0.1, 0.9) * H
        w, h = rng.uniform(0.18, 0.34) * W, rng.uniform(0.18, 0.36) * H
        ang = math.radians(-18)
        rx = (xx - cx) * math.cos(ang) - (yy - cy) * math.sin(ang)
        ry = (xx - cx) * math.sin(ang) + (yy - cy) * math.cos(ang)
        dentro = (np.abs(rx) < w / 2) & (np.abs(ry) < h / 2)
        canto = dentro & ((np.abs(np.abs(rx) - w / 2) < 2) | (np.abs(np.abs(ry) - h / 2) < 2))
        brillo_sup = np.clip(1 - (ry + h / 2) / (h * 0.35), 0, 1)
        img[dentro] = mezcla(img, LUZ, 0.10 + 0.12 * brillo_sup)[dentro]
        img[canto] = mezcla(img, LUZ, 0.6)[canto]
    img = Image.fromarray(np.clip(img, 0, 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(0.6))
    return np.asarray(img, np.float32)




# ---------------------------------------------------------------- Terminal, segunda tanda


def osciloscopio():
    """Un osciloscopio de fósforo: retícula, una figura de Lissajous y dos trazas, con su halo."""
    img = lienzo(col("#040805"))
    cx, cy = W / 2, H / 2
    lado = H * 0.8
    def reticula(dr):
        x0, y0 = cx - lado * 0.7, cy - lado / 2
        for i in range(11):
            x = x0 + i * lado * 1.4 / 10
            dr.line([(x, y0), (x, y0 + lado)], fill=90, width=SS)
        for j in range(9):
            y = y0 + j * lado / 8
            dr.line([(x0, y), (x0 + lado * 1.4, y)], fill=90, width=SS)
        dr.rectangle([x0, y0, x0 + lado * 1.4, y0 + lado], outline=160, width=2 * SS)
    ret = capa_texto(reticula)
    img = mezcla(img, VERDE * 0.5, ret * 0.6)
    def trazas(dr):
        t = np.linspace(0, 2 * math.pi, 4000)
        xs = cx + lado * 0.42 * np.sin(3 * t + 0.6)
        ys = cy + lado * 0.32 * np.sin(4 * t)
        dr.line(list(zip(xs, ys)), fill=255, width=3 * SS)
        x = np.linspace(cx - lado * 0.7, cx + lado * 0.7, 1500)
        dr.line(list(zip(x, cy - lado * 0.36 + lado * 0.05 * np.sin(x / W * 40))), fill=170, width=2 * SS)
        dr.line(list(zip(x, cy + lado * 0.38 + lado * 0.04 * np.sign(np.sin(x / W * 22)))), fill=170, width=2 * SS)
    tr = capa_texto(trazas)
    halo = capa_texto(trazas, 10 * SS)
    img = mezcla(img, col("#c8ffb8"), tr)
    img = img + VERDE[None, None, :] * (halo * 0.8)[..., None]
    f = ImageFont.truetype(MONO, int(H / 50))
    tx = capa_texto(lambda dr: (dr.text((cx - lado * 0.7, cy + lado / 2 + H * 0.02), "CH1 2V/DIV   CH2 500mV/DIV   TIME 1ms", font=f, fill=255),
                                dr.text((cx + lado * 0.45, cy - lado / 2 - H * 0.05), "X-Y  TRIG'D", font=f, fill=255)))
    img = mezcla(img, VERDE, tx * 0.7)
    img = barrido(img, 3, 0.25)
    return vineta(img, 0.7)


def radar():
    """Una pantalla de radar: anillos, el barrido que deja estela y unos ecos."""
    img = lienzo(col("#030703"))
    cx, cy, r = W * 0.62, H * 0.52, H * 0.46
    d = np.hypot(xx - cx, yy - cy)
    ang = (np.arctan2(yy - cy, xx - cx) + 2 * math.pi) % (2 * math.pi)
    barr = math.radians(300)
    estela = ((barr - ang) % (2 * math.pi))
    dentro = d < r
    img[dentro] = mezcla(img, VERDE * 0.55, np.exp(-estela * 2.2) * 0.9)[dentro]
    def anillos(dr):
        for k in range(1, 5):
            rr = r * k / 4
            dr.ellipse([cx - rr, cy - rr, cx + rr, cy + rr], outline=150, width=SS * 2)
        for a in range(0, 360, 30):
            dr.line([(cx, cy), (cx + r * math.cos(math.radians(a)), cy + r * math.sin(math.radians(a)))], fill=70, width=SS)
        dr.line([(cx, cy), (cx + r * math.cos(barr), cy + r * math.sin(barr))], fill=255, width=SS * 3)
    an = capa_texto(anillos)
    img = mezcla(img, VERDE, an * 0.7)
    rng = random.Random(4)
    def ecos(dr):
        for _ in range(9):
            a, rr = rng.uniform(0, 2 * math.pi), rng.uniform(0.15, 0.95) * r
            x, y = cx + rr * math.cos(a), cy + rr * math.sin(a)
            s = rng.uniform(4, 9) * SS
            dr.ellipse([x - s, y - s, x + s, y + s], fill=255)
    ec = capa_texto(ecos, 3 * SS)
    img = img + col("#d8ffcc")[None, None, :] * ec[..., None]
    f = ImageFont.truetype(MONO, int(H / 48))
    tx = capa_texto(lambda dr: [dr.text((W * 0.06, H * 0.1 + i * H / 30), l, font=f, fill=255) for i, l in
                                enumerate(["RANGE  40 NM", "BEARING 300", "CONTACTS 9", "", "> TRACK 03", "  SPD 412 KT", "  ALT 31000"])])
    img = mezcla(img, VERDE, tx * 0.75)
    img = barrido(img, 3, 0.25)
    return vineta(img, 0.6)


def cinta():
    """Cinta de papel perforada en ámbar cruzando en diagonal sobre negro, con sus agujeros de datos."""
    img = lienzo(col("#0a0806"))
    rng = random.Random(8)
    def una(dr, y0, ang_g, ancho):
        a = math.radians(ang_g)
        ux, uy = math.cos(a), math.sin(a)
        nx, ny = -uy, ux
        largo = W * 1.6
        x0 = -W * 0.2
        p = [(x0 + nx * -ancho / 2, y0 + ny * -ancho / 2), (x0 + ux * largo + nx * -ancho / 2, y0 + uy * largo + ny * -ancho / 2),
             (x0 + ux * largo + nx * ancho / 2, y0 + uy * largo + ny * ancho / 2), (x0 + nx * ancho / 2, y0 + ny * ancho / 2)]
        dr.polygon(p, fill=110)
        paso = ancho / 9
        t = 0.0
        while t < largo:
            bx, by = x0 + ux * t, y0 + uy * t
            for k in range(8):
                off = (k - 3.5) * paso
                if k == 3:
                    rr = paso * 0.18
                    dr.ellipse([bx + nx * off - rr, by + ny * off - rr, bx + nx * off + rr, by + ny * off + rr], fill=0)
                elif rng.random() < 0.45:
                    rr = paso * 0.33
                    dr.ellipse([bx + nx * off - rr, by + ny * off - rr, bx + nx * off + rr, by + ny * off + rr], fill=0)
            t += paso
    m = capa_texto(lambda dr: (una(dr, H * 0.05, 14, H * 0.16), una(dr, H * 0.55, 8, H * 0.2), una(dr, H * 0.9, -6, H * 0.13)))
    papel = mezcla(col("#3a2a10"), AMBAR, 0.75)
    img = mezcla(img, papel, m * 2.2)
    img = brillo(img, W * 0.5, H * 0.5, W * 0.6, AMBAR * 0.25, 0.25)
    return vineta(img, 0.65)


def ascii_monte():
    """Un paisaje de montañas hecho de caracteres, de los más densos a los más claros, en ámbar."""
    img = lienzo(col("#0a0805"))
    tam = int(H / 45)
    f = ImageFont.truetype(MONO, tam)
    cw, ch = tam * 0.6, tam * 1.15
    cols, filas = int(W / cw), int(H / ch)
    rampa = " .:-=+*#%@"
    def altura(x):
        return 0.55 + 0.12 * math.sin(x * 3.1) + 0.07 * math.sin(x * 7.3 + 1) + 0.03 * math.sin(x * 17 + 2)
    def dib(dr):
        for j in range(filas):
            v = j / filas
            fila = []
            for i in range(cols):
                u = i / cols
                h = altura(u)
                if v < h - 0.02:
                    # cielo: estrellas y un sol
                    sd = math.hypot(u - 0.72, (v - 0.28) * H / W) * 9
                    val = max(0, 1 - sd) * 0.9 + (0.25 if (i * 7 + j * 13) % 97 == 0 else 0)
                else:
                    val = 0.35 + 0.55 * min(1, (v - h) * 3) * (0.6 + 0.4 * math.sin(u * 40 + v * 25))
                fila.append(rampa[min(len(rampa) - 1, int(val * (len(rampa) - 1)))])
            dr.text((0, j * ch), "".join(fila), font=f, fill=255)
    t = capa_texto(dib)
    img = mezcla(img, AMBAR, t * 0.85)
    img = img + AMBAR[None, None, :] * (capa_texto(dib, 4 * SS) * 0.25)[..., None]
    img = barrido(img, 3, 0.2)
    return vineta(img, 0.6)


def raster():
    """Barras de raster de las demos, en magenta, cian y ámbar sobre negro, con un texto que se desplaza abajo."""
    img = lienzo(col("#06040a"))
    cols_ = [MAGENTA, CIAN, AMBAR, VERDE, col("#a46bff"), MAGENTA, CIAN]
    for i, c in enumerate(cols_):
        centro = H * 0.5 + H * 0.3 * math.sin(i * 0.9) + 0 * xx
        d = (yy - centro) / (H * 0.03)
        cil = np.clip(1 - d ** 2, 0, 1)
        img = np.maximum(img, c[None, None, :] * (cil ** 1.2)[..., None])
    f = ImageFont.truetype(MONO, int(H / 14))
    tx = capa_texto(lambda dr: dr.text((W * 0.08, H * 0.8), "GREETINGS FROM DASHOS ...", font=f, fill=255))
    sombra = capa_texto(lambda dr: dr.text((W * 0.08 + 6 * SS, H * 0.8 + 6 * SS), "GREETINGS FROM DASHOS ...", font=f, fill=255))
    img = mezcla(img, col("#000000"), sombra * 0.8)
    grad = mezcla(LUZ, col("#7fb8ff"), np.clip((yy - H * 0.8) / (H * 0.08), 0, 1))
    img = mezcla(img, grad, tx)
    img = barrido(img, 2, 0.3)
    return vineta(img, 0.45)


def vectores():
    """Gráficos vectoriales: un toro de alambre y un cubo, en cian y magenta, sobre un campo de puntos."""
    img = lienzo(col("#05040a"))
    def proy(p, cx, cy, esc):
        x, y, z = p
        f = 3.2 / (z + 4.2)
        return cx + x * f * esc, cy + y * f * esc
    def rot(p, a, b):
        x, y, z = p
        y, z = y * math.cos(a) - z * math.sin(a), y * math.sin(a) + z * math.cos(a)
        x, z = x * math.cos(b) + z * math.sin(b), -x * math.sin(b) + z * math.cos(b)
        return x, y, z
    def toro(dr):
        R, r = 1.3, 0.5
        n, m = 36, 16
        pts = [[proy(rot(((R + r * math.cos(v)) * math.cos(u), (R + r * math.cos(v)) * math.sin(u), r * math.sin(v)), 1.0, 0.5),
                     W * 0.38, H * 0.52, H * 0.42) for v in np.linspace(0, 2 * math.pi, m + 1)] for u in np.linspace(0, 2 * math.pi, n + 1)]
        for i in range(n):
            dr.line(pts[i], fill=255, width=SS * 2)
        for j in range(m):
            dr.line([pts[i][j] for i in range(n + 1)], fill=170, width=SS)
    def cubo(dr):
        vs = [(x, y, z) for x in (-1, 1) for y in (-1, 1) for z in (-1, 1)]
        p = [proy(rot(v, 0.6, 0.8), W * 0.78, H * 0.38, H * 0.22) for v in vs]
        for a in range(8):
            for b in range(a + 1, 8):
                if sum(1 for k in range(3) if vs[a][k] != vs[b][k]) == 1:
                    dr.line([p[a], p[b]], fill=255, width=SS * 3)
    t1, t2 = capa_texto(toro), capa_texto(cubo)
    img = mezcla(img, CIAN, t1 * 0.9)
    img = img + CIAN[None, None, :] * (capa_texto(toro, 6 * SS) * 0.4)[..., None]
    img = mezcla(img, MAGENTA, t2)
    img = img + MAGENTA[None, None, :] * (capa_texto(cubo, 8 * SS) * 0.6)[..., None]
    rng = np.random.default_rng(26)
    ys, xs = rng.integers(0, H, 900), rng.integers(0, W, 900)
    img[ys, xs] = 200
    img = barrido(img, 3, 0.2)
    return vineta(img, 0.55)


def estrellas():
    """Un túnel de estrellas: rayas que salen del centro, más largas y claras cuanto más cerca."""
    img = lienzo(col("#020206"))
    cx, cy = W * 0.5, H * 0.5
    rng = random.Random(27)
    def dib(dr):
        for _ in range(1400):
            a = rng.uniform(0, 2 * math.pi)
            z = rng.uniform(0.05, 1)
            r0 = (1 - z) ** 2 * W * 0.7 + 10
            r1 = r0 * (1 + 0.25 * (1 - z))
            v = int(255 * (1 - z) ** 0.8)
            dr.line([(cx + r0 * math.cos(a), cy + r0 * math.sin(a)), (cx + r1 * math.cos(a), cy + r1 * math.sin(a))], fill=v,
                    width=max(SS, int(3 * SS * (1 - z))))
    t = capa_texto(dib)
    img = img + col("#e8f4ff")[None, None, :] * t[..., None]
    img = brillo(img, cx, cy, W * 0.12, col("#6a7cff"), 0.5)
    img = img + VERDE[None, None, :] * (capa_texto(dib, 5 * SS) * 0.25)[..., None]
    return vineta(img, 0.5)


def bbs():
    """La portada de una BBS en arte de bloques: un marco doble, el logotipo con bloques y el menú, en magenta y cian."""
    img = lienzo(col("#07050c"))
    tam = int(H / 38)
    f = ImageFont.truetype(MONO, tam)
    fg = ImageFont.truetype(MONO, int(H / 9))
    def marco(dr):
        x0, y0, x1, y1 = W * 0.12, H * 0.12, W * 0.88, H * 0.88
        dr.rectangle([x0, y0, x1, y1], outline=255, width=3 * SS)
        dr.rectangle([x0 + 10 * SS, y0 + 10 * SS, x1 - 10 * SS, y1 - 10 * SS], outline=255, width=SS)
    def menu(dr):
        lineas = ["[1] Message bases        [5] Who's online",
                  "[2] File areas           [6] Door games",
                  "[3] Paq: new programs    [7] Your settings",
                  "[4] Chat with the sysop  [G] Goodbye",
                  "",
                  "Node 1 of 4  -  14400 baud  -  ANSI detected",
                  "Command: _"]
        for i, l in enumerate(lineas):
            dr.text((W * 0.2, H * 0.52 + i * tam * 1.4), l, font=f, fill=255)
    def logo(dr):
        dr.text((W * 0.2, H * 0.2), "DASH BBS", font=fg, fill=255)
    m = capa_texto(marco)
    img = mezcla(img, CIAN, m * 0.8)
    lg = capa_texto(logo)
    grad = mezcla(MAGENTA, AMBAR, np.clip((yy - H * 0.2) / (H * 0.12), 0, 1))
    # el logo a bloques: se cuantiza en celdas
    celda = int(H / 90)
    lgq = lg[::celda, ::celda].repeat(celda, 0).repeat(celda, 1)[:H, :W]
    hueco = ((xx.astype(int) % celda) < celda * 0.85) & ((yy.astype(int) % celda) < celda * 0.85)
    img = mezcla(img, grad, (lgq > 0.5) * hueco)
    img = mezcla(img, CIAN * 0.95, capa_texto(menu))
    img = barrido(img, 3, 0.2)
    return vineta(img, 0.5)


# ---------------------------------------------------------------- Zafiro, segunda tanda
















def amanecer():
    """Montañas de acero en capas, del azul profundo al claro, con un sol naranja que asoma: el paisaje de AmigaOS 4."""
    img = mezcla(col("#f6e2c8"), col("#9fbbe0"), np.clip(1 - V * 1.6, 0, 1))
    img = brillo(img, W * 0.68, H * 0.52, W * 0.1, NARANJA, 0.9)
    d = np.hypot(xx - W * 0.68, yy - H * 0.52)
    img[d < H * 0.07] = col("#ffcf8a")
    for k, c in enumerate([col("#a9c0dc"), col("#7f9cc4"), col("#4e74aa"), col("#2b4f87"), col("#16305a")]):
        base = H * (0.5 + 0.1 * k)
        perfil = base - H * (0.12 - 0.015 * k) * (0.6 * np.sin(xx / W * (4 + k) + k * 2) + 0.4 * np.sin(xx / W * (11 + 2 * k) + k))
        m = yy > perfil
        img[m] = mezcla(c, LUZ, np.clip((yy - perfil) / H * 0.0, 0, 1))[m]
    return img



# ---------------------------------------------------------------- Zafiro, tercera tanda (la que gustó)
HONDO, MEDIO, CLARO = col("#0a1f44"), col("#1f5aa6"), col("#9cc7f2")
BLANCO, NAR = col("#ffffff"), col("#ff9a3c")


def cielo(arriba=HONDO, abajo=MEDIO, curva=1.0):
    return mezcla(arriba, abajo, np.clip(V, 0, 1) ** curva)


def planeta():
    """El arco de un planeta azul con su atmósfera, estrellas y el sol naranja asomando por el borde."""
    img = lienzo(col("#030a1c"))
    rng = np.random.default_rng(41)
    n = 1500
    ys, xs = rng.integers(0, H, n), rng.integers(0, W, n)
    img[ys, xs] = (rng.random(n)[:, None] ** 3) * 255
    cx, cy, r = W * 0.5, H * 2.05, H * 1.45
    d = np.hypot(xx - cx, yy - cy)
    dentro = d < r
    t = np.clip((r - d) / (H * 0.6), 0, 1)
    superficie = mezcla(col("#5fa8ff"), col("#06183a"), t ** 0.5)
    img[dentro] = superficie[dentro]
    atm = np.exp(-((d - r) / (H * 0.025)) ** 2) + 0.5 * np.exp(-np.clip(d - r, 0, None) / (H * 0.06)) * (d > r)
    img = img + col("#7fc0ff")[None, None, :] * (atm * 0.9)[..., None]
    sx, sy = cx + r * math.sin(-0.35), cy - r * math.cos(-0.35)
    img = brillo(img, sx, sy - H * 0.01, H * 0.05, col("#fff2d8"), 1.6)
    img = brillo(img, sx, sy, H * 0.25, NAR, 0.55)
    franja = np.exp(-((d - r) / (H * 0.01)) ** 2) * np.exp(-((xx - sx) / (W * 0.25)) ** 2)
    img = img + NAR[None, None, :] * (franja * 0.8)[..., None]
    return img


def guilloche():
    """Líneas finas entrelazadas como en un billete: rosetas de curvas en azul claro y blanco sobre azul hondo."""
    img = cielo(HONDO, col("#163f7d"))
    img = brillo(img, W * 0.62, H * 0.48, W * 0.4, MEDIO, 0.5)
    def dib(dr):
        cx, cy = W * 0.62, H * 0.48
        t = np.linspace(0, 2 * math.pi, 6000)
        for k in range(36):
            fase = k * 2 * math.pi / 36
            R, r_, d_ = H * 0.36, H * 0.13, H * (0.09 + 0.002 * k)
            x = cx + (R - r_) * np.cos(t + fase) + d_ * np.cos((R - r_) / r_ * t + fase)
            y = cy + (R - r_) * np.sin(t + fase) - d_ * np.sin((R - r_) / r_ * t + fase)
            dr.line(list(zip(x, y)), fill=110, width=SS)
        for k in range(60):
            a = k / 60
            x = np.linspace(0, W, 1200)
            y = H * (0.15 + 0.7 * a) + H * 0.05 * np.sin(x / W * 6 + a * 9) * np.sin(x / W * 2.2)
            dr.line(list(zip(x, y)), fill=40, width=SS)
    m = capa_texto(dib)
    img = mezcla(img, col("#cfe5ff"), m)
    img = img + col("#7fb8ff")[None, None, :] * (capa_texto(dib, 6 * SS) * 0.35)[..., None]
    return vineta(img, 0.35)


def rayos():
    """Rayos de luz que bajan desde arriba en un azul hondo, con polvo que brilla."""
    img = cielo(col("#0c2a5c"), col("#04122b"), 0.8)
    cx, cy = W * 0.35, -H * 0.25
    ang = np.arctan2(yy - cy, xx - cx)
    rng = random.Random(43)
    haz = np.zeros((H, W), np.float32)
    for _ in range(14):
        a0, an = rng.uniform(0.7, 2.2), rng.uniform(0.01, 0.05)
        haz += np.exp(-((ang - a0) / an) ** 2) * rng.uniform(0.2, 0.6)
    caida = np.exp(-np.hypot(xx - cx, yy - cy) / (H * 1.1))
    img = img + col("#8cc4ff")[None, None, :] * (haz * caida * 1.4)[..., None]
    img = brillo(img, cx, 0, W * 0.25, col("#bfe0ff"), 0.5)
    r2 = np.random.default_rng(43)
    n = 700
    ys, xs = r2.integers(0, H, n), r2.integers(0, W, n)
    v = (haz * caida)[ys, xs]
    img[ys, xs] += (np.clip(v * 3, 0, 1) * 220)[:, None]
    return vineta(img, 0.4)


def malla():
    """Una malla de ondas en perspectiva hecha de puntos y líneas finas, celeste sobre azul hondo."""
    img = cielo(HONDO, col("#123a78"), 0.7)
    img = brillo(img, W * 0.5, H * 0.55, W * 0.5, MEDIO, 0.4)
    def dib(dr, solo_puntos=False):
        nx, nz = 120, 60
        filas = []
        for j in range(nz):
            z = 1 + j * 0.18
            fila = []
            for i in range(nx):
                x = (i / (nx - 1) - 0.5) * 14
                y = 0.55 * math.sin(x * 0.7 + z * 0.9) * math.cos(z * 0.35) + 0.25 * math.sin(x * 1.7 - z)
                px = W / 2 + x / z * W * 0.18
                py = H * 0.4 + (1.6 - y) / z * H * 0.32
                fila.append((px, py))
            filas.append(fila)
        for j, fila in enumerate(filas):
            v = int(255 * (1 - j / nz) ** 1.3)
            if solo_puntos:
                for p in fila[::2]:
                    dr.ellipse([p[0] - SS * 1.5, p[1] - SS * 1.5, p[0] + SS * 1.5, p[1] + SS * 1.5], fill=v)
            else:
                dr.line(fila, fill=v // 2, width=SS)
    img = mezcla(img, col("#a9d6ff"), capa_texto(dib))
    pts = capa_texto(lambda dr: dib(dr, True))
    img = mezcla(img, BLANCO, pts)
    img = img + col("#7fc0ff")[None, None, :] * (capa_texto(lambda dr: dib(dr, True), 5 * SS) * 0.6)[..., None]
    return vineta(img, 0.4)


def lowpoly():
    """Triángulos facetados en azules, con la luz desde arriba a la derecha y alguna faceta naranja."""
    rng = random.Random(45)
    base = Image.new("RGB", (W, H))
    dr = ImageDraw.Draw(base)
    nx, ny = 22, 13
    pts = [[(i * W / (nx - 1) + (rng.uniform(-0.35, 0.35) * W / nx if 0 < i < nx - 1 else 0),
             j * H / (ny - 1) + (rng.uniform(-0.35, 0.35) * H / ny if 0 < j < ny - 1 else 0)) for i in range(nx)] for j in range(ny)]
    for j in range(ny - 1):
        for i in range(nx - 1):
            a, b, c, d = pts[j][i], pts[j][i + 1], pts[j + 1][i], pts[j + 1][i + 1]
            for tri in ((a, b, c), (b, d, c)):
                cx = sum(p[0] for p in tri) / 3 / W
                cy = sum(p[1] for p in tri) / 3 / H
                luz = np.clip(0.25 + 0.55 * cx * (1 - cy) + 0.35 * (1 - cy) + rng.uniform(-0.08, 0.08), 0, 1)
                c0 = mezcla(col("#071a3d"), col("#6fb0f5"), luz)
                if rng.random() < 0.007:
                    c0 = mezcla(NAR, col("#ffd2a0"), rng.random() * 0.4)
                dr.polygon(tri, fill=tuple(int(v) for v in c0))
    img = np.asarray(base, np.float32)
    img = brillo(img, W * 0.85, 0, W * 0.4, col("#cfe6ff"), 0.25)
    return img


def cromo():
    """Gotas de metal líquido azul con reflejos, como metabolas pulidas, sobre un azul en degradado."""
    img = cielo(col("#1a3c74"), col("#a8c8ea"), 1.3)
    rng = random.Random(46)
    campo = np.zeros((H, W), np.float32)
    bolas = [(rng.uniform(0.15, 0.85) * W, rng.uniform(0.25, 0.8) * H, rng.uniform(0.06, 0.14) * H) for _ in range(9)]
    for bx, by, br in bolas:
        campo += np.exp(-((xx - bx) ** 2 + (yy - by) ** 2) / (br * br))
    campo = campo / 0.45
    dentro = campo > 1
    alto = np.sqrt(np.clip(campo - 1, 0, None)) * H * 0.12
    k = np.exp(-np.arange(-9 * SS, 9 * SS + 1) ** 2 / (2 * (3 * SS) ** 2)); k /= k.sum()
    alto = np.apply_along_axis(lambda f: np.convolve(f, k, 'same'), 0, alto)
    alto = np.apply_along_axis(lambda f: np.convolve(f, k, 'same'), 1, alto).astype(np.float32)
    gy, gx = np.gradient(alto)
    nz = 1 / np.sqrt(gx ** 2 + gy ** 2 + 1)
    nx_, ny_ = -gx * nz, -gy * nz
    # entorno: el suelo claro abajo y el cielo hondo arriba, que se reflejan según la normal
    ry = ny_
    refl = mezcla(col("#0a1f44"), col("#bcd9f7"), np.clip(0.5 + ry * 0.9, 0, 1))
    refl = mezcla(refl, col("#3f78c0"), np.clip(nz, 0, 1) ** 4 * 0.6)
    lx, ly, lz = -0.45, -0.6, 0.66
    esp = np.clip(nx_ * lx + ny_ * ly + nz * lz, 0, 1) ** 40
    refl = refl + BLANCO[None, None, :] * esp[..., None] * 1.5
    franja = np.exp(-((ry - 0.35) / 0.06) ** 2) * (nz < 0.9)
    refl = mezcla(refl, NAR, franja * 0.5)
    borde = np.clip((campo - 1) * 8, 0, 1)
    img = mezcla(img, refl, borde)
    som = np.clip(campo * 0.6 - 0.3, 0, 0.4) * (~dentro)
    img = img * (1 - som * 0.5)[..., None]
    return img


def topografico():
    """Curvas de nivel de una montaña, finas y en azul claro, sobre un azul hondo con luz arriba."""
    img = cielo(col("#0b2550"), col("#05132c"))
    img = brillo(img, W * 0.7, H * 0.2, W * 0.45, col("#2e6fc0"), 0.5)
    rng = np.random.default_rng(47)
    alt = np.zeros((H // 4, W // 4), np.float32)
    yq, xq = np.mgrid[0:H // 4, 0:W // 4].astype(np.float32)
    for _ in range(14):
        cx, cy = rng.uniform(0, W // 4), rng.uniform(0, H // 4)
        s = rng.uniform(40, 160) * (W / 3840)
        alt += rng.uniform(0.4, 1.0) * np.exp(-(((xq - cx) ** 2 + (yq - cy) ** 2) / (2 * (s * 4) ** 2)))
    alt += 0.08 * np.sin(xq / 23) * np.cos(yq / 31)
    a = np.asarray(Image.fromarray(alt).resize((W, H), Image.BICUBIC), np.float32)
    k = a * 28
    f = np.abs(k - np.round(k))
    gy, gx = np.gradient(k)
    g = np.hypot(gx, gy) + 1e-4
    linea = np.clip(1 - f / (g * 1.3), 0, 1)
    gruesa = (np.round(k).astype(int) % 5 == 0)
    img = mezcla(img, col("#8fc3ff"), linea * np.where(gruesa, 0.85, 0.4))
    cima = np.unravel_index(np.argmax(a), a.shape)
    img = brillo(img, cima[1], cima[0], H * 0.012, NAR, 1.2)
    return vineta(img, 0.4)


def aurora():
    """Velos de luz que ondean en azul y cian, con un hilo naranja, sobre azul casi negro."""
    img = cielo(col("#040d22"), col("#0d2a5a"), 1.2)
    for k, (c, a) in enumerate([(col("#3f8cff"), 0.9), (col("#6fe0ff"), 0.7), (col("#8a7bff"), 0.5), (NAR, 0.55)]):
        centro = H * (0.38 + 0.1 * k) + H * 0.12 * np.sin(xx / W * (3 + k * 0.7) + k * 1.7) + H * 0.05 * np.sin(xx / W * 11 + k)
        d = yy - centro
        ancho = H * (0.004 if c is NAR else 0.012)
        hilo = np.exp(-(d / ancho) ** 2)
        velo = np.exp(-np.clip(-d, 0, None) / (H * 0.12)) * (d < 0) * (0.75 + 0.25 * np.sin(xx / W * 23 + k * 3) * np.sin(xx / W * 7.3 + k))
        img = img + c[None, None, :] * ((hilo * 0.9 + velo * (0 if c is NAR else 0.35)) * a)[..., None]
    rng = np.random.default_rng(48)
    n = 500
    ys, xs = rng.integers(0, int(H * 0.45), n), rng.integers(0, W, n)
    img[ys, xs] += (rng.random(n)[:, None] ** 3) * 200
    return vineta(img, 0.35)


# ---------------------------------------------------------------- Zafiro, más

def plano():
    """El plano de un ordenador de los ochenta, en papel azul claro: placa, chips, ranuras y cotas en líneas finas."""
    img = mezcla(col("#e9f0f8"), col("#cfdcec"), V)
    paso = H // 54
    rej = ((xx.astype(int) % paso == 0) | (yy.astype(int) % paso == 0))
    img[rej] = mezcla(img, col("#9cb3d1"), 0.35)[rej]
    grueso = ((xx.astype(int) % (paso * 5) == 0) | (yy.astype(int) % (paso * 5) == 0))
    img[grueso] = mezcla(img, col("#7f9cc4"), 0.45)[grueso]
    f = ImageFont.truetype(MONO, int(H / 60))
    fg = ImageFont.truetype(MONO, int(H / 34))
    def dib(dr):
        x0, y0, x1, y1 = W * 0.18, H * 0.2, W * 0.84, H * 0.8
        dr.rectangle([x0, y0, x1, y1], outline=255, width=3)
        chips = [("CPU 68000", 0.08, 0.15, 0.22, 0.12), ("AGNUS", 0.40, 0.15, 0.14, 0.14), ("DENISE", 0.60, 0.15, 0.12, 0.10),
                 ("PAULA", 0.60, 0.35, 0.12, 0.10), ("CIA A", 0.08, 0.40, 0.10, 0.08), ("CIA B", 0.22, 0.40, 0.10, 0.08),
                 ("ROM", 0.40, 0.42, 0.14, 0.08), ("RAM 2 MB", 0.08, 0.62, 0.40, 0.12)]
        bw, bh = x1 - x0, y1 - y0
        for nombre, cx, cy, cw, ch in chips:
            a, b = x0 + bw * cx, y0 + bh * cy
            c, d = a + bw * cw, b + bh * ch
            dr.rectangle([a, b, c, d], outline=255, width=2)
            for k in range(int(cw * 60)):
                px = a + (k + 0.5) * (c - a) / int(cw * 60)
                dr.line([(px, b - 6), (px, b)], fill=255, width=1)
                dr.line([(px, d), (px, d + 6)], fill=255, width=1)
            dr.text((a + 8, b + 6), nombre, font=f, fill=255)
        for i in range(4):
            a = x0 + bw * (0.80 + 0.035 * i)
            dr.rectangle([a, y0 + bh * 0.1, a + bw * 0.02, y0 + bh * 0.85], outline=255, width=2)
        # cotas
        dr.line([(x0, y1 + 30), (x1, y1 + 30)], fill=255, width=1)
        for x in (x0, x1):
            dr.line([(x, y1 + 20), (x, y1 + 40)], fill=255, width=1)
        dr.text(((x0 + x1) / 2 - 60, y1 + 36), "350,0 mm", font=f, fill=255)
        dr.text((x0, y0 - H * 0.07), "DASH 1000  -  MAINBOARD  REV. A", font=fg, fill=255)
        dr.text((x1 - W * 0.16, y1 + H * 0.06), "SHEET 1 OF 1   SCALE 1:2", font=f, fill=255)
    t = capa_texto(dib)
    img = mezcla(img, col("#1f4f94"), t * 0.9)
    img = brillo(img, W * 0.86, H * 0.12, W * 0.25, NARANJA * 0.5, 0.25)
    return img


def burbujas():
    """Burbujas de cristal desenfocadas sobre azul claro, con una luz cálida."""
    img = mezcla(col("#3a6fb5"), col("#e8f0fa"), np.clip(V * 1.1, 0, 1))
    img = brillo(img, W * 0.2, H * 0.25, W * 0.3, col("#ffc27a"), 0.35)
    rng = random.Random(31)
    capa = np.zeros((H, W), np.float32)
    for _ in range(45):
        cx, cy, r = rng.uniform(0, W), rng.uniform(0, H), rng.uniform(0.02, 0.09) * W
        d = np.hypot(xx - cx, yy - cy) / r
        capa = np.maximum(capa, np.clip(1 - d, 0, 1) ** 0.3 * (d < 1) * rng.uniform(0.15, 0.45) + np.exp(-((d - 0.95) / 0.04) ** 2) * 0.35)
    img = mezcla(img, LUZ, capa)
    return img


def seda():
    """Cintas de seda azul y una naranja, finas y translúcidas, que cruzan en curva sobre acero claro."""
    img = mezcla(col("#f2f6fb"), col("#a9bcd6"), V)
    for k, (c, a) in enumerate([(col("#1f4f94"), 0.55), (col("#3a78c8"), 0.45), (NARANJA, 0.6), (col("#6f95c9"), 0.4), (col("#163b70"), 0.5)]):
        centro = H * (0.35 + 0.12 * k) + H * 0.18 * np.sin(xx / W * 2.4 + k * 1.3) - (xx / W) * H * 0.25
        ancho = H * (0.03 + 0.05 * (0.5 + 0.5 * np.sin(xx / W * 3 + k)))
        d = (yy - centro) / ancho
        m = np.exp(-d ** 2)
        brillo_ = np.exp(-((d + 0.4) / 0.25) ** 2)
        img = mezcla(img, c, m * a)
        img = mezcla(img, LUZ, brillo_ * 0.6 * a)
    return img


def isometrico():
    """Una ciudad isométrica de cubos en acero y azul, con algún tejado naranja, sobre cielo claro."""
    img = mezcla(LUZ, col("#b9cbe2"), V)
    lado = H / 16
    rng = random.Random(33)
    base = Image.fromarray(np.clip(img, 0, 255).astype(np.uint8))
    dr = ImageDraw.Draw(base)
    cx0, cy0 = W * 0.5, H * 0.28
    def iso(i, j, k):
        return cx0 + (i - j) * lado * 0.866, cy0 + (i + j) * lado * 0.5 - k * lado
    for s in range(0, 30):
        for i in range(0, s + 1):
            j = s - i
            if i > 15 or j > 15:
                continue
            h = rng.choice([0, 0, 1, 1, 2, 3, 4])
            for k in range(h + 1):
                top = [iso(i, j, k + 1), iso(i + 1, j, k + 1), iso(i + 1, j + 1, k + 1), iso(i, j + 1, k + 1)]
                izq = [iso(i, j + 1, k), iso(i + 1, j + 1, k), iso(i + 1, j + 1, k + 1), iso(i, j + 1, k + 1)]
                der = [iso(i + 1, j, k), iso(i + 1, j + 1, k), iso(i + 1, j + 1, k + 1), iso(i + 1, j, k + 1)]
                tejado = (k == h and rng.random() < 0.08)
                dr.polygon(izq, fill=(120, 146, 184), outline=(70, 96, 140))
                dr.polygon(der, fill=(84, 112, 160), outline=(60, 86, 130))
                dr.polygon(top, fill=(240, 138, 36) if tejado else (214, 226, 242), outline=(140, 162, 196))
    img = np.asarray(base, np.float32)
    return img


def plasma():
    """El plasma de las demos, suave, en azules y un toque naranja, como un cielo de AmigaOS 4."""
    v = (np.sin(xx / W * 7) + np.sin(yy / H * 5 + 1) + np.sin((xx + yy) / W * 6) + np.sin(np.hypot(xx - W * 0.7, yy - H * 0.3) / W * 11))
    t = (v + 4) / 8
    a, b, c = col("#1d4c8f"), col("#a9c4e6"), col("#f5d2a8")
    img = mezcla(a, b, np.clip(t * 1.6, 0, 1))
    img = mezcla(img, c, np.clip((t - 0.62) * 3, 0, 1) * 0.7)
    img = mezcla(img, LUZ, np.clip((V - 0.6) / 0.4, 0, 1) * 0.4)
    return img


def disquete():
    """Un disquete de 3,5" en plano y en despiece, en líneas azules sobre papel claro."""
    img = mezcla(col("#eef3f9"), col("#d3deec"), V)
    paso = H // 54
    rej = ((xx.astype(int) % paso == 0) | (yy.astype(int) % paso == 0))
    img[rej] = mezcla(img, col("#a9bdd8"), 0.3)[rej]
    f = ImageFont.truetype(MONO, int(H / 55))
    fg = ImageFont.truetype(MONO, int(H / 34))
    def dib(dr):
        def disco(x, y, s, w):
            dr.rounded_rectangle([x, y, x + s, y + s], radius=s * 0.03, outline=255, width=w)
            dr.rectangle([x + s * 0.25, y, x + s * 0.72, y + s * 0.3], outline=255, width=w)  # el metal
            dr.rectangle([x + s * 0.55, y + s * 0.04, x + s * 0.65, y + s * 0.25], outline=255, width=w)
            dr.rectangle([x + s * 0.15, y + s * 0.45, x + s * 0.85, y + s * 0.98], outline=255, width=w)  # etiqueta
            dr.rectangle([x + s * 0.04, y + s * 0.85, x + s * 0.1, y + s * 0.93], outline=255, width=w)
        s = H * 0.5
        disco(W * 0.14, H * 0.24, s, 3 * SS)
        dr.text((W * 0.14 + s * 0.2, H * 0.24 + s * 0.55), "WORKBENCH", font=fg, fill=255)
        dr.text((W * 0.14 + s * 0.2, H * 0.24 + s * 0.65), "DASHOS  DISK 1", font=f, fill=255)
        # despiece
        x0, y0 = W * 0.6, H * 0.2
        for i in range(3):
            dr.rounded_rectangle([x0 + i * 40 * SS, y0 + i * 110 * SS, x0 + i * 40 * SS + s * 0.55, y0 + i * 110 * SS + s * 0.55], radius=12, outline=255, width=2 * SS)
        rr = s * 0.2
        cx, cy = x0 + 40 * SS + s * 0.275, y0 + 110 * SS + s * 0.275
        dr.ellipse([cx - rr, cy - rr, cx + rr, cy + rr], outline=255, width=2 * SS)
        dr.ellipse([cx - rr * 0.2, cy - rr * 0.2, cx + rr * 0.2, cy + rr * 0.2], outline=255, width=2 * SS)
        dr.text((x0, y0 + 360 * SS), "1  SHELL   2  DISK   3  SHUTTER", font=f, fill=255)
        dr.text((W * 0.14, H * 0.86), "880 KB  DOUBLE DENSITY   80 TRACKS x 2 SIDES x 11 SECTORS", font=f, fill=255)
    t = capa_texto(dib)
    img = mezcla(img, col("#1f4f94"), t * 0.9)
    img = brillo(img, W * 0.9, H * 0.1, W * 0.2, NARANJA * 0.5, 0.25)
    return img


def teclado():
    """Teclas de un teclado de los ochenta en perspectiva, gris claro, con una tecla naranja encendida."""
    img = mezcla(col("#dfe6ef"), col("#9fb0c6"), V)
    base = Image.fromarray(np.clip(img, 0, 255).astype(np.uint8))
    dr = ImageDraw.Draw(base)
    f = ImageFont.truetype(MONO, int(H / 40))
    filas = ["ESC F1 F2 F3 F4 F5 F6 F7 F8 F9 F10", "` 1 2 3 4 5 6 7 8 9 0 - = DEL", "TAB Q W E R T Y U I O P [ ] RET",
             "CTRL A S D F G H J K L ; ' #", "SHIFT Z X C V B N M , . / SHIFT", "ALT A SPACE A ALT"]
    def p(x, y):  # perspectiva: más lejos arriba
        t = y / H
        esc = 0.55 + 0.6 * t
        return W / 2 + (x - W / 2) * esc, H * 0.12 + y * (0.45 + 0.55 * t)
    tam = W / 16
    y = H * 0.02
    for fi, fila in enumerate(filas):
        teclas = fila.split(" ")
        x = W / 2 - len(teclas) * tam * 0.55
        for tk in teclas:
            w = tam * (2.2 if len(tk) > 2 and tk not in ("F10",) else (6 if tk == "SPACE" else 1.0))
            x0, y0, x1, y1 = x, y, x + w * 1.0 - tam * 0.12, y + tam * 0.9
            q = [p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]
            luz = tk == "A" and fi == 5
            dr.polygon([(a, b + 8 * SS) for a, b in q], fill=(110, 124, 146))
            dr.polygon(q, fill=(240, 138, 36) if luz else (238, 242, 247), outline=(150, 164, 186))
            cx, cy = p((x0 + x1) / 2 - tam * 0.2, (y0 + y1) / 2 - tam * 0.2)
            dr.text((cx, cy), tk, font=f, fill=(255, 255, 255) if luz else (60, 80, 110))
            x += w
        y += tam * 1.0
    img = np.asarray(base, np.float32)
    img = mezcla(img, LUZ, np.clip(1 - V * 3, 0, 1) * 0.6)  # se pierde arriba
    return img


def hexagonos():
    """Un mosaico de hexágonos de cristal en azules, más claros hacia una esquina, con unos pocos naranjas."""
    img = mezcla(col("#2b5d9f"), col("#e8f0fa"), np.clip((U * 0.6 + V * 0.6), 0, 1))
    r = H / 14
    q = (2 / 3 * xx) / r
    rr = (-1 / 3 * xx + math.sqrt(3) / 3 * yy) / r
    # redondeo a la celda hexagonal (coordenadas cúbicas)
    x3, z3 = q, rr
    y3 = -x3 - z3
    rx, ry, rz = np.round(x3), np.round(y3), np.round(z3)
    dx, dy, dz = np.abs(rx - x3), np.abs(ry - y3), np.abs(rz - z3)
    m1 = (dx > dy) & (dx > dz)
    rx = np.where(m1, -ry - rz, rx)
    m2 = ~m1 & (dy > dz)
    ry = np.where(m2, -rx - rz, ry)
    rz = np.where(~m1 & ~m2, -rx - ry, rz)
    borde = np.maximum.reduce([np.abs(rx - x3), np.abs(ry - y3), np.abs(rz - z3)])
    semilla = (rx * 73 + rz * 151) % 97
    tono = (semilla / 97)
    img = mezcla(img, LUZ, tono * 0.25)
    naranja = semilla < 3
    img[naranja] = mezcla(img, NARANJA, 0.7)[naranja]
    linea = borde > 0.46
    img[linea] = mezcla(img, LUZ, 0.7)[linea]
    return img


TERMINAL = [("terminal-rejilla.png", rejilla_neon), ("terminal-fosforo.png", fosforo), ("terminal-circuito.png", circuito),
            ("terminal-ciudad.png", ciudad), ("terminal-osciloscopio.png", osciloscopio), ("terminal-radar.png", radar),
            ("terminal-cinta.png", cinta), ("terminal-ascii.png", ascii_monte), ("terminal-raster.png", raster),
            ("terminal-vectores.png", vectores), ("terminal-estrellas.png", estrellas), ("terminal-bbs.png", bbs)]
ZAFIRO = [("zafiro-planeta.png", planeta), ("zafiro-rayos.png", rayos), ("zafiro-aurora.png", aurora),
          ("zafiro-malla.png", malla), ("zafiro-facetas.png", lowpoly), ("zafiro-cromo.png", cromo),
          ("zafiro-guilloche.png", guilloche), ("zafiro-topografico.png", topografico), ("zafiro-tablero.png", tablero),
          ("zafiro-cobre.png", barras_cobre), ("zafiro-cristal.png", cristal), ("zafiro-amanecer.png", amanecer),
          ("zafiro-plano.png", plano), ("zafiro-burbujas.png", burbujas), ("zafiro-seda.png", seda),
          ("zafiro-isometrico.png", isometrico), ("zafiro-plasma.png", plasma), ("zafiro-disquete.png", disquete),
          ("zafiro-teclado.png", teclado), ("zafiro-hexagonos.png", hexagonos)]
FONDOS = TERMINAL + ZAFIRO


def fondos(dir_):
    """Escribe los 32 fondos en `dir_`, salvo que ya estén y sean de esta versión del fichero. Devuelve sus nombres."""
    huella = hashlib.sha256(open(os.path.abspath(__file__), "rb").read()).hexdigest()
    marca = os.path.join(dir_, ".huella")
    nombres = [n for n, _ in FONDOS]
    if os.path.exists(marca) and open(marca).read() == huella and all(os.path.exists(os.path.join(dir_, n)) for n in nombres):
        return nombres
    os.makedirs(dir_, exist_ok=True)
    for n, fn in FONDOS:
        guardar(fn(), os.path.join(dir_, n))
    with open(marca, "w") as f:
        f.write(huella)
    return nombres


if __name__ == "__main__":
    os.makedirs(sys.argv[1], exist_ok=True)
    for n, fn in FONDOS:
        if len(sys.argv) == 2 or any(s in n for s in sys.argv[2:]):
            guardar(fn(), os.path.join(sys.argv[1], n))
            print(n)
