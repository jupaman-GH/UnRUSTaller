"""Genera los iconos de la app sin dependencias externas (PNG + ICO)."""
import os
import struct
import zlib


def make_png(size: int) -> bytes:
    rows = []
    r = size * 0.22  # radio de las esquinas
    for y in range(size):
        row = bytearray()
        for x in range(size):
            fx, fy = x + 0.5, y + 0.5
            # distancia con signo a un cuadrado redondeado
            dx = max(abs(fx - size / 2) - (size / 2 - r), 0)
            dy = max(abs(fy - size / 2) - (size / 2 - r), 0)
            dist = (dx * dx + dy * dy) ** 0.5 - r
            alpha = 0.0
            if dist <= -0.7:
                alpha = 1.0
            elif dist < 0.7:
                alpha = 0.5 - dist / 1.4

            # degradado diagonal
            t = (fx + fy) / (2 * size)
            cr = int(56 + (129 - 56) * t)
            cg = int(189 + (140 - 189) * t)
            cb = int(248 + (248 - 248) * t)

            # letra "U" blanca
            u = size
            left = 0.30 * u <= fx <= 0.41 * u
            right = 0.59 * u <= fx <= 0.70 * u
            vertical = 0.24 * u <= fy <= 0.68 * u
            bottom = 0.60 * u <= fy <= 0.72 * u and 0.30 * u <= fx <= 0.70 * u
            if (left or right) and vertical or bottom:
                cr, cg, cb = 255, 255, 255
                alpha = 1.0

            row += bytes((cr, cg, cb, int(max(0.0, min(1.0, alpha)) * 255)))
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


def make_ico(sizes) -> bytes:
    pngs = [(s, make_png(s)) for s in sizes]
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
    for s in (32, 128, 256):
        with open(os.path.join(out, f"{s}x{s}.png" if s != 256 else "icon.png"), "wb") as f:
            f.write(make_png(s))
    with open(os.path.join(out, "icon.ico"), "wb") as f:
        f.write(make_ico([16, 32, 48, 256]))
    print("Iconos generados en", os.path.normpath(out))


if __name__ == "__main__":
    main()
