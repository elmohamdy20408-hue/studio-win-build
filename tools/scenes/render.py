#!/usr/bin/env python3
"""App entry point for the image-driven scenes.

Contract (fixed by the app side):
    python -I -X utf8 <resources>/tools/scenes/render.py --image <abs path> --output <abs path>

The app passes the path its picker returned and nothing else. This script:
  - refuses an address containing "://", a UNC or share path written either way,
    a missing file, a folder, and any kind that is not PNG, WebP or JPEG;
  - opens the picture read-only, never writes, copies, resizes or re-encodes it,
    and hashes it before and after the render to prove the bytes are untouched;
  - writes the clip to exactly the --output path it is given.

Because the app runs us with -I (isolated), the script's own folder is not on
sys.path, so it is added explicitly before importing the renderer that sits
beside it. Nothing outside the standard library is used.
"""
import argparse, hashlib, json, os, shutil, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

ALLOWED = {".png", ".webp", ".jpg", ".jpeg"}
DEFAULT_SCENE = "productSpin"
BACKGROUND = "#0D1017"
DURATION = 3.0
FPS = 30  # the product default; the scene side's own harness may still ask for 12


def stop(msg, code=2):
    print(f"render.py: {msg}", file=sys.stderr)
    raise SystemExit(code)


def font_of(scene):
    """The family and weight the registry names for this scene."""
    fallback = ("Tajawal", 900, "subject")
    try:
        with open(os.path.join(HERE, "registry.json"), encoding="utf-8") as handle:
            registry = json.load(handle)
    except OSError:
        return ("Tajawal", 900, "subject")
    for entry in registry.get("scenes", []):
        if entry.get("id") == scene:
            family = entry.get("font") or (registry.get("fonts") or {}).get("display") or fallback[0]
            weight = entry.get("weight") or (registry.get("fonts") or {}).get("weight") or fallback[1]
            role = entry.get("text_role") or "subject"
            return (family, int(weight), role)
    return fallback


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def check_image(path):
    if "://" in path:
        stop("image must be a local file, not an address")
    if path.startswith("\\\\") or path.startswith("//"):
        stop("share and UNC paths are not accepted")
    if not os.path.exists(path):
        stop("image not found")
    if os.path.isdir(path):
        stop("image path is a folder")
    if os.path.splitext(path)[1].lower() not in ALLOWED:
        stop("unsupported image type; PNG, WebP and JPEG only")
    return os.path.abspath(path)


def main():
    ap = argparse.ArgumentParser(prog="render.py")
    ap.add_argument("--image", help="absolute path to the picture the user picked (scenes that need one)")
    ap.add_argument("--ffmpeg", help="absolute path of the ffmpeg to encode with; the application passes its own, and without it the search is beside this script and then PATH")
    ap.add_argument("--output", required=True, help="absolute path of the clip to write")
    ap.add_argument("--scene", default=DEFAULT_SCENE, help="scene id from registry.json")
    ap.add_argument("--data", help="optional JSON: {title, subtitle, items[]} for any scene that takes text")
    ap.add_argument("--aspect", default="16x9", choices=["16x9", "9x16"],
                    help="optional; the two-flag call the app makes defaults to 16x9")
    a = ap.parse_args()

    import scene_api
    if a.scene not in scene_api.REGISTRY:
        stop(f"unknown scene '{a.scene}'; see registry.json")
    needs = scene_api.REGISTRY[a.scene][0]
    src = None
    if needs == "image":
        if not a.image:
            stop(f"scene '{a.scene}' needs --image")
        src = check_image(a.image)
    elif a.image:
        src = check_image(a.image)

    doc = {}
    if a.data:
        if not os.path.exists(a.data) or os.path.isdir(a.data):
            stop("data file not found")
        if os.path.splitext(a.data)[1].lower() != ".json":
            stop("data must be a .json file")
        try:
            doc = json.load(open(a.data, encoding="utf-8"))
        except Exception as e:
            stop(f"data file is not valid JSON: {e}")
        if not isinstance(doc, dict):
            stop("data must be a JSON object with title, subtitle and items")
    out = os.path.abspath(a.output)
    if os.path.isdir(out):
        stop("output path is a folder")
    os.makedirs(os.path.dirname(out) or ".", exist_ok=True)

    before = sha256(src) if src else None
    alpha = os.path.splitext(out)[1].lower() == ".mov"

    import scene_tool
    work = tempfile.mkdtemp(prefix="scene-render-")
    try:
        # What this side read, and what the scene is handed, on stdout: the
        # application captures it and logs it, so a scene that draws its own
        # fallback words instead of the panel's can be told apart from one that
        # was never given any.
        print("render: data file said " + json.dumps(doc, ensure_ascii=False)[:800], flush=True)
        print("render: scene " + a.scene + " gets " + json.dumps(scene_api.to_scene_data(a.scene, doc), ensure_ascii=False)[:800], flush=True)
        face_family, face_weight, text_role = font_of(a.scene)
        print(f"render: face asked for {face_family} at {face_weight}, text role {text_role}", flush=True)
        result = scene_tool.render(a.scene, os.path.join(work, "clip"), scene_api.to_scene_data(a.scene, doc),
                                   "none" if alpha else BACKGROUND, DURATION, FPS, a.aspect, image=src, ffmpeg=a.ffmpeg,
                                   font_family=face_family, font_weight=face_weight,
                                   text_role=text_role)
        face = result.get("font") or {}
        if face:
            print("render: face drew with embedded=" + str(face.get("embedded"))
                  + " named=" + str(face.get("asked_available"))
                  + " asked=" + str(face.get("asked")), flush=True)
        produced = result["outputs"][0]
        shutil.move(produced["path"], out)
    finally:
        shutil.rmtree(work, ignore_errors=True)

    after = sha256(src) if src else None
    if src and before != after:
        stop("the source image changed during the render; refusing to report success", 3)

    print(json.dumps({"ok": True, "scene": a.scene, "output": out,
                      "aspect": a.aspect, "alpha": alpha,
                      "duration_s": produced["duration_s"], "size": produced["size"],
                      "source_sha256": before, "source_unchanged": True if src else None,
                      "data_used": bool(doc)}, ensure_ascii=False))


if __name__ == "__main__":
    main()
