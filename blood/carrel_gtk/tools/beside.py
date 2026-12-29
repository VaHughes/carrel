#!/usr/bin/env python3
"""Drives two builds of the desktop reader alike and compares what they show.

    python3 -I blood/carrel_gtk/tools/beside.py RUST BLOOD FOLDER [FILE...] -- STEP...

FOLDER is a scratch folder whose `start` is copied fresh for each build, to the
same place, so that every path on screen is the same: put documents in it, and
`config/carrel/config` or `state/carrel` as wished. `@` in a file or a step is
that place. The steps:

    key:Control_L+f   type:words   click:X,Y   drag:X,Y,TO   drop:@/a.md
    size:W,H   wait:SECONDS   sh:COMMAND   shot:NAME

Pictures go to FOLDER/rust and FOLDER/blood; the files each wrote to
FOLDER/wrote-rust and FOLDER/wrote-blood. Everything runs on a display of its
own: see gtk/tools/headless.py.
"""

import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

HERE = Path(__file__).resolve()
sys.dont_write_bytecode = True


def both():
    rust, blood, folder = sys.argv[1:4]
    folder = Path(folder).resolve()
    for name, binary in (("rust", rust), ("blood", blood)):
        for old in (folder / "at", folder / name, folder / f"wrote-{name}"):
            shutil.rmtree(old, ignore_errors=True)
        (folder / name).mkdir()
        shutil.copytree(folder / "start", folder / "at", symlinks=True)
        out = subprocess.run([sys.executable, "-I", HERE, "--one", binary, folder / "at", folder / name, *sys.argv[4:]],
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=600)
        (folder / f"{name}.log").write_text(out.stdout)
        assert out.returncode == 0, out.stdout[-3000:]
        for part in ("config/carrel", "state/carrel"):
            if (folder / "at" / part).exists():
                shutil.copytree(folder / "at" / part, folder / f"wrote-{name}" / part)
    for picture in sorted((folder / "rust").glob("*.png")):
        out = subprocess.run(["magick", "compare", "-metric", "AE", picture, folder / "blood" / picture.name, "null:"],
                             stderr=subprocess.PIPE, text=True)
        print(f"{picture.stem}: a difference of {out.stderr.split()[0]} whole pixels")


def one():
    binary, folder, shots, *rest = sys.argv[2:]
    split = rest.index("--")
    files, steps = rest[:split], rest[split + 1:]
    # The import starts this again in the private session, by these arguments.
    keep = sys.argv
    if "BLOOD_GTK_HEADLESS" in os.environ:
        sys.argv = [keep[0], binary, folder, shots]
    else:
        sys.argv = [keep[0], "--one", folder, *keep[2:]]
        sys.path.insert(0, str(HERE.parents[2] / "gtk" / "tools"))
        import headless
        sys.argv = keep
        headless.enter(folder, 500, CARREL_GTK_DEBUG="1")
    sys.path.insert(0, str(HERE.parent))
    import window

    screen = window.Screen()
    app = window.App(screen, "log", *(f.replace("@", folder) for f in files))

    def first():
        return next((w for all_ in screen.windows().values() for w in all_), None)

    window.wait_for(first, "a window")
    time.sleep(1.2)
    main = first()
    screen.focus(main)
    try:
        for step in steps:
            what, _, say = step.replace("@", folder).partition(":")
            numbers = [int(n) for n in say.split(",")] if what in ("click", "drag", "size") else []
            match what:
                case "key":
                    screen.keys(*say.split("+"))
                case "type":
                    screen.word(say)
                case "click":
                    screen.click(*numbers)
                case "drag":
                    screen.drag(*numbers)
                case "drop":
                    screen.drop(main, Path(say).as_uri())
                case "size":
                    main.configure(x=0, y=0, width=numbers[0], height=numbers[1])
                    screen.x.sync()
                    time.sleep(0.6)
                case "wait":
                    time.sleep(float(say))
                case "sh":
                    subprocess.run(say, shell=True, check=True, timeout=60)
                case "shot":
                    window.shot(say)
                case _:
                    raise SystemExit(f"no step {what}")
    finally:
        print(app.log.read_text())
        app.stop()


if sys.argv[1] == "--one":
    one()
else:
    both()
