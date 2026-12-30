"""How both programs leave, and what they cost: leaving.py WORK, after
app-oracle/build.sh WORK. Needs what sessions.py needs.

1. Every way out gives the terminal back.
2. The time from Ctrl-C to the end of the program, while it is busy.
3. Processor time, wake-ups and memory, idle and scrolling.
4. What is sent for pictures, by the protocol of the terminal.
5. Memory on 1 MB of each kind of page: opened, then read through, resized,
   searched and changed on the disk, and the most it ever took.
"""
import os
import re
import shutil
import signal
import statistics
import struct
import subprocess
import sys
import time
import zlib
from pathlib import Path

from terminal import Terminal, programs

WORK = Path(sys.argv[1]).resolve()
PARTS = sys.argv[2] if len(sys.argv) > 2 else "1234"
PROGRAMS = programs(WORK)
TOP = WORK / f"leaving-{os.getpid()}"
failed = 0


def picture(w, h):
    line = b"\0" + bytes(range(256)) * (w * 3 // 256 + 1)
    chunk = lambda k, d: struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(line[: w * 3 + 1] * h, 1)) + chunk(b"IEND", b"")


def page(kind, most=1_000_000):
    """Made-up Markdown of one kind."""
    said = {
        "prose": lambda i: ("## Part %d\n\n" % i if i % 6 == 0 else "") + "Some words to read, `code` and *more* of them, [a link](b.md) and what follows. " * (3 + i % 9) + "\n\n",
        "tables": lambda i: "| name | what it is | how many | where |\n|---|---|--:|---|\n" + "".join(f"| row {i}.{j} | some *words* here | {i * j} | `src/{j}.rs` |\n" for j in range(12)) + "\n",
        "code": lambda i: "```rust\n" + "".join(f"fn part_{i}_{j}(a: u32) -> Option<u32> {{ let x = \"text\"; Some(a + {j}) }} // why\n" for j in range(20)) + "```\n\n",
        "CJK": lambda i: ("## 第%d章\n\n" % i if i % 6 == 0 else "") + "河の畔に古い読書室があり、*静かな*窓辺で灯りの下、紙の本を読む人がいた。" * (2 + i % 9) + "\n\n",
        "lists": lambda i: f"- [{' x'[i % 2]}] a thing to do, number {i}\n" + "  - and *what* it needs\n" * (i % 3),
    }
    kinds = [said[kind]] if kind in said else list(said.values())
    out, held, i = [], 0, 0
    while held < most:
        out.append(kinds[i % len(kinds)](i))
        held += len(out[-1].encode())
        i += 1
    return "# A page\n\n" + "".join(out)


def folder(kind, size=(5000, 4000)):
    """The two copies of what is read, made once."""
    text = {"a.md": "# A page\n\n" + "Some words to read, and more of them.\n\n" * 300, "b.md": "# Another\n"}
    if kind == "long": text["a.md"] = "# Long\n\n" + "".join(f"## Part {i}\n\n" + "Some words to read, `code` and *more* of them. " * 12 + "\n\n" for i in range(1700))
    if kind == "many": text |= {f"d{i % 60}/{i}.md": f"# File {i} #tag{i % 7}\n\n" + "river carrel lamp stone paper\n" * 700 for i in range(4000)}
    if kind == "pictures": text["a.md"] = "# Pictures\n\n" + "".join(f"![p{i}](p{i}.png)\n\n" for i in range(6))
    if kind.startswith("1 MB of "): text["a.md"] = page(kind[8:])
    if kind == "diagrams": text["a.md"] = "# D\n\n" + "".join("```mermaid\ngraph TD\n" + "".join(f" n{i}-->n{(i * 7 + j + k) % 60}\n" for i in range(60) for j in (1, 3)) + "```\n\n" for k in range(12))
    for name in PROGRAMS:
        root = TOP / name
        shutil.rmtree(root, ignore_errors=True)
        (TOP / f"{name}.jail").mkdir(parents=True, exist_ok=True)
        for d in ("docs", "home", "config", "state", "cache"): (root / d).mkdir(parents=True)
        for n, t in text.items():
            (root / "docs" / n).parent.mkdir(exist_ok=True)
            (root / "docs" / n).write_text(t)
        if kind == "pictures":
            data = picture(*size)
            for i in range(6): (root / f"docs/p{i}.png").write_bytes(data)


def start(name, args, **how):
    return Terminal(PROGRAMS[name], args, TOP / name, 100, 30, **how)


def check(what, ok, detail=""):
    global failed
    # Those of the Rust are told, and are not ours to mend.
    failed += not ok and not what.startswith("rust")
    print("ok  " if ok else "FAIL", what, "" if ok else detail, flush=True)


def let(t, seconds):
    """Read it for so long, or until it ended."""
    until = time.time() + seconds
    while time.time() < until and t.ended() is None: t.read_some(0.01)


def gone(t, most=8.0):
    """Seconds until it ended."""
    begun = time.time()
    while t.ended() is None and time.time() - begun < most:
        t.read_some(0.002)
    return time.time() - begun


# --- 1 ---

def ways_out():
    folder("plain")
    signals = {f"SIG{n}": (lambda t, n=n: os.kill(t.pid, getattr(signal, "SIG" + n)), c) for n, c in (("TERM", 143), ("HUP", 129), ("INT", 130), ("QUIT", 131))}
    keys = {"Q": (lambda t: t.send(b"Q"), 0), "q": (lambda t: t.send(b"q"), 0), "Ctrl-C": (lambda t: t.send(b"\x03"), 0)}
    for name in PROGRAMS:
        for screen, args in (("page", ["a.md"]), ("list", []), ("pipe", ["-"])):
            for way, (leave, code) in (keys | signals).items():
                feed = os.pipe() if screen == "pipe" else None
                t = start(name, args, stdin=feed and feed[0])
                if feed: os.write(feed[1], b"# Piped\n\nwords\n")
                let(t, 0.4)
                leave(t)
                took = gone(t)
                while t.read_some(0.02): pass
                check(f"{name} {screen} {way}: ends with {code} in {took * 1000:.0f} ms", t.exit == code, t.exit)
                # Dying of it leaves a core file.
                if way == "SIGQUIT": check(f"{name} {screen} {way}: exits by itself", not t.killed)
                check(f"{name} {screen} {way}: terminal as it was", not t.left_on(), t.left_on())
                t.end()
                for fd in feed or (): os.close(fd)
        t = start(name, ["a.md"], job=True)
        let(t, 0.5)
        up = os.tcgetpgrp(t.master)
        for how in ("Ctrl-Z", "SIGTSTP"):
            before = len(t.raw)
            if how == "Ctrl-Z": t.send(b"\x1a")
            else: os.killpg(up, signal.SIGTSTP)
            let(t, 0.4)
            stopped = "T" in Path(f"/proc/{up}/stat").read_text().split(")")[1].split()[0]
            print(f"     {name} {how}: {'stopped' if stopped else 'goes on'}")
            if stopped:
                check(f"{name} {how}: terminal as it was", not t.left_on(), t.left_on())
                os.killpg(up, signal.SIGCONT)
                let(t, 0.6)
                check(f"{name} {how}: painted again", b"A page" in t.raw[before:] and 1049 in t.left_on(), t.left_on())
        t.send(b"Q")
        gone(t)
        check(f"{name}: leaves after that", t.exit == 0 and not t.left_on(), (t.exit, t.left_on()))
        t.end()
        for ignored in (False, True):
            if ignored: signal.signal(signal.SIGHUP, signal.SIG_IGN)
            t = start(name, ["a.md"])
            signal.signal(signal.SIGHUP, signal.SIG_DFL)
            let(t, 0.4)
            os.close(t.master)
            os.close(t.slave)
            begun = time.time()
            while t.ended() is None and time.time() - begun < 5: time.sleep(0.01)
            check(f"{name}: the terminal closed{', SIGHUP ignored' if ignored else ''}: ends in {(time.time() - begun) * 1000:.0f} ms", t.exit is not None)
            if t.exit is None: os.kill(t.pid, signal.SIGKILL)


# --- 2 ---

def under_load():
    print("\nCtrl-C to the end, in ms: median and most of 12, asked at 12 moments")
    cases = [("a walk", "many", [], b""), ("a search", "many", [], b"/river"), ("tags", "many", [], b"#"), ("pictures", "pictures", ["a.md"], b""),
             ("diagrams", "diagrams", ["a.md"], b""), ("a pipe that says nothing", "plain", ["-"], b""), ("a pipe that never ends", "plain", ["-"], b"")]
    last = None
    for what, kind, args, keys in cases:
        if kind != last: folder(kind)
        last = kind
        for name in PROGRAMS:
            times = []
            for i in range(12):
                shutil.rmtree(TOP / name / "cache/carrel", ignore_errors=True)
                feed = yes = None
                if args == ["-"]:
                    feed = os.pipe()
                    if "ends" in what: yes = subprocess.Popen(["yes", "words to read"], stdout=feed[1])
                t = start(name, args, stdin=feed and feed[0])
                let(t, 0.25)
                t.send(keys)
                let(t, 0.05 + i * 0.05)
                t.send(b"\x03")
                times.append(gone(t) * 1000)
                if t.exit != 0: check(f"{name} {what}: ends with 0", False, t.exit)
                t.end()
                for fd in feed or (): os.close(fd)
                if yes:
                    yes.kill()
                    yes.wait()
            print(f"{what:26} {name:6} {statistics.median(times):6.0f} {max(times):6.0f}", flush=True)


# --- 3 ---

def used(pid):
    ticks = switches = 0
    for task in Path(f"/proc/{pid}/task").iterdir():
        f = (task / "stat").read_text().split(")")[1].split()
        ticks += int(f[11]) + int(f[12])
        switches += sum(int(line.split()[1]) for line in (task / "status").read_text().splitlines() if "ctxt_switches" in line)
    memory = {line.split()[0]: int(line.split()[1]) for line in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines()[1:]}
    return ticks * 1000 / os.sysconf("SC_CLK_TCK"), switches, memory["Pss:"] / 1024


def cost():
    seconds = 10
    print(f"\nin {seconds} s: ms of processor, wake-ups, MB of memory, KB written")
    for what, kind, args, key, every in (("page, idle", "plain", ["a.md"], None, 0), ("list, idle", "plain", [], None, 0), ("list of 4,000, idle", "many", [], None, 0),
                                    ("1 MB page, idle", "long", ["a.md"], None, 0), ("1 MB page, j 30 times a second", "long", ["a.md"], b"j", 1 / 30),
                                    ("1 MB page, d 10 times a second", "long", ["a.md"], b"d", 0.1), ("list of 4,000, j 30 times a second", "many", [], b"j", 1 / 30)):
        folder(kind)
        for name in PROGRAMS:
            t = start(name, args)
            let(t, 4)
            cpu, wakes, _ = used(t.pid)
            wrote, until, due = len(t.raw), time.time() + seconds, time.time()
            while time.time() < until:
                if key and time.time() >= due:
                    t.send(key)
                    due += every
                t.read_some(0.01)
            cpu2, wakes2, memory = used(t.pid)
            print(f"{what:36} {name:6} {cpu2 - cpu:7.0f} {wakes2 - wakes:7} {memory:7.1f} {(len(t.raw) - wrote) / 1024:8.1f}", flush=True)
            t.end()


# --- 5 ---

def memory():
    def held(t):
        rollup = {line.split()[0]: int(line.split()[1]) for line in Path(f"/proc/{t.pid}/smaps_rollup").read_text().splitlines()[1:]}
        return rollup["Pss:"] / 1024
    print("\nMB of memory: opened, read through, resized, searched, reloaded, and the most ever resident")
    for kind in ("a short page", "prose", "tables", "code", "CJK", "lists", "all of them"):
        folder("plain" if kind == "a short page" else f"1 MB of {kind}")
        for name in PROGRAMS:
            t = start(name, ["a.md"])
            let(t, 1.5)
            said = [held(t)]
            for _ in range(40):
                t.send(b" ")
                let(t, 0.03)
            t.send(b"G")
            let(t, 0.5)
            said.append(held(t))
            for cols in (60, 140, 100):
                t.resize(cols, 30)
                let(t, 0.4)
            said.append(held(t))
            t.send(b"/the\r")
            let(t, 0.7)
            said.append(held(t))
            t.send(b"\x1b")
            with open(TOP / name / "docs/a.md", "a") as f: f.write("\nOne line more.\n")
            let(t, 3)
            said.append(held(t))
            peak = next(int(line.split()[1]) / 1024 for line in Path(f"/proc/{t.pid}/status").read_text().splitlines() if line.startswith("VmHWM"))
            print(f"{kind:14} {name:6}" + "".join(f"{x:7.1f}" for x in said) + f"{peak:9.1f}", flush=True)
            t.end()


try:
    if "1" in PARTS: ways_out()
    if "2" in PARTS: under_load()
    if "3" in PARTS: cost()
    if "5" in PARTS: memory()
finally:
    shutil.rmtree(TOP, ignore_errors=True)
if "4" in PARTS:
    folder("pictures", (320, 200))
    # Both go by the variables of tmux and iTerm2; all others get half blocks.
    for kind, own, more in [
        ("WezTerm in tmux", True, {"TERM": "tmux-256color", "TERM_PROGRAM": "tmux", "WEZTERM_EXECUTABLE": "x"}), ("iTerm2", True, {"TERM_PROGRAM": "iTerm.app"}),
        ("WezTerm", True, {"TERM_PROGRAM": "WezTerm"}), ("kitty", False, {"TERM": "xterm-kitty", "KITTY_WINDOW_ID": "1"}), ("foot", False, {"TERM": "foot"}),
    ]:
        two = [start(name, ["/s/docs/a.md"], more=more, pixels=(1000, 600)) for name in PROGRAMS]
        same = True
        for keys in (b"", b"d", b"d", b"g"):
            for t in two: t.send(keys)
            # A picture is no cell, so there is nothing to see it settle by.
            for t in two: let(t, 0.6)
            same &= own or [t.cells() for t in two].count(two[0].cells()) == 2
        # Kitty's, tmux's and iTerm2's own, without the number a picture is given.
        sent = [re.findall(rb"\x1b_G.*?\x1b\\|\x1bPtmux;.*?[^\x1b]\x1b\\|\x1b\]1337;.*?\x07", t.raw, re.S) for t in two]
        sent = [[re.sub(rb"\bi=\d+", b"i=N", x) for x in raw] for raw in sent]
        for t in two:
            t.send(b"\x03")
            gone(t)
            t.end()
        size = [f"{len(x)} pieces of {sum(map(len, x)):,} bytes" for x in sent]
        check(f"pictures, {kind}: {size[1]}", same and sent[0] == sent[1] and bool(sent[1]) == own, f"rust {size[0]}, screens the same: {same}")

print("failed:", failed)
sys.exit(failed != 0)
