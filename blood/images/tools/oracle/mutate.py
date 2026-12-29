"""Damages files: mutate.py OUT PACK KIND SEED COUNT [MAXLEN]. Each record of
OUT is one of PACK of that KIND (png, jpeg, gif, webp) cut short, or with bytes
changed, taken out, put in, repeated or swapped. Half of the PNGs get their
checksums mended, so that the damage reaches the decoder."""
import random
import struct
import sys
import zlib
out, src, kind, seed, count = sys.argv[1:6]
most = int(sys.argv[6]) if len(sys.argv) > 6 else 40000
rnd = random.Random(int(seed))
MAGIC = {'png': b'\x89PNG', 'jpeg': b'\xff\xd8', 'gif': b'GIF8', 'webp': b'RIFF'}[kind]
b = open(src, 'rb').read()
files, i = [], 0
while i < len(b):
    n, = struct.unpack_from('<I', b, i)
    f = b[i + 4:i + 4 + n]
    if f.startswith(MAGIC) and n <= most:
        files.append(f)
    i += 4 + n
WORDS = [0, 1, 2, 3, 4, 7, 8, 9, 15, 16, 17, 31, 32, 63, 64, 127, 128, 254, 255]


def mend(f):
    """PNG chunk checksums made right for as long as the chunks make sense."""
    f, i = bytearray(f), 8
    while i + 12 <= len(f):
        n, = struct.unpack_from('>I', f, i)
        if i + 12 + n > len(f):
            break
        struct.pack_into('>I', f, i + 8 + n, zlib.crc32(f[i + 4:i + 8 + n]))
        i += 12 + n
    return bytes(f)


def restream(f):
    """The pixel stream of a PNG changed under a sound zlib wrapper."""
    head, i, idat, tail = f[:8], 8, b'', b''
    while i + 12 <= len(f):
        n, = struct.unpack_from('>I', f, i)
        if f[i + 4:i + 8] == b'IDAT':
            idat += f[i + 8:i + 8 + n]
        elif idat:
            tail += f[i:i + 12 + n]
        else:
            head += f[i:i + 12 + n]
        i += 12 + n
    try:
        raw = damage(zlib.decompress(idat))
    except zlib.error:
        return f
    z = zlib.compress(raw, rnd.choice([0, 1, 6, 9]))
    cuts = sorted(rnd.randrange(len(z) + 1) for _ in range(rnd.randrange(4)))
    for a, c in zip([0, *cuts], [*cuts, len(z)]):
        head += struct.pack('>I', c - a) + b'IDAT' + z[a:c] + struct.pack('>I', zlib.crc32(b'IDAT' + z[a:c]))
    return head + tail


def damage(f):
    f = bytearray(f)
    for _ in range(rnd.choice([1, 1, 1, 2, 3, 8])):
        if not f:
            break
        # Headers are where most decisions are made.
        at = rnd.randrange(len(f)) if rnd.random() < .5 else rnd.randrange(min(len(f), 200))
        n = rnd.choice([1, 1, 2, 4, 16, 200])
        how = rnd.randrange(8)
        if how == 0:
            f[at] ^= 1 << rnd.randrange(8)
        elif how == 1:
            f[at] = rnd.choice(WORDS)
        elif how == 2:
            f[at:at + n] = rnd.randbytes(min(n, len(f) - at))
        elif how == 3:
            del f[at:at + n]
        elif how == 4:
            f[at:at] = rnd.randbytes(n)
        elif how == 5:
            f[at:at] = f[at:at + n]
        elif how == 6:
            other = rnd.randrange(len(f))
            f[at:at + n] = f[other:other + n]
        else:
            f[at] = rnd.randrange(256)
    return bytes(f)


with open(out, 'wb') as o:
    for _ in range(int(count)):
        f = rnd.choice(files)
        r = rnd.random()
        if r < .2:
            f = f[:rnd.randrange(len(f) + 1)]
        elif kind == 'png' and r < .45:
            f = restream(f)
        else:
            f = damage(f)
            if kind == 'png' and rnd.random() < .6:
                f = mend(f)
        o.write(struct.pack('<I', len(f)) + f)
print(len(files), 'files damaged')
