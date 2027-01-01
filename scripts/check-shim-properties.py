#!/usr/bin/env python3
"""Every property the application sets on the window must be public in its .slint.

The window is built by the Slint interpreter, and the shim in
`crates/concat-ui/src/shim_wrappers.rs` reaches properties by name through
`ComponentInstance::set_property` / `get_property`. The interpreter only
answers for public properties: a plain `property` is private, and setting one
fails at run time with `SetPropertyError::NoSuchProperty`, which the shim
turns into a panic. `cargo check` cannot see it, because the .slint is read
at run time, so it has to be a check of its own.

The shim generates an accessor for every property of every component and
global, so a setter merely existing proves nothing - most are never called.
What matters is what the application actually calls, so this check follows
the call sites:

  receiver.set_<name>(  ->  property <name> on the component or global the
                            receiver is named after, set direction
  receiver.get_<name>(  ->  the same, read direction

`app` is the window itself. A receiver that is not named after a component or
global (`playback.set_muted`, a Rust type of its own) is not this check's
business and is skipped.

Rules, from the interpreter's own behaviour:
  set: `in` and `in-out` are settable; `out` and private are not
  get: anything public is readable; private and undeclared are not

A call is only this check's business when the shim generates that exact
accessor for that exact component: `clip.set_key(...)` is a Rust method on a
Rust type, and no amount of reading .slint makes it a property.

Usage: check-shim-properties.py <shim_wrappers.rs> <ui-dir> <rust-src-dir>
Exit status 1 with one line per fault.
"""

import os
import re
import sys

SETTABLE = {"in", "in-out"}
READABLE = {"in", "out", "in-out"}

DECL = re.compile(
    r"^\s*(?:(?P<vis>in-out|in|out|private)\s+)?property\s*<[^>]*>\s*(?P<name>[A-Za-z_][\w-]*)",
    re.M,
)
COMPONENT = re.compile(
    r"^\s*(?:export\s+)?(?:component|global)\s+(?P<name>[A-Za-z_][\w-]*)", re.M
)
CALL = re.compile(
    r"(?P<recv>[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)*)\.(?P<kind>set|get)_(?P<prop>[a-z0-9_]+)\s*\("
)


def strip_comments(text: str) -> str:
    """Remove // and /* */ comments, keeping line structure."""
    out = []
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c == "/" and i + 1 < n and text[i + 1] == "/":
            while i < n and text[i] != "\n":
                i += 1
        elif c == "/" and i + 1 < n and text[i + 1] == "*":
            i += 2
            while i + 1 < n and not (text[i] == "*" and text[i + 1] == "/"):
                if text[i] == "\n":
                    out.append("\n")
                i += 1
            i += 2
        elif c == '"':
            out.append(c)
            i += 1
            while i < n and text[i] != '"':
                if text[i] == "\\" and i + 1 < n:
                    out.append(text[i])
                    i += 1
                out.append(text[i])
                i += 1
            if i < n:
                out.append(text[i])
                i += 1
        else:
            out.append(c)
            i += 1
    return "".join(out)


def body_after(text: str, open_brace: int) -> str:
    depth = 0
    for i in range(open_brace, len(text)):
        if text[i] == "{":
            depth += 1
        elif text[i] == "}":
            depth -= 1
            if depth == 0:
                return text[open_brace + 1 : i]
    return text[open_brace + 1 :]


def declarations(ui_dir: str):
    """component/global name -> {property: visibility}, and where each lives."""
    found, where = {}, {}
    for root, _dirs, files in os.walk(ui_dir):
        for name in sorted(files):
            if not name.endswith(".slint"):
                continue
            path = os.path.join(root, name)
            raw = strip_comments(open(path, encoding="utf-8").read())
            for m in COMPONENT.finditer(raw):
                comp = m.group("name")
                brace = raw.find("{", m.end())
                if brace < 0:
                    continue
                props = {}
                for d in DECL.finditer(body_after(raw, brace)):
                    props[d.group("name")] = d.group("vis") or "private"
                if comp in found:
                    for k, v in props.items():
                        if k in found[comp] and found[comp][k] != v:
                            if v in SETTABLE:
                                found[comp][k] = v
                        else:
                            found[comp][k] = v
                    where[comp].append(path)
                else:
                    found[comp] = props
                    where[comp] = [path]
    return found, where


IMPL = re.compile(r"^impl\s+(?:slint::[A-Za-z_:<>]+ for\s+)?(?P<name>[A-Za-z_]\w*)", re.M)
ACCESSOR = re.compile(r"pub fn (?P<fn>(?:set|get)_(?P<prop>[a-z0-9_]+))\s*\(", re.M)


def shim_accessors(path: str):
    """{(component, property, direction)} the shim generates an accessor for."""
    clean = strip_comments(open(path, encoding="utf-8").read())
    pairs = set()
    for m in IMPL.finditer(clean):
        brace = clean.find("{", m.end())
        if brace < 0:
            continue
        for a in ACCESSOR.finditer(body_after(clean, brace)):
            kind = "set" if a.group("fn").startswith("set_") else "get"
            pairs.add((m.group("name"), a.group("prop").replace("_", "-"), kind))
    return pairs


def main() -> int:
    if len(sys.argv) != 4:
        print(
            "usage: check-shim-properties.py <shim_wrappers.rs> <ui-dir> <rust-src-dir>",
            file=sys.stderr,
        )
        return 2
    shim, ui_dir, src_dir = sys.argv[1], sys.argv[2], sys.argv[3]
    declared, where = declarations(ui_dir)
    generated = shim_accessors(shim)

    # The handles the application holds the window through: every component and
    # global by name, plus `app` for the window itself.
    handles = {name.lower().replace("-", ""): name for name in declared}
    handles["app"] = "App"

    faults, checked, skipped = [], 0, 0
    for root, _dirs, files in os.walk(src_dir):
        for name in sorted(files):
            if not name.endswith(".rs") or name == os.path.basename(shim):
                continue
            path = os.path.join(root, name)
            clean = strip_comments(open(path, encoding="utf-8", errors="replace").read())
            for line_no, text in enumerate(clean.splitlines(), 1):
                if text.lstrip().startswith(("pub fn ", "fn ")):
                    continue
                for m in CALL.finditer(text):
                    recv = m.group("recv").split(".")[-1].lower().replace("-", "")
                    comp = handles.get(recv)
                    if comp is None:
                        skipped += 1
                        continue
                    prop = m.group("prop").replace("_", "-")
                    kind = m.group("kind")
                    if (comp, prop, kind) not in generated:
                        skipped += 1
                        continue
                    checked += 1
                    props = declared.get(comp, {})
                    vis = props.get(prop)
                    site = f"{path}:{line_no}"
                    if vis is None:
                        faults.append(
                            f"{site}: {m.group('recv')}.{kind}_{m.group('prop')} reaches "
                            f"{comp}.{prop}, which no .slint file declares"
                        )
                    elif kind == "set" and vis not in SETTABLE:
                        faults.append(
                            f"{site}: {comp}.{prop} is declared {vis}, and the interpreter "
                            f"refuses to set it; declare it in-out"
                        )
                    elif kind == "get" and vis not in READABLE:
                        faults.append(
                            f"{site}: {comp}.{prop} is declared {vis}, and the interpreter "
                            f"refuses to read it; declare it in-out"
                        )

    for fault in faults:
        print(fault)
    if faults:
        print(f"\n{len(faults)} fault(s) across {checked} properties the application reaches.")
        return 1
    print(
        f"every property the application reaches is public: {checked} reached, "
        f"{len(declared)} components and globals read, {skipped} calls on other types skipped"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
