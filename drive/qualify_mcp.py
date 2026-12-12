"""Qualify tools over the app's own MCP server: no window, no GPU, no mouse.

Stage 1 (--dump): start the server, print every tool and its input schema, so
the sweep is written against what the build really exposes.
Stage 2 (--sweep): create a project, import a real clip, then for every effect
id from effects_list apply it to the clip, render a preview frame, and compare
that frame with the untouched one. One ledger row per tool.

Usage:
  python3 qualify_mcp.py --exe "C:\\app\\concat.exe" --clip "C:\\clips\\real.mp4" --out out --dump
  python3 qualify_mcp.py --exe ... --clip ... --out out --sweep
"""
import json, os, subprocess, sys, threading, time
import numpy as np
from PIL import Image


class Mcp:
    def __init__(self, argv):
        self.p = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE, text=True, bufsize=1)
        self.n = 0
        self.lock = threading.Lock()

    def _send(self, obj):
        self.p.stdin.write(json.dumps(obj) + "\n")
        self.p.stdin.flush()

    def request(self, method, params=None, timeout=600):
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

    def call(self, name, args, timeout=600):
        r = self.request("tools/call", {"name": name, "arguments": args}, timeout)
        # MCP returns content blocks; the app returns JSON text in the first one
        for block in r.get("content", []):
            if block.get("type") == "text":
                try:
                    return json.loads(block["text"])
                except json.JSONDecodeError:
                    return block["text"]
        return r

    def close(self):
        try:
            self.p.stdin.close()
        except Exception:
            pass
        self.p.terminate()


def start(exe, mode="headless"):
    argv = [exe, "--mcp", mode] if exe.lower().endswith(".exe") else [exe]
    m = Mcp(argv)
    m.request("initialize", {"protocolVersion": "2025-06-18",
                             "capabilities": {},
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


def frame_of(res, outdir, name):
    """preview_frame returns either an image block or a path; handle both."""
    if isinstance(res, dict) and res.get("path") and os.path.exists(res["path"]):
        return res["path"]
    if isinstance(res, str) and os.path.exists(res):
        return res
    p = os.path.join(outdir, name)
    if isinstance(res, dict) and res.get("png"):
        import base64
        open(p, "wb").write(base64.b64decode(res["png"]))
        return p
    return None


def diff(a_path, b_path):
    a = np.asarray(Image.open(a_path).convert("RGB")).astype(np.float32)
    b = np.asarray(Image.open(b_path).convert("RGB")).astype(np.float32)
    if a.shape != b.shape:
        return 1.0
    return float(np.abs(a - b).mean() / 255.0)


def sweep(m, clip, outdir, limit=None):
    os.makedirs(outdir, exist_ok=True)
    proj = os.path.join(outdir, "proj")
    os.makedirs(proj, exist_ok=True)
    m.call("project_create", {"path": proj, "name": "qualify"})
    m.call("media_import", {"path": proj, "file": clip})
    tl = m.call("timeline_read", {"path": proj})
    print("timeline:", json.dumps(tl)[:300])
    # the clip id comes back from timeline_read; the sweep uses the first clip
    clips = tl.get("clips") or tl.get("timeline", {}).get("clips") or []
    if not clips:
        raise RuntimeError("no clip on the timeline after import")
    clip_id = clips[0].get("id")
    base = frame_of(m.call("preview_frame", {"path": proj}), outdir, "base.png")
    ledger = open(os.path.join(outdir, "ledger.csv"), "w", encoding="utf-8")
    ledger.write("tool,kind,category,diff,verdict,note\n")
    tools = m.call("effects_list", {})
    items = tools if isinstance(tools, list) else tools.get("effects", [])
    print(f"{len(items)} tools in the catalogue")
    rows = 0
    for t in items[: limit or len(items)]:
        tid, kind = t.get("id"), t.get("kind")
        params = {p["key"]: p.get("default") for p in t.get("parameters", [])}
        patch = {"path": proj, "clipId": clip_id}
        if kind == "transition":
            patch["transitionIn"] = {"id": tid, "duration": 0.6}
        elif kind == "audio":
            patch["filters"] = [{"id": tid, "params": params}]
        else:
            patch["videoEffects"] = [{"id": tid, "params": params}]
        note = ""
        try:
            m.call("clip_update", patch)
            shot = frame_of(m.call("preview_frame", {"path": proj}), outdir, f"{tid}.png")
            d = diff(base, shot) if shot and base else 0.0
            verdict = "pass" if d > 0.002 else "fail"
        except Exception as e:
            d, verdict, note = 0.0, "error", str(e)[:120]
        ledger.write(f"{tid},{kind},{t.get('category','')},{d:.5f},{verdict},{note}\n")
        ledger.flush()
        rows += 1
        # leave the clip clean for the next tool
        try:
            m.call("clip_update", {"path": proj, "clipId": clip_id,
                                   "videoEffects": [], "filters": [], "transitionIn": None})
        except Exception:
            pass
    ledger.close()
    print(f"wrote {rows} rows to {os.path.join(outdir, 'ledger.csv')}")


if __name__ == "__main__":
    a = dict(zip(sys.argv[1::2], sys.argv[2::2]))
    m = start(a.get("--exe", "concat"))
    try:
        if "--dump" in sys.argv:
            dump(m)
        else:
            sweep(m, a["--clip"], a.get("--out", "out"), int(a["--limit"]) if "--limit" in a else None)
    finally:
        m.close()
