#!/usr/bin/env python3
"""Draws the Spurline app icon (1024 px PNG, stdlib only): a #141414 sign square with a light
straight line and one green #1F8A4C spur branching off it. Usage: make_icon.py [out.png]"""
import math, os, struct, sys, zlib

N = 1024
SIGN, MAIN, SPUR = (0x14, 0x14, 0x14), (0xF3, 0xF2, 0xEE), (0x1F, 0x8A, 0x4C)
BOX, RADIUS = (100, 100, 924, 924), 185  # macOS icon grid: 824 px square, continuous-ish corner
W = 36  # half the line width
MAIN_LINE = [((400, 250), (400, 774))]
SPUR_LINE = [((400, 664), (624, 440)), ((624, 440), (624, 250))]


def seg_dist(px, py, a, b):
    (ax, ay), (bx, by) = a, b
    dx, dy = bx - ax, by - ay
    t = max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)))
    return math.hypot(px - ax - t * dx, py - ay - t * dy)


def box_dist(px, py):
    x0, y0, x1, y1 = BOX
    cx, cy, hx, hy = (x0 + x1) / 2, (y0 + y1) / 2, (x1 - x0) / 2 - RADIUS, (y1 - y0) / 2 - RADIUS
    qx, qy = abs(px - cx) - hx, abs(py - cy) - hy
    return math.hypot(max(qx, 0), max(qy, 0)) + min(max(qx, qy), 0) - RADIUS


def cover(d):  # signed distance -> pixel coverage (1 px antialiasing)
    return max(0.0, min(1.0, 0.5 - d))


def render():
    rows = []
    for y in range(N):
        row = bytearray(b"\0")
        for x in range(N):
            px, py = x + 0.5, y + 0.5
            a = cover(box_dist(px, py))
            if a == 0:
                row += b"\0\0\0\0"
                continue
            c = list(SIGN)
            for lines, col in ((SPUR_LINE, SPUR), (MAIN_LINE, MAIN)):  # main line on top: the spur leaves from it
                k = cover(min(seg_dist(px, py, p, q) for p, q in lines) - W)
                c = [ci + (li - ci) * k for ci, li in zip(c, col)]
            row += bytes(round(v) for v in c) + bytes([round(a * 255)])
        rows.append(bytes(row))
    return b"".join(rows)


def png(raw):
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


if __name__ == "__main__":
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "icon.png")
    raw = render()
    assert len(raw) == N * (1 + N * 4)
    centre = (N // 2) * (1 + N * 4) + 1 + (N // 2) * 4
    assert raw[centre + 3] == 255, "centre of the sign is opaque"
    assert raw[3:4] == b"\0", "corner is transparent"
    with open(out, "wb") as f:
        f.write(png(raw))
    print(out)
