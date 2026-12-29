"""Writes the committed golden tests from the Rust's answers: golden.py WORK,
after run.sh WORK. Rewrites images/src/golden_tests.blood. The files in it are
all made by gen_files.py and mutate.py."""
import base64
import random
import struct
import subprocess
import sys
from pathlib import Path

WORK = Path(sys.argv[1]).resolve()
OUT = Path(__file__).resolve().parents[2] / 'src/golden_tests.blood'
r = random.Random(3)


def records(name):
    b, i, out = (WORK / 'cases' / name).read_bytes(), 0, []
    while i < len(b):
        n, = struct.unpack_from('<I', b, i)
        out.append(b[i + 4:i + 4 + n])
        i += 4 + n
    return out


def answers(name):
    return (WORK / 'out' / f'{name}.rust').read_text().split('\n')[:-1]


def raw(name, lines):
    text = '\n'.join(lines)
    assert '"##' not in text
    return f'priv const {name}: str = r##"{text}"##\n'


files, whole = [], []
for kind, most in [('png', 420), ('jpeg', 900), ('gif', 420), ('webp', 420)]:
    for name, least, count in [('made', 0, 40), ('damaged', 0, 60)]:
        both = [c for c in zip(records(f'{name}_{kind}'), answers(f'{name}_{kind}')) if len(c[0]) < most and c[1][:3] in ('ok ', 'err')]
        if name == 'damaged':
            # Each refusal once before any twice.
            seen = {}
            for c in both:
                seen.setdefault(c[1] if c[1].startswith('err') else 'ok', []).append(c)
            both = [c for k in sorted(seen) for c in seen[k][:1 if k != 'ok' else 25]]
        files += r.sample(both, min(count, len(both)))
    # The tallest of each coding, to be left half way.
    ok = [c for c in zip(records(f'made_{kind}'), answers(f'made_{kind}')) if c[1].startswith('ok ') and len(c[0]) < 4000]
    for coding in {'jpeg': [b'\xff\xc0', b'\xff\xc2'], 'webp': [b'VP8 ', b'VP8L']}.get(kind, [b'']):
        whole.append(max((c for c in ok if coding in c[0]), key=lambda c: int(c[1].split()[3]))[0])

script = []
for what, count in [('sizes', 25), ('shrink', 15), ('half', 30), ('kitty', 25), ('sixel', 25), ('iterm', 25)]:
    lines = (WORK / 'cases' / what).read_text().split('\n')[:-1]
    starts = [i for i, l in enumerate(lines) if l.startswith('I ')] + [len(lines)]
    runs = [lines[a:b] for a, b in zip(starts, starts[1:])]
    small = [x for x in runs if int(x[0].split()[3]) * int(x[0].split()[4]) < 6000]
    script += [l for x in r.sample(small, count) for l in x]
(WORK / 'golden.in').write_text('\n'.join(script) + '\n')
said = subprocess.run([WORK / 'target/release/imgdump', 'ops', WORK / 'golden.in'], check=True, capture_output=True, text=True).stdout.split('\n')[:-1]
envs = list(zip((WORK / 'cases/env').read_text().split('\n'), answers('env')))[:150]

OUT.write_text(
    "// Written by blood/images/tools/oracle/golden.py from the Rust's answers. Do not edit.\n"
    '// Files and scripts for the runners of oracle_tests.blood, and what the Rust made\n// of them.\nnamespace images\n\n'
    + raw('FILES', [base64.b64encode(f).decode() for f, _ in files]) + '\n' + raw('DECODED', [a for _, a in files]) + '\n'
    + raw('WHOLE', [base64.b64encode(f).decode() for f in whole]) + '\n'
    + raw('SCRIPT', script) + '\n' + raw('DRAWN', said) + '\n'
    + raw('ENVIRONMENTS', [e.replace('\x1f', ' ; ') for e, _ in envs]) + '\n' + raw('CHOSEN', [a for _, a in envs])
    + '''
priv fn unpacked(lines: str) -> Vec<Vec<u8>> {
    let out: Vec<Vec<u8>> = []
    for l in lines.split("\\n") { out.push(std.enc.base64_decode_vec(l, .Standard) ?? []) }
    out
}

/// A sound file of each format, and of both ways to code JPEG and WebP.
fn golden_files() -> Vec<Vec<u8>> { unpacked(WHOLE) }

test "golden: files, sound and damaged" {
    let want = DECODED.split("\\n")
    let files = unpacked(FILES)
    assert files.len() == %d && want.len() == %d
    for i in 0..files.len() { assert oracle_decode(files[i]) == "${want[i]}\\n" }
}

test "golden: sizes, and the cells of every protocol" {
    let o = std.bytes.Bytes.new()
    oracle_ops(SCRIPT, [], mut o)
    let got = (o.to_str() ?? "").split("\\n")
    let want = DRAWN.split("\\n")
    assert want.len() == %d && got.len() == want.len() + 1
    for i in 0..want.len() { assert got[i] == want[i] }
}

test "golden: the protocol an environment chooses" {
    let env = ENVIRONMENTS.split("\\n")
    let want = CHOSEN.split("\\n")
    assert env.len() == %d && want.len() == %d
    for i in 0..env.len() { assert oracle_choice(std.text.replace(env[i], " ; ", "\\u{1F}")) == "${want[i]}\\n" }
}
''' % (len(files), len(files), len(said), len(envs), len(envs)))
print(len(files), 'files', len(said), 'answers', OUT.stat().st_size, 'bytes')
