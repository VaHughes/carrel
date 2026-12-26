"""The real window under X: links, Back, closing beside another window, and home."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from Xlib import X, XK, display, error
from Xlib.ext import xtest


def wait_for(predicate, description):
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        if value := predicate():
            return value
        time.sleep(0.025)
    raise AssertionError(description)


def environment(folder):
    return dict(os.environ, CARREL_GTK_DEBUG="1", XDG_STATE_HOME=str(folder / "state"),
                XDG_CACHE_HOME=str(folder / "cache"), XDG_CONFIG_HOME=str(folder / "config"))


class Screen:
    def __init__(self):
        self.x = display.Display()
        self.root = self.x.screen().root
        self.title = self.x.intern_atom("_NET_WM_NAME")

    def window(self, title):
        for child in self.root.query_tree().children:
            try:
                prop = child.get_full_property(self.title, X.AnyPropertyType)
                if prop and prop.value.decode() == title:
                    return child
            except error.BadWindow:
                continue
        return None

    def focus(self, window):
        window.set_input_focus(X.RevertToParent, X.CurrentTime)
        self.x.sync()

    def keys(self, *names):
        codes = [self.x.keysym_to_keycode(XK.string_to_keysym(name)) for name in names]
        for code in codes:
            xtest.fake_input(self.x, X.KeyPress, code)
        for code in reversed(codes):
            xtest.fake_input(self.x, X.KeyRelease, code)
        self.x.sync()


def home_page(binary, folder):
    """Start with no file: find a document by its path, read it, go home."""
    library = folder / "library"
    (library / "guides" / "deep").mkdir(parents=True)
    (library / "README.md").write_text("# Start here\n")
    (library / "guides" / "deep" / "tour.md").write_text("# Tour\n\n" + "Words.\n\n" * 200)
    config = folder / "config" / "carrel"
    config.mkdir(parents=True)
    (config / "config").write_text(f"theme = dusk\nroot = {library}\n")
    state = folder / "state" / "carrel"
    screen = Screen()
    log = folder / "home.log"

    def ready_count():
        return log.read_text().count('ready: Ok("true")')

    with log.open("w") as output:
        app = subprocess.Popen([binary], env=environment(folder), stderr=output)
        try:
            home = wait_for(lambda: screen.window("Carrel"), "the home page")
            screen.focus(home)

            def filtered(*words):
                """Type in the filter until the folder is read and it answers."""
                def attempt():
                    screen.keys("Control_L", "p")
                    screen.keys("Control_L", "a")
                    for word in words:
                        for letter in word:
                            screen.keys(letter)
                        screen.keys("space")
                    screen.keys("Return")
                    time.sleep(0.4)
                    return screen.window("tour.md — Carrel")
                return attempt

            wait_for(filtered("tour", "guides"), "opening a document from the filter")
            wait_for(lambda: ready_count() == 1, "indexing it")
            wait_for(lambda: "guides/deep/tour.md" in (state / "viewed").read_text()
                     if (state / "viewed").exists() else False, "noting it as viewed")
            screen.keys("Alt_L", "Home")
            wait_for(lambda: screen.window("Carrel"), "going home")
            # An agent goes on writing the file: that is no reason to leave home.
            tour = library / "guides" / "deep" / "tour.md"
            tour.write_text(tour.read_text() + "More.\n")
            screen.keys("F5")
            time.sleep(1)
            assert screen.window("Carrel") and ready_count() == 1, "the file pulled us off home"
            screen.keys("Control_L", "l")
            wait_for(lambda: "gtk.lamp" in (config / "config").read_text(), "remembering the lamp")
            kept = (config / "config").read_text()
            assert "theme = dusk" in kept and f"root = {library}" in kept, kept
            # Home again and again, and Back from a document opened at home.
            wait_for(filtered("tour"), "opening it again")
            screen.keys("Alt_L", "Left")
            wait_for(lambda: screen.window("Carrel"), "Back going home")
            screen.keys("Control_L", "w")
            assert app.wait(timeout=15) == 0
            # A bare X server has no accessibility bus, and GTK says so.
            wrong = [line for line in log.read_text().splitlines()
                     if ("panicked" in line or "CRITICAL" in line or "parser error" in line)
                     and "org.a11y" not in line]
            assert not wrong, wrong
        except BaseException:
            print(log.read_text(), file=sys.stderr)
            raise
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=10)
            screen.x.close()


def exercise(binary, folder):
    a = folder / "a.md"
    b = folder / "b.md"
    other = folder / "other.md"
    a.write_text("# Home\n\n[Next](b.md)\n\n" + "Reading text.\n\n" * 120)
    b.write_text("# Next document\n")
    other.write_text("# Other window\n")
    screen = Screen()
    keys = screen.keys
    log = folder / "reader.log"

    def window(name):
        return screen.window(f"{name} — Carrel")

    def ready_count():
        return log.read_text().count('ready: Ok("true")')

    with log.open("w") as output:
        app = subprocess.Popen([binary, a, other], env=environment(folder), stderr=output)
        try:
            first = wait_for(lambda: window("a.md"), "opening the first document")
            wait_for(lambda: ready_count() >= 2, "indexing both documents")
            screen.focus(first)
            keys("Tab")
            keys("Return")
            wait_for(lambda: window("b.md") and ready_count() >= 3, "following a link")
            missing = a.with_suffix(".moved")
            a.rename(missing)
            keys("Alt_L", "Left")
            # Wait for the failed open before restoring its destination.
            wait_for(lambda: "no such file" in log.read_text(), "reporting a missing Back destination")
            missing.rename(a)
            keys("Alt_L", "Left")
            wait_for(lambda: window("a.md") and ready_count() >= 4, "retrying Back")
            keys("Control_L", "w")
            wait_for(lambda: not window("a.md"), "closing the first window")
            count = ready_count()
            a.write_text("Edited after close.\n")
            other.write_text("# Updated window\n")
            wait_for(lambda: ready_count() > count, "live reload in the surviving window")
            # Allow both monitors' debounce and a second local page load.
            time.sleep(1)
            assert ready_count() == count + 1, "the closed window also reloaded"
            remaining = wait_for(lambda: window("other.md"), "finding the surviving window")
            screen.focus(remaining)
            keys("Control_L", "w")
            assert app.wait(timeout=15) == 0
        except BaseException:
            print(log.read_text(), file=sys.stderr)
            raise
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=10)
            screen.x.close()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temporary:
        binary = Path(sys.argv[1]).resolve()
        for part in (exercise, home_page):
            folder = Path(temporary) / part.__name__
            folder.mkdir()
            part(binary, folder)
