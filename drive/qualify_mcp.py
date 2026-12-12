"""Qualify the tool catalogue over the app's own MCP server.

No window, no mouse, no GPU needed for the verdict: every tool is applied to a
real clip through clip_update, the project state is read back to prove the
filter is on the clip, and a preview frame is compared when the renderer can
draw one. A sample is exported to a file to prove the result reaches disk.

  python qualify_mcp.py --exe concat.exe --dump
  python qualify_mcp.py --exe concat.exe --clip real.mp4 --out out --probe
  python qualify_mcp.py --exe concat.exe --clip real.mp4 --out out --sweep
  python qualify_mcp.py --exe concat.exe --clip real.mp4 --out out --sweep --limit 20 --export-every 10
"""
import base64, json, os, shutil, subprocess, sys, threading, time

try:
    import numpy as np
    from PIL import Image
    HAVE_PIL = True
except Exception:
    HAVE_PIL = False


class Mcp:
    def __init__(self, argv):
        self.p = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE, text=True, bufsize=1)
        self.n = 0
        self.lock = threading.Lock()

    def _send(self, obj):
        self.p.stdin.write(json.dumps(obj) + "\n")
        self.p.stdin.flush()

    def request(self, method, params=None, timeout=900):
        self.n += 1
        rid = self.n
        self._send({"jsonrpc": "2.0", "id": rid, "method": method, "params": params or {}})
        end = time.time() + timeout
        while time.time() < end:
            line = self.p.stdout.readline()
            if not line:
                raise RuntimeError("server closed the stream: " + self.p.stderr.read()[-800:])
            line = line.strip()
            if not line:
                continue
            try:
                msg = json.loads(line)
            except json.JSONDecodeError:
                continue
            if msg.get("id") == rid:
                if "error" in msg:
                    raise RuntimeError(f"{method}: {msg['error']}")
                return msg.get("result")
        raise TimeoutError(method)

    def notify(self, method, params=None):
        self._send({"jsonrpc": "2.0", "method": method, "params": params or {}})

    def call(self, name, args, timeout=900):
        r = self.request("tools/call", {"name": name, "arguments": args}, timeout)
        for block in r.get("content", []):
            if block.get("type") == "text":
                try:
                    return json.loads(block["text"])
                except json.JSONDecodeError:
                    return block["text"]
            if block.get("type") in ("image", "resource"):
                return r
        return r

    def close(self):
        try:
            self.p.stdin.close()
        except Exception:
            pass
        self.p.terminate()


def as_json(value):
    """MCP hands back text blocks; some are JSON, some are prose."""
    if isinstance(value, (dict, list)):
        return value
    if isinstance(value, str):
        try:
            return json.loads(value)
        except Exception:
            return None
    return None


def start(exe, mode="headless"):
    argv = [exe, "--mcp", mode] if exe.lower().endswith(".exe") else [exe]
    m = Mcp(argv)
    m.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                             "clientInfo": {"name": "qualify", "version": "1"}})
    m.notify("notifications/initialized")
    return m


def dump(m):
    tools = m.request("tools/list").get("tools", [])
    print(f"{len(tools)} tools")
    for t in tools:
        req = t.get("inputSchema", {}).get("required", [])
        print(f"\n## {t['name']}  required={req}")
        print("   " + (t.get("description") or "").split("\n")[0][:160])
        props = t.get("inputSchema", {}).get("properties", {})
        for k, v in list(props.items())[:12]:
            print(f"     - {k}: {v.get('type')} {str(v.get('description',''))[:90]}")


def probe(m, clip, outdir):
    """What the first three calls really hand back, written down as they came."""
    os.makedirs(outdir, exist_ok=True)
    # the API writes only under the user's home; a project elsewhere is refused
    loc = os.path.join(os.path.expanduser("~"), "qualify-projects")
    os.makedirs(loc, exist_ok=True)
    proj = os.path.join(loc, "qualify")
    raw = {}
    for label, name, args in [
        ("project_create", "project_create", {"location": loc, "name": "qualify"}),
        ("media_import", "media_import", {"path": proj, "file": clip}),
        ("timeline_read", "timeline_read", {"path": proj}),
    ]:
        try:
            raw[label] = m.call(name, args)
        except Exception as e:
            raw[label] = {"error": str(e)}
    open(os.path.join(outdir, "raw.json"), "w", encoding="utf-8").write(json.dumps(raw, indent=1, default=str))
    for k, v in raw.items():
        print("##", k, "->", json.dumps(v, default=str)[:900])


def diff(a_path, b_path):
    if not HAVE_PIL or not a_path or not b_path:
        return None
    try:
        a = np.asarray(Image.open(a_path).convert("RGB")).astype(np.float32)
        b = np.asarray(Image.open(b_path).convert("RGB")).astype(np.float32)
        if a.shape != b.shape:
            return 1.0
        return float(np.abs(a - b).mean() / 255.0)
    except Exception:
        return None


def shot(m, proj, outdir, name):
    """preview_frame either writes the file it was given, hands the picture
    back inline, or names a path of its own: take whichever came."""
    home_dir = os.path.join(os.path.expanduser("~"), "qualify-frames")
    os.makedirs(home_dir, exist_ok=True)
    path = os.path.join(home_dir, name)
    try:
        # a small frame renders in a fraction of the time on the CPU, and the
        # difference an effect makes is the same at 640x360
        r = m.call("preview_frame", {"path": proj, "time": 1.0, "output": path,
                                     "width": 640, "height": 360}, timeout=300)
    except Exception as e:
        with open(os.path.join(outdir, "preview-errors.txt"), "a", encoding="utf-8") as f:
            f.write(f"{name}: {e}\n")
        return None
    if os.path.exists(path):
        try:
            shutil.copy(path, os.path.join(outdir, name))
        except Exception:
            pass
        return path
    if isinstance(r, str) and os.path.exists(r):
        return r
    if isinstance(r, dict):
        blocks = r.get("content") or []
        for b in blocks:
            if b.get("type") == "image" and b.get("data"):
                open(path, "wb").write(base64.b64decode(b["data"]))
                return path
            if b.get("type") == "text":
                text = b.get("text") or ""
                if os.path.exists(text.strip()):
                    return text.strip()
    with open(os.path.join(outdir, "preview-raw.txt"), "a", encoding="utf-8") as f:
        f.write(f"{name}: {json.dumps(r, default=str)[:800]}\n")
    return None


def clip_of(m, proj):
    tl = as_json(m.call("timeline_read", {"path": proj})) or {}
    clips = tl.get("clips") or tl.get("timeline", {}).get("clips") or []
    return clips[0] if clips else None


def sweep(m, clip, outdir, limit=None, export_every=10):
    os.makedirs(outdir, exist_ok=True)
    # the API writes only under the user's home; a project elsewhere is refused
    loc = os.path.join(os.path.expanduser("~"), "qualify-projects")
    os.makedirs(loc, exist_ok=True)
    proj = os.path.join(loc, "qualify")

    m.call("project_create", {"location": loc, "name": "qualify"})
    imp = as_json(m.call("media_import", {"path": proj, "file": clip})) or {}
    media_id = imp.get("createdId") or imp.get("id")
    tl = as_json(m.call("timeline_read", {"path": proj})) or {}
    tracks = tl.get("tracks") or tl.get("timeline", {}).get("tracks") or []
    if not tracks:
        open(os.path.join(outdir, "timeline-raw.txt"), "w", encoding="utf-8").write(
            json.dumps({"import": imp, "timeline": tl}, indent=1, default=str))
        raise RuntimeError("no track in the new project: " + json.dumps(tl, default=str)[:300])
    track_id = tracks[0].get("id")
    m.call("clip_add", {"path": proj, "mediaId": media_id, "trackId": track_id, "start": 0})
    first = clip_of(m, proj)
    if not first:
        raise RuntimeError("no clip on the timeline after clip_add")
    clip_id = first.get("id")
    print("clip:", clip_id, "media:", media_id, "track:", track_id)

    base = shot(m, proj, outdir, "base.png")
    print("baseline frame:", base)

    tools = as_json(m.call("effects_list", {})) or {}
    items = tools if isinstance(tools, list) else tools.get("effects", [])
    print(f"{len(items)} tools in the catalogue")
    if limit:
        items = items[:limit]

    ledger = open(os.path.join(outdir, "ledger.csv"), "w", encoding="utf-8")
    ledger.write("tool,kind,category,applied,diff,verdict,note\n")
    counts = {"pass": 0, "state-only": 0, "fail": 0}
    exports = 0
    for i, t in enumerate(items):
        tid, kind = t.get("id"), t.get("kind")
        params = {p["key"]: p.get("default") for p in (t.get("parameters") or []) if p.get("key")}
        patch = {"path": proj, "clipId": clip_id, "patch": {}}
        if kind == "transition":
            patch["patch"]["transitionIn"] = {"id": tid, "duration": 0.6}
        elif kind == "audio":
            patch["patch"]["filters"] = [{"id": tid, "params": params}]
        else:
            patch["patch"]["videoEffects"] = [{"id": tid, "params": params}]
        applied, note, d, verdict = False, "", None, "fail"
        try:
            m.call("clip_update", patch)
            now = clip_of(m, proj) or {}
            # filters and effects land in clip.effects, audio in clip.filters,
            # and a transition is the clip's single transitionIn
            ids = list(now.get("effects") or [])
            ids += [f.get("id") for f in (now.get("filters") or []) if isinstance(f, dict)]
            # audio tools are stored on the clip as audioFilters
            ids += [x for x in (now.get("audioFilters") or []) if isinstance(x, str)]
            tr = now.get("transitionIn")
            if isinstance(tr, dict) and tr.get("id"):
                ids.append(tr.get("id"))
            applied = any(str(x).startswith(tid) for x in ids if x)
        except Exception as e:
            note = str(e)[:120].replace(",", ";")
        if not applied and kind == "audio":
            # the audio filters land somewhere of their own: write the clip as
            # it stands so the key is known rather than guessed
            try:
                now = clip_of(m, proj) or {}
                open(os.path.join(outdir, f"clip-audio-{tid}.json"), "w", encoding="utf-8").write(
                    json.dumps(now, indent=1, default=str))
            except Exception:
                pass
        if applied:
            frame = shot(m, proj, outdir, f"{tid}.png")
            d = diff(base, frame)
            if d is not None and d > 0.002:
                verdict = "pass"
            else:
                verdict = "state-only"
                note = (note + "; " if note else "") + ("no frame drawn" if d is None else "frame unchanged")
        counts[verdict] = counts.get(verdict, 0) + 1
        if export_every and applied and (i % export_every == 0):
            try:
                home_out = os.path.join(os.path.expanduser("~"), "qualify-exports")
                os.makedirs(home_out, exist_ok=True)
                out = os.path.join(home_out, f"export-{tid}.mp4")
                job = as_json(m.call("export_start", {"path": proj, "output": out})) or {}
                m.call("export_wait", {"path": proj, "job": job.get("job")}, timeout=1800)
                if os.path.exists(out) and os.path.getsize(out) > 1000:
                    exports += 1
                    try:
                        shutil.copy(out, os.path.join(outdir, f"export-{tid}.mp4"))
                    except Exception:
                        pass
            except Exception as e:
                note = (note + "; " if note else "") + "export: " + str(e)[:80].replace(",", ";")
        ledger.write(f"{tid},{kind},{t.get('category','')},{int(applied)},{'' if d is None else f'{d:.5f}'},{verdict},{note}\n")
        ledger.flush()
        try:
            m.call("clip_update", {"path": proj, "clipId": clip_id,
                                   "patch": {"videoEffects": [], "filters": [], "transitionIn": None}})
        except Exception:
            pass
    ledger.close()
    summary = {"tools": len(items), **counts, "exports": exports, "baseline": bool(base)}
    open(os.path.join(outdir, "summary.json"), "w", encoding="utf-8").write(json.dumps(summary, indent=1))
    print("summary:", json.dumps(summary))


if __name__ == "__main__":
    a = dict(zip(sys.argv[1::2], sys.argv[2::2]))
    m = start(a.get("--exe", "concat"))
    try:
        if "--dump" in sys.argv:
            dump(m)
        elif "--probe" in sys.argv:
            probe(m, a["--clip"], a.get("--out", "out"))
        else:
            sweep(m, a["--clip"], a.get("--out", "out"),
                  int(a["--limit"]) if "--limit" in a else None,
                  int(a.get("--export-every", "10")))
    finally:
        m.close()
