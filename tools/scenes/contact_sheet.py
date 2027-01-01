#!/usr/bin/env python3
"""Twelve real scene renders, one frame each, on one page with their names.

Every tile is a frame taken out of a clip the application itself produced, so
the sheet cannot show something the program would not draw. A scene whose clip
is missing gets a tile that says so rather than a gap, because a missing tile
is the one thing a reader would not notice.

    python contact_sheet.py --clips <dir> --out <png> [--ffmpeg <path>] [--font <ttf>]
"""
import argparse, os, subprocess, tempfile
from PIL import Image, ImageDraw, ImageFont

ORDER = ["kinetic", "liquid", "celebration", "neonSign",
         "paper", "metro", "iso", "donut",
         "countdown", "matchStats", "chat", "receipt"]
TILE_W, TILE_H, PAD, LABEL = 480, 270, 12, 26
# Two seconds in, not half a second: the data scenes reveal their rows and
# messages over the clip, and a tile taken before they arrive shows an empty
# board that says nothing about the scene.
AT = "2.0"


def frame_of(clip, ffmpeg, out):
    subprocess.run([ffmpeg, "-v", "error", "-ss", AT, "-i", clip, "-frames:v", "1", "-y", out],
                   check=True, capture_output=True)
    return out


def main():
    ap = argparse.ArgumentParser(prog="contact_sheet.py")
    ap.add_argument("--clips", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--ffmpeg", required=True)
    ap.add_argument("--font")
    ap.add_argument("--scenes", default=",".join(ORDER))
    a = ap.parse_args()

    scenes = [s.strip() for s in a.scenes.split(",") if s.strip()]
    cols = 4
    rows = (len(scenes) + cols - 1) // cols
    width = cols * (TILE_W + PAD) + PAD
    height = rows * (TILE_H + LABEL + PAD) + PAD
    sheet = Image.new("RGB", (width, height), (18, 18, 20))
    draw = ImageDraw.Draw(sheet)
    try:
        font = ImageFont.truetype(a.font, 18) if a.font else ImageFont.load_default()
    except OSError:
        font = ImageFont.load_default()

    work = tempfile.mkdtemp(prefix="sheet-")
    missing = []
    for index, scene in enumerate(scenes):
        x = PAD + (index % cols) * (TILE_W + PAD)
        y = PAD + (index // cols) * (TILE_H + LABEL + PAD)
        clip = None
        for extension in ("mp4", "mov"):
            candidate = os.path.join(a.clips, f"{scene}.{extension}")
            if os.path.isfile(candidate):
                clip = candidate
                break
        if clip is None:
            missing.append(scene)
            draw.rectangle([x, y, x + TILE_W, y + TILE_H], fill=(60, 20, 20))
            draw.text((x + 16, y + TILE_H // 2), "no clip was produced", fill=(255, 220, 220), font=font)
        else:
            shot = frame_of(clip, a.ffmpeg, os.path.join(work, f"{scene}.png"))
            tile = Image.open(shot).convert("RGB").resize((TILE_W, TILE_H), Image.LANCZOS)
            sheet.paste(tile, (x, y))
        draw.text((x + 4, y + TILE_H + 4), scene, fill=(235, 235, 235), font=font)
    sheet.save(a.out)
    print("contact sheet: " + os.path.abspath(a.out))
    if missing:
        print("contact sheet: no clip for " + ", ".join(missing))


if __name__ == "__main__":
    main()
