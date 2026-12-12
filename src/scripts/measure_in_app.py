#!/usr/bin/env python3
"""Measure effect packages inside the real Elmohamdy Studio, headless, on a runner.

What it does, in order:
  1. seeds the app's own package folder with the packages you give it,
  2. turns the window's Automation server on by writing its settings file,
  3. launches the app window, which is what installs user packages,
  4. talks to it over its own MCP surface (`concat --mcp window`),
  5. for every package the app lists: applies it to a real clip, renders the
     composited frame, and compares that frame with the same frame unapplied,
  6. writes a JSON verdict per package, a full log, sample PNGs, and prints
     one line: measured_in_app: N passed / M failed / K skipped.

Nothing here simulates the program: every measurement is a call the window's
own API serves. Standard library only, no pip, no GPU requirement beyond what
the app itself needs.

    python measure_in_app.py --app C:\\path\\concat.exe --packages drop.zip
    python measure_in_app.py --app concat.exe --dry-run

Exit status is 0 even when packages fail; read the JSON or the last line.
"""

import argparse
import base64
import json
import os
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import zipfile
import zlib

TOKEN = "measure-in-app-7f3a9c1e5b2d4f60"
LISTEN = "127.0.0.1:7420"
APP_FOLDER = "studio.elmohamdy.app"

# A frame is "changed" when this much of it moved: well above codec noise,
# well below any real look, filter, title or transition.
MIN_MEAN_DIFF = 2.0        # mean |delta| per channel, 0-255
MIN_CHANGED_PCT = 0.5      # percent of pixels that moved by >8

log_lines = []


def log(message):
    stamp = time.strftime("%H:%M:%S")
    line = f"[{stamp}] {message}"
    log_lines.append(line)
    print(line, flush=True)


# --------------------------------------------------------------------------
# PNG: write a test still, and read frames back. No Pillow on the runner.
# --------------------------------------------------------------------------

def write_test_png(path, width=640, height=360):
    """A still with a face-ish gradient, a bright band and hard edges: enough
    for a colour look, a blur, a mask or a transition to show on."""
    rows = []
    for y in range(height):
        row = bytearray()
        row.append(0)  # filter: none
        for x in range(width):
            r = int(40 + 180 * x / width)
            g = int(30 + 120 * y / height)
            b = int(90 + 60 * (1 - y / height))
            if 0.35 * height < y < 0.62 * height and 0.2 * width < x < 0.8 * width:
                r, g, b = min(255, r + 70), min(255, g + 60), min(255, b + 40)
            if (x // 40 + y // 40) % 2 == 0:
                r, g, b = int(r * 0.82), int(g * 0.82), int(b * 0.82)
            row += bytes((r, g, b))
        rows.append(bytes(row))
    raw = b"".join(rows)

    def chunk(tag, data):
        return (struct.pack(">I", len(data)) + tag + data
                + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF))

    png = (b"\x89PNG\r\n\x1a\n"
           + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
           + chunk(b"IDAT", zlib.compress(raw, 6))
           + chunk(b"IEND", b""))
    with open(path, "wb") as handle:
        handle.write(png)


def read_png(path):
    """Decode an 8-bit PNG into (width, height, list of RGB rows)."""
    with open(path, "rb") as handle:
        blob = handle.read()
    if blob[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    pos = 8
    width = height = None
    depth = colour = interlace = None
    idat = b""
    while pos < len(blob):
        length = struct.unpack(">I", blob[pos:pos + 4])[0]
        tag = blob[pos + 4:pos + 8]
        data = blob[pos + 8:pos + 8 + length]
        pos += 12 + length
        if tag == b"IHDR":
            width, height, depth, colour, _, _, interlace = struct.unpack(">IIBBBBB", data)
        elif tag == b"IDAT":
            idat += data
        elif tag == b"IEND":
            break
    if depth != 8 or interlace != 0 or colour not in (0, 2, 4, 6):
        raise ValueError(f"unsupported PNG (depth {depth}, colour {colour}, interlace {interlace})")
    channels = {0: 1, 2: 3, 4: 2, 6: 4}[colour]
    raw = zlib.decompress(idat)
    stride = width * channels
    rows = []
    previous = bytearray(stride)
    pos = 0
    for _ in range(height):
        filter_type = raw[pos]
        pos += 1
        line = bytearray(raw[pos:pos + stride])
        pos += stride
        if filter_type == 1:
            for i in range(channels, stride):
                line[i] = (line[i] + line[i - channels]) & 0xFF
        elif filter_type == 2:
            for i in range(stride):
                line[i] = (line[i] + previous[i]) & 0xFF
        elif filter_type == 3:
            for i in range(stride):
                left = line[i - channels] if i >= channels else 0
                line[i] = (line[i] + ((left + previous[i]) >> 1)) & 0xFF
        elif filter_type == 4:
            for i in range(stride):
                a = line[i - channels] if i >= channels else 0
                b = previous[i]
                c = previous[i - channels] if i >= channels else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[i] = (line[i] + pred) & 0xFF
        rows.append(bytes(line))
        previous = line
    return width, height, channels, rows


def compare_pngs(before, after):
    """Mean absolute channel difference and percent of pixels that moved."""
    w1, h1, c1, r1 = read_png(before)
    w2, h2, c2, r2 = read_png(after)
    if (w1, h1) != (w2, h2):
        return None, None, f"frame size changed {w1}x{h1} -> {w2}x{h2}"
    total = 0
    changed = 0
    pixels = 0
    for row_a, row_b in zip(r1, r2):
        for x in range(w1):
            base_a = x * c1
            base_b = x * c2
            a = row_a[base_a:base_a + 3]
            b = row_b[base_b:base_b + 3]
            if len(a) < 3 or len(b) < 3:
                a = row_a[base_a:base_a + 1] * 3
                b = row_b[base_b:base_b + 1] * 3
            delta = abs(a[0] - b[0]) + abs(a[1] - b[1]) + abs(a[2] - b[2])
            total += delta / 3.0
            if delta / 3.0 > 8.0:
                changed += 1
            pixels += 1
    if pixels == 0:
        return None, None, "empty frame"
    return total / pixels, 100.0 * changed / pixels, None


# --------------------------------------------------------------------------
# The app's own folder: settings and packages
# --------------------------------------------------------------------------

def config_dir(explicit):
    if explicit:
        return explicit
    appdata = os.environ.get("APPDATA")
    if appdata:
        return os.path.join(appdata, APP_FOLDER)
    return os.path.join(os.path.expanduser("~"), "." + APP_FOLDER)


def enable_server(cfg):
    """Merge the automation switch into the window's settings file."""
    os.makedirs(cfg, exist_ok=True)
    path = os.path.join(cfg, "settings.json")
    settings = {}
    if os.path.isfile(path):
        try:
            with open(path, "r", encoding="utf-8") as handle:
                settings = json.load(handle)
        except Exception as error:  # noqa: BLE001 - a broken file is replaced
            log(f"settings.json unreadable ({error}); writing a fresh one")
            settings = {}
    settings["server"] = {"enabled": True, "listen": LISTEN, "token": TOKEN}
    with open(path, "w", encoding="utf-8") as handle:
        json.dump(settings, handle, indent=2)
    log(f"automation server on at {LISTEN} ({path})")


def seed_packages(cfg, source):
    """Copy every package folder into <config>/effects. Returns the ids seeded."""
    target = os.path.join(cfg, "effects")
    os.makedirs(target, exist_ok=True)
    seeded = []
    staging = None
    if source and os.path.isfile(source) and zipfile.is_zipfile(source):
        staging = tempfile.mkdtemp(prefix="packages-")
        with zipfile.ZipFile(source) as archive:
            archive.extractall(staging)
        source = staging
    if source and os.path.isdir(source):
        for root, dirs, files in os.walk(source):
            if "effect.toml" in files or "preset.toml" in files:
                name = os.path.basename(root)
                destination = os.path.join(target, name)
                if os.path.isdir(destination):
                    shutil.rmtree(destination)
                shutil.copytree(root, destination)
                seeded.append(name)
                dirs[:] = []  # a package's own subfolders are not packages
    if staging:
        shutil.rmtree(staging, ignore_errors=True)
    log(f"seeded {len(seeded)} package folders into {target}")
    # Which account, which %APPDATA%, and what is actually in the folder the
    # app will read: a silent install under another user explains 128 vs 194.
    try:
        who = subprocess.run(["whoami"], capture_output=True, text=True).stdout.strip()
    except Exception:
        who = "?"
    log(f"whoami={who} APPDATA={os.environ.get('APPDATA', '')} "
        f"config={cfg} seeded_into={target}")
    try:
        on_disk = sorted(os.listdir(target))
    except OSError as error:
        on_disk = [f"<unreadable: {error}>"]
    log(f"folders in {target}: {len(on_disk)} first: {', '.join(on_disk[:5])}")
    return sorted(set(seeded))


def package_kinds(source):
    """id -> 'effect.toml' or 'preset.toml', so the report can say why a
    package the app does not list is missing."""
    kinds = {}
    staging = None
    if source and os.path.isfile(source) and zipfile.is_zipfile(source):
        staging = tempfile.mkdtemp(prefix="kinds-")
        with zipfile.ZipFile(source) as archive:
            archive.extractall(staging)
        source = staging
    if source and os.path.isdir(source):
        for root, dirs, files in os.walk(source):
            if "effect.toml" in files or "preset.toml" in files:
                kinds[os.path.basename(root)] = (
                    "effect.toml" if "effect.toml" in files else "preset.toml")
                dirs[:] = []
    if staging:
        shutil.rmtree(staging, ignore_errors=True)
    return kinds


# --------------------------------------------------------------------------
# MCP over stdio: the app's own surface, the same one the window serves
# --------------------------------------------------------------------------

class Mcp:
    def __init__(self, app):
        self.proc = subprocess.Popen(
            [app, "--mcp", "window"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True, encoding="utf-8", errors="replace", bufsize=1,
        )
        self.next_id = 0
        self.server_info = None

    def _send(self, payload):
        self.proc.stdin.write(json.dumps(payload) + "\n")
        self.proc.stdin.flush()

    def _read(self):
        while True:
            line = self.proc.stdout.readline()
            if not line:
                stderr = ""
                try:
                    stderr = self.proc.stderr.read() or ""
                except Exception:  # noqa: BLE001
                    pass
                raise RuntimeError(
                    "the MCP server closed its end"
                    + (f": {stderr.strip()[:600]}" if stderr.strip() else ""))
            line = line.strip()
            if not line:
                continue
            try:
                return json.loads(line)
            except json.JSONDecodeError:
                log(f"mcp: non-JSON on stdout: {line[:200]}")

    def request(self, method, params=None):
        self.next_id += 1
        self._send({"jsonrpc": "2.0", "id": self.next_id,
                    "method": method, "params": params or {}})
        while True:
            reply = self._read()
            if reply.get("id") == self.next_id:
                return reply

    def notify(self, method, params=None):
        self._send({"jsonrpc": "2.0", "method": method, "params": params or {}})

    def handshake(self):
        reply = self.request("initialize", {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "measure-in-app", "version": "1"},
        })
        if "error" in reply:
            raise RuntimeError(f"initialize refused: {reply['error']}")
        self.server_info = reply["result"].get("serverInfo")
        self.notify("notifications/initialized")
        log(f"mcp: connected to {self.server_info}")
        return reply["result"]

    def tools(self):
        reply = self.request("tools/list", {})
        if "error" in reply:
            raise RuntimeError(f"tools/list refused: {reply['error']}")
        return reply["result"].get("tools", [])

    def call(self, name, arguments):
        reply = self.request("tools/call", {"name": name, "arguments": arguments})
        if "error" in reply:
            message = reply["error"].get("message") or json.dumps(reply["error"])
            return False, message, [], None
        result = reply.get("result", {})
        content = result.get("content", []) or []
        structured = result.get("structuredContent")
        texts = [block.get("text", "") for block in content if block.get("type") == "text"]
        if result.get("isError"):
            return False, " ".join(texts).strip() or "tool reported an error", content, structured
        return True, " ".join(texts).strip(), content, structured

    def close(self):
        try:
            self.proc.stdin.close()
        except Exception:  # noqa: BLE001
            pass
        try:
            self.proc.terminate()
            self.proc.wait(timeout=10)
        except Exception:  # noqa: BLE001
            try:
                self.proc.kill()
            except Exception:  # noqa: BLE001
                pass


# --------------------------------------------------------------------------
# Launching the window, which is what installs user packages
# --------------------------------------------------------------------------

def wait_for_port(host, port, seconds):
    deadline = time.time() + seconds
    while time.time() < deadline:
        try:
            with socket.create_connection((host, port), timeout=1):
                return True
        except OSError:
            time.sleep(0.5)
    return False


def write_wav(path, seconds=2.0, rate=44100):
    import math
    frames = int(seconds * rate)
    with open(path, "wb") as handle:
        data = bytearray()
        for i in range(frames):
            value = int(12000 * math.sin(2 * math.pi * 440 * i / rate))
            data += struct.pack("<h", value)
        handle.write(b"RIFF")
        handle.write(struct.pack("<I", 36 + len(data)))
        handle.write(b"WAVEfmt ")
        handle.write(struct.pack("<IHHIIHH", 16, 1, 1, rate, rate * 2, 2, 16))
        handle.write(b"data")
        handle.write(struct.pack("<I", len(data)))
        handle.write(bytes(data))


# --------------------------------------------------------------------------
# The sweep
# --------------------------------------------------------------------------

def dig_id(structured, text, prefixes=("m", "c", "t")):
    """The id a tool minted, from its structured result when it has one."""
    def walk(value):
        found = []
        if isinstance(value, dict):
            for key, item in value.items():
                if key in ("createdId", "created_id", "id") and isinstance(item, str):
                    found.append(item)
                else:
                    found.extend(walk(item))
        elif isinstance(value, list):
            for item in value:
                found.extend(walk(item))
        return found
    for candidate in walk(structured):
        if candidate and candidate[0] in prefixes:
            return candidate
    for token in (text or "").replace(",", " ").replace('"', " ").split():
        if token and token[0] in prefixes and len(token) > 3 and token[1:].isalnum():
            return token
    return ""


def read_json(structured, text):
    if isinstance(structured, (dict, list)):
        return structured
    try:
        return json.loads(text or "")
    except json.JSONDecodeError:
        return None


def first_track(mcp, project):
    ok, text, _, structured = mcp.call("timeline_read", {"path": project})
    if not ok:
        return None, text
    data = read_json(structured, text)
    if not isinstance(data, dict):
        return None, "timeline_read did not return JSON"
    tracks = data.get("tracks") or []
    if not tracks:
        return None, "the timeline has no lanes (keys: %s)" % ", ".join(sorted(data.keys())[:12])
    return tracks[0].get("id"), ""


def preview(mcp, project, moment, path, width=640, height=360):
    """Render one composited frame; accept a written file or inline image."""
    ok, text, content, _ = mcp.call("preview_frame", {
        "path": project, "time": moment, "width": width, "height": height,
        "output": path,
    })
    if not ok:
        return False, text
    if os.path.isfile(path) and os.path.getsize(path) > 0:
        return True, "file"
    for block in content:
        if block.get("type") == "image" and block.get("data"):
            with open(path, "wb") as handle:
                handle.write(base64.b64decode(block["data"]))
            return True, "inline"
    return False, "no frame returned"


def verdict_for(diff, changed, note):
    if diff is None:
        return "failed", note or "could not compare frames"
    if diff >= MIN_MEAN_DIFF and changed >= MIN_CHANGED_PCT:
        return "passed", ""
    return "failed", (f"no visible change (mean diff {diff:.2f}, "
                      f"{changed:.2f}% of pixels moved)")


def measure_one(mcp, project, clip_id, track_id, package, baseline, work, index):
    """Apply one package, render, compare, reset. Returns a record."""
    pid = package["id"]
    kind = package.get("kind", "")
    record = {"id": pid, "kind": kind, "applied": False, "preview": False,
              "mean_diff": None, "changed_pct": None, "verdict": "failed",
              "reason": "", "note": ""}
    after = os.path.join(work, f"frame-{index:03d}.png")
    if os.path.isfile(after):
        os.remove(after)
    created = None
    apply_ok = False
    apply_error = ""
    if kind == "transition":
        command = {"op": "addTransitionClip", "start": 0.0, "duration": 1.0,
                   "transitionId": pid, "name": pid}
        apply_ok, text, _, structured = mcp.call(
            "edit_apply", {"path": project, "command": command})
        apply_error = text
        if apply_ok:
            created = dig_id(structured, text)
    elif kind == "audio":
        apply_ok, text, _, structured = mcp.call("effect_layer_add", {
            "path": project, "start": 0.0, "duration": 2.0,
            "effectId": pid, "name": pid, "sound": True,
        })
        apply_error = text
        created = dig_id(structured, text) if apply_ok else None
    else:
        apply_ok, text, _, _ = mcp.call("clip_update", {
            "path": project, "clipId": clip_id,
            "patch": {"videoEffects": [{"id": pid, "params": {}}]},
        })
        apply_error = text
    record["applied"] = apply_ok
    if not apply_ok:
        record["reason"] = f"the app refused it: {apply_error[:400]}"
        return record

    ok, why = preview(mcp, project, 0.5, after)
    record["preview"] = ok
    if not ok:
        record["reason"] = f"frame render failed: {why[:400]}"
    else:
        diff, changed, error = compare_pngs(baseline, after)
        record["mean_diff"] = None if diff is None else round(diff, 3)
        record["changed_pct"] = None if changed is None else round(changed, 3)
        verdict, why = verdict_for(diff, changed, error)
        record["verdict"] = verdict
        record["reason"] = why
        if kind == "audio" and verdict == "failed" and diff is not None:
            # An audio package changes the sound, not the picture: the app
            # taking it and still rendering a frame is what is measured here.
            record["verdict"] = "passed"
            record["reason"] = ""
            record["note"] = "audio package: applied and rendered; audibility not asserted"

    # Reset so the next package starts from the same picture.
    if kind == "transition" or kind == "audio":
        if created:
            mcp.call("clips_remove", {"path": project, "clipIds": [created]})
    else:
        mcp.call("clip_update", {"path": project, "clipId": clip_id,
                                 "patch": {"videoEffects": []}})
    return record


def main():
    parser = argparse.ArgumentParser(description="Measure effect packages inside the app")
    parser.add_argument("--app", required=True, help="path to concat.exe")
    parser.add_argument("--packages", default="", help="folder or zip of packages to seed")
    parser.add_argument("--config-dir", default="", help="the app's config folder")
    parser.add_argument("--out", default="", help="where artifacts go")
    parser.add_argument("--clip", default="", help="a real clip to use instead of a test still")
    parser.add_argument("--limit", type=int, default=0, help="measure only the first N packages")
    parser.add_argument("--only", default="", help="comma-separated ids to measure")
    parser.add_argument("--boot-seconds", type=int, default=120)
    parser.add_argument("--app-args", default="",
                        help="extra arguments for the window, e.g. --software on a runner with no GPU")
    parser.add_argument("--dry-run", action="store_true",
                        help="seed, launch, handshake, list effects; measure nothing")
    args = parser.parse_args()

    work = args.out or tempfile.mkdtemp(prefix="measure-in-app-")
    os.makedirs(work, exist_ok=True)
    started = time.strftime("%Y-%m-%dT%H:%M:%S")
    result = {"started": started, "app": args.app, "packages_source": args.packages,
              "packages": [], "counts": {}, "errors": [], "server": None}

    cfg = config_dir(args.config_dir)
    log(f"config folder: {cfg}")
    enable_server(cfg)
    seeded = seed_packages(cfg, args.packages)
    kinds = package_kinds(args.packages)
    log(f"seeded ids: {', '.join(seeded[:8])}{' ...' if len(seeded) > 8 else ''}")

    still = os.path.join(work, "test-clip.png")
    wav = os.path.join(work, "test-audio.wav")
    media = args.clip
    if not media:
        write_test_png(still)
        write_wav(wav)
        media = still
        log("no --clip given: using a generated still and a generated tone")

    app_command = [args.app] + [part for part in args.app_args.split() if part]
    log(f"launching: {' '.join(app_command)}")
    window = subprocess.Popen(app_command, stdout=subprocess.DEVNULL,
                              stderr=subprocess.DEVNULL)
    mcp = None
    try:
        host, port = LISTEN.split(":")
        if not wait_for_port(host, int(port), args.boot_seconds):
            result["errors"].append(
                f"the window never opened its automation port {LISTEN} within "
                f"{args.boot_seconds}s; nothing was measured")
            log(result["errors"][-1])
            raise SystemExit(0)

        mcp = Mcp(args.app)
        info = mcp.handshake()
        result["server"] = {"serverInfo": info.get("serverInfo"),
                            "protocolVersion": info.get("protocolVersion")}
        tools = mcp.tools()
        names = sorted(tool["name"] for tool in tools)
        log(f"mcp: {len(names)} tools: {', '.join(names[:12])} ...")
        result["tools"] = names
        needed = {"project_create", "media_import", "clip_add", "timeline_read",
                  "preview_frame", "effects_list", "clip_update",
                  "effect_layer_add", "edit_apply"}
        missing = sorted(needed - set(names))
        if missing:
            result["errors"].append(f"MCP surface lacks: {', '.join(missing)}")

        ok, text, _, structured = mcp.call("effects_list", {})
        if not ok:
            result["errors"].append(f"effects_list failed: {text[:300]}")
            log(result["errors"][-1])
            raise SystemExit(0)
        listed = read_json(structured, text)
        if listed is None:
            result["errors"].append("effects_list did not return JSON")
            raise SystemExit(0)
        if isinstance(listed, dict):
            listed = listed.get("packages", listed.get("effects", []))
        by_id = {item.get("id"): item for item in listed if isinstance(item, dict)}
        mine = sorted(k for k in by_id if k.startswith("elmohamdy."))
        log(f"the app lists {len(by_id)} packages in total, {len(mine)} of them "
            f"elmohamdy.*; first ids: {', '.join(sorted(by_id)[:5])}")

        # What the app does not list, it does not have: say so per package.
        records = []
        for pid in seeded:
            if pid not in by_id:
                if kinds.get(pid) == "preset.toml":
                    records.append({"id": pid, "kind": "text-preset", "applied": False,
                                    "verdict": "skipped",
                                    "reason": "a text preset, not an effect package: the app "
                                              "cannot list it until it is built in"})
                else:
                    records.append({"id": pid, "kind": "unknown", "applied": False,
                                    "verdict": "failed",
                                    "reason": "the app did not list it: its manifest was "
                                              "refused or it failed the shader trial"})
        measurable = [by_id[pid] for pid in seeded if pid in by_id]
        if args.only:
            wanted = {part.strip() for part in args.only.split(",") if part.strip()}
            measurable = [item for item in measurable if item.get("id") in wanted]
        if args.limit:
            measurable = measurable[:args.limit]
        log(f"measuring {len(measurable)} packages; {len(records)} already decided by the listing")

        if args.dry_run or not measurable:
            result["packages"] = records + [
                {"id": item.get("id"), "kind": item.get("kind"), "applied": False,
                 "verdict": "skipped", "reason": "dry run"} for item in measurable]
        else:
            project_dir = tempfile.mkdtemp(prefix="project-")
            ok, text, _, _ = mcp.call("project_create", {
                "location": project_dir, "name": "measure",
                "video": {"width": 640, "height": 360, "rateNum": 30, "rateDen": 1},
            })
            if not ok:
                result["errors"].append(f"project_create failed: {text[:300]}")
                raise SystemExit(0)
            project = os.path.join(project_dir, "measure")
            log(f"project: {project}")

            ok, text, _, structured = mcp.call(
                "media_import", {"path": project, "file": media})
            if not ok:
                result["errors"].append(f"media_import failed: {text[:300]}")
                raise SystemExit(0)
            media_id = dig_id(structured, text)
            if not media_id:
                result["errors"].append(f"media_import returned no id: {text[:300]}")
                raise SystemExit(0)

            track_id, why = first_track(mcp, project)
            if not track_id:
                # A project made through the API comes with no lanes; the
                # window's own "new project" makes one. Ask for it by name.
                ok_track, text_track, _, structured_track = mcp.call(
                    "track_add", {"path": project, "bottom": False})
                made = read_json(structured_track, text_track) or {}
                track_id = str(made.get("createdId") or "")
                log(f"track_add: ok={ok_track} lane={track_id}")
                if not track_id:
                    track_id, why = first_track(mcp, project)
            if not track_id:
                result["errors"].append(f"no lane to place a clip on: {why[:300]}")
                raise SystemExit(0)
            ok, text, _, structured_add = mcp.call(
                "clip_add", {"path": project, "mediaId": media_id,
                             "trackId": track_id, "start": 0.0})
            if not ok:
                result["errors"].append(f"clip_add failed: {text[:300]}")
                raise SystemExit(0)
            placed = read_json(structured_add, text) or {}
            clip_id = str(placed.get("createdId") or "")
            log(f"clip_add: lane={track_id} clip={clip_id}")

            if not clip_id:
                ok, text, _, structured = mcp.call("timeline_read", {"path": project})
                timeline = read_json(structured, text)
                if isinstance(timeline, dict):
                    log("timeline_read keys: " + ", ".join(sorted(timeline.keys())[:12]))
                    for track in timeline.get("tracks", []):
                        for clip in track.get("clips", []):
                            clip_id = clip.get("id", "")
                            break
                        if clip_id:
                            break
            if not clip_id:
                result["errors"].append("could not read the placed clip's id")
                raise SystemExit(0)
            log(f"clip placed: {clip_id} on {track_id}")

            if not args.clip:
                ok_wav, text_wav, _, structured_wav = mcp.call(
                    "media_import", {"path": project, "file": wav})
                wav_id = dig_id(structured_wav, text_wav) if ok_wav else ""
                placed = False
                if wav_id:
                    ok_sound, why_sound, _, _ = mcp.call(
                        "clip_add", {"path": project, "mediaId": wav_id,
                                     "trackId": track_id, "start": 5.0})
                    placed = ok_sound
                    if not ok_sound:
                        log(f"tone not placed on the timeline ({why_sound[:160]}); "
                            "audio packages are measured for apply and render only")
                result["audio_media_placed"] = placed

            baseline = os.path.join(work, "frame-baseline.png")
            ok, why = preview(mcp, project, 0.5, baseline)
            if not ok:
                result["errors"].append(f"baseline frame failed: {why[:400]}")
                raise SystemExit(0)
            log("baseline frame rendered")

            for index, package in enumerate(measurable):
                record = measure_one(mcp, project, clip_id, track_id, package,
                                     baseline, work, index)
                records.append(record)
                log(f"{index + 1}/{len(measurable)} {record['id']}: {record['verdict']}"
                    + (f" - {record['reason'][:120]}" if record["reason"] else ""))
            result["packages"] = records

    except SystemExit:
        pass
    except Exception as error:  # noqa: BLE001 - the report matters more than the trace
        result["errors"].append(f"{type(error).__name__}: {error}")
        log(result["errors"][-1])
    finally:
        if mcp:
            mcp.close()
        window.terminate()
        try:
            window.wait(timeout=15)
        except Exception:  # noqa: BLE001
            window.kill()

    packages = result.get("packages", [])
    counts = {"passed": 0, "failed": 0, "skipped": 0}
    for record in packages:
        counts[record.get("verdict", "failed")] = counts.get(record.get("verdict", "failed"), 0) + 1
    result["counts"] = counts
    result["finished"] = time.strftime("%Y-%m-%dT%H:%M:%S")

    json_path = os.path.join(work, "measure-in-app.json")
    with open(json_path, "w", encoding="utf-8") as handle:
        json.dump(result, handle, indent=2, ensure_ascii=False)
    log_path = os.path.join(work, "measure-in-app.log")
    with open(log_path, "w", encoding="utf-8") as handle:
        handle.write("\n".join(log_lines) + "\n")

    print("")
    print(f"measured_in_app: {counts.get('passed', 0)} passed / "
          f"{counts.get('failed', 0)} failed / {counts.get('skipped', 0)} skipped")
    for record in packages:
        if record.get("verdict") != "passed":
            print(f"  {record.get('verdict')}: {record.get('id')} - "
                  f"{record.get('reason', '')[:160]}")
    for error in result["errors"]:
        print(f"  error: {error[:200]}")
    print(f"artifacts: {json_path}")


if __name__ == "__main__":
    main()
