"""Desktop palette files: gen_desktop.py DIR SEED COUNT."""
import random
import sys
from pathlib import Path

out, r = Path(sys.argv[1]), random.Random(int(sys.argv[2]))
out.mkdir(parents=True, exist_ok=True)
KEYS = ["background", "foreground", "accent", "selection_background", "cursor"] + [f"color{i}" for i in range(17)]
ODD_KEYS = ["color+3", "color007", "color", "color-1", "color3x", "Color3", "color 3", "color99999999999999999999", "color+", "color++3", "color\u0663", "\u00a0accent\u3000"]
ODD_VALUES = ['"#fff"', "#gggggg", '"#0e091d', "'#0e091d'", "0e091d", "+12345", "#+12345", '" #123456 "', '"', "''", "#1234567", "é1234", "日本", "", "##12345", "\u3000#abcdef\u00a0", "0x1234", "-12345", '"\'#123456\'"', "#ABCDEF # note"]


def near(x):
    return sum(max(0, min(255, (x >> s & 255) + r.randrange(-60, 61))) << s for s in (0, 8, 16))


for n in range(int(sys.argv[3])):
    page = r.randrange(1 << 24)
    lines = ["# a palette", "", "[colors]"] if r.random() < 0.3 else []
    for k in KEYS:
        if r.random() < (0.02 if k.endswith("ground") else 0.12):
            continue
        # Half are close to the page, where what can be read is decided.
        color = page if k == "background" else near(page) if r.random() < 0.5 else r.randrange(1 << 24)
        value = f'"#{color:06x}"' if r.random() < 0.93 else r.choice(ODD_VALUES)
        lines.append(f"{k}{r.choice([' = ', '=', '  =\t'])}{value}")
    for _ in range(r.randrange(4)):
        lines.insert(r.randrange(len(lines) + 1), f"{r.choice(ODD_KEYS)} = {r.choice([*ODD_VALUES, '#c0ffee'])}")
    if r.random() < 0.3:
        r.shuffle(lines)
    data = r.choice(["\n", "\n", "\r\n"]).join(lines).encode()
    if r.random() < 0.03:
        data += b"\n\xff"
    (out / f"{n:04}.toml").write_bytes(data)
print(r"desktop files:", int(sys.argv[3]))
