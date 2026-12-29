"""Scripts for `ops`: gen_ops.py OUT WHAT SEED COUNT, WHAT being sizes,
shrink, half, kitty, sixel, iterm or noisy. Each picture is painted into several
places in turn, as scrolling and resizing do."""
import random
import sys
out, what, seed, count = sys.argv[1:5]
r = random.Random(f'{what}{seed}')
COLORS = ['L8', 'La8', 'Rgb8', 'Rgba8', 'L16', 'La16', 'Rgb16', 'Rgba16']
FONTS = [(8, 16), (10, 20), (7, 14), (9, 18), (1, 1), (13, 27), (20, 41), (16, 16), (6, 13), (8, 17)]
lines = []


def picture(most, forms=4):
    w = r.choice([1, 2, 3, r.randint(1, 20), r.randint(1, most), r.randint(1, most), r.randint(1, most)])
    h = r.choice([1, 2, 3, r.randint(1, 20), r.randint(1, most), r.randint(1, most), r.randint(1, most)])
    lines.append(f'I {r.choice(COLORS)} {r.randrange(forms)} {w} {h} {r.randrange(1 << 31)}')
    return w, h


for n in range(int(count)):
    if what == 'sizes':
        w, h = picture(200)
        lines.append('8')
        for _ in range(4):
            lines.append(f"R {r.choice([1, w, r.randint(1, 260)])} {r.choice([1, h, r.randint(1, 260)])} {r.choice('nt')}")
    elif what == 'shrink':
        w, h = picture(r.choice([60, 300, 700]))
        for _ in range(5):
            lines.append(f'T {r.choice([1, 2, w - 1 if w > 1 else 1, w, r.randint(1, w), r.randint(1, w), r.randint(1, w), w * 9 // 10 or 1])}')
    elif what == 'noisy':
        # Files that compress to nothing smaller, of more than one stored block.
        w, h = r.randint(150, 420), r.randint(80, 300)
        lines.append(f'I {r.choice(COLORS)} {r.choice([0, 0, 3])} {w} {h} {r.randrange(1 << 31)}')
        lines.append(f"P {r.choice(['iterm', 'kitty', 'iterm'])} {r.randrange(2)} 9 {r.choice([1, 2, 4])} {r.choice([2, 4])}")
        lines.append(f'D 230 160 0 0 {r.choice([230, r.randint(1, 230)])} {r.choice([160, r.randint(1, 160)])}')
    else:
        w, h = picture({'half': 260, 'kitty': 160, 'sixel': 120, 'iterm': 120}[what])
        fw, fh = r.choice(FONTS)
        # A tiny cell would make a picture of thousands of them.
        lines.append(f'P {what} {r.randrange(2)} {r.choice([r.randrange(1 << 32), r.randrange(1 << 24), 1])} {fw} {fh}')
        cols, rows = r.randint(1, 70), r.randint(1, 40)
        x, y = r.randrange(cols), r.randrange(rows)
        aw, ah = r.randint(0, cols - x), r.randint(0, rows - y)
        for _ in range(r.randint(1, 5)):
            lines.append(f'D {cols} {rows} {x} {y} {aw} {ah}')
            k = r.randrange(5)
            if k == 0:
                ah = max(ah - 1, 0)
            elif k == 1:
                ah = min(ah + 1, rows - y)
            elif k == 2:
                aw = r.randint(0, cols - x)
            elif k == 3:
                y = r.randrange(rows)
                ah = min(ah, rows - y)
open(out, 'w').write('\n'.join(lines) + '\n')
