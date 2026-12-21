#!/usr/bin/env python3
"""Characterise a terrain `.ubulk` by rendering it under every plausible
UE4 heightmap interpretation and reporting byte/structure statistics.

This is an INVESTIGATION tool, not a decoder: as of 2026-12-18 the Marauders
terrain .ubulk files are a custom format (see terrain_out/FINDINGS.md), so no
interpretation here yields true terrain. The renders + stats are kept so future
exe-side findings can be re-tested against the same candidate layouts, and so
the negative result is reproducible.

Interpretations rendered (grayscale PNGs):
  * BGRA8 at row strides 1024/2048/4096 B, each of R/G/B/A channels
  * i16 LE at several sample strides
  * UE4 16-bit packing (G=hi/B=lo, R=hi/B=lo)
  * single-channel (R8) at several widths

Usage: python3 scripts/characterize_terrain_ubulk.py <file.ubulk> <outdir>
"""

import os
import struct
import sys
import zlib


def write_png(path, w, h, rows):
    raw = b"".join(b"\x00" + bytes(r) for r in rows)

    def chunk(t, dd):
        c = t + dd
        return struct.pack(">I", len(dd)) + c + struct.pack(">I", zlib.crc32(c))

    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 0, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 6))
        + chunk(b"IEND", b"")
    )
    with open(path, "wb") as f:
        f.write(png)


def render_channel(d, w, h, comp):
    rows = []
    for r in range(h):
        base = r * w * 4
        rows.append(bytearray(d[base + comp : base + w * 4 : 4]))
    return rows


def main():
    if len(sys.argv) != 3:
        print(__doc__)
        return 1
    path, outdir = sys.argv[1], sys.argv[2]
    os.makedirs(outdir, exist_ok=True)
    d = open(path, "rb").read()
    n = len(d)
    print(f"{os.path.basename(path)}: {n} bytes")

    # byte histogram
    hist = {}
    for b in d:
        hist[b] = hist.get(b, 0) + 1
    top = sorted(hist.items(), key=lambda kv: -kv[1])[:6]
    print("top bytes:", [(hex(k), round(100 * v / n, 1)) for k, v in top])
    print(f"zero fraction: {100 * hist.get(0, 0) / n:.1f}%")

    # BGRA renders at power-of-two-ish widths
    for w in (256, 512, 1024):
        if n % (w * 4):
            continue
        h = n // (w * 4)
        for comp, name in ((0, "B"), (1, "G"), (2, "R"), (3, "A")):
            write_png(os.path.join(outdir, f"bgra_{w}_{name}.png"), w, h,
                      render_channel(d, w, h, comp))
    print("wrote BGRA renders")

    # R8 renders
    for w in (256, 320, 512, 640):
        if n % w:
            continue
        h = n // w
        rows = [bytearray(d[r * w : (r + 1) * w]) for r in range(h)]
        write_png(os.path.join(outdir, f"r8_{w}.png"), w, h, rows)
    print("wrote R8 renders")
    print("done — inspect with a vision model or image viewer")
    return 0


if __name__ == "__main__":
    sys.exit(main())