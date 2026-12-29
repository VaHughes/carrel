"""The Rust program and the Blood one, side by side in two pseudo-terminals:

    sessions.py WORK SEED COUNT [STEPS]

after app-oracle/build.sh WORK. Needs Python 3.12 with pyte, and Linux.

Each program is shut in a root of its own, which holds its copy of the session's
folder as /s, the program, its libraries and the terminal, and nothing else. A
session types paths and opens what it finds: without that it soon walks the whole
disk and reads what is private there.

A session is a folder of documents and what someone does there: keys, the mouse,
sizes, pasted text, files that change. After each step both screens are read by
the same emulator until they stand still, and compared cell by cell; at the end
so are what was copied, the links, the files both wrote and how both ended.
Everything comes from SEED. The first difference ends a session, and is shown.

What stays out: auto-reading, whose steps are the clock's.
"""
import ctypes
import fcntl
import os
import pty
import random
import re
import resource
import select
import shutil
import signal
import struct
import subprocess
import sys
import termios
import time
import zlib
from pathlib import Path

import pyte
from wcwidth import wcwidth

WORK = Path(sys.argv[1]).resolve()
SEED, COUNT = int(sys.argv[2]), int(sys.argv[3])
STEPS = int(sys.argv[4]) if len(sys.argv) > 4 else 40
PROGRAMS = {"rust": WORK / "target/release/carrel", "blood": WORK / "blood-carrel"}
R = random.Random(SEED)
WORDS = "river carrel lamp stone the a of and reading desk quiet window paper extraordinarily light 日本語 naïve hyphenation internationalization x^2^ H~2~O *quiet* **loud** `code`".split()
NAMES = ["a.md", "b.md", "notes.md", "sub/c.md", "sub/Deep Note.md", "PLAN.md"]
LIBC = ctypes.CDLL(None, use_errno=True)
ALTERNATE = b"\x1b[?1049h"
MODES = (1000, 1002, 1003, 1015, 1006, 2004, 1049)


# --- what is read ---

def words(n):
    return " ".join(R.choice(WORDS) for _ in range(n))


def png(w, h):
    rows = b"".join(b"\0" + bytes((x * 9 + y * 5 + c * 80) & 255 for x in range(w) for c in range(3)) for y in range(h))
    chunk = lambda k, d: struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def block(k):
    c = R.randrange(15)
    n = R.choice(NAMES)
    if c < 3: return "#" * R.randint(1, 3) + f" Part {k} {words(1)}\n"
    if c < 6: return words(R.randint(3, 70)) + "\n"
    if c == 6: return f"{words(4)} [{words(2)}](<{n}>) {words(3)} [web](https://example.com/{k}) [[{n.split('/')[-1][:-3]}]]\n"
    if c == 7: return "```rust\nfn main() {\n" + "    let x = 1; // a comment that is long enough to wrap somewhere\n" * R.randint(0, 6) + "}\n```\n"
    if c == 8: return "\n".join(f"- [{R.choice(' x')}] {words(3)}" for _ in range(R.randint(1, 5))) + "\n"
    if c == 9:
        w = R.randint(2, 7)
        return "| " + " | ".join(words(1) for _ in range(w)) + " |\n" + "|---" * w + "|\n" + "".join("| " + " | ".join(words(2) for _ in range(w)) + " |\n" for _ in range(3))
    if c == 10: return f"{words(5)}[^n{R.randint(1, 2)}] {words(3)}\n"
    if c == 11: return R.choice(["```mermaid\ngraph TD\n  A[one]-->B[two]\n  B-->C\n```\n", "$$\n\\frac{a}{b} + x_i\n$$\n"])
    if c == 12: return R.choice(["![a picture](pic.png)\n", "![web](https://e.com/x.png)\n", "![out](../../out.png)\n", "![gone](gone.png)\n"])
    if c == 13: return f"> {words(12)}\n>\n> {words(5)}\n"
    return f"{words(4)} #tag{R.randint(1, 3)} {words(2)}\n"


def document():
    head = R.choice(["", "", "---\ntitle: A title\ntags: [one, two]\n---\n\n"])
    notes = "".join(f"\n[^n{i}]: {words(R.randint(2, 90))}\n" for i in (1, 2))
    return head + "\n".join(block(k) for k in range(R.choice([1, 4, 12, 30]))) + notes


# --- a program on a terminal ---

def libraries(program):
    """The files the loader maps, as the loader itself lists them."""
    out = subprocess.run(["ldd", str(program)], capture_output=True, text=True).stdout
    return re.findall(r"(/\S+) \(0x", out) + re.findall(r"^\s*(/\S+) =>", out, re.M)


LIBRARIES = {p: libraries(p) for p in PROGRAMS.values()}


def shut_in(program, root):
    """Make a root of `root`/../NAME.jail and go there. Fails rather than let the
    program run outside of it."""
    def mount(of, on, kind, how):
        if LIBC.mount(of and os.fsencode(of), os.fsencode(on), kind, ctypes.c_ulong(how), None): raise OSError(ctypes.get_errno(), f"mount {on}")
    def bind(of, on): mount(of, on, None, 0x1000)

    jail = root.parent / (root.name + ".jail")
    mount("none", "/", None, 0x44000)
    mount("none", jail, b"tmpfs", 0)
    (jail / "s").mkdir()
    bind(root, jail / "s")
    for of, on in [(program, "carrel"), ("/dev/tty", "dev/tty"), ("/dev/null", "dev/null"), *((lib, lib.lstrip("/")) for lib in LIBRARIES[program])]:
        at = jail / on
        at.parent.mkdir(parents=True, exist_ok=True)
        at.touch()
        bind(os.path.realpath(of), at)
    os.chroot(jail)
    os.chdir("/s/docs")
    if os.path.exists("/home") or os.path.exists("/etc"): raise RuntimeError("not shut in")


class Terminal:
    def __init__(self, program, args, root, cols, rows, stdin):
        self.cols, self.rows, self.raw, self.held, self.exit = cols, rows, b"", b"", None
        self.master, self.slave = pty.openpty()
        fcntl.ioctl(self.master, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        self.before = termios.tcgetattr(self.slave)
        self.screen = pyte.Screen(cols, rows)
        self.stream = pyte.ByteStream(self.screen)
        env = {"PATH": "/usr/bin:/bin", "TERM": "xterm-256color", "LANG": "C.UTF-8", "HOME": "/s/home"}
        for k in ("CONFIG", "STATE", "CACHE"): env[f"XDG_{k}_HOME"] = f"/s/{k.lower()}"
        ids = os.getuid(), os.getgid()
        self.pid = os.fork()
        if self.pid == 0:
            os.unshare(os.CLONE_NEWUSER | os.CLONE_NEWNS)
            Path("/proc/self/setgroups").write_text("deny")
            Path("/proc/self/uid_map").write_text(f"{ids[0]} {ids[0]} 1")
            Path("/proc/self/gid_map").write_text(f"{ids[1]} {ids[1]} 1")
            try:
                shut_in(program, root)
            except BaseException as e:
                os.write(2, repr(e).encode())
                os._exit(99)
            os.setsid()
            fcntl.ioctl(self.slave, termios.TIOCSCTTY, 0)
            for fd in (0, 1, 2): os.dup2(stdin if fd == 0 and stdin is not None else self.slave, fd)
            os.closerange(3, 256)
            resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
            os.execve("/carrel", ["carrel", *args], env)

    def take(self):
        try: b = os.read(self.master, 1 << 16)
        except OSError: return False
        self.raw += b
        # The emulator has no alternate screen, which a terminal gives empty. The
        # Rust leaves its own and takes another on its way to the file list.
        b = self.held + b
        cut = next((n for n in range(min(7, len(b)), 0, -1) if ALTERNATE.startswith(b[-n:])), 0)
        self.held = b[len(b) - cut:]
        self.stream.feed(b[: len(b) - cut].replace(ALTERNATE, ALTERNATE + b"\x1b[2J"))
        return bool(b)

    def send(self, b):
        try: os.write(self.master, b)
        except OSError: pass

    def resize(self, cols, rows):
        self.cols, self.rows = cols, rows
        self.screen.resize(rows, cols)
        fcntl.ioctl(self.master, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))

    def cells(self):
        """What shows. Of a wide character that lost one half a terminal blanks the
        other; the emulator keeps it."""
        b = self.screen.buffer
        rows = [[b[y][x] for x in range(self.cols)] for y in range(self.rows)]
        for row in rows:
            for x in range(self.cols):
                if row[x].data == "" and (x == 0 or wcwidth(row[x - 1].data[:1] or " ") != 2): row[x] = row[x]._replace(data=" ")
        return rows

    def ended(self):
        if self.exit is None:
            pid, status = os.waitpid(self.pid, os.WNOHANG)
            if pid:
                code = os.waitstatus_to_exitcode(status)
                # Blood dies of a signal where the Rust exits as a shell would say it.
                self.exit = 128 - code if code < 0 else code
        return self.exit

    def end(self):
        if self.ended() is None:
            os.kill(self.pid, signal.SIGKILL)
            os.waitpid(self.pid, 0)
        os.close(self.master)
        os.close(self.slave)

    def copied(self): return re.findall(rb"\x1b\]52;c;([^\x07]*)\x07", self.raw)

    def links(self):
        """Those last handed over."""
        out = []
        for frame in self.raw.split(b"\x1b[?2026h"):
            now = re.findall(rb"\x1b\[(\d+);(\d+)H\x1b\]8;;([^\x1b]+)\x1b\\(.*?)\x1b\]8;;\x1b\\", frame)
            if now: out = [(y, x, url, re.sub(rb"\x1b\[[\d;]*m", b"", text)) for y, x, url, text in now]
        return out

    def left_on(self):
        """What it set and did not undo."""
        on = [m for m in MODES if self.raw.rfind(b"\x1b[?%dh" % m) > self.raw.rfind(b"\x1b[?%dl" % m)]
        if self.raw.rfind(b"\x1b[?25l") > self.raw.rfind(b"\x1b[?25h"): on.append(25)
        if self.raw.count(b"\x1b[?2026h") != self.raw.count(b"\x1b[?2026l"): on.append(2026)
        if termios.tcgetattr(self.slave) != self.before: on.append("termios")
        return on


def settle(two, least, most=6.0):
    """Read both until they are equal and still, or for `most` seconds."""
    start = still = time.time()
    was = None
    while time.time() - start < most:
        ready, _, _ = select.select([t.master for t in two], [], [], 0.02)
        for t in two:
            if t.master in ready: t.take()
            t.ended()
        now = [t.cells() for t in two]
        if now != was: was, still = now, time.time()
        if time.time() - start >= least and time.time() - still >= 0.06 and now[0] == now[1] and (two[0].exit is None) == (two[1].exit is None): return True
    return False


# --- what is done ---

KEYS = "jjjjkkkddduuGg  ]][[zazMzRzzyYv//nN??ottLhHmm''rRTBFllfwiIIqqs,.;+-=%xceEDpPSVWXbK\\|{}()<>*#&~!@$^1239`UOZ"
NAMED = [b"\r"] * 5 + [b"\x1b"] * 6 + [b"\t"] * 3 + [b"\x1b[Z", b"\x7f", b"\x1b[3~", b"\x1b[A", b"\x1b[B", b"\x1b[B", b"\x1b[C", b"\x1b[D", b"\x1b[H", b"\x1b[F", b"\x1b[5~", b"\x1b[6~", b"\x1bOP",
          b"\x04", b"\x15", b"\x0f", b"\x0a", b"\x0b", b"\x06", b"\x02", b"\x1b[1;5C", b"\x1b[1;2B", b"\x1bt"]


def mouse(b, x, y, up=False): return b"\x1b[<%d;%d;%d%c" % (b, x + 1, y + 1, ord("m" if up else "M"))


def spot(t):
    """A cell, more often one that shows something."""
    for _ in range(4):
        x, y = R.randrange(t.cols), R.randrange(t.rows)
        if t.screen.buffer[y][x].data.strip(): break
    if R.random() < 0.15: return R.randrange(t.cols), t.rows - R.randint(1, min(2, t.rows))
    return x, y


def step(two, roots):
    """What to do next, as (its name, the least time it takes, what to do to one)."""
    c = R.random()
    t = two[0]
    if c < 0.36:
        k = R.choice(KEYS).encode()
        return f"key {k}", 0, lambda t, _: t.send(k)
    if c < 0.54:
        k = R.choice(NAMED)
        # A key by itself, so that Esc is not the start of the next.
        return f"key {k}", 0, lambda t, _: t.send(k)
    if c < 0.60:
        s = R.choice([words(1), "part", "a", "e", "sub", "~/", "/"]).encode()
        return f"type {s}", 0.2, lambda t, _: t.send(s)
    if c < 0.74:
        x, y = spot(t)
        n = R.choice([1, 1, 1, 1, 2, 3])
        s = (mouse(0, x, y) + mouse(0, x, y, True)) * n
        # Two single clicks are not to make a double one.
        return f"click {n} at {x},{y}", 0.45, lambda t, _: t.send(s)
    if c < 0.79:
        x, y = spot(t)
        return f"right click at {x},{y}", 0, lambda t, _: t.send(mouse(2, x, y) + mouse(2, x, y, True))
    if c < 0.84:
        x, y = spot(t)
        b, n = R.choice([64, 65, 65]), R.randint(1, 3)
        # Far enough apart to be no spin.
        return f"wheel {b} at {x},{y}", 0.2, lambda t, _: t.send(mouse(b, x, y) * n)
    if c < 0.88:
        x, y = spot(t)
        return f"motion to {x},{y}", 0, lambda t, _: t.send(mouse(35, x, y))
    if c < 0.91:
        (x, y), (x2, y2) = spot(t), spot(t)
        # Off the edges, where holding still goes on scrolling.
        y2 = max(3, min(y2, t.rows - 4))
        s = mouse(0, x, y) + mouse(32, (x + x2) // 2, max(3, min((y + y2) // 2, t.rows - 4))) + mouse(32, x2, y2) + mouse(0, x2, y2, True)
        return f"drag {x},{y} to {x2},{y2}", 0.45, lambda t, _: t.send(s)
    if c < 0.95:
        cols, rows = R.choice([(80, 24), (R.randint(20, 130), R.randint(5, 45)), (R.randint(4, 40), R.randint(2, 12)), (120, 40)])
        return f"resize to {cols}x{rows}", 0.15, lambda t, _: t.resize(cols, rows)
    if c < 0.97:
        s = R.choice([words(3), "two\nlines", "  ", "/", "\x1b[31mred\x07"]).encode()
        return f"paste {s}", 0, lambda t, _: t.send(b"\x1b[200~" + s + b"\x1b[201~")
    name, new = R.choice(NAMES), document() if R.random() < 0.9 else None
    at = time.time()

    def change(_, root):
        p = root / "docs" / name
        if new is None: p.unlink(missing_ok=True)
        else:
            p.write_text(new)
            os.utime(p, (at, at))
    # A file is looked at every second, and the folder every two or five.
    return f"{'write' if new is not None else 'remove'} {name}", 5.6, change


# --- a session ---

def files(root):
    out = {}
    for top in ("config", "state", "home"):
        for p in sorted((root / top).rglob("*")):
            # Two programs seldom save within the same second.
            if p.is_file(): out[str(p.relative_to(root))] = re.sub(rb"\b1[789]\d{8}\b", b"NOW", p.read_bytes())
    return out


def show(two, names=("rust", "blood")):
    for t, n in zip(two, names):
        print(f"--- {n} {t.cols}x{t.rows} exit {t.exit}")
        print("\n".join("|" + "".join(c.data for c in row) for row in t.cells()))
    a, b = (t.cells() for t in two)
    for y in range(min(len(a), len(b))):
        for x in range(min(len(a[y]), len(b[y]))):
            if a[y][x] != b[y][x]:
                print(f"first at {x},{y}: {a[y][x]} / {b[y][x]}")
                return


def session(n, top):
    global R
    R = random.Random(f"{SEED}/{n}")
    roots = [top / "rust", top / "blood"]
    shutil.rmtree(top, ignore_errors=True)
    for name in PROGRAMS: (top / f"{name}.jail").mkdir(parents=True)
    docs = {name: document() for name in NAMES if R.random() < 0.8}
    docs["a.md"] = document()
    now = int(time.time())
    picture = png(R.randint(1, 90), R.randint(1, 60))
    config = R.choice(["", "", "outline_margin = true\ntitles = true\n", "breadcrumb = false\nmax_width = 60\n", "theme = nord\nhyphenate = true\njustify = true\n", "sort = name\npreview = false\n"])
    ages = {name: now - R.choice([5, 90, 4000, 90000, 9000000]) for name in docs}
    for root in roots:
        for d in ("docs/sub", "home", "config/carrel", "state", "cache"): (root / d).mkdir(parents=True)
        for name, text in docs.items():
            (root / "docs" / name).write_text(text)
            os.utime(root / "docs" / name, (ages[name],) * 2)
        (root / "docs/pic.png").write_bytes(picture)
        (root / "out.png").write_bytes(picture)
        if config: (root / "config/carrel/config").write_text(config)
    kind = R.choice(["home", "home", "file", "file", "file", "pipe", "folder", "tutorial"])
    args = {"home": [], "file": ["a.md"], "pipe": ["-"], "folder": ["sub"], "tutorial": ["--tutorial"]}[kind]
    if R.random() < 0.1: args = args + ["--no-mouse"]
    cols, rows = R.choice([(80, 24), (100, 30), (60, 16), (140, 45)])
    piped = [None, None]
    if kind == "pipe":
        for i in (0, 1): piped[i] = open(roots[i] / "docs/a.md", "rb")
    two = [Terminal(PROGRAMS[p], args, root, cols, rows, f and f.fileno()) for p, root, f in zip(PROGRAMS, roots, piped)]
    done = [f"start {args} {cols}x{rows} {config!r}"]
    steps = 0
    why = ""
    try:
        if not settle(two, 0.4): why = "screens"
        elif two[0].exit is not None: why = "neither started"
        while not why and steps < STEPS and two[0].exit is None:
            name, least, act = step(two, roots)
            done.append(name)
            for t, root in zip(two, roots): act(t, root)
            steps += 1
            if not settle(two, max(least, 0.1)): why = "screens"
        if not why and two[0].exit is None:
            way = R.choice(["Q", "Q", "TERM", "INT", "HUP"])
            done.append(f"leave by {way}")
            for t in two:
                if way == "Q": t.send(b"\x1b"); time.sleep(0.05); t.send(b"\x1b"); time.sleep(0.05); t.send(b"\x1b"); time.sleep(0.15); t.send(b"Q")
                else: os.kill(t.pid, getattr(signal, "SIG" + way))
            settle(two, 0.1, 3)
            if way == "Q" and two[0].exit is None and two[1].exit is None:
                # In a prompt it is a letter.
                for t in two: os.kill(t.pid, signal.SIGTERM)
                settle(two, 0.1, 3)
        if not why:
            a, b = two
            if a.exit != b.exit: why = f"exit {a.exit} / {b.exit}"
            elif b.left_on(): why = f"left on: {b.left_on()}"
            elif a.copied() != b.copied(): why = f"copied {a.copied()} / {b.copied()}"
            elif a.links() != b.links(): why = f"links {a.links()} / {b.links()}"
            else:
                fa, fb = files(roots[0]), files(roots[1])
                for f in sorted(fa.keys() | fb.keys()):
                    if fa.get(f) != fb.get(f):
                        why = f"file {f}: {fa.get(f)} / {fb.get(f)}"
                        break
    finally:
        if why:
            print(f"=== session {n} of seed {SEED} differs after {steps} steps: {why}")
            print("    " + "\n    ".join(done))
            if why in ("screens", "neither started"): show(two)
            sys.stdout.flush()
        for t in two: t.end()
        for f in piped: f and f.close()
        shutil.rmtree(top, ignore_errors=True)
    return steps, not why


ran = matched = same = 0
first = int(os.environ.get("FIRST", 0))
for n in range(first, first + COUNT):
    steps, ok = session(n, WORK / f"sessions-{SEED}")
    ran += 1
    same += steps if ok else max(steps - 1, 0)
    matched += ok
    if ran % 25 == 0: print(f"... {ran} sessions, {matched} the same, {same} steps the same", flush=True)
print(f"seed {SEED}: {ran} sessions, {matched} the same, {ran - matched} different; {same} steps the same")
sys.exit(matched != ran)
