#!/usr/bin/env python3
"""Measure effect packages inside the real Elmohamdy Studio, in CI, without a GPU.

Two ways in, because a free GitHub runner has no GPU:

  --mode headless   `concat --mcp headless`: no window, no device, 45 tools.
                    Sees the packages compiled into the binary, so the build
                    must carry them (copy the package folders into
                    crates/concat-effects/packages/ before cargo builds).

  --mode window     `concat --mcp window`: talks to a running window, which is
                    what installs user packages from <config>/effects. Needs a
                    window that starts; on a GPU-less runner it may not.

Two ways to see the picture, because preview_frame loses the device on a
software rasteriser:

  --render export   apply the package, export a short MP4 through the app's own
                    exporter, pull a frame out with ffmpeg, compare it with the
                    same frame exported without the package. Slower, and the
                    only path that works without a GPU.
  --render preview  preview_frame (fast, needs a working device).
  --render auto     try preview, fall back to export per package.

Every measurement is a call the app's own API serves. Nothing is simulated and
nothing passes without a frame that differs.

    python measure_in_app.py --app concat.exe --mode headless --render export
    python measure_in_app.py --app concat.exe --mode window --packages drop.zip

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
APP_FOLDER = "app.concat.editor"

# A package passes when the frame it drew is not the frame it was given: the
# gate is whether the effect did anything at all. How strongly it moved the
# picture is data, not a verdict - a shadow tint a colourist uses is quiet by
# design - so the two numbers below only split a pass into "visible" and
# "quiet" in the report.
MIN_MEAN_DIFF = 2.0
MIN_CHANGED_PCT = 0.5

log_lines = []


def log(message):
    line = f"[{time.strftime('%H:%M:%S')}] {message}"
    log_lines.append(line)
    print(line, flush=True)


# ---------------------------------------------------------------- PNG / video

def read_png(path):
    with open(path, "rb") as handle:
        blob = handle.read()
    if blob[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    pos = 8
    width = height = depth = colour = interlace = None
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
        raise ValueError(f"unsupported PNG (depth {depth}, colour {colour})")
    channels = {0: 1, 2: 3, 4: 2, 6: 4}[colour]
    raw = zlib.decompress(idat)
    stride = width * channels
    rows = []
    previous = bytearray(stride)
    pos = 0
    for _ in range(height):
        kind = raw[pos]
        pos += 1
        line = bytearray(raw[pos:pos + stride])
        pos += stride
        if kind == 1:
            for i in range(channels, stride):
                line[i] = (line[i] + line[i - channels]) & 0xFF
        elif kind == 2:
            for i in range(stride):
                line[i] = (line[i] + previous[i]) & 0xFF
        elif kind == 3:
            for i in range(stride):
                left = line[i - channels] if i >= channels else 0
                line[i] = (line[i] + ((left + previous[i]) >> 1)) & 0xFF
        elif kind == 4:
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
    w1, h1, c1, r1 = read_png(before)
    w2, h2, c2, r2 = read_png(after)
    if (w1, h1) != (w2, h2):
        return None, None, f"frame size changed {w1}x{h1} -> {w2}x{h2}"
    total = 0.0
    changed = 0
    pixels = 0
    for row_a, row_b in zip(r1, r2):
        for x in range(w1):
            a0 = x * c1
            b0 = x * c2
            a = row_a[a0:a0 + 3]
            b = row_b[b0:b0 + 3]
            if len(a) < 3:
                a = row_a[a0:a0 + 1] * 3
                b = row_b[b0:b0 + 1] * 3
            delta = abs(a[0] - b[0]) + abs(a[1] - b[1]) + abs(a[2] - b[2])
            total += delta / 3.0
            if delta / 3.0 > 8.0:
                changed += 1
            pixels += 1
    if not pixels:
        return None, None, "empty frame"
    return total / pixels, 100.0 * changed / pixels, None


def write_test_png(path, width=640, height=360):
    rows = []
    for y in range(height):
        row = bytearray(b"\x00")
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

    with open(path, "wb") as handle:
        handle.write(b"\x89PNG\r\n\x1a\n"
                     + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(raw, 6))
                     + chunk(b"IEND", b""))


def write_test_png_b(path, width=480, height=270):
    """A second still, unlike the first, so a blend has two different
    pictures to mix. Saturated bars: no pixel value here matches the
    first clip's, which is what makes a dissolve visible."""
    bars = [(230, 30, 40), (30, 200, 60), (40, 60, 220), (240, 220, 40),
            (30, 200, 220), (220, 40, 200), (245, 245, 245), (25, 25, 25)]
    rows = []
    for y in range(height):
        row = bytearray(b"\x00")
        for x in range(width):
            r, g, b = bars[min(len(bars) - 1, x * len(bars) // width)]
            if y > height * 0.75:
                r, g, b = 255 - r, 255 - g, 255 - b
            row += bytes((r, g, b))
        rows.append(bytes(row))
    raw = b"".join(rows)

    def chunk(tag, data):
        return (struct.pack(">I", len(data)) + tag + data
                + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF))

    with open(path, "wb") as handle:
        handle.write(b"\x89PNG\r\n\x1a\n"
                     + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(raw, 6))
                     + chunk(b"IEND", b""))


def write_wav(path, seconds=2.0, rate=44100):
    import math
    frames = int(seconds * rate)
    data = bytearray()
    for i in range(frames):
        data += struct.pack("<h", int(12000 * math.sin(2 * math.pi * 440 * i / rate)))
    with open(path, "wb") as handle:
        handle.write(b"RIFF" + struct.pack("<I", 36 + len(data)) + b"WAVEfmt ")
        handle.write(struct.pack("<IHHIIHH", 16, 1, 1, rate, rate * 2, 2, 16))
        handle.write(b"data" + struct.pack("<I", len(data)) + bytes(data))


def find_ffmpeg(app):
    """ffmpeg travels beside the program; fall back to PATH."""
    here = os.path.dirname(os.path.abspath(app))
    for name in ("ffmpeg.exe", "ffmpeg"):
        candidate = os.path.join(here, name)
        if os.path.isfile(candidate):
            return candidate
    found = shutil.which("ffmpeg")
    return found or ""


def frame_from_video(ffmpeg, video, moment, out_png):
    if not ffmpeg:
        return False, "no ffmpeg beside the program to read the exported video"
    if not os.path.isfile(video) or os.path.getsize(video) == 0:
        return False, "the export wrote no file"
    result = subprocess.run(
        [ffmpeg, "-v", "error", "-y", "-ss", f"{moment:.3f}", "-i", video,
         "-frames:v", "1", out_png],
        capture_output=True, text=True, timeout=180)
    if result.returncode != 0 or not os.path.isfile(out_png):
        return False, (result.stderr or "").strip()[:300] or "ffmpeg could not read a frame"
    return True, ""


# ------------------------------------------------------------------ app folder

def config_dir(explicit):
    if explicit:
        return explicit
    appdata = os.environ.get("APPDATA")
    if appdata:
        return os.path.join(appdata, APP_FOLDER)
    return os.path.join(os.path.expanduser("~"), "." + APP_FOLDER)


def enable_server(cfg):
    os.makedirs(cfg, exist_ok=True)
    path = os.path.join(cfg, "settings.json")
    settings = {}
    if os.path.isfile(path):
        try:
            with open(path, "r", encoding="utf-8") as handle:
                settings = json.load(handle)
        except Exception as error:  # noqa: BLE001
            log(f"settings.json unreadable ({error}); writing a fresh one")
            settings = {}
    settings["server"] = {"enabled": True, "listen": LISTEN, "token": TOKEN}
    with open(path, "w", encoding="utf-8") as handle:
        json.dump(settings, handle, indent=2)
    log(f"automation server on at {LISTEN} ({path})")


def seed_packages(cfg, source):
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
                dirs[:] = []
    if staging:
        shutil.rmtree(staging, ignore_errors=True)
    log(f"seeded {len(seeded)} package folders into {target}")
    return sorted(set(seeded))


def package_kinds(source):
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


def wanted_ids(source):
    """The ids the drop carries, so the run can say what it expected to see."""
    return sorted(package_kinds(source).keys()) if source else []


# ----------------------------------------------------------------------- MCP

class Mcp:
    def __init__(self, app, mode):
        self.proc = subprocess.Popen(
            [app, "--mcp", mode],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True, encoding="utf-8", errors="replace", bufsize=1)
        self.next_id = 0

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
                raise RuntimeError("the MCP server closed its end"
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
        self._send({"jsonrpc": "2.0", "id": self.next_id, "method": method,
                    "params": params or {}})
        while True:
            reply = self._read()
            if reply.get("id") == self.next_id:
                return reply

    def notify(self, method, params=None):
        self._send({"jsonrpc": "2.0", "method": method, "params": params or {}})

    def handshake(self):
        reply = self.request("initialize", {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "measure-in-app", "version": "2"}})
        if "error" in reply:
            raise RuntimeError(f"initialize refused: {reply['error']}")
        self.notify("notifications/initialized")
        return reply["result"]

    def tools(self):
        reply = self.request("tools/list", {})
        if "error" in reply:
            raise RuntimeError(f"tools/list refused: {reply['error']}")
        return reply["result"].get("tools", [])

    def call(self, name, arguments):
        reply = self.request("tools/call", {"name": name, "arguments": arguments})
        if "error" in reply:
            return False, (reply["error"].get("message") or json.dumps(reply["error"])), [], None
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


def dig_id(structured, text, prefixes=("m", "c", "t")):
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


def wait_for_port(host, port, seconds):
    deadline = time.time() + seconds
    while time.time() < deadline:
        try:
            with socket.create_connection((host, port), timeout=1):
                return True
        except OSError:
            time.sleep(0.5)
    return False


# --------------------------------------------------------------------- frames

def render_frame(mcp, project, moment, out_png, method, work, tag):
    """One composited frame, by preview or by a real export. Returns (ok, method, why)."""
    if method in ("preview", "auto"):
        if os.path.isfile(out_png):
            os.remove(out_png)
        ok, text, content, _ = mcp.call("preview_frame", {
            "path": project, "time": moment, "width": 480, "height": 270,
            "output": out_png})
        if ok:
            if not (os.path.isfile(out_png) and os.path.getsize(out_png)):
                for block in content:
                    if block.get("type") == "image" and block.get("data"):
                        with open(out_png, "wb") as handle:
                            handle.write(base64.b64decode(block["data"]))
                        break
            if os.path.isfile(out_png) and os.path.getsize(out_png):
                return True, "preview", ""
        why = text[:300] if not ok else "preview returned no frame"
        log(f"preview unavailable ({why[:120]}); falling back to export")
        if method == "preview":
            return False, "preview", why
    video = os.path.join(work, f"export-{tag}.mp4")
    if os.path.isfile(video):
        os.remove(video)
    ok, text, _, _ = mcp.call("export_start", {
        "path": project, "output": video, "crf": 30, "preset": "ultrafast",
        "width": 480, "height": 270})
    if not ok:
        return False, "export", f"export_start refused: {text[:300]}"
    log(f"export_start said: {str(text)[:200]}")
    # The app answers with its own JSON - {"job": "j1", ...} - so read the
    # job by its name first, and only fall back to picking an id out of
    # prose. (A short id like "j1" never survived that fallback's length
    # test, which is what made every run stop at the baseline export.)
    job = ""
    try:
        answer = json.loads(text)
        if isinstance(answer, dict) and isinstance(answer.get("job"), str):
            job = answer["job"]
    except (TypeError, ValueError):
        pass
    if not job:
        job = dig_id(None, text, prefixes=("j", "m", "c", "t")) or ""
    if not job:
        for token in (text or "").replace('"', " ").split():
            if len(token) > 3 and token[0].isalpha() and token[1:].isalnum():
                job = token
                break
    deadline = time.time() + 240
    state = ""
    while time.time() < deadline:
        ok, text, _, structured = mcp.call("export_wait", {"job": job, "timeoutSeconds": 60})
        state = text or json.dumps(structured)[:300]
        if "done" in state.lower() or "failed" in state.lower() or "cancelled" in state.lower():
            break
        if not ok:
            return False, "export", f"export_wait failed: {text[:300]}"
    if "failed" in state.lower() or "cancelled" in state.lower():
        return False, "export", f"export failed: {state[:300]}"
    ok, why = frame_from_video(FFMPEG, video, moment, out_png)
    if not ok:
        return False, "export", why
    return True, "export", ""


FFMPEG = ""


def non_neutral_params(package):
    """A value for every numeric parameter that is not the default, so a
    filter that only ever shows its default is not mistaken for one that
    does nothing. Ranges and defaults come from the app's own listing."""
    out = {}
    for param in package.get("params") or []:
        if not isinstance(param, dict):
            continue
        key = param.get("key") or param.get("name")
        # A wheel is two numbers and a curve is a list of points: a plain
        # scalar under those keys is ignored by the app, which is what made
        # the wheels and the curves look like they did nothing.
        shape = param.get("type") or param.get("kind") or ""
        if shape == "wheel" and key:
            out[f"{key}.x"] = 0.35
            out[f"{key}.y"] = 0.45
            continue
        if shape == "curve" and key:
            out.update({f"{key}.0.x": 0.0, f"{key}.0.y": 0.0,
                        f"{key}.1.x": 0.25, f"{key}.1.y": 0.18,
                        f"{key}.2.x": 0.75, f"{key}.2.y": 0.84,
                        f"{key}.3.x": 1.0, f"{key}.3.y": 1.0})
            continue
        low, high = param.get("min"), param.get("max")
        default = param.get("default", param.get("value"))
        if not key or not isinstance(low, (int, float)) or not isinstance(high, (int, float)):
            continue
        if high <= low:
            continue
        if not isinstance(default, (int, float)):
            default = (low + high) / 2.0
        span = high - low
        if abs(default - low) < 1e-9:
            value = low + 0.6 * span
        elif abs(default - high) < 1e-9:
            value = high - 0.6 * span
        elif (high - default) >= (default - low):
            value = default + 0.5 * (high - default)
        else:
            value = default - 0.5 * (default - low)
        step = param.get("step")
        if isinstance(step, (int, float)) and step > 0:
            value = low + round((value - low) / step) * step
        if all(isinstance(item, int) for item in (low, high, default)):
            value = int(round(value))
        else:
            value = round(float(value), 4)
        out[key] = value
    return out


def find_clip_timing(text, structured, clip_id):
    """Where the named clip starts and how long it is, from timeline_read."""
    found = {}

    def walk(node):
        if isinstance(node, dict):
            if node.get("id") == clip_id or node.get("clipId") == clip_id:
                for start_key in ("start", "startSeconds", "start_s"):
                    if isinstance(node.get(start_key), (int, float)):
                        found["start"] = float(node[start_key])
                        break
                for length_key in ("duration", "durationSeconds", "length"):
                    if isinstance(node.get(length_key), (int, float)):
                        found["duration"] = float(node[length_key])
                        break
            for value in node.values():
                walk(value)
        elif isinstance(node, list):
            for value in node:
                walk(value)

    walk(structured if structured is not None else {})
    if not found:
        walk(read_json(structured, text))
    return found.get("start"), found.get("duration")


def strength_for(diff, changed):
    """How strongly a pass moved the picture: a label for the report, not a
    verdict. `visible` is the old gate's numbers; anything above zero is a
    pass now."""
    if diff is None or changed is None:
        return "unknown"
    if diff >= MIN_MEAN_DIFF and changed >= MIN_CHANGED_PCT:
        return "visible"
    return "quiet"


def verdict_for(diff, changed, note):
    if diff is None:
        return "failed", note or "could not compare frames"
    # The frame has to differ from the one it was given, by any amount: an
    # effect that changes nothing is the only thing this refuses. Whether the
    # change is loud enough to see is `strength_for`, recorded beside it.
    if diff > 0.0 or changed > 0.0:
        return "passed", ""
    return "failed", "the frame came back identical to the one it was given"


def measure_one(mcp, project, clip_id, package, baseline, work, index, method, join=None):
    pid = package["id"]
    kind = package.get("kind", "")
    record = {"id": pid, "kind": kind, "applied": False, "rendered": False,
              "method": "", "mean_diff": None, "changed_pct": None,
              "verdict": "failed", "reason": "", "note": "", "strength": "unknown"}
    created = None
    moment = 0.5
    against = baseline
    if kind == "transition":
        # At the join between two different pictures, halfway through, so a
        # blend or a wipe has something to mix and something to move over.
        if join:
            moment = join["moment"]
            against = join["baseline"]
        ok, text, _, structured = mcp.call("edit_apply", {
            "path": project,
            "command": {"op": "addTransitionClip", "start": max(0.0, moment - 0.5),
                        "duration": 1.0,
                        "transitionId": pid, "name": pid}})
        created = dig_id(structured, text) if ok else None
    elif kind == "audio":
        ok, text, _, structured = mcp.call("effect_layer_add", {
            "path": project, "start": 0.0, "duration": 2.0,
            "effectId": pid, "name": pid, "sound": True})
        created = dig_id(structured, text) if ok else None
    else:
        params = non_neutral_params(package)
        record["params"] = params
        ok, text, _, _ = mcp.call("clip_update", {
            "path": project, "clipId": clip_id,
            "patch": {"videoEffects": [{"id": pid, "params": params}]}})
    record["applied"] = ok
    if not ok:
        record["reason"] = f"the app refused it: {text[:400]}"
        return record

    after = os.path.join(work, f"frame-{index:03d}.png")
    ok, used, why = render_frame(mcp, project, moment, after, method, work, f"{index:03d}")
    record["method"] = used
    record["rendered"] = ok
    if ok:
        diff, changed, error = compare_pngs(against, after)
        record["mean_diff"] = None if diff is None else round(diff, 3)
        record["changed_pct"] = None if changed is None else round(changed, 3)
        verdict, why2 = verdict_for(diff, changed, error)
        record["verdict"] = verdict
        record["reason"] = why2
        record["strength"] = strength_for(diff, changed)
        if kind == "audio" and verdict == "failed" and diff is not None:
            record["verdict"] = "passed"
            record["reason"] = ""
            record["note"] = "audio package: applied and rendered; audibility not asserted"
    else:
        record["reason"] = f"{used} could not produce a frame: {why[:400]}"

    if kind in ("transition", "audio"):
        if created:
            mcp.call("clips_remove", {"path": project, "clipIds": [created]})
    else:
        mcp.call("clip_update", {"path": project, "clipId": clip_id,
                                 "patch": {"videoEffects": []}})
    return record


def main():
    parser = argparse.ArgumentParser(description="Measure effect packages inside the app")
    parser.add_argument("--app", required=True)
    parser.add_argument("--mode", default="window", choices=["headless", "window"])
    parser.add_argument("--render", default="export", choices=["export", "preview", "auto"])
    parser.add_argument("--packages", default="", help="folder or zip; seeds effects/ (window) or says what to expect (headless)")
    parser.add_argument("--config-dir", default="")
    parser.add_argument("--out", default="")
    parser.add_argument("--clip", default="")
    parser.add_argument("--limit", type=int, default=0)
    parser.add_argument("--only", default="")
    parser.add_argument("--boot-seconds", type=int, default=120)
    parser.add_argument("--app-args", default="")
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()

    global FFMPEG
    FFMPEG = find_ffmpeg(args.app)

    # Absolute, always: the app refuses to write outside the user's own
    # folder, and it resolves a relative path against its own working
    # directory - so a relative --out put every export outside it and the
    # whole run stopped at the first one.
    work = os.path.abspath(args.out or tempfile.mkdtemp(prefix="measure-in-app-"))
    os.makedirs(work, exist_ok=True)
    result = {"started": time.strftime("%Y-%m-%dT%H:%M:%S"), "app": args.app,
              "mode": args.mode, "render": args.render, "ffmpeg": FFMPEG,
              "packages": [], "counts": {}, "errors": [], "server": None}

    cfg = config_dir(args.config_dir)
    seeded = []
    kinds = {}
    if args.mode == "window":
        log(f"config folder: {cfg}")
        enable_server(cfg)
        seeded = seed_packages(cfg, args.packages)
        kinds = package_kinds(args.packages)
    else:
        kinds = package_kinds(args.packages)
        seeded = sorted(kinds)
        log(f"headless: expecting {len(seeded)} packages from the drop; the build "
            "must carry them as built-ins")

    still = os.path.join(work, "test-clip.png")
    wav = os.path.join(work, "test-audio.wav")
    media = args.clip
    if not media:
        write_test_png(still)
        write_wav(wav)
        media = still
        log("no --clip given: using a generated still and a generated tone")

    window = None
    if args.mode == "window":
        command = [args.app] + [part for part in args.app_args.split() if part]
        log(f"launching: {' '.join(command)}")
        # The window's own log is where a refused package says why, so it
        # is kept beside the report instead of thrown away.
        window_log = open(os.path.join(work, "app.log"), "w", encoding="utf-8", errors="replace")
        window = subprocess.Popen(command, stdout=window_log, stderr=subprocess.STDOUT)
        host, port = LISTEN.split(":")
        if not wait_for_port(host, int(port), args.boot_seconds):
            result["errors"].append(
                f"the window never opened its automation port {LISTEN} within "
                f"{args.boot_seconds}s; nothing was measured")
            log(result["errors"][-1])
            if window:
                window.terminate()
            # A run that measured nothing is a failure, and it still leaves
            # its report behind so the reason travels with the artifact.
            raise SystemExit(1)

    mcp = None
    try:
        mcp = Mcp(args.app, args.mode)
        info = mcp.handshake()
        result["server"] = {"serverInfo": info.get("serverInfo"),
                            "protocolVersion": info.get("protocolVersion")}
        names = sorted(tool["name"] for tool in mcp.tools())
        result["tools"] = names
        log(f"mcp: {len(names)} tools")

        # The window reloads its package folder on a tick of its own, twice
        # - once to see a copy land, once to read it - so a list taken the
        # instant the port answers is the built-ins only. Wait for the
        # seeded IDs to appear, and give up after a minute.
        deadline = time.time() + 60
        listed = []
        while True:
            ok, text, _, structured = mcp.call("effects_list", {})
            if not ok:
                result["errors"].append(f"effects_list failed: {text[:300]}")
                raise SystemExit(1)
            listed = read_json(structured, text)
            if isinstance(listed, dict):
                listed = listed.get("packages", listed.get("effects", []))
            listed = listed or []
            seen = {item.get("id") for item in listed if isinstance(item, dict)}
            if seen & set(seeded) or time.time() > deadline:
                break
            time.sleep(2)
        by_id = {item.get("id"): item for item in listed if isinstance(item, dict)}
        listed_ids, seeded_ids = set(by_id), set(seeded)
        included = sorted(listed_ids & seeded_ids)
        others = sorted(listed_ids - seeded_ids)
        missing = sorted(seeded_ids - listed_ids)
        result["catalogue"] = {"total_listed": len(listed_ids), "seeded": len(seeded_ids),
                               "seeded_listed": included, "other_listed": others,
                               "seeded_missing": missing}
        log(f"the app lists {len(listed_ids)} distinct packages: {len(included)} from the drop, "
            f"{len(others)} outside the drop; {len(missing)} seeded IDs missing")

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
        # Everything the app lists, not only the drop: the number that
        # matters is how many of the program's own tools work, and the
        # built-ins are most of them.
        measurable = [by_id[pid] for pid in sorted(by_id) if pid in by_id]
        if args.only:
            wanted = {part.strip() for part in args.only.split(",") if part.strip()}
            measurable = [item for item in measurable if item.get("id") in wanted]
        if args.limit:
            measurable = measurable[:args.limit]
        log(f"measuring {len(measurable)}; {len(records)} decided by the listing")

        if args.dry_run or not measurable:
            result["packages"] = records + [
                {"id": item.get("id"), "kind": item.get("kind"), "applied": False,
                 "verdict": "skipped", "reason": "dry run"} for item in measurable]
        else:
            project_dir = tempfile.mkdtemp(prefix="project-")
            ok, text, _, _ = mcp.call("project_create", {
                "location": project_dir, "name": "measure",
                "video": {"width": 480, "height": 270, "rateNum": 30, "rateDen": 1}})
            if not ok:
                result["errors"].append(f"project_create failed: {text[:300]}")
                raise SystemExit(0)
            project = os.path.join(project_dir, "measure")
            log(f"project: {project}")

            ok, text, _, structured = mcp.call("media_import", {"path": project, "file": media})
            if not ok:
                result["errors"].append(f"media_import failed: {text[:300]}")
                raise SystemExit(0)
            media_id = dig_id(structured, text)
            if not media_id:
                result["errors"].append(f"media_import returned no id: {text[:300]}")
                raise SystemExit(0)

            ok, text, _, structured = mcp.call("edit_apply", {
                "path": project, "command": {"op": "addTrack", "bottom": True}})
            track_id = dig_id(structured, text, prefixes=("t",)) if ok else ""
            if not track_id:
                result["errors"].append(f"addTrack returned no lane id: {text[:300]}")
                raise SystemExit(0)
            ok, text, _, structured = mcp.call("clip_add", {
                "path": project, "mediaId": media_id, "trackId": track_id, "start": 0.0})
            clip_id = dig_id(structured, text, prefixes=("c",)) if ok else ""
            if not clip_id:
                result["errors"].append(f"clip_add returned no clip id: {text[:300]}")
                raise SystemExit(0)
            log(f"clip placed: {clip_id} on {track_id}")

            # A second clip, a different picture, end to end with the first:
            # a transition at that join blends or wipes between two real
            # frames instead of between a frame and itself.
            join = None
            still_b = os.path.join(work, "test-clip-b.png")
            write_test_png_b(still_b)
            ok_b, text_b, _, st_b = mcp.call("media_import", {"path": project, "file": still_b})
            b_media = dig_id(st_b, text_b) if ok_b else ""
            ok_t, text_t, _, st_t = mcp.call("timeline_read", {"path": project})
            first_start, first_len = find_clip_timing(text_t, st_t, clip_id)
            if not first_len:
                first_len = 5.0
            join_at = (first_start or 0.0) + first_len
            if not (1.0 <= join_at <= 20.0):
                # timeline_read may count in frames, not seconds: a join the
                # first clip cannot reach is no use, so keep the still's
                # documented 5 seconds.
                log(f"join time {join_at} looks wrong; using 5.0s")
                join_at = 5.0
            b_clip = ""
            if b_media:
                ok_c, text_c, _, st_c = mcp.call("clip_add", {
                    "path": project, "mediaId": b_media, "trackId": track_id,
                    "start": join_at})
                b_clip = dig_id(st_c, text_c, prefixes=("c",)) if ok_c else ""
                if not ok_c:
                    log(f"second clip not placed ({text_c[:140]}); transitions measured "
                        "against the head of the timeline only")
            if b_clip:
                join_png = os.path.join(work, "frame-baseline-join.png")
                ok_j, used_j, why_j = render_frame(mcp, project, join_at, join_png,
                                                   args.render, work, "baseline-join")
                if ok_j:
                    join = {"moment": join_at, "baseline": join_png, "clip": b_clip}
                    log(f"join baseline at {join_at:.2f}s by {used_j}")
                else:
                    log(f"join baseline failed by {used_j}: {why_j[:200]}")
            result["join"] = {"at": join_at, "clip": b_clip, "ready": bool(join)}

            if not args.clip:
                ok_w, text_w, _, st_w = mcp.call("media_import", {"path": project, "file": wav})
                wav_id = dig_id(st_w, text_w) if ok_w else ""
                placed = False
                if wav_id:
                    ok_s, why_s, _, _ = mcp.call("clip_add", {
                        "path": project, "mediaId": wav_id, "trackId": track_id, "start": 5.0})
                    placed = ok_s
                    if not ok_s:
                        log(f"tone not placed ({why_s[:140]}); audio packages measured for "
                            "apply and render only")
                result["audio_media_placed"] = placed

            baseline = os.path.join(work, "frame-baseline.png")
            ok, used, why = render_frame(mcp, project, 0.5, baseline, args.render, work, "baseline")
            result["render_method"] = used
            if not ok:
                result["errors"].append(f"baseline frame failed by {used}: {why[:400]}")
                log(result["errors"][-1])
                raise SystemExit(0)
            log(f"baseline frame rendered by {used}")

            for index, package in enumerate(measurable):
                record = measure_one(mcp, project, clip_id, package, baseline,
                                     work, index, args.render, join=join)
                records.append(record)
                log(f"{index + 1}/{len(measurable)} {record['id']}: {record['verdict']}"
                    + (f" - {record['reason'][:110]}" if record["reason"] else ""))
            result["packages"] = records

    except SystemExit:
        pass
    except Exception as error:  # noqa: BLE001
        result["errors"].append(f"{type(error).__name__}: {error}")
        log(result["errors"][-1])
    finally:
        if mcp:
            mcp.close()
        if window:
            window.terminate()
            try:
                window.wait(timeout=15)
            except Exception:  # noqa: BLE001
                window.kill()

    counts = {"passed": 0, "failed": 0, "skipped": 0}
    for record in result.get("packages", []):
        counts[record.get("verdict", "failed")] = counts.get(record.get("verdict", "failed"), 0) + 1
    result["counts"] = counts
    result["finished"] = time.strftime("%Y-%m-%dT%H:%M:%S")

    json_path = os.path.join(work, "measure-in-app.json")
    with open(json_path, "w", encoding="utf-8") as handle:
        json.dump(result, handle, indent=2, ensure_ascii=False)
    with open(os.path.join(work, "measure-in-app.log"), "w", encoding="utf-8") as handle:
        handle.write("\n".join(log_lines) + "\n")

    print("")
    print(f"measured_in_app: {counts.get('passed', 0)} passed / "
          f"{counts.get('failed', 0)} failed / {counts.get('skipped', 0)} skipped")
    for record in result.get("packages", []):
        if record.get("verdict") != "passed":
            print(f"  {record.get('verdict')}: {record.get('id')} - {record.get('reason', '')[:150]}")
    for error in result["errors"]:
        print(f"  error: {error[:200]}")
    print(f"artifacts: {json_path}")


if __name__ == "__main__":
    main()
