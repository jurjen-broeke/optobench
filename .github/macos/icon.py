"""Raw RGBA squares (icon.rs) as the PNG files of an .iconset."""

import pathlib
import struct
import sys
import zlib


def chunk(kind, data):
    return (
        struct.pack(">I", len(data))
        + kind
        + data
        + struct.pack(">I", zlib.crc32(kind + data))
    )


raw, iconset = map(pathlib.Path, sys.argv[1:3])
iconset.mkdir()
for points in (16, 32, 128, 256, 512):
    for scale in (1, 2):
        size = points * scale
        pixels = (raw / f"{size}.rgba").read_bytes()
        row = size * 4
        lines = b"".join(b"\0" + pixels[k * row : (k + 1) * row] for k in range(size))
        png = (
            b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(lines, 9))
            + chunk(b"IEND", b"")
        )
        suffix = "@2x" if scale == 2 else ""
        (iconset / f"icon_{points}x{points}{suffix}.png").write_bytes(png)
