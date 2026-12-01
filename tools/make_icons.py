"""Gambar ikon aplikasi dan ikon dokumen .md (tanpa pustaka luar).

    python tools/make_icons.py
"""
import os
import struct
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
APP = os.path.join(HERE, '..', 'crates', 'app')
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def rrect(x, y, x0, y0, x1, y1, r):
    if not (x0 <= x < x1 and y0 <= y < y1):
        return False
    cx = min(max(x, x0 + r), x1 - r)
    cy = min(max(y, y0 + r), y1 - r)
    return (x - cx) ** 2 + (y - cy) ** 2 <= r * r


def poly(x, y, pts):
    hit = False
    j = len(pts) - 1
    for i in range(len(pts)):
        (xi, yi), (xj, yj) = pts[i], pts[j]
        if (yi > y) != (yj > y) and x < (xj - xi) * (y - yi) / (yj - yi) + xi:
            hit = not hit
        j = i
    return hit


def letter_m(x, y, l, t, r, b, w):
    """Huruf M dalam kotak l,t,r,b dengan tebal w."""
    m = (l + r) / 2
    return poly(x, y, [(l, b), (l, t), (l + w, t), (m, t + (b - t) * .5), (r - w, t), (r, t), (r, b), (r - w, b), (r - w, t + w * 1.55), (m, t + (b - t) * .5 + w * 1.45), (l + w, t + w * 1.55), (l + w, b)])


def arrow(x, y, cx, t, b, w, head):
    return (abs(x - cx) <= w / 2 and t <= y <= b - head * .8) or poly(x, y, [(cx - head, b - head), (cx + head, b - head), (cx, b)])


def app(x, y):
    if not rrect(x, y, 3, 3, 61, 61, 11):
        return None
    if letter_m(x, y, 11, 20, 38, 45, 5.6) or arrow(x, y, 48.5, 19.5, 46, 5.6, 9):
        return (255, 255, 255)
    t = y / 64
    return (round(28 - 20 * t), round(126 - 46 * t), round(240 - 52 * t))


def doc(x, y):
    fold = 14
    x0, y0, x1, y1 = 10, 2, 54, 62
    page = poly(x, y, [(x0, y0), (x1 - fold, y0), (x1, y0 + fold), (x1, y1), (x0, y1)])
    band = rrect(x, y, 4, 30, 48, 52, 3)
    if band:
        if letter_m(x, y, 9.5, 35, 27, 47.5, 3.8) or arrow(x, y, 37, 34.5, 48, 3.8, 6):
            return (255, 255, 255)
        return (16, 104, 214)
    if not page:
        return None
    if poly(x, y, [(x1 - fold, y0), (x1 - fold, y0 + fold), (x1, y0 + fold)]):
        return (196, 205, 216)
    inner = poly(x, y, [(x0 + 1.6, y0 + 1.6), (x1 - fold - .6, y0 + 1.6), (x1 - 1.6, y0 + fold + .8), (x1 - 1.6, y1 - 1.6), (x0 + 1.6, y1 - 1.6)])
    if not inner:
        return (128, 140, 155)
    for ly in (12, 18, 24):
        if ly <= y < ly + 2.4 and 16 <= x < (38 if ly == 12 else 48):
            return (203, 211, 221)
    return (255, 255, 255)


def png(f, n):
    s = 6 if n <= 64 else 3
    raw = bytearray()
    for y in range(n):
        raw.append(0)
        for x in range(n):
            a = r = g = b = 0
            for j in range(s):
                for i in range(s):
                    c = f((x + (i + .5) / s) * 64 / n, (y + (j + .5) / s) * 64 / n)
                    if c:
                        a += 1
                        r += c[0]
                        g += c[1]
                        b += c[2]
            k = max(a, 1)
            raw += bytes((round(r / k), round(g / k), round(b / k), round(255 * a / s / s)))

    def ch(t, d):
        return struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d))
    return b'\x89PNG\r\n\x1a\n' + ch(b'IHDR', struct.pack('>IIBBBBB', n, n, 8, 6, 0, 0, 0)) + ch(b'IDAT', zlib.compress(bytes(raw), 9)) + ch(b'IEND', b'')


def ico(f, name):
    imgs = [png(f, n) for n in SIZES]
    o = struct.pack('<HHH', 0, 1, len(SIZES))
    off = 6 + 16 * len(SIZES)
    for n, d in zip(SIZES, imgs):
        o += struct.pack('<BBBBHHII', n % 256, n % 256, 0, 0, 1, 32, len(d), off)
        off += len(d)
    with open(os.path.join(APP, name), 'wb') as h:
        h.write(o + b''.join(imgs))


if __name__ == '__main__':
    ico(app, 'icon.ico')
    ico(doc, 'doc.ico')
    for n in (64, 256, 1024):
        with open(os.path.join(APP, 'icon%d.png' % n), 'wb') as h:
            h.write(png(app, n))
