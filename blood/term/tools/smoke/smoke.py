"""Runs the smoke program on a pseudo-terminal and checks what it leaves
behind: smoke.py PROGRAM."""

import fcntl
import os
import pty
import select
import signal
import struct
import subprocess
import sys
import termios
import time

ENTER = b"\x1b[?1049h"
LEAVE = [b"\x1b[?1006l", b"\x1b[?1015l", b"\x1b[?1003l", b"\x1b[?1002l", b"\x1b[?1000l",
         b"\x1b[?2004l", b"\x1b[?25h", b"\x1b[?1049l", b"\x1b[?2026l"]
failed = 0


def check(name, ok, detail=""):
    global failed
    failed += not ok
    print("ok  " if ok else "FAIL", name, "" if ok else detail)


def under_a_shell(tty):
    """Go on as a job of a session leader, as from a shell: a process with
    nobody to continue it cannot be stopped at all. The leader ends as the
    job does."""
    signal.signal(signal.SIGTTOU, signal.SIG_IGN)
    job = os.fork()
    if job == 0:
        os.setpgid(0, 0)
        os.tcsetpgrp(tty, os.getpid())
        signal.signal(signal.SIGTTOU, signal.SIG_DFL)
        return
    # One of these is what Popen waits on for the job to start.
    os.closerange(3, 1024)
    while True:
        _, status = os.waitpid(job, os.WUNTRACED)
        if not os.WIFSTOPPED(status):
            os._exit(os.waitstatus_to_exitcode(status) & 0xFF)


class Run:
    def __init__(self, *args, stdin=None, ignore_hup=False, job=False):
        self.master, self.slave = pty.openpty()
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", 20, 76, 0, 0))
        self.before = termios.tcgetattr(self.slave)
        self.out = b""

        def child():
            os.setsid()
            fcntl.ioctl(self.slave, termios.TIOCSCTTY, 0)
            if ignore_hup:
                signal.signal(signal.SIGHUP, signal.SIG_IGN)
            if job:
                under_a_shell(self.slave)

        self.p = subprocess.Popen([sys.argv[1], *args], stdin=self.slave if stdin is None else stdin,
                                  stdout=self.slave, stderr=self.slave, preexec_fn=child)

    def read(self, until=None, wait=3.0):
        """Everything written until `until` shows up, or for `wait` seconds."""
        start = len(self.out)
        end = time.time() + wait
        while time.time() < end and (until is None or until not in self.out[start:]):
            if select.select([self.master], [], [], 0.05)[0]:
                try:
                    self.out += os.read(self.master, 65536)
                except OSError:
                    break
        return self.out[start:]

    def send(self, data):
        os.write(self.master, data)

    def done(self):
        end = time.time() + 5
        while self.p.poll() is None and time.time() < end:
            self.read(wait=0.05)
        if self.p.poll() is None:
            self.p.kill()
            self.p.wait()
            return "still running"
        self.read(wait=0.1)
        return self.p.returncode

    def given_back(self):
        """The modes undone after the last time they were set, once each and
        in order, and the line settings as they were found."""
        tail = self.out[self.out.rfind(ENTER):]
        at = [tail.rfind(code) for code in LEAVE]
        if not (all(a >= 0 for a in at) and at == sorted(at)):
            return "modes left on"
        if termios.tcgetattr(self.slave) != self.before:
            return "line settings not put back"
        return ""


def ended(name, run, status):
    got = run.done()
    check(f"{name}: status {status}", got == status, got)
    check(f"{name}: terminal given back", run.given_back() == "", run.given_back() + repr(run.out[-400:]))


r = Run()
first = r.read(b"ready 76x20")
check("starts raw on the alternate screen", ENTER in first and termios.tcgetattr(r.slave) != r.before)
check("mouse reports on", all(b"\x1b[?%dh" % n in first for n in (1000, 1002, 1003, 1015, 1006)))
r.read(b"\x1b[?2026l", 1)
r.out = first
r.send(b"\x1b[1;5C")
check("a key with a modifier", b"Right" in r.read(b"Right"))
r.send(b"\x1b[<35;5;6M")
check("motion", b"Moved" in r.read(b"Moved"))
r.send(b"\x1b[<2;5;6M")
check("the right button", b"Right" in r.read(b"Down"))
r.send(b"\x1b[<32;5;6M")
check("a drag", b"Drag" in r.read(b"Drag"))
r.send(b"\x1b[200~two\nlines\x1b[201~")
check("a paste", b"Paste" in r.read(b"Paste"))
r.send("é".encode()[:1])
r.read(wait=0.3)
r.send("é".encode()[1:])
check("a split character", b"233" in r.read(b"233"))
r.send(b"\x1b")
check("the Esc key", b"Esc" in r.read(b"Esc"))
fcntl.ioctl(r.slave, termios.TIOCSWINSZ, struct.pack("HHHH", 10, 40, 0, 0))
check("a resize", b"40x10" in r.read(b"40x10"))
r.read(wait=0.3)
if sys.platform == "linux":
    for rows, cols in ((4, 12), (24, 80), (10, 40)):
        fcntl.ioctl(r.slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
    check("a burst of sizes that ends at the old one", b"Resize" in r.read(b"Resize"))
    r.read(wait=0.3)
check("an idle frame changes no cell", b"H" not in r.read(wait=0.5))
r.send(b"q")
ended("q", r, 0)

r = Run("--no-mouse")
check("--no-mouse asks for no mouse", b"?1000h" not in r.read(b"ready"))
r.send(b"q")
ended("q, no mouse", r, 0)

for sig, status in ((signal.SIGTERM, -15), (signal.SIGHUP, -1), (signal.SIGINT, -2), (signal.SIGQUIT, 131)):
    r = Run()
    r.read(b"ready")
    r.p.send_signal(sig)
    ended(sig.name, r, status)

for sig in (signal.SIGTERM, signal.SIGHUP):
    r = Run()
    r.read(b"ready")
    r.send(b"b")
    r.read(b"busy")
    r.p.send_signal(sig)
    ended(f"{sig.name} while busy", r, -sig)

r = Run()
r.read(b"ready")
r.send(b"t")
ended("a trap", r, 101)
check("a trap: its message is on the restored screen", b"bounds_check" in r.out)

r = Run(job=True)
r.read(b"ready")
r.read(b"\x1b[?2026l", 1)
os.killpg(os.tcgetpgrp(r.master), signal.SIGTSTP)
r.read(wait=0.5)
check("SIGTSTP: terminal given back", r.given_back() == "", r.given_back())
check("SIGTSTP: stopped", r.read(wait=0.3) == b"")
os.killpg(os.tcgetpgrp(r.master), signal.SIGCONT)
again = r.read(b"resumed")
check("SIGCONT: taken again and painted again", ENTER in again and b"ready" in again and b"resumed" in again, again)
check("SIGCONT: raw again", termios.tcgetattr(r.slave) != r.before)
r.send(b"q")
ended("q after a stop", r, 0)

piped, feed = os.pipe()
r = Run(stdin=piped)
r.read(b"ready")
r.send(b"x")
check("keys from /dev/tty with stdin a pipe", b"120" in r.read(b"120"))
r.p.send_signal(signal.SIGTERM)
ended("SIGTERM with stdin a pipe", r, -15)
os.close(feed)

for ignore in (False, True):
    r = Run(ignore_hup=ignore)
    r.read(b"ready")
    os.close(r.slave)
    os.close(r.master)
    try:
        got = r.p.wait(5)
    except subprocess.TimeoutExpired:
        r.p.kill()
        got = "still running"
    check(f"the terminal closed{', SIGHUP ignored' if ignore else ''}", got in (-1, 129), got)

r = subprocess.run([sys.argv[1]], stdin=subprocess.DEVNULL, capture_output=True, timeout=10, start_new_session=True)
check("without a terminal: refused, nothing written", r.returncode == 1 and r.stdout == b"", r)
print("failed:", failed)
sys.exit(failed != 0)
