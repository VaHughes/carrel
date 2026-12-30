"""A program on a pseudo-terminal of its own, shut in a root of its own.

The root holds a folder as /s, the program, its libraries and the terminal, and
nothing else. These scripts type paths and open what they find: without that the
program soon walks the whole disk and reads what is private there.
"""
import ctypes
import fcntl
import os
import pty
import re
import resource
import select
import signal
import struct
import subprocess
import termios
import time
from pathlib import Path

import pyte
from wcwidth import wcwidth

LIBC = ctypes.CDLL(None, use_errno=True)
ALTERNATE = b"\x1b[?1049h"
MODES = (1000, 1002, 1003, 1015, 1006, 2004, 1049)


def programs(work):
    return {"rust": Path(work) / "target/release/carrel", "blood": Path(work) / "blood-carrel"}


def libraries(program):
    """The files the loader maps, as the loader itself lists them."""
    out = subprocess.run(["ldd", str(program)], capture_output=True, text=True).stdout
    return re.findall(r"(/\S+) \(0x", out) + re.findall(r"^\s*(/\S+) =>", out, re.M)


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
    for of, on in [(program, "carrel"), ("/dev/tty", "dev/tty"), ("/dev/null", "dev/null"), *((lib, lib.lstrip("/")) for lib in libraries(program))]:
        at = jail / on
        at.parent.mkdir(parents=True, exist_ok=True)
        at.touch()
        bind(os.path.realpath(of), at)
    os.chroot(jail)
    os.chdir("/s/docs")
    if os.path.exists("/home") or os.path.exists("/etc"): raise RuntimeError("not shut in")


def as_a_job(terminal):
    """Go on as a job of the session's leader, as from a shell: a process with
    nobody to continue it cannot be stopped at all. The leader ends as the job
    does."""
    signal.signal(signal.SIGTTOU, signal.SIG_IGN)
    job = os.fork()
    if job == 0:
        os.setpgid(0, 0)
        os.tcsetpgrp(0, os.getpid())
        signal.signal(signal.SIGTTOU, signal.SIG_DFL)
        return
    while True:
        _, status = os.waitpid(job, os.WUNTRACED)
        if not os.WIFSTOPPED(status):
            code = os.waitstatus_to_exitcode(status)
            os._exit(128 - code if code < 0 else code)


class Terminal:
    def __init__(self, program, args, root, cols, rows, stdin=None, job=False, more={}, pixels=(0, 0)):
        self.cols, self.rows, self.raw, self.held, self.exit, self.killed = cols, rows, b"", b"", None, 0
        self.master, self.slave = pty.openpty()
        fcntl.ioctl(self.master, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, *pixels))
        self.before = termios.tcgetattr(self.slave)
        self.screen = pyte.Screen(cols, rows)
        self.stream = pyte.ByteStream(self.screen)
        env = {"PATH": "/usr/bin:/bin", "TERM": "xterm-256color", "LANG": "C.UTF-8", "HOME": "/s/home"}
        for k in ("CONFIG", "STATE", "CACHE"): env[f"XDG_{k}_HOME"] = f"/s/{k.lower()}"
        env |= more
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
            # A shell starts what it puts in the background with SIGINT ignored.
            for n in (signal.SIGINT, signal.SIGQUIT, signal.SIGPIPE): signal.signal(n, signal.SIG_DFL)
            os.setsid()
            fcntl.ioctl(self.slave, termios.TIOCSCTTY, 0)
            for fd in (0, 1, 2): os.dup2(stdin if fd == 0 and stdin is not None else self.slave, fd)
            os.closerange(3, 256)
            resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
            if job: as_a_job(self.slave)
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

    def read_some(self, wait):
        """Whether anything came within `wait` seconds."""
        return bool(select.select([self.master], [], [], wait)[0]) and self.take()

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
                c = row[x]
                # Nor does the color of nothing show.
                if c.data == " " and not (c.reverse or c.underscore or c.strikethrough): row[x] = c._replace(fg="default", bold=False, italics=False)
        return rows

    def ended(self):
        if self.exit is None:
            pid, status = os.waitpid(self.pid, os.WNOHANG)
            if pid:
                code = os.waitstatus_to_exitcode(status)
                # Blood dies of a signal where the Rust exits as a shell would say it.
                self.exit = 128 - code if code < 0 else code
                self.killed = max(0, -code)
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
        if self.raw.rfind(b"\x1b[?2026h") > self.raw.rfind(b"\x1b[?2026l"): on.append(2026)
        if termios.tcgetattr(self.slave) != self.before: on.append("termios")
        return on


def settle(two, least, most=6.0, alike=lambda a, b: a == b):
    """Read both until they are `alike` and still, or for `most` seconds."""
    start = still = time.time()
    was = None
    while time.time() - start < most:
        ready, _, _ = select.select([t.master for t in two], [], [], 0.02)
        for t in two:
            if t.master in ready: t.take()
            t.ended()
        now = [t.cells() for t in two]
        if now != was: was, still = now, time.time()
        if time.time() - start >= least and time.time() - still >= 0.06 and alike(*now) and (two[0].exit is None) == (two[1].exit is None): return True
    return False
