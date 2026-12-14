"""Downscale an RGBA PNG by an integer factor (pure stdlib, no Pillow).

Used to inspect 1080x2400 Android screenshots that are too large for the
inline image viewer. Usage: python scripts/png_down.py <src> <dst> [factor]
"""
import struct
import sys
import zlib


def read_png(path):
    data = open(path, "rb").read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    pos, idat = 8, bytearray()
    while pos < len(data):
        length = struct.unpack(">I", data[pos:pos + 4])[0]
        kind = data[pos + 4:pos + 8]
        body = data[pos + 8:pos + 8 + length]
        if kind == b"IHDR":
            width, height, depth, color, _, _, _ = struct.unpack(">IIBBBBB", body)
            assert depth == 8 and color == 6, (depth, color)
        elif kind == b"IDAT":
            idat += body
        pos += 12 + length
    raw = zlib.decompress(bytes(idat))
    channels, stride = 4, width * 4
    rows, prev, off = [], bytearray(stride), 0
    for _ in range(height):
        filt = raw[off]
        off += 1
        cur = bytearray(raw[off:off + stride])
        off += stride
        for x in range(stride):
            a = cur[x - channels] if x >= channels else 0
            b = prev[x]
            c = prev[x - channels] if x >= channels else 0
            if filt == 1:
                cur[x] = (cur[x] + a) & 255
            elif filt == 2:
                cur[x] = (cur[x] + b) & 255
            elif filt == 3:
                cur[x] = (cur[x] + (a + b) // 2) & 255
            elif filt == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                cur[x] = (cur[x] + pr) & 255
        rows.append(cur)
        prev = cur
    return width, height, rows


def chunk(kind, body):
    return (struct.pack(">I", len(body)) + kind + body
            + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF))


def main():
    src, dst = sys.argv[1], sys.argv[2]
    factor = int(sys.argv[3]) if len(sys.argv) > 3 else 2
    width, height, rows = read_png(src)
    nw, nh = width // factor, height // factor
    out = []
    for y in range(nh):
        row = bytearray()
        for x in range(nw):
            for k in range(4):
                total = 0
                for dy in range(factor):
                    for dx in range(factor):
                        total += rows[y * factor + dy][(x * factor + dx) * 4 + k]
                row.append(total // (factor * factor))
        out.append(b"\x00" + bytes(row))
    png = (b"\x89PNG\r\n\x1a\n"
           + chunk(b"IHDR", struct.pack(">IIBBBBB", nw, nh, 8, 6, 0, 0, 0))
           + chunk(b"IDAT", zlib.compress(b"".join(out), 6))
           + chunk(b"IEND", b""))
    open(dst, "wb").write(png)
    print(f"{width}x{height} -> {nw}x{nh}, {len(png)} bytes")


if __name__ == "__main__":
    main()
