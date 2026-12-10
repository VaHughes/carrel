"""Keyboard navigation, Back recovery, and close with another real window open."""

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


def exercise(binary, folder):
    a = folder / "a.md"
    b = folder / "b.md"
    other = folder / "other.md"
    a.write_text("# Home\n\n[Next](b.md)\n\n" + "Reading text.\n\n" * 120)
    b.write_text("# Next document\n")
    other.write_text("# Other window\n")
    env = dict(os.environ, CARREL_GTK_DEBUG="1", XDG_STATE_HOME=str(folder / "state"),
               XDG_CACHE_HOME=str(folder / "cache"), XDG_CONFIG_HOME=str(folder / "config"))
    screen = display.Display()
    root = screen.screen().root
    title = screen.intern_atom("_NET_WM_NAME")
    log = folder / "reader.log"

    def window(name):
        for child in root.query_tree().children:
            try:
                prop = child.get_full_property(title, X.AnyPropertyType)
                if prop and prop.value.decode() == f"{name} — Carrel":
                    return child
            except error.BadWindow:
                continue
        return None

    def keys(*names):
        codes = [screen.keysym_to_keycode(XK.string_to_keysym(name)) for name in names]
        for code in codes:
            xtest.fake_input(screen, X.KeyPress, code)
        for code in reversed(codes):
            xtest.fake_input(screen, X.KeyRelease, code)
        screen.sync()

    def ready_count():
        return log.read_text().count('ready: Ok("true")')

    with log.open("w") as output:
        app = subprocess.Popen([binary, a, other], env=env, stderr=output)
        try:
            first = wait_for(lambda: window("a.md"), "opening the first document")
            wait_for(lambda: ready_count() >= 2, "indexing both documents")
            first.set_input_focus(X.RevertToParent, X.CurrentTime)
            screen.sync()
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
            remaining.set_input_focus(X.RevertToParent, X.CurrentTime)
            screen.sync()
            keys("Control_L", "w")
            assert app.wait(timeout=15) == 0
        except BaseException:
            print(log.read_text(), file=sys.stderr)
            raise
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=10)
            screen.close()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temporary:
        exercise(Path(sys.argv[1]).resolve(), Path(temporary))
