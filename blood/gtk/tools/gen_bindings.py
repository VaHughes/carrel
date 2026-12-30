#!/usr/bin/env python3
"""Writes the C bindings of the desktop reader from the installed GIR files.

    python3 -I blood/gtk/tools/gen_bindings.py [--gir DIR] [--check]

symbols.txt says what is wanted. Every signature, constant and class offset in
src/raw.blood comes from the GIR, none is typed by hand. With --check nothing
is written, and the exit status says whether the committed file is what this
script would write from the GIR at hand. Offsets are worked out from the GIR
too; layout_check.c has a C compiler confirm them.
"""

import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / "src" / "raw.blood"
CORE = "{http://www.gtk.org/introspection/core/1.0}"
C = "{http://www.gtk.org/introspection/c/1.0}"
GLIB = "{http://www.gtk.org/introspection/glib/1.0}"
FILES = {
    "GLib": "GLib-2.0", "GObject": "GObject-2.0", "Gio": "Gio-2.0", "Gdk": "Gdk-4.0",
    "Gsk": "Gsk-4.0", "Gtk": "Gtk-4.0", "Pango": "Pango-1.0", "Graphene": "Graphene-1.0",
    "WebKit": "WebKit-6.0", "JavaScriptCore": "JavaScriptCore-6.0",
    "WebKitWebProcessExtension": "WebKitWebProcessExtension-6.0",
}
SCALARS = {
    "gboolean": "i32", "gint": "i32", "guint": "u32", "gint32": "i32", "guint32": "u32",
    "gint64": "i64", "guint64": "u64", "gdouble": "f64", "gfloat": "f32", "gsize": "u64",
    "gssize": "i64", "gulong": "u64", "glong": "i64", "GType": "u64", "guint16": "u16",
    "gint16": "i16", "guint8": "u8", "gint8": "i8", "GLib.Quark": "u32",
}
# Structures passed by address whose layout is written out in abi.blood.
FLAT = {
    "Gdk.RGBA": "Rgba", "Graphene.Rect": "Rect", "Graphene.Point": "Point",
    "Graphene.Size": "Size", "Gsk.RoundedRect": "Rounded", "GObject.Value": "Value",
    "GObject.TypeQuery": "TypeQuery",
}
KEYWORDS = {"self", "region", "recur", "match", "move", "mut", "view", "from", "type", "test", "loop",
            "fn", "let", "use", "layer", "service", "defer", "fail", "in", "is", "priv", "pub"}


def fail(why):
    sys.exit(f"gen_bindings: {why}")


class Gir:
    def __init__(self, folder):
        self.spaces = {}
        self.functions = {}
        self.types = set()
        for name, file in FILES.items():
            path = folder / f"{file}.gir"
            if not path.exists():
                fail(f"{path} is not installed")
            space = ET.parse(path).getroot().find(CORE + "namespace")
            self.spaces[name] = space
            self.types |= {e.get(GLIB + "get-type") for e in space}
            for tag in ("function", "method", "constructor"):
                for f in space.iter(CORE + tag):
                    symbol = f.get(C + "identifier")
                    if symbol and not f.get("moved-to"):
                        self.functions[symbol] = (name, f)

    def named(self, space, name):
        """The top-level element `name`, looked at from `space`."""
        if "." in name:
            space, name = name.split(".", 1)
        if space not in self.spaces:
            return space, None
        for e in self.spaces[space]:
            if e.get("name") == name and e.tag != CORE + "function":
                return space, e
        return space, None

    def value(self, space, t):
        """(Blood type, kind) of a <type>, <array> or <callback>."""
        if t.tag == CORE + "array":
            inner = t.find(CORE + "type").get("name")
            if inner in ("utf8", "filename"):
                return "[u64]", "strings"
            word = {"gint": "i32"}.get(inner) or self.value(space, t.find(CORE + "type"))[0]
            return f"[{word}]", "array"
        name = t.get("name")
        if name in ("none", None):
            return "()", "none"
        if name in SCALARS:
            return SCALARS[name], "scalar"
        if name in ("utf8", "filename"):
            return "std.ffi.CStr", "text"
        if name in ("gpointer", "gconstpointer"):
            return "u64", "pointer"
        where, e = self.named(space, name)
        full = f"{where}.{name.split('.')[-1]}"
        if full in SCALARS:
            return SCALARS[full], "scalar"
        if full in FLAT:
            return FLAT[full], "flat"
        if where == "cairo":
            return "Obj", "object"  # cairo has no useful GIR; see cairo.blood
        if e is None:
            fail(f"no type {full}")
        if e.tag == CORE + "alias":
            return self.value(where, e.find(CORE + "type"))
        if e.tag == CORE + "enumeration":
            return "i32", "scalar"
        if e.tag == CORE + "bitfield":
            return "u32", "scalar"
        if e.tag == CORE + "callback":
            if full == "GObject.Callback":
                return "u64", "pointer"
            return f"std.ffi.CFn<{self.callback(where, e)}>", "callback"
        if e.tag in (CORE + "class", CORE + "interface", CORE + "record", CORE + "union"):
            return "Obj", "object"
        fail(f"{full} is a {e.tag}")

    def callback(self, space, e):
        params = [self.param(space, p, inside=True)[1] for p in e.findall(f"{CORE}parameters/{CORE}parameter")]
        return f"fn({', '.join(params)}) -> {self.result(space, e)}"

    def result(self, space, f):
        r = f.find(CORE + "return-value")
        word, kind = self.value(space, next(iter(x for x in r if x.tag in (CORE + "type", CORE + "array"))))
        # A string or an object may always be missing: NULL would stop the
        # program at the border, and the GIR forgets to say so now and then.
        if kind == "text" or (kind == "object" and "1" in (r.get("nullable"), f.get("throws"))):
            return f"Option<{word}>"
        # C gives the address of a structure, not the structure.
        return "u64" if kind == "flat" else word

    def param(self, space, p, inside=False):
        name = p.get("name")
        if name in KEYWORDS:
            name += "_"
        t = next(iter(x for x in p if x.tag in (CORE + "type", CORE + "array")))
        word, kind = self.value(space, t)
        null = p.get("nullable") == "1" or p.get("allow-none") == "1"
        if p.get("direction") in ("out", "inout"):
            if kind in ("object", "text", "pointer"):
                word = "u64"
            return name, f"mut {word}" if inside else f"mut {name}: {word}"
        if kind in ("strings", "array"):
            shown = f"Option<{word}>" if null else word
            return name, shown if inside else f"@ptr {name}: {shown}"
        if null and kind in ("text", "object", "flat"):
            word = f"Option<{word}>"
        return name, word if inside else f"{name}: {word}"

    def declare(self, symbol, changed=()):
        if symbol in self.types:
            return f"    fn {symbol}() -> u64 = \"{symbol}\""
        if symbol not in self.functions:
            fail(f"no function {symbol}")
        space, f = self.functions[symbol]
        params = []
        for p in f.findall(f"{CORE}parameters/*"):
            name, shown = self.param(space, p)
            params.append(f"mut {shown}" if name in changed else shown)
        if any(p.find(CORE + "varargs") is not None for p in f.findall(f"{CORE}parameters/*")):
            fail(f"{symbol} is variadic")
        if f.get("throws") == "1":
            params.append("mut error: u64")
        result = self.result(space, f)
        arrow = "" if result == "()" else f" -> {result}"
        r = f.find(CORE + "return-value")
        note = "  // yours to free" if r.get("transfer-ownership") == "full" and result != "()" else ""
        return f"    fn {symbol}({', '.join(params)}){arrow} = \"{symbol}\"{note}"

    def constant(self, what):
        space, rest = what.split(".", 1)
        blood = re.sub(r"(?<=[a-z])(?=[A-Z])", "_", rest).replace(".", "_").upper()
        if "." not in rest:
            _, e = self.named(space, rest)
            if e is None:
                fail(f"no constant {what}")
            word = SCALARS[e.find(CORE + "type").get("name")]
            return f"pub const {blood}: {'u32' if word == 'i32' else word} = {e.get('value')}"
        enum, member = rest.split(".")
        _, e = self.named(space, enum)
        for m in [] if e is None else e.findall(CORE + "member"):
            if m.get("name") == member:
                word = "u32" if e.tag == CORE + "bitfield" else "i32"
                return f"pub const {blood}: {word} = {m.get('value')}"
        fail(f"no constant {what}")

    def size(self, space, name):
        """(size, offsets by field) of a class structure, 64-bit."""
        space, e = self.named(space, name)
        at, fields = 0, {}
        for f in e.findall(CORE + "field"):
            one = 8
            array = f.find(CORE + "array")
            t = f.find(CORE + "type")
            if array is not None:
                one = 8 * int(array.get("fixed-size"))
            elif t is not None and not (t.get(C + "type") or "").endswith("*"):
                word = SCALARS.get(t.get("name"))
                if word in ("i32", "u32"):
                    one = 4
                elif word is None and t.get("name") not in ("gpointer",):
                    one = self.size(space, t.get("name"))[0]
            at = (at + min(one, 8) - 1) // min(one, 8) * min(one, 8)
            fields[f.get("name")] = at
            at += one
        return (at + 7) // 8 * 8, fields

    def slot(self, what):
        space, record, field = what.split(".")
        _, fields = self.size(space, record)
        if field not in fields:
            fail(f"no field {what}")
        shown = re.sub(r"(?<=[a-z])(?=[A-Z])", "_", record).upper()
        return f"pub const {shown}_{field.upper()}: u64 = {fields[field]}"


def main():
    args = sys.argv[1:]
    folder = Path(args[args.index("--gir") + 1]) if "--gir" in args else Path("/usr/share/gir-1.0")
    gir = Gir(folder)
    functions, constants = [], []
    for line in (HERE / "symbols.txt").read_text().splitlines():
        line = line.split("#")[0].strip()
        if not line:
            continue
        if line.startswith("["):
            functions.append(f"\n    // {line[1:-1]}")
        elif line.startswith("const "):
            constants.append(gir.constant(line[6:]))
        elif line.startswith("slot "):
            constants.append(gir.slot(line[5:]))
        else:
            symbol, *changed = line.split()
            functions.append(gir.declare(symbol, changed))
    text = "\n".join([
        "/// The C functions the desktop reader calls. Written by",
        "/// tools/gen_bindings.py from tools/symbols.txt and the GIR files of GLib,",
        "/// GTK 4 and WebKitGTK 6: do not edit.",
        "///",
        "/// An `Obj` can only be made in this package, so no other can call these",
        "/// with an address of its own.",
        "namespace gtk",
        "",
        "pub shareable extern service C {" + "\n".join(functions)[0:],
        "}",
        "",
        *constants,
        "",
    ])
    if "--check" in args:
        sys.exit(0 if OUT.exists() and OUT.read_text() == text else "raw.blood is out of date")
    OUT.write_text(text)


main()
