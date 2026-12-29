"""Genera los iconos de la app sin dependencias externas (PNG + ICO).

Dibuja un tacho de basura naranja sombreado sobre un fondo negro redondeado.
"""
import os
import struct
import zlib

SS = 3  # submuestras por eje para suavizar bordes


def clamp(v: float, lo: float, hi: float) -> float:
    return lo if v < lo else hi if v > hi else v


def rounded_rect(x, y, x0, y0, x1, y1, r) -> bool:
    dx = max(x0 + r - x, 0.0, x - (x1 - r))
    dy = max(y0 + r - y, 0.0, y - (y1 - r))
    return dx * dx + dy * dy <= r * r


def bg_alpha(x, y) -> float:
    """Cuadrado negro con esquinas redondeadas (recorta el borde con AA)."""
    half = 0.5
    r = 0.22
    dx = max(abs(x - half) - (half - r), 0.0)
    dy = max(abs(y - half) - (half - r), 0.0)
    dist = (dx * dx + dy * dy) ** 0.5 - r
    return clamp(0.5 - dist / 0.004, 0.0, 1.0)


def orange(shade: float, r=255.0, g=122.0, b=18.0):
    s = clamp(shade, 0.45, 1.25)
    return (clamp(r * s, 0, 255), clamp(g * s, 0, 255), clamp(b * s, 0, 255))


def can_pixel(x, y):
    """Devuelve (r, g, b, cubierto) del tacho de basura, o None si esta fuera."""
    # Sombreado: luz desde arriba a la izquierda, sombra hacia abajo a la derecha.
    shade = 1.10 - 0.42 * ((x - 0.25) / 0.50) - 0.26 * ((y - 0.20) / 0.62)
    shade = max(shade, 0.60)

    # Asa de la tapa.
    if rounded_rect(x, y, 0.412, 0.150, 0.588, 0.262, 0.036):
        return orange(shade * 0.82) + (True,)

    # Tapa.
    if rounded_rect(x, y, 0.215, 0.250, 0.785, 0.352, 0.040):
        s = shade
        if y < 0.285:
            s = min(1.25, s + 0.22)
        elif y > 0.325:
            s = s * 0.82
        return orange(s) + (True,)

    # Cuerpo (trapecio con base redondeada).
    top, bottom = 0.372, 0.840
    if top <= y <= bottom:
        t = (y - top) / (bottom - top)
        hw = 0.228 - 0.052 * t
        rb = 0.052
        if y <= bottom - rb:
            inside = abs(x - 0.5) <= hw
        else:
            cx = 0.5 + (0.176 - rb)
            dx = abs(x - 0.5) - (0.176 - rb)
            dy = y - (bottom - rb)
            inside = dx <= 0 or dx * dx + dy * dy <= rb * rb
        if inside:
            s = shade
            # Borde superior de la lata un poco mas claro.
            if y < top + 0.018:
                s = min(1.25, s + 0.14)
            # Relieve lateral: izquierda iluminada, derecha en sombra.
            s *= 1.0 - 0.18 * max(0.0, (x - 0.5) / 0.23)
            # Ranuras verticales.
            for gx in (0.392, 0.5, 0.608):
                if rounded_rect(x, y, gx - 0.011, 0.455, gx + 0.011, 0.772, 0.010):
                    s *= 0.48
            return orange(s) + (True,)

    return None


def sample(x, y):
    """Color RGBA (enteros) de un punto en coordenadas 0..1."""
    a = bg_alpha(x, y)
    # Fondo negro con un leve degradado.
    v = 7.0 - 5.0 * y
    r = g = b = v
    cov = a
    can = can_pixel(x, y)
    if can is not None:
        cr, cg, cb, _ = can
        r, g, b = cr, cg, cb
        cov = max(a, 1.0)
    return (r, g, b, cov)


def make_png(size: int) -> bytes:
    rows = []
    inv = 1.0 / size
    sub = inv / SS
    n = SS * SS
    for py in range(size):
        row = bytearray()
        for px in range(size):
            ar = ag = ab = aa = 0.0
            for sy in range(SS):
                y = (py + (sy + 0.5) / SS) * inv
                for sx in range(SS):
                    x = (px + (sx + 0.5) / SS) * inv
                    r, g, b, a = sample(x, y)
                    # Premultiplica para promediar bien el borde.
                    ar += r * a
                    ag += g * a
                    ab += b * a
                    aa += a
            aa /= n
            if aa <= 0.0001:
                row += b"\x00\x00\x00\x00"
            else:
                row += bytes(
                    (
                        int(clamp(ar / n / aa, 0, 255)),
                        int(clamp(ag / n / aa, 0, 255)),
                        int(clamp(ab / n / aa, 0, 255)),
                        int(clamp(aa, 0, 1) * 255),
                    )
                )
        rows.append(row)

    raw = b"".join(b"\x00" + bytes(row) for row in rows)

    def chunk(kind: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + kind
            + data
            + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
        )

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def make_ico(cache, sizes) -> bytes:
    pngs = [(s, cache[s]) for s in sizes]
    header = struct.pack("<HHH", 0, 1, len(pngs))
    offset = 6 + 16 * len(pngs)
    entries = b""
    data = b""
    for s, png in pngs:
        width = 0 if s >= 256 else s
        entries += struct.pack("<BBBBHHII", width, width, 0, 0, 1, 32, len(png), offset)
        offset += len(png)
        data += png
    return header + entries + data


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    out = os.path.join(here, "..", "src-tauri", "icons")
    os.makedirs(out, exist_ok=True)
    needed = (16, 32, 48, 128, 256)
    cache = {s: make_png(s) for s in needed}
    for s in (32, 128):
        with open(os.path.join(out, f"{s}x{s}.png"), "wb") as f:
            f.write(cache[s])
    with open(os.path.join(out, "icon.png"), "wb") as f:
        f.write(cache[256])
    with open(os.path.join(out, "icon.ico"), "wb") as f:
        f.write(make_ico(cache, [16, 32, 48, 256]))
    print("Iconos generados en", os.path.normpath(out))


if __name__ == "__main__":
    main()
