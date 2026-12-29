#!/usr/bin/env python3
"""Gera o ícone do aplicativo (quadrado vermelho arredondado + triângulo play)
como PNG RGBA. Usado pelo empacotamento do macOS (iconset -> .icns)."""

import struct
import sys
import zlib


def in_rounded_rect(x, y, size):
    m = size * 0.03
    half = size / 2.0 - m
    r = size * 0.225
    dx = abs(x - size / 2.0) - (half - r)
    dy = abs(y - size / 2.0) - (half - r)
    dx = max(dx, 0.0)
    dy = max(dy, 0.0)
    return dx * dx + dy * dy <= r * r and abs(x - size / 2.0) <= half and abs(y - size / 2.0) <= half


def in_triangle(x, y, size):
    cx = cy = size / 2.0
    ax, ay = cx - size * 0.14, cy - size * 0.22
    bx, by = cx - size * 0.14, cy + size * 0.22
    px, py = cx + size * 0.24, cy
    d1 = (x - bx) * (ay - by) - (ax - bx) * (y - by)
    d2 = (x - px) * (by - py) - (bx - px) * (y - py)
    d3 = (x - ax) * (py - ay) - (px - ax) * (y - ay)
    has_neg = d1 < 0 or d2 < 0 or d3 < 0
    has_pos = d1 > 0 or d2 > 0 or d3 > 0
    return not (has_neg and has_pos)


def render(size):
    samples = 3
    rows = []
    for py in range(size):
        row = bytearray([0])  # filter type 0
        for px in range(size):
            r = g = b = a = 0
            for sy in range(samples):
                for sx in range(samples):
                    x = px + (sx + 0.5) / samples
                    y = py + (sy + 0.5) / samples
                    if not in_rounded_rect(x, y, size):
                        continue
                    a += 1
                    if in_triangle(x, y, size):
                        r += 255
                        g += 255
                        b += 255
                    else:
                        r += 255
                        g += 0
                        b += 0
            total = samples * samples
            if a:
                # Média sobre as amostras cobertas, com alpha proporcional à cobertura.
                row += bytes((round(r / a), round(g / a), round(b / a), round(255 * a / total)))
            else:
                row += b"\x00\x00\x00\x00"
        rows.append(bytes(row))

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    raw = b"".join(rows)
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw, 9))
    png += chunk(b"IEND", b"")
    return png


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("uso: icon.py TAMANHO SAIDA.png")
    width = int(sys.argv[1])
    with open(sys.argv[2], "wb") as handle:
        handle.write(render(width))
