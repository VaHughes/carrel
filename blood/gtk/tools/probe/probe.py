#!/usr/bin/env python3
"""Tries the bindings on a real GTK and WebKit, on a display of its own.

    python3 -I blood/gtk/tools/probe/probe.py FOLDER [ROUNDS]

FOLDER is a scratch folder. Builds program/ and page/, its side of the page, there (blood must be on PATH), and
checks what a page can reach, what is left of ROUNDS windows, that a window
that has gone cannot be used, and the clipboard and timers.
"""

import http.server
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import threading
import time

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
sys.dont_write_bytecode = True
import headless  # noqa: E402

WORK = Path(sys.argv[1]).resolve()
ROUNDS = sys.argv[2] if len(sys.argv) > 2 else "150"
PROGRAM = WORK / "probe"
LIBRARY = WORK / "library"


def build():
    ws = WORK / "ws"
    shutil.rmtree(ws, ignore_errors=True)
    ws.mkdir(parents=True)
    shutil.copytree(HERE.parents[1] / "src", ws / "gtk" / "src", ignore=shutil.ignore_patterns("*_tests.blood"))
    shutil.copy(HERE.parents[1] / "package.blood", ws / "gtk")
    shutil.copytree(HERE / "program", ws / "probe")
    shutil.copytree(HERE / "page", ws / "page")
    (ws / "workspace.blood").write_text('Workspace { members: ["gtk", "probe", "page"] }\n')
    subprocess.run(["blood", "check"], cwd=ws, check=True, timeout=300)
    subprocess.run(["blood", "build", "probe.main", "--dev", "-o", str(PROGRAM), *os.environ.get("PROBE_BUILD", "").split()],
                   cwd=ws, check=True, timeout=600)
    LIBRARY.mkdir(exist_ok=True)
    subprocess.run(["blood", "build", "probe_page", "--dev", "--emit", "cdylib", "-o", str(LIBRARY / "libprobe_page.so")],
                   cwd=ws, check=True, timeout=600)


def start(*args):
    p = subprocess.Popen([PROGRAM, LIBRARY, *args], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
    return p


def run(*args):
    p = start(*args)
    out, _ = p.communicate(timeout=200)
    print(out)
    return p.returncode, out


def security():
    seen = []

    class Server(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            # Some machines run a scanner that calls every new local port. It
            # is not WebKit, and says so; all else counts.
            if self.headers.get("User-Agent") != "Go-http-client/1.1":
                seen.append(self.path)
            self.send_response(200)
            self.end_headers()

        def log_message(self, *_):
            pass

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Server)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    code, out = run("security", f"http://127.0.0.1:{server.server_port}")
    server.shutdown()
    assert code == 0 and not headless.complaints(out), headless.complaints(out)
    assert "settings scripts=true markup=false inspector=false" in out
    # The control, which has no content policy, reached the server. So did
    # `fetch` in the program's own world: WebKit holds that world to no content
    # policy, only to keeping the answer from it. A page has no such way.
    assert seen == ["/fetch", "/control"], seen
    # No script of the page ran, before or in the control.
    assert "ran" not in re.sub(r"\btransfer\b", "", out).replace("at ", "").split(), out
    # Nothing moved the view from the page it was given.
    for at in re.findall(r"  at (.*)", out):
        assert re.fullmatch(r"file:///nowhere/page\.md\?page=[123](#.*)?", at), at
    assert 'carrel-link-4' in out and "Fragment" in out
    assert "fetched" not in out and out.count('name: refused') == 2, out
    assert "é and more" in out and "4294967295" in out and "was not handled" in out
    print("security: the server saw", seen)


def churn():
    p = start("churn", ROUNDS)
    sizes, lines = [], []
    for line in p.stdout:
        lines.append(line)
        if line.startswith("round "):
            status = Path(f"/proc/{p.pid}/status").read_text()
            kb = int(re.search(r"VmRSS:\s+(\d+)", status)[1])
            threads = int(re.search(r"Threads:\s+(\d+)", status)[1])
            fds = len(list(Path(f"/proc/{p.pid}/fd").iterdir()))
            sizes.append(kb)
            print(line.strip(), f"rss={kb // 1024} MiB threads={threads} fds={fds}", flush=True)
    assert p.wait(timeout=30) == 0, "".join(lines[-20:])
    out = "".join(lines)
    assert not headless.complaints(out), headless.complaints(out)
    made, gone = map(int, re.search(r"made (\d+) gone (\d+)", out).groups())
    assert made == gone, f"{made - gone} objects of {made} were never let go"
    assert "left 0" in out
    print(f"churn: all {made} objects gone")


def main():
    if headless.MARK not in os.environ:
        build()
    headless.enter(WORK, 900)
    security()
    code, out = run("stale")
    assert "has false" in out and "not reached" not in out and code not in (0, -11), (code, out)
    print("stale: stopped with", code)
    code, out = run("answers")
    assert code == 0 and "two" in out and "🦀" in out and "2 " in out and "\n3 " not in out, out
    churn()
    print("ok")


main()
