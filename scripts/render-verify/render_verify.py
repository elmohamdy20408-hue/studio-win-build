#!/usr/bin/env python3
"""Render check for the overlay cards: one real clip per card, through the
engine's own API. For each fixture in commands/*.json it creates a 1080x1920
project, imports the clip, applies the card command, then
  1. asks the engine for the true frame at several instants (preview.frame),
  2. exports the project to MP4 (export.run),
  3. decodes the same instants from the MP4 and compares them to the
     preview frames (preview == export),
and writes PNGs, the MP4s and results.json to the output folder.
Exit status is non-zero if any card fails. The comparison is a gate for
"preview equals export"; whether a card LOOKS right is for a person to
judge from the uploaded PNGs.

usage: render_verify.py CLIP OUTDIR [CONCAT_CLI]
Needs: ffmpeg on PATH, Pillow and numpy.
"""
import json, os, subprocess, sys, glob, time
import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
TIMES = [0.25, 0.8, 1.3, 2.0, 3.0, 4.2]
MAX_MEAN_DIFF = 2.0      # mean absolute difference per channel, 0..255
MAX_P99_DIFF = 24        # 99th percentile of per-pixel max-channel difference


class Api:
    def __init__(self, cli):
        self.p = subprocess.Popen([cli, "api"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  text=True, bufsize=1)
        self.n = 0

    def call(self, method, params=None, wait_event=None):
        self.n += 1
        mid = self.n
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": mid, "method": method,
                                       "params": params or {}}) + "\n")
        self.p.stdin.flush()
        result, done = None, wait_event is None
        while not (result is not None and done):
            line = self.p.stdout.readline()
            if not line:
                raise RuntimeError(f"api closed during {method}")
            msg = json.loads(line)
            if msg.get("id") == mid:
                if "error" in msg:
                    raise RuntimeError(f"{method}: {msg['error']}")
                result = msg.get("result", {})
            elif wait_event and msg.get("method") == wait_event:
                done = True
            elif msg.get("method") == "export.failed":
                raise RuntimeError(f"export failed: {msg}")
        return result

    def close(self):
        try:
            self.p.stdin.close()
            self.p.wait(timeout=20)
        except Exception:
            self.p.kill()


def find_media_id(doc):
    doc = doc.get("document", doc)
    return doc["media"][0]["id"]


def frame_diff(a_path, b_path):
    a = np.asarray(Image.open(a_path).convert("RGB"), dtype=np.int16)
    b = np.asarray(Image.open(b_path).convert("RGB"), dtype=np.int16)
    if a.shape != b.shape:
        return None, None
    d = np.abs(a - b)
    return float(d.mean()), float(np.percentile(d.max(axis=2), 99))


def run_one(cli, clip, fixture, out):
    name = os.path.splitext(os.path.basename(fixture))[0]
    work = os.path.join(out, name)
    os.makedirs(work, exist_ok=True)
    api = Api(cli)
    res = {"card": name, "ok": False, "frames": []}
    try:
        project = os.path.join(work, "project")
        api.call("project.create", {"location": work, "name": "project",
                                    "video": {"width": 1080, "height": 1920}})
        try:
            api.call("project.setVideo", {"path": project, "width": 1080, "height": 1920})
        except Exception as err:  # create already took the size
            res["setVideo_note"] = str(err)
        api.call("media.import", {"path": project, "file": clip})
        media = find_media_id(api.call("project.document", {"path": project}))
        api.call("edit.apply", {"path": project, "command":
                 {"op": "addClipAtFirstFree", "mediaId": media, "start": 0.0}})
        command = json.load(open(fixture))
        reply = api.call("edit.apply", {"path": project, "command": command})
        res["apply"] = reply
        for t in TIMES:
            api.call("preview.frame", {"path": project, "time": t,
                                       "output": os.path.join(work, f"preview_{t:.2f}.png")})
        mp4 = os.path.join(work, f"{name}.mp4")
        api.call("export.run", {"path": project, "output": mp4}, wait_event="export.done")
        api.call("project.save", {"path": project})
        ok = True
        for t in TIMES:
            export_png = os.path.join(work, f"export_{t:.2f}.png")
            subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-ss", f"{t:.3f}", "-i", mp4,
                            "-frames:v", "1", export_png], check=True)
            mean, p99 = frame_diff(os.path.join(work, f"preview_{t:.2f}.png"), export_png)
            good = mean is not None and mean <= MAX_MEAN_DIFF and p99 <= MAX_P99_DIFF
            ok &= good
            res["frames"].append({"t": t, "mean_diff": mean, "p99_diff": p99, "ok": good})
        res["ok"] = ok
    except Exception as err:
        res["error"] = str(err)
    finally:
        api.close()
    return res


def main():
    clip, out = sys.argv[1], sys.argv[2]
    cli = sys.argv[3] if len(sys.argv) > 3 else "target/release/concat-cli"
    os.makedirs(out, exist_ok=True)
    results = [run_one(cli, clip, f, out)
               for f in sorted(glob.glob(os.path.join(HERE, "commands", "*.json")))]
    json.dump(results, open(os.path.join(out, "results.json"), "w"), indent=2)
    for r in results:
        print(("PASS " if r["ok"] else "FAIL ") + r["card"], r.get("error", ""))
    sys.exit(0 if all(r["ok"] for r in results) else 1)


if __name__ == "__main__":
    main()
