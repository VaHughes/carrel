"""Runs the Rust carrel and the Blood one side by side and compares what they
print, on both outputs, and their exit codes: compare_cli.py WORK [GROUP...].

Groups: documents, options, odd, terminal. Everything runs in WORK/cli, with HOME
and the XDG folders inside it. Paths where the Rust opens the full screen are
not compared; `terminal` counts how many there are.
"""
import contextlib
import fcntl
import os
import pty
import random
import select
import shutil
import struct
import subprocess
import sys
import termios
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

WORK = Path(sys.argv[1]).resolve()
GROUPS = sys.argv[2:] or ["documents", "options", "odd", "terminal"]
PROGRAMS = [WORK / "target/release/carrel", WORK / "blood-carrel"]
ROOT = WORK / "cli"
FOLDER = ROOT / "folder"
FULL_SCREEN = b"\x1b[?1049h"
ENV = {
    "PATH": os.environ["PATH"],
    "TERM": "xterm",
    "HOME": str(ROOT / "home"),
    **{f"XDG_{n}_HOME": str(ROOT / "home" / n.lower()) for n in ("CONFIG", "STATE", "CACHE")},
}


def archive(name):
    path = WORK / f"{name}.arc"
    data, i, out = path.read_bytes() if path.exists() else b"", 0, []
    while i < len(data):
        n = struct.unpack_from("<I", data, i)[0]
        out.append(data[i + 8 : i + 8 + n])
        i += 8 + n
    return out


def run(program, args, stdin, env, cwd):
    p = subprocess.run([program, *args], input=stdin, capture_output=True, env={**ENV, **env}, cwd=cwd, timeout=120)
    return p.returncode, p.stdout, p.stderr


def compare(group, cases, how=run):
    """Each case is (args, stdin, env, cwd)."""
    same, differ, shown = 0, 0, 0

    def both(case):
        return case, [how(p, *case) for p in PROGRAMS]

    with ThreadPoolExecutor(6) as pool:
        for case, (rust, blood) in pool.map(both, cases):
            if rust == blood:
                same += 1
                continue
            differ += 1
            shown += 1
            if shown <= 6:
                print("  DIFFERS", case[0], "env", case[2], "in", case[3], "stdin", None if case[1] is None else case[1][:60])
                for name, x, y in zip(("exit", "stdout", "stderr"), rust, blood):
                    if x != y and isinstance(x, bytes):
                        at = next((i for i, (a, b) in enumerate(zip(x, y)) if a != b), min(len(x), len(y)))
                        print(f"    {name} at {at}: rust {x[max(0, at - 30):at + 60]!r}\n    {' ' * len(name)}       blood {y[max(0, at - 30):at + 60]!r}")
                    elif x != y:
                        print(f"    {name}: rust {x} blood {y}")
    print(f"{group}: {same} match, {differ} differ")
    return differ


def documents():
    rng = random.Random(1)
    texts = archive("suite") + archive("docs") + archive("made_up") + rng.sample(archive("gitmut"), min(1500, len(archive("gitmut"))))
    folder = ROOT / "documents"
    folder.mkdir()
    cases = []
    for i, text in enumerate(texts):
        name = f"{i}.{rng.choice(['md', 'md', 'md', 'diff', 'patch', 'txt'])}"
        (folder / name).write_bytes(text)
        words = text.split() or [b"x"]
        word = rng.choice(words).replace(b"\0", b"") or b"a"
        env = {"NO_COLOR": "1"} if rng.random() < 0.2 else {}
        width = str(rng.choice([1, 20, 23, 30, 41, 60, 72, 100, 300]))
        for args, stdin in [
            (["--plain", name], b""),
            (["--plain", name, width], b""),
            (["--render", name, width], b""),
            ([name], b""),
            ([name, word[:200]], b""),
            (["--tasks", name], b""),
            ([rng.choice(["--diff", "--no-diff"]), "--plain", name], b""),
            ([rng.choice([["-"], ["--plain", "-", width], ["--render", "-", width], ["--no-diff"], ["-", word[:200]]])][0], text),
        ]:
            cases.append((args, stdin, env, folder))
    return compare("documents", cases)


def fill():
    """The folder the other groups run in."""
    home = ROOT / "home"
    home.mkdir()
    FOLDER.mkdir()
    texts = {
        "t.md": b"# Title\n\nhello *there* `code` [web](https://e.com/a) [up](../x.md) [t](sub/deep.md#a%20b) [[deep]] [[PLAN]]\n\n- [ ] one\n- [x] two\n\n## Section\n\nmore words\n",
        "PLAN.md": "# Plan\n\nwörds — “quoted” 日本語 \u202e hidden\n\n| a | b |\n|---|---|\n| c | d |\n".encode(),
        "plain.txt": b"just text\r\nwith two lines\rand three\n",
        "x.diff": b"diff --git a/f b/f\nindex 1..2 100644\n--- a/f\n+++ b/f\n@@ -1 +1 @@\n-old\n+new\n",
        "like.md": b"diff --git a/f b/f\nindex 1..2 100644\n--- a/f\n+++ b/f\n@@ -1 +1 @@\n-old\n+new\n",
        "empty.md": b"",
        "blank.md": b"\n\n  \n",
        "binary.md": b"\x7fELF\x02\x01\0\0\0\xff\xfe\xc3\x28",
        "latin.md": b"caf\xe9 au lait\n",
        "stray.md": b"\xff\xfe\xfd\xfc a\n",
        "odd:42": b"# colon\n",
        "-weird.md": b"# dash\n",
        "--diff": b"# named diff\n",
        "--latest": b"# named latest\n",
        "-": b"# named dash\n",
        "note1.md": b"1\n",
        "note2.md": b"2\n",
        "sub/deep.md": b"# Deep\n\n[[t]] [back](../t.md)\n",
        "sub/.hidden.md": b"# Hidden\n",
        "sub/ignored.md": b"# Ignored\n",
        "sub/.gitignore": b"ignored.md\n",
    }
    names = {k.encode(): v for k, v in texts.items()}
    names |= {b"caf\xe9.md": b"# Latin name\n\nhello\n", b"esc\x1b]0;x\x07.md": b"# Escape\n", "\u202egpj.md".encode(): b"# Bidi\n", b"new\nline.md": b"# Line\n"}
    for i, (name, text) in enumerate(names.items()):
        path = os.path.join(os.fsencode(FOLDER), name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(text)
        os.utime(path, (1_700_000_000 + i % 7, 1_700_000_000 + i % 7))
    (FOLDER / "none").mkdir()
    (FOLDER / "link.md").symlink_to("t.md")
    (FOLDER / "broken.md").symlink_to("nothing")
    (FOLDER / "loop.md").symlink_to("loop.md")
    os.mkfifo(FOLDER / "fifo.md")
    (FOLDER / "secret.md").write_bytes(b"x\n")
    (FOLDER / "secret.md").chmod(0)


ARGUMENTS = [
    *"-h --help --tutorial -V --version --plain --render --tasks --diff --no-diff --no-mouse --latest - --".split(),
    *"-R -FRX -+F -5 --plian --verbose --x -x --tutoral".split(),
    *"t.md t.md:3 t.md:0 t.md:3:9 t.md#section t.md#L4 t.md#L+4 x.diff like.md empty.md blank.md binary.md latin.md stray.md".split(),
    *"plain.txt odd:42 odd -weird.md sub sub/ ./sub . .. none link.md broken.md loop.md fifo.md secret.md /dev/null".split(),
    *"T.md plan PLAM.md note3.md missing.md nowhere/x.md t.md/x sub/dep.md sub:3 ./PLAN ../folder/t.mx".split(),
    *"30 80 0 1 65535 65536 +72 -72 10O 7.2".split(),
    "", " ", "hello", "HELLO", "Hello", "o t", "“quoted”", "\"quoted\"", "wörds", "e\u0301", "日本", "\u202e", "\x1b[2J", "a\\b\"c'\t", "x" * 300,
    b"caf\xe9.md", b"caf\xe9.md:3", b"\xff", b"--pl\xffain", b"esc\x1b]0;x\x07.md", b"esc\x1b]0;x\x07.m", "\u202egpj.md", b"new\nline.md", b"--x\x1b[2J",
]


def options():
    rng = random.Random(2)
    lines = [[]] + [[a] for a in ARGUMENTS] + [[a, b] for a in ARGUMENTS for b in ARGUMENTS]
    lines += [[rng.choice(["--plain", "--render", "--", "--tasks", *ARGUMENTS]) for _ in range(rng.choice([3, 3, 4, 5]))] for _ in range(12000)]
    pipes = [b"# Piped\n\nhello *there* [t](t.md)\n", b"", b"diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1 @@\n-o\n+n\n", b"\0\1\2", b"caf\xe9\n"]
    return compare("options", [(line, rng.choice(pipes), rng.choice([{}, {}, {"NO_COLOR": "1"}, {"NO_COLOR": ""}]), FOLDER) for line in lines])


def shell(program, script, stdin, env, cwd):
    return run("/bin/sh", ["-c", script.replace("CARREL", f"'{program}'")], stdin, env, cwd)


def odd():
    config = ROOT / "home/config/carrel"
    config.mkdir(parents=True)
    (ROOT / "gone").mkdir()
    lines = [
        "CARREL --plain - < /", "CARREL --plain - <&-", "CARREL - x < /", "CARREL --render - < sub", "CARREL <&-",
        "CARREL --plain t.md > /dev/full", "CARREL --help > /dev/full", "CARREL --plain t.md >&-", "CARREL --help >&-", "CARREL --plain no.md 2>&-",
        "CARREL --plain no.md 2> /dev/full", "CARREL . > /dev/full", "CARREL t.md hello > /dev/full", "CARREL --tasks t.md > /dev/full",
        "yes 'some words to wrap' | head -n 60000 | CARREL --plain - | head -n 2", "yes '# x' | head -n 2000500 | CARREL - nothing | tail -n 3",
        "yes '' | CARREL --plain - | wc", "yes '' | CARREL - x", "yes | tr -d '\\n' | head -c 3000000 | CARREL --plain - 40 | cksum",
        "yes 'word and w\u00f6rd' | CARREL --render - | cksum", "yes | tr -d '\\n' | head -c 70000000 | CARREL - zz | cksum",
        "(printf 'a\\r'; sleep 0.2; printf '\\nb\\n'; sleep 0.2; printf 'caf\\303'; sleep 0.2; printf '\\251\\n') | CARREL",
        "env -u HOME -u XDG_CONFIG_HOME CARREL < /dev/null", "env -u HOME CARREL .. < /dev/null", "XDG_CONFIG_HOME=relative CARREL . < /dev/null",
        "cd ../gone && rmdir ../gone && CARREL . < /dev/null; mkdir -p ../gone", "cd sub && CARREL --latest", "cd sub && CARREL deap.md", "cd none && CARREL --latest",
        "cd sub && CARREL ../sub/deep", "CARREL --latest sub", "CARREL --latest ./sub/", "CARREL $PWD/sub/..",
        "ulimit -v 4000000; yes '# x' | CARREL --plain - | cksum",
    ]
    differ = compare("odd", [(line, b"", {}, FOLDER) for line in lines], shell)
    for saved in ["root = sub\n", f"root = {FOLDER}/sub\n", f"root = {FOLDER}/gone\n", "root = \n", "junk\nroot=/dev/null\n"]:
        (config / "config").write_text(saved)
        differ += compare(f"odd, with {saved.strip()[:20]!r}", [(line, b"", {}, FOLDER) for line in ["CARREL <&-", "CARREL --no-mouse < /dev/null", "env TERM=dumb CARREL . < /dev/null"]], shell)
    (config / "config").unlink()
    return differ


def terminal(program, args, how, env, cwd):
    """Run with a terminal at the ends that `how` names: `in`, `out` or `both`.
    It is the program's controlling terminal too, but for `out`; `piped` is `out`
    with one, and a document on standard input."""
    main, side = pty.openpty()
    subprocess.run(["stty", "rows", "20", "cols", "76"], stdin=side, check=True)
    stdin = side if how in ("both", "in") else subprocess.PIPE
    p = subprocess.Popen([program, *args], stdin=stdin, stdout=side if how != "in" else subprocess.PIPE, stderr=side if how != "in" else subprocess.PIPE,
                         env={**ENV, **env}, cwd=cwd, start_new_session=True,
                         preexec_fn=None if how == "out" else lambda: fcntl.ioctl(side, termios.TIOCSCTTY, 0))
    if p.stdin:
        # One that exits without reading has closed its end already.
        with contextlib.suppress(BrokenPipeError):
            p.stdin.write(b"# Piped\n\nca\xe9\n")
            p.stdin.flush()
        with contextlib.suppress(BrokenPipeError):
            p.stdin.close()
    os.close(side)
    out, fd, until = b"", p.stdout.fileno() if how == "in" else main, time.time() + 20
    while time.time() < until:
        if select.select([fd], [], [], 0.1)[0]:
            try:
                got = os.read(fd, 65536)
            except OSError:
                break
            if not got:
                break
            out += got
            if FULL_SCREEN in out:
                break
    full = FULL_SCREEN in out
    if full or p.poll() is None and time.time() >= until:
        p.kill()
    err = p.stderr.read() if how == "in" else b""
    p.wait()
    os.close(main)
    return ("full screen",) if full else (p.returncode, out, err)


def at_terminal():
    rng = random.Random(3)
    lines = [[]] + [[a] for a in ARGUMENTS] + [["--render", a] for a in ARGUMENTS] + [["--plain", a] for a in ARGUMENTS] + [["--render", a, "40"] for a in ARGUMENTS]
    lines += [["-", a] for a in ARGUMENTS] + [["t.md", a] for a in ARGUMENTS] + [["--", a] for a in ARGUMENTS] + [["--latest", a] for a in ARGUMENTS]
    cases = [(line, how, env, FOLDER) for line in lines for how in ("both", "in", "out", "piped") for env in ({}, {"TERM": "dumb"})]
    counts = {"screens": 0, "refused": 0}

    def how(program, *case):
        got = terminal(program, *case)
        return got

    same, differ = 0, 0
    with ThreadPoolExecutor(6) as pool:
        for case, rust, blood in pool.map(lambda c: (c, how(PROGRAMS[0], *c), how(PROGRAMS[1], *c)), cases):
            if rust == ("full screen",):
                counts["screens"] += 1
                counts["refused"] += blood[0] == 1 and b"is not in this build yet" in b"".join(blood[1:])
            elif rust == blood:
                same += 1
            else:
                differ += 1
                if differ <= 6:
                    print("  DIFFERS", case, "\n    rust ", rust, "\n    blood", blood)
    print(f"terminal: {same} match, {differ} differ; {counts['screens']} open the full screen in Rust, {counts['refused']} of them refused by name in Blood")
    return differ + counts["screens"] - counts["refused"]


if ROOT.exists():
    shutil.rmtree(ROOT)
ROOT.mkdir()
fill()
which = {"documents": documents, "options": options, "odd": odd, "terminal": at_terminal}
sys.exit(1 if sum([which[g]() for g in GROUPS]) else 0)
