"""A display, a D-Bus session and a home that are nobody's.

A tool that opens windows calls `enter` first. That starts the tool again
inside xvfb-run and dbus-run-session, with a new environment whose home and
XDG folders all lie in a scratch folder, so that nothing of the person's
desktop, clipboard or files is touched. A core limit of 1 keeps a crash from
being dumped and announced.
"""

import os
from pathlib import Path
import socket
import subprocess
import sys
import time

MARK = "BLOOD_GTK_HEADLESS"


def answered():
    """Wait for the X server: xvfb-run gives it three seconds, and a busy
    machine may take longer."""
    path = "/tmp/.X11-unix/X" + os.environ["DISPLAY"].lstrip(":").split(".")[0]
    end = time.monotonic() + 60
    while True:
        try:
            with socket.socket(socket.AF_UNIX) as s:
                s.connect(path)
            return
        except OSError:
            if time.monotonic() > end:
                raise
            time.sleep(0.1)


def enter(folder, seconds, **more):
    """Return inside the private session; outside it, run it and exit."""
    if MARK in os.environ:
        answered()
        return
    folder = Path(folder).resolve()
    env = {"PATH": "/usr/bin", "LANG": "C.UTF-8", "HOME": str(folder / "home"), MARK: "1",
           "GDK_BACKEND": "x11", "GSK_RENDERER": "cairo", "LIBGL_ALWAYS_SOFTWARE": "1", "GTK_A11Y": "none",
           "GSETTINGS_BACKEND": "memory", "GDK_DEBUG": "no-portals", "NO_AT_BRIDGE": "1", "GIO_USE_VFS": "local"}
    for name, sub in (("CONFIG_HOME", "config"), ("STATE_HOME", "state"), ("CACHE_HOME", "cache"),
                      ("DATA_HOME", "data"), ("RUNTIME_DIR", "run")):
        env["XDG_" + name] = str(folder / sub)
        (folder / sub).mkdir(parents=True, exist_ok=True)
    (folder / "home").mkdir(exist_ok=True)
    (folder / "run").chmod(0o700)
    # What a sanitizer build is told, such as ASAN_OPTIONS=detect_leaks=0.
    env.update({n: v for n, v in os.environ.items() if n.startswith(("ASAN_", "LSAN_"))})
    env.update(more)
    sys.exit(subprocess.call(["prlimit", "--core=1:1", "timeout", "-k", "5", str(seconds), "dbus-run-session", "--",
                              "xvfb-run", "-a", "-s", "-screen 0 1280x900x24", sys.executable, "-I", *sys.argv],
                             env=env))


def complaints(log):
    """The lines in which GTK, WebKit or Blood said something was wrong. The
    private session has no accessibility bus, which WebKit's web process (2 in
    its own sandbox) mentions, when it starts and at times when it ends. And
    GDK 4.24 warns of itself when a menu opens on X11: any GTK program with a
    context menu shows it."""
    return [line for line in log.splitlines()
            if any(w in line for w in ("CRITICAL", "WARNING", "blood failure", "blood trap", "Sanitizer")) and "a11y" not in line
            and "gdk_frame_timings_submitted() called on submitted frame" not in line
            and not ("(process:2): GLib-GIO-CRITICAL" in line and line.endswith("The connection is closed"))]
