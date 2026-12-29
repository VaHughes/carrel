#!/usr/bin/env python3
"""Drives the desktop reader's real window on a display of its own.

    python3 -I blood/carrel_gtk/tools/window.py BINARY FOLDER [SHOTS]

FOLDER is an empty scratch folder. The program runs under a private X server
and a private D-Bus session, with its home and all its XDG folders in FOLDER:
nothing of the person's own desktop, clipboard or files is touched. Keys and
clicks are made by XTEST. With SHOTS, screenshots are left there.

Needs xvfb-run, dbus-run-session, python-xlib and, for SHOTS, ImageMagick.
"""

import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

HERE = Path(__file__).resolve()
RUST = HERE.parents[3] / "frontends" / "carrel-gtk"


def outside():
    binary, folder = (Path(p).resolve() for p in sys.argv[1:3])
    shots = [str(Path(sys.argv[3]).resolve())] if len(sys.argv) > 3 else []
    env = {"PATH": "/usr/bin", "LANG": "C.UTF-8", "HOME": str(folder / "home"), "CARREL_WINDOW_TEST": "1",
           "GDK_BACKEND": "x11", "GSK_RENDERER": "cairo", "LIBGL_ALWAYS_SOFTWARE": "1", "GTK_A11Y": "none",
           "GSETTINGS_BACKEND": "memory", "GDK_DEBUG": "no-portals", "NO_AT_BRIDGE": "1", "GIO_USE_VFS": "local"}
    for name, sub in (("CONFIG_HOME", "config"), ("STATE_HOME", "state"), ("CACHE_HOME", "cache"),
                      ("DATA_HOME", "data"), ("RUNTIME_DIR", "run")):
        env["XDG_" + name] = str(folder / sub)
        (folder / sub).mkdir(parents=True, exist_ok=True)
    (folder / "home").mkdir(exist_ok=True)
    (folder / "run").chmod(0o700)
    icons = folder / "assets" / "icons" / "hicolor" / "scalable" / "actions"
    shutil.copytree(RUST / "icons", icons, dirs_exist_ok=True)
    shutil.copytree(RUST / "fonts", folder / "assets" / "fonts", dirs_exist_ok=True)
    env["CARREL_GTK_DATA"] = str(folder / "assets")
    env["CARREL_GTK_DEBUG"] = "1"
    # A core limit of 1 keeps a crash from being dumped and announced.
    return subprocess.call(["prlimit", "--core=1:1", "timeout", "-k", "5", "240", "dbus-run-session", "--",
                            "xvfb-run", "-a", "-s", "-screen 0 1280x900x24",
                            sys.executable, "-I", str(HERE), str(binary), str(folder), *shots], env=env)


if "CARREL_WINDOW_TEST" not in os.environ:
    sys.exit(outside())

from Xlib import X, XK, display, error  # noqa: E402
from Xlib.ext import xtest  # noqa: E402

BINARY, FOLDER = Path(sys.argv[1]), Path(sys.argv[2])
SHOTS = Path(sys.argv[3]) if len(sys.argv) > 3 else None


def wait_for(predicate, what, seconds=20):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if value := predicate():
            return value
        time.sleep(0.03)
    raise AssertionError(what)


class Screen:
    def __init__(self):
        self.x = display.Display()
        self.root = self.x.screen().root
        self.title = self.x.intern_atom("_NET_WM_NAME")

    def windows(self):
        out = {}
        for child in self.root.query_tree().children:
            try:
                prop = child.get_full_property(self.title, X.AnyPropertyType)
                if prop and child.get_attributes().map_state == X.IsViewable:
                    out.setdefault(prop.value.decode(), []).append(child)
            except error.BadWindow:
                continue
        return out

    def window(self, title):
        return (self.windows().get(title) or [None])[0]

    def focus(self, window):
        window.set_input_focus(X.RevertToParent, X.CurrentTime)
        window.configure(stack_mode=X.Above)
        self.x.sync()

    def keys(self, *names):
        codes = [self.x.keysym_to_keycode(XK.string_to_keysym(n)) for n in names]
        for code in codes:
            xtest.fake_input(self.x, X.KeyPress, code)
        for code in reversed(codes):
            xtest.fake_input(self.x, X.KeyRelease, code)
        self.x.sync()
        time.sleep(0.05)

    def word(self, text):
        for letter in text:
            self.keys("space" if letter == " " else letter)

    def move(self, x, y):
        xtest.fake_input(self.x, X.MotionNotify, x=x, y=y)
        self.x.sync()
        time.sleep(0.05)

    def click(self, x, y, button=1):
        self.move(x, y)
        xtest.fake_input(self.x, X.ButtonPress, button)
        xtest.fake_input(self.x, X.ButtonRelease, button)
        self.x.sync()
        time.sleep(0.05)

    def drag(self, x, y, to):
        self.move(x, y)
        xtest.fake_input(self.x, X.ButtonPress, 1)
        for step in range(1, 9):
            self.move(x + (to - x) * step // 8, y)
        xtest.fake_input(self.x, X.ButtonRelease, 1)
        self.x.sync()

    def clipboard(self):
        """What another program would paste."""
        me = self.root.create_window(0, 0, 1, 1, 0, X.CopyFromParent)
        ask, utf8, put = (self.x.intern_atom(n) for n in ("CLIPBOARD", "UTF8_STRING", "PUT"))
        me.convert_selection(ask, utf8, put, X.CurrentTime)
        self.x.sync()
        end = time.monotonic() + 5
        while time.monotonic() < end:
            if self.x.pending_events():
                e = self.x.next_event()
                if e.type == X.SelectionNotify:
                    got = me.get_full_property(put, X.AnyPropertyType) if e.property else None
                    me.destroy()
                    return got.value.decode() if got else None
            time.sleep(0.02)
        me.destroy()
        return None


class App:
    def __init__(self, screen, name, *files):
        self.log = FOLDER / f"{name}.log"
        self.out = self.log.open("w")
        self.screen = screen
        self.p = subprocess.Popen([BINARY, *map(str, files)], stderr=self.out, stdout=self.out, cwd=FOLDER)

    def said(self, text):
        return self.log.read_text().count(text)

    def wait(self, text, times=1):
        wait_for(lambda: self.said(text) >= times or self.p.poll() is not None, f"{text!r} in the log")
        assert self.said(text) >= times, f"ended ({self.p.poll()}) before {text!r}"

    def window(self, title):
        w = wait_for(lambda: self.screen.window(title), f"a window called {title!r}")
        self.screen.focus(w)
        return w

    def end(self):
        code = self.p.wait(timeout=20)
        assert code == 0, f"ended with {code}"
        wrong = [line for line in self.log.read_text().splitlines()
                 if any(w in line for w in ("CRITICAL", "WARNING", "panic", "trap"))]
        assert not wrong, wrong

    def stop(self):
        if self.p.poll() is None:
            self.p.terminate()
            self.p.wait(timeout=10)
        self.out.close()


def shot(name):
    if SHOTS:
        subprocess.run(["import", "-window", "root", str(SHOTS / f"{name}.png")], check=True, timeout=20)


def reading(screen):
    folder = FOLDER / "docs"
    folder.mkdir(exist_ok=True)
    long = "".join(f"## Part {i}\n\nThe reader keeps the place. Needle {i} is here.\n\n" * 3 for i in range(1, 12))
    first = folder / "first.md"
    first.write_text("# First document\n\n[Second](second.md#deep) and [the web](https://example.org/page) and "
                     "[outside](../outside.md) and [gone](nowhere.md)\n\n" + long)
    (folder / "second.md").write_text("# Second\n\n" + "Words.\n\n" * 80 + "## Deep\n\nHere.\n\n" + "More.\n\n" * 80)
    (FOLDER / "outside.md").write_text("# Outside\n\nNot in the folder.\n")
    app = App(screen, "reading", first)
    try:
        app.window("first.md — Carrel")
        app.wait("ready: true")
        time.sleep(0.8)
        shot("1-first")
        # Every link on the first line, found by hovering.
        screen.keys("Control_L", "f")
        time.sleep(0.4)
        screen.word("needle 5")
        time.sleep(0.8)
        shot("2-find")
        screen.keys("Return")
        screen.keys("Shift_L", "Return")
        screen.keys("Escape")
        # A slash in the page opens find; the box keeps what was typed.
        screen.keys("slash")
        time.sleep(0.4)
        shot("3-slash")
        screen.keys("Escape")
        yield app
    except BaseException:
        shot("failed")
        print(app.log.read_text(), file=sys.stderr)
        raise
    finally:
        app.stop()


def main():
    screen = Screen()
    for app in reading(screen):
        screen.keys("Control_L", "w")
        app.wait("ended with")
        app.end()
        print(app.log.read_text())


main()
