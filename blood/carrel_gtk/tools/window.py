#!/usr/bin/env python3
"""Drives the desktop reader's real window on a display of its own.

    python3 -I blood/carrel_gtk/tools/window.py BINARY FOLDER [SHOTS]

FOLDER is an empty scratch folder. The program runs under a private X server
and a private D-Bus session, with its home and all its XDG folders in FOLDER:
nothing of the person's own desktop, clipboard or files is touched. Keys and
clicks are made by XTEST. With SHOTS, screenshots are left there.

Needs xvfb-run, dbus-run-session, python-xlib and, for SHOTS, ImageMagick.
"""

import ctypes
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

HERE = Path(__file__).resolve()

sys.path.insert(0, str(HERE.parents[2] / "gtk" / "tools"))
sys.dont_write_bytecode = True
import headless  # noqa: E402

FOLDER = Path(sys.argv[2]).resolve()
headless.enter(FOLDER, 900, CARREL_GTK_DEBUG="1")

from Xlib import X, XK, Xatom, display, error  # noqa: E402
from Xlib.ext import xtest  # noqa: E402
from Xlib.protocol import event  # noqa: E402

BINARY = Path(sys.argv[1]).resolve()
SHOTS = Path(sys.argv[3]).resolve() if len(sys.argv) > 3 else None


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
            self.keys({" ": "space", "/": "slash", ".": "period", "-": "minus"}.get(letter, letter))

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

    def drop(self, window, uri, x=400, y=400):
        """Drop a file on a window, as a file manager does."""
        a = self.x.intern_atom
        me = self.root.create_window(0, 0, 1, 1, 0, X.CopyFromParent)
        chosen, kind = a("XdndSelection"), a("text/uri-list")
        me.set_selection_owner(chosen, X.CurrentTime)

        def tell(name, *data):
            window.send_event(event.ClientMessage(window=window, client_type=a(name), data=(32, [me.id, *data])))
            self.x.sync()

        def answer(until):
            end = time.monotonic() + 5
            while time.monotonic() < end:
                if not self.x.pending_events():
                    time.sleep(0.02)
                    continue
                e = self.x.next_event()
                if e.type == X.SelectionRequest:
                    if e.target == kind:
                        e.requestor.change_property(e.property, kind, 8, f"{uri}\r\n".encode())
                    e.requestor.send_event(event.SelectionNotify(time=e.time, requestor=e.requestor, selection=e.selection,
                                                                 target=e.target, property=e.property if e.target == kind else 0))
                if e.type == X.ClientMessage and e.client_type == a(until):
                    return e.data[1]
            raise AssertionError(f"no {until}")

        copy = a("XdndActionCopy")
        self.move(x, y)
        tell("XdndEnter", 5 << 24, kind, 0, 0)
        tell("XdndPosition", 0, x << 16 | y, X.CurrentTime, copy)
        assert answer("XdndStatus")[1] & 1, "the window would not take the file"
        tell("XdndDrop", 0, X.CurrentTime, 0, 0)
        answer("XdndFinished")
        me.destroy()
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
        # GDK's X11 side says this of every drop made here, in any program.
        wrong = [w for w in headless.complaints(self.log.read_text()) if "gdk_drop_get_actions: assertion 'GDK_IS_DROP" not in w]
        assert not wrong, wrong
        # Every widget, handler and file watch was let go.
        assert self.said("ended with 0 kept") == 1, self.log.read_text()[-300:]

    def stop(self):
        if self.p.poll() is None:
            self.p.terminate()
            self.p.wait(timeout=10)
        self.out.close()


def shot(name):
    if SHOTS:
        subprocess.run(["import", "-window", "root", str(SHOTS / f"{name}.png")], check=True, timeout=20)


def documents():
    folder = FOLDER / "docs"
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir()
    long = "".join(f"## Part {i}\n\nThe reader keeps the place. Needle {i} is here.\n\n" * 3 for i in range(1, 12))
    first = folder / "first.md"
    first.write_text("# First document\n\n[Second](second.md#deep) and [the web](https://example.org/page) and "
                     "[outside](../outside.md) and [gone](nowhere.md)\n\n" + long)
    (folder / "second.md").write_text("# Second\n\n" + "Words.\n\n" * 80 + "## Deep\n\nHere.\n\n" + "More.\n\n" * 80)
    (folder / "typed.md").write_text("# Typed\n\nOpened by name.\n")
    (folder / "blob.md").write_bytes(b"\0\1\2")
    (FOLDER / "outside.md").write_text("# Outside\n\nNot in the folder.\n")
    return folder, first


# Where the links of first.md are, in the first window at its first size.
SECOND, WEB, OUTSIDE, GONE = (400, 195), (506, 195), (612, 195), (705, 195)


def reading(screen, app, folder, first):
    main = app.window("first.md — Carrel")
    app.wait("ready: true")
    time.sleep(0.8)
    shot("1-first")

    # A URL is copied and nothing is opened; the program lives to answer.
    screen.click(*WEB)
    app.wait("Copied https://example.org/page")
    assert screen.clipboard() == "https://example.org/page"
    shot("2-copied")
    screen.click(*GONE)
    app.wait("nowhere.md")

    # A link to another document lands on its heading, and Back returns.
    screen.click(*SECOND)
    app.window("second.md — Carrel")
    app.wait("ready: true", 2)
    time.sleep(0.8)
    shot("3-second")
    screen.keys("Alt_L", "Left")
    app.window("first.md — Carrel")
    app.wait("ready: true", 3)
    time.sleep(0.6)

    # Out of the folder only by leave: Escape stays, Open goes.
    screen.click(*OUTSIDE)
    time.sleep(0.8)
    shot("4-outside")
    screen.keys("Escape")
    time.sleep(0.5)
    assert screen.window("first.md — Carrel") and not screen.window("outside.md — Carrel")
    screen.focus(main)
    screen.click(*OUTSIDE)
    time.sleep(0.8)
    screen.keys("Tab")
    screen.keys("Return")
    app.window("outside.md — Carrel")
    app.wait("ready: true", 4)
    screen.keys("Alt_L", "Left")
    app.window("first.md — Carrel")
    app.wait("ready: true", 5)
    time.sleep(0.6)

    # Find, by the same marks as the terminal's.
    screen.keys("Control_L", "f")
    time.sleep(0.4)
    screen.word("needle 5")
    time.sleep(0.8)
    shot("5-find")
    screen.keys("Return")
    screen.keys("Shift_L", "Return")
    screen.keys("Escape")
    time.sleep(0.3)
    screen.keys("slash")
    time.sleep(0.4)
    screen.word("a/b")
    time.sleep(0.4)
    shot("6-slash")
    screen.keys("Escape")

    # The outline moves the page; the drawer goes, returns and is dragged.
    # A document of one heading turned it to the folder, where it stays.
    screen.click(150, 90)
    time.sleep(0.4)
    before = app.said("top=")
    screen.click(60, 700)
    wait_for(lambda: app.said("top=") > before, "the outline to move the page")
    screen.drag(303, 400, 420)
    time.sleep(0.5)
    shot("7-dragged")
    screen.keys("F9")
    time.sleep(0.8)
    shot("8-no-sidebar")
    screen.keys("F9")
    time.sleep(0.6)

    # Lamp and size, both remembered.
    screen.keys("Control_L", "l")
    screen.keys("Control_L", "equal")
    time.sleep(0.8)
    shot("9-dark-larger")
    config = FOLDER / "config" / "carrel"
    said = wait_for(lambda: "".join(f.read_text() for f in config.rglob("*") if f.is_file()), "a config file")
    print("config:", said.split())
    screen.keys("Control_L", "0")
    screen.keys("Control_L", "l")

    # The keys, in a window of their own.
    screen.keys("F1")
    app.window("Keyboard shortcuts")
    time.sleep(0.4)
    shot("10-keys")
    screen.keys("Escape")
    wait_for(lambda: not screen.window("Keyboard shortcuts"), "the shortcuts to close")
    screen.focus(main)

    # Live reload: written in place, then replaced; deleted, then back.
    text = first.read_text()
    n = app.said("Reloaded — the file changed")
    first.write_text(text.replace("First document", "Changed document"))
    app.wait("Reloaded — the file changed", n + 1)
    time.sleep(0.6)
    new = folder / "new.tmp"
    new.write_text(text.replace("First document", "Replaced document"))
    new.replace(first)
    app.wait("Reloaded — the file changed", n + 2)
    time.sleep(0.6)
    shot("11-replaced")
    first.unlink()
    app.wait("was deleted or moved")
    first.write_text(text)
    app.wait("Reloaded — the file changed", n + 3)
    time.sleep(0.6)

    # The context menu has two items and no more. A double click marks a word.
    screen.click(600, 510)
    screen.click(600, 510)
    time.sleep(0.3)
    screen.click(600, 510, 3)
    time.sleep(0.6)
    shot("12-menu")
    screen.keys("Escape")

    # The file dialog: left, then used.
    screen.keys("Control_L", "o")
    app.window("Open a Markdown file")
    time.sleep(0.8)
    shot("13-dialog")
    screen.keys("Escape")
    wait_for(lambda: not screen.window("Open a Markdown file"), "the dialog to close")
    screen.focus(main)
    screen.keys("Control_L", "o")
    app.window("Open a Markdown file")
    time.sleep(0.5)
    # Its working folder, then docs in it, then typed.md: by clicks, because the
    # dialog completes names while they are typed.
    screen.click(60, 137)
    time.sleep(0.8)
    screen.click(200, 191)
    screen.click(200, 191)
    time.sleep(0.8)
    screen.click(200, 191)
    screen.click(200, 191)
    app.window("typed.md — Carrel")
    time.sleep(0.8)
    shot("14-chosen")
    screen.keys("Control_L", "w")


def together(screen, app, folder):
    """Two windows; one closes and the other goes on. Files that will not open say so."""
    app.window("second.md — Carrel")
    app.window("typed.md — Carrel")
    app.wait("ready: true", 2)
    app.wait("Could not open blob.md: this is not text")
    app.wait("Could not open none.md: there is no such file")
    app.window("second.md — Carrel")
    screen.keys("Control_L", "w")
    wait_for(lambda: not screen.window("second.md — Carrel"), "one window to close")
    app.window("typed.md — Carrel")
    n = app.said("Reloaded.")
    screen.keys("Control_L", "r")
    app.wait("Reloaded.", n + 1)
    shot("15-other")
    screen.keys("Control_L", "w")
    for _ in range(2):
        w = wait_for(lambda: screen.window("Carrel"), "an empty window")
        n = app.said("closed at")
        screen.focus(w)
        screen.keys("Control_L", "q")
        app.wait("closed at", n + 1)


LIB = FOLDER / "library"
CONFIG = FOLDER / "config" / "carrel" / "config"


def library():
    shutil.rmtree(LIB, ignore_errors=True)
    for name in ("guides/deep", "plans", "empty"):
        (LIB / name).mkdir(parents=True)
    other = FOLDER / "other"
    shutil.rmtree(other, ignore_errors=True)
    other.mkdir()
    (other / "else.md").write_text("# Else\n")
    (LIB / "README.md").write_text("# The library\n\nIts front page.\n")
    (LIB / "guides/one.md").write_text("# One\n\nA guide.\n")
    (LIB / "guides/deep/two.md").write_text("# Two\n\nDeeper.\n")
    (LIB / "plans/plan.md").write_text("# The plan\n\nIt begins.\n\n" + "## Step\n\n" + "More of it, a line.\n\n" * 150)
    # Neither hides a document: git's ignore file for every folder is not read,
    # and a pipe that calls itself one must not hang the walk.
    (FOLDER / "config" / "git").mkdir(parents=True, exist_ok=True)
    (FOLDER / "config" / "git" / "ignore").write_text("*.md\n")
    os.mkfifo(LIB / ".gitignore")
    shutil.rmtree(FOLDER / "state", ignore_errors=True)
    CONFIG.parent.mkdir(parents=True, exist_ok=True)
    CONFIG.write_text(f"root = {LIB}\nplace = {LIB}\nplace = {other}\nplace = {FOLDER / 'gone'}\n")
    return other


def saved():
    file = FOLDER / "state" / "carrel" / "positions"
    return file.read_text() if file.exists() else ""


def home(screen, app, other):
    """The home page and the drawer, by keys and by the pointer."""
    main = app.window("Carrel")
    app.wait("walked in")
    time.sleep(1)
    shot("20-home")
    # Its big card is where to begin; the page grows out of it, and Back goes
    # home from a document opened there.
    screen.click(700, 400)
    app.window("README.md — Carrel")
    app.wait("ready: true")
    time.sleep(0.8)
    screen.keys("Alt_L", "Left")
    app.window("Carrel")
    time.sleep(0.8)

    # Find by name, open, read on, and come back to where it was left.
    screen.keys("Control_L", "p")
    screen.word("pla")
    time.sleep(0.5)
    shot("21-filter")
    screen.keys("Return")
    app.window("plan.md — Carrel")
    app.wait("ready: true", 2)
    time.sleep(0.6)
    for _ in range(3):
        screen.keys("Next")
        time.sleep(0.3)
    time.sleep(0.4)
    screen.keys("Alt_L", "Home")
    app.window("Carrel")
    wait_for(lambda: "plan.md" in saved(), "the place to be written")
    left = saved()
    time.sleep(0.8)
    shot("22-keep-reading")
    screen.click(700, 420)
    app.window("plan.md — Carrel")
    app.wait("ready: true", 3)
    time.sleep(0.8)
    shot("23-resumed")
    assert app.said("top=0 ") < app.said("top="), "it did not go back to its place"
    screen.keys("Alt_L", "Home")
    app.window("Carrel")
    time.sleep(1)
    print("place:", [w for w in left.splitlines() if "plan.md" in w][0].split("\t")[:4])

    # The filter's Escape clears it; arrows and Return fold and open.
    screen.keys("Control_L", "p")
    screen.keys("Escape")
    time.sleep(0.5)
    screen.keys("Down")
    screen.keys("Left")
    time.sleep(0.5)
    shot("24-folded")
    screen.keys("Right")
    time.sleep(0.5)
    screen.keys("Right")
    screen.keys("Down")
    screen.keys("Down")
    screen.keys("Return")
    time.sleep(1)
    shot("25-by-keys")
    assert not screen.window("Carrel"), "no document was opened from the tree"
    screen.keys("Alt_L", "Home")
    app.window("Carrel")
    time.sleep(0.6)

    # A new file shows up by itself.
    (LIB / "plans" / "fresh.md").write_text("# Fresh\n")
    time.sleep(4)
    shot("26-fresh")

    # Another folder from the list of them, remembered with the terminal's.
    screen.click(150, 136)
    time.sleep(0.6)
    shot("27-places")
    screen.click(150, 185)
    wait_for(lambda: f"root = {other}" in CONFIG.read_text(), "the folder to be remembered")
    time.sleep(0.8)
    shot("28-other")

    # Files and folders dropped on the window.
    screen.drop(main, (LIB / "guides" / "one.md").as_uri())
    app.window("one.md — Carrel")
    time.sleep(0.8)
    screen.drop(main, (LIB / "empty").as_uri())
    app.window("Carrel")
    time.sleep(1)
    shot("29-empty")
    assert f"root = {LIB / 'empty'}" in CONFIG.read_text()
    # A document written there takes the invitation away.
    (LIB / "empty" / "first.md").write_text("# First\n")
    time.sleep(4)
    shot("30-first")
    (LIB / "empty" / "first.md").unlink()

    # The folder dialog.
    screen.keys("Control_L", "Shift_L", "o")
    app.window("Open a folder")
    time.sleep(0.6)
    screen.keys("Escape")
    wait_for(lambda: not screen.window("Open a folder"), "the dialog to close")
    screen.focus(main)

    # Narrow, the drawer lies over the page, and a click beside puts it away.
    main.configure(x=0, y=0, width=560, height=700)
    screen.x.sync()
    time.sleep(0.8)
    shot("31-narrow")
    screen.keys("F9")
    time.sleep(0.6)
    shot("32-drawer-over")
    screen.click(500, 600)
    time.sleep(0.6)
    shot("33-put-away")
    screen.keys("Control_L", "l")
    time.sleep(1.2)
    shot("34-lamp")
    screen.keys("Control_L", "l")
    time.sleep(1.2)
    screen.keys("Control_L", "w")


def dark_far_from_the_lamp(screen):
    """Whether the dark has reached the window's far lower corner."""
    raw = screen.root.get_image(100, 780, 1, 1, X.ZPixmap, 0xffffffff).data
    return sum(raw[:3]) < 300


def still(screen, app, moves):
    """The lamp's light spreads, unless the desktop asks for less motion."""
    app.window("Carrel")
    time.sleep(1.5)
    assert not dark_far_from_the_lamp(screen)
    screen.keys("Control_L", "l")
    time.sleep(0.12)
    assert dark_far_from_the_lamp(screen) != moves, "the light spread as it should not"
    time.sleep(1.5)
    assert dark_far_from_the_lamp(screen)
    screen.keys("Control_L", "l")
    time.sleep(1)
    screen.keys("Control_L", "w")


def hostile(screen, app):
    app.window("hostile.md — Carrel")
    app.wait("ready: true")
    time.sleep(1)
    shot("16-hostile")
    screen.keys("Control_L", "w")


def churn(screen, app, folder, rounds):
    """Two documents by turns, each loaded while the last may still be on its way."""
    app.window("first.md — Carrel")
    app.wait("ready: true")
    sizes = []
    first = folder / "first.md"
    text = first.read_text()
    for i in range(rounds):
        n = app.said("ready: ")
        first.write_text(text + f"\nRound {i}\n")
        screen.keys("Control_L", "r")
        if i % 3 == 0:
            screen.keys("Control_L", "r")
        app.wait("ready: ", n + 1)
        if i % 20 == 19:
            sizes.append(int(Path(f"/proc/{app.p.pid}/statm").read_text().split()[1]) * 4 // 1024)
    print("churn: MiB after each 20 documents:", sizes)
    screen.keys("Control_L", "w")


def run(screen, name, files, drive):
    app = App(screen, name, *files)
    try:
        drive(app)
        app.end()
        print(f"ok {name}", flush=True)
    except BaseException:
        shot(f"failed-{name}")
        print(app.log.read_text()[-4000:], file=sys.stderr)
        raise
    finally:
        app.stop()


def main():
    screen = Screen()
    folder, first = documents()
    run(screen, "reading", [first], lambda app: reading(screen, app, folder, first))
    run(screen, "together", [folder / n for n in ("second.md", "typed.md", "blob.md", "none.md")],
        lambda app: together(screen, app, folder))
    bad = folder / "hostile.md"
    bad.write_text("# Hostile\n\n<script>document.title='ran'</script>\n\n<meta http-equiv=refresh content='0;url=https://example.org'>\n\n"
                   "<img src=x onerror=alert(1)>\n\n![remote](https://example.org/a.png)\n\n![up](../../secret.png)\n\n"
                   "[js](javascript:alert(1)) <iframe src='file:///etc/passwd'></iframe>\n")
    run(screen, "hostile", [bad], lambda app: hostile(screen, app))
    other = library()
    run(screen, "home", [], lambda app: home(screen, app, other))
    settings = FOLDER / "config" / "gtk-4.0" / "settings.ini"
    settings.parent.mkdir(exist_ok=True)
    for wish, moves in (("gtk-interface-reduced-motion=no-preference", True), ("gtk-interface-reduced-motion=reduce", False),
                        ("gtk-enable-animations=0", False)):
        if "reduced-motion" in wish and ctypes.CDLL("libgtk-4.so.1").gtk_get_minor_version() < 22:
            print("skipped:", wish, "came with GTK 4.22")
            continue
        settings.write_text(f"[Settings]\n{wish}\n")
        run(screen, f"motion-{moves}", [], lambda app: still(screen, app, moves))
    settings.unlink()
    CONFIG.unlink()
    run(screen, "churn", [first], lambda app: churn(screen, app, folder, 100))


if __name__ == "__main__":
    main()
