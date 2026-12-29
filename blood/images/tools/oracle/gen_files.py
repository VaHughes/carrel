"""Makes picture files of every kind the reader takes: gen_files.py OUT SEED
COUNT KINDS. Writes a pack; KINDS is a list like png,jpeg,gif,webp. PNG and GIF
files are put together here, so that every color type, depth, filter, palette,
interlacing and frame place comes up. JPEG files come from cjpeg and Pillow,
WebP files from cwebp and Pillow, with their settings drawn at random."""
import io
import os
import random
import struct
import subprocess
import sys
import tempfile
import zlib
from PIL import Image, ImageDraw
out, seed, count, kinds = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4].split(',')
rnd = random.Random(seed)
SIZES = [1, 2, 3, 5, 7, 8, 9, 15, 16, 17, 23, 31, 32, 33, 40, 47, 64, 65, 100, 129]


def size():
    return rnd.choice(SIZES), rnd.choice(SIZES)


def picture(w, h, mode='RGBA'):
    """Something with flat parts, slopes, edges and noise."""
    kind = rnd.randrange(5)
    if kind == 0:
        im = Image.frombytes('RGBA', (w, h), rnd.randbytes(w * h * 4))
    else:
        im = Image.new('RGBA', (w, h), tuple(rnd.randrange(256) for _ in range(4)))
        if kind > 1:
            a, b = rnd.random() * 9, rnd.random() * 9
            im.putdata([(int(x * a) & 255, int(y * b) & 255, int(x * b + y * a) & 255, 255 - (x * 3 & 255)) for y in range(h) for x in range(w)])
        d = ImageDraw.Draw(im)
        for _ in range(rnd.randrange(6)):
            x, y = rnd.randrange(w), rnd.randrange(h)
            d.ellipse((x, y, x + rnd.randrange(1, w + 1), y + rnd.randrange(1, h + 1)), fill=tuple(rnd.randrange(256) for _ in range(4)))
    if mode != 'RGBA' or rnd.random() < .3:
        im.putalpha(255)
    return im.convert(mode)


def png():
    w, h = size()
    color, depth = rnd.choice([(0, 1), (0, 2), (0, 4), (0, 8), (0, 16), (2, 8), (2, 16), (3, 1), (3, 2), (3, 4), (3, 8), (4, 8), (4, 16), (6, 8), (6, 16)])
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[color]
    bits = channels * depth
    laced = rnd.random() < .5
    passes = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)] if laced else [(0, 0, 1, 1)]
    noise, raw = rnd.random() < .5, bytearray()
    for x0, y0, dx, dy in passes:
        pw, ph = (w - x0 + dx - 1) // dx, (h - y0 + dy - 1) // dy
        if pw <= 0 or ph <= 0:
            continue
        n, step, before = (pw * bits + 7) // 8, max(1, bits // 8), None
        for y in range(ph):
            row = rnd.randbytes(n) if noise else bytes((i * 5 + y * 3) & 255 for i in range(n))
            before = before or bytes(n)
            f = rnd.randrange(5)
            raw.append(f)
            for i, v in enumerate(row):
                a = row[i - step] if i >= step else 0
                b, c = before[i], before[i - step] if i >= step else 0
                p = a + b - c
                near = min((abs(p - a), 0, a), (abs(p - b), 1, b), (abs(p - c), 2, c))[2]
                raw.append((v - [0, a, b, (a + b) // 2, near][f]) & 255)
            before = row

    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    o = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, depth, color, 0, 0, laced))
    if rnd.random() < .3:
        o += chunk(b'gAMA', struct.pack('>I', 45455)) + chunk(b'tEXt', b'Title\0x')
    if color == 3:
        colors = rnd.choice([1 << depth, rnd.randrange(1, (1 << depth) + 1)])
        o += chunk(b'PLTE', rnd.randbytes(colors * 3))
        if rnd.random() < .6:
            o += chunk(b'tRNS', rnd.randbytes(rnd.randrange(1, colors + 1)))
    elif color in (0, 2) and rnd.random() < .5:
        # A color that is there, if it can be.
        at = 1
        px = bytes(raw[at:at + channels * 2]) + bytes(8)
        v = [px[2 * i] << 8 | px[2 * i + 1] if depth == 16 else px[i] >> (8 - depth) for i in range(channels)]
        o += chunk(b'tRNS', b''.join(struct.pack('>H', x) for x in v))
    z = zlib.compress(bytes(raw), rnd.choice([0, 1, 6, 9]))
    cut = rnd.randrange(len(z) + 1)
    return o + chunk(b'IDAT', z[:cut]) + chunk(b'IDAT', z[cut:]) + chunk(b'IEND', b'')


def lzw(data, low):
    bits, held, n, o = low + 1, 0, 0, bytearray()

    def put(c):
        nonlocal held, n
        held |= c << n
        n += bits
        while n >= 8:
            o.append(held & 255)
            held >>= 8
            n -= 8
    clear, table = 1 << low, {bytes([i]): i for i in range(1 << low)}
    new, had = clear + 2, b''
    put(clear)
    for v in data:
        s = had + bytes([v])
        if s in table:
            had = s
            continue
        put(table[had])
        if new < 4096:
            table[s] = new
            if new == 1 << bits and bits < 12:
                bits += 1
            new += 1
        elif rnd.random() < .5:
            put(clear)
            table, new, bits = {bytes([i]): i for i in range(1 << low)}, clear + 2, low + 1
        had = bytes([v])
    if had:
        put(table[had])
    put(clear + 1)
    if n:
        o.append(held & 255)
    return bytes(o)


def gif():
    w, h = size()
    deep = rnd.randrange(1, 9)
    o = rnd.choice([b'GIF87a', b'GIF89a']) + struct.pack('<HH', w, h)
    shared = rnd.random() < .7
    o += bytes([0x80 | deep - 1 if shared else 0, rnd.randrange(256), 0]) + (rnd.randbytes(3 << deep) if shared else b'')
    for _ in range(rnd.choice([1, 1, 2])):
        if rnd.random() < .3:
            o += b'!\xff\x0bNETSCAPE2.0\x03\x01\0\0\0!\xfe\x05hello\0'
        if rnd.random() < .6:
            o += bytes([0x21, 0xf9, 4, rnd.randrange(8) << 2 | rnd.randrange(2), 5, 0, rnd.randrange(1 << deep), 0])
        x, y, fw, fh = rnd.choice([(0, 0, w, h), (0, 0, w, max(1, h // 2)), (rnd.randrange(w), rnd.randrange(h), *size())])
        own, laced = not shared or rnd.random() < .3, rnd.random() < .5
        o += b',' + struct.pack('<HHHHB', x, y, fw, fh, (0x80 | deep - 1 if own else 0) | (0x40 if laced else 0))
        o += rnd.randbytes(3 << deep) if own else b''
        noise = rnd.random() < .5
        data = bytes(rnd.randrange(1 << deep) if noise else (i // 7) % (1 << deep) for i in range(fw * fh))
        z = lzw(data, max(2, deep))
        o += bytes([max(2, deep)])
        while z:
            n = rnd.choice([255, 255, rnd.randrange(1, 256)])
            o, z = o + bytes([len(z[:n])]) + z[:n], z[n:]
        o += b'\0'
    return o + b';'


def run(args, data):
    return subprocess.run(args, input=data, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=60).stdout


def jpeg():
    w, h = size()
    r = rnd.random()
    if r < .2:
        o = io.BytesIO()
        im = picture(w, h, rnd.choice(['L', 'RGB', 'CMYK', 'YCbCr']))
        exif = Image.Exif()
        exif[0x112] = rnd.randrange(1, 9)
        im.save(o, 'JPEG', quality=rnd.randrange(1, 101), progressive=rnd.random() < .5, exif=exif, **({} if im.mode in 'LCMYK' else {'subsampling': rnd.randrange(3)}))
        return o.getvalue()
    gray = rnd.random() < .15
    data = b'P%d %d %d 255\n' % (5 if gray else 6, w, h) + picture(w, h, 'L' if gray else 'RGB').tobytes()
    args = ['cjpeg', '-quality', str(rnd.choice([1, 10, 50, 75, 90, 100]))]
    if rnd.random() < .5:
        args.append('-progressive')
    if rnd.random() < .4:
        args += ['-restart', rnd.choice(['1', '2', '1B', '3B', '7B'])]
    if not gray:
        args += ['-rgb'] if rnd.random() < .1 else []
        args += ['-sample', ','.join(rnd.choice(['1x1', '2x1', '1x2', '2x2', '4x1', '1x4', '4x2']) if i == 0 or rnd.random() < .15 else '1x1' for i in range(3))]
        if '-progressive' not in args and rnd.random() < .3:
            with tempfile.NamedTemporaryFile('w', suffix='.txt', delete=False) as f:
                f.write(rnd.choice(['0; 1; 2;', '0; 1 2;', '1; 0; 2;', '0 1; 2;']))
            args += ['-scans', f.name]
    made = run(args, data)
    if '-scans' in args:
        os.unlink(args[-1])
    return made


def webp():
    w, h = size()
    o = io.BytesIO()
    if rnd.random() < .15:
        frames = [picture(w, h) for _ in range(rnd.randrange(2, 4))]
        frames[0].save(o, 'WEBP', save_all=True, append_images=frames[1:], lossless=rnd.random() < .5, background=tuple(rnd.randrange(256) for _ in range(4)))
        return o.getvalue()
    picture(w, h, rnd.choice(['RGB', 'RGBA', 'RGBA', 'L'])).save(o, 'PNG')
    args = ['cwebp', '-quiet']
    if rnd.random() < .5:
        args += ['-lossless', '-z', str(rnd.randrange(10))]
        args += ['-near_lossless', str(rnd.randrange(101))] if rnd.random() < .3 else []
    else:
        args += ['-q', str(rnd.randrange(101)), '-m', str(rnd.randrange(7)), '-segments', str(rnd.randrange(1, 5)), '-f', str(rnd.randrange(101)),
                 '-sharpness', str(rnd.randrange(8)), rnd.choice(['-strong', '-nostrong']), '-partition_limit', str(rnd.randrange(101)),
                 '-alpha_filter', rnd.choice(['none', 'fast', 'best']), '-alpha_method', str(rnd.randrange(2)), '-alpha_q', str(rnd.choice([0, 50, 100]))]
    args += ['-exact'] if rnd.random() < .5 else []
    return run(args + ['-o', '-', '--', '-'], o.getvalue())


made = {k: 0 for k in kinds}
with open(out, 'wb') as f:
    while sum(made.values()) < count:
        k = rnd.choice(kinds)
        b = {'png': png, 'jpeg': jpeg, 'gif': gif, 'webp': webp}[k]()
        if b:
            f.write(struct.pack('<I', len(b)) + b)
            made[k] += 1
print(made)
