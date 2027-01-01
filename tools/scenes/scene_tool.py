#!/usr/bin/env python3
"""Scene renderer: data in, timeline-ready clip out.

ARABIC RULE, read before adding a scene.
Any scene that moves individual Arabic letters must be checked against the joined
form before it counts as built. Arabic letters change shape and join their
neighbours, so per-letter motion breaks the word: the split-flap board showed
القاهرة as isolated glyphs in the wrong reading order. Word-level or
joined-cluster flaps are the honest default; per-letter motion is Latin only.

DELIVERY SHAPE
A scene renders to a clip that is imported into the timeline like footage:
  - 1920x1080 and 1080x1920 (--aspect both)
  - exactly the stated duration (pose count is derived from it, so 3.0 means 3.0)
  - an opaque background colour, or real alpha (--bg none) captured through the
    DevTools protocol with omitBackground, which is the only path that keeps
    transparency; Chrome's --screenshot flag returns an opaque PNG.

  python3 scene_tool.py <scene> <out-basename> [--data f.csv|f.json]
                        [--bg #101820|none] [--duration 3.0] [--fps 30]
                        [--aspect both|16x9|9x16]
"""
import argparse, base64, csv, json, os, shutil, subprocess, tempfile
import cdp

HERE = os.path.dirname(os.path.abspath(__file__))
CHROME = cdp.find_chrome()
SIZES = {"16x9": (1920, 1080), "9x16": (1080, 1920)}

def find_encoder(named=None):
    """The ffmpeg this render encodes with, resolved rather than assumed.

    `ffmpeg` on its own is found on the system's PATH, and a freshly installed
    copy of the application has nothing called ffmpeg on PATH: the encoder
    ships beside the executable and nobody told the renderer where. The failure
    that produced was a FileNotFoundError on the last step of every scene, with
    no clip and no sentence saying why.

    In order: a path handed in by the caller, then beside the application's own
    executable, then beside this script, then PATH. Failing all four is an
    error that names every place it looked, because a search that fails
    silently is worse than no search.
    """
    looked = []
    if named:
        looked.append(named)
        if os.path.isfile(named):
            return named
    here = os.path.dirname(os.path.abspath(__file__))
    beside_script = os.path.join(here, "ffmpeg.exe" if os.name == "nt" else "ffmpeg")
    looked.append(beside_script)
    if os.path.isfile(beside_script):
        return beside_script
    on_path = shutil.which("ffmpeg")
    looked.append("ffmpeg on PATH")
    if on_path:
        return on_path
    raise SystemExit("no ffmpeg: looked at " + ", ".join(looked))



def load_data(path, kind):
    if not path:
        return {}
    if path.endswith(".json"):
        return json.load(open(path, encoding="utf-8"))
    rows = [r for r in csv.reader(open(path, encoding="utf-8")) if any(c.strip() for c in r)]
    head, body = rows[0], rows[1:]
    if kind == "line":
        return {"series": [{"l": r[0].strip(), "v": float(r[1])} for r in body], "title": head[1].strip()}
    if kind == "donut":
        return {"parts": [{"l": r[0].strip(), "v": float(r[1]), "c": r[2].strip() if len(r) > 2 else "#1B2338"} for r in rows], "unit": "نسبة"}
    if kind == "steps":
        return {"steps": [{"l": r[0].strip(), "t": r[1].strip() if len(r) > 1 else ""} for r in body]}
    if kind == "items":
        return {"items": [{"l": r[0].strip(), "v": float(r[1])} for r in body]}
    if kind == "rows":
        return {"rows": [{"l": r[0].strip(), "v": float(r[1])} for r in rows]}
    if kind == "list":
        return {"items": [{"n": r[0].strip(), "l": r[1].strip()} for r in body]}
    return {}


def data_uri(path):
    import base64, mimetypes
    mime = mimetypes.guess_type(path)[0] or "image/png"
    return f"data:{mime};base64," + base64.b64encode(open(path, "rb").read()).decode()


FACE_FILES = (("Tajawal-Regular.ttf", 400), ("Tajawal-Black.ttf", 900))


def find_fonts():
    """The display faces shipped with the application, one file per weight.

    They are inlined into the page as data URIs, the same way the picture is, so
    a clip is identical on a machine with no Arabic display font installed and
    one with several. A variable font was tried first and its weight axis was
    not applied by the canvas, which is a title card that asks for 900 and draws
    400; a file per weight has no such ambiguity.
    """
    here = os.path.dirname(os.path.abspath(__file__))
    roots = (os.path.join(here, "fonts"),
             os.path.join(os.path.dirname(os.path.dirname(here)), "fonts"))
    looked = []
    faces = []
    for name, weight in FACE_FILES:
        found = None
        for root in roots:
            candidate = os.path.join(root, name)
            looked.append(candidate)
            if os.path.isfile(candidate):
                found = candidate
                break
        if found:
            faces.append({"weight": weight, "path": found})
    return faces, looked


def font_data_uri(path):
    with open(path, "rb") as handle:
        return "data:font/ttf;base64," + base64.b64encode(handle.read()).decode("ascii")


def build_html(scene, cfg, tmp):
    src = open(os.path.join(HERE, "template.html"), encoding="utf-8").read()
    html = os.path.join(tmp, "scene.html")
    open(html, "w", encoding="utf-8").write(src.replace("__DATA__", json.dumps(cfg, ensure_ascii=False)))
    return "file://" + html


def h264_encoder(encoder):
    """The H.264 encoder this ffmpeg actually has.

    The shipped build is the BtbN lgpl-shared one, which is LGPL and therefore
    carries no libx264; libopenh264 is the one that is there. A GPL build has
    both, and x264 is preferred where it exists because -crf is a better knob
    than a bitrate. Asking the binary rather than assuming is what keeps this
    from being a silent failure on a machine with a different ffmpeg.
    """
    try:
        listed = subprocess.run([encoder, "-hide_banner", "-encoders"],
                                capture_output=True, text=True).stdout
    except OSError:
        return None
    for name in ("libx264", "libopenh264", "h264_mf"):
        if f" {name} " in listed:
            return name
    return None


def render(scene, base, data, bg, duration, fps, aspect, image=None, ffmpeg=None, font_family=None, font_weight=None, text_role=None):
    alpha = bg == "none"
    encoder = find_encoder(ffmpeg)
    probe = os.path.join(os.path.dirname(encoder), "ffprobe.exe" if os.name == "nt" else "ffprobe")
    if not os.path.isfile(probe):
        probe = shutil.which("ffprobe") or "ffprobe"
    tmp = tempfile.mkdtemp(prefix="scene-")
    cfg = {"data": data, "bg": bg, "duration": duration}
    faces, looked_for_face = find_fonts()
    cfg["font_family"] = font_family or "Tajawal"
    cfg["font_weight"] = font_weight or 900
    cfg["text_role"] = text_role or "subject"
    if faces:
        cfg["font_faces"] = [{"weight": face["weight"], "data": font_data_uri(face["path"])}
                             for face in faces]
        print("scene face: shipped " + ", ".join(
                  f"{os.path.basename(face['path'])} w{face['weight']} ({os.path.getsize(face['path'])} bytes)"
                  for face in faces)
              + f"; registry asks for {cfg['font_family']} at {cfg['font_weight']}", flush=True)
    else:
        print("scene face: nothing shipped, looked at " + ", ".join(looked_for_face)
              + "; the page will fall back and report what it got", flush=True)
    if image:
        cfg["image"] = data_uri(image)   # local file, inlined into the page: no network, nothing copied out
    url = build_html(scene, cfg, tmp)
    poses = max(2, int(round(duration * fps)))
    times = [round(duration * i / (poses - 1), 4) for i in range(poses)]
    chrome = cdp.Chrome(CHROME)
    outs = []
    try:
        for name in (["16x9", "9x16"] if aspect == "both" else [aspect]):
            w, h = SIZES[name]
            frame_dir = os.path.join(tmp, f"frames-{name}")
            os.makedirs(frame_dir, exist_ok=True)
            draws = [f"(async()=>{{await (window.IMG_READY||Promise.resolve(true));"
                     f"await (window.FONT_READY||Promise.resolve(true));"
                     f"drawFrame('{scene}',{w},{h},{t});}})()"
                     for t in times]
            _, face_report = cdp.capture(
                chrome, url, draws, w, h, frame_dir, alpha=alpha,
                report_js="(window.FONT_READY||Promise.resolve(true)).then(()=>JSON.stringify("
                          "{face:(window.FONT_REPORT?window.FONT_REPORT():null),"
                          "dropped:(window.MICRO_DROPS||[]),notes:(window.LABEL_NOTES||[])}))")
            if face_report:
                said = json.loads(face_report)
                for one in said.get("dropped") or []:
                    print("scene labels: dropped " + one, flush=True)
                for one in said.get("notes") or []:
                    print("scene labels: " + one, flush=True)
            ext = "mov" if alpha else "mp4"
            out = f"{base}-{name}.{ext}"
            enc = [encoder, "-y", "-v", "error", "-framerate", f"{poses/duration:.6f}",
                   "-i", os.path.join(frame_dir, "f%02d.png")]
            if alpha:
                # VP9 and VP8 both drop the alpha plane in this ffmpeg build; ProRes 4444
                # keeps it and every editor reads it. Bigger file, real transparency.
                enc += ["-c:v", "prores_ks", "-profile:v", "4444", "-pix_fmt", "yuva444p10le",
                        "-vendor", "apl0", "-bits_per_mb", "6000", out]
            else:
                chosen = h264_encoder(encoder)
                if not chosen:
                    raise SystemExit(
                        "this ffmpeg has no H.264 encoder - looked for libx264, libopenh264 "
                        "and h264_mf in " + encoder)
                print(f"scene encode: H.264 with {chosen}", flush=True)
                enc += ["-vf", "format=yuv420p", "-c:v", chosen]
                enc += ["-crf", "20"] if chosen == "libx264" else ["-b:v", "12M"]
                enc += [out]
            try:
                subprocess.run(enc, check=True, capture_output=True)
            except (OSError, subprocess.CalledProcessError) as error:
                # The arguments are what tell a wrong path from a missing one,
                # and ffmpeg's own last words are what say why it refused.
                said = getattr(error, "stderr", b"") or b""
                if isinstance(said, bytes):
                    said = said.decode("utf-8", "replace")
                said = said.strip()
                raise SystemExit(f"ffmpeg failed ({error}): " + " ".join(enc)
                                 + (f"\nffmpeg said: {said}" if said else ""))
            real = subprocess.run([probe, "-v", "error", "-show_entries", "format=duration",
                                   "-of", "csv=p=0", out], capture_output=True, text=True).stdout.strip()
            pix = subprocess.run([probe, "-v", "error", "-select_streams", "v:0", "-show_entries",
                                  "stream=pix_fmt", "-of", "csv=p=0", out],
                                 capture_output=True, text=True).stdout.strip()
            outs.append({"aspect": name, "size": f"{w}x{h}", "path": os.path.abspath(out),
                         "duration_s": round(float(real or 0), 2), "pix_fmt": pix,
                         "poses": poses, "mb": round(os.path.getsize(out) / 1e6, 2)})
    finally:
        chrome.close()
    return {"scene": scene, "requested_duration_s": duration, "fps": fps,
            "background": bg, "alpha": alpha, "outputs": outs,
            "font": (json.loads(face_report) or {}).get("face") if face_report else None,
            "labels_dropped": (json.loads(face_report) or {}).get("dropped") if face_report else []}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("scene"); p.add_argument("out")
    p.add_argument("--data"); p.add_argument("--kind", default="")
    p.add_argument("--bg", default="#101820")
    p.add_argument("--duration", type=float, default=3.0)
    p.add_argument("--fps", type=int, default=30)
    p.add_argument("--aspect", default="both", choices=["both", "16x9", "9x16"])
    p.add_argument("--image", help="local image file for scenes that need one")
    a = p.parse_args()
    kind = a.kind or {"lineStory": "line", "donut": "donut", "history": "steps",
                      "countdown": "list", "receipt": "rows",
                      "sizeComparison": "items"}.get(a.scene, "")
    print(json.dumps(render(a.scene, a.out, load_data(a.data, kind), a.bg, a.duration, a.fps, a.aspect,
                            image=a.image), ensure_ascii=False))


if __name__ == "__main__":
    main()
