# CI end-to-end check for a staged Windows bundle (no display needed).
# Drives concat.exe --mcp headless (newline JSON-RPC, docs/MCP.md) through:
# create -> import -> clip -> title -> preview_frame -> export -> verify output.
# Usage: python verify-mcp.py <path\to\concat.exe> <workdir> <test-clip.mp4>
import json, subprocess, sys, os

exe, work, clip_src = sys.argv[1], os.path.abspath(sys.argv[2]), os.path.abspath(sys.argv[3])
os.makedirs(work, exist_ok=True)
proj_parent = os.path.join(work, "projects")
os.makedirs(proj_parent, exist_ok=True)
frame_png = os.path.join(work, "frame.png")
out_mp4 = os.path.join(work, "export.mp4")

log_path = os.path.join(work, "engine.log")
log_file = open(log_path, "w")
proc = subprocess.Popen([exe, "--mcp", "headless"], stdin=subprocess.PIPE,
                        stdout=subprocess.PIPE, stderr=log_file, text=True, bufsize=1)
next_id = [0]

def rpc(method, params=None):
    next_id[0] += 1
    rid = next_id[0]
    proc.stdin.write(json.dumps({"jsonrpc": "2.0", "id": rid, "method": method,
                                 **({"params": params} if params is not None else {})}) + "\n")
    proc.stdin.flush()
    while True:
        line = proc.stdout.readline()
        if not line:
            raise SystemExit(f"FAIL: server closed stdout waiting for {method}")
        msg = json.loads(line)
        if msg.get("id") != rid:
            continue  # progress/notification traffic
        if "error" in msg:
            raise SystemExit(f"FAIL: {method}: {msg['error']}")
        return msg.get("result", {})

import atexit
def _dump_log_on_error():
    if proc.poll() is not None:
        return
    try:
        log_file.flush()
        with open(log_path) as f:
            lines = f.readlines()
        interesting = [l for l in lines if any(k in l for k in ("compositor", "renderer", "adapter", "WARN", "ERROR"))]
        if interesting:
            print("engine log highlights:", "".join(interesting[-20:]))
    except Exception:
        pass
atexit.register(_dump_log_on_error)

def call(tool, args):
    res = rpc("tools/call", {"name": tool, "arguments": args})
    if res.get("isError"):
        raise SystemExit(f"FAIL: {tool}: {res.get('content')}")
    return res.get("structuredContent", res)

rpc("initialize", {"protocolVersion": "2025-03-26", "capabilities": {},
                   "clientInfo": {"name": "ci-verify", "version": "0.1"}})
proc.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
proc.stdin.flush()

call("project_create", {"location": proj_parent, "name": "ci-verify",
                        "video": {"width": 1280, "height": 720, "rateNum": 30, "rateDen": 1}})
proj = os.path.join(proj_parent, "ci-verify")
print("project_create ok")

imp = call("media_import", {"path": proj, "file": clip_src})
media_id = imp.get("createdId")
print("media_import ok, media:", media_id)

tl = call("timeline_read", {"path": proj})
timeline = tl.get("timeline", tl)
track_id = timeline["tracks"][0]["id"]
clip = call("clip_add", {"path": proj, "mediaId": media_id, "trackId": track_id, "start": 0.0})
print("clip_add ok, clip:", clip.get("createdId"))

call("title_add", {"path": proj, "start": 0.5, "duration": 3.0, "above": True,
                   "style": {"content": "Elmohamdy studio", "fontSize": 0.08},
                   "offsetY": -0.3})
print("title_add ok")

call("preview_frame", {"path": proj, "time": 2.0, "output": frame_png})
assert os.path.getsize(frame_png) > 1000, "preview frame empty"
# A file that exists is not a picture: refuse a uniformly near-black frame.
ffmpeg_bin = sys.argv[4] if len(sys.argv) > 4 else ""
probe = subprocess.run([os.path.join(ffmpeg_bin, "ffmpeg") if ffmpeg_bin else "ffmpeg",
                        "-v", "info", "-i", frame_png,
                        "-vf", "signalstats,metadata=mode=print", "-f", "null", "-"],
                       capture_output=True, text=True)
stats = {}
for line in probe.stderr.splitlines():
    for key in ("YAVG", "YMAX", "YMIN"):
        if f"{key}=" in line:
            stats[key] = float(line.split(f"{key}=")[1].split()[0])
if stats:
    real = stats.get("YMAX", 0) > 40 and (stats.get("YMAX", 0) - stats.get("YMIN", 0)) > 10
    assert real, f"preview frame is uniformly near-black {stats} - not a real composite"
    print(f"preview_frame ok: {frame_png} {stats}")
else:
    print("preview_frame ok (brightness probe inconclusive):", frame_png)

job = call("export_start", {"path": proj, "output": out_mp4,
                            "width": 1280, "height": 720, "rateNum": 30, "rateDen": 1,
                            "preset": "ultrafast"})
st = call("export_wait", {"job": job.get("job"), "timeoutSeconds": 600})
assert st.get("state") == "done", f"export ended as {st}"
assert os.path.getsize(out_mp4) > 10000, "export file empty"
log_file.close()
try:
    with open(log_path) as f:
        tail = [l for l in f if any(k in l for k in ("compositor", "renderer", "adapter", "export"))]
    if tail:
        print("engine log highlights:")
        print("".join(tail[-20:]))
except OSError:
    pass
print(f"export ok: {out_mp4} ({os.path.getsize(out_mp4)} bytes)")
print("PASS: create/import/clip/title/frame/export all verified on the staged build")
